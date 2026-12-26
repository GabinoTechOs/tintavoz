//! La pestaña de transcribir un archivo: soltarlo, ver cómo va, corregir y guardar.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, ProgressBar, Rect, RichText, Sense, Stroke, TextEdit, Ui, vec2};

use crate::archivo::{self, Archivo, Estado, Formato};
use crate::frases::{self, reloj};
use crate::obrero::{Casa, Fase};
use crate::ventana::{CAMPO, CLARO, CORAL, FONDO, NARANJA, OSCURO, TENUE, fuerte};

pub struct Taller {
    elegidos: (Sender<PathBuf>, Receiver<PathBuf>),
    /// Otro archivo, a la espera de saber qué hacer con lo que está sin guardar.
    siguiente: Option<PathBuf>,
    aviso: Option<String>,
    con_tiempos: bool,
    /// Alto de cada frase ya dibujada, para no dibujar las que no se ven.
    altos: Vec<f32>,
    ancho: f32,
}

impl Default for Taller {
    fn default() -> Self {
        Taller { elegidos: channel(), siguiente: None, aviso: None, con_tiempos: true, altos: Vec::new(), ancho: 0.0 }
    }
}

impl Taller {
    /// Lo que se suelta en la ventana. `true` si hay que enseñar esta pestaña.
    pub fn soltar(&mut self, casa: &Arc<Casa>, ctx: &egui::Context) -> bool {
        let sueltos: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        let Some(primero) = sueltos.first() else { return false };
        self.recibir(casa, primero.clone());
        if sueltos.len() > 1 {
            self.aviso = Some("Van de uno en uno: me quedo con el primero.".into());
        }
        true
    }

    fn recibir(&mut self, casa: &Arc<Casa>, ruta: PathBuf) {
        self.aviso = None;
        let (en_marcha, a_medias) = {
            let a = casa.archivo.lock().unwrap();
            (a.estado == Estado::EnMarcha, a.a_medias())
        };
        if ruta.is_dir() {
            self.aviso = Some("Eso es una carpeta. Suelta un vídeo o un audio.".into());
        } else if matches!(*casa.fase.lock().unwrap(), Fase::SinModelo | Fase::Fallo(_)) {
            self.aviso = Some("Falta el modelo de voz. Prepáralo en la pestaña Dictar y vuelve a soltar el archivo.".into());
        } else if en_marcha {
            self.aviso = Some("Ya hay un archivo en marcha. Espera a que acabe o cancélalo.".into());
        } else if a_medias {
            self.siguiente = Some(ruta);
        } else {
            self.empezar(casa, ruta);
        }
    }

    fn empezar(&mut self, casa: &Arc<Casa>, ruta: PathBuf) {
        self.altos.clear();
        self.siguiente = None;
        archivo::empezar(casa, ruta);
    }

    fn boton_elegir(&self, ui: &mut Ui, texto: &str) {
        if ui.button(texto).clicked() {
            let (tx, ctx) = (self.elegidos.0.clone(), ui.ctx().clone());
            archivo::elegir(move |r| {
                let _ = tx.send(r);
                ctx.request_repaint();
            });
        }
    }

    pub fn cabecera(&mut self, ui: &mut Ui, casa: &Arc<Casa>) {
        if let Ok(r) = self.elegidos.1.try_recv() {
            self.recibir(casa, r);
        }
        let a = casa.archivo.lock().unwrap();
        Frame::new().fill(OSCURO).inner_margin(Margin::symmetric(28, 22)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let titulo = match &a.estado {
                Estado::Nada => "Transcribir un archivo",
                Estado::EnMarcha => "Transcribiendo…",
                Estado::Hecho => "Transcripción lista",
                Estado::Parado(_) if a.frases.is_empty() => "No se pudo transcribir",
                Estado::Parado(_) => "Transcripción a medias",
            };
            ui.label(fuerte(titulo, 24.0).color(FONDO));
            if a.estado == Estado::Nada {
                ui.label(RichText::new("Suelta aquí un vídeo o un audio y sale el texto con sus tiempos. El archivo no sale de este PC.").color(CLARO));
                ui.add_space(6.0);
                self.boton_elegir(ui, "Elegir archivo");
                return;
            }
            ui.add(egui::Label::new(RichText::new(a.nombre()).color(CLARO)).truncate());
            match &a.estado {
                Estado::EnMarcha => {
                    ui.add_space(6.0);
                    self.progreso(ui, &a);
                }
                Estado::Parado(e) => {
                    ui.label(RichText::new(e).color(NARANJA));
                }
                _ => {
                    ui.label(RichText::new(format!("{} de sonido, transcritos en {}.", reloj(a.hecho), tiempo(a.tardo))).color(CLARO));
                }
            }
            if a.estado != Estado::EnMarcha {
                ui.add_space(6.0);
                self.boton_elegir(ui, "Elegir otro archivo");
            }
        });
    }

    fn progreso(&self, ui: &mut Ui, a: &Archivo) {
        ui.horizontal(|ui| {
            // La duración que dice el archivo puede quedarse corta.
            let parte = a.duracion.map(|d| (a.hecho / d.max(a.hecho).max(0.1)).min(0.99) as f32);
            let texto = match a.duracion {
                Some(d) if d >= a.hecho => format!("{} de {}", reloj(a.hecho), reloj(d)),
                _ => reloj(a.hecho),
            };
            ui.add(ProgressBar::new(parte.unwrap_or(0.0)).desired_width(360.0).fill(NARANJA).text(texto));
            let cancelando = a.parar.load(Ordering::Relaxed);
            if ui.add_enabled(!cancelando, egui::Button::new(if cancelando { "Cancelando…" } else { "Cancelar" })).clicked() {
                a.parar.store(true, Ordering::Relaxed);
            }
        });
        let falta = a.duracion.filter(|d| a.hecho > 60.0 && *d > a.hecho).map(|d| (d - a.hecho) * a.tardo / a.hecho);
        let texto = match falta {
            _ if a.espera => "En pausa mientras dictas.".into(),
            Some(s) => format!("Quedan unos {}. Puedes seguir dictando: el dictado va primero.", tiempo(s)),
            None => "Puedes seguir dictando: el dictado va primero.".into(),
        };
        ui.label(RichText::new(texto).color(CLARO));
    }

    pub fn cuerpo(&mut self, ui: &mut Ui, casa: &Arc<Casa>) {
        if let Some(x) = self.aviso.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(x).color(CORAL));
                if ui.small_button("Entendido").clicked() {
                    self.aviso = None;
                }
            });
        }
        if let Some(r) = self.siguiente.clone() {
            ui.label(format!("La transcripción de {} no está guardada. Si empiezas con {}, se pierde.", casa.archivo.lock().unwrap().nombre(), r.file_name().unwrap_or_default().to_string_lossy()));
            ui.horizontal(|ui| {
                if ui.button("Empezar con el nuevo").clicked() {
                    self.empezar(casa, r);
                }
                if ui.button("Dejarlo como está").clicked() {
                    self.siguiente = None;
                }
            });
            ui.add_space(8.0);
        }
        let mut guardar = None;
        let mut a = casa.archivo.lock().unwrap();
        if a.estado == Estado::Nada {
            ui.label(fuerte("Qué archivos valen", 15.0));
            ui.label("Audio: MP3, M4A, WAV, FLAC, OGG y OPUS (notas de voz).");
            ui.label("Vídeo: MP4, MOV, MKV y WEBM.");
            ui.label(RichText::new("Una hora de voz tarda unos minutos. Aquí no valen las órdenes habladas, pero sí tus palabras.").color(TENUE));
            return;
        }
        if a.estado != Estado::EnMarcha && !a.frases.is_empty() {
            ui.horizontal(|ui| {
                if ui.button("Guardar texto (.txt)").clicked() {
                    guardar = Some(if self.con_tiempos { Formato::TxtConTiempos } else { Formato::Txt });
                }
                if ui.button("Guardar subtítulos (.srt)").clicked() {
                    guardar = Some(Formato::Srt);
                }
                if ui.button("Copiar todo").clicked() {
                    ui.ctx().copy_text(frases::txt(&a.frases, self.con_tiempos));
                }
            });
            ui.checkbox(&mut self.con_tiempos, "Poner los tiempos también en el texto");
        }
        if let Some((x, malo)) = &a.nota {
            ui.label(RichText::new(x).color(if *malo { CORAL } else { TENUE }));
        }
        if !a.frases.is_empty() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(fuerte("Texto", 15.0));
                ui.label(RichText::new(if a.sin_guardar { "Puedes corregirlo aquí. Sin guardar." } else { "Puedes corregirlo aquí." }).color(TENUE));
            });
            self.frases(ui, &mut a);
        }
        drop(a);
        if let Some(f) = guardar {
            archivo::guardar(casa, f);
        }
    }

    fn frases(&mut self, ui: &mut Ui, a: &mut Archivo) {
        let ancho = ui.available_width();
        if ancho != self.ancho {
            self.ancho = ancho;
            self.altos.clear();
        }
        self.altos.resize(a.frases.len(), 0.0);
        let mut tocado = false;
        for (i, (f, alto)) in a.frases.iter_mut().zip(&mut self.altos).enumerate() {
            let sitio = Rect::from_min_size(ui.cursor().min, vec2(ancho, *alto));
            if *alto > 0.0 && !ui.is_rect_visible(sitio.expand(200.0)) {
                ui.allocate_exact_size(sitio.size(), Sense::hover());
                continue;
            }
            let r = ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(62.0, 34.0), Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_size(vec2(62.0, 34.0));
                    ui.label(RichText::new(reloj(f.desde)).small().color(TENUE));
                });
                let caja = TextEdit::multiline(&mut f.texto).id_salt(("frase", i)).desired_rows(1).desired_width(f32::INFINITY).return_key(None).margin(Margin::symmetric(10, 7));
                tocado |= ui.add(caja).changed();
            });
            *alto = r.response.rect.height();
        }
        a.sin_guardar |= tocado;
    }
}

/// Mientras hay un archivo encima, dice dónde soltarlo.
pub fn encima(ui: &Ui) {
    if ui.ctx().input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("encima")));
    let r = ui.ctx().content_rect();
    p.rect_filled(r, 0, Color32::from_rgba_unmultiplied(0x17, 0x25, 0x2A, 225));
    p.rect(r.shrink(18.0), 10, Color32::TRANSPARENT, Stroke::new(2.0, NARANJA), egui::StrokeKind::Inside);
    p.text(r.center(), egui::Align2::CENTER_CENTER, "Suelta para transcribir", egui::FontId::new(24.0, egui::FontFamily::Name("negrita".into())), CAMPO);
}

fn tiempo(s: f64) -> String {
    let s = s.round().max(1.0) as u64;
    if s < 60 { format!("{s} s") } else { format!("{} min {} s", s / 60, s % 60) }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[derive(Debug)]
    struct Suelto(PathBuf);

    impl egui::DroppedFile for Suelto {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            unreachable!("un vídeo no se carga entero en memoria")
        }
    }

    #[test]
    fn soltar_archivos_en_la_ventana() {
        let casa = Casa::nueva();
        *casa.fase.lock().unwrap() = Fase::Listo;
        let mut t = Taller::default();
        let ctx = egui::Context::default();
        let soltar = |t: &mut Taller, r: &[&str]| {
            let dropped_files = r.iter().map(|r| Arc::new(Suelto(r.into())) as _).collect();
            ctx.begin_pass(egui::RawInput { dropped_files, ..Default::default() });
            let si = t.soltar(&casa, &ctx);
            let _ = ctx.end_pass();
            si
        };
        assert!(!soltar(&mut t, &[]));
        assert!(soltar(&mut t, &["."]) && t.aviso.as_ref().unwrap().contains("carpeta"));
        // Lo que está sin guardar no se pierde por soltar otro archivo encima.
        {
            let mut a = casa.archivo.lock().unwrap();
            a.estado = Estado::Hecho;
            a.sin_guardar = true;
            let mut j = frases::Juntador::default();
            j.meter(frases::Palabra { texto: "Hola.".into(), desde: 0.0, hasta: 1.0 });
            a.frases.extend(j.acabar());
        }
        assert!(soltar(&mut t, &["nuevo.mp3", "otro.mp3"]));
        assert_eq!(t.siguiente, Some("nuevo.mp3".into()));
        assert_eq!(casa.archivo.lock().unwrap().frases.len(), 1);
    }
}
