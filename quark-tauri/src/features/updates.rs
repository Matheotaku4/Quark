//! Mise à jour de Quark et ouverture de liens dans le navigateur.

use super::*;
use quark::{artwork, news, update};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDto {
    current: String,
    tag: String,
    name: String,
    url: String,
    body: String,
    body_html: String,
    published_at: String,
    newer: bool,
    /// Vrai pour un Flatpak ou un paquet système : la mise à jour intégrée est
    /// désactivée et l'interface renvoie vers la release.
    managed: bool,
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateDto, String> {
    blocking(|| {
        let release = update::latest(&artwork::http()?)?;
        Ok(UpdateDto {
            current: update::current_version().to_string(),
            newer: update::is_newer(&release.tag_name, update::current_version()),
            tag: release.tag_name,
            name: release.name,
            url: release.html_url,
            body: release.body,
            body_html: update::sanitize_release_html(&release.body_html),
            published_at: release.published_at,
            managed: update::running_flatpak() || update::running_system_package(),
        })
    })
    .await
}

/// Télécharge la dernière release, vérifie son SHA-256 et son ELF, remplace le
/// binaire ou l'AppImage courante puis relance Quark. `exec` ne revient pas en
/// cas de succès.
#[tauri::command]
pub async fn install_update() -> Result<(), String> {
    blocking(|| {
        if update::running_flatpak() {
            return Err(
                "Les mises à jour passent par Flatpak : utilise `flatpak update`.".to_string(),
            );
        }
        if update::running_system_package() {
            return Err(
                "Cette installation vient d'un paquet système : utilise ton gestionnaire de paquets ou installe la nouvelle release."
                    .to_string(),
            );
        }
        if !update::automatic_update_allowed() {
            return Err("La mise à jour intégrée est désactivée pour cette exécution.".to_string());
        }
        let client = artwork::http()?;
        let release = update::latest(&client)?;
        if !update::is_newer(&release.tag_name, update::current_version()) {
            return Err("Quark est déjà à jour.".to_string());
        }
        let asset = release.package_for_current().ok_or_else(|| {
            if update::running_appimage().is_some() {
                "La release ne publie pas d'AppImage Linux.".to_string()
            } else {
                "La release ne publie pas d'archive Linux.".to_string()
            }
        })?;
        let target = update::update_target()?;
        let directory = quark::config::data_dir().join("updates");
        let staged = update::stage(&client, &release, asset, &directory, &target)?;
        let installed = update::apply(&staged)?;
        if let Err(error) = update::relaunch(&target) {
            let _ = update::rollback(&installed);
            return Err(error);
        }
        Ok(())
    })
    .await
}

/// Ouvre un lien ou un dossier avec l'application par défaut du bureau.
#[tauri::command]
pub fn open_url(target: String) -> Result<(), String> {
    if target.starts_with("http://") || target.starts_with("https://") {
        crate::validators::validate_open_url(&target)?;
        news::open_in_browser(&target)
    } else {
        let path = std::path::Path::new(&target);
        let home = quark::config::home_dir();
        crate::validators::validate_known_path(
            path,
            &[home, "/media".into(), "/mnt".into(), "/run/media".into()],
        )?;
        let mut child = std::process::Command::new("xdg-open")
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| format!("xdg-open : {error}"))?;
        // Ne pas laisser de zombie : le processus est récolté en arrière-plan.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}
