//! Succès, médias, métadonnées, sauvegardes cloud et illustrations.
//!
//! Le cœur expose déjà toutes les opérations ; cette couche les rend appelables
//! depuis la fiche d'un jeu et depuis les réglages. Les commandes Tauri et les
//! hooks publics restent exposés à la racine du module `extras`.

mod achievements;
mod artwork;
mod cloud;
mod common;
mod media;
mod metadata;
mod saves;

pub use achievements::*;
pub use artwork::*;
pub use cloud::*;
pub use media::*;
pub use metadata::*;
pub use saves::*;

pub(crate) use artwork::{merge_refreshed_game, spawn_artwork_fill};
pub(crate) use cloud::{
    after_session, after_session_saves, cloud_sync_needs_prefix_in, prelaunch_sync_core,
    sync_cloud_after_install,
};
