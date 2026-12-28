//! Actions et événements : médias, HLTB, ProtonDB, temps de jeu boutique,
//! recommandations, métadonnées étendues, recherches Steam/RAWG, illustrations.

use crate::app::{App, ArtworkCandidatesState, MetadataSearchKind, MetadataSearchState, Modal};
use crate::extra_metadata::{self, ArtworkCandidate, GameDelta, MetadataEvent, SteamHitItem};
use crate::i18n::tr;
use quark::config::{AssetKind, Game};

fn parse_kind(stem: &str) -> Option<AssetKind> {
    AssetKind::ALL
        .into_iter()
        .find(|kind| kind.stem() == stem.trim().to_lowercase())
}

impl App {
    // -----------------------------------------------------------------------
    // Chargement à l'ouverture de la fiche
    // -----------------------------------------------------------------------

    pub fn load_detail_metadata(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        let provider_key = self
            .active_provider_record(game_id)
            .map(|record| record.key);
        let active_extensions = !self.extension_cache.entries.is_empty()
            || !self.library.settings.extension_sources.is_empty();
        let sources = self.library.settings.extension_sources.clone();
        let mut hltb = None;
        let mut protondb = None;
        let mut playtime = None;
        let mut reco = false;
        let mut extmeta = None;
        {
            let Some(detail) = self.detail.as_mut() else {
                return;
            };
            if detail.game_id != game_id {
                return;
            }
            if !detail.hltb_done {
                detail.hltb_done = true;
                hltb = Some(game.name.clone());
            }
            if !detail.protondb_done {
                detail.protondb_done = true;
                if let Some(app_id) = game.steam_app_id {
                    protondb = Some(app_id);
                }
            }
            if !detail.reco_done {
                detail.reco_done = true;
                reco = true;
            }
            if !detail.extmeta_done && !detail.extmeta_loading {
                if active_extensions {
                    detail.extmeta_loading = true;
                    extmeta = Some(game.name.clone());
                } else {
                    detail.extmeta_done = true;
                }
            }
            // Temps de jeu de la boutique liée (Epic/GOG).
            if !detail.store_playtime_done
                && let Some(key) = provider_key
            {
                detail.store_playtime_done = true;
                playtime = Some(key);
            }
        }
        if let Some(key) = playtime {
            self.jobs.game_playtime(game_id.to_string(), key);
        }
        if let Some(title) = hltb {
            self.jobs.fetch_hltb(game_id.to_string(), title);
        }
        if let Some(app_id) = protondb {
            self.jobs.fetch_protondb(game_id.to_string(), app_id);
        }
        if reco {
            self.jobs
                .game_recommendations(game_id.to_string(), self.library.clone());
        }
        if let Some(title) = extmeta {
            self.jobs
                .game_metadata_extended(game_id.to_string(), title, sources);
        }
    }

    /// Ouvre l'onglet Médias : charge la bande-annonce et les captures une fois.
    pub fn ensure_media(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        let settings = self.library.settings.clone();
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.game_id != game_id || detail.media_loading || detail.media.is_some() {
            return;
        }
        detail.media_loading = true;
        self.jobs.game_media(
            game_id.to_string(),
            game.name.clone(),
            game.steam_app_id,
            game.rawg_id,
            game.igdb_id,
            settings,
        );
    }

    pub fn retry_hltb(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        let game_id = detail.game_id.clone();
        if let Some(detail) = self.detail.as_mut() {
            detail.hltb_done = true;
            detail.hltb = None;
        }
        self.jobs.fetch_hltb(game_id, game.name);
    }

    pub fn retry_protondb(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let Some(app_id) = self
            .library
            .get(&detail.game_id)
            .and_then(|game| game.steam_app_id)
        else {
            return;
        };
        let game_id = detail.game_id.clone();
        if let Some(detail) = self.detail.as_mut() {
            detail.protondb_done = true;
            detail.protondb = None;
        }
        self.jobs.fetch_protondb(game_id, app_id);
    }

    // -----------------------------------------------------------------------
    // Métadonnées : compléter, rechercher, lier
    // -----------------------------------------------------------------------

    /// Bouton « Compléter les métadonnées » (IGDB/RAWG + couverture).
    pub fn refresh_game_metadata(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            if detail.meta_refreshing {
                return;
            }
            detail.meta_refreshing = true;
        }
        self.toast(tr("meta.fetching"), false);
        self.jobs
            .game_metadata_fetch(game_id.to_string(), game, self.library.settings.clone());
    }

    /// Télécharge les illustrations manquantes et les métadonnées Steam.
    pub fn fetch_game_artwork(&mut self, game_id: &str, query: Option<String>) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            if detail.meta_refreshing {
                return;
            }
            detail.meta_refreshing = true;
        }
        self.toast(tr("meta.fetching"), false);
        self.jobs.artwork_fetch(
            game_id.to_string(),
            game,
            self.library.settings.clone(),
            query,
        );
    }

    pub fn open_metadata_search(&mut self, game_id: &str, kind: MetadataSearchKind) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        let query = game.name.clone();
        self.modal = Some(Modal::MetadataSearch(Box::new(MetadataSearchState {
            game_id: game_id.to_string(),
            kind,
            query: query.clone(),
            loading: true,
            steam: None,
            rawg: None,
        })));
        self.run_metadata_search_query(kind, &query);
    }

    pub fn run_metadata_search(&mut self) {
        let Some(Modal::MetadataSearch(state)) = self.modal.as_mut() else {
            return;
        };
        let kind = state.kind;
        let query = state.query.trim().to_string();
        if query.is_empty() {
            return;
        }
        state.loading = true;
        state.steam = None;
        state.rawg = None;
        self.run_metadata_search_query(kind, &query);
    }

    fn run_metadata_search_query(&mut self, kind: MetadataSearchKind, query: &str) {
        let settings = self.library.settings.clone();
        match kind {
            MetadataSearchKind::Steam => {
                self.jobs.steam_search(query.to_string(), settings);
            }
            MetadataSearchKind::Rawg => {
                self.jobs.rawg_search(query.to_string(), settings);
            }
        }
    }

    pub fn link_metadata_steam(&mut self, game_id: &str, app_id: u32) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.modal = None;
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.meta_refreshing = true;
        }
        self.toast(tr("meta.linking"), false);
        self.jobs.game_link_steam(
            game_id.to_string(),
            game,
            app_id,
            self.library.settings.clone(),
        );
        self.jobs.resolve_game_ids(
            game_id.to_string(),
            self.library
                .get(game_id)
                .cloned()
                .unwrap_or_else(|| Game::new(String::new(), String::new())),
            self.library.settings.clone(),
        );
    }

    pub fn link_metadata_rawg(&mut self, game_id: &str, rawg_id: u64) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.modal = None;
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.meta_refreshing = true;
        }
        self.toast(tr("meta.linking"), false);
        self.jobs.game_link_rawg(
            game_id.to_string(),
            game,
            rawg_id,
            self.library.settings.clone(),
        );
    }

    pub fn resolve_this_game_ids(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.jobs
            .resolve_game_ids(game_id.to_string(), game, self.library.settings.clone());
    }

    // -----------------------------------------------------------------------
    // Modale d'édition : recherche de métadonnées en ligne, IGDB, DLL
    // -----------------------------------------------------------------------

    /// Recherche Steam ou RAWG depuis la modale d'édition, sur le nom saisi
    /// dans le formulaire (comme `metaSearch` dans Tauri).
    pub fn edit_meta_search(&mut self, kind: MetadataSearchKind) {
        let Some(Modal::Edit(form)) = self.modal.as_mut() else {
            return;
        };
        let query = form.name.trim().to_string();
        if query.len() < 2 {
            return;
        }
        form.meta.kind = Some(kind);
        form.meta.query = query.clone();
        form.meta.loading = true;
        form.meta.steam = None;
        form.meta.rawg = None;
        let settings = self.library.settings.clone();
        match kind {
            MetadataSearchKind::Steam => self.jobs.steam_search(query, settings),
            MetadataSearchKind::Rawg => self.jobs.rawg_search(query, settings),
        }
    }

    /// Choisit un résultat Steam dans la modale d'édition : remplit l'AppID.
    pub fn edit_meta_pick_steam(&mut self, app_id: u32) {
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.steam_app_id = app_id.to_string();
            form.meta.kind = None;
            form.meta.loading = false;
            form.meta.steam = None;
            form.meta.rawg = None;
        }
    }

    /// Choisit un résultat RAWG dans la modale d'édition : remplit le RAWG ID.
    pub fn edit_meta_pick_rawg(&mut self, rawg_id: u64) {
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.rawg_id = rawg_id.to_string();
            form.meta.kind = None;
            form.meta.loading = false;
            form.meta.steam = None;
            form.meta.rawg = None;
        }
    }

    /// Résout l'IGDB ID du jeu édité et remplit le champ du formulaire.
    pub fn edit_resolve_igdb(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_mut() else {
            return;
        };
        if form.meta.igdb_busy {
            return;
        }
        let Some(game) = self.library.get(&form.game_id).cloned() else {
            return;
        };
        form.meta.igdb_busy = true;
        let id = form.game_id.clone();
        self.jobs
            .game_resolve_igdb(id, game, self.library.settings.clone());
    }

    /// Analyse le dossier DLL saisi dans la modale d'édition.
    pub fn edit_scan_dlls(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_mut() else {
            return;
        };
        if form.dlls_loading {
            return;
        }
        let Some(game) = self.library.get(&form.game_id).cloned() else {
            return;
        };
        let folder = Some(form.dll_source.trim().to_string());
        form.dlls_loading = true;
        form.dlls = None;
        let id = form.game_id.clone();
        self.jobs.detect_game_dlls(id, game, folder);
    }

    // -----------------------------------------------------------------------
    // Illustrations : propositions, choix, import
    // -----------------------------------------------------------------------

    pub fn open_artwork_candidates(
        &mut self,
        game_id: &str,
        query: Option<String>,
        kind: Option<AssetKind>,
    ) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        self.artwork_seq += 1;
        let request_id = self.artwork_seq;
        let query = query
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| game.name.clone());
        self.modal = Some(Modal::ArtworkCandidates(Box::new(ArtworkCandidatesState {
            game_id: game_id.to_string(),
            request_id,
            query: query.clone(),
            loading: true,
            result: None,
            kind,
        })));
        self.jobs.artwork_candidates(
            request_id,
            game_id.to_string(),
            game.name.clone(),
            Some(query),
            kind,
            self.library.settings.clone(),
        );
    }

    pub fn search_artwork_candidates(&mut self) {
        let Some(Modal::ArtworkCandidates(state)) = self.modal.as_mut() else {
            return;
        };
        let query = state.query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let Some(game) = self.library.get(&state.game_id).cloned() else {
            return;
        };
        self.artwork_seq += 1;
        let request_id = self.artwork_seq;
        state.request_id = request_id;
        state.loading = true;
        state.result = None;
        let game_id = state.game_id.clone();
        let kind = state.kind;
        self.jobs.artwork_candidates(
            request_id,
            game_id,
            game.name,
            Some(query),
            kind,
            self.library.settings.clone(),
        );
    }

    pub fn choose_artwork_candidate(&mut self, candidate: &ArtworkCandidate) {
        let Some(kind) = parse_kind(&candidate.kind) else {
            return;
        };
        let Some(Modal::ArtworkCandidates(state)) = self.modal.as_ref() else {
            return;
        };
        let game_id = state.game_id.clone();
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.modal = None;
        self.jobs
            .artwork_choose(game_id, kind, candidate.url.clone());
    }

    pub fn on_metadata_event(&mut self, event: MetadataEvent) {
        match event {
            MetadataEvent::Media { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.media_loading = false;
                    detail.media = Some(result);
                }
            }
            MetadataEvent::Hltb {
                game_id,
                title: _,
                result,
            } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.hltb_done = true;
                    detail.hltb = result.ok();
                }
            }
            MetadataEvent::ProtonDb {
                game_id,
                app_id: _,
                result,
            } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.protondb_done = true;
                    detail.protondb = result.ok();
                }
            }
            MetadataEvent::Playtime { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.store_playtime_done = true;
                    detail.store_playtime = result.ok();
                }
            }
            MetadataEvent::Recommendations { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.reco_done = true;
                    detail.reco = result.ok();
                }
            }
            MetadataEvent::ExtendedMetadata { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.extmeta_loading = false;
                    detail.extmeta_done = true;
                    detail.extmeta = result.ok();
                }
            }
            MetadataEvent::RawgSearch { query, result } => {
                let mut handled = false;
                if let Some(Modal::MetadataSearch(state)) = self.modal.as_mut()
                    && state.kind == MetadataSearchKind::Rawg
                    && state.query.trim() == query.trim()
                {
                    state.loading = false;
                    state.rawg = Some(result.clone());
                    handled = true;
                }
                if !handled
                    && let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.meta.kind == Some(MetadataSearchKind::Rawg)
                    && form.meta.query.trim() == query.trim()
                {
                    form.meta.loading = false;
                    form.meta.rawg = Some(result);
                }
            }
            MetadataEvent::SteamSearch { query, result } => {
                let mut handled = false;
                if let Some(Modal::MetadataSearch(state)) = self.modal.as_mut()
                    && state.kind == MetadataSearchKind::Steam
                    && state.query.trim() == query.trim()
                {
                    state.loading = false;
                    state.steam = Some(result.clone());
                    handled = true;
                }
                if !handled
                    && let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.meta.kind == Some(MetadataSearchKind::Steam)
                    && form.meta.query.trim() == query.trim()
                {
                    form.meta.loading = false;
                    form.meta.steam = Some(result.clone());
                    handled = true;
                }
                if !handled
                    && let Some(Modal::Add(form)) = self.modal.as_mut()
                    && form.name.trim() == query.trim()
                {
                    form.steam_loading = false;
                    form.steam_hits = Some(result);
                }
            }
            MetadataEvent::SteamPreview { app_id, result } => {
                if let Some(Modal::Add(form)) = self.modal.as_mut()
                    && form.selected_app == Some(app_id)
                {
                    form.preview_loading = false;
                    form.steam_preview = Some(result);
                }
            }
            MetadataEvent::GameUpdated { game_id, result } => {
                // Résolution IGDB depuis la modale d'édition : comme Tauri,
                // la fiche est persistée tout de suite (IGDB ID, et AppID
                // Steam seulement s'il manquait), le champ IGDB du formulaire
                // est mis à jour, mais pas son champ Steam ni le reste de la
                // fiche tant que l'utilisateur n'a pas enregistré.
                let edit_target = matches!(
                    self.modal.as_ref(),
                    Some(Modal::Edit(form)) if form.game_id == game_id && form.meta.igdb_busy
                );
                if edit_target {
                    if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                        form.meta.igdb_busy = false;
                        if let Ok(delta) = &result
                            && let Some(id) = delta.fetched.igdb_id
                        {
                            form.igdb_id = id.to_string();
                        }
                    }
                    match &result {
                        Ok(delta) => {
                            let mut changed = false;
                            if let Some(game) = self.library.get_mut(&game_id) {
                                if let Some(id) = delta.fetched.igdb_id
                                    && game.igdb_id != Some(id)
                                {
                                    game.igdb_id = Some(id);
                                    changed = true;
                                }
                                if game.steam_app_id.is_none()
                                    && let Some(app_id) = delta.fetched.steam_app_id
                                {
                                    game.steam_app_id = Some(app_id);
                                    changed = true;
                                }
                            }
                            if changed {
                                self.mark_dirty();
                                self.save_background();
                            }
                        }
                        Err(error) => {
                            self.toast(format!("{} : {error}", tr("toast.error")), true);
                        }
                    }
                    return;
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.meta_refreshing = false;
                }
                // Recherche automatique d'illustrations depuis « Personnaliser ».
                let customize_open = if let Some(Modal::Customize(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                {
                    form.auto_busy = false;
                    true
                } else {
                    false
                };
                match result {
                    Ok(delta) => {
                        self.apply_game_delta(&game_id, delta);
                        if customize_open {
                            // Tauri affiche « Enregistré » à la fin de l'action,
                            // même si aucune illustration n'a changé.
                            self.toast(tr("toast.saved"), false);
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MetadataEvent::IdsResolved { updates } => {
                let mut changed = false;
                for update in updates {
                    if let Some(game) = self.library.get_mut(&update.game_id)
                        && extra_metadata::merge_ids(game, &update)
                    {
                        changed = true;
                    }
                }
                if changed {
                    self.mark_dirty();
                    self.save_background();
                }
            }
            MetadataEvent::ArtworkCandidates {
                request_id,
                game_id,
                query: _,
                result,
            } => {
                if let Some(Modal::Customize(form)) = self.modal.as_mut()
                    && form.request_id == request_id
                    && form.game_id == game_id
                {
                    form.candidates_loading = false;
                    form.candidates = Some(result);
                } else if let Some(Modal::ArtworkCandidates(state)) = self.modal.as_mut()
                    && state.request_id == request_id
                    && state.game_id == game_id
                {
                    state.loading = false;
                    state.result = Some(result);
                }
            }
            MetadataEvent::ArtworkChosen { game_id, result }
            | MetadataEvent::ArtworkImported { game_id, result } => match result {
                Ok(choice) => {
                    if let Some(game) = self.library.get_mut(&game_id) {
                        game.artwork.set(choice.kind, choice.path);
                    }
                    self.mark_dirty();
                    self.save_background();
                    self.toast(tr("detail.artworkUpdated"), false);
                }
                Err(error) => {
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
            },
            MetadataEvent::ArtworkFilled {
                game_id,
                filled,
                kinds,
            } => {
                let mut changed = false;
                if let Some(game) = self.library.get_mut(&game_id) {
                    let before = game.clone();
                    extra_metadata::merge_filled_game(game, &filled, &kinds);
                    changed = *game != before;
                }
                if changed {
                    self.mark_dirty();
                    self.save_background();
                }
            }
            MetadataEvent::ArtworkBackfillDone => {}
        }
    }

    fn apply_game_delta(&mut self, game_id: &str, delta: GameDelta) {
        let warnings = delta.warnings.clone();
        let mut changed = false;
        if let Some(game) = self.library.get_mut(game_id) {
            changed = extra_metadata::apply_game_delta(game, &delta);
        }
        if changed {
            self.mark_dirty();
            self.save_background();
        }
        if changed {
            self.toast(tr("toast.saved"), false);
        } else if warnings.is_empty() {
            self.toast(tr("meta.nothingNew"), false);
        }
        if !warnings.is_empty() {
            self.toast(warnings.join(" · "), false);
        }
        // Les nouvelles données peuvent débloquer ProtonDB et les médias.
        let (retry_protondb, reload_media) = match self.detail.as_ref() {
            Some(detail) if detail.game_id == game_id => {
                (detail.protondb.is_none(), detail.media.is_some())
            }
            _ => (false, false),
        };
        if retry_protondb
            && let Some(app_id) = self.library.get(game_id).and_then(|game| game.steam_app_id)
        {
            self.jobs.fetch_protondb(game_id.to_string(), app_id);
        }
        if reload_media {
            if let Some(detail) = self.detail.as_mut() {
                detail.media = None;
                detail.media_loading = false;
            }
            self.ensure_media(game_id);
        }
    }

    // -----------------------------------------------------------------------
    // Ajout : recherche Steam et aperçu
    // -----------------------------------------------------------------------

    pub fn add_steam_query_changed(&mut self) {
        let Some(Modal::Add(form)) = self.modal.as_mut() else {
            return;
        };
        form.selected_app = None;
        form.steam_preview = None;
        let query = form.name.trim().to_string();
        if query.chars().count() < 2 {
            form.steam_hits = None;
            form.steam_loading = false;
            return;
        }
        form.steam_loading = true;
        self.jobs.steam_search(query, self.library.settings.clone());
    }

    pub fn pick_add_steam_hit(&mut self, hit: &SteamHitItem) {
        let Some(Modal::Add(form)) = self.modal.as_mut() else {
            return;
        };
        form.selected_app = Some(hit.app_id);
        form.name = hit.name.clone();
        form.steam_preview = None;
        form.preview_loading = true;
        self.jobs
            .steam_preview(hit.app_id, self.library.settings.clone());
    }
}
