//! Utilitaires partagés entre les modules d'extras.

use quark::config;
use quark::providers::model::{InstallState, ProviderGame};

pub(super) fn provider_record(library: &config::Library, game_id: &str) -> Option<ProviderGame> {
    library
        .provider_library
        .games
        .iter()
        .find(|record| {
            record.quark_game_id.as_deref() == Some(game_id)
                && record.install_state == InstallState::Installed
                && record
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.is_dir())
        })
        .cloned()
}
