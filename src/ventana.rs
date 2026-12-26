//! La ventana: dos pestañas. En la de dictar, cómo va, tecla, micrófono, tus palabras y lo último dictado.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, ComboBox, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout, Margin, ProgressBar, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2};

use crate::ajustes::{Ajustes, TECLAS};
use crate::obrero::{self, Casa, Encargo, Fase};
use crate::taller::{self, Taller};
use crate::{arranque, bandeja, micro, modelo};

const fn c(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}
pub const FONDO: Color32 = c(0xF4EFE6);
pub const CAMPO: Color32 = c(0xFFFDF8);
const LINEA: Color32 = c(0xD9D1C2);
const TINTA: Color32 = c(0x17252A);
pub const TENUE: Color32 = c(0x5C696D);
pub const CORAL: Color32 = c(0xB8412A);
pub const OSCURO: Color32 = c(0x17252A);
pub const CLARO: Color32 = c(0xC9D1D0);
pub const NARANJA: Color32 = c(0xFF7A59);

pub struct Ventana {
    taller: Taller,
    en_taller: bool,
    casa: Arc<Casa>,
    ajustes: Ajustes,
    micros: Vec<(String, String)>,
    prueba: String,
    dicho: String,
    escrito: String,
    con_windows: bool,
    error: Option<String>,
    pendiente: bool,
    mirado: Instant,
    /// Cuadros que faltan por esconder al arrancar en segundo plano.
    esconder: u8,
}

pub fn vestir(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let base = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fuentes = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    for (nombre, archivo) in [("texto", "segoeui.ttf"), ("negrita", "seguisb.ttf")] {
        let mut lista = base.clone();
        if let Ok(datos) = std::fs::read(fuentes.join(archivo)) {
            f.font_data.insert(nombre.into(), Arc::new(FontData::from_owned(datos)));
            lista.insert(0, nombre.into());
        }
        f.families.insert(if nombre == "texto" { FontFamily::Proportional } else { FontFamily::Name(nombre.into()) }, lista);
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        for (e, t) in [(egui::TextStyle::Body, 15.0), (egui::TextStyle::Button, 15.0), (egui::TextStyle::Small, 13.0)] {
            s.text_styles.insert(e, FontId::proportional(t));
        }
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        let v = &mut s.visuals;
        v.panel_fill = FONDO;
        v.window_fill = CAMPO;
        v.window_stroke = Stroke::new(1.0, LINEA);
        v.extreme_bg_color = CAMPO;
        v.selection.bg_fill = c(0xF7C9BB);
        v.selection.stroke = Stroke::new(1.0, TINTA);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINEA);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TINTA);
        for (e, fondo, borde) in [(&mut w.inactive, CAMPO, LINEA), (&mut w.hovered, c(0xFBF3E6), TENUE), (&mut w.active, c(0xF1E6D4), TINTA), (&mut w.open, CAMPO, TINTA)] {
            e.bg_fill = fondo;
            e.weak_bg_fill = fondo;
            e.bg_stroke = Stroke::new(1.0, borde);
            e.fg_stroke = Stroke::new(1.0, TINTA);
            e.corner_radius = CornerRadius::same(6);
            e.expansion = 0.0;
        }
    });
}

pub fn fuerte(x: impl Into<String>, t: f32) -> RichText {
    RichText::new(x).font(FontId::new(t, FontFamily::Name("negrita".into())))
}

impl Ventana {
    pub fn nueva(casa: Arc<Casa>, en_fondo: bool) -> Ventana {
        let ajustes = casa.ajustes.lock().unwrap().clone();
        Ventana {
            taller: Taller::default(),
            en_taller: false,
            casa,
            ajustes,
            micros: micro::lista(),
            prueba: String::new(),
            dicho: String::new(),
            escrito: String::new(),
            con_windows: arranque::puesto(),
            error: None,
            pendiente: obrero::pendiente().is_file(),
            mirado: Instant::now(),
            esconder: if en_fondo { 3 } else { 0 },
        }
    }

    fn tecla(&self) -> &'static str {
        TECLAS.iter().find(|t| t.0 == self.ajustes.tecla).map_or("", |t| t.1)
    }

    fn pestanas(&mut self, ui: &mut Ui) {
        Frame::new().fill(OSCURO).inner_margin(Margin { left: 28, right: 28, top: 14, bottom: 0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                for (taller, nombre) in [(false, "Dictar"), (true, "Transcribir archivo")] {
                    let puesta = self.en_taller == taller;
                    let r = ui.add(egui::Button::new(fuerte(nombre, 15.0).color(if puesta { FONDO } else { c(0xA3AFAF) })).frame(false));
                    if puesta || r.hovered() || r.has_focus() {
                        ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(2.0, if puesta { NARANJA } else { TENUE }));
                    }
                    if r.clicked() {
                        self.en_taller = taller;
                    }
                }
            });
        });
    }

    fn cabecera(&mut self, ui: &mut Ui) {
        let fase = self.casa.fase.lock().unwrap().clone();
        let grabando = self.casa.grabando.load(Ordering::Acquire);
        Frame::new().fill(OSCURO).inner_margin(Margin::symmetric(28, 22)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let titulo = if grabando {
                "Te escucho…"
            } else if self.casa.transcribiendo.load(Ordering::Acquire) > 0 {
                "Escribiendo…"
            } else {
                bandeja::estado(&self.casa)
            };
            ui.label(fuerte(titulo, 24.0).color(FONDO));
            match fase {
                Fase::Listo | Fase::Cargando => {
                    ui.label(RichText::new(format!("Mantén {} y habla donde quieras escribir. Al soltar, aparece el texto.", self.tecla())).color(CLARO));
                    ui.label(RichText::new("Dos toques seguidos: manos libres, y otro toque para acabar. Escape lo cancela.").color(CLARO));
                }
                Fase::Fallo(e) => {
                    ui.label(RichText::new(e).color(CLARO));
                }
                Fase::SinModelo => {
                    ui.label(RichText::new("Son 660 MB y se baja una sola vez, de Hugging Face. Después todo funciona sin internet: tu voz no sale de este PC.").color(CLARO));
                    ui.add_space(6.0);
                    let d = &self.casa.descarga;
                    if d.en_marcha.load(Ordering::Acquire) {
                        let n = d.hecho.load(Ordering::Relaxed);
                        ui.horizontal(|ui| {
                            ui.add(ProgressBar::new(n as f32 / modelo::TOTAL as f32).desired_width(360.0).fill(NARANJA).text(format!("{} de {} MB", n / 1_000_000, modelo::TOTAL / 1_000_000)));
                            if ui.button("Pausar").clicked() {
                                d.parar.store(true, Ordering::Relaxed);
                            }
                        });
                        ui.ctx().request_repaint_after(Duration::from_millis(200));
                    } else if ui.button("Descargar modelo de voz").clicked() {
                        self.error = None;
                        *self.casa.aviso.lock().unwrap() = None;
                        self.casa.bajar();
                    }
                }
            }
        });
    }

    fn mandos(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(fuerte("Tecla para dictar", 15.0));
                ComboBox::from_id_salt("tecla").width(180.0).selected_text(self.tecla()).show_ui(ui, |ui| {
                    for (t, n) in TECLAS {
                        ui.selectable_value(&mut self.ajustes.tecla, t, n);
                    }
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(fuerte("Micrófono", 15.0));
                let de_windows = "El que use Windows";
                let actual = match &self.ajustes.micro {
                    None => de_windows,
                    Some(id) => self.micros.iter().find(|m| m.0 == *id).map_or("No conectado: uso el de Windows", |m| m.1.as_str()),
                };
                let r = ComboBox::from_id_salt("micro").width(300.0).selected_text(actual).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.ajustes.micro, None, de_windows);
                    for (id, n) in &self.micros {
                        ui.selectable_value(&mut self.ajustes.micro, Some(id.clone()), n);
                    }
                });
                if r.response.clicked() {
                    self.micros = micro::lista();
                }
            });
        });
        let antes = self.con_windows;
        ui.checkbox(&mut self.con_windows, "Abrir al encender el PC, sin ventana");
        if self.con_windows != antes && !arranque::poner(self.con_windows) {
            self.con_windows = antes;
            self.error = Some("Windows no ha dejado cambiar el inicio automático.".into());
        }
    }

    fn palabras(&mut self, ui: &mut Ui) {
        ui.label(fuerte("Tus palabras", 15.0));
        ui.label(RichText::new("Si siempre entiende mal un nombre, dile cómo se escribe.").color(TENUE));
        let mut quitar = None;
        for (i, (a, b)) in self.ajustes.diccionario.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(a);
                ui.label(RichText::new("se escribe").color(TENUE));
                ui.label(fuerte(b, 15.0));
                if ui.small_button("Quitar").clicked() {
                    quitar = Some(i);
                }
            });
        }
        if let Some(i) = quitar {
            self.ajustes.diccionario.remove(i);
        }
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.dicho).hint_text("Lo que entiende").desired_width(190.0).margin(Margin::symmetric(8, 7)));
            ui.add(TextEdit::singleline(&mut self.escrito).hint_text("Cómo se escribe").desired_width(190.0).margin(Margin::symmetric(8, 7)));
            let vale = !self.dicho.trim().is_empty() && !self.escrito.trim().is_empty();
            if ui.add_enabled(vale, egui::Button::new("Añadir")).clicked() {
                let (a, b) = (std::mem::take(&mut self.dicho), std::mem::take(&mut self.escrito));
                self.ajustes.diccionario.retain(|x| x.0.to_lowercase() != a.trim().to_lowercase());
                self.ajustes.diccionario.push((a.trim().into(), b.trim().into()));
            }
        });
    }

    fn ultimos(&mut self, ui: &mut Ui) {
        ui.label(fuerte("Lo último que has dictado", 15.0));
        let h = self.casa.historial.lock().unwrap();
        if h.is_empty() {
            ui.label(RichText::new("Aquí queda lo que dictes hasta que cierres el programa. No se guarda en el disco.").color(TENUE));
        }
        for (t, s) in h.iter() {
            Frame::new().fill(CAMPO).stroke(Stroke::new(1.0, LINEA)).corner_radius(6).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(t);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{s:.0} s de voz")).small().color(TENUE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Copiar").clicked() {
                            ui.ctx().copy_text(t.clone());
                        }
                    });
                });
            });
        }
    }
}

impl eframe::App for Ventana {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        FONDO.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if self.esconder > 0 {
            self.esconder -= 1;
            bandeja::esconder();
            ui.ctx().request_repaint();
        }
        // Cerrar la ventana no apaga el dictado: sigue junto al reloj.
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            bandeja::esconder();
        }
        if self.mirado.elapsed() > Duration::from_secs(1) {
            self.mirado = Instant::now();
            self.pendiente = obrero::pendiente().is_file() && self.casa.transcribiendo.load(Ordering::Acquire) == 0;
        }
        if ui.ctx().input(|i| i.viewport().focused == Some(true))
            && let Some(a) = self.casa.aviso.lock().unwrap().take()
        {
            self.error = Some(a);
        }
        let antes = self.ajustes.clone();
        if self.taller.soltar(&self.casa, ui.ctx()) {
            self.en_taller = true;
        }
        taller::encima(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        self.pestanas(ui);
        if self.en_taller {
            self.taller.cabecera(ui, &self.casa);
            ScrollArea::vertical().id_salt("taller").auto_shrink(false).show(ui, |ui| {
                Frame::new().inner_margin(Margin::symmetric(28, 20)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if let Some(e) = self.error.clone() {
                        ui.label(RichText::new(e).color(CORAL));
                        if ui.small_button("Entendido").clicked() {
                            self.error = None;
                        }
                    }
                    self.taller.cuerpo(ui, &self.casa);
                });
            });
            return;
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.cabecera(ui);
            Frame::new().inner_margin(Margin::symmetric(28, 20)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if let Some(e) = self.error.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(e).color(CORAL));
                        if ui.small_button("Entendido").clicked() {
                            self.error = None;
                        }
                    });
                    ui.add_space(8.0);
                }
                let listo = matches!(*self.casa.fase.lock().unwrap(), Fase::Listo);
                if self.pendiente && listo {
                    ui.horizontal(|ui| {
                        ui.label("Hay un dictado que se quedó sin transcribir.");
                        if ui.button("Reintentar").clicked() {
                            self.pendiente = false;
                            let _ = self.casa.encargos.send(Encargo::Pendiente);
                        }
                        if ui.button("Descartar").clicked() {
                            let _ = std::fs::remove_file(obrero::pendiente());
                            self.pendiente = false;
                        }
                    });
                    ui.add_space(8.0);
                }
                ui.label(fuerte("Pruébalo aquí", 15.0));
                let pista = format!("Haz clic, mantén {} y di algo", self.tecla());
                ui.add(TextEdit::multiline(&mut self.prueba).hint_text(pista).desired_rows(3).desired_width(f32::INFINITY).margin(10));
                ui.label(RichText::new("También entiende: «punto y aparte», «nueva línea», «abrir comillas» y «borra eso».").small().color(TENUE));
                ui.add_space(14.0);
                self.mandos(ui);
                ui.add_space(14.0);
                self.palabras(ui);
                ui.add_space(14.0);
                self.ultimos(ui);
            });
        });
        if self.ajustes != antes {
            *self.casa.ajustes.lock().unwrap() = self.ajustes.clone();
            if let Err(e) = self.ajustes.guardar() {
                self.error = Some(e);
            }
        }
    }
}
