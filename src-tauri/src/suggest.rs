//! Notification Windows proposant d'ajouter un jeu inconnu passe en plein ecran.

use skiu_core::{app_name, WindowInfo};
use tauri::AppHandle;

use crate::journal;

#[cfg(windows)]
pub fn notify(app: &AppHandle, w: &WindowInfo) {
    use crate::{edit_engine, show_main};
    use tauri_winrt_notification::Toast;

    journal::write(format!("Jeu inconnu propose : {}", w.exe));
    let send = |id: &str| {
        let (app, w) = (app.clone(), w.clone());
        Toast::new(id)
            .title(&format!("Ajouter {} à tes jeux ?", app_name(&w)))
            .text1("Il n'est pas dans ta liste : sa vibrance reste celle du bureau.")
            .add_button("Ajouter", "add")
            .add_button("Ne plus proposer", "never")
            .on_activated(move |action| {
                match action.as_deref() {
                    Some("add") => edit_engine(&app, |e, now| e.add_game(&w, now)),
                    Some("never") => edit_engine(&app, |e, now| e.exclude(&w.exe, now)),
                    _ => {
                        show_main(&app);
                        return Ok(());
                    }
                };
                Ok(())
            })
            .show()
    };
    // L'identifiant de l'application n'est connu de Windows qu'une fois installee.
    if send(&app.config().identifier)
        .or_else(|_| send(Toast::POWERSHELL_APP_ID))
        .is_err()
    {
        journal::write("Notification refusee par Windows");
    }
}

#[cfg(not(windows))]
pub fn notify(_: &AppHandle, w: &WindowInfo) {
    journal::write(format!("Jeu inconnu : {}", app_name(w)));
}
