//! Las notas de voz (Ogg con Opus) y los .ogg de siempre (Vorbis): Windows no abre Ogg en
//! programas como este, aunque sí trae el descodificador de Opus.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use lewton::inside_ogg::OggStreamReader;
use lewton::samples::InterleavedSamples;
use ::ogg::PacketReader;

use crate::sonido::{Fuente, Opus, Trozo};

const DANADO: &str = "El archivo está dañado.";

/// `None` si no es un Ogg.
pub fn abrir(mut f: File) -> Result<Option<Box<dyn Fuente>>, String> {
    let mut b = Vec::new();
    f.by_ref().take(512).read_to_end(&mut b).map_err(|e| e.to_string())?;
    if !b.starts_with(b"OggS") {
        return Ok(None);
    }
    let final_ = ultima_marca(&mut f).unwrap_or(0) as f64;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let f = BufReader::new(f);
    let tiene = |x: &[u8]| b.windows(x.len()).any(|v| v == x);
    if tiene(b"OpusHead") {
        Ok(Some(Box::new(Notas::abrir(f, final_)?)))
    } else if tiene(b"\x01vorbis") {
        let r = OggStreamReader::new(f).map_err(|_| DANADO)?;
        let duracion = final_ / r.ident_hdr.audio_sample_rate.max(1) as f64;
        Ok(Some(Box::new(Vorbis { r, duracion })))
    } else {
        Err("Ese .ogg lleva un tipo de sonido que no conozco. Conviértelo a MP3 y prueba otra vez.".into())
    }
}

/// La última página dice cuántas muestras hay en total.
fn ultima_marca(f: &mut File) -> Option<u64> {
    let n = f.seek(SeekFrom::End(0)).ok()?;
    f.seek(SeekFrom::Start(n.saturating_sub(128 * 1024))).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).ok()?;
    let i = b.windows(4).rposition(|v| v == b"OggS")?;
    Some(u64::from_le_bytes(b.get(i + 6..i + 14)?.try_into().ok()?)).filter(|x| *x != u64::MAX)
}

struct Notas {
    paquetes: PacketReader<BufReader<File>>,
    opus: Opus,
    serie: u32,
    /// Muestras de relleno al principio, que no se oyen.
    sobra: usize,
    /// Muestras descodificadas, y las que había al empezar según el archivo.
    van: u64,
    base: Option<u64>,
    duracion: f64,
}

impl Notas {
    fn abrir(f: BufReader<File>, final_: f64) -> Result<Notas, String> {
        let mut paquetes = PacketReader::new(f);
        let p = paquetes.read_packet().map_err(|_| DANADO)?.ok_or(DANADO)?;
        if !p.data.starts_with(b"OpusHead") || p.data.len() < 19 {
            return Err(DANADO.into());
        }
        let sobra = u16::from_le_bytes([p.data[10], p.data[11]]) as usize;
        let opus = Opus::nuevo(p.data[9].clamp(1, 8) as u32, &p.data)?;
        Ok(Notas { paquetes, opus, serie: p.stream_serial(), sobra, van: 0, base: None, duracion: (final_ - sobra as f64) / 48_000.0 })
    }
}

impl Fuente for Notas {
    fn duracion(&self) -> Option<f64> {
        Some(self.duracion)
    }

    fn siguiente(&mut self) -> Result<Option<Trozo>, String> {
        loop {
            let Some(p) = self.paquetes.read_packet().map_err(|_| DANADO)? else { return Ok(None) };
            if p.stream_serial() != self.serie || p.data.is_empty() || p.data.starts_with(b"OpusTags") {
                continue;
            }
            let mut x = self.opus.descodificar(&p.data, self.van)?;
            let antes = self.van;
            self.van += x.len() as u64;
            // La marca de la página delata los silencios que la grabadora no guardó.
            let mut cuando = None;
            if p.last_in_page() && p.absgp_page() != u64::MAX && !p.last_in_stream() {
                let base = *self.base.get_or_insert(p.absgp_page().saturating_sub(self.van));
                let falta = p.absgp_page().saturating_sub(base + self.van);
                if falta > 4_800 {
                    self.van += falta;
                    cuando = Some((antes + falta) as f64 / 48_000.0);
                }
            }
            let quitar = self.sobra.min(x.len());
            x.drain(..quitar);
            self.sobra -= quitar;
            if !x.is_empty() {
                return Ok(Some(Trozo { hz: 48_000, x, cuando }));
            }
        }
    }
}

struct Vorbis {
    r: OggStreamReader<BufReader<File>>,
    duracion: f64,
}

impl Fuente for Vorbis {
    fn duracion(&self) -> Option<f64> {
        Some(self.duracion)
    }

    fn siguiente(&mut self) -> Result<Option<Trozo>, String> {
        let Some(m) = self.r.read_dec_packet_generic::<InterleavedSamples<f32>>().map_err(|_| DANADO)? else { return Ok(None) };
        let canales = self.r.ident_hdr.audio_channels.max(1) as usize;
        let x = m.samples.chunks_exact(canales).map(|c| c.iter().sum::<f32>() / canales as f32).collect();
        Ok(Some(Trozo { hz: self.r.ident_hdr.audio_sample_rate as usize, x, cuando: None }))
    }
}
