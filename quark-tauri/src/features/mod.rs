//! Commandes complémentaires de l'interface, réparties par rôle : réglages et
//! jeux en JSON brut, mods, sauvegardes, diagnostic, entretien, mises à jour,
//! scan, extensions, illustrations et fiches Steam.

mod catalog;
mod diagnostics;
mod maintenance;
mod mods;
mod saves;
mod settings;
#[cfg(test)]
mod tests;
mod updates;

pub use self::catalog::*;
pub use self::diagnostics::*;
pub use self::maintenance::*;
pub use self::mods::*;
pub use self::saves::*;
pub use self::settings::*;
pub use self::updates::*;

/// Exécute un travail bloquant hors du fil de l'interface.
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| error.to_string())?
}
