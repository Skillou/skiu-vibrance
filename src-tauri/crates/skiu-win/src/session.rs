//! Fin de session Windows (deconnexion, redemarrage, arret).
//!
//! Windows previent chaque fenetre de premier niveau par `WM_QUERYENDSESSION` puis
//! `WM_ENDSESSION`, et peut terminer le processus des le retour de ce dernier message,
//! sans passer par la fermeture normale de l'application. Une fenetre invisible,
//! dans son propre thread, recoit ces messages et appelle le traitement fourni
//! avant de rendre la main.
//!
//! Un installateur qui remplace les fichiers de l'application envoie les memes messages
//! (par le Gestionnaire de redemarrage), alors que la session continue.

use std::sync::OnceLock;

use crate::EndReason;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics,
        RegisterClassW, TranslateMessage, ENDSESSION_CLOSEAPP, MSG, SM_SHUTTINGDOWN, WM_ENDSESSION,
        WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
    },
};

type Handler = Box<dyn Fn(EndReason) + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

/// `flags` : `lParam` de `WM_ENDSESSION`. Pendant un vrai arret, Windows peut aussi
/// demander la liberation des fichiers : l'etat de la session l'emporte.
fn reason(flags: u32, shutting_down: bool) -> EndReason {
    if flags & ENDSESSION_CLOSEAPP != 0 && !shutting_down {
        EndReason::Installer
    } else {
        EndReason::Session
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // On ne bloque jamais la fermeture de session.
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                if let Some(f) = HANDLER.get() {
                    f(reason(
                        lparam as u32,
                        GetSystemMetrics(SM_SHUTTINGDOWN) != 0,
                    ));
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Appelle `f` (une seule fois par fin de session) quand Windows ferme la session
/// ou qu'un installateur demande la fermeture de l'application.
/// Un seul traitement peut etre installe ; les appels suivants sont ignores.
pub fn watch(f: impl Fn(EndReason) + Send + Sync + 'static) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::ENDSESSION_LOGOFF;

    #[test]
    fn tells_an_installer_from_the_end_of_the_session() {
        assert_eq!(reason(ENDSESSION_CLOSEAPP, false), EndReason::Installer);
        assert_eq!(reason(ENDSESSION_CLOSEAPP, true), EndReason::Session);
        assert_eq!(reason(ENDSESSION_LOGOFF, true), EndReason::Session);
        assert_eq!(reason(0, false), EndReason::Session, "arret de Windows");
    }
}
