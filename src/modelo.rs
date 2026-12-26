//! El modelo de voz en disco: qué archivos son, si están enteros y cómo se bajan.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sha2::{Digest, Sha256};

/// Una versión fija, para que lo bajado sea siempre lo mismo que se probó.
const BASE: &str = "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/14bad591109f9512ad41f964d38c55b3c5d4a67e/";
/// El vocabulario va sin huella porque su origen no la publica; el motor comprueba que sirve.
const ARCHIVOS: [(&str, &str); 4] = [
    ("vocab.txt", ""),
    ("nemo128.onnx", "52a876971ab68a567d3654ae5790234601146ca2808381204e00fdc5b99a3c07"),
    ("decoder_joint-model.int8.onnx", "4a4a463225c6fb65618ce2d26b4a38e825a372a170b7dcbc1cd23a3e6d6dc5b0"),
    ("encoder-model.int8.onnx", "9aae7296cc0207f48dab8f983a8a359ec21cf7bdc224d0e70af1a817681cc441"),
];
/// Bytes en total, para la barra.
pub const TOTAL: u64 = 660_100_000;

#[derive(Default)]
pub struct Descarga {
    pub hecho: AtomicU64,
    pub en_marcha: AtomicBool,
    pub parar: AtomicBool,
}

pub fn carpeta() -> PathBuf {
    crate::ajustes::carpeta().join("modelos").join("parakeet-tdt-0.6b-v3-int8")
}

pub fn esta() -> bool {
    ARCHIVOS.iter().all(|(n, _)| carpeta().join(n).is_file())
}

pub fn bajar(d: &Descarga) -> Result<(), String> {
    let carpeta = carpeta();
    fs::create_dir_all(&carpeta).map_err(|e| format!("No se pudo crear la carpeta del modelo: {e}"))?;
    let mut antes = 0;
    for (nombre, huella) in ARCHIVOS {
        let destino = carpeta.join(nombre);
        if !destino.is_file() {
            uno(&format!("{BASE}{nombre}"), &destino, huella, antes, d)?;
        }
        antes += fs::metadata(&destino).map_or(0, |m| m.len());
        d.hecho.store(antes, Ordering::Relaxed);
    }
    Ok(())
}

/// Baja a un archivo aparte, sigue donde se quedó y solo le da su nombre si está entero.
fn uno(url: &str, destino: &Path, huella: &str, antes: u64, d: &Descarga) -> Result<(), String> {
    let red = |e: &dyn std::fmt::Display| format!("Se cortó la descarga: {e}. Pulsa otra vez para seguir donde se quedó.");
    let disco = |e: std::io::Error| format!("No se pudo guardar el modelo: {e}");
    let parte = destino.with_extension("parte");
    let mut ya = fs::metadata(&parte).map_or(0, |m| m.len());
    let mut pedido = ureq::get(url);
    if ya > 0 {
        pedido = pedido.header("Range", format!("bytes={ya}-"));
    }
    let respuesta = match pedido.call() {
        // Ya estaba entero, solo faltaba comprobarlo.
        Err(ureq::Error::StatusCode(416)) => None,
        r => Some(r.map_err(|e| red(&e))?),
    };
    if let Some(r) = respuesta {
        if r.status().as_u16() != 206 {
            ya = 0;
        }
        let falta: Option<u64> = r.headers().get("content-length").and_then(|x| x.to_str().ok()?.parse().ok());
        let mut f = OpenOptions::new().create(true).write(true).append(ya > 0).truncate(ya == 0).open(&parte).map_err(disco)?;
        let mut cuerpo = r.into_body().into_reader();
        let mut trozo = vec![0u8; 256 * 1024];
        let mut n = 0u64;
        loop {
            if d.parar.load(Ordering::Relaxed) {
                return Err("Descarga en pausa.".into());
            }
            let k = cuerpo.read(&mut trozo).map_err(|e| red(&e))?;
            if k == 0 {
                break;
            }
            f.write_all(&trozo[..k]).map_err(disco)?;
            n += k as u64;
            d.hecho.store(antes + ya + n, Ordering::Relaxed);
        }
        f.sync_all().map_err(disco)?;
        if falta.is_some_and(|x| x != n) {
            return Err(red(&"llegó incompleta"));
        }
    }
    if !huella.is_empty() && calcular(&parte).map_err(disco)? != huella {
        let _ = fs::remove_file(&parte);
        return Err("El archivo llegó dañado y lo he descartado. Prueba otra vez.".into());
    }
    fs::rename(&parte, destino).map_err(disco)
}

fn calcular(ruta: &Path) -> std::io::Result<String> {
    let mut f = File::open(ruta)?;
    let mut h = Sha256::new();
    let mut trozo = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut trozo)?;
        if n == 0 {
            return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        h.update(&trozo[..n]);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::net::TcpListener;

    /// Servidor de mentira que entiende "Range"; la primera vez corta a la mitad.
    fn servidor(datos: &'static [u8], veces: usize) -> String {
        let s = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", s.local_addr().unwrap());
        std::thread::spawn(move || {
            for v in 0..veces {
                let (mut c, _) = s.accept().unwrap();
                let mut b = [0u8; 4096];
                let n = c.read(&mut b).unwrap();
                let p = String::from_utf8_lossy(&b[..n]).to_lowercase();
                let desde: usize = p.split("bytes=").nth(1).map_or(0, |x| x.split('-').next().unwrap().parse().unwrap());
                let que = &datos[desde..];
                let _ = write!(c, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if desde > 0 { "206 Partial Content" } else { "200 OK" }, que.len());
                let _ = c.write_all(if v == 0 && veces > 1 { &que[..que.len() / 2] } else { que });
            }
        });
        url
    }

    #[test]
    fn sigue_donde_se_corto_y_comprueba_la_huella() {
        let carpeta = std::env::temp_dir().join(format!("tintavoz-prueba-{}", std::process::id()));
        fs::create_dir_all(&carpeta).unwrap();
        let datos: &'static [u8] = Box::leak((0..500_000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>().into_boxed_slice());
        let bueno = carpeta.join("a.onnx");
        fs::write(&bueno, datos).unwrap();
        let huella = calcular(&bueno).unwrap();
        fs::remove_file(&bueno).unwrap();

        let d = Descarga::default();
        let url = servidor(datos, 2);
        assert!(uno(&url, &bueno, &huella, 0, &d).is_err());
        assert!(!bueno.exists());
        uno(&url, &bueno, &huella, 0, &d).unwrap();
        assert_eq!(fs::read(&bueno).unwrap(), datos);

        let malo = carpeta.join("b.onnx");
        assert!(uno(&servidor(datos, 1), &malo, "00", 0, &d).unwrap_err().contains("dañado"));
        assert!(!malo.exists() && !malo.with_extension("parte").exists());
        fs::remove_dir_all(&carpeta).unwrap();
    }
}
