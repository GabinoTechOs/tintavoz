//! Cuánto se adelanta o se atrasa el sonido en un MP4. Windows no mira esa parte del archivo
//! (la lista de edición) y en vídeos recortados los tiempos saldrían corridos.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// Segundos que hay que retrasar (o adelantar, si es negativo) la pista de sonido.
pub fn desfase(f: &mut File) -> f64 {
    moov(f).and_then(|m| medir(&m)).filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn moov(f: &mut File) -> Option<Vec<u8>> {
    let mut sitio = 0;
    // Un MP4 normal tiene menos de diez cajas arriba; los troceados, miles, pero moov va al principio.
    for _ in 0..200 {
        f.seek(SeekFrom::Start(sitio)).ok()?;
        let mut c = [0u8; 16];
        f.read_exact(&mut c[..8]).ok()?;
        let (mut largo, mut cabeza) = (u32::from_be_bytes(c[..4].try_into().unwrap()) as u64, 8);
        if largo == 1 {
            f.read_exact(&mut c[8..]).ok()?;
            (largo, cabeza) = (u64::from_be_bytes(c[8..].try_into().unwrap()), 16);
        }
        if largo < cabeza {
            return None;
        }
        if &c[4..8] == b"moov" {
            let mut m = Vec::new();
            f.take((largo - cabeza).min(64 << 20)).read_to_end(&mut m).ok()?;
            return Some(m);
        }
        sitio = sitio.checked_add(largo)?;
    }
    None
}

/// Las cajas de dentro con ese nombre.
fn cajas<'a>(mut b: &'a [u8], nombre: &'a [u8; 4]) -> impl Iterator<Item = &'a [u8]> {
    std::iter::from_fn(move || {
        while b.len() >= 8 {
            let largo = u32::from_be_bytes(b[..4].try_into().unwrap()) as usize;
            if largo < 8 || largo > b.len() {
                return None;
            }
            let (caja, resto) = b.split_at(largo);
            b = resto;
            if &caja[4..8] == nombre {
                return Some(&caja[8..]);
            }
        }
        None
    })
}

fn entero(b: &[u8], i: usize, n: usize) -> Option<i64> {
    let v = b.get(i..i + n)?;
    Some(if n == 8 { i64::from_be_bytes(v.try_into().ok()?) } else { i32::from_be_bytes(v.try_into().ok()?) as i64 })
}

/// La escala de `mvhd` y `mdhd`: cuántas partes tiene un segundo.
fn escala(b: &[u8]) -> Option<f64> {
    entero(b, if *b.first()? == 1 { 20 } else { 12 }, 4).filter(|x| *x > 0).map(|x| x as f64)
}

fn medir(moov: &[u8]) -> Option<f64> {
    let general = escala(cajas(moov, b"mvhd").next()?)?;
    let pista = cajas(moov, b"trak").find(|t| cajas(t, b"mdia").any(|m| cajas(m, b"hdlr").any(|h| h.get(8..12) == Some(b"soun"))))?;
    let propia = escala(cajas(cajas(pista, b"mdia").next()?, b"mdhd").next()?)?;
    let lista = cajas(cajas(pista, b"edts").next()?, b"elst").next()?;
    let ancho = if *lista.first()? == 1 { 8 } else { 4 };
    let mut espera = 0.0;
    for i in 0..entero(lista, 4, 4)?.clamp(0, 100) as usize {
        let sitio = 8 + i * (ancho * 2 + 4);
        let (dura, desde) = (entero(lista, sitio, ancho)?, entero(lista, sitio + ancho, ancho)?);
        if desde >= 0 {
            return Some(espera - desde as f64 / propia);
        }
        // Un tramo vacío: el sonido empieza más tarde.
        espera += dura as f64 / general;
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &[u8; 4], dentro: &[u8]) -> Vec<u8> {
        [&(dentro.len() as u32 + 8).to_be_bytes()[..], nombre, dentro].concat()
    }

    fn pista(tipo: &[u8; 4], tramos: &[(i32, i32)]) -> Vec<u8> {
        let hz = [&[0; 12][..], &48_000i32.to_be_bytes()].concat();
        let lista: Vec<u8> = tramos.iter().flat_map(|t| [t.0, t.1, 0x10000]).flat_map(i32::to_be_bytes).collect();
        let lista = [&[0; 4][..], &(tramos.len() as i32).to_be_bytes(), &lista].concat();
        let media = [caja(b"mdhd", &hz), caja(b"hdlr", &[&[0; 8][..], tipo].concat())].concat();
        caja(b"trak", &[caja(b"edts", &caja(b"elst", &lista)), caja(b"mdia", &media)].concat())
    }

    #[test]
    fn mide_el_desfase_del_sonido() {
        let mvhd = caja(b"mvhd", &[&[0; 12][..], &1000i32.to_be_bytes()].concat());
        let con = |t: &[(i32, i32)]| medir(&[mvhd.clone(), pista(b"vide", &[(9000, -1), (1, 0)]), pista(b"soun", t)].concat());
        assert_eq!(con(&[(3000, -1), (76_000, 0)]), Some(3.0));
        assert_eq!(con(&[(76_000, 48_000)]), Some(-1.0));
        assert_eq!(con(&[(76_000, 0)]), Some(0.0));
        assert_eq!(con(&[]), None);
        assert_eq!(medir(&mvhd), None);
        assert_eq!(medir(&[0, 0, 0, 200, b'm', b'v', b'h', b'd']), None);
    }
}
