//! Abrirse al encender el PC.

use windows_sys::Win32::System::Registry::*;

use crate::bandeja::ancha;
use crate::tienda;

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const NOMBRE: &str = "TintaVoz";

pub fn puesto() -> bool {
    if tienda::carpeta().is_some() {
        return tienda::puesto();
    }
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ancha(RUN).as_ptr(), ancha(NOMBRE).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0 }
}

pub fn poner(si: bool) -> Result<(), String> {
    if tienda::carpeta().is_some() {
        return tienda::poner(si);
    }
    let bien = unsafe {
        if si {
            let v = ancha(&format!("\"{}\" --fondo", std::env::current_exe().unwrap_or_default().display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, ancha(RUN).as_ptr(), ancha(NOMBRE).as_ptr(), REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) == 0
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, ancha(RUN).as_ptr(), ancha(NOMBRE).as_ptr()) == 0
        }
    };
    if bien { Ok(()) } else { Err("Windows no ha dejado cambiar el inicio automático.".into()) }
}
