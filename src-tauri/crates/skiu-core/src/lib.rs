//! Logique pure de Skiu Vibrance : reglages, conversion de niveaux et moteur
//! de bascule automatique. Aucun appel systeme ici : tout passe par les traits
//! `Dvc` (pilote graphique) et `Sys` (fenetres), ce qui permet de tester le
//! moteur sans carte NVIDIA ni Windows.

mod engine;
mod model;
mod privacy;
mod store;
mod traits;

pub use engine::{
    Engine, PREVIEW_MAX, RELOAD_AFTER, RELOAD_FIRST, RELOAD_MAX, RESYNC_EVERY, SAVE_DEBOUNCE,
    SAVE_RETRY,
};
pub use model::*;
pub use privacy::mask_home;
pub use store::{load_settings, save_settings};
pub use traits::{Dvc, Sys};
