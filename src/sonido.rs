//! El sonido de un archivo de audio o vídeo, poco a poco y en mono a 16 kHz.
//! Lo descodifica Windows (Media Foundation): no hay que instalar nada ni repartir códecs.

use std::ffi::c_void;
use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToInt64;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{GUID, HRESULT, Interface};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

use crate::bandeja::ancha;
use crate::micro::a_16k;
use crate::motor::HZ;
use crate::{mp4, ogg};

const PISTA: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const TODAS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const EL_ARCHIVO: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
/// Un hueco menor entre dos muestras es redondeo del archivo, no silencio.
const HUECO: f64 = 0.1;
/// Y uno de tantas horas es un archivo con las marcas estropeadas.
const HUECO_MAX: f64 = 6.0 * 3600.0;

/// Un trozo de sonido en mono, a la frecuencia del archivo.
pub struct Trozo {
    pub hz: usize,
    pub x: Vec<f32>,
    /// Segundo en el que suena, si el archivo lo dice.
    pub cuando: Option<f64>,
}

pub trait Fuente {
    fn duracion(&self) -> Option<f64>;
    fn siguiente(&mut self) -> Result<Option<Trozo>, String>;
}

pub struct Lector {
    fuente: Box<dyn Fuente>,
    /// Segundos, si el archivo lo dice.
    pub duracion: Option<f64>,
    cambio: Cambio,
    /// Segundos de sonido ya entregados al cambio de frecuencia.
    van: f64,
    /// Silencio que falta por entregar, y segundos del principio que hay que saltarse.
    hueco: f64,
    saltar: f64,
    /// Lo que va después del silencio.
    espera: Option<Vec<f32>>,
    guardado: Vec<f32>,
    fin: bool,
    fallo: Option<String>,
}

impl Lector {
    pub fn abrir(ruta: &Path) -> Result<Lector, String> {
        // Media Foundation confunde lo que falta con lo que no entiende: esto se mira antes.
        let abrir = || {
            File::open(ruta).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => "El archivo ya no está ahí.".to_string(),
                std::io::ErrorKind::PermissionDenied => "Windows no deja leer ese archivo.".to_string(),
                _ => format!("No se puede leer el archivo: {e}"),
            })
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let (fuente, desfase) = match ogg::abrir(abrir()?)? {
            Some(f) => (f, 0.0),
            None => (Box::new(DeWindows::abrir(ruta)?) as Box<dyn Fuente>, mp4::desfase(&mut abrir()?)),
        };
        let duracion = fuente.duracion().filter(|x| *x > 0.0);
        let hueco = if (HUECO..HUECO_MAX).contains(&desfase) { desfase } else { 0.0 };
        let saltar = if desfase < -HUECO { -desfase } else { 0.0 };
        // Las marcas del archivo no cuentan el desfase: se empieza a contar después de él.
        Ok(Lector { fuente, duracion, cambio: Cambio::nuevo(HZ), van: -hueco, hueco, saltar, espera: None, guardado: Vec::new(), fin: false, fallo: None })
    }

    /// Lo siguiente, en mono a 16 kHz. `None`: se acabó.
    pub fn leer(&mut self) -> Result<Option<Vec<f32>>, String> {
        while self.guardado.is_empty() {
            if self.hueco > 0.0 {
                // De poco en poco: un hueco largo no puede llenar la memoria.
                let s = self.hueco.min(5.0);
                self.hueco -= s;
                self.meter(&vec![0.0; (s * self.cambio.hz as f64) as usize]);
            } else if let Some(x) = self.espera.take() {
                self.meter(&x);
            } else if self.fin {
                self.cambio.meter(&[], true, &mut self.guardado);
                if self.guardado.is_empty() {
                    return self.fallo.take().map_or(Ok(None), Err);
                }
            } else if let Err(e) = self.pedir() {
                // Antes de contarlo, se entrega lo que ya estaba leído.
                self.fin = true;
                self.fallo = Some(e);
            }
        }
        Ok(Some(std::mem::take(&mut self.guardado)))
    }

    fn meter(&mut self, x: &[f32]) {
        self.van += x.len() as f64 / self.cambio.hz as f64;
        self.cambio.meter(x, false, &mut self.guardado);
    }

    fn pedir(&mut self) -> Result<(), String> {
        let Some(mut t) = self.fuente.siguiente()? else {
            self.fin = true;
            return Ok(());
        };
        if !(1_000..=768_000).contains(&t.hz) {
            return Err("El sonido de ese archivo tiene un formato que no conozco.".into());
        }
        // Puede cambiar con el archivo ya empezado (pasa con algunos AAC).
        if t.hz != self.cambio.hz {
            self.cambio.meter(&[], true, &mut self.guardado);
            self.cambio = Cambio::nuevo(t.hz);
        }
        // El sonido puede empezar más tarde que el vídeo o tener huecos: sin esto, los tiempos se corren.
        let falta = t.cuando.map_or(0.0, |c| c - self.van);
        if (HUECO..HUECO_MAX).contains(&falta) {
            self.hueco = falta;
        }
        if self.saltar > 0.0 {
            let n = ((self.saltar * t.hz as f64) as usize).min(t.x.len());
            t.x.drain(..n);
            let s = n as f64 / t.hz as f64;
            self.van += s;
            self.saltar = if t.x.is_empty() { self.saltar - s } else { 0.0 };
        }
        self.espera = Some(t.x);
        Ok(())
    }
}

type Crear = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CrearMemoria = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
type Abrir = unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> HRESULT;

/// Media Foundation se busca al usarla: en Windows N no viene, y sin ella el dictado debe abrir igual.
struct Piezas {
    tipo: Crear,
    muestra: Crear,
    memoria: CrearMemoria,
    abrir: Abrir,
}

fn piezas() -> Result<&'static Piezas, String> {
    static P: OnceLock<Option<Piezas>> = OnceLock::new();
    P.get_or_init(|| unsafe {
        let buscar = |dll: &str, f: &[u8]| {
            let d = LoadLibraryExW(ancha(dll).as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if d.is_null() { None } else { GetProcAddress(d, f.as_ptr()) }
        };
        type Suelta = unsafe extern "system" fn() -> isize;
        let arrancar = std::mem::transmute::<Suelta, unsafe extern "system" fn(u32, u32) -> HRESULT>(buscar("mfplat.dll", b"MFStartup\0")?);
        let p = Piezas {
            tipo: std::mem::transmute::<Suelta, Crear>(buscar("mfplat.dll", b"MFCreateMediaType\0")?),
            muestra: std::mem::transmute::<Suelta, Crear>(buscar("mfplat.dll", b"MFCreateSample\0")?),
            memoria: std::mem::transmute::<Suelta, CrearMemoria>(buscar("mfplat.dll", b"MFCreateMemoryBuffer\0")?),
            abrir: std::mem::transmute::<Suelta, Abrir>(buscar("mfreadwrite.dll", b"MFCreateSourceReaderFromURL\0")?),
        };
        arrancar(MF_VERSION, MFSTARTUP_FULL).is_ok().then_some(p)
    })
    .as_ref()
    .ok_or("A este Windows le faltan las funciones multimedia. En las ediciones N se añaden en Configuración > Sistema > Características opcionales: «Media Feature Pack».".into())
}

impl Piezas {
    fn tipo(&self, formato: &GUID) -> windows::core::Result<IMFMediaType> {
        unsafe {
            let mut x = std::ptr::null_mut();
            (self.tipo)(&mut x).ok()?;
            let t = IMFMediaType::from_raw(x);
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, formato)?;
            Ok(t)
        }
    }

    /// Una muestra con esos datos, o vacía con ese sitio.
    fn muestra(&self, datos: &[u8], sitio: usize) -> windows::core::Result<IMFSample> {
        unsafe {
            let (mut x, mut y) = (std::ptr::null_mut(), std::ptr::null_mut());
            (self.muestra)(&mut x).ok()?;
            let m = IMFSample::from_raw(x);
            (self.memoria)(datos.len().max(sitio) as u32, &mut y).ok()?;
            let b = IMFMediaBuffer::from_raw(y);
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(datos.as_ptr(), p, datos.len());
            b.Unlock()?;
            b.SetCurrentLength(datos.len() as u32)?;
            m.AddBuffer(&b)?;
            Ok(m)
        }
    }
}

/// La media de los canales. `decimales`: f32; si no, i16.
fn mono(m: &IMFSample, canales: usize, decimales: bool) -> windows::core::Result<Vec<f32>> {
    unsafe {
        let b = m.ConvertToContiguousBuffer()?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut n))?;
        let bytes = if n == 0 { &[] } else { std::slice::from_raw_parts(p, n as usize) };
        let mezclar = |ancho: usize, uno: fn(&[u8]) -> f32| bytes.chunks_exact(ancho * canales).map(|c| c.chunks_exact(ancho).map(uno).sum::<f32>() / canales as f32).collect();
        let x = if decimales { mezclar(4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])) } else { mezclar(2, |b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0) };
        b.Unlock()?;
        Ok(x)
    }
}

/// Todo lo que abre Windows: mp3, m4a, wav, flac, mp4, mkv…
struct DeWindows {
    lector: IMFSourceReader,
    hz: usize,
    canales: usize,
    decimales: bool,
}

impl DeWindows {
    fn abrir(ruta: &Path) -> Result<DeWindows, String> {
        let p = piezas()?;
        let url = ancha(&ruta.to_string_lossy());
        unsafe {
            let mut x = std::ptr::null_mut();
            (p.abrir)(url.as_ptr(), std::ptr::null_mut(), &mut x).ok().map_err(explicar)?;
            let lector = IMFSourceReader::from_raw(x);
            lector.SetStreamSelection(TODAS, false).map_err(explicar)?;
            lector.SetStreamSelection(PISTA, true).map_err(|_| "Ese archivo no tiene sonido.")?;
            let pedir = |formato: &GUID| lector.SetCurrentMediaType(PISTA, None, &p.tipo(formato)?);
            pedir(&MFAudioFormat_Float).or_else(|_| pedir(&MFAudioFormat_PCM)).map_err(explicar)?;
            let mut l = DeWindows { lector, hz: 0, canales: 0, decimales: true };
            l.mirar_formato()?;
            Ok(l)
        }
    }

    fn mirar_formato(&mut self) -> Result<(), String> {
        let t = unsafe { self.lector.GetCurrentMediaType(PISTA) }.map_err(explicar)?;
        let n = |k: &GUID| unsafe { t.GetUINT32(k) }.unwrap_or(0) as usize;
        self.hz = n(&MF_MT_AUDIO_SAMPLES_PER_SECOND);
        self.canales = n(&MF_MT_AUDIO_NUM_CHANNELS);
        self.decimales = unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.map_err(explicar)? == MFAudioFormat_Float;
        if self.canales == 0 || n(&MF_MT_AUDIO_BITS_PER_SAMPLE) != if self.decimales { 32 } else { 16 } {
            return Err("El sonido de ese archivo tiene un formato que no conozco.".into());
        }
        Ok(())
    }
}

impl Fuente for DeWindows {
    fn duracion(&self) -> Option<f64> {
        let v = unsafe { self.lector.GetPresentationAttribute(EL_ARCHIVO, &MF_PD_DURATION) }.ok()?;
        unsafe { PropVariantToInt64(&v) }.ok().map(|x| x as f64 / 1e7)
    }

    fn siguiente(&mut self) -> Result<Option<Trozo>, String> {
        loop {
            let (mut marcas, mut cuando, mut muestra) = (0u32, 0i64, None);
            unsafe { self.lector.ReadSample(PISTA, 0, None, Some(&mut marcas), Some(&mut cuando), Some(&mut muestra)) }.map_err(explicar)?;
            let hay = |m: MF_SOURCE_READER_FLAG| marcas & m.0 as u32 != 0;
            if hay(MF_SOURCE_READERF_ERROR) {
                return Err("El archivo está dañado.".into());
            }
            if hay(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) {
                self.mirar_formato()?;
            }
            if let Some(m) = muestra {
                let x = mono(&m, self.canales, self.decimales).map_err(explicar)?;
                return Ok(Some(Trozo { hz: self.hz, x, cuando: Some(cuando as f64 / 1e7) }));
            }
            if hay(MF_SOURCE_READERF_ENDOFSTREAM) {
                return Ok(None);
            }
        }
    }
}

/// El descodificador de Opus de Windows, paquete a paquete, a 48 kHz.
pub struct Opus {
    t: IMFTransform,
    canales: usize,
}

impl Opus {
    pub fn nuevo(canales: u32, cabecera: &[u8]) -> Result<Opus, String> {
        let p = piezas()?;
        let montar = || -> windows::core::Result<Opus> {
            unsafe {
                let t: IMFTransform = CoCreateInstance(&CLSID_MSOpusDecoder, None, CLSCTX_INPROC_SERVER)?;
                let m = p.tipo(&MFAudioFormat_Opus)?;
                m.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
                m.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, canales)?;
                m.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                m.SetBlob(&MF_MT_USER_DATA, cabecera)?;
                t.SetInputType(0, &m, 0)?;
                // Solo ofrece una salida: f32 a 48 kHz.
                let m = t.GetOutputAvailableType(0, 0)?;
                let canales = m.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?.max(1) as usize;
                if m.GetGUID(&MF_MT_SUBTYPE)? != MFAudioFormat_Float || m.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? != 48_000 {
                    return Err(MF_E_INVALIDMEDIATYPE.into());
                }
                t.SetOutputType(0, &m, 0)?;
                Ok(Opus { t, canales })
            }
        };
        montar().map_err(|e| format!("Windows no ha podido abrir la nota de voz. ({:#010x})", e.code().0))
    }

    /// `van`: muestras que lleva el archivo; sin hora, Windows no lo acepta.
    pub fn descodificar(&mut self, paquete: &[u8], van: u64) -> Result<Vec<f32>, String> {
        let p = piezas()?;
        let hacer = || -> windows::core::Result<Vec<f32>> {
            unsafe {
                let m = p.muestra(paquete, 0)?;
                m.SetSampleTime((van * 10_000 / 48) as i64)?;
                self.t.ProcessInput(0, &m, 0)?;
                let mut x = Vec::new();
                loop {
                    // Un paquete lleva como mucho 120 ms, pero el descodificador puede pedir más sitio.
                    let sitio = self.t.GetOutputStreamInfo(0)?.cbSize as usize;
                    let hueco = p.muestra(&[], sitio.max(5_760 * 4 * self.canales))?;
                    let mut s = [MFT_OUTPUT_DATA_BUFFER { pSample: std::mem::ManuallyDrop::new(Some(hueco)), ..Default::default() }];
                    let r = self.t.ProcessOutput(0, &mut s, &mut 0);
                    let m = std::mem::ManuallyDrop::take(&mut s[0].pSample);
                    drop(std::mem::ManuallyDrop::take(&mut s[0].pEvents));
                    match (r, m) {
                        (Ok(()), Some(m)) => x.extend(mono(&m, self.canales, true)?),
                        (Err(e), _) if e.code() != MF_E_TRANSFORM_NEED_MORE_INPUT => return Err(e),
                        _ => return Ok(x),
                    }
                }
            }
        };
        hacer().map_err(explicar)
    }
}

/// Cambia la frecuencia por bloques, con un segundo de más a cada lado para que no se noten las uniones.
struct Cambio {
    hz: usize,
    x: Vec<f32>,
}

const BLOQUE: usize = 5;

impl Cambio {
    fn nuevo(hz: usize) -> Cambio {
        Cambio { hz, x: vec![0.0; hz] }
    }

    fn meter(&mut self, x: &[f32], fin: bool, salida: &mut Vec<f32>) {
        self.x.extend_from_slice(x);
        while self.x.len() >= (BLOQUE + 2) * self.hz {
            let y = a_16k(&self.x[..(BLOQUE + 2) * self.hz], self.hz);
            salida.extend_from_slice(&y[HZ..(BLOQUE + 1) * HZ]);
            self.x.drain(..BLOQUE * self.hz);
        }
        if fin && self.x.len() > self.hz {
            salida.extend_from_slice(&a_16k(&self.x, self.hz)[HZ..]);
            self.x.truncate(self.hz);
        }
    }
}

fn explicar(e: windows::core::Error) -> String {
    match e.code() {
        MF_E_INVALIDSTREAMNUMBER => "Ese archivo no tiene sonido.".into(),
        MF_E_INVALIDMEDIATYPE | MF_E_TOPO_CODEC_NOT_FOUND => "Este Windows no trae lo necesario para leer el sonido de ese archivo. Conviértelo a MP3 o M4A y prueba otra vez.".into(),
        // 0xC00D son los fallos propios de Media Foundation: el archivo no se entiende.
        c if (c.0 as u32) >> 16 == 0xC00D => "No reconozco ese archivo: o no es de audio o vídeo, o está dañado.".into(),
        c => format!("Windows no ha podido leer ese archivo. ({:#010x})", c.0),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tono(f: f64, hz: usize, s: f64) -> Vec<f32> {
        (0..(hz as f64 * s) as usize).map(|i| (i as f64 * f * std::f64::consts::TAU / hz as f64).sin() as f32 * 0.5).collect()
    }

    #[test]
    fn por_bloques_suena_igual_que_de_una_vez() {
        for hz in [8_000, 16_000, 44_100, 48_000] {
            let x = tono(440.0, hz, 17.3);
            let (mut c, mut y) = (Cambio::nuevo(hz), Vec::new());
            x.chunks(1_237).for_each(|t| c.meter(t, false, &mut y));
            c.meter(&[], true, &mut y);
            let de_una = a_16k(&x, hz);
            assert!(y.len().abs_diff(de_una.len()) <= 1, "{hz}: {} y {}", y.len(), de_una.len());
            assert!(y.iter().zip(&de_una).all(|(a, b)| (a - b).abs() < 1e-3), "{hz}");
            c.meter(&[], true, &mut y);
            assert!(y.len().abs_diff(de_una.len()) <= 1, "acabar dos veces no repite nada");
        }
    }

    /// Lee archivos de verdad: TINTAVOZ_ARCHIVOS=a.mp4;b.mp3 cargo test --release lee_archivos -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lee_archivos() {
        for ruta in std::env::var("TINTAVOZ_ARCHIVOS").unwrap().split(';') {
            let t = std::time::Instant::now();
            let nombre = Path::new(ruta).file_name().unwrap().to_string_lossy().to_string();
            match Lector::abrir(Path::new(ruta)) {
                Err(e) => println!("{nombre}: NO ABRE: {e}"),
                Ok(mut l) => {
                    let (mut n, mut primero, mut suma) = (0usize, None, 0f64);
                    let fin = loop {
                        match l.leer() {
                            Ok(Some(x)) => {
                                primero = primero.or(x.iter().position(|x| x.abs() > 0.02).map(|i| (n + i) as f64 / HZ as f64));
                                suma += x.iter().map(|x| (x * x) as f64).sum::<f64>();
                                n += x.len();
                            }
                            Ok(None) => break "bien".to_string(),
                            Err(e) => break e,
                        }
                    };
                    println!("{nombre}: dice {:?}, leídos {:.3} s, voz desde {primero:?}, rms {:.4}, {} Hz en {:.2} s: {fin}", l.duracion, n as f64 / HZ as f64, (suma / n.max(1) as f64).sqrt(), l.cambio.hz, t.elapsed().as_secs_f32());
                }
            }
        }
    }
}
