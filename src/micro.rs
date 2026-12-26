//! El micrófono. Solo está abierto mientras dictas.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

use crate::motor::HZ;

#[derive(Default)]
pub struct Senal {
    /// Volumen de ahora (bits de f32), para dibujarlo.
    pub nivel: AtomicU32,
    /// Ya entra sonido: hasta entonces no conviene hablar.
    pub entra: AtomicBool,
    pub rota: AtomicBool,
}

pub struct Micro {
    _corriente: cpal::Stream,
    datos: Arc<Mutex<Vec<f32>>>,
    hz: u32,
}

/// (identificador, nombre) de cada micrófono.
pub fn lista() -> Vec<(String, String)> {
    let Ok(d) = cpal::default_host().input_devices() else { return Vec::new() };
    d.filter_map(|d| Some((d.id().ok()?.to_string(), d.description().ok()?.name().to_string()))).collect()
}

impl Micro {
    pub fn abrir(elegido: Option<&str>, senal: Arc<Senal>) -> Result<Micro, String> {
        let casa = cpal::default_host();
        // Si el elegido no está conectado, vale el predeterminado.
        let aparato = elegido
            .and_then(|id| casa.input_devices().ok()?.find(|d| d.id().is_ok_and(|x| x.to_string() == id)))
            .or_else(|| casa.default_input_device())
            .ok_or("No hay ningún micrófono conectado.")?;
        let conf = aparato.default_input_config().map_err(|e| format!("El micrófono no responde: {e}"))?;
        senal.nivel.store(0, Ordering::Relaxed);
        senal.entra.store(false, Ordering::Relaxed);
        senal.rota.store(false, Ordering::Relaxed);
        let datos = Arc::new(Mutex::new(Vec::with_capacity(conf.sample_rate() as usize * 60)));
        // En el formato propio del aparato: algunos controladores dan silencio en otro.
        let c = match conf.sample_format() {
            SampleFormat::I16 => corriente::<i16>(&aparato, &conf, &datos, &senal),
            SampleFormat::I32 => corriente::<i32>(&aparato, &conf, &datos, &senal),
            SampleFormat::U8 => corriente::<u8>(&aparato, &conf, &datos, &senal),
            SampleFormat::F32 => corriente::<f32>(&aparato, &conf, &datos, &senal),
            otro => return Err(format!("El micrófono usa un formato que no conozco: {otro}")),
        }
        .map_err(|e| format!("No se pudo abrir el micrófono. Mira en Configuración de Windows > Privacidad > Micrófono si está permitido. ({e})"))?;
        c.play().map_err(|e| format!("El micrófono no arranca: {e}"))?;
        Ok(Micro { _corriente: c, datos, hz: conf.sample_rate() })
    }

    /// Cierra el micrófono y devuelve lo grabado en mono a 16 kHz.
    pub fn cerrar(self) -> Vec<f32> {
        let Micro { _corriente, datos, hz } = self;
        drop(_corriente);
        let x = std::mem::take(&mut *datos.lock().unwrap());
        a_16k(&x, hz as usize)
    }
}

fn corriente<T>(aparato: &cpal::Device, conf: &cpal::SupportedStreamConfig, datos: &Arc<Mutex<Vec<f32>>>, senal: &Arc<Senal>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let canales = conf.channels().max(1) as usize;
    let (datos, senal, senal2) = (datos.clone(), senal.clone(), senal.clone());
    aparato.build_input_stream(
        conf.config(),
        move |x: &[T], _: &_| {
            let mut suma = 0f32;
            let mut d = datos.lock().unwrap();
            for marco in x.chunks_exact(canales) {
                // El canal más fuerte: en muchos micrófonos USB el otro va vacío.
                let v = marco.iter().map(|s| f32::from_sample(*s)).fold(0f32, |m, s| if s.abs() > m.abs() { s } else { m });
                suma += v * v;
                d.push(v);
            }
            let rms = (suma / (x.len() / canales).max(1) as f32).sqrt();
            senal.nivel.store(rms.to_bits(), Ordering::Relaxed);
            senal.entra.store(true, Ordering::Relaxed);
        },
        move |e: cpal::Error| {
            if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged) {
                senal2.rota.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

/// Cambia la frecuencia con un filtro que quita lo que no cabe en 16 kHz.
pub fn a_16k(x: &[f32], hz: usize) -> Vec<f32> {
    if hz == HZ || x.is_empty() {
        return x.to_vec();
    }
    let razon = hz as f64 / HZ as f64;
    let corte = (1.0 / razon).min(1.0) * 0.95;
    let medio = (16.0 / corte).ceil() as isize;
    // La posición se repite cada pocas muestras, así que el filtro se calcula una sola vez por fase.
    let mcd = |mut a: usize, mut b: usize| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let fases = HZ / mcd(hz, HZ);
    let filtros: Vec<Vec<f32>> = (0..fases)
        .map(|f| {
            let resto = (f as f64 * razon).fract();
            let mut p: Vec<f64> = (-medio..=medio)
                .map(|k| {
                    let d = k as f64 - resto;
                    let a = std::f64::consts::PI * d * corte;
                    let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                    let v = (d / (medio + 1) as f64).clamp(-1.0, 1.0);
                    sinc * (0.5 + 0.5 * (std::f64::consts::PI * v).cos())
                })
                .collect();
            let s: f64 = p.iter().sum();
            p.iter_mut().for_each(|x| *x /= s);
            p.into_iter().map(|x| x as f32).collect()
        })
        .collect();
    let n = (x.len() as f64 / razon) as usize;
    (0..n)
        .map(|i| {
            let centro = (i * hz / HZ) as isize;
            filtros[i % fases].iter().enumerate().map(|(k, p)| p * x.get((centro + k as isize - medio) as usize).copied().unwrap_or(0.0)).sum()
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum Oido {
    Voz,
    Callado,
    /// Ceros exactos: el controlador o la privacidad de Windows lo están tapando.
    Mudo,
}

pub fn escuchar(voz: &[f32]) -> Oido {
    if voz.iter().all(|x| x.abs() < 1e-7) {
        return Oido::Mudo;
    }
    let fuerte = voz.chunks(HZ / 20).map(|v| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()).fold(0f32, f32::max);
    if fuerte < 0.0015 { Oido::Callado } else { Oido::Voz }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tono(f: f64, hz: usize, s: f64) -> Vec<f32> {
        (0..(hz as f64 * s) as usize).map(|i| (i as f64 * f * std::f64::consts::TAU / hz as f64).sin() as f32).collect()
    }

    #[test]
    fn cambia_la_frecuencia_sin_deformar() {
        for hz in [44_100, 48_000, 8_000, 96_000] {
            let y = a_16k(&tono(1000.0, hz, 1.0), hz);
            assert!((y.len() as i64 - 16_000).abs() <= 1, "{hz}");
            let ideal = tono(1000.0, HZ, 1.0);
            let peor = (500..15_000).map(|i| (y[i] - ideal[i]).abs()).fold(0f32, f32::max);
            assert!(peor < 0.01, "{hz}: {peor}");
        }
        // Lo que está por encima de 8 kHz no se cuela.
        let y = a_16k(&tono(11_000.0, 48_000, 1.0), 48_000);
        assert!(y[500..15_000].iter().all(|x| x.abs() < 0.01));
    }

    #[test]
    fn distingue_voz_silencio_y_mudo() {
        assert_eq!(escuchar(&[0.0; 16_000]), Oido::Mudo);
        assert_eq!(escuchar(&[0.0003; 16_000]), Oido::Callado);
        assert_eq!(escuchar(&tono(200.0, HZ, 1.0)), Oido::Voz);
        assert_eq!(escuchar(&[]), Oido::Mudo);
    }
}
