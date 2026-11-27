//! Changements de fenetre au premier plan, signales par Windows au lieu d'etre
//! releves periodiquement : la bascule est immediate apres un Alt+Tab ou au
//! lancement d'un jeu.
//!
//! `SetWinEventHook` (hors contexte) appelle le traitement depuis le thread qui l'a
//! installe, a condition que ce thread traite ses messages : d'ou un thread dedie.

use std::sync::{mpsc, OnceLock};

use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{SetWinEventHook, HWINEVENTHOOK},
        WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, TranslateMessage, EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, MSG, WINEVENT_OUTOFCONTEXT,
        },
    },
};

type Handler = Box<dyn Fn() + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if let Some(f) = HANDLER.get() {
        f();
    }
}

/// Appelle `f` a chaque changement de fenetre au premier plan (et quand une fenetre
/// est reduite ou restauree). Renvoie faux si Windows a refuse la surveillance :
/// il faut alors relever la fenetre au premier plan plus souvent.
/// Un seul traitement peut etre installe ; les appels suivants renvoient faux.
pub fn watch(f: impl Fn() + Send + Sync + 'static) -> bool {
    if HANDLER.set(Box::new(f)).is_err() {
        return false;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        // Sans WINEVENT_SKIPOWNPROCESS : passer du jeu a cette application doit aussi compter.
        let flags = WINEVENT_OUTOFCONTEXT;
        let fg = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            core::ptr::null_mut(),
            Some(on_event),
            0,
            0,
            flags,
        );
        let minimize = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            core::ptr::null_mut(),
            Some(on_event),
            0,
            0,
            flags,
        );
        let _ = tx.send(!fg.is_null());
        if fg.is_null() && minimize.is_null() {
            return;
        }
        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, core::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    rx.recv().unwrap_or(false)
}
