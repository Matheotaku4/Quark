//! Provider title matching and installation lifecycle state.

use super::model::{InstallState, ManualGameGroup, ProviderGame, ProviderGameKey};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum OperationState {
    Queued,
    Running {
        progress: Option<f32>,
        message: String,
    },
    Succeeded {
        install_path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstallOperation {
    pub key: ProviderGameKey,
    pub destination: PathBuf,
    pub state: OperationState,
}

impl InstallOperation {
    pub fn new(key: ProviderGameKey, destination: PathBuf) -> Self {
        Self {
            key,
            destination,
            state: OperationState::Queued,
        }
    }

    pub fn start(&mut self) {
        self.state = OperationState::Running {
            progress: None,
            message: "Installation en cours".into(),
        };
    }

    pub fn complete_verified(&mut self, install_path: PathBuf) -> Result<(), String> {
        if !matches!(self.state, OperationState::Running { .. }) {
            return Err("installation non confirmée ou non démarrée".into());
        }
        if !install_path.is_absolute() || !install_path.is_dir() {
            return Err("dossier d'installation absent ou invalide".into());
        }
        let destination = self
            .destination
            .canonicalize()
            .map_err(|_| "destination d'installation absente ou invalide".to_string())?;
        let install_path = install_path
            .canonicalize()
            .map_err(|_| "dossier d'installation absent ou invalide".to_string())?;
        if !install_path.starts_with(&destination) {
            return Err("installation détectée hors du dossier de destination choisi".into());
        }
        self.state = OperationState::Succeeded { install_path };
        Ok(())
    }
}

/// Remet d'aplomb les états laissés par une installation interrompue.
///
/// Aucun téléchargement ne survit à la fermeture de Quark : un état
/// transitoire au démarrage est donc périmé. Si le dossier existe encore, le
/// jeu est réellement installé ; sinon il redevient disponible au
/// téléchargement. Sans cela, un jeu Epic présent sur le disque restait
/// bloqué sur « Installation… » pour toujours.
pub fn recover_interrupted_installs(games: &mut [ProviderGame]) -> usize {
    let mut recovered = 0;
    for game in games {
        if matches!(
            game.install_state,
            InstallState::Installing
                | InstallState::Queued
                | InstallState::Updating
                | InstallState::Repairing
        ) {
            let installed = game.install_path.as_ref().is_some_and(|path| {
                crate::providers::install_directory_is_complete(&game.key, path)
            });
            game.install_state = if installed {
                InstallState::Installed
            } else {
                InstallState::NotInstalled
            };
            if !installed {
                game.install_path = None;
            }
            recovered += 1;
        }
    }
    recovered
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchCandidate {
    pub normalized_title: String,
    pub members: Vec<ProviderGameKey>,
}

pub fn match_candidates(games: &[ProviderGame]) -> Vec<MatchCandidate> {
    let mut grouped: std::collections::BTreeMap<String, Vec<ProviderGameKey>> =
        std::collections::BTreeMap::new();
    for game in games {
        let title = normalize_title(&game.title);
        if !title.is_empty() {
            grouped.entry(title).or_default().push(game.key.clone());
        }
    }
    grouped
        .into_iter()
        .filter_map(|(normalized_title, members)| {
            (members.len() > 1).then_some(MatchCandidate {
                normalized_title,
                members,
            })
        })
        .collect()
}

pub fn normalize_title(title: &str) -> String {
    title
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric())
        .collect()
}

pub fn merge_group(members: &[ProviderGameKey]) -> Result<ManualGameGroup, String> {
    if members.len() < 2 {
        return Err("une fusion manuelle nécessite au moins deux jeux".into());
    }
    let unique: std::collections::HashSet<_> = members.iter().collect();
    if unique.len() != members.len() {
        return Err("un même jeu ne peut pas apparaître deux fois dans un groupe".into());
    }
    Ok(ManualGameGroup {
        members: members.to_vec(),
    })
}

pub fn split_member(group: &mut ManualGameGroup, member: &ProviderGameKey) {
    group.members.retain(|candidate| candidate != member);
}

/// Chemin comparable pour les contrôles de sécurité : `~` développé puis
/// canonicalisé quand le dossier existe (liens symboliques résolus). Pour un
/// dossier absent, le plus long ancêtre existant est canonicalisé puis la fin
/// du chemin est recollée.
pub fn comparable_path(path: &Path) -> PathBuf {
    let expanded = PathBuf::from(crate::config::expand_tilde(&path.to_string_lossy()));
    if let Ok(canonical) = expanded.canonicalize() {
        return canonical;
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = expanded.as_path();
    loop {
        if let Ok(canonical) = probe.canonicalize() {
            let mut out = canonical;
            for part in tail.iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = probe.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = probe.parent() else {
            break;
        };
        probe = parent;
    }
    expanded
}

/// Vrai si `path` est `root` ou se trouve dedans, après normalisation.
pub fn path_within(path: &Path, root: &Path) -> bool {
    let path = comparable_path(path);
    let root = comparable_path(root);
    path == root || path.starts_with(&root)
}

/// Supprime le dossier d'une installation de boutique après confirmation.
///
/// La vérification est volontairement stricte : un dossier racine, le dossier
/// personnel ou un chemin hors de la racine choisie ne sont jamais supprimés.
/// Les fichiers de sauvegarde et le préfixe Proton vivent ailleurs et restent
/// intacts.
pub fn remove_install_directory(
    path: &std::path::Path,
    install_root: &std::path::Path,
) -> Result<(), String> {
    if !path.is_absolute() || !install_root.is_absolute() {
        return Err("chemin d'installation ou racine non absolu".to_string());
    }
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| "dossier d'installation introuvable".to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("suppression refusée : le dossier est un lien symbolique".to_string());
    }
    let canonical = path
        .canonicalize()
        .map_err(|_| "dossier d'installation introuvable".to_string())?;
    let root = install_root
        .canonicalize()
        .map_err(|_| "racine d'installation introuvable".to_string())?;
    if !canonical.is_dir() || !root.is_dir() {
        return Err("chemin d'installation invalide".to_string());
    }
    // Le dossier doit être strictement sous la racine choisie à l'installation.
    // Un chemin fournisseur corrompu ne peut donc plus viser Documents ou $HOME.
    if canonical == root || !canonical.starts_with(&root) {
        return Err("suppression refusée : dossier hors de la racine d'installation".to_string());
    }
    if canonical.components().count() < 3 {
        return Err("suppression refusée : dossier trop haut dans l'arborescence".to_string());
    }
    std::fs::remove_dir_all(&canonical)
        .map_err(|_| "suppression du dossier d'installation impossible".to_string())
}

/// Dossiers qu'une suppression de jeu ne doit jamais emporter : dossier
/// personnel et ses sous-dossiers usuels, racine d'installation, bibliothèques
/// Steam et dossiers système.
pub fn protected_game_directories(settings: &crate::config::Settings) -> Vec<PathBuf> {
    let home = crate::config::home_dir();
    let mut protected = vec![
        home.clone(),
        home.join("Desktop"),
        home.join("Documents"),
        home.join("Downloads"),
        home.join("Music"),
        home.join("Pictures"),
        home.join("Videos"),
        settings.install_root(),
    ];
    for root in crate::proton::steam_root_candidates() {
        protected.push(root.join("steamapps"));
        protected.push(root.join("steamapps/common"));
    }
    protected.extend(
        [
            "/usr", "/opt", "/mnt", "/media", "/home", "/var", "/etc", "/bin", "/lib", "/lib64",
            "/srv", "/tmp",
        ]
        .into_iter()
        .map(PathBuf::from),
    );
    protected
}

/// Variante testable de [`remove_game_directory`] : les chemins protégés et les
/// autres jeux sont fournis par l'appelant. Un dossier déjà absent compte comme
/// supprimé.
pub fn remove_game_directory_with(
    path: &Path,
    allowed_root: Option<&Path>,
    protected: &[PathBuf],
    other_games: &[PathBuf],
) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("suppression refusée : chemin non absolu".to_string());
    }
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        // Un dossier absent est déjà supprimé : la fiche du jeu doit pouvoir
        // partir même si les fichiers ont été effacés à la main.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("dossier du jeu introuvable".to_string()),
    };
    if metadata.file_type().is_symlink() {
        return Err("suppression refusée : le dossier est un lien symbolique".to_string());
    }
    let canonical = match path.canonicalize() {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("dossier du jeu introuvable".to_string()),
    };
    if !canonical.is_dir() {
        return Err("suppression refusée : ce n'est pas un dossier".to_string());
    }
    for protected in protected {
        if let Ok(dir) = protected.canonicalize()
            && (canonical == dir || dir.starts_with(&canonical))
        {
            return Err("suppression refusée : dossier partagé ou système".to_string());
        }
    }
    if canonical.components().count() < 3 {
        return Err("suppression refusée : dossier trop haut dans l'arborescence".to_string());
    }
    for protected in [crate::config::config_dir(), crate::config::prefix_root()] {
        if let Ok(dir) = protected.canonicalize()
            && dir.starts_with(&canonical)
        {
            return Err("suppression refusée : dossier de Quark".to_string());
        }
    }
    for other in other_games {
        if let Ok(other) = other.canonicalize()
            && other.starts_with(&canonical)
        {
            return Err("suppression refusée : le dossier contient d'autres jeux".to_string());
        }
    }
    if let Some(root) = allowed_root {
        let root = root
            .canonicalize()
            .map_err(|_| "racine d'installation introuvable".to_string())?;
        if canonical == root || !canonical.starts_with(&root) {
            return Err("suppression refusée : dossier hors de la racine autorisée".to_string());
        }
    }
    std::fs::remove_dir_all(&canonical)
        .map_err(|_| "suppression du dossier du jeu impossible".to_string())
}

pub fn remove_game_directory(path: &Path, allowed_root: Option<&Path>) -> Result<(), String> {
    let settings = crate::config::Settings::default();
    remove_game_directory_with(
        path,
        allowed_root,
        &protected_game_directories(&settings),
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::model::{InstallState, Provider, ProviderGame, ProviderGameKey};

    fn record(provider: Provider, id: &str, title: &str) -> ProviderGame {
        ProviderGame {
            key: ProviderGameKey {
                provider,
                product_id: id.into(),
            },
            title: title.into(),
            owned: true,
            install_path: None,
            install_root: None,
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            cover_url: None,
            install_exe: None,
            install_state: InstallState::NotInstalled,
            quark_game_id: None,
            capabilities: Default::default(),
            last_synced: None,
        }
    }

    #[test]
    fn exact_normalized_titles_match_but_near_matches_remain_separate() {
        let games = vec![
            record(Provider::Steam, "1", "The Witcher 3: Wild Hunt"),
            record(Provider::Epic, "witcher", "the witcher 3 wild hunt"),
            record(Provider::Gog, "witcher-gog", "The Witcher 3"),
            record(Provider::Epic, "portal", "Portal 2"),
        ];
        let groups = match_candidates(&games);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].members.len(), 2);
        assert_eq!(groups[0].members[0].product_id, "1");
        assert_eq!(groups[0].members[1].product_id, "witcher");
    }

    #[test]
    fn manual_merge_rejects_duplicate_keys_and_split_removes_only_selected_member() {
        let first = ProviderGameKey {
            provider: Provider::Steam,
            product_id: "1".into(),
        };
        let second = ProviderGameKey {
            provider: Provider::Epic,
            product_id: "2".into(),
        };
        assert!(merge_group(&[first.clone(), first.clone()]).is_err());
        let mut group = merge_group(&[first.clone(), second.clone()]).unwrap();
        split_member(&mut group, &first);
        assert_eq!(group.members, vec![second]);
        split_member(
            &mut group,
            &ProviderGameKey {
                provider: Provider::Gog,
                product_id: "missing".into(),
            },
        );
        assert_eq!(group.members.len(), 1);
    }

    #[test]
    fn success_requires_running_operation_and_an_existing_install_directory() {
        let key = ProviderGameKey {
            provider: Provider::Epic,
            product_id: "app".into(),
        };
        let mut operation = InstallOperation::new(key, std::env::temp_dir());
        let directory =
            std::env::temp_dir().join(format!("quark-install-ok-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        assert!(operation.complete_verified(directory.clone()).is_err());
        operation.start();
        operation.complete_verified(directory.clone()).unwrap();
        assert_eq!(
            operation.state,
            OperationState::Succeeded {
                install_path: directory.clone().canonicalize().unwrap()
            }
        );
        let missing = directory.join("not-installed");
        assert!(operation.complete_verified(missing).is_err());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn une_installation_interrompue_est_reclassee_au_demarrage() {
        let root =
            std::env::temp_dir().join(format!("quark-install-recover-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut installed = record(Provider::Epic, "installed", "Déjà là");
        installed.install_state = InstallState::Installing;
        installed.install_path = Some(root.clone());
        let mut missing = record(Provider::Gog, "missing", "Absent");
        missing.install_state = InstallState::Queued;
        missing.install_path = Some(root.join("disparu"));
        let untouched = record(Provider::Steam, "kept", "Intact");
        let mut games = vec![installed, missing, untouched];

        assert_eq!(recover_interrupted_installs(&mut games), 2);
        // Le dossier existe : le jeu est réellement installé.
        assert_eq!(games[0].install_state, InstallState::Installed);
        assert_eq!(games[0].install_path.as_deref(), Some(root.as_path()));
        // Le dossier a disparu : le jeu redevient installable.
        assert_eq!(games[1].install_state, InstallState::NotInstalled);
        assert!(games[1].install_path.is_none());
        assert_eq!(games[2].install_state, InstallState::NotInstalled);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn installation_is_rejected_when_verified_path_is_outside_selected_destination() {
        let root = std::env::temp_dir().join(format!("quark-install-root-{}", std::process::id()));
        let outside =
            std::env::temp_dir().join(format!("quark-install-outside-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let key = ProviderGameKey {
            provider: Provider::Epic,
            product_id: "app".into(),
        };
        let mut operation = InstallOperation::new(key, root.clone());
        operation.start();
        assert!(operation.complete_verified(outside.clone()).is_err());
        assert!(matches!(operation.state, OperationState::Running { .. }));
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(outside);
    }

    #[test]
    fn la_suppression_d_un_dossier_installe_refuse_les_chemins_dangereux() {
        let root = std::env::temp_dir().join(format!("quark-remove-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(remove_install_directory(std::path::Path::new("relative/path"), &root).is_err());
        assert!(remove_install_directory(std::path::Path::new("/"), &root).is_err());
        assert!(remove_install_directory(&crate::config::home_dir(), &root).is_err());
        let game = root.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("data.bin"), b"x").unwrap();
        assert!(remove_install_directory(&game, &root).is_ok());
        assert!(!game.exists());
        let _ = std::fs::remove_dir_all(&root);
        assert!(remove_install_directory(&game, &root).is_err());
    }

    #[test]
    fn une_reprise_gog_exige_un_manifeste_complet() {
        let root = std::env::temp_dir().join(format!(
            "quark-install-recover-gog-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut incomplete = record(Provider::Gog, "123", "Jeu GOG");
        incomplete.install_state = InstallState::Installing;
        incomplete.install_path = Some(root.clone());
        let mut games = vec![incomplete];
        assert_eq!(recover_interrupted_installs(&mut games), 1);
        assert_eq!(games[0].install_state, InstallState::NotInstalled);
        assert!(games[0].install_path.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn la_suppression_refuse_un_lien_symbolique_et_une_racine_differente() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "quark-remove-links-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let outside = root.join("ailleurs");
        std::fs::create_dir_all(&outside).unwrap();
        let link = root.join("Jeu");
        symlink(&outside, &link).unwrap();
        assert!(remove_install_directory(&link, &root).is_err());
        assert!(outside.exists());
        let other = std::env::temp_dir().join(format!(
            "quark-remove-other-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::create_dir_all(&other).unwrap();
        let game = other.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        assert!(remove_install_directory(&game, &root).is_err());
        assert!(game.exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn remove_game_directory_refuse_les_chemins_dangereux() {
        assert!(remove_game_directory(std::path::Path::new("Games/Foo"), None).is_err());
        assert!(remove_game_directory(std::path::Path::new("/"), None).is_err());
        assert!(remove_game_directory(&crate::config::home_dir(), None).is_err());
        assert!(remove_game_directory(std::path::Path::new("/tmp"), None).is_err());
    }

    #[test]
    fn remove_game_directory_refuse_un_lien_et_une_racine_etrangere() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("quark-rmgame-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let games = base.join("home/Games");
        std::fs::create_dir_all(games.join("Foo")).unwrap();
        std::fs::create_dir_all(base.join("home/Autre")).unwrap();
        symlink(games.join("Foo"), base.join("lien")).unwrap();

        assert!(remove_game_directory(&base.join("lien"), Some(&games)).is_err());
        assert!(remove_game_directory(&base.join("home/Autre"), Some(&games)).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_game_directory_supprime_un_dossier_de_jeu_sous_la_racine() {
        let base = std::env::temp_dir().join(format!("quark-rmgame-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let games = base.join("home/Games");
        std::fs::create_dir_all(games.join("Foo/sub")).unwrap();
        std::fs::write(games.join("Foo/sub/game.exe"), b"x").unwrap();

        remove_game_directory(&games.join("Foo"), Some(&games)).unwrap();
        assert!(!games.join("Foo").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn un_dossier_deja_absent_est_considere_comme_supprime() {
        let base =
            std::env::temp_dir().join(format!("quark-rmgame-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let games = base.join("home/Games");
        std::fs::create_dir_all(&games).unwrap();

        remove_game_directory(&games.join("Disparu"), Some(&games)).unwrap();
        assert!(!games.join("Disparu").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn comparable_path_developpe_tilde_et_resout_les_liens() {
        let home = crate::config::home_dir();
        assert_eq!(
            comparable_path(Path::new("~/QuarkTest")),
            comparable_path(&home.join("QuarkTest"))
        );
        let base = std::env::temp_dir().join(format!(
            "quark-paths-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let real = base.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = base.join("lien");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(comparable_path(&link), comparable_path(&real));
        assert!(path_within(&link.join("jeu"), &real));
        assert!(!path_within(&real, &link.join("jeu")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_game_directory_with_protege_les_dossiers_partages_et_les_autres_jeux() {
        let base = std::env::temp_dir().join(format!("quark-rmgame-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let downloads = home.join("Downloads");
        let games = home.join("Games");
        let target = games.join("Foo");
        let shared = games.join("Partage");
        let other_exe = shared.join("Autre/jeu.exe");
        let other_dir = shared.join("Autre");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::create_dir_all(other_exe.parent().unwrap()).unwrap();
        std::fs::write(&other_exe, b"x").unwrap();
        std::fs::create_dir_all(downloads.join("Sous")).unwrap();

        let protected = vec![
            home.clone(),
            downloads.clone(),
            games.clone(),
            PathBuf::from("/usr"),
            PathBuf::from("/opt"),
            PathBuf::from("/mnt"),
            PathBuf::from("/media"),
            PathBuf::from("/home"),
            PathBuf::from("/var"),
            PathBuf::from("/etc"),
            PathBuf::from("/bin"),
            PathBuf::from("/lib"),
            PathBuf::from("/lib64"),
            PathBuf::from("/srv"),
            PathBuf::from("/tmp"),
        ];

        for path in [&home, &downloads, &games] {
            assert_eq!(
                remove_game_directory_with(path, None, &protected, &[]).unwrap_err(),
                "suppression refusée : dossier partagé ou système"
            );
        }
        for path in [
            "/usr", "/opt", "/mnt", "/media", "/home", "/var", "/etc", "/bin", "/lib", "/lib64",
            "/srv", "/tmp",
        ] {
            assert!(
                remove_game_directory_with(Path::new(path), None, &protected, &[]).is_err(),
                "{path} doit être refusé"
            );
        }

        remove_game_directory_with(&target, Some(&games), &protected, &[]).unwrap();
        assert!(!target.exists());
        remove_game_directory_with(&downloads.join("Sous"), Some(&downloads), &protected, &[])
            .unwrap();
        assert!(!downloads.join("Sous").exists());
        assert!(downloads.exists());

        for other in [&other_exe, &other_dir] {
            assert_eq!(
                remove_game_directory_with(&shared, None, &protected, std::slice::from_ref(other))
                    .unwrap_err(),
                "suppression refusée : le dossier contient d'autres jeux"
            );
        }
        assert!(shared.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
