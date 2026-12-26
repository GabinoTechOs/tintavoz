use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// (código de Windows, nombre) de las teclas que se pueden elegir.
pub const TECLAS: [(u16, &str); 7] = [(0xA3, "Ctrl derecho"), (0x91, "Bloq Despl"), (0x13, "Pausa"), (0x78, "F9"), (0x77, "F8"), (0x7C, "F13"), (0xA1, "Mayús derecha")];

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ajustes {
    pub tecla: u16,
    pub micro: Option<String>,
    pub diccionario: Vec<(String, String)>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { tecla: TECLAS[0].0, micro: None, diccionario: Vec::new() }
    }
}

/// Donde viven los datos: junto al programa, donde diga Windows si viene de la Store, o en la carpeta del proyecto si está recién compilado.
pub fn carpeta() -> PathBuf {
    if let Some(c) = std::env::var_os("TINTAVOZ_CARPETA") {
        return c.into();
    }
    if let Some(c) = crate::tienda::carpeta() {
        return c;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let junto = exe.parent().map(PathBuf::from).unwrap_or_default();
    match junto.parent() {
        Some(t) if t.file_name().is_some_and(|n| n == "target") => t.parent().map(PathBuf::from).unwrap_or(junto),
        _ => junto,
    }
}

impl Ajustes {
    fn ruta() -> PathBuf {
        carpeta().join("datos").join("ajustes.json")
    }

    pub fn leer() -> Ajustes {
        let Ok(t) = std::fs::read_to_string(Self::ruta()) else { return Ajustes::default() };
        let mut a: Ajustes = serde_json::from_str(&t).unwrap_or_else(|_| {
            // No se pierde un archivo que se estropeó al tocarlo a mano.
            let _ = std::fs::copy(Self::ruta(), Self::ruta().with_extension("json.mal"));
            Ajustes::default()
        });
        if !TECLAS.iter().any(|t| t.0 == a.tecla) {
            a.tecla = TECLAS[0].0;
        }
        a
    }

    pub fn guardar(&self) -> Result<(), String> {
        let ruta = Self::ruta();
        let nueva = ruta.with_extension("json.nuevo");
        std::fs::create_dir_all(ruta.parent().unwrap())
            .and_then(|_| std::fs::write(&nueva, serde_json::to_string_pretty(self).unwrap()))
            .and_then(|_| std::fs::rename(&nueva, &ruta))
            .map_err(|e| format!("No se pudieron guardar los ajustes: {e}"))
    }
}
