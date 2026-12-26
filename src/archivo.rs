//! Transcribir un archivo: se lee poco a poco y cada trozo pasa por el mismo motor del dictado,
//! que tiene preferencia. Nunca hay en memoria más de un trozo de sonido.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Controls::Dialogs::*;

use crate::bandeja::{self, ancha};
use crate::frases::{self, Frase, Juntador, reloj};
use crate::micro::{Oido, escuchar};
use crate::motor::{self, HZ};
use crate::obrero::{Casa, Encargo};
use crate::sonido::Lector;
use crate::texto;

/// Más corto que en el dictado: el motor ocupa menos memoria y queda libre antes.
const TROZO: usize = 24 * HZ;

#[derive(Clone, PartialEq, Default)]
pub enum Estado {
    #[default]
    Nada,
    EnMarcha,
    Hecho,
    /// Con el motivo. Lo transcrito hasta ahí se queda.
    Parado(String),
}

#[derive(Default)]
pub struct Archivo {
    pub estado: Estado,
    pub ruta: PathBuf,
    /// En segundos. La duración puede faltar o ser aproximada.
    pub duracion: Option<f64>,
    pub hecho: f64,
    pub tardo: f64,
    pub frases: Vec<Frase>,
    pub sin_guardar: bool,
    /// Lo último que hay que contar, y si es malo.
    pub nota: Option<(String, bool)>,
    /// Esperando a que acabes de dictar.
    pub espera: bool,
    pub parar: Arc<AtomicBool>,
}

impl Archivo {
    pub fn nombre(&self) -> String {
        self.ruta.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Cerrar ahora perdería trabajo.
    pub fn a_medias(&self) -> bool {
        self.estado == Estado::EnMarcha || (self.sin_guardar && !self.frases.is_empty())
    }
}

pub fn empezar(casa: &Arc<Casa>, ruta: PathBuf) {
    let parar = Arc::new(AtomicBool::new(false));
    {
        let mut a = casa.archivo.lock().unwrap();
        if a.estado == Estado::EnMarcha {
            return;
        }
        *a = Archivo { estado: Estado::EnMarcha, ruta: ruta.clone(), parar: parar.clone(), ..Default::default() };
    }
    let casa = casa.clone();
    std::thread::spawn(move || {
        let antes = Instant::now();
        // Un archivo retorcido no puede dejar la ventana esperando para siempre.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| transcribir(&casa, &ruta, &parar, antes))).unwrap_or_else(|_| Err("El archivo está dañado.".into()));
        let mut a = casa.archivo.lock().unwrap();
        a.espera = false;
        a.tardo = antes.elapsed().as_secs_f64();
        a.estado = match r {
            Ok(()) if parar.load(Ordering::Relaxed) => Estado::Parado("Cancelado.".into()),
            Ok(()) => Estado::Hecho,
            Err(e) => Estado::Parado(e),
        };
        if a.estado == Estado::Hecho {
            if a.frases.is_empty() {
                a.nota = Some(("No se ha oído ninguna palabra en ese archivo.".into(), true));
            } else if let Some(d) = a.duracion.filter(|d| d - a.hecho > (d * 0.05).max(10.0)) {
                a.nota = Some((format!("El sonido se acaba en {}, pero el archivo dice durar {}. Puede estar incompleto.", reloj(a.hecho), reloj(d)), true));
            }
        }
        if std::env::var_os("TINTAVOZ_MEDIR").is_some() {
            eprintln!("archivo: {:.0} s de sonido en {:.1} s", a.hecho, a.tardo);
        }
        let aviso = match &a.estado {
            Estado::Hecho => format!("Ya está la transcripción de {}.", a.nombre()),
            Estado::Parado(e) => format!("{}: {e}", a.nombre()),
            _ => String::new(),
        };
        drop(a);
        // Con la ventana delante ya se ve; si no, un aviso de Windows.
        if !parar.load(Ordering::Relaxed) && crate::escribir::delante() != bandeja::VENTANA.load(Ordering::Relaxed) {
            casa.avisar(aviso);
        }
        casa.repintar();
    });
}

fn transcribir(casa: &Casa, ruta: &Path, parar: &AtomicBool, antes: Instant) -> Result<(), String> {
    let mut lector = Lector::abrir(ruta)?;
    casa.archivo.lock().unwrap().duracion = lector.duracion;
    let mut cortador = Cortador::default();
    let mut juntador = Juntador::default();
    let mut van = 0;
    let mut fallo = None;
    loop {
        let trozo = match cortador.siguiente(|| if parar.load(Ordering::Relaxed) { Ok(None) } else { lector.leer() }) {
            Ok(t) => t,
            // Lo leído hasta el fallo también se aprovecha.
            Err(e) => {
                fallo = Some(e);
                cortador.resto()
            }
        };
        let Some(voz) = trozo else { break };
        if parar.load(Ordering::Relaxed) {
            break;
        }
        let desde = van as f64 / HZ as f64;
        van += voz.len();
        let mut nuevas = Vec::new();
        if escuchar(&voz) == Oido::Voz {
            // Mientras dictas, el motor es tuyo: así el dictado no espera.
            while casa.grabando.load(Ordering::Acquire) || casa.transcribiendo.load(Ordering::Acquire) > 0 {
                if parar.load(Ordering::Relaxed) {
                    break;
                }
                casa.archivo.lock().unwrap().espera = true;
                std::thread::sleep(Duration::from_millis(20));
            }
            let (respuesta, r) = channel();
            let _ = casa.encargos.send(Encargo::Trozo { voz, respuesta });
            for mut p in r.recv().map_err(|_| "El motor de voz se ha parado. Cierra TintaVoz y vuelve a abrirlo.")?? {
                p.desde += desde;
                p.hasta += desde;
                nuevas.extend(juntador.meter(p));
            }
        }
        if fallo.is_some() {
            nuevas.extend(juntador.acabar());
        }
        poner(casa, nuevas, van as f64 / HZ as f64, antes);
        if fallo.is_some() {
            break;
        }
    }
    poner(casa, juntador.acabar().into_iter().collect(), van as f64 / HZ as f64, antes);
    fallo.map_or(Ok(()), |e| Err(if van > 0 { format!("{e} Está transcrito hasta {}.", reloj(van as f64 / HZ as f64)) } else { e }))
}

fn poner(casa: &Casa, mut nuevas: Vec<Frase>, hecho: f64, antes: Instant) {
    let diccionario = casa.ajustes.lock().unwrap().diccionario.clone();
    for f in &mut nuevas {
        f.texto = texto::de_archivo(&f.texto, &diccionario);
    }
    let mut a = casa.archivo.lock().unwrap();
    a.sin_guardar |= !nuevas.is_empty();
    a.frases.append(&mut nuevas);
    a.hecho = hecho;
    a.tardo = antes.elapsed().as_secs_f64();
    a.espera = false;
    drop(a);
    casa.repintar();
}

/// Junta lo que va llegando y lo corta igual que un dictado largo: en el momento más callado.
#[derive(Default)]
struct Cortador {
    x: Vec<f32>,
    fin: bool,
}

impl Cortador {
    fn siguiente(&mut self, mut leer: impl FnMut() -> Result<Option<Vec<f32>>, String>) -> Result<Option<Vec<f32>>, String> {
        while !self.fin && self.x.len() <= TROZO {
            match leer()? {
                Some(y) => self.x.extend(y),
                None => self.fin = true,
            }
        }
        Ok(self.resto())
    }

    fn resto(&mut self) -> Option<Vec<f32>> {
        if self.x.len() > TROZO {
            let corte = motor::corte(&self.x, TROZO / 2, TROZO);
            let resto = self.x.split_off(corte);
            return Some(std::mem::replace(&mut self.x, resto));
        }
        Some(std::mem::take(&mut self.x)).filter(|x| !x.is_empty())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Formato {
    Txt,
    TxtConTiempos,
    Srt,
}

/// Las ventanas de Windows van en su hilo: la nuestra sigue dibujándose.
pub fn guardar(casa: &Arc<Casa>, formato: Formato) {
    let (contenido, ruta) = {
        let a = casa.archivo.lock().unwrap();
        (if formato == Formato::Srt { frases::srt(&a.frases) } else { frases::txt(&a.frases, formato == Formato::TxtConTiempos) }, a.ruta.clone())
    };
    let casa = casa.clone();
    std::thread::spawn(move || {
        let (ext, filtro) = if formato == Formato::Srt { ("srt", "Subtítulos (*.srt)\0*.srt\0") } else { ("txt", "Texto (*.txt)\0*.txt\0") };
        let nombre = ruta.with_extension(ext).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(destino) = dialogo(true, &nombre, ruta.parent(), filtro, ext) else { return };
        let r = escribir(&destino, &contenido);
        let mut a = casa.archivo.lock().unwrap();
        a.nota = Some(match r {
            Ok(()) => {
                a.sin_guardar = false;
                (format!("Guardado en {}", destino.display()), false)
            }
            Err(e) => (format!("No se pudo guardar: {e}"), true),
        });
        drop(a);
        casa.repintar();
    });
}

/// Primero a un archivo aparte: si el disco se llena, el que hubiera sigue entero.
fn escribir(destino: &Path, contenido: &str) -> std::io::Result<()> {
    let mut nuevo = destino.as_os_str().to_owned();
    nuevo.push(format!(".{}.nuevo", std::process::id()));
    std::fs::write(&nuevo, contenido).and_then(|_| std::fs::rename(&nuevo, destino)).inspect_err(|_| {
        let _ = std::fs::remove_file(&nuevo);
    })
}

pub fn elegir(elegido: impl FnOnce(PathBuf) + Send + 'static) {
    std::thread::spawn(move || {
        let filtro = "Audio y vídeo\0*.mp3;*.wav;*.m4a;*.aac;*.flac;*.ogg;*.oga;*.opus;*.wma;*.mp4;*.m4v;*.mov;*.mkv;*.webm;*.avi;*.wmv;*.3gp\0Todos los archivos\0*.*\0";
        if let Some(r) = dialogo(false, "", None, filtro, "") {
            elegido(r);
        }
    });
}

/// La ventana de Windows para abrir o guardar. Al guardar, pregunta antes de sustituir un archivo.
fn dialogo(guardar: bool, nombre: &str, carpeta: Option<&Path>, filtro: &str, ext: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let mut ruta = vec![0u16; 32_768];
    ruta.iter_mut().zip(nombre.encode_utf16()).for_each(|(a, b)| *a = b);
    let (filtro, ext) = (ancha(filtro), ancha(ext));
    let carpeta: Option<Vec<u16>> = carpeta.map(|c| c.as_os_str().encode_wide().chain([0]).collect());
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = bandeja::VENTANA.load(Ordering::Relaxed) as _;
        o.lpstrFilter = filtro.as_ptr();
        o.lpstrFile = ruta.as_mut_ptr();
        o.nMaxFile = ruta.len() as u32;
        o.lpstrInitialDir = carpeta.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        o.lpstrDefExt = ext.as_ptr();
        o.Flags = OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | if guardar { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        let bien = if guardar { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) };
        let n = ruta.iter().position(|x| *x == 0)?;
        (bien != 0).then(|| std::ffi::OsString::from_wide(&ruta[..n]).into())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn trocea_sin_perder_nada_y_con_poca_memoria() {
        // Tres minutos que llegan de siete en siete segundos, con un silencio cada diez.
        let voz: Vec<f32> = (0..180 * HZ).map(|i| if i % (10 * HZ) < HZ / 2 { 0.0 } else { (i % 997) as f32 / 997.0 }).collect();
        let mut llega = voz.chunks(7 * HZ);
        let (mut c, mut todo, mut trozos) = (Cortador::default(), Vec::new(), 0);
        while let Some(t) = c.siguiente(|| Ok(llega.next().map(|x| x.to_vec()))).unwrap() {
            assert!(t.len() <= TROZO && c.x.len() <= TROZO);
            if todo.len() + t.len() < voz.len() {
                assert!(voz[todo.len() + t.len()] == 0.0, "corta en un silencio");
            }
            todo.extend(t);
            trozos += 1;
        }
        assert!(todo == voz && trozos >= 4);
        assert!(c.siguiente(|| Ok(None)).unwrap().is_none());
    }

    #[test]
    fn un_fallo_no_tira_lo_leido() {
        let mut c = Cortador::default();
        let mut n = 0;
        let r = c.siguiente(|| {
            n += 1;
            if n < 3 { Ok(Some(vec![0.5; HZ])) } else { Err("roto".into()) }
        });
        assert!(r.is_err());
        assert_eq!(c.resto().unwrap().len(), 2 * HZ);
        assert!(c.resto().is_none());
    }

    /// De principio a fin con el modelo de verdad:
    /// TINTAVOZ_ARCHIVOS=a.mp4;b.mp3 cargo test --release transcribe_archivos -- --ignored --nocapture
    #[test]
    #[ignore]
    fn transcribe_archivos() {
        let casa = Casa::nueva();
        for ruta in std::env::var("TINTAVOZ_ARCHIVOS").unwrap().split(';') {
            empezar(&casa, ruta.into());
            while casa.archivo.lock().unwrap().estado == Estado::EnMarcha {
                std::thread::sleep(Duration::from_millis(20));
            }
            let a = casa.archivo.lock().unwrap();
            let fin = match &a.estado {
                Estado::Parado(e) => e.clone(),
                _ => "bien".into(),
            };
            println!("== {}: {} en {:.1} s: {fin} {:?}", a.nombre(), reloj(a.hecho), a.tardo, a.nota);
            if let Some(d) = std::env::var_os("TINTAVOZ_SALIDA") {
                let d = PathBuf::from(d).join(a.nombre());
                escribir(&d.with_extension("srt"), &frases::srt(&a.frases)).unwrap();
                escribir(&d.with_extension("txt"), &frases::txt(&a.frases, true)).unwrap();
            }
        }
    }

    /// El dictado no espera al archivo. Mismas variables que arriba, con un archivo de más de dos minutos, y TINTAVOZ_WAV a 16 kHz.
    #[test]
    #[ignore]
    fn dictar_mientras_tanto() {
        let casa = Casa::nueva();
        let voz: Vec<f32> = hound::WavReader::open(std::env::var("TINTAVOZ_WAV").unwrap()).unwrap().samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
        empezar(&casa, std::env::var("TINTAVOZ_ARCHIVOS").unwrap().into());
        while casa.archivo.lock().unwrap().frases.is_empty() {
            std::thread::sleep(Duration::from_millis(20));
        }
        for i in 0..8 {
            std::thread::sleep(Duration::from_millis(300 + i * 170));
            casa.grabando.store(true, Ordering::Release);
            std::thread::sleep(Duration::from_secs_f32(voz.len() as f32 / HZ as f32));
            casa.grabando.store(false, Ordering::Release);
            casa.transcribiendo.fetch_add(1, Ordering::AcqRel);
            let t = Instant::now();
            // Sin ventana: el texto va al historial y no se escribe en ninguna parte.
            casa.encargos.send(Encargo::Dictado { voz: voz.clone(), ventana: 0 }).unwrap();
            while casa.transcribiendo.load(Ordering::Acquire) > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("dictado {i}: {:.2} s; {:?}; archivo en {}", t.elapsed().as_secs_f32(), casa.historial.lock().unwrap()[0].0, reloj(casa.archivo.lock().unwrap().hecho));
        }
        assert!(casa.archivo.lock().unwrap().estado == Estado::EnMarcha);
        casa.archivo.lock().unwrap().parar.store(true, Ordering::Relaxed);
        let t = Instant::now();
        while casa.archivo.lock().unwrap().estado == Estado::EnMarcha {
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("cancelar: {:.2} s, quedan {} frases", t.elapsed().as_secs_f32(), casa.archivo.lock().unwrap().frases.len());
    }

    #[test]
    fn guarda_en_utf8() {
        let d = std::env::temp_dir().join(format!("tintavoz-ñ-{}.srt", std::process::id()));
        std::fs::write(&d, "viejo").unwrap();
        escribir(&d, "¿Qué tal, señor?").unwrap();
        assert_eq!(std::fs::read(&d).unwrap(), "¿Qué tal, señor?".as_bytes());
        std::fs::remove_file(&d).unwrap();
        assert!(escribir(Path::new("Z:\\no\\existe.txt"), "x").is_err());
    }
}
