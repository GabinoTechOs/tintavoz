//! Dos hilos: uno abre y cierra el micrófono, otro transcribe y escribe. Así se puede
//! empezar un dictado mientras se escribe el anterior.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::ajustes::{self, Ajustes};
use crate::archivo::Archivo;
use crate::escribir;
use crate::frases::Palabra;
use crate::micro::{self, Micro, Oido, Senal};
use crate::modelo::{self, Descarga};
use crate::motor::{HZ, Motor};
use crate::tecla::Accion;
use crate::texto::{self, Orden};

/// Lo que se sigue grabando al soltar: casi siempre se suelta antes de acabar la última sílaba.
const COLA: Duration = Duration::from_millis(220);
const RECUERDO: usize = 50;

#[derive(Clone)]
pub enum Fase {
    SinModelo,
    Cargando,
    Listo,
    Fallo(String),
}

pub enum Encargo {
    Cargar,
    Dictado { voz: Vec<f32>, ventana: isize },
    /// El que se quedó a medias la última vez: va al historial, no a una ventana.
    Pendiente,
    /// Un trozo de un archivo. Vuelve por `respuesta`, sin órdenes habladas ni historial.
    Trozo { voz: Vec<f32>, respuesta: Sender<Result<Vec<Palabra>, String>> },
}

pub struct Casa {
    pub ajustes: Mutex<Ajustes>,
    pub fase: Mutex<Fase>,
    pub senal: Arc<Senal>,
    pub grabando: AtomicBool,
    pub transcribiendo: AtomicUsize,
    /// Lo último dictado, lo más nuevo primero. Solo en memoria.
    pub historial: Mutex<VecDeque<(String, f32)>>,
    pub archivo: Mutex<Archivo>,
    pub aviso: Mutex<Option<String>>,
    pub descarga: Descarga,
    pub encargos: Sender<Encargo>,
    pub ordenes: Sender<Accion>,
    /// Desde lo último que escribimos no se ha tocado nada más.
    pub intacto: AtomicBool,
    pub escribiendo: AtomicBool,
    pub pantalla: OnceLock<eframe::egui::Context>,
}

pub fn pendiente() -> PathBuf {
    ajustes::carpeta().join("datos").join("pendiente.voz")
}

impl Casa {
    pub fn nueva() -> Arc<Casa> {
        let (encargos, r1) = channel();
        let (ordenes, r2) = channel();
        let casa = Arc::new(Casa {
            ajustes: Mutex::new(Ajustes::leer()),
            fase: Mutex::new(if modelo::esta() { Fase::Cargando } else { Fase::SinModelo }),
            senal: Default::default(),
            grabando: Default::default(),
            transcribiendo: Default::default(),
            historial: Default::default(),
            archivo: Default::default(),
            aviso: Default::default(),
            descarga: Default::default(),
            encargos,
            ordenes,
            intacto: Default::default(),
            escribiendo: Default::default(),
            pantalla: OnceLock::new(),
        });
        let (a, b) = (casa.clone(), casa.clone());
        std::thread::spawn(move || grabar(&a, r2));
        std::thread::spawn(move || transcribir(&b, r1));
        if modelo::esta() {
            let _ = casa.encargos.send(Encargo::Cargar);
        }
        casa
    }

    pub fn avisar(&self, x: impl Into<String>) {
        *self.aviso.lock().unwrap() = Some(x.into());
        self.repintar();
    }

    pub fn repintar(&self) {
        if let Some(p) = self.pantalla.get() {
            p.request_repaint();
        }
    }

    fn poner(&self, f: Fase) {
        *self.fase.lock().unwrap() = f;
        self.repintar();
    }

    pub fn bajar(self: &Arc<Casa>) {
        if self.descarga.en_marcha.swap(true, Ordering::AcqRel) {
            return;
        }
        self.descarga.parar.store(false, Ordering::Relaxed);
        let casa = self.clone();
        std::thread::spawn(move || {
            let r = modelo::bajar(&casa.descarga);
            casa.descarga.en_marcha.store(false, Ordering::Release);
            match r {
                Ok(()) => {
                    casa.poner(Fase::Cargando);
                    let _ = casa.encargos.send(Encargo::Cargar);
                }
                Err(e) => casa.avisar(e),
            }
        });
    }
}

fn grabar(casa: &Casa, ordenes: Receiver<Accion>) {
    let mut micro: Option<Micro> = None;
    while let Ok(o) = ordenes.recv() {
        match o {
            Accion::Empezar => {
                match &*casa.fase.lock().unwrap() {
                    Fase::Listo | Fase::Cargando => {}
                    Fase::SinModelo => {
                        casa.avisar("Falta descargar el modelo de voz. Abre TintaVoz y pulsa Descargar.");
                        continue;
                    }
                    Fase::Fallo(e) => {
                        casa.avisar(e.clone());
                        continue;
                    }
                }
                let elegido = casa.ajustes.lock().unwrap().micro.clone();
                match Micro::abrir(elegido.as_deref(), casa.senal.clone()) {
                    Ok(m) => {
                        micro = Some(m);
                        casa.grabando.store(true, Ordering::Release);
                    }
                    Err(e) => casa.avisar(e),
                }
            }
            Accion::Terminar => {
                let Some(m) = micro.take() else { continue };
                let ventana = escribir::delante();
                std::thread::sleep(COLA);
                let voz = m.cerrar();
                casa.grabando.store(false, Ordering::Release);
                if casa.senal.rota.load(Ordering::Relaxed) {
                    casa.avisar("El micrófono se desconectó mientras dictabas. Escribo lo que dio tiempo a oír.");
                }
                casa.transcribiendo.fetch_add(1, Ordering::AcqRel);
                let _ = casa.encargos.send(Encargo::Dictado { voz, ventana });
            }
            Accion::Cancelar => {
                micro = None;
                casa.grabando.store(false, Ordering::Release);
            }
        }
        casa.repintar();
    }
}

/// Lo que escribimos la última vez, para separar con un espacio y para "borra eso".
struct Ultimo {
    ventana: isize,
    letras: usize,
    abierto: bool,
}

fn transcribir(casa: &Casa, encargos: Receiver<Encargo>) {
    let mut motor: Option<Motor> = None;
    let mut ultimo: Option<Ultimo> = None;
    while let Ok(x) = encargos.recv() {
        match x {
            Encargo::Cargar => match Motor::cargar(&modelo::carpeta()) {
                Ok(m) => {
                    motor = Some(m);
                    casa.poner(Fase::Listo);
                }
                Err(e) => casa.poner(Fase::Fallo(format!("No se pudo abrir el modelo de voz: {e}"))),
            },
            Encargo::Dictado { voz, ventana } => {
                // En disco hasta que salga bien: un cierre inesperado no pierde lo dictado.
                let guardado = guardar_voz(&voz);
                match oir(motor.as_mut(), &voz, casa) {
                    Ok(o) => {
                        if guardado {
                            let _ = std::fs::remove_file(pendiente());
                        }
                        if let Some(o) = o {
                            if let Orden::Escribir(t) = &o {
                                recordar(casa, t, voz.len() as f32 / HZ as f32);
                            }
                            casa.escribiendo.store(true, Ordering::Release);
                            let r = soltar(casa, o, ventana, &mut ultimo);
                            // La vigilancia mira cada 15 ms: que no confunda nuestras letras con las tuyas.
                            std::thread::sleep(Duration::from_millis(40));
                            casa.escribiendo.store(false, Ordering::Release);
                            if let Err(e) = r {
                                casa.avisar(e);
                            }
                        }
                    }
                    Err(e) => casa.avisar(format!("No se pudo transcribir, pero lo dictado está guardado: ábrelo en TintaVoz y pulsa Reintentar. ({e})")),
                }
                casa.transcribiendo.fetch_sub(1, Ordering::AcqRel);
            }
            Encargo::Trozo { voz, respuesta } => {
                let _ = respuesta.send(motor.as_mut().ok_or_else(|| "El modelo de voz no está cargado.".to_string()).and_then(|m| m.palabras(&voz)));
            }
            Encargo::Pendiente => {
                casa.transcribiendo.fetch_add(1, Ordering::AcqRel);
                match leer_voz().and_then(|v| Ok((oir(motor.as_mut(), &v, casa)?, v.len()))) {
                    Ok((o, n)) => {
                        let _ = std::fs::remove_file(pendiente());
                        if let Some(Orden::Escribir(t)) = o {
                            recordar(casa, &t, n as f32 / HZ as f32);
                        }
                    }
                    Err(e) => casa.avisar(format!("No se pudo transcribir: {e}")),
                }
                casa.transcribiendo.fetch_sub(1, Ordering::AcqRel);
            }
        }
        casa.repintar();
    }
}

fn recordar(casa: &Casa, t: &str, segundos: f32) {
    let mut h = casa.historial.lock().unwrap();
    h.push_front((t.to_string(), segundos));
    h.truncate(RECUERDO);
}

fn oir(motor: Option<&mut Motor>, voz: &[f32], casa: &Casa) -> Result<Option<Orden>, String> {
    match micro::escuchar(voz) {
        Oido::Mudo => {
            casa.avisar("El micrófono no manda nada de sonido. Mira si está silenciado o elige otro en TintaVoz.");
            return Ok(None);
        }
        Oido::Callado => {
            casa.avisar("No se ha oído nada. Habla más cerca del micrófono.");
            return Ok(None);
        }
        Oido::Voz => {}
    }
    let antes = Instant::now();
    let t = motor.ok_or("el modelo de voz no está cargado")?.transcribir(voz)?;
    if std::env::var_os("TINTAVOZ_MEDIR").is_some() {
        eprintln!("{:.1} s de voz en {:.2} s", voz.len() as f32 / HZ as f32, antes.elapsed().as_secs_f32());
    }
    Ok(Some(texto::preparar(&t, &casa.ajustes.lock().unwrap().diccionario)))
}

fn soltar(casa: &Casa, orden: Orden, ventana: isize, ultimo: &mut Option<Ultimo>) -> Result<(), String> {
    if orden == Orden::Nada {
        return Ok(());
    }
    if escribir::delante() != ventana || ventana == 0 {
        return Err("Has cambiado de ventana y no lo he escrito. Está en TintaVoz, listo para copiar.".into());
    }
    if escribir::prohibida(ventana) {
        return Err("Windows no deja escribir en un programa abierto como administrador. El texto está en TintaVoz, listo para copiar.".into());
    }
    let sigue = casa.intacto.load(Ordering::Acquire) && ultimo.as_ref().is_some_and(|u| u.ventana == ventana);
    match orden {
        Orden::Escribir(t) => {
            let t = if sigue && ultimo.as_ref().is_some_and(|u| u.abierto) { format!(" {t}") } else { t };
            if !escribir::escribir(&t) {
                *ultimo = None;
                return Err("Windows no ha dejado escribir ahí. El texto está en TintaVoz, listo para copiar.".into());
            }
            *ultimo = Some(Ultimo { ventana, letras: t.chars().count(), abierto: !t.ends_with('\n') });
            casa.intacto.store(true, Ordering::Release);
        }
        Orden::Borrar if sigue => {
            escribir::borrar(ultimo.take().map_or(0, |u| u.letras));
            casa.intacto.store(false, Ordering::Release);
        }
        Orden::Borrar => return Err("No borro nada: has escrito o hecho clic después de lo último que dictaste.".into()),
        Orden::Nada => {}
    }
    Ok(())
}

fn guardar_voz(voz: &[f32]) -> bool {
    let bytes: Vec<u8> = voz.iter().flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let ruta = pendiente();
    std::fs::create_dir_all(ruta.parent().unwrap()).and_then(|_| std::fs::write(ruta, bytes)).is_ok()
}

fn leer_voz() -> Result<Vec<f32>, String> {
    let b = std::fs::read(pendiente()).map_err(|e| e.to_string())?;
    Ok(b.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32767.0).collect())
}
