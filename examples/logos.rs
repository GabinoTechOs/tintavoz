//! Los iconos que pide Microsoft Store, dibujados con el mismo código que el del programa.
//! `cargo run --release --example logos -- carpeta [icono-de-la-ficha.png]`

use std::path::Path;

include!("../src/icono.rs");

/// El icono ocupa `dibujo` puntos en el centro de una imagen de `tam`; el resto es transparente.
fn guardar(ruta: &Path, tam: usize, dibujo: usize) {
    let mut v = vec![0; tam * tam * 4];
    let borde = (tam - dibujo) / 2;
    for (y, fila) in icono(dibujo).chunks(dibujo * 4).enumerate() {
        let i = ((y + borde) * tam + borde) * 4;
        v[i..i + fila.len()].copy_from_slice(fila);
    }
    let mut p = png::Encoder::new(std::fs::File::create(ruta).unwrap(), tam as u32, tam as u32);
    p.set_color(png::ColorType::Rgba);
    p.set_depth(png::BitDepth::Eight);
    p.write_header().unwrap().write_image_data(&v).unwrap();
}

fn main() {
    let carpeta = std::env::args().nth(1).expect("falta la carpeta de salida");
    let carpeta = Path::new(&carpeta);
    std::fs::create_dir_all(carpeta).unwrap();
    for escala in [100, 200, 400] {
        for (nombre, lado, parte) in [("Logo44", 44, 100), ("Logo150", 150, 60), ("LogoTienda", 50, 100)] {
            let tam = lado * escala / 100;
            guardar(&carpeta.join(format!("{nombre}.scale-{escala}.png")), tam, tam * parte / 200 * 2);
        }
    }
    // Este no va en el paquete: se sube con la ficha.
    if let Some(ficha) = std::env::args().nth(2) {
        guardar(Path::new(&ficha), 300, 300);
    }
    // Barra de tareas y menú Inicio: a su tamaño y sin recuadro detrás.
    for tam in [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256] {
        for forma in ["", "_altform-unplated", "_altform-lightunplated"] {
            guardar(&carpeta.join(format!("Logo44.targetsize-{tam}{forma}.png")), tam, tam);
        }
    }
}
