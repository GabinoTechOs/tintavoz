//! Escribe en la ventana que tengas delante, como si lo teclearas. No usa el portapapeles:
//! así nunca se pega lo que habías copiado ni se pierde.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// La ventana de delante, como número para pasarla entre hilos.
pub fn delante() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

pub fn pulsada(tecla: u16) -> bool {
    unsafe { GetAsyncKeyState(tecla as i32) as u16 & 0x8000 != 0 }
}

unsafe fn elevado(proceso: HANDLE) -> Option<bool> {
    unsafe {
        let mut ficha: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(proceso, TOKEN_QUERY, &mut ficha) == 0 {
            return None;
        }
        let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut n = 0;
        let bien = GetTokenInformation(ficha, TokenElevation, (&raw mut e).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        CloseHandle(ficha);
        (bien != 0).then_some(e.TokenIsElevated != 0)
    }
}

/// Windows no deja escribir en los programas abiertos como administrador, y no avisa.
pub fn prohibida(ventana: isize) -> bool {
    unsafe {
        if elevado(GetCurrentProcess()) == Some(true) {
            return false;
        }
        let mut id = 0;
        GetWindowThreadProcessId(ventana as HWND, &mut id);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if p.is_null() {
            return false;
        }
        let e = elevado(p);
        CloseHandle(p);
        e.unwrap_or(true)
    }
}

fn golpe(vk: u16, letra: u16, suelta: bool) -> INPUT {
    let unicode = if vk == 0 { KEYEVENTF_UNICODE } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: letra, dwFlags: unicode | if suelta { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } },
    }
}

fn mandar(golpes: &[INPUT]) -> bool {
    // En tandas cortas: hay programas que pierden letras si les llegan todas de golpe.
    golpes.chunks(40).all(|g| {
        let n = unsafe { SendInput(g.len() as u32, g.as_ptr(), size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(6));
        n as usize == g.len()
    })
}

/// Espera a que no haya ningún modificador pulsado, o las letras se volverían atajos.
fn manos_fuera() -> bool {
    let fin = Instant::now() + Duration::from_secs(2);
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(pulsada) {
        if Instant::now() > fin {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

pub fn escribir(texto: &str) -> bool {
    let mut g = Vec::new();
    for c in texto.chars() {
        if c == '\n' {
            // Con mayúsculas: en un chat, Intro a secas enviaría el mensaje.
            g.extend([golpe(VK_SHIFT, 0, false), golpe(VK_RETURN, 0, false), golpe(VK_RETURN, 0, true), golpe(VK_SHIFT, 0, true)]);
        } else {
            let mut b = [0; 2];
            for u in c.encode_utf16(&mut b) {
                g.extend([golpe(0, *u, false), golpe(0, *u, true)]);
            }
        }
    }
    manos_fuera() && mandar(&g)
}

pub fn borrar(letras: usize) -> bool {
    let g: Vec<INPUT> = (0..letras).flat_map(|_| [golpe(VK_BACK, 0, false), golpe(VK_BACK, 0, true)]).collect();
    manos_fuera() && mandar(&g)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Abre una ventana con un cuadro de texto un instante y escribe en ella de verdad.
    #[test]
    #[ignore]
    fn escribe_en_otra_ventana() {
        let ancha = crate::bandeja::ancha;
        let leer = |v: HWND| unsafe {
            let fin = Instant::now() + Duration::from_millis(400);
            let mut m: MSG = std::mem::zeroed();
            while Instant::now() < fin {
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut b = [0u16; 512];
            let n = GetWindowTextW(v, b.as_mut_ptr(), 512);
            String::from_utf16_lossy(&b[..n as usize])
        };
        unsafe {
            let estilo = WS_OVERLAPPEDWINDOW | WS_VISIBLE | (ES_MULTILINE | ES_WANTRETURN) as u32;
            let v = CreateWindowExW(WS_EX_TOPMOST, ancha("EDIT").as_ptr(), std::ptr::null(), estilo, 200, 200, 500, 200, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            SetForegroundWindow(v);
            SetFocus(v);
            leer(v);
            assert_eq!(delante(), v as isize, "Windows no la pone delante: no escribo en la ventana de otro");
            assert!(!prohibida(v as isize));
            let texto = "¿Mañana, niño? «Sí»: 5 € y 😀\nOtra línea";
            assert!(escribir(texto));
            assert_eq!(leer(v).replace("\r\n", "\n"), texto);
            assert!(borrar("Otra línea".chars().count()));
            assert_eq!(leer(v).replace("\r\n", "\n"), "¿Mañana, niño? «Sí»: 5 € y 😀\n");
            DestroyWindow(v);
        }
    }
}
