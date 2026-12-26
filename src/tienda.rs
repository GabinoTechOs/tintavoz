//! Lo que cambia cuando TintaVoz viene de Microsoft Store: la carpeta del programa es de solo
//! lectura, los datos van en la que Windows borra al desinstalar y el inicio lo lleva Windows.

use std::path::PathBuf;
use std::sync::OnceLock;

use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use windows::Storage::ApplicationData;
use windows::core::h;

/// `None` si es la versión suelta, que no viene en un paquete.
pub fn carpeta() -> Option<PathBuf> {
    static CARPETA: OnceLock<Option<PathBuf>> = OnceLock::new();
    CARPETA.get_or_init(|| Some(ApplicationData::Current().ok()?.LocalFolder().ok()?.Path().ok()?.to_os_string().into())).clone()
}

/// Windows no deja pasar «--fondo» al inicio automático: dice por qué abrió el programa.
pub fn al_encender() -> bool {
    carpeta().is_some() && AppInstance::GetActivatedEventArgs().and_then(|a| a.Kind()).is_ok_and(|k| k == ActivationKind::StartupTask)
}

/// Las respuestas llegan de otro hilo; la ventana no puede esperarlas en el suyo.
fn tarea<T: Send + 'static>(que: impl FnOnce(StartupTask) -> windows::core::Result<T> + Send + 'static) -> Option<T> {
    std::thread::spawn(move || StartupTask::GetAsync(h!("TintaVoz"))?.join().and_then(que)).join().ok()?.ok()
}

fn activa(e: StartupTaskState) -> bool {
    e == StartupTaskState::Enabled || e == StartupTaskState::EnabledByPolicy
}

pub fn puesto() -> bool {
    tarea(|t| t.State()).is_some_and(activa)
}

pub fn poner(si: bool) -> Result<(), String> {
    let queda = tarea(move |t| {
        if si {
            t.RequestEnableAsync()?.join()
        } else {
            t.Disable()?;
            t.State()
        }
    });
    match queda {
        Some(e) if activa(e) == si => Ok(()),
        Some(StartupTaskState::DisabledByUser) => Err("Lo desactivaste en Windows. Actívalo en Configuración > Aplicaciones > Inicio.".into()),
        _ => Err("Windows no ha dejado cambiar el inicio automático.".into()),
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn suelta_no_usa_nada_de_la_tienda() {
        assert_eq!(super::carpeta(), None);
        assert!(!super::al_encender());
    }
}
