//! Icône de notification (StatusNotifierItem), comme la version Tauri.
//!
//! Le service `org.kde.StatusNotifierWatcher` du bureau reçoit l'icône par
//! D-Bus (via `ksni`). Le menu contient « Ouvrir / Fermer Quark », les cinq
//! derniers jeux lancés et la sortie. Chaque action est envoyée à la boucle
//! principale par le canal des tâches de fond (`BackendEvent::Tray`).

use crate::backend::{BackendEvent, Jobs};
use ksni::blocking::{Handle, TrayMethods};
use ksni::{Status, Tray};
use quark::config::UiLanguage;
use std::sync::{Arc, Mutex};

/// Action demandée depuis le menu ou un clic sur l'icône.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// Clic sur l'icône : masque la fenêtre si elle est visible, sinon l'affiche.
    ToggleWindow,
    /// Entrée « Ouvrir Quark ».
    OpenWindow,
    /// Lance un jeu récent depuis le menu.
    LaunchRecent(String),
    /// Entrée « Fermer Quark » : quitte, ou demande confirmation si besoin.
    QuitRequest,
}

/// État partagé entre l'interface et le service D-Bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    pub language: UiLanguage,
    /// `false` : icône en veille (statut Passif), `true` : active.
    pub visible: bool,
    /// Cinq derniers jeux : (identifiant, nom affiché).
    pub recent: Vec<(String, String)>,
}

impl TrayState {
    pub fn open_label(&self) -> &'static str {
        tray_labels(self.language).0
    }

    pub fn quit_label(&self) -> &'static str {
        tray_labels(self.language).1
    }
}

/// Libellés du menu selon la langue de l'interface, comme Tauri.
pub fn tray_labels(language: UiLanguage) -> (&'static str, &'static str) {
    match language {
        UiLanguage::French => ("Ouvrir Quark", "Fermer Quark"),
        UiLanguage::English => ("Open Quark", "Close Quark"),
        UiLanguage::Spanish => ("Abrir Quark", "Cerrar Quark"),
        UiLanguage::German => ("Quark öffnen", "Quark schließen"),
        UiLanguage::Portuguese => ("Abrir o Quark", "Fechar o Quark"),
        UiLanguage::Russian => ("Открыть Quark", "Закрыть Quark"),
    }
}

/// Une session D-Bus est disponible : le bureau peut héberger l'icône.
pub fn available() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|value| !value.is_empty())
}

/// Icône et menu exposés sur D-Bus.
pub struct QuarkTray {
    state: Arc<Mutex<TrayState>>,
    jobs: Jobs,
}

impl QuarkTray {
    fn send(&self, action: TrayAction) {
        self.jobs.send(BackendEvent::Tray(action));
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, TrayState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Tray for QuarkTray {
    fn id(&self) -> String {
        "quark".to_string()
    }

    fn title(&self) -> String {
        "Quark".to_string()
    }

    fn status(&self) -> Status {
        if self.locked().visible {
            Status::Active
        } else {
            Status::Passive
        }
    }

    /// Icône 128×128 : l'ancienne version stocke les octets en RGBA, ksni
    /// attend du BGRA (ARGB little-endian).
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let rgba = include_bytes!("../assets/icon.rgba");
        let mut data = Vec::with_capacity(rgba.len());
        for pixel in rgba.as_chunks::<4>().0 {
            data.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
        }
        vec![ksni::Icon {
            width: 128,
            height: 128,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayAction::ToggleWindow);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let (open, quit, recent) = {
            let state = self.locked();
            (
                state.open_label().to_string(),
                state.quit_label().to_string(),
                state.recent.clone(),
            )
        };
        let mut items: Vec<ksni::MenuItem<Self>> = vec![
            StandardItem {
                label: open,
                icon_name: "window-new".to_string(),
                activate: Box::new(|this: &mut Self| this.send(TrayAction::OpenWindow)),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
        ];
        let has_recent = !recent.is_empty();
        for (id, name) in recent {
            items.push(
                StandardItem {
                    label: name,
                    icon_name: "media-playback-start".to_string(),
                    activate: Box::new(move |this: &mut Self| {
                        this.send(TrayAction::LaunchRecent(id.clone()));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        if has_recent {
            items.push(ksni::MenuItem::Separator);
        }
        items.push(
            StandardItem {
                label: quit,
                icon_name: "application-exit".to_string(),
                activate: Box::new(|this: &mut Self| this.send(TrayAction::QuitRequest)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

/// Icône enregistrée auprès du bureau.
pub struct TrayService {
    handle: Handle<QuarkTray>,
    state: Arc<Mutex<TrayState>>,
}

impl TrayService {
    /// Enregistre l'icône (`org.kde.StatusNotifierWatcher`). Bloque jusqu'à
    /// l'enregistrement, comme `ksni::blocking::TrayMethods::spawn`.
    pub fn spawn(jobs: Jobs, state: TrayState) -> Result<Self, String> {
        let state = Arc::new(Mutex::new(state));
        let tray = QuarkTray {
            state: Arc::clone(&state),
            jobs,
        };
        let handle = TrayMethods::spawn(tray)
            .map_err(|error| format!("Icône de notification indisponible : {error}"))?;
        Ok(Self { handle, state })
    }

    /// Met à jour la langue, la visibilité et les jeux récents. Le menu
    /// D-Bus n'est reconstruit que si quelque chose a changé.
    pub fn update(&self, language: UiLanguage, visible: bool, recent: Vec<(String, String)>) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let next = TrayState {
            language,
            visible,
            recent,
        };
        if *state == next {
            return;
        }
        *state = next;
        drop(state);
        self.handle.update(|_| {});
    }

    pub fn is_ready(&self) -> bool {
        !self.handle.is_closed()
    }

    pub fn shutdown(&self) {
        self.handle.shutdown().wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::MenuItem;
    use ksni::menu::StandardItem;
    use std::sync::mpsc::{self, Receiver};

    fn fake_tray(state: TrayState) -> (QuarkTray, Receiver<BackendEvent>) {
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        let tray = QuarkTray {
            state: Arc::new(Mutex::new(state)),
            jobs,
        };
        (tray, rx)
    }

    fn state(language: UiLanguage, visible: bool) -> TrayState {
        TrayState {
            language,
            visible,
            recent: vec![
                ("g2".to_string(), "Hades".to_string()),
                ("g1".to_string(), "Hollow Knight".to_string()),
            ],
        }
    }

    #[test]
    fn libelles_du_menu_dans_les_six_langues() {
        assert_eq!(
            tray_labels(UiLanguage::French),
            ("Ouvrir Quark", "Fermer Quark")
        );
        assert_eq!(
            tray_labels(UiLanguage::English),
            ("Open Quark", "Close Quark")
        );
        assert_eq!(
            tray_labels(UiLanguage::Spanish),
            ("Abrir Quark", "Cerrar Quark")
        );
        assert_eq!(
            tray_labels(UiLanguage::German),
            ("Quark öffnen", "Quark schließen")
        );
        assert_eq!(
            tray_labels(UiLanguage::Portuguese),
            ("Abrir o Quark", "Fechar o Quark")
        );
        assert_eq!(
            tray_labels(UiLanguage::Russian),
            ("Открыть Quark", "Закрыть Quark")
        );
    }

    #[test]
    fn icone_et_statut_comme_tauri() {
        let (tray, _rx) = fake_tray(state(UiLanguage::French, true));
        assert_eq!(tray.id(), "quark");
        assert_eq!(tray.title(), "Quark");
        assert_eq!(tray.status(), Status::Active);
        let icons = tray.icon_pixmap();
        assert_eq!(icons.len(), 1);
        assert_eq!((icons[0].width, icons[0].height), (128, 128));
        assert_eq!(icons[0].data.len(), 128 * 128 * 4);
        // Premier pixel RGBA converti en BGRA (octet alpha en tête).
        let rgba = include_bytes!("../assets/icon.rgba");
        assert_eq!(&icons[0].data[..4], &[rgba[3], rgba[0], rgba[1], rgba[2]]);
        let (hidden, _rx2) = fake_tray(state(UiLanguage::French, false));
        assert_eq!(hidden.status(), Status::Passive);
    }

    #[test]
    fn menu_ouvre_lance_et_quitte() {
        let mut tray = fake_tray(state(UiLanguage::English, true)).0;
        let rx = {
            let (mut tray2, rx) = fake_tray(state(UiLanguage::English, true));
            let items = tray2.menu();
            let mut labels: Vec<String> = Vec::new();
            let mut actions: Vec<Option<TrayAction>> = Vec::new();
            for item in &items {
                match item {
                    MenuItem::Separator => labels.push("—".to_string()),
                    MenuItem::Standard(standard) => {
                        labels.push(standard.label.clone());
                        // Le menu est reconstruit à chaque fois : on retrouve
                        // l'action par le libellé.
                        actions.push(match standard.label.as_str() {
                            "Open Quark" => Some(TrayAction::OpenWindow),
                            "Close Quark" => Some(TrayAction::QuitRequest),
                            "Hades" => Some(TrayAction::LaunchRecent("g2".to_string())),
                            "Hollow Knight" => Some(TrayAction::LaunchRecent("g1".to_string())),
                            _ => None,
                        });
                    }
                    _ => {}
                }
            }
            assert_eq!(
                labels,
                [
                    "Open Quark",
                    "—",
                    "Hades",
                    "Hollow Knight",
                    "—",
                    "Close Quark"
                ]
            );
            for item in &items {
                if let MenuItem::Standard(standard) = item {
                    (standard.activate)(&mut tray2);
                }
            }
            rx
        };
        let mut received = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let BackendEvent::Tray(action) = event {
                received.push(action);
            }
        }
        assert_eq!(
            received,
            vec![
                TrayAction::OpenWindow,
                TrayAction::LaunchRecent("g2".to_string()),
                TrayAction::LaunchRecent("g1".to_string()),
                TrayAction::QuitRequest,
            ]
        );
        tray.activate(0, 0);
    }

    #[test]
    fn clic_sur_icone_bascule_la_fenetre() {
        let (mut tray, rx) = fake_tray(state(UiLanguage::French, true));
        tray.activate(10, 20);
        match rx.try_recv() {
            Ok(BackendEvent::Tray(TrayAction::ToggleWindow)) => {}
            _ => panic!("action inattendue"),
        }
    }

    #[test]
    fn menu_sans_jeu_recent() {
        let (tray, _rx) = fake_tray(TrayState {
            language: UiLanguage::Russian,
            visible: true,
            recent: Vec::new(),
        });
        let items = tray.menu();
        let labels: Vec<&str> = items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Standard(StandardItem { label, .. }) => Some(label.as_str()),
                MenuItem::Separator => Some("—"),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["Открыть Quark", "—", "Закрыть Quark"]);
        // Icône et libellés sans jeu récent : aucun lancement récent.
        assert!(items.iter().all(|item| match item {
            MenuItem::Standard(StandardItem { label, .. }) => {
                !label.contains("Hades") && !label.contains("Hollow")
            }
            _ => true,
        }));
    }

    #[test]
    fn disponibilite_depend_de_la_session_dbus() {
        // Ne modifie pas l'environnement (les tests partagent le processus) :
        // on vérifie seulement la cohérence avec la variable courante.
        let expected = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
        assert_eq!(available(), expected);
    }

    // -----------------------------------------------------------------------
    // Test de bout en bout sur une vraie session D-Bus
    // -----------------------------------------------------------------------

    mod bureau {
        use std::sync::Mutex;

        /// Faux bureau : héberge `org.kde.StatusNotifierWatcher` et retient
        /// les icônes enregistrées.
        pub struct Watcher {
            pub items: Mutex<Vec<String>>,
        }

        #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
        impl Watcher {
            fn register_status_notifier_item(&self, service: String) {
                self.items
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(service);
            }

            fn register_status_notifier_host(&self, _service: String) {}

            #[zbus(property)]
            fn registered_status_notifier_items(&self) -> Vec<String> {
                self.items
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone()
            }

            #[zbus(property)]
            fn is_status_notifier_host_registered(&self) -> bool {
                true
            }

            #[zbus(property)]
            fn protocol_version(&self) -> i32 {
                0
            }
        }
    }

    fn menu_labels(proxy: &zbus::blocking::Proxy<'_>) -> Vec<String> {
        use std::collections::HashMap;
        use zvariant::{OwnedValue, Structure, Value};

        #[derive(serde::Deserialize, zvariant::Type)]
        struct MenuNode {
            #[allow(dead_code)]
            id: i32,
            #[allow(dead_code)]
            properties: HashMap<String, OwnedValue>,
            children: Vec<OwnedValue>,
        }

        fn unwrap<'v, 'a>(value: &'v Value<'a>) -> &'v Value<'a> {
            match value {
                Value::Value(inner) => unwrap(inner),
                other => other,
            }
        }

        fn collect(node: &Structure<'_>, labels: &mut Vec<String>) {
            let fields = node.fields();
            if let Some(Value::Dict(props)) = fields.get(1) {
                let mut label: Option<String> = None;
                let mut separator = false;
                for (key, value) in props.iter() {
                    let Value::Str(key) = key else { continue };
                    match (key.as_str(), unwrap(value)) {
                        ("label", Value::Str(text)) => label = Some(text.as_str().to_string()),
                        ("type", Value::Str(kind)) if kind.as_str() == "separator" => {
                            separator = true;
                        }
                        _ => {}
                    }
                }
                if separator {
                    labels.push("—".to_string());
                } else if let Some(label) = label {
                    labels.push(label);
                }
            }
            if let Some(Value::Array(children)) = fields.get(2) {
                for child in children.inner() {
                    let inner = match child {
                        Value::Value(value) => value.as_ref(),
                        other => other,
                    };
                    if let Value::Structure(structure) = inner {
                        collect(structure, labels);
                    }
                }
            }
        }

        let reply = proxy
            .call_method("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
            .expect("GetLayout");
        let (_, root): (u32, MenuNode) = reply.body().deserialize().expect("bureau de menu");
        let mut labels = Vec::new();
        for child in &root.children {
            if let Ok(owned) = child.try_clone()
                && let Ok(structure) = Structure::try_from(owned)
            {
                collect(&structure, &mut labels);
            }
        }
        labels
    }

    /// Lit la propriété `Status` par `org.freedesktop.DBus.Properties.Get`
    /// (sans cache côté client).
    fn read_status(bus: &zbus::blocking::Connection, destination: &str) -> String {
        let reply = bus
            .call_method(
                Some(destination),
                "/StatusNotifierItem",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.kde.StatusNotifierItem", "Status"),
            )
            .expect("Get Status");
        let value: zvariant::OwnedValue = reply.body().deserialize().expect("valeur Status");
        String::try_from(value).expect("texte Status")
    }

    #[test]
    fn icone_reelle_enregistree_menu_et_actions_sur_dbus() {
        if !available() {
            // Sans session D-Bus (tests hors bureau), rien à vérifier ici.
            return;
        }
        use zbus::blocking::Proxy;
        use zbus::blocking::connection::Builder;
        use zvariant::OwnedValue;

        let watcher = bureau::Watcher {
            items: Mutex::new(Vec::new()),
        };
        let bus = Builder::session()
            .expect("session D-Bus")
            .serve_at("/StatusNotifierWatcher", watcher)
            .expect("service du bureau")
            .name("org.kde.StatusNotifierWatcher")
            .expect("nom du bureau")
            .build()
            .expect("bus de test");
        let watcher_proxy = Proxy::new(
            &bus,
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
        )
        .expect("proxy du bureau");

        let (tx, rx) = mpsc::channel();
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        let recent = vec![("g1".to_string(), "Hollow Knight".to_string())];
        let service = TrayService::spawn(
            jobs,
            TrayState {
                language: UiLanguage::French,
                visible: true,
                recent: recent.clone(),
            },
        )
        .expect("l'icône doit s'enregistrer auprès du bureau");
        assert!(service.is_ready());

        let items: Vec<String> = watcher_proxy
            .get_property("RegisteredStatusNotifierItems")
            .expect("icônes enregistrées");
        assert_eq!(items.len(), 1, "une seule icône Quark");
        let destination = items[0].clone();

        let item = Proxy::new(
            &bus,
            destination.as_str(),
            "/StatusNotifierItem",
            "org.kde.StatusNotifierItem",
        )
        .expect("proxy de l'icône");
        let id: String = item.get_property("Id").expect("Id");
        assert_eq!(id, "quark");
        let title: String = item.get_property("Title").expect("Title");
        assert_eq!(title, "Quark");
        let status: String = read_status(&bus, destination.as_str());
        assert_eq!(status, "Active");
        let pixmaps: Vec<(i32, i32, Vec<u8>)> =
            item.get_property("IconPixmap").expect("IconPixmap");
        assert_eq!(pixmaps.len(), 1);
        assert_eq!((pixmaps[0].0, pixmaps[0].1), (128, 128));
        assert_eq!(pixmaps[0].2.len(), 128 * 128 * 4);
        let menu_path: zvariant::OwnedObjectPath = item.get_property("Menu").expect("Menu");
        assert_eq!(menu_path.as_str(), "/MenuBar");

        let menu = Proxy::new(
            &bus,
            destination.as_str(),
            menu_path.as_str(),
            "com.canonical.dbusmenu",
        )
        .expect("proxy du menu");
        assert_eq!(
            menu_labels(&menu),
            ["Ouvrir Quark", "—", "Hollow Knight", "—", "Fermer Quark"]
        );

        // Actions du menu : ouvrir, jeu récent, fermer.
        let click = |id: i32| {
            let data = OwnedValue::from(0i32);
            menu.call_method("Event", &(id, "clicked", data, 0u32))
                .expect("clic menu");
        };
        click(1);
        click(3);
        click(5);
        let mut actions = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let BackendEvent::Tray(action) = event {
                actions.push(action);
            }
        }
        assert_eq!(
            actions,
            [
                TrayAction::OpenWindow,
                TrayAction::LaunchRecent("g1".to_string()),
                TrayAction::QuitRequest,
            ]
        );

        // Changement de langue et de statut : le bureau voit la mise à jour.
        service.update(UiLanguage::English, false, Vec::new());
        let status = read_status(&bus, destination.as_str());
        assert_eq!(status, "Passive");
        assert_eq!(menu_labels(&menu), ["Open Quark", "—", "Close Quark"]);
        service.update(UiLanguage::German, true, recent);
        let status = read_status(&bus, destination.as_str());
        assert_eq!(status, "Active");
        assert_eq!(
            menu_labels(&menu),
            ["Quark öffnen", "—", "Hollow Knight", "—", "Quark schließen"]
        );

        // Clic sur l'icône : bascule de la fenêtre.
        item.call_method("Activate", &(0i32, 0i32))
            .expect("clic sur l'icône");
        let mut toggled = false;
        while let Ok(event) = rx.try_recv() {
            if let BackendEvent::Tray(TrayAction::ToggleWindow) = event {
                toggled = true;
            }
        }
        assert!(toggled, "le clic sur l'icône doit être transmis");

        service.shutdown();
        // La fermeture du canal par ksni peut suivre de peu la réponse.
        let mut closed = false;
        for _ in 0..100 {
            if !service.is_ready() {
                closed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(closed, "le service doit s'arrêter après shutdown");
    }
}
