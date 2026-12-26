#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ajustes;
mod archivo;
mod arranque;
mod bandeja;
mod escribir;
mod frases;
mod icono;
mod micro;
mod modelo;
mod motor;
mod mp4;
mod obrero;
mod ogg;
mod sonido;
mod taller;
mod tecla;
mod tienda;
mod texto;
mod ventana;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn main() -> eframe::Result {
    let en_fondo = std::env::args().any(|a| a == "--fondo") || tienda::al_encender();
    if bandeja::ya_abierto() {
        return Ok(());
    }
    let casa = obrero::Casa::nueva();
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TintaVoz")
            .with_app_id("TintaVoz")
            .with_icon(egui::IconData { rgba: icono::icono(256), width: 256, height: 256 })
            .with_inner_size([660.0, 760.0])
            .with_min_inner_size([600.0, 420.0])
            .with_visible(!en_fondo),
        ..Default::default()
    };
    eframe::run_native(
        "TintaVoz",
        opciones,
        Box::new(move |cc| {
            ventana::vestir(&cc.egui_ctx);
            let _ = casa.pantalla.set(cc.egui_ctx.clone());
            if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
                bandeja::VENTANA.store(h.hwnd.get(), std::sync::atomic::Ordering::Relaxed);
            }
            bandeja::correr(casa.clone());
            Ok(Box::new(ventana::Ventana::nueva(casa, en_fondo)))
        }),
    )
}
