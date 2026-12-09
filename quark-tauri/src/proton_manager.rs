use quark::proton_manager as manager;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Serialize)]
pub struct ProtonManagerDto {
    pub rows: Vec<manager::ChannelStatus>,
}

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
pub fn proton_remove(channel_id: String) -> Result<ProtonManagerDto, String> {
    manager::remove(&channel_id)?;
    Ok(ProtonManagerDto {
        rows: manager::status(),
    })
}
