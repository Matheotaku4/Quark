//! Rapport de diagnostic expurgé.
//!
//! Le rapport sert aux retours de bug : version, session, GPU, outils et état
//! des fournisseurs. Il ne contient **aucune clé API, aucun jeton** et les
//! chemins personnels sont ramenés sous `~`.

use crate::config::{Library, Settings, config_path, data_dir, home_dir};
use crate::providers::tools::ManagedToolId;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorTool {
    pub id: String,
    pub label: String,
    pub found: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorProton {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorProvider {
    pub id: String,
    pub configured: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorSettings {
    pub ui_language: String,
    pub theme: String,
    pub igdb_client_id_configured: bool,
    pub igdb_secret_configured: bool,
    pub rawg_key_configured: bool,
    pub steamgriddb_key_configured: bool,
    pub nexus_key_configured: bool,
    pub steam_key_configured: bool,
    pub steam_id_configured: bool,
    pub cloud_saves: bool,
    pub auto_update: bool,
    pub proton_auto_update: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub app: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub session: String,
    pub gpu: Option<String>,
    pub driver: Option<String>,
    pub config_path: String,
    pub data_path: String,
    pub tools: Vec<DoctorTool>,
    pub proton: Vec<DoctorProton>,
    pub providers: Vec<DoctorProvider>,
    pub settings: DoctorSettings,
}

impl DoctorReport {
    pub fn from_library(library: &Library) -> Self {
        let settings = &library.settings;
        let (gpu, driver) = gpu_info();
        let (tools, proton) = tool_report();
        let providers = provider_report(settings, &tools);
        Self {
            app: "Quark".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            session: session_kind(),
            gpu,
            driver,
            config_path: redact_path(&config_path()),
            data_path: redact_path(&data_dir()),
            tools,
            proton,
            providers,
            settings: DoctorSettings {
                ui_language: format!("{:?}", settings.ui_language),
                theme: settings.theme.clone(),
                igdb_client_id_configured: !settings.igdb_client_id.trim().is_empty(),
                igdb_secret_configured: !settings.igdb_client_secret.trim().is_empty(),
                rawg_key_configured: !settings.rawg_api_key.trim().is_empty(),
                steamgriddb_key_configured: !settings.sgdb_api_key.trim().is_empty(),
                nexus_key_configured: !settings.nexus_api_key.trim().is_empty(),
                steam_key_configured: !settings.steam_api_key.trim().is_empty(),
                steam_id_configured: !settings.steam_id64.trim().is_empty(),
                cloud_saves: settings.cloud_saves,
                auto_update: settings.auto_update,
                proton_auto_update: settings.proton_auto_update,
            },
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|error| error.to_string())
    }

    /// Version texte du rapport, pour `quark --doctor`.
    pub fn render_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{} {}\n", self.app, self.version));
        out.push_str(&format!("Système : {} {}\n", self.os, self.arch));
        out.push_str(&format!("Session : {}\n", self.session));
        match (&self.gpu, &self.driver) {
            (Some(gpu), Some(driver)) => out.push_str(&format!("GPU : {gpu} (pilote {driver})\n")),
            (Some(gpu), None) => out.push_str(&format!("GPU : {gpu}\n")),
            _ => out.push_str("GPU : inconnu\n"),
        }
        out.push_str(&format!("Configuration : {}\n", self.config_path));
        out.push_str(&format!("Données : {}\n", self.data_path));
        out.push_str("Outils :\n");
        for tool in &self.tools {
            out.push_str(&format!(
                "  {:<14} {}{}\n",
                tool.label,
                if tool.found { "trouvé" } else { "absent" },
                tool.path
                    .as_ref()
                    .map(|path| format!(" ({path})"))
                    .unwrap_or_default()
            ));
        }
        out.push_str(&format!("Proton : {} runtime(s)\n", self.proton.len()));
        for runtime in self.proton.iter().take(8) {
            out.push_str(&format!("  · {}\n", runtime.name));
        }
        out.push_str("Fournisseurs :\n");
        for provider in &self.providers {
            out.push_str(&format!(
                "  {:<12} {} — {}\n",
                provider.id,
                if provider.configured {
                    "configuré"
                } else {
                    "absent"
                },
                provider.detail
            ));
        }
        out
    }
}

fn redact_path(path: &Path) -> String {
    match path.strip_prefix(home_dir()) {
        Ok(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        Ok(_) => "~".to_string(),
        Err(_) => path.display().to_string(),
    }
}

fn redact_exe(path: &Path) -> String {
    redact_path(path)
}

fn session_kind() -> String {
    let mut parts = Vec::new();
    if let Ok(kind) = std::env::var("XDG_SESSION_TYPE")
        && !kind.trim().is_empty()
    {
        parts.push(kind);
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        parts.push("wayland".to_string());
    }
    if std::env::var_os("DISPLAY").is_some() {
        parts.push("x11".to_string());
    }
    if std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() {
        parts.push("gamescope".to_string());
    }
    if parts.is_empty() {
        "console".to_string()
    } else {
        parts.join(" / ")
    }
}

/// Lit le premier GPU exposé par `/sys/class/drm` (identifiants + pilote).
fn gpu_info() -> (Option<String>, Option<String>) {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return (None, None);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let device = entry.path().join("device");
        let vendor = std::fs::read_to_string(device.join("vendor"))
            .ok()
            .map(|value| value.trim().to_string());
        let id = std::fs::read_to_string(device.join("device"))
            .ok()
            .map(|value| value.trim().to_string());
        let driver = std::fs::read_to_string(device.join("uevent"))
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("DRIVER=").map(str::to_string))
            });
        if vendor.is_none() && driver.is_none() {
            continue;
        }
        let label = match (vendor, id) {
            (Some(vendor), Some(id)) => format!("{vendor}:{id}"),
            _ => name,
        };
        return (Some(label), driver);
    }
    (None, None)
}

/// Cherche un programme dans le `PATH`.
pub fn which(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let path = Path::new(program);
        return path.is_file().then(|| path.to_path_buf());
    }
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|directory| directory.join(program))
        .find(|candidate| candidate.is_file())
}

fn tool(id: &str, label: &str, program: &str, managed: Option<ManagedToolId>) -> DoctorTool {
    let path = which(program).or_else(|| {
        managed
            .map(ManagedToolId::installed_path)
            .filter(|path| path.is_file())
    });
    DoctorTool {
        id: id.to_string(),
        label: label.to_string(),
        found: path.is_some(),
        path: path.as_deref().map(redact_exe),
    }
}

fn tool_report() -> (Vec<DoctorTool>, Vec<DoctorProton>) {
    let tools = vec![
        tool("python3", "python3", "python3", None),
        tool(
            "legendary",
            "Legendary",
            "legendary",
            Some(ManagedToolId::Legendary),
        ),
        tool("gogdl", "gogdl", "gogdl", Some(ManagedToolId::Gogdl)),
        tool(
            "ludusavi",
            "Ludusavi",
            "ludusavi",
            Some(ManagedToolId::Ludusavi),
        ),
        tool("gamemode", "GameMode", "gamemoderun", None),
        tool("mangohud", "MangoHud", "mangohud", None),
        tool("umu", "umu-launcher", "umu-run", None),
        tool("gamescope", "gamescope", "gamescope", None),
        tool("wine", "Wine", "wine", None),
    ];
    let proton: Vec<DoctorProton> = crate::proton::detect_runtimes()
        .into_iter()
        .map(|runtime| {
            let path = redact_path(&runtime.dir());
            DoctorProton {
                name: runtime.name,
                path,
            }
        })
        .collect();
    (tools, proton)
}

fn provider_report(settings: &Settings, tools: &[DoctorTool]) -> Vec<DoctorProvider> {
    let found = |id: &str| tools.iter().any(|tool| tool.id == id && tool.found);
    vec![
        DoctorProvider {
            id: "igdb".to_string(),
            configured: !settings.igdb_client_id.trim().is_empty()
                && !settings.igdb_client_secret.trim().is_empty(),
            detail: "identifiants Twitch".to_string(),
        },
        DoctorProvider {
            id: "rawg".to_string(),
            configured: !settings.rawg_api_key.trim().is_empty(),
            detail: "clé API".to_string(),
        },
        DoctorProvider {
            id: "steamgriddb".to_string(),
            configured: !settings.sgdb_api_key.trim().is_empty(),
            detail: "clé API".to_string(),
        },
        DoctorProvider {
            id: "nexus".to_string(),
            configured: !settings.nexus_api_key.trim().is_empty(),
            detail: "clé API".to_string(),
        },
        DoctorProvider {
            id: "steam".to_string(),
            configured: !settings.steam_api_key.trim().is_empty()
                && !settings.steam_id64.trim().is_empty(),
            detail: "clé Web API et SteamID64".to_string(),
        },
        DoctorProvider {
            id: "epic".to_string(),
            configured: found("legendary"),
            detail: "outil Legendary".to_string(),
        },
        DoctorProvider {
            id: "gog".to_string(),
            configured: found("gogdl"),
            detail: "outil gogdl".to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Library, UiLanguage};

    #[test]
    fn le_rapport_ne_contient_aucun_secret() {
        let mut library = Library::default();
        library.settings.sgdb_api_key = "sgdb-secret".to_string();
        library.settings.rawg_api_key = "rawg-secret".to_string();
        library.settings.igdb_client_secret = "igdb-secret".to_string();
        library.settings.nexus_api_key = "nexus-secret".to_string();
        library.settings.steam_api_key = "steam-secret".to_string();
        library.settings.steam_id64 = "76561198000000000".to_string();
        let report = DoctorReport::from_library(&library);
        let json = report.to_json().unwrap();
        for secret in [
            "sgdb-secret",
            "rawg-secret",
            "igdb-secret",
            "nexus-secret",
            "steam-secret",
            "76561198000000000",
        ] {
            assert!(!json.contains(secret), "{secret}");
        }
        for key in [
            "sgdb_api_key",
            "rawg_api_key",
            "igdb_client_secret",
            "nexus_api_key",
            "steam_api_key",
            "steam_id64",
        ] {
            assert!(!json.contains(key), "{key}");
        }
    }

    #[test]
    fn le_rapport_décrit_la_version_et_les_outils() {
        let mut library = Library::default();
        library.settings.ui_language = UiLanguage::French;
        let report = DoctorReport::from_library(&library);
        assert_eq!(report.app, "Quark");
        assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
        assert!(!report.tools.is_empty());
        assert!(report.tools.iter().any(|tool| tool.id == "python3"));
        assert!(report.render_text().contains("Quark"));
        assert!(report.to_json().is_ok());
    }

    #[test]
    fn les_chemins_personnels_sont_anonymises() {
        let inside = home_dir().join("jeux").join("quark");
        let redacted = redact_path(&inside);
        assert!(redacted.starts_with("~/"), "{redacted}");
        assert!(!redacted.contains(home_dir().to_string_lossy().as_ref()));
    }
}
