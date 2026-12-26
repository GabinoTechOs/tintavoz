// El icono: una gota de tinta con la voz dentro. Lo usan la ventana, la bandeja y, al compilar, el .exe.

const TINTA: [f32; 3] = [23.0, 37.0, 42.0];
const CORAL: [f32; 3] = [255.0, 122.0, 89.0];
const HUESO: [f32; 3] = [244.0, 239.0, 230.0];

/// Imagen cuadrada en RGBA.
pub fn icono(tam: usize) -> Vec<u8> {
    const M: usize = 6;
    let gordo = if tam <= 32 { 1.45 } else { 1.0 };
    let mut salida = Vec::with_capacity(tam * tam * 4);
    for y in 0..tam {
        for x in 0..tam {
            let mut suma = [0f32; 4];
            for k in 0..M * M {
                let u = (x as f32 + ((k % M) as f32 + 0.5) / M as f32) / tam as f32 * 2.0 - 1.0;
                let v = (y as f32 + ((k / M) as f32 + 0.5) / M as f32) / tam as f32 * 2.0 - 1.0;
                let (a, b) = ((u.abs() - 0.5).max(0.0), (v.abs() - 0.5).max(0.0));
                if a.hypot(b) > 0.46 {
                    continue;
                }
                let mut c = TINTA;
                // La gota: un círculo y, encima, dos curvas que se juntan en la punta.
                const R: f32 = 0.52;
                let (centro, punta) = (0.2f32, -0.78f32);
                let gota = if v > centro {
                    u.hypot(v - centro) < R
                } else {
                    let t = ((v - punta) / (centro - punta)).clamp(0.0, 1.0);
                    v > punta && u.abs() < R * (t * std::f32::consts::FRAC_PI_2).sin().powf(1.35)
                };
                if gota {
                    c = CORAL;
                }
                // Tres barras de voz; en el tamaño mínimo se emborronan y sobran.
                for (x, alto) in [(-0.24, 0.07), (0.0, 0.22), (0.24, 0.07)] {
                    if tam > 20 && (u - x).hypot(((v - centro).abs() - alto).max(0.0)) < 0.062 * gordo {
                        c = HUESO;
                    }
                }
                (0..3).for_each(|i| suma[i] += c[i]);
                suma[3] += 1.0;
            }
            let n = suma[3].max(1.0);
            salida.extend([suma[0] / n, suma[1] / n, suma[2] / n, suma[3] * 255.0 / (M * M) as f32].map(|x| x.round() as u8));
        }
    }
    salida
}

/// El mismo icono en el formato de Windows: cabecera, color de abajo arriba y máscara.
pub fn imagen(tam: usize) -> Vec<u8> {
    let mut v = 40u32.to_le_bytes().to_vec();
    v.extend((tam as u32).to_le_bytes());
    v.extend((tam as u32 * 2).to_le_bytes());
    v.extend([1, 0, 32, 0]);
    v.extend([0; 24]);
    for fila in icono(tam).chunks(tam * 4).rev() {
        v.extend(fila.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
    }
    v.resize(v.len() + tam.div_ceil(32) * 4 * tam, 0);
    v
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn gota() {
        for t in [16usize, 32, 256] {
            let v = super::icono(t);
            assert_eq!(v[3], 0, "la esquina es transparente");
            assert!(v.chunks(4).any(|p| p[0] > 230 && p[1] < 140), "se ve la gota");
            if let Some(d) = std::env::var_os("TINTAVOZ_ICONOS") {
                std::fs::write(std::path::Path::new(&d).join(format!("icono{t}.raw")), v).unwrap();
            }
        }
    }
}
