//! Raccourcis clavier globaux : pause et niveau, sans quitter le jeu.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use skiu_core::Hotkeys;
use tauri::{plugin::TauriPlugin, AppHandle, Emitter, Manager, State, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Shortcut, ShortcutState};

use crate::{edit_engine, journal, Shared};

/// Pas d'un appui sur « augmenter » ou « baisser », en %.
const STEP: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Pause,
    Up,
    Down,
}

/// Raccourcis refuses par Windows, en general parce qu'une autre application les utilise.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Refused {
    pause: bool,
    up: bool,
    down: bool,
}

#[derive(Default)]
pub struct Active {
    /// Derniers raccourcis demandes : rien n'est reenregistre s'ils n'ont pas change.
    asked: Mutex<Option<Hotkeys>>,
    keys: Mutex<Vec<(Shortcut, Action)>>,
    refused: Mutex<Refused>,
}

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = app.state::<Active>().keys.lock().ok().and_then(|keys| {
                keys.iter()
                    .find(|(s, _)| s == shortcut)
                    .map(|&(_, action)| action)
            });
            match action {
                Some(Action::Pause) => {
                    journal::write("Pause ou reprise (raccourci clavier)");
                    edit_engine(app, |e, now| {
                        let on = !e.settings().paused;
                        e.set_pause(on, None, false, now)
                    });
                }
                Some(Action::Up) => {
                    edit_engine(app, |e, now| e.nudge_level(STEP, now));
                }
                Some(Action::Down) => {
                    edit_engine(app, |e, now| e.nudge_level(-STEP, now));
                }
                None => {}
            }
        })
        .build()
}

/// Enregistre aupres de Windows les raccourcis des reglages, s'ils ont change.
pub fn apply(app: &AppHandle) {
    let wanted = app.state::<Arc<Shared>>().lock().settings().hotkeys.clone();
    let active = app.state::<Active>();
    {
        let mut asked = active.asked.lock().unwrap_or_else(|p| p.into_inner());
        if asked.as_ref() == Some(&wanted) {
            return;
        }
        *asked = Some(wanted.clone());
    }
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut keys = Vec::new();
    let mut register = |text: &str, action: Action| {
        if !wanted.enabled || text.is_empty() {
            return false;
        }
        let Ok(shortcut) = text.parse::<Shortcut>() else {
            return true;
        };
        if let Err(e) = shortcuts.register(shortcut) {
            journal::write(format!("Raccourci {text} refuse : {e}"));
            return true;
        }
        keys.push((shortcut, action));
        false
    };
    let refused = Refused {
        pause: register(&wanted.pause, Action::Pause),
        up: register(&wanted.up, Action::Up),
        down: register(&wanted.down, Action::Down),
    };
    *active.keys.lock().unwrap_or_else(|p| p.into_inner()) = keys;
    *active.refused.lock().unwrap_or_else(|p| p.into_inner()) = refused.clone();
    let _ = app.emit("hotkeys", refused);
}

#[tauri::command]
pub fn refused_hotkeys(active: State<'_, Active>) -> Refused {
    active
        .refused
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_recorded_shortcuts_are_understood() {
        let d = Hotkeys::default();
        // Les autres formes sont celles produites par l'interface (src/lib/hotkey.ts).
        for text in [
            d.pause.as_str(),
            &d.up,
            &d.down,
            "Ctrl+Alt+KeyA",
            "Shift+F1",
            "Ctrl+Digit0",
            "Ctrl+ArrowUp",
            "Alt+Numpad5",
            "Ctrl+NumpadAdd",
            "Ctrl+NumpadSubtract",
            "Ctrl+PageUp",
        ] {
            assert!(text.parse::<Shortcut>().is_ok(), "{text}");
        }
    }
}
