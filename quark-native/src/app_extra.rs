//! Répartition des événements étendus et dialogues de démarrage.

use crate::app::copy_text;
use crate::app::{App, Modal, OnboardingState, TextLogState, View};
use crate::extra_catalog::CatalogEvent;
use crate::extra_cloud::CloudEvent;
use crate::extra_maintenance::MaintenanceEvent;
use crate::extra_metadata::MetadataEvent;
use crate::extra_providers::ProviderEvent;
use crate::i18n::{self, tf, tr};
use crate::theme;
use quark::config::{StartPage, UiLanguage};

impl App {
    pub fn dispatch_extra(&mut self, event: Box<dyn std::any::Any + Send>) {
        let event = match event.downcast::<ProviderEvent>() {
            Ok(event) => {
                self.on_provider_event(*event);
                return;
            }
            Err(event) => event,
        };
        let event = match event.downcast::<CloudEvent>() {
            Ok(event) => {
                self.on_cloud_event(*event);
                return;
            }
            Err(event) => event,
        };
        let event = match event.downcast::<MetadataEvent>() {
            Ok(event) => {
                self.on_metadata_event(*event);
                return;
            }
            Err(event) => event,
        };
        let event = match event.downcast::<MaintenanceEvent>() {
            Ok(event) => {
                self.on_maintenance_event(*event);
                return;
            }
            Err(event) => event,
        };
        let event = match event.downcast::<CatalogEvent>() {
            Ok(event) => {
                self.on_catalog_event(*event);
                return;
            }
            Err(event) => event,
        };
        let _ = event;
    }

    /// Ouvre, au premier lancement réel, le parcours de bienvenue puis le
    /// résumé des nouveautés — comme l'ancienne version Tauri.
    pub fn startup_dialogs(&mut self) {
        let settings = &self.library.settings;
        if self.onboarding_pending {
            self.onboarding_pending = false;
            self.modal = Some(Modal::Onboarding(OnboardingState {
                language: settings.ui_language,
                theme: settings.theme.clone(),
                start_page: settings.start_page,
                install_dir: settings
                    .default_install_dir
                    .clone()
                    .unwrap_or_else(|| "~/Games".to_string()),
                save_root: settings.save_root.clone().unwrap_or_default(),
                auto_update: settings.auto_update,
            }));
        } else if self.whats_new_pending {
            self.whats_new_pending = false;
            self.library.settings.last_seen_version = env!("CARGO_PKG_VERSION").to_string();
            self.mark_dirty();
            self.modal = Some(Modal::TextLog(TextLogState {
                title: tr("whatsnew.title").to_string(),
                text: format!(
                    "{}\n\nQuark {}",
                    tr("whatsnew.body"),
                    env!("CARGO_PKG_VERSION")
                ),
            }));
        }
    }

    pub fn finish_onboarding(&mut self, state: OnboardingState) {
        let settings = &mut self.library.settings;
        settings.ui_language = state.language;
        settings.theme = state.theme;
        settings.start_page = state.start_page;
        settings.default_install_dir = {
            let trimmed = state.install_dir.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        };
        settings.save_root = {
            let trimmed = state.save_root.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        };
        settings.auto_update = state.auto_update;
        settings.onboarding_done = true;
        settings.last_seen_version = env!("CARGO_PKG_VERSION").to_string();
        i18n::set_language(settings.ui_language);
        self.console_mode = settings.console_mode;
        let view = match settings.start_page {
            StartPage::Home => View::Home,
            StartPage::Store => View::Store,
            StartPage::MyGames => View::MyGames,
            StartPage::Library => View::Library,
        };
        self.modal = None;
        self.navigate(view);
        self.mark_dirty();
        let _ = self.save_now();
        self.refresh_tray();
        self.toast(tr("toast.saved"), false);
    }

    pub fn onboarding_languages() -> Vec<(String, String)> {
        i18n::languages()
            .into_iter()
            .map(|(language, name)| (i18n::code(language).to_string(), name.to_string()))
            .collect()
    }

    pub fn onboarding_themes() -> Vec<(String, String)> {
        theme::theme_ids()
            .into_iter()
            .map(|(id, label)| (id.to_string(), label.to_string()))
            .collect()
    }

    pub fn onboarding_pages() -> Vec<(String, String)> {
        [
            ("library", tr("nav.library")),
            ("home", tr("x.home")),
            ("store", tr("x.store")),
            ("my_games", tr("x.mygames")),
        ]
        .into_iter()
        .map(|(value, label)| (value.to_string(), label.to_string()))
        .collect()
    }

    pub fn start_page_code(page: StartPage) -> &'static str {
        match page {
            StartPage::Library => "library",
            StartPage::Home => "home",
            StartPage::Store => "store",
            StartPage::MyGames => "my_games",
        }
    }

    pub fn parse_start_page(code: &str) -> StartPage {
        match code {
            "home" => StartPage::Home,
            "store" => StartPage::Store,
            "my_games" => StartPage::MyGames,
            _ => StartPage::Library,
        }
    }

    pub fn parse_language(code: &str) -> UiLanguage {
        i18n::languages()
            .into_iter()
            .find(|(language, _)| i18n::code(*language) == code)
            .map(|(language, _)| language)
            .unwrap_or(UiLanguage::French)
    }

    // -----------------------------------------------------------------------
    // Journal de débogage
    // -----------------------------------------------------------------------

    pub fn debug_log_text(&self) -> String {
        if self.debug_errors.is_empty() {
            tr("debug.empty").to_string()
        } else {
            self.debug_errors.join("\n")
        }
    }

    pub fn open_debug_log(&mut self) {
        self.modal = Some(Modal::TextLog(TextLogState {
            title: tr("debug.log").to_string(),
            text: self.debug_log_text(),
        }));
    }

    pub fn copy_debug_log(&mut self) {
        let text = self.debug_log_text();
        if copy_text(&text) {
            self.toast(tr("debug.copied"), false);
        } else {
            self.toast(tf("toast.copyFailed", &[]), true);
        }
    }

    pub fn clear_debug_log(&mut self) {
        self.debug_errors.clear();
        self.toast(tr("debug.clear"), false);
    }
}
