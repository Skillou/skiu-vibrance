//! Icone de la zone de notification : etat en un coup d'oeil, pause, niveaux et ajout du
//! jeu en cours. Tout passe par `refresh`, qui met le menu en accord avec le moteur.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use skiu_core::{app_name, GpuInfo, Runtime, Settings};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Wry,
};

use crate::{clock_ms, edit_engine, journal, show_main, Shared};

pub const PAUSE_HOUR: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Desktop,
    Game,
    Paused,
    NoDriver,
}

/// Elements du menu a tenir a jour.
struct Items {
    menu: Menu<Wry>,
    add: MenuItem<Wry>,
    pause: Submenu<Wry>,
    pause_hour: CheckMenuItem<Wry>,
    pause_restart: CheckMenuItem<Wry>,
    pause_forever: CheckMenuItem<Wry>,
    resume: MenuItem<Wry>,
    desktop: Submenu<Wry>,
    game: Submenu<Wry>,
    desktop_levels: Vec<(i32, CheckMenuItem<Wry>)>,
    game_levels: Vec<(i32, CheckMenuItem<Wry>)>,
    /// Icone et presence de l'entree « Ajouter » actuellement affichees.
    shown: Mutex<(Option<Look>, bool)>,
}

fn look(gpu: &GpuInfo, runtime: &Runtime, paused: bool) -> Look {
    if !gpu.available {
        Look::NoDriver
    } else if paused {
        Look::Paused
    } else if runtime.active_game_name.is_some() {
        Look::Game
    } else {
        Look::Desktop
    }
}

/// Icone de l'application, grisee ou marquee d'une pastille selon l'etat.
fn draw(rgba: &[u8], width: u32, height: u32, look: Look) -> Vec<u8> {
    let mut px = rgba.to_vec();
    if matches!(look, Look::Paused | Look::NoDriver) {
        for p in px.chunks_exact_mut(4) {
            let grey = ((p[0] as u32 * 30 + p[1] as u32 * 59 + p[2] as u32 * 11) / 100) as u8;
            p[..3].fill(grey);
        }
    }
    let color = match look {
        Look::Desktop => return px,
        Look::Game => [48, 209, 88],
        Look::Paused => [255, 159, 10],
        Look::NoDriver => [255, 69, 58],
    };
    // Pastille en bas a droite, cernee de blanc pour rester lisible sur l'icone.
    let size = width.min(height) as f32;
    let radius = size * 0.27;
    let (cx, cy) = (width as f32 - radius, height as f32 - radius);
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let x = (i as u32 % width) as f32 + 0.5;
        let y = (i as u32 / width) as f32 + 0.5;
        let d = (x - cx).hypot(y - cy);
        if d <= radius {
            let c = if d <= radius * 0.74 { color } else { [255; 3] };
            p.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    px
}

/// Texte de l'infobulle, a jour avec l'etat courant.
fn tooltip(gpu: &GpuInfo, runtime: &Runtime, settings: &Settings) -> String {
    let level = runtime
        .applied_percent
        .map(|p| format!(" · {p} %"))
        .unwrap_or_default();
    let state = if !gpu.available {
        "pilote NVIDIA indisponible".to_string()
    } else if runtime.error.is_some() {
        "erreur pilote".to_string()
    } else if runtime.previewing {
        format!("aperçu{level}")
    } else if settings.paused {
        pause_text(settings).to_lowercase()
    } else if let Some(name) = &runtime.active_game_name {
        format!("{name}{level}")
    } else {
        format!("bureau{level}")
    };
    format!("Skiu Vibrance — {state}")
}

fn pause_text(s: &Settings) -> String {
    match s.pause_until {
        _ if !s.paused => "Mettre en pause".into(),
        Some(end) => format!(
            "En pause jusqu'à {}",
            hour_minute(end, skiu_win::utc_offset_minutes())
        ),
        None => "En pause".into(),
    }
}

/// Heure locale `HH:MM` d'un instant donne en ms depuis 1970.
fn hour_minute(ms: u64, offset_min: i32) -> String {
    let minutes = (ms / 60_000).saturating_add_signed(offset_min.into()) % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Met l'icone, l'infobulle et le menu en accord avec le moteur. Le travail se fait sur
/// le fil principal, sans verrou du moteur : l'appelant n'attend jamais le menu.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = apply(&handle);
    });
}

fn apply(app: &AppHandle) -> tauri::Result<()> {
    let (Some(items), Some(shared), Some(tray)) = (
        app.try_state::<Items>(),
        app.try_state::<Arc<Shared>>(),
        app.tray_by_id("main"),
    ) else {
        return Ok(());
    };
    let (gpu, rt, s) = {
        let e = shared.lock();
        (e.gpu(), e.runtime().clone(), e.settings().clone())
    };
    tray.set_tooltip(Some(tooltip(&gpu, &rt, &s)))?;

    items.pause.set_text(pause_text(&s))?;
    let hour = s.paused && s.pause_until.is_some();
    let restart = s.paused && s.pause_until_restart;
    items.pause_hour.set_checked(hour)?;
    items.pause_restart.set_checked(restart)?;
    items
        .pause_forever
        .set_checked(s.paused && !hour && !restart)?;
    items.resume.set_enabled(s.paused)?;

    items
        .desktop
        .set_text(format!("Niveau Bureau : {} %", s.desktop))?;
    items
        .game
        .set_text(format!("Niveau Jeu par défaut : {} %", s.game_default))?;
    for (levels, current) in [
        (&items.desktop_levels, s.desktop),
        (&items.game_levels, s.game_default),
    ] {
        for (level, item) in levels {
            item.set_checked(*level == current)?;
        }
    }

    let mut shown = items.shown.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(w) = &rt.unknown_app {
        items
            .add
            .set_text(format!("Ajouter {} à mes jeux", app_name(w)))?;
    }
    if rt.unknown_app.is_some() != shown.1 {
        if shown.1 {
            items.menu.remove(&items.add)?;
        } else {
            items.menu.insert(&items.add, 1)?;
        }
        shown.1 = !shown.1;
    }
    let look = look(&gpu, &rt, s.paused);
    if shown.0 != Some(look) {
        if let Some(icon) = app.default_window_icon() {
            let (w, h) = (icon.width(), icon.height());
            tray.set_icon(Some(Image::new_owned(draw(icon.rgba(), w, h, look), w, h)))?;
            shown.0 = Some(look);
        }
    }
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let pause = |on: bool, until: Option<u64>, restart: bool| {
        journal::write(if on {
            "Pause (zone de notification)"
        } else {
            "Reprise (zone de notification)"
        });
        edit_engine(app, |e, now| e.set_pause(on, until, restart, now));
    };
    match id {
        "open" => show_main(app),
        "add" => {
            edit_engine(app, |e, now| match e.runtime().unknown_app.clone() {
                Some(w) => e.add_game(&w, now),
                None => e.runtime().clone(),
            });
        }
        "pause-hour" => pause(
            true,
            Some(clock_ms() + PAUSE_HOUR.as_millis() as u64),
            false,
        ),
        "pause-restart" => pause(true, None, true),
        "pause-forever" => pause(true, None, false),
        "resume" => pause(false, None, false),
        "update" => {
            show_main(app);
            let _ = app.emit("check-update", ());
        }
        "quit" => app.exit(0),
        _ => match id.split_once(':').map(|(k, v)| (k, v.parse::<i32>())) {
            Some(("desktop", Ok(p))) => {
                edit_engine(app, |e, now| e.set_desktop(p, now));
            }
            Some(("game", Ok(p))) => {
                edit_engine(app, |e, now| e.set_game_default(p, now));
            }
            _ => {}
        },
    }
}

type Levels = (Submenu<Wry>, Vec<(i32, CheckMenuItem<Wry>)>);

fn level_menu(app: &AppHandle, key: &str, range: (i32, i32)) -> tauri::Result<Levels> {
    let menu = Submenu::new(app, "", true)?;
    let mut items = Vec::new();
    for level in (0..=10).rev().map(|n| n * 10) {
        if level < range.0 || level > range.1 {
            continue;
        }
        let id = format!("{key}:{level}");
        let item =
            CheckMenuItem::with_id(app, id, format!("{level} %"), true, false, None::<&str>)?;
        menu.append(&item)?;
        items.push((level, item));
    }
    Ok((menu, items))
}

pub fn build(app: &AppHandle, shared: &Arc<Shared>) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let check =
        |id: &str, text: &str| CheckMenuItem::with_id(app, id, text, true, false, None::<&str>);
    let gpu = shared.lock().gpu();
    let range = (gpu.min_percent, gpu.max_percent);

    let pause_hour = check("pause-hour", "Pendant une heure")?;
    let pause_restart = check("pause-restart", "Jusqu'au redémarrage")?;
    let pause_forever = check("pause-forever", "Sans limite")?;
    let resume = item("resume", "Reprendre")?;
    let pause = Submenu::with_items(
        app,
        "Mettre en pause",
        true,
        &[
            &pause_hour,
            &pause_restart,
            &pause_forever,
            &PredefinedMenuItem::separator(app)?,
            &resume,
        ],
    )?;
    let (desktop, desktop_levels) = level_menu(app, "desktop", range)?;
    let (game, game_levels) = level_menu(app, "game", range)?;
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Ouvrir Skiu Vibrance")?,
            &PredefinedMenuItem::separator(app)?,
            &desktop,
            &game,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &item("update", "Rechercher les mises à jour…")?,
            &item("quit", "Quitter")?,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Skiu Vibrance")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            on_menu(app, event.id.as_ref());
            // Windows coche lui-meme l'entree choisie : le menu est remis d'accord ensuite.
            refresh(app);
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(Items {
        add: item("add", "Ajouter à mes jeux")?,
        menu,
        pause,
        pause_hour,
        pause_restart,
        pause_forever,
        resume,
        desktop,
        game,
        desktop_levels,
        game_levels,
        shown: Mutex::new((None, false)),
    });
    refresh(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_own_icon() {
        let src: Vec<u8> = [200, 40, 90, 255].repeat(32 * 32);
        let icons = [Look::Desktop, Look::Game, Look::Paused, Look::NoDriver]
            .map(|l| draw(&src, 32, 32, l));
        assert_eq!(icons[0], src);
        for i in 0..4 {
            assert_eq!(icons[i].len(), src.len());
            for j in 0..i {
                assert_ne!(icons[i], icons[j]);
            }
        }
        assert_eq!(icons[1][..4], src[..4], "hors de la pastille : inchange");
    }

    #[test]
    fn hour_minute_is_local() {
        assert_eq!(hour_minute(0, 60), "01:00");
        assert_eq!(hour_minute((23 * 60 + 30) * 60_000, 60), "00:30");
        assert_eq!(hour_minute(90 * 60_000, -30), "01:00");
    }
}
