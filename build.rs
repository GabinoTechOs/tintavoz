//! Pone el icono y el nombre dentro del .exe, sin programas aparte: escribe el archivo .res a mano.

include!("src/icono.rs");

const NOMBRE: &str = "TintaVoz";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icono.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let mut res = recurso(0, 0, &[]);
    let mut grupo = palabras(&[0, 1, 6]);
    for (i, tam) in [16usize, 24, 32, 48, 64, 256].into_iter().enumerate() {
        let datos = imagen(tam);
        grupo.extend([tam as u8, tam as u8, 0, 0]);
        grupo.extend(palabras(&[1, 32]));
        grupo.extend((datos.len() as u32).to_le_bytes());
        grupo.extend(palabras(&[i as u16 + 1]));
        res.extend(recurso(3, i as u16 + 1, &datos));
    }
    res.extend(recurso(14, 1, &grupo));
    res.extend(recurso(16, 1, &version()));
    let ruta = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("tintavoz.res");
    std::fs::write(&ruta, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", ruta.display());
}

fn palabras(x: &[u16]) -> Vec<u8> {
    x.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn cuadrar(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

fn recurso(tipo: u16, id: u16, datos: &[u8]) -> Vec<u8> {
    let mut v = (datos.len() as u32).to_le_bytes().to_vec();
    v.extend(32u32.to_le_bytes());
    v.extend(palabras(&[0xFFFF, tipo, 0xFFFF, id]));
    v.extend(0u32.to_le_bytes());
    v.extend(palabras(&[if tipo == 0 { 0 } else { 0x1010 }, if tipo == 0 { 0 } else { 0x0409 }]));
    v.extend([0; 8]);
    v.extend(datos);
    cuadrar(&mut v);
    v
}

/// Bloque de la ficha del programa: largo, largo del valor, tipo, clave, valor e hijos.
fn bloque(clave: &str, valor: &[u8], texto: bool, hijos: &[Vec<u8>]) -> Vec<u8> {
    let largo = if texto { valor.len() / 2 } else { valor.len() };
    let mut v = palabras(&[0, largo as u16, texto as u16]);
    v.extend(palabras(&clave.encode_utf16().chain([0]).collect::<Vec<_>>()));
    cuadrar(&mut v);
    v.extend(valor);
    for h in hijos {
        cuadrar(&mut v);
        v.extend(h);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}

fn version() -> Vec<u8> {
    let n: Vec<u32> = env!("CARGO_PKG_VERSION").split('.').map(|x| x.parse().unwrap()).collect();
    let (alto, bajo) = (n[0] << 16 | n[1], n[2] << 16);
    let fijo: Vec<u8> = [0xFEEF04BD, 0x10000, alto, bajo, alto, bajo, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|x: &u32| x.to_le_bytes()).collect();
    let dato = |k: &str, t: &str| bloque(k, &palabras(&t.encode_utf16().chain([0]).collect::<Vec<_>>()), true, &[]);
    let v = env!("CARGO_PKG_VERSION");
    let datos = [dato("FileDescription", NOMBRE), dato("ProductName", NOMBRE), dato("InternalName", NOMBRE), dato("OriginalFilename", "tintavoz.exe"), dato("FileVersion", v), dato("ProductVersion", v)];
    let textos = bloque("StringFileInfo", &[], true, &[bloque("040904B0", &[], true, &datos)]);
    let idioma = bloque("VarFileInfo", &[], true, &[bloque("Translation", &palabras(&[0x0409, 0x04B0]), false, &[])]);
    bloque("VS_VERSION_INFO", &fijo, false, &[textos, idioma])
}
