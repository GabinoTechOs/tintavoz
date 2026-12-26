//! El icono junto al reloj, el indicador que flota al dictar y la vigilancia de la tecla.
//! La tecla se consulta, no se intercepta: TintaVoz nunca ve lo que escribes.

use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::escribir::pulsada;
use crate::obrero::{Casa, Fase};
use crate::tecla::Tecla;

const CLASE: &str = "TintaVozBandeja";
const DEL_ICONO: u32 = WM_APP + 1;
/// Lo manda una segunda copia al arrancar: enseña la ventana de la primera.
const ENSENAR: u32 = WM_APP + 2;
const ABRIR: usize = 1;
const SALIR: usize = 2;
const PASO: u32 = 15;

/// La ventana de ajustes, para enseñarla y esconderla.
pub static VENTANA: AtomicIsize = AtomicIsize::new(0);

pub fn ancha(x: &str) -> Vec<u16> {
    x.encode_utf16().chain([0]).collect()
}

fn copiar(destino: &mut [u16], x: &str) {
    let n = destino.len() - 1;
    destino.iter_mut().zip(x.encode_utf16().take(n).chain([0])).for_each(|(d, c)| *d = c);
}

struct Bandeja {
    casa: Arc<Casa>,
    tecla: Tecla,
    icono: NOTIFYICONDATAW,
    flota: HWND,
    visible: bool,
    cuadro: u64,
    niveles: [f32; BARRAS],
    reinicio: u32,
}

pub fn ya_abierto() -> bool {
    // Una copia de prueba, con sus propios datos, puede convivir con la de verdad.
    if std::env::var_os("TINTAVOZ_CARPETA").is_some() {
        return false;
    }
    unsafe {
        let v = FindWindowW(ancha(CLASE).as_ptr(), std::ptr::null());
        !v.is_null() && PostMessageW(v, ENSENAR, 0, 0) != 0
    }
}

pub fn ensenar() {
    let v = VENTANA.load(Ordering::Relaxed) as HWND;
    if !v.is_null() {
        unsafe {
            ShowWindow(v, if IsIconic(v) != 0 { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(v);
        }
    }
}

pub fn esconder() {
    unsafe { ShowWindow(VENTANA.load(Ordering::Relaxed) as HWND, SW_HIDE) };
}

pub fn correr(casa: Arc<Casa>) {
    std::thread::spawn(move || unsafe {
        let modulo = GetModuleHandleW(std::ptr::null());
        let clase = ancha(CLASE);
        let c = WNDCLASSW { lpfnWndProc: Some(mensaje), hInstance: modulo, lpszClassName: clase.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
        let v = CreateWindowExW(0, clase.as_ptr(), clase.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), modulo, std::ptr::null());
        // Sobre todo lo demás, sin quitar el foco y sin recibir clics.
        let estilo = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW;
        let flota = CreateWindowExW(estilo, ancha("STATIC").as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), modulo, std::ptr::null());
        let mut icono: NOTIFYICONDATAW = std::mem::zeroed();
        icono.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        icono.hWnd = v;
        icono.uID = 1;
        icono.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        icono.uCallbackMessage = DEL_ICONO;
        let bits = crate::icono::imagen(32);
        icono.hIcon = CreateIconFromResourceEx(bits.as_ptr(), bits.len() as u32, 1, 0x30000, 32, 32, 0);
        copiar(&mut icono.szTip, "TintaVoz");
        Shell_NotifyIconW(NIM_ADD, &icono);
        let reinicio = RegisterWindowMessageW(ancha("TaskbarCreated").as_ptr());
        let b = Box::new(Bandeja { casa, tecla: Tecla::default(), icono, flota, visible: false, cuadro: 0, niveles: [0.0; BARRAS], reinicio });
        SetWindowLongPtrW(v, GWLP_USERDATA, Box::into_raw(b) as isize);
        SetTimer(v, 1, PASO, None);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}

unsafe extern "system" fn mensaje(v: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let p = GetWindowLongPtrW(v, GWLP_USERDATA) as *mut Bandeja;
        if p.is_null() {
            return DefWindowProcW(v, m, w, l);
        }
        match m {
            WM_TIMER => (*p).paso(),
            ENSENAR => ensenar(),
            DEL_ICONO if l as u32 == WM_LBUTTONUP => ensenar(),
            // El menú atiende mensajes mientras está abierto, así que aquí no se retiene `p`.
            DEL_ICONO if l as u32 == WM_RBUTTONUP => menu(v),
            WM_COMMAND if w & 0xFFFF == ABRIR => ensenar(),
            WM_COMMAND if w & 0xFFFF == SALIR => {
                let casa = (*p).casa.clone();
                let a_medias = casa.archivo.lock().unwrap().a_medias();
                if a_medias {
                    let pregunta = ancha("La transcripción del archivo no está guardada y se perderá. ¿Salir de todos modos?");
                    if MessageBoxW(v, pregunta.as_ptr(), ancha("TintaVoz").as_ptr(), MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND) != IDYES {
                        return 0;
                    }
                }
                Shell_NotifyIconW(NIM_DELETE, &(*p).icono);
                std::process::exit(0);
            }
            _ if m == (*p).reinicio => {
                Shell_NotifyIconW(NIM_ADD, &(*p).icono);
            }
            _ => return DefWindowProcW(v, m, w, l),
        }
        0
    }
}

unsafe fn menu(v: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, ABRIR, ancha("Abrir TintaVoz").as_ptr());
        AppendMenuW(menu, MF_STRING, SALIR, ancha("Salir").as_ptr());
        SetMenuDefaultItem(menu, ABRIR as u32, 0);
        let mut raton = POINT { x: 0, y: 0 };
        GetCursorPos(&mut raton);
        SetForegroundWindow(v);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, raton.x, raton.y, 0, v, std::ptr::null());
        DestroyMenu(menu);
    }
}

impl Bandeja {
    fn paso(&mut self) {
        let casa = self.casa.clone();
        self.cuadro += 1;
        let elegida = casa.ajustes.lock().unwrap().tecla;
        let abajo = pulsada(elegida);
        let escribiendo = casa.escribiendo.load(Ordering::Acquire);
        // El resto del teclado solo se mira cuando importa: durante un dictado o para "borra eso".
        let mira_todo = abajo || casa.intacto.load(Ordering::Acquire);
        let otra = mira_todo && !escribiendo && (1..=254u16).any(|t| !del_grupo(t, elegida) && pulsada(t));
        if otra {
            casa.intacto.store(false, Ordering::Release);
        }
        let ahora = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
        let escape = self.tecla.dictando() && pulsada(VK_ESCAPE);
        if let Some(a) = self.tecla.mirar(ahora, abajo, otra, escape) {
            let _ = casa.ordenes.send(a);
        }
        if let Some(a) = casa.aviso.lock().unwrap().clone().filter(|_| self.cuadro % 10 == 0) {
            self.globo(&a);
        }
        if self.cuadro % 2 == 0 {
            self.indicador();
        }
    }

    /// Un aviso de Windows, salvo que la ventana esté delante: allí ya se lee.
    fn globo(&mut self, texto: &str) {
        let v = VENTANA.load(Ordering::Relaxed);
        if v != 0 && crate::escribir::delante() == v {
            return;
        }
        *self.casa.aviso.lock().unwrap() = None;
        let mut i = self.icono;
        i.uFlags = NIF_INFO;
        i.dwInfoFlags = NIIF_NONE;
        copiar(&mut i.szInfo, texto);
        copiar(&mut i.szInfoTitle, "TintaVoz");
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &i) };
    }

    fn indicador(&mut self) {
        let grabando = self.casa.grabando.load(Ordering::Acquire);
        let estado = if grabando && self.casa.senal.entra.load(Ordering::Relaxed) {
            Dibujo::Oyendo { manos_libres: self.tecla.manos_libres() }
        } else if grabando {
            Dibujo::Abriendo
        } else if self.casa.transcribiendo.load(Ordering::Acquire) > 0 {
            Dibujo::Pensando
        } else {
            if self.visible {
                unsafe { ShowWindow(self.flota, SW_HIDE) };
                self.visible = false;
                self.niveles = [0.0; BARRAS];
            }
            return;
        };
        self.niveles.rotate_left(1);
        let rms = f32::from_bits(self.casa.senal.nivel.load(Ordering::Relaxed));
        // En decibelios: de -55 (casi nada) a -15 (hablar alto).
        self.niveles[BARRAS - 1] = if grabando { ((20.0 * rms.max(1e-6).log10() + 55.0) / 40.0).clamp(0.0, 1.0) } else { 0.0 };
        unsafe { self.pintar(estado) };
    }

    unsafe fn pintar(&mut self, estado: Dibujo) {
        unsafe {
            // En la pantalla donde estás escribiendo, no siempre en la principal.
            let delante = GetForegroundWindow();
            let monitor = MonitorFromWindow(delante, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
            GetMonitorInfoW(monitor, &mut info);
            let escala = (GetDpiForWindow(delante).max(96) as f32 / 96.0).min(4.0);
            let (an, al) = ((ANCHO * escala) as i32, (ALTO * escala) as i32);
            let puntos = dibujar(an as usize, al as usize, escala, estado, &self.niveles, self.cuadro);

            let pantalla = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(pantalla);
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: an, biHeight: -al, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut memoria = std::ptr::null_mut();
            let mapa = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut memoria, std::ptr::null_mut(), 0);
            if !mapa.is_null() {
                std::ptr::copy_nonoverlapping(puntos.as_ptr(), memoria.cast(), puntos.len());
                let viejo = SelectObject(dc, mapa);
                let r = info.rcWork;
                let sitio = POINT { x: (r.left + r.right - an) / 2, y: r.bottom - al - (24.0 * escala) as i32 };
                let mezcla = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                UpdateLayeredWindow(self.flota, pantalla, &sitio, &SIZE { cx: an, cy: al }, dc, &POINT { x: 0, y: 0 }, 0, &mezcla, ULW_ALPHA);
                SelectObject(dc, viejo);
                DeleteObject(mapa);
            }
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), pantalla);
            if !self.visible {
                SetWindowPos(self.flota, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                self.visible = true;
            }
        }
    }
}

/// Windows cuenta Ctrl derecho también como "Ctrl"; y nuestras letras, como VK_PACKET.
fn del_grupo(t: u16, elegida: u16) -> bool {
    t == elegida || t == 0xE7 || (t == 0x11 && matches!(elegida, 0xA2 | 0xA3)) || (t == 0x10 && matches!(elegida, 0xA0 | 0xA1))
}

const BARRAS: usize = 21;
const ANCHO: f32 = 164.0;
const ALTO: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Dibujo {
    Abriendo,
    Oyendo { manos_libres: bool },
    Pensando,
}

/// La píldora, en BGRA con el color ya multiplicado por la opacidad.
pub fn dibujar(an: usize, al: usize, escala: f32, estado: Dibujo, niveles: &[f32], cuadro: u64) -> Vec<u8> {
    let mut v = Vec::with_capacity(an * al * 4);
    // Cuánto cubre un trazo de borde suave a esa distancia.
    let tapa = |d: f32| (0.5 - d * escala).clamp(0.0, 1.0);
    let capsula = |x: f32, y: f32, cx: f32, cy: f32, largo_x: f32, largo_y: f32, r: f32| ((x - cx).abs() - largo_x).max(0.0).hypot(((y - cy).abs() - largo_y).max(0.0)) - r;
    let (cx, cy) = (ANCHO / 2.0, ALTO / 2.0);
    let coral = [255.0, 122.0, 89.0];
    let gris = [130.0, 142.0, 146.0];
    for py in 0..al {
        for px in 0..an {
            let (x, y) = ((px as f32 + 0.5) / escala, (py as f32 + 0.5) / escala);
            let mut c = [23.0f32, 37.0, 42.0];
            let mut poner = |color: [f32; 3], a: f32| (0..3).for_each(|i| c[i] += (color[i] - c[i]) * a);
            match estado {
                Dibujo::Pensando => {
                    for i in 0..3 {
                        let salto = ((cuadro as f32 * 0.12 - i as f32 * 0.9).sin()).max(0.0) * 4.0;
                        poner([244.0, 239.0, 230.0], tapa(capsula(x, y, cx + (i as f32 - 1.0) * 14.0, cy - salto, 0.0, 0.0, 3.2)));
                    }
                }
                _ => {
                    let oye = estado != Dibujo::Abriendo;
                    let punto = if oye { coral } else { gris };
                    // Manos libres: un cuadrado, porque hay que pararlo.
                    let d = if estado == (Dibujo::Oyendo { manos_libres: true }) { capsula(x, y, 22.0, cy, 3.5, 3.5, 1.5) } else { capsula(x, y, 22.0, cy, 0.0, 0.0, 5.0) };
                    poner(punto, tapa(d));
                    for (i, n) in niveles.iter().enumerate() {
                        let largo = if oye { n * 10.0 } else { 0.0 };
                        poner(if oye { [244.0, 239.0, 230.0] } else { gris }, tapa(capsula(x, y, 40.0 + i as f32 * 5.2, cy, 0.0, largo, 1.3)));
                    }
                }
            }
            let a = tapa(capsula(x, y, cx, cy, cx - cy, 0.0, cy - 1.0)) * 0.94;
            v.extend([c[2] * a, c[1] * a, c[0] * a, a * 255.0].map(|x| x as u8));
        }
    }
    v
}

/// Lo que se lee al pasar por el icono.
pub fn estado(casa: &Casa) -> &'static str {
    match &*casa.fase.lock().unwrap() {
        Fase::SinModelo => "Falta el modelo de voz",
        Fase::Cargando => "Preparando el modelo de voz…",
        Fase::Listo => "Listo para dictar",
        Fase::Fallo(_) => "No puedo dictar",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn pildora() {
        let (an, al) = (ANCHO as usize * 2, ALTO as usize * 2);
        let n: Vec<f32> = (0..BARRAS).map(|i| (i as f32 * 0.7).sin().abs()).collect();
        let mut hoja = Vec::new();
        for e in [Dibujo::Abriendo, Dibujo::Oyendo { manos_libres: false }, Dibujo::Oyendo { manos_libres: true }, Dibujo::Pensando] {
            let v = dibujar(an, al, 2.0, e, &n, 9);
            assert_eq!(v.len(), an * al * 4);
            assert_eq!(v[3], 0, "la esquina es transparente");
            assert!(v.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
            hoja.extend(v);
        }
        if let Some(r) = std::env::var_os("TINTAVOZ_HOJA") {
            std::fs::write(r, hoja).unwrap();
        }
    }
}
