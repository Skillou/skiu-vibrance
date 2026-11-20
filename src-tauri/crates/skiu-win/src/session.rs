//! Fin de session Windows (deconnexion, redemarrage, arret).
//!
//! Windows previent chaque fenetre de premier niveau par `WM_QUERYENDSESSION` puis
//! `WM_ENDSESSION`, et peut terminer le processus des le retour de ce dernier message,
//! sans passer par la fermeture normale de l'application. Une fenetre invisible,
//! dans son propre thread, recoit ces messages et appelle le traitement fourni
//! avant de rendre la main.

use std::sync::OnceLock;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, MSG, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
    },
};

type Handler = Box<dyn Fn() + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // On ne bloque jamais la fermeture de session.
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                if let Some(f) = HANDLER.get() {
                    f();
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Appelle `f` (une seule fois par fin de session) quand Windows ferme la session.
/// Un seul traitement peut etre installe ; les appels suivants sont ignores.
pub fn watch(f: impl Fn() + Send + Sync + 'static) {
    if HANDLER.set(Box::new(f)).is_err() {
        return;
    }
    std::thread::spawn(|| unsafe {
        let class: Vec<u16> = "SkiuVibranceSession\0".encode_utf16().collect();
        let instance = GetModuleHandleW(core::ptr::null());
        let mut wc: WNDCLASSW = core::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            return;
        }
        // Fenetre de premier niveau jamais affichee (une fenetre « message-only »
        // ne recevrait pas les messages de fin de session).
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            instance,
            core::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, core::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}
