use quark::proton_manager as manager;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Serialize)]
pub struct ProtonManagerDto {
    pub rows: Vec<manager::ChannelStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoUpdateFailure {
    pub channel: String,
    pub label: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoUpdateResult {
    pub updated: Vec<manager::UpdateInfo>,
    pub failed: Vec<AutoUpdateFailure>,
}

static AUTO_UPDATE_RUNNING: AtomicBool = AtomicBool::new(false);
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command]
pub fn proton_manager_status() -> ProtonManagerDto {
    ProtonManagerDto {
        rows: manager::status(),
    }
}

#[tauri::command]
pub async fn proton_install(
    app: AppHandle,
    channel_id: String,
) -> Result<ProtonManagerDto, String> {
    let progress = Arc::new(Mutex::new(manager::InstallProgress::default()));
    let done = Arc::new(AtomicBool::new(false));
    let poller = {
        let app = app.clone();
        let progress = progress.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                let current = progress
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone();
                let _ = app.emit("quark://proton-progress", current);
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        })
    };
    let progress_for_job = progress.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALL_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        manager::install(&channel_id, progress_for_job)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    done.store(true, Ordering::Relaxed);
    let _ = poller.join();
    if let Ok(current) = progress.lock() {
        let _ = app.emit("quark://proton-progress", current.clone());
    }
    result?;
    Ok(ProtonManagerDto {
        rows: manager::status(),
    })
}

#[tauri::command]
pub async fn proton_remove(channel_id: String) -> Result<ProtonManagerDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALL_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        manager::remove(&channel_id)?;
        Ok(ProtonManagerDto {
            rows: manager::status(),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Vérifie et installe les mises à jour Proton au démarrage, sans bloquer
/// l'interface. Le résultat est envoyé à l'UI une fois les installations finies.
pub fn spawn_auto_update(app: AppHandle) {
    if AUTO_UPDATE_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        let mut updated = Vec::new();
        let mut failed = Vec::new();
        for update in manager::available_updates() {
            let _guard = INSTALL_LOCK
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let progress = Arc::new(Mutex::new(manager::InstallProgress::default()));
            match manager::install(&update.channel, progress) {
                Ok(()) => updated.push(update),
                Err(error) => failed.push(AutoUpdateFailure {
                    channel: update.channel,
                    label: update.label,
                    error,
                }),
            }
        }
        if !updated.is_empty() || !failed.is_empty() {
            let _ = app.emit(
                "quark://proton-auto-update",
                AutoUpdateResult { updated, failed },
            );
        }
        AUTO_UPDATE_RUNNING.store(false, Ordering::SeqCst);
    });
}
