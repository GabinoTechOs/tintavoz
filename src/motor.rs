//! El motor de voz: Parakeet TDT 0.6B v3 en formato ONNX, en el procesador.

use std::path::Path;

use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::{Tensor, TensorRef};

use crate::frases::Palabra;

pub const HZ: usize = 16_000;
/// Trozo más largo que se pasa de una vez, y desde dónde se busca un silencio para cortar.
const TROZO: usize = 45 * HZ;
const TROZO_MIN: usize = 25 * HZ;
/// Fichas seguidas en el mismo instante antes de avanzar a la fuerza.
const MAX_SEGUIDAS: usize = 10;
/// Silencio que se añade delante de cada trozo.
const MARGEN: usize = HZ / 5;
/// Lo que avanza el modelo en cada paso, en segundos.
const PASO: f64 = 0.08;
const CAPAS: usize = 2;
const ANCHO: usize = 640;

/// Lo que sale del modelo: qué ficha y en qué pasos suena.
struct Ficha {
    cual: usize,
    desde: usize,
    hasta: usize,
}

pub struct Motor {
    mel: Session,
    oido: Session,
    boca: Session,
    vocabulario: Vec<String>,
    /// Fichas que se pueden escribir en español.
    vale: Vec<bool>,
    vacia: usize,
}

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

impl Motor {
    pub fn cargar(carpeta: &Path) -> Result<Motor, String> {
        let vocabulario = leer_vocabulario(&std::fs::read_to_string(carpeta.join("vocab.txt")).map_err(e)?);
        let vacia = vocabulario.iter().position(|x| x == "<blk>").ok_or("El vocabulario del modelo no es válido.")?;
        let entorno = ort::init().with_name("tintavoz").with_telemetry(false).build().map_err(e)?;
        let hilos = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 8));
        let abrir = |nombre: &str, hilos: usize| -> Result<Session, String> {
            Session::builder(&entorno)
                .map_err(e)?
                .with_optimization_level(GraphOptimizationLevel::All)
                .map_err(e)?
                .with_intra_threads(hilos)
                .map_err(e)?
                .commit_from_file(carpeta.join(nombre))
                .map_err(e)
        };
        Ok(Motor {
            mel: abrir("nemo128.onnx", 1)?,
            oido: abrir("encoder-model.int8.onnx", hilos)?,
            boca: abrir("decoder_joint-model.int8.onnx", 1)?,
            vale: vocabulario.iter().map(|f| en_espanol(f)).collect(),
            vocabulario,
            vacia,
        })
    }

    /// `voz` en mono a 16 kHz.
    pub fn transcribir(&mut self, voz: &[f32]) -> Result<String, String> {
        let mut partes = Vec::new();
        for trozo in trocear(voz) {
            let t = unir(self.trozo(trozo)?.iter().map(|f| self.vocabulario[f.cual].as_str()));
            if !t.is_empty() {
                partes.push(t);
            }
        }
        Ok(partes.join(" "))
    }

    /// Las palabras de un solo trozo con su tiempo, contado desde el principio del trozo.
    pub fn palabras(&mut self, voz: &[f32]) -> Result<Vec<Palabra>, String> {
        if voz.len() < HZ / 10 {
            return Ok(Vec::new());
        }
        let fichas = self.trozo(voz)?;
        Ok(palabras(fichas.iter().map(|f| (self.vocabulario[f.cual].as_str(), f.desde, f.hasta)), voz.len() as f64 / HZ as f64))
    }

    fn trozo(&mut self, voz: &[f32]) -> Result<Vec<Ficha>, String> {
        // Un margen de silencio: el modelo pierde menos la primera y la última palabra.
        let mut con_margen = vec![0f32; MARGEN];
        con_margen.extend(voz);
        con_margen.resize(con_margen.len() + HZ * 2 / 5, 0.0);
        let n = con_margen.len();
        let mel = self
            .mel
            .run(ort::inputs! {
                "waveforms" => Tensor::from_array(([1, n], con_margen)).map_err(e)?,
                "waveforms_lens" => Tensor::from_array(([1], vec![n as i64])).map_err(e)?,
            })
            .map_err(e)?;
        let oido = self
            .oido
            .run(ort::inputs! {
                "audio_signal" => &mel["features"],
                "length" => &mel["features_lens"],
            })
            .map_err(e)?;
        let (forma, datos) = oido["outputs"].try_extract_tensor::<f32>().map_err(e)?;
        let (alto, pasos) = (forma[1] as usize, forma[2] as usize);
        let (_, largos) = oido["encoded_lengths"].try_extract_tensor::<i64>().map_err(e)?;
        let pasos_utiles = (largos[0] as usize).min(pasos);

        let mut h = vec![0f32; CAPAS * ANCHO];
        let mut c = vec![0f32; CAPAS * ANCHO];
        let mut fichas: Vec<Ficha> = Vec::new();
        let (mut t, mut seguidas) = (0, 0);
        let mut marco = vec![0f32; alto];
        while t < pasos_utiles {
            for (i, x) in marco.iter_mut().enumerate() {
                *x = datos[i * pasos + t];
            }
            let anterior = fichas.last().map_or(self.vacia, |f| f.cual) as i32;
            let salida = self
                .boca
                .run(ort::inputs! {
                    "encoder_outputs" => TensorRef::from_array_view(([1, alto, 1], &marco[..])).map_err(e)?,
                    "targets" => Tensor::from_array(([1, 1], vec![anterior])).map_err(e)?,
                    "target_length" => Tensor::from_array(([1], vec![1i32])).map_err(e)?,
                    "input_states_1" => TensorRef::from_array_view(([CAPAS, 1, ANCHO], &h[..])).map_err(e)?,
                    "input_states_2" => TensorRef::from_array_view(([CAPAS, 1, ANCHO], &c[..])).map_err(e)?,
                })
                .map_err(e)?;
            let (_, notas) = salida["outputs"].try_extract_tensor::<f32>().map_err(e)?;
            if notas.len() <= self.vocabulario.len() {
                return Err("El modelo no tiene la forma esperada.".into());
            }
            let ficha = mejor(&notas[..self.vocabulario.len()], &self.vale);
            let salto = mayor(&notas[self.vocabulario.len()..]);
            if ficha != self.vacia {
                h.copy_from_slice(salida["output_states_1"].try_extract_tensor::<f32>().map_err(e)?.1);
                c.copy_from_slice(salida["output_states_2"].try_extract_tensor::<f32>().map_err(e)?.1);
                fichas.push(Ficha { cual: ficha, desde: t, hasta: t + salto.max(1) });
                seguidas += 1;
            }
            if salto > 0 {
                t += salto;
                seguidas = 0;
            } else if ficha == self.vacia || seguidas >= MAX_SEGUIDAS {
                t += 1;
                seguidas = 0;
            }
        }
        Ok(fichas)
    }
}

/// El modelo sabe 25 idiomas y con una palabra suelta puede irse a otro: "okey" salía "Окей".
/// Solo se admiten las letras del español y del inglés, que aparece en nombres y marcas.
fn en_espanol(ficha: &str) -> bool {
    ficha.chars().all(|c| !c.is_alphabetic() || c.is_ascii_alphabetic() || "áéíóúüñçªºÁÉÍÓÚÜÑÇ".contains(c))
}

fn mejor(notas: &[f32], vale: &[bool]) -> usize {
    (0..notas.len()).filter(|i| vale[*i]).max_by(|a, b| notas[*a].total_cmp(&notas[*b])).unwrap_or(0)
}

fn mayor(x: &[f32]) -> usize {
    (0..x.len()).fold(0, |m, i| if x[i] > x[m] { i } else { m })
}

fn leer_vocabulario(texto: &str) -> Vec<String> {
    texto.lines().filter_map(|l| l.rsplit_once(' ')).map(|(ficha, _)| ficha.to_string()).collect()
}

/// Junta las fichas: "▁" es un espacio, y las que van entre <> no son texto.
fn unir<'a>(fichas: impl Iterator<Item = &'a str>) -> String {
    fichas.filter(|f| !(f.starts_with('<') && f.ends_with('>'))).collect::<String>().replace('▁', " ").trim().to_string()
}

/// Agrupa las fichas en palabras: cada "▁" empieza una.
fn palabras<'a>(fichas: impl Iterator<Item = (&'a str, usize, usize)>, dura: f64) -> Vec<Palabra> {
    let segundo = |paso: usize| (paso as f64 * PASO - MARGEN as f64 / HZ as f64).clamp(0.0, dura);
    let mut v: Vec<Palabra> = Vec::new();
    for (f, desde, hasta) in fichas.filter(|f| !(f.0.starts_with('<') && f.0.ends_with('>'))) {
        let t = f.trim_start_matches('▁');
        if f.starts_with('▁') || v.is_empty() {
            v.push(Palabra { texto: String::new(), desde: segundo(desde), hasta: segundo(hasta) });
        }
        let p = v.last_mut().unwrap();
        // El punto y la coma salen cuando ya hay silencio: no alargan la palabra.
        if t.chars().any(char::is_alphanumeric) {
            if !p.texto.chars().any(char::is_alphanumeric) {
                p.desde = segundo(desde);
            }
            p.hasta = segundo(hasta);
        }
        p.texto.push_str(t);
    }
    v.retain(|p| !p.texto.is_empty());
    v
}

/// Parte lo muy largo por el momento más callado, para no cortar palabras.
fn trocear(voz: &[f32]) -> Vec<&[f32]> {
    let mut partes = Vec::new();
    let mut resto = voz;
    while resto.len() > TROZO {
        let (a, b) = resto.split_at(corte(resto, TROZO_MIN, TROZO));
        partes.push(a);
        resto = b;
    }
    // Menos de una décima no lleva palabras.
    if resto.len() >= HZ / 10 {
        partes.push(resto);
    }
    partes
}

/// El momento más callado entre esos dos.
pub fn corte(voz: &[f32], desde: usize, hasta: usize) -> usize {
    let ventana = HZ / 5;
    let energia = |i: usize| voz[i..i + ventana].iter().map(|x| x * x).sum::<f32>();
    let sitio = (desde..hasta - ventana).step_by(ventana / 4).min_by(|a, b| energia(*a).total_cmp(&energia(*b)));
    sitio.unwrap_or(hasta - ventana) + ventana / 2
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn une_fichas() {
        assert_eq!(unir(["▁Ho", "la", ",", "▁mun", "do", "<unk>", "."].into_iter()), "Hola, mundo.");
    }

    #[test]
    fn tiempos_de_las_palabras() {
        let f = [("▁Ho", 5, 7), ("la", 7, 9), (",", 14, 15), ("▁", 20, 21), ("¿", 21, 22), ("qué", 22, 24), ("<unk>", 24, 25), ("?", 30, 31)];
        let p = palabras(f.into_iter(), 10.0);
        assert_eq!(p.iter().map(|p| p.texto.as_str()).collect::<Vec<_>>(), ["Hola,", "¿qué?"]);
        let cerca = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        cerca(p[0].desde, 0.2);
        cerca(p[0].hasta, 0.52);
        cerca(p[1].desde, 1.56);
        cerca(p[1].hasta, 1.72);
        // El margen de delante no da tiempos negativos, ni el de detrás se pasa.
        let p = palabras([("▁a", 0, 1), ("▁b", 100, 200)].into_iter(), 3.0);
        assert_eq!((p[0].desde, p[1].hasta), (0.0, 3.0));
    }

    #[test]
    fn solo_letras_del_espanol() {
        for f in ["▁Ok", "ñ", "ción", "¿", "€", "5", "<blk>", "▁"] {
            assert!(en_espanol(f), "{f}");
        }
        for f in ["О", "▁кей", "λ", "ł", "ß", "ø", "ě"] {
            assert!(!en_espanol(f), "{f}");
        }
        assert_eq!(mejor(&[1.0, 9.0, 3.0], &[true, false, true]), 2);
    }

    #[test]
    fn vocabulario() {
        assert_eq!(leer_vocabulario("<unk> 0\n▁a 1\n<blk> 2\n"), ["<unk>", "▁a", "<blk>"]);
    }

    #[test]
    fn corta_en_el_silencio_sin_perder_nada() {
        let mut voz = vec![0.3f32; 100 * HZ];
        voz[30 * HZ..31 * HZ].fill(0.0);
        let p = trocear(&voz);
        assert_eq!(p.iter().map(|x| x.len()).sum::<usize>(), voz.len());
        assert!(p.iter().all(|x| x.len() <= TROZO));
        assert!((30 * HZ..=31 * HZ).contains(&p[0].len()));
        assert!(trocear(&[0.1; 100]).is_empty());
    }

    /// Con el modelo de verdad: TINTAVOZ_WAV=a.wav;b.wav cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn transcribe_de_verdad() {
        let t = std::time::Instant::now();
        let mut m = Motor::cargar(&crate::modelo::carpeta()).unwrap();
        println!("cargar: {:.2} s", t.elapsed().as_secs_f32());
        for ruta in std::env::var("TINTAVOZ_WAV").unwrap().split(';') {
            let mut w = hound::WavReader::open(ruta).unwrap();
            let (hz, canales) = (w.spec().sample_rate as usize, w.spec().channels as usize);
            let x: Vec<f32> = w.samples::<i16>().step_by(canales).map(|s| s.unwrap() as f32 / 32768.0).collect();
            let voz = crate::micro::a_16k(&x, hz);
            let t = std::time::Instant::now();
            let r = m.transcribir(&voz).unwrap();
            println!("{ruta}: {:.1} s de voz en {:.2} s\n  {r}", voz.len() as f32 / HZ as f32, t.elapsed().as_secs_f32());
        }
    }
}
