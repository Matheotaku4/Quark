"use strict";
// Libellés ajoutés par le portage complet (boutiques, succès, sauvegardes,
// onboarding). Séparés pour garder i18n.js lisible.

const EXTRA_I18N = {
  fr: {
    "x.dllFolder": "Dossier analysé", "x.dllChange": "Changer de dossier", "x.dllScan": "Analyser", "x.dllNone": "Aucune DLL trouvée dans ce dossier.", "x.dllActive": "Overrides actifs", "pv.more": "Charger plus",
    "x.media": "Médias", "x.shots": "Captures", "x.noDescription": "Aucune description.", "x.noMedia": "Aucun média disponible.",
    "x.trailer": "Bande-annonce", "x.trailerUnavailable": "Lecteur intégré indisponible : la bande-annonce peut être ouverte sur Steam.", "art.auto": "Rechercher automatiquement", "x.save": "Enregistrer", "x.cancel": "Annuler", "x.close": "Fermer",
    "notes.placeholder": "Vos notes sur ce jeu…", "launch.prefix": "Préfixe", "launch.options": "Options",
    "launch.env": "Variables d'environnement", "launch.anticheat": "Anti-triche",
    "pv.mygames": "Mes jeux", "pv.title": "Bibliothèque des boutiques", "pv.subtitle": "Epic Games, GOG et itch.io réunis au même endroit.",
    "pv.loading": "Chargement des boutiques…", "pv.emptyHint": "Connecte une boutique dans les réglages pour retrouver tes jeux.",
    "pv.empty": "Aucun jeu de boutique synchronisé.", "pv.noMatch": "Aucun jeu ne correspond aux filtres.",
    "pv.all": "Toutes", "pv.search": "Rechercher un jeu de boutique…", "pv.filter.all": "Tous", "pv.filter.installed": "Installés", "pv.filter.missing": "Non installés",
    "pv.syncAll": "Tout synchroniser", "pv.sync": "Synchroniser", "pv.synced": "Bibliothèques synchronisées.", "pv.syncHint": "Chaque boutique se synchronise indépendamment.",
    "pv.importSteam": "Importer de Steam", "pv.importSteamHint": "Jeux installés détectés dans les bibliothèques Steam locales.", "pv.steamLaunchHint": "Les jeux importés sont lancés par Steam via steam://launch/APPID. Aucun compte ni clé Web API n'est nécessaire.",
    "pv.import": "Importer", "pv.imported": "{n} jeu(x) importé(s).", "pv.noSteam": "Aucun jeu Steam installé détecté.", "pv.noneSelected": "Aucun jeu sélectionné.", "pv.already": "déjà dans Quark",
    "pv.open": "Jouer", "pv.adopt": "Ajouter à Quark", "pv.adopted": "{name} ajouté à la bibliothèque.", "pv.install": "Installer", "pv.installSteam": "Installer via Steam",
    "pv.update": "Mettre à jour", "pv.updating": "Mise à jour…", "pv.updateAvailable": "Mise à jour disponible", "pv.checkUpdates": "Vérifier les mises à jour", "pv.updatesFound": "{n} mise(s) à jour disponible(s).", "pv.upToDate": "Tous les jeux installés sont à jour.",
    "pv.steamInstallHint": "Steam s'ouvre sur la fiche du jeu et gère le téléchargement.", "pv.openSteam": "Ouvrir Steam",
    "pv.uninstall": "Désinstaller", "pv.uninstallBody": "Supprimer les fichiers de {name} du disque ?", "pv.uninstalling": "Désinstallation…", "pv.uninstalled": "Jeu désinstallé.",
    "pv.destination": "Dossier d'installation", "pv.installStarted": "Installation lancée.", "pv.installing": "Installation…",
    "pv.installedAt": "Installé · {path}", "pv.owned": "Possédé · non installé", "pv.state.installed": "Installé", "pv.state.not_installed": "Non installé",
    "pv.state.installing": "Installation…", "pv.state.failed": "Échec", "pv.state.unknown": "Inconnu", "pv.state.queued": "En attente",
    "pv.state.updating": "Mise à jour", "pv.state.repairing": "Réparation",
    "pv.repair": "Réparer", "pv.repairing": "Réparation…", "pv.repairDone": "Réparation terminée.", "pv.repairQueued": "Ajouté à la file de réparation.",
    "pv.gameLanguage": "Langue du jeu", "pv.dlcs": "Contenus additionnels", "pv.dlcCount": "{n} sélectionné(s)", "pv.dlcAll": "Tout sélectionner", "pv.dlcNone": "Tout désélectionner",
    "update.managed": "Les mises à jour passent par le paquet système ou Flatpak.",
    "pv.accounts": "Comptes", "pv.accountsHint": "Les mots de passe ne passent jamais par Quark : seuls les codes d'autorisation sont échangés.",
    "pv.connect": "Connecter", "pv.disconnect": "Déconnecter", "pv.disconnectBody": "La session locale sera oubliée. Tes jeux et sauvegardes restent sur le disque.",
    "pv.disconnected": "Boutique déconnectée.", "pv.connecting": "Connexion…", "pv.authCode": "Code d'autorisation",
    "pv.codeRequired": "Colle le code d'autorisation.", "pv.openLogin": "Ouvrir la page de connexion",
    "pv.epicLoginHint": "Connecte-toi sur la page Epic, copie la valeur authorizationCode puis colle-la ici.",
    "pv.gogLoginHint": "Connecte-toi sur GOG, copie le code affiché à la fin de l'adresse de retour puis colle-le ici.",
    "pv.itchKey": "Clé API itch.io", "pv.itchHint": "Crée une clé API personnelle sur itch.io. Elle reste dans le fichier local protégé.",
    "pv.tools": "Outils gérés", "pv.toolsHint": "gogdl et Ludusavi sont téléchargés depuis leurs releases officielles et vérifiés par SHA-256. Le client Epic est intégré à Quark.",
    "pv.toolReady": "Installé et prêt", "pv.toolMissing": "Non installé", "pv.installTool": "Installer", "pv.toolInstalling": "Téléchargement de l'outil…", "pv.toolDone": "Outil installé.", "pv.overlayLabel": "Overlay Epic (EOS)", "pv.overlayReady": "Installé · activé au lancement",
    "pv.reload": "Actualiser", "pv.connected": "Connecté",
    "onboarding.title": "Bienvenue dans Quark", "onboarding.subtitle": "Quelques choix pour commencer, tout reste modifiable ensuite.",
    "onboarding.language": "Langue", "onboarding.theme": "Thème", "onboarding.start": "Page d'ouverture", "onboarding.install": "Dossier des jeux de boutique",
    "onboarding.autoUpdate": "Vérifier les mises à jour",
    "onboarding.finish": "Commencer", "onboarding.skip": "Plus tard",
    "whatsnew.title": "Nouveautés", "whatsnew.body": "Quark 3.7.2 ajoute un overlay FPS personnalisable (taille de celui de Steam par défaut, activé par défaut, bascule F8), la moyenne des FPS dans l'Aperçu et des sélecteurs plus pratiques dans la bibliothèque : bouton + centré, Trier par et Regrouper par de même taille, choix par clic maintenu puis relâché.",
    "batch.selected": "{n} sélectionné(s)", "batch.remove": "Retirer la sélection", "batch.removeBody": "Retirer {n} jeu(x) de la bibliothèque ? Les fichiers ne sont pas supprimés.", "remove.batchNote": "Les dossiers des jeux ne sont pas supprimés.",
    "batch.clear": "Tout désélectionner",
    "settings.providers": "Boutiques & outils",
    "saves.title": "Sauvegardes locales", "saves.hint": "Ludusavi crée des instantanés locaux avant et après le jeu. Rien n'est envoyé sans ton accord.", "saves.preview": "Aperçu", "saves.backup": "Créer une sauvegarde", "saves.backups": "Sauvegardes", "saves.restore": "Restaurer",
    "saves.none": "Aucune sauvegarde.", "saves.files": "Fichiers", "saves.changed": "Modifications", "saves.addFolder": "Ajouter un dossier",
    "saves.folder": "Dossier de sauvegarde", "saves.cloud": "Synchroniser le cloud", "saves.cloudDone": "Sauvegardes cloud synchronisées.",
    "saves.backupDone": "Sauvegarde créée.", "saves.restoreDone": "Sauvegarde restaurée.", "saves.confirmRestore": "Restaurer cette sauvegarde ? Les fichiers actuels seront remplacés.",
    "ach.none": "Aucun succès disponible.", "ach.locked": "Verrouillé", "ach.unlocked": "Débloqué",
    "installs.title": "Installations", "installs.active": "Active", "installs.activate": "Utiliser cette installation",
  },
  en: {
    "x.dllFolder": "Scanned folder", "x.dllChange": "Change folder", "x.dllScan": "Scan", "x.dllNone": "No DLL found in this folder.", "x.dllActive": "Active overrides", "pv.more": "Load more",
    "x.media": "Media", "x.shots": "Screenshots", "x.noDescription": "No description.", "x.noMedia": "No media available.",
    "x.trailer": "Trailer", "x.trailerUnavailable": "Built-in player unavailable: the trailer can be opened on Steam.", "art.auto": "Search automatically", "x.save": "Save", "x.cancel": "Cancel", "x.close": "Close",
    "notes.placeholder": "Your notes about this game…", "launch.prefix": "Prefix", "launch.options": "Options",
    "launch.env": "Environment variables", "launch.anticheat": "Anti-cheat",
    "pv.mygames": "My games", "pv.title": "Store library", "pv.subtitle": "Epic Games, GOG and itch.io in one place.",
    "pv.loading": "Loading stores…", "pv.emptyHint": "Connect a store in Settings to find your games.",
    "pv.empty": "No store game synced yet.", "pv.noMatch": "No game matches these filters.",
    "pv.all": "All", "pv.search": "Search store games…", "pv.filter.all": "All", "pv.filter.installed": "Installed", "pv.filter.missing": "Not installed",
    "pv.syncAll": "Sync all", "pv.sync": "Sync", "pv.synced": "Libraries synced.", "pv.syncHint": "Each store syncs independently.",
    "pv.importSteam": "Import from Steam", "pv.importSteamHint": "Installed games found in local Steam libraries.", "pv.steamLaunchHint": "Imported games launch through Steam with steam://launch/APPID. No account or Web API key is needed.",
    "pv.import": "Import", "pv.imported": "{n} game(s) imported.", "pv.noSteam": "No installed Steam game found.", "pv.noneSelected": "No game selected.", "pv.already": "already in Quark",
    "pv.open": "Play", "pv.adopt": "Add to Quark", "pv.adopted": "{name} added to the library.", "pv.install": "Install", "pv.installSteam": "Install via Steam",
    "pv.update": "Update", "pv.updating": "Updating…", "pv.updateAvailable": "Update available", "pv.checkUpdates": "Check for updates", "pv.updatesFound": "{n} update(s) available.", "pv.upToDate": "All installed games are up to date.",
    "pv.steamInstallHint": "Steam opens on the game page and handles the download.", "pv.openSteam": "Open Steam",
    "pv.uninstall": "Uninstall", "pv.uninstallBody": "Delete {name} files from disk?", "pv.uninstalling": "Uninstalling…", "pv.uninstalled": "Game uninstalled.",
    "pv.destination": "Install folder", "pv.installStarted": "Installation started.", "pv.installing": "Installing…",
    "pv.installedAt": "Installed · {path}", "pv.owned": "Owned · not installed", "pv.state.installed": "Installed", "pv.state.not_installed": "Not installed",
    "pv.state.installing": "Installing…", "pv.state.failed": "Failed", "pv.state.unknown": "Unknown", "pv.state.queued": "Queued",
    "pv.state.updating": "Updating", "pv.state.repairing": "Repairing",
    "pv.repair": "Repair", "pv.repairing": "Repairing…", "pv.repairDone": "Repair complete.", "pv.repairQueued": "Added to the repair queue.",
    "pv.gameLanguage": "Game language", "pv.dlcs": "Downloadable content", "pv.dlcCount": "{n} selected", "pv.dlcAll": "Select all", "pv.dlcNone": "Clear",
    "update.managed": "Updates are handled by the system package or Flatpak.",
    "pv.accounts": "Accounts", "pv.accountsHint": "Passwords never pass through Quark: only authorization codes are exchanged.",
    "pv.connect": "Connect", "pv.disconnect": "Disconnect", "pv.disconnectBody": "The local session will be forgotten. Your games and saves stay on disk.",
    "pv.disconnected": "Store disconnected.", "pv.connecting": "Connecting…", "pv.authCode": "Authorization code",
    "pv.codeRequired": "Paste the authorization code.", "pv.openLogin": "Open login page",
    "pv.epicLoginHint": "Sign in on the Epic page, copy the authorizationCode value and paste it here.",
    "pv.gogLoginHint": "Sign in on GOG, copy the code shown at the end of the return address and paste it here.",
    "pv.itchKey": "itch.io API key", "pv.itchHint": "Create a personal API key on itch.io. It stays in the protected local file.",
    "pv.tools": "Managed tools", "pv.toolsHint": "gogdl and Ludusavi are downloaded from official releases and verified with SHA-256. The Epic client is built into Quark.",
    "pv.toolReady": "Installed and ready", "pv.toolMissing": "Not installed", "pv.installTool": "Install", "pv.toolInstalling": "Downloading tool…", "pv.toolDone": "Tool installed.", "pv.overlayLabel": "Epic overlay (EOS)", "pv.overlayReady": "Installed · enabled at launch",
    "pv.reload": "Refresh", "pv.connected": "Connected",
    "onboarding.title": "Welcome to Quark", "onboarding.subtitle": "A few choices to get started; everything can be changed later.",
    "onboarding.language": "Language", "onboarding.theme": "Theme", "onboarding.start": "Startup page", "onboarding.install": "Store games folder",
    "onboarding.autoUpdate": "Check for updates",
    "onboarding.finish": "Get started", "onboarding.skip": "Later",
    "whatsnew.title": "What's new", "whatsnew.body": "Quark 3.7.2 adds a customizable FPS overlay (Steam-sized by default, enabled by default, F8 toggle), average FPS in Overview and handier library pickers: centered + button, equal-size Sort by and Group by, and press-hold-release selection.",
    "batch.selected": "{n} selected", "batch.remove": "Remove selection", "batch.removeBody": "Remove {n} game(s) from the library? Files are not deleted.", "remove.batchNote": "Game folders are not deleted.",
    "batch.clear": "Clear selection",
    "settings.providers": "Stores & tools",
    "saves.title": "Local saves", "saves.hint": "Ludusavi creates local snapshots before and after play. Nothing is sent without your consent.", "saves.preview": "Preview", "saves.backup": "Create backup", "saves.backups": "Backups", "saves.restore": "Restore",
    "saves.none": "No backup.", "saves.files": "Files", "saves.changed": "Changes", "saves.addFolder": "Add folder",
    "saves.folder": "Save folder", "saves.cloud": "Sync cloud", "saves.cloudDone": "Cloud saves synced.",
    "saves.backupDone": "Backup created.", "saves.restoreDone": "Backup restored.", "saves.confirmRestore": "Restore this backup? Current files will be replaced.",
    "ach.none": "No achievement available.", "ach.locked": "Locked", "ach.unlocked": "Unlocked",
    "installs.title": "Installations", "installs.active": "Active", "installs.activate": "Use this installation",
  },
  es: {
    "x.dllFolder": "Carpeta analizada", "x.dllChange": "Cambiar carpeta", "x.dllScan": "Analizar", "x.dllNone": "No se encontró ninguna DLL en esta carpeta.", "x.dllActive": "Overrides activos", "pv.more": "Cargar más",
    "x.media": "Medios", "x.shots": "Capturas", "x.noDescription": "Sin descripción.", "x.noMedia": "No hay medios disponibles.",
    "x.trailer": "Tráiler", "x.trailerUnavailable": "Reproductor integrado no disponible: el tráiler se puede abrir en Steam.", "art.auto": "Buscar automáticamente", "x.save": "Guardar", "x.cancel": "Cancelar", "x.close": "Cerrar",
    "notes.placeholder": "Tus notas sobre este juego…", "launch.prefix": "Prefijo", "launch.options": "Opciones",
    "launch.env": "Variables de entorno", "launch.anticheat": "Antitrampas",
    "pv.mygames": "Mis juegos", "pv.title": "Biblioteca de tiendas", "pv.subtitle": "Epic Games, GOG e itch.io en un solo lugar.",
    "pv.loading": "Cargando tiendas…", "pv.emptyHint": "Conecta una tienda en Ajustes para encontrar tus juegos.",
    "pv.empty": "Ningún juego de tienda sincronizado.", "pv.noMatch": "Ningún juego coincide con los filtros.",
    "pv.all": "Todas", "pv.search": "Buscar un juego de tienda…", "pv.filter.all": "Todos", "pv.filter.installed": "Instalados", "pv.filter.missing": "No instalados",
    "pv.syncAll": "Sincronizar todo", "pv.sync": "Sincronizar", "pv.synced": "Bibliotecas sincronizadas.", "pv.syncHint": "Cada tienda se sincroniza de forma independiente.",
    "pv.importSteam": "Importar de Steam", "pv.importSteamHint": "Juegos instalados detectados en las bibliotecas locales de Steam.", "pv.steamLaunchHint": "Los juegos importados se inician con Steam mediante steam://launch/APPID. No hace falta cuenta ni clave Web API.",
    "pv.import": "Importar", "pv.imported": "{n} juego(s) importado(s).", "pv.noSteam": "No se detectó ningún juego de Steam instalado.", "pv.noneSelected": "Ningún juego seleccionado.", "pv.already": "ya en Quark",
    "pv.open": "Jugar", "pv.adopt": "Añadir a Quark", "pv.adopted": "{name} añadido a la biblioteca.", "pv.install": "Instalar", "pv.installSteam": "Instalar con Steam",
    "pv.update": "Actualizar", "pv.updating": "Actualizando…", "pv.updateAvailable": "Actualización disponible", "pv.checkUpdates": "Buscar actualizaciones", "pv.updatesFound": "{n} actualización(es) disponible(s).", "pv.upToDate": "Todos los juegos instalados están al día.",
    "pv.steamInstallHint": "Steam se abre en la página del juego y gestiona la descarga.", "pv.openSteam": "Abrir Steam",
    "pv.uninstall": "Desinstalar", "pv.uninstallBody": "¿Eliminar los archivos de {name} del disco?", "pv.uninstalling": "Desinstalando…", "pv.uninstalled": "Juego desinstalado.",
    "pv.destination": "Carpeta de instalación", "pv.installStarted": "Instalación iniciada.", "pv.installing": "Instalando…",
    "pv.installedAt": "Instalado · {path}", "pv.owned": "En propiedad · no instalado", "pv.state.installed": "Instalado", "pv.state.not_installed": "No instalado",
    "pv.state.installing": "Instalando…", "pv.state.failed": "Error", "pv.state.unknown": "Desconocido", "pv.state.queued": "En cola",
    "pv.state.updating": "Actualizando", "pv.state.repairing": "Reparando",
    "pv.repair": "Reparar", "pv.repairing": "Reparando…", "pv.repairDone": "Reparación terminada.", "pv.repairQueued": "Añadido a la cola de reparación.",
    "pv.gameLanguage": "Idioma del juego", "pv.dlcs": "Contenido adicional", "pv.dlcCount": "{n} seleccionado(s)", "pv.dlcAll": "Seleccionar todo", "pv.dlcNone": "Quitar selección",
    "update.managed": "Las actualizaciones pasan por el paquete del sistema o Flatpak.",
    "pv.accounts": "Cuentas", "pv.accountsHint": "Las contraseñas nunca pasan por Quark: solo se intercambian códigos de autorización.",
    "pv.connect": "Conectar", "pv.disconnect": "Desconectar", "pv.disconnectBody": "Se olvidará la sesión local. Tus juegos y partidas permanecen en el disco.",
    "pv.disconnected": "Tienda desconectada.", "pv.connecting": "Conectando…", "pv.authCode": "Código de autorización",
    "pv.codeRequired": "Pega el código de autorización.", "pv.openLogin": "Abrir página de conexión",
    "pv.epicLoginHint": "Inicia sesión en la página de Epic, copia el valor authorizationCode y pégalo aquí.",
    "pv.gogLoginHint": "Inicia sesión en GOG, copia el código que aparece al final de la dirección de retorno y pégalo aquí.",
    "pv.itchKey": "Clave API de itch.io", "pv.itchHint": "Crea una clave API personal en itch.io. Permanece en el archivo local protegido.",
    "pv.tools": "Herramientas gestionadas", "pv.toolsHint": "gogdl y Ludusavi se descargan desde sus versiones oficiales y se verifican con SHA-256. El cliente Epic está integrado en Quark.",
    "pv.toolReady": "Instalada y lista", "pv.toolMissing": "No instalada", "pv.installTool": "Instalar", "pv.toolInstalling": "Descargando herramienta…", "pv.toolDone": "Herramienta instalada.", "pv.overlayLabel": "Overlay de Epic (EOS)", "pv.overlayReady": "Instalado · activado al iniciar",
    "pv.reload": "Actualizar", "pv.connected": "Conectado",
    "onboarding.title": "Bienvenido a Quark", "onboarding.subtitle": "Unas elecciones para empezar; todo se puede cambiar después.",
    "onboarding.language": "Idioma", "onboarding.theme": "Tema", "onboarding.start": "Página inicial", "onboarding.install": "Carpeta de juegos de tienda",
    "onboarding.autoUpdate": "Buscar actualizaciones",
    "onboarding.finish": "Empezar", "onboarding.skip": "Más tarde",
    "whatsnew.title": "Novedades", "whatsnew.body": "Quark 3.7.2 añade una superposición de FPS personalizable (del tamaño de la de Steam por defecto, activada por defecto, alternar con F8), los FPS medios en Resumen y selectores más prácticos en la biblioteca: botón + centrado, Ordenar por y Agrupar por del mismo tamaño y selección manteniendo pulsado y soltando.",
    "batch.selected": "{n} seleccionado(s)", "batch.remove": "Quitar selección", "batch.removeBody": "¿Quitar {n} juego(s) de la biblioteca? Los archivos no se eliminan.", "remove.batchNote": "Las carpetas de los juegos no se eliminan.",
    "batch.clear": "Deseleccionar todo",
    "settings.providers": "Tiendas y herramientas",
    "saves.title": "Partidas locales", "saves.hint": "Ludusavi crea instantáneas locales antes y después del juego. Nada se envía sin tu permiso.", "saves.preview": "Vista previa", "saves.backup": "Crear copia", "saves.backups": "Copias", "saves.restore": "Restaurar",
    "saves.none": "Ninguna copia.", "saves.files": "Archivos", "saves.changed": "Cambios", "saves.addFolder": "Añadir carpeta",
    "saves.folder": "Carpeta de partidas", "saves.cloud": "Sincronizar nube", "saves.cloudDone": "Partidas en la nube sincronizadas.",
    "saves.backupDone": "Copia creada.", "saves.restoreDone": "Copia restaurada.", "saves.confirmRestore": "¿Restaurar esta copia? Los archivos actuales se reemplazarán.",
    "ach.none": "Ningún logro disponible.", "ach.locked": "Bloqueado", "ach.unlocked": "Desbloqueado",
    "installs.title": "Instalaciones", "installs.active": "Activa", "installs.activate": "Usar esta instalación",
    "x.useDefault": "Usar el valor por defecto", "x.envInherited": "Igual que las variables por defecto.", "x.envCustom": "Variables personalizadas para este juego.",
  },
  de: {
    "x.dllFolder": "Analysierter Ordner", "x.dllChange": "Ordner wechseln", "x.dllScan": "Analysieren", "x.dllNone": "Keine DLL in diesem Ordner gefunden.", "x.dllActive": "Aktive Overrides", "pv.more": "Mehr laden",
    "x.media": "Medien", "x.shots": "Screenshots", "x.noDescription": "Keine Beschreibung.", "x.noMedia": "Keine Medien verfügbar.",
    "x.trailer": "Trailer", "x.trailerUnavailable": "Integrierter Player nicht verfügbar: der Trailer kann auf Steam geöffnet werden.", "art.auto": "Automatisch suchen", "x.save": "Speichern", "x.cancel": "Abbrechen", "x.close": "Schließen",
    "notes.placeholder": "Deine Notizen zu diesem Spiel…", "launch.prefix": "Präfix", "launch.options": "Optionen",
    "launch.env": "Umgebungsvariablen", "launch.anticheat": "Anti-Cheat",
    "pv.mygames": "Meine Spiele", "pv.title": "Store-Bibliothek", "pv.subtitle": "Epic Games, GOG und itch.io an einem Ort.",
    "pv.loading": "Stores werden geladen…", "pv.emptyHint": "Verbinde einen Store in den Einstellungen, um deine Spiele zu sehen.",
    "pv.empty": "Noch kein Store-Spiel synchronisiert.", "pv.noMatch": "Kein Spiel entspricht den Filtern.",
    "pv.all": "Alle", "pv.search": "Store-Spiel suchen…", "pv.filter.all": "Alle", "pv.filter.installed": "Installiert", "pv.filter.missing": "Nicht installiert",
    "pv.syncAll": "Alle synchronisieren", "pv.sync": "Synchronisieren", "pv.synced": "Bibliotheken synchronisiert.", "pv.syncHint": "Jeder Store wird unabhängig synchronisiert.",
    "pv.importSteam": "Aus Steam importieren", "pv.importSteamHint": "Installierte Spiele aus lokalen Steam-Bibliotheken.", "pv.steamLaunchHint": "Importierte Spiele starten über Steam mit steam://launch/APPID. Konto und Web-API-Schlüssel sind nicht nötig.",
    "pv.import": "Importieren", "pv.imported": "{n} Spiel(e) importiert.", "pv.noSteam": "Kein installiertes Steam-Spiel gefunden.", "pv.noneSelected": "Kein Spiel ausgewählt.", "pv.already": "bereits in Quark",
    "pv.open": "Spielen", "pv.adopt": "Zu Quark hinzufügen", "pv.adopted": "{name} zur Bibliothek hinzugefügt.", "pv.install": "Installieren", "pv.installSteam": "Über Steam installieren",
    "pv.update": "Aktualisieren", "pv.updating": "Aktualisierung…", "pv.updateAvailable": "Update verfügbar", "pv.checkUpdates": "Nach Updates suchen", "pv.updatesFound": "{n} Update(s) verfügbar.", "pv.upToDate": "Alle installierten Spiele sind aktuell.",
    "pv.steamInstallHint": "Steam öffnet die Spielseite und übernimmt den Download.", "pv.openSteam": "Steam öffnen",
    "pv.uninstall": "Deinstallieren", "pv.uninstallBody": "Dateien von {name} von der Festplatte löschen?", "pv.uninstalling": "Wird deinstalliert…", "pv.uninstalled": "Spiel deinstalliert.",
    "pv.destination": "Installationsordner", "pv.installStarted": "Installation gestartet.", "pv.installing": "Installation…",
    "pv.installedAt": "Installiert · {path}", "pv.owned": "Im Besitz · nicht installiert", "pv.state.installed": "Installiert", "pv.state.not_installed": "Nicht installiert",
    "pv.state.installing": "Installation…", "pv.state.failed": "Fehlgeschlagen", "pv.state.unknown": "Unbekannt", "pv.state.queued": "Warteschlange",
    "pv.state.updating": "Aktualisierung", "pv.state.repairing": "Reparatur",
    "pv.repair": "Reparieren", "pv.repairing": "Reparatur…", "pv.repairDone": "Reparatur abgeschlossen.", "pv.repairQueued": "Zur Reparaturwarteschlange hinzugefügt.",
    "pv.gameLanguage": "Spielsprache", "pv.dlcs": "Zusatzinhalte", "pv.dlcCount": "{n} ausgewählt", "pv.dlcAll": "Alle auswählen", "pv.dlcNone": "Auswahl aufheben",
    "update.managed": "Updates laufen über das Systempaket oder Flatpak.",
    "pv.accounts": "Konten", "pv.accountsHint": "Passwörter laufen nie über Quark: nur Autorisierungscodes werden ausgetauscht.",
    "pv.connect": "Verbinden", "pv.disconnect": "Trennen", "pv.disconnectBody": "Die lokale Sitzung wird vergessen. Spiele und Spielstände bleiben auf der Festplatte.",
    "pv.disconnected": "Store getrennt.", "pv.connecting": "Verbinden…", "pv.authCode": "Autorisierungscode",
    "pv.codeRequired": "Autorisierungscode einfügen.", "pv.openLogin": "Anmeldeseite öffnen",
    "pv.epicLoginHint": "Melde dich auf der Epic-Seite an, kopiere den authorizationCode und füge ihn hier ein.",
    "pv.gogLoginHint": "Melde dich bei GOG an, kopiere den Code am Ende der Rücksprungadresse und füge ihn hier ein.",
    "pv.itchKey": "itch.io API-Schlüssel", "pv.itchHint": "Erstelle einen persönlichen API-Schlüssel auf itch.io. Er bleibt in der geschützten lokalen Datei.",
    "pv.tools": "Verwaltete Werkzeuge", "pv.toolsHint": "gogdl und Ludusavi werden aus offiziellen Releases geladen und per SHA-256 geprüft. Der Epic-Client ist in Quark integriert.",
    "pv.toolReady": "Installiert und bereit", "pv.toolMissing": "Nicht installiert", "pv.installTool": "Installieren", "pv.toolInstalling": "Werkzeug wird geladen…", "pv.toolDone": "Werkzeug installiert.", "pv.overlayLabel": "Epic-Overlay (EOS)", "pv.overlayReady": "Installiert · beim Start aktiviert",
    "pv.reload": "Aktualisieren", "pv.connected": "Verbunden",
    "onboarding.title": "Willkommen bei Quark", "onboarding.subtitle": "Ein paar Entscheidungen für den Start; alles ist später änderbar.",
    "onboarding.language": "Sprache", "onboarding.theme": "Design", "onboarding.start": "Startseite", "onboarding.install": "Ordner für Store-Spiele",
    "onboarding.autoUpdate": "Nach Updates suchen",
    "onboarding.finish": "Loslegen", "onboarding.skip": "Später",
    "whatsnew.title": "Neuigkeiten", "whatsnew.body": "Quark 3.7.2 bringt ein anpassbares FPS-Overlay (standardmäßig in Steam-Größe, standardmäßig aktiv, Umschalten mit F8), durchschnittliche FPS in der Übersicht und praktischere Auswahlfelder in der Bibliothek: zentrierter +-Button, gleich große Sortieren nach und Gruppieren nach sowie Auswahl per Halten und Loslassen.",
    "batch.selected": "{n} ausgewählt", "batch.remove": "Auswahl entfernen", "batch.removeBody": "{n} Spiel(e) aus der Bibliothek entfernen? Dateien werden nicht gelöscht.", "remove.batchNote": "Die Spielordner werden nicht gelöscht.",
    "batch.clear": "Auswahl aufheben",
    "settings.providers": "Stores & Werkzeuge",
    "saves.title": "Lokale Spielstände", "saves.hint": "Ludusavi erstellt lokale Schnappschüsse vor und nach dem Spiel. Nichts wird ohne Zustimmung gesendet.", "saves.preview": "Vorschau", "saves.backup": "Sicherung erstellen", "saves.backups": "Sicherungen", "saves.restore": "Wiederherstellen",
    "saves.none": "Keine Sicherung.", "saves.files": "Dateien", "saves.changed": "Änderungen", "saves.addFolder": "Ordner hinzufügen",
    "saves.folder": "Spielstand-Ordner", "saves.cloud": "Cloud synchronisieren", "saves.cloudDone": "Cloud-Spielstände synchronisiert.",
    "saves.backupDone": "Sicherung erstellt.", "saves.restoreDone": "Sicherung wiederhergestellt.", "saves.confirmRestore": "Diese Sicherung wiederherstellen? Aktuelle Dateien werden ersetzt.",
    "ach.none": "Kein Erfolg verfügbar.", "ach.locked": "Gesperrt", "ach.unlocked": "Freigeschaltet",
    "installs.title": "Installationen", "installs.active": "Aktiv", "installs.activate": "Diese Installation verwenden",
    "x.useDefault": "Standard verwenden", "x.envInherited": "Entspricht den Standardvariablen.", "x.envCustom": "Eigene Variablen für dieses Spiel.",
  },
  pt: {
    "x.dllFolder": "Pasta analisada", "x.dllChange": "Mudar de pasta", "x.dllScan": "Analisar", "x.dllNone": "Nenhuma DLL encontrada nesta pasta.", "x.dllActive": "Overrides ativos", "pv.more": "Carregar mais",
    "x.media": "Mídias", "x.shots": "Capturas", "x.noDescription": "Sem descrição.", "x.noMedia": "Nenhuma mídia disponível.",
    "x.trailer": "Trailer", "x.trailerUnavailable": "Reprodutor integrado indisponível: o trailer pode ser aberto na Steam.", "art.auto": "Pesquisar automaticamente", "x.save": "Salvar", "x.cancel": "Cancelar", "x.close": "Fechar",
    "notes.placeholder": "Suas notas sobre este jogo…", "launch.prefix": "Prefixo", "launch.options": "Opções",
    "launch.env": "Variáveis de ambiente", "launch.anticheat": "Antitrapaça",
    "pv.mygames": "Meus jogos", "pv.title": "Biblioteca das lojas", "pv.subtitle": "Epic Games, GOG e itch.io no mesmo lugar.",
    "pv.loading": "Carregando lojas…", "pv.emptyHint": "Conecte uma loja nos ajustes para encontrar seus jogos.",
    "pv.empty": "Nenhum jogo de loja sincronizado.", "pv.noMatch": "Nenhum jogo corresponde aos filtros.",
    "pv.all": "Todas", "pv.search": "Pesquisar um jogo de loja…", "pv.filter.all": "Todos", "pv.filter.installed": "Instalados", "pv.filter.missing": "Não instalados",
    "pv.syncAll": "Sincronizar tudo", "pv.sync": "Sincronizar", "pv.synced": "Bibliotecas sincronizadas.", "pv.syncHint": "Cada loja sincroniza de forma independente.",
    "pv.importSteam": "Importar do Steam", "pv.importSteamHint": "Jogos instalados detectados nas bibliotecas locais do Steam.", "pv.steamLaunchHint": "Os jogos importados são iniciados pelo Steam com steam://launch/APPID. Não é necessário conta nem chave Web API.",
    "pv.import": "Importar", "pv.imported": "{n} jogo(s) importado(s).", "pv.noSteam": "Nenhum jogo do Steam instalado detectado.", "pv.noneSelected": "Nenhum jogo selecionado.", "pv.already": "já no Quark",
    "pv.open": "Jogar", "pv.adopt": "Adicionar ao Quark", "pv.adopted": "{name} adicionado à biblioteca.", "pv.install": "Instalar", "pv.installSteam": "Instalar pelo Steam",
    "pv.update": "Atualizar", "pv.updating": "A atualizar…", "pv.updateAvailable": "Atualização disponível", "pv.checkUpdates": "Procurar atualizações", "pv.updatesFound": "{n} atualização(ões) disponível(is).", "pv.upToDate": "Todos os jogos instalados estão atualizados.",
    "pv.steamInstallHint": "O Steam abre a página do jogo e cuida do download.", "pv.openSteam": "Abrir Steam",
    "pv.uninstall": "Desinstalar", "pv.uninstallBody": "Excluir os arquivos de {name} do disco?", "pv.uninstalling": "Desinstalando…", "pv.uninstalled": "Jogo desinstalado.",
    "pv.destination": "Pasta de instalação", "pv.installStarted": "Instalação iniciada.", "pv.installing": "Instalando…",
    "pv.installedAt": "Instalado · {path}", "pv.owned": "Possuído · não instalado", "pv.state.installed": "Instalado", "pv.state.not_installed": "Não instalado",
    "pv.state.installing": "Instalando…", "pv.state.failed": "Falhou", "pv.state.unknown": "Desconhecido", "pv.state.queued": "Na fila",
    "pv.state.updating": "Atualizando", "pv.state.repairing": "Reparando",
    "pv.repair": "Reparar", "pv.repairing": "A reparar…", "pv.repairDone": "Reparação concluída.", "pv.repairQueued": "Adicionado à fila de reparação.",
    "pv.gameLanguage": "Idioma do jogo", "pv.dlcs": "Conteúdo adicional", "pv.dlcCount": "{n} selecionado(s)", "pv.dlcAll": "Selecionar tudo", "pv.dlcNone": "Limpar seleção",
    "update.managed": "As atualizações passam pelo pacote do sistema ou Flatpak.",
    "pv.accounts": "Contas", "pv.accountsHint": "As senhas nunca passam pelo Quark: apenas códigos de autorização são trocados.",
    "pv.connect": "Conectar", "pv.disconnect": "Desconectar", "pv.disconnectBody": "A sessão local será esquecida. Seus jogos e saves permanecem no disco.",
    "pv.disconnected": "Loja desconectada.", "pv.connecting": "Conectando…", "pv.authCode": "Código de autorização",
    "pv.codeRequired": "Cole o código de autorização.", "pv.openLogin": "Abrir página de login",
    "pv.epicLoginHint": "Inicia sessão na página da Epic, copia o valor authorizationCode e cola-o aqui.",
    "pv.gogLoginHint": "Entre no GOG, copie o código exibido no fim do endereço de retorno e cole aqui.",
    "pv.itchKey": "Chave API do itch.io", "pv.itchHint": "Crie uma chave API pessoal no itch.io. Ela fica no arquivo local protegido.",
    "pv.tools": "Ferramentas gerenciadas", "pv.toolsHint": "gogdl e Ludusavi são baixados das releases oficiais e verificados com SHA-256. O cliente Epic está integrado no Quark.",
    "pv.toolReady": "Instalada e pronta", "pv.toolMissing": "Não instalada", "pv.installTool": "Instalar", "pv.toolInstalling": "Baixando ferramenta…", "pv.toolDone": "Ferramenta instalada.", "pv.overlayLabel": "Overlay da Epic (EOS)", "pv.overlayReady": "Instalado · ativado ao iniciar",
    "pv.reload": "Atualizar", "pv.connected": "Conectado",
    "onboarding.title": "Bem-vindo ao Quark", "onboarding.subtitle": "Algumas escolhas para começar; tudo pode ser alterado depois.",
    "onboarding.language": "Idioma", "onboarding.theme": "Tema", "onboarding.start": "Página inicial", "onboarding.install": "Pasta dos jogos de loja",
    "onboarding.autoUpdate": "Verificar atualizações",
    "onboarding.finish": "Começar", "onboarding.skip": "Depois",
    "whatsnew.title": "Novidades", "whatsnew.body": "Quark 3.7.2 adiciona uma sobreposição de FPS personalizável (do tamanho da do Steam por padrão, ativada por padrão, alternar com F8), FPS médios na Visão geral e seletores mais práticos na biblioteca: botão + centrado, Ordenar por e Agrupar por do mesmo tamanho e seleção mantendo premido e soltando.",
    "batch.selected": "{n} selecionado(s)", "batch.remove": "Remover seleção", "batch.removeBody": "Remover {n} jogo(s) da biblioteca? Os arquivos não são excluídos.", "remove.batchNote": "As pastas dos jogos não são apagadas.",
    "batch.clear": "Limpar seleção",
    "settings.providers": "Lojas e ferramentas",
    "saves.title": "Saves locais", "saves.hint": "O Ludusavi cria instantâneos locais antes e depois do jogo. Nada é enviado sem o seu consentimento.", "saves.preview": "Prévia", "saves.backup": "Criar backup", "saves.backups": "Backups", "saves.restore": "Restaurar",
    "saves.none": "Nenhum backup.", "saves.files": "Arquivos", "saves.changed": "Alterações", "saves.addFolder": "Adicionar pasta",
    "saves.folder": "Pasta de saves", "saves.cloud": "Sincronizar nuvem", "saves.cloudDone": "Saves na nuvem sincronizados.",
    "saves.backupDone": "Backup criado.", "saves.restoreDone": "Backup restaurado.", "saves.confirmRestore": "Restaurar este backup? Os arquivos atuais serão substituídos.",
    "ach.none": "Nenhuma conquista disponível.", "ach.locked": "Bloqueada", "ach.unlocked": "Desbloqueada",
    "installs.title": "Instalações", "installs.active": "Ativa", "installs.activate": "Usar esta instalação",
    "x.useDefault": "Usar o padrão", "x.envInherited": "Igual às variáveis padrão.", "x.envCustom": "Variáveis personalizadas para este jogo.",
  },
};

for (const lang of Object.keys(EXTRA_I18N)) Object.assign(I18N[lang], EXTRA_I18N[lang]);
Object.assign(I18N.fr, { "Volume": "Volume", "x.trayUnavailable": "Zone de notification indisponible sur ce bureau." });
Object.assign(I18N.en, { "Volume": "Volume", "x.trayUnavailable": "Notification area unavailable on this desktop." });
Object.assign(I18N.es, { "Volume": "Volumen", "x.trayUnavailable": "Área de notificación no disponible en este escritorio." });
Object.assign(I18N.de, { "Volume": "Lautstärke", "x.trayUnavailable": "Benachrichtigungsbereich auf diesem Desktop nicht verfügbar." });
Object.assign(I18N.pt, { "Volume": "Volume", "x.trayUnavailable": "Área de notificação indisponível neste ambiente." });

Object.assign(I18N.es, {
  "x.home": "Inicio", "x.store": "Tienda", "x.mygames": "Mis juegos", "x.inGame": "Jugando", "x.palette": "Ir a un juego o acción…",
  "x.none": "Sin resultados", "x.filters": "Filtros", "x.groupBy": "Agrupar", "x.back": "Biblioteca", "x.news": "Noticias", "x.ach": "Logros", "x.hist": "Historial",
  "x.mods": "Mods", "x.tabs": "Pestañas", "x.overview": "Resumen", "x.refresh": "Actualizar", "x.noNews": "No hay noticias para este juego.", "x.noAppId": "Este juego no tiene id de Steam: las noticias y notas no están disponibles.",
  "x.settingsGame": "Ajustes del juego", "x.customize": "Personalizar", "x.logBtn": "Registro de sesión", "x.remove": "Quitar de la biblioteca", "x.weeks": "Últimas 12 semanas",
  "x.main": "Historia principal", "x.extra": "Historia + extras", "x.compl": "Completista", "x.hltbLink": "Ver en HowLongToBeat", "x.search": "Buscar", "x.updates": "Actualizaciones",
  "x.view": "Vista", "x.add": "Añadir un juego", "x.sessions": "Sesiones", "x.allStatuses": "Todos los estados",
  "x.allGenres": "Todos los géneros", "x.allTags": "Todas las etiquetas", "x.favOnly": "Solo favoritos", "x.reset": "Restablecer", "x.continue": "Continuar", "x.favorites": "Favoritos", "x.backlog": "Pendientes",
  "x.save": "Guardar", "x.general": "General", "x.proton": "Proton", "x.env": "Variables", "x.data": "Datos", "x.dll": "DLL overrides", "x.settingsTab": "Ajustes",
  "x.noEnv": "Ninguna variable.", "x.addVar": "Añadir una variable", "x.addDll": "Añadir una DLL", "x.noDll": "Sin overrides.", "x.native": "native", "x.builtin": "builtin",
  "x.updateInstall": "Instalar y reiniciar", "x.updateInstalling": "Descargando y verificando…",
});
Object.assign(I18N.de, {
  "x.home": "Start", "x.store": "Shop", "x.mygames": "Meine Spiele", "x.inGame": "Läuft", "x.palette": "Zu einem Spiel oder einer Aktion springen…",
  "x.none": "Keine Treffer", "x.filters": "Filter", "x.groupBy": "Gruppieren", "x.back": "Bibliothek", "x.news": "Neuigkeiten", "x.ach": "Erfolge", "x.hist": "Verlauf",
  "x.mods": "Mods", "x.tabs": "Tabs", "x.overview": "Übersicht", "x.refresh": "Aktualisieren", "x.noNews": "Keine Neuigkeiten für dieses Spiel.", "x.noAppId": "Dieses Spiel hat keine Steam-ID: Neuigkeiten und Bewertungen sind nicht verfügbar.",
  "x.settingsGame": "Spieleinstellungen", "x.customize": "Anpassen", "x.logBtn": "Sitzungsprotokoll", "x.remove": "Aus der Bibliothek entfernen", "x.weeks": "Letzte 12 Wochen",
  "x.main": "Hauptstory", "x.extra": "Story + Extras", "x.compl": "Komplettist", "x.hltbLink": "Auf HowLongToBeat ansehen", "x.search": "Suchen", "x.updates": "Updates",
  "x.view": "Ansicht", "x.add": "Spiel hinzufügen", "x.sessions": "Sitzungen", "x.allStatuses": "Alle Status",
  "x.allGenres": "Alle Genres", "x.allTags": "Alle Tags", "x.favOnly": "Nur Favoriten", "x.reset": "Zurücksetzen", "x.continue": "Weiter", "x.favorites": "Favoriten", "x.backlog": "Warteliste",
  "x.save": "Speichern", "x.general": "Allgemein", "x.proton": "Proton", "x.env": "Variablen", "x.data": "Daten", "x.dll": "DLL overrides", "x.settingsTab": "Einstellungen",
  "x.noEnv": "Keine Variablen.", "x.addVar": "Variable hinzufügen", "x.addDll": "DLL hinzufügen", "x.noDll": "Keine Overrides.", "x.native": "native", "x.builtin": "builtin",
  "x.updateInstall": "Installieren und neu starten", "x.updateInstalling": "Herunterladen und prüfen…",
});
Object.assign(I18N.pt, {
  "x.home": "Início", "x.store": "Loja", "x.mygames": "Meus jogos", "x.inGame": "Jogando", "x.palette": "Ir para um jogo ou ação…",
  "x.none": "Nenhum resultado", "x.filters": "Filtros", "x.groupBy": "Agrupar", "x.back": "Biblioteca", "x.news": "Notícias", "x.ach": "Conquistas", "x.hist": "Histórico",
  "x.mods": "Mods", "x.tabs": "Abas", "x.overview": "Visão geral", "x.refresh": "Atualizar", "x.noNews": "Nenhuma notícia para este jogo.", "x.noAppId": "Este jogo não tem id da Steam: notícias e notas não estão disponíveis.",
  "x.settingsGame": "Configurações do jogo", "x.customize": "Personalizar", "x.logBtn": "Registro da sessão", "x.remove": "Remover da biblioteca", "x.weeks": "Últimas 12 semanas",
  "x.main": "História principal", "x.extra": "História + extras", "x.compl": "Completista", "x.hltbLink": "Ver no HowLongToBeat", "x.search": "Pesquisar", "x.updates": "Atualizações",
  "x.view": "Visualização", "x.add": "Adicionar um jogo", "x.sessions": "Sessões", "x.allStatuses": "Todos os estados",
  "x.allGenres": "Todos os gêneros", "x.allTags": "Todas as tags", "x.favOnly": "Somente favoritos", "x.reset": "Redefinir", "x.continue": "Continuar", "x.favorites": "Favoritos", "x.backlog": "Pendentes",
  "x.save": "Salvar", "x.general": "Geral", "x.proton": "Proton", "x.env": "Variáveis", "x.data": "Dados", "x.dll": "DLL overrides", "x.settingsTab": "Configurações",
  "x.noEnv": "Nenhuma variável.", "x.addVar": "Adicionar uma variável", "x.addDll": "Adicionar uma DLL", "x.noDll": "Nenhum override.", "x.native": "native", "x.builtin": "builtin",
  "x.updateInstall": "Instalar e reiniciar", "x.updateInstalling": "Baixando e verificando…",
});

Object.assign(I18N.fr, { "ach.storeOnly": "Les succès sont disponibles pour les jeux de boutique installés.", "x.noSteamId": "Ce jeu n'a pas d'identifiant Steam.", "x.noGame": "Jeu introuvable.", "x.noStoreInstall": "Aucune installation de boutique vérifiée." });
Object.assign(I18N.en, { "ach.storeOnly": "Achievements are available for installed store games.", "x.noSteamId": "This game has no Steam ID.", "x.noGame": "Game not found.", "x.noStoreInstall": "No verified store installation." });
Object.assign(I18N.es, { "ach.storeOnly": "Los logros están disponibles para los juegos de tienda instalados.", "x.noSteamId": "Este juego no tiene identificador de Steam.", "x.noGame": "Juego no encontrado.", "x.noStoreInstall": "Ninguna instalación de tienda verificada." });
Object.assign(I18N.de, { "ach.storeOnly": "Erfolge sind für installierte Store-Spiele verfügbar.", "x.noSteamId": "Dieses Spiel hat keine Steam-ID.", "x.noGame": "Spiel nicht gefunden.", "x.noStoreInstall": "Keine verifizierte Store-Installation." });
Object.assign(I18N.pt, { "ach.storeOnly": "As conquistas estão disponíveis para jogos de loja instalados.", "x.noSteamId": "Este jogo não tem identificador Steam.", "x.noGame": "Jogo não encontrado.", "x.noStoreInstall": "Nenhuma instalação de loja verificada." });

Object.assign(I18N.fr, { "pv.epicBuiltin": "Moteur epicdl intégré · compte non connecté", "pv.epicSession": "Session epicdl", "pv.epicDirect": "Connexion directe", "pv.gogMissing": "gogdl n'est pas installé", "pv.gogInstalled": "gogdl installé · compte non connecté", "pv.gogSession": "Session gogdl", "pv.itchSaved": "Clé API personnelle enregistrée", "pv.itchHint": "Clé API personnelle, pour la bibliothèque possédée" });
Object.assign(I18N.en, { "pv.epicBuiltin": "Built-in epicdl engine · no account connected", "pv.epicSession": "epicdl session", "pv.epicDirect": "Direct connection", "pv.gogMissing": "gogdl is not installed", "pv.gogInstalled": "gogdl installed · no account connected", "pv.gogSession": "gogdl session", "pv.itchSaved": "Personal API key saved", "pv.itchHint": "Personal API key for your owned library" });
Object.assign(I18N.es, { "pv.epicBuiltin": "Motor epicdl integrado · cuenta no conectada", "pv.epicSession": "Sesión de epicdl", "pv.epicDirect": "Conexión directa", "pv.gogMissing": "gogdl no está instalado", "pv.gogInstalled": "gogdl instalado · cuenta no conectada", "pv.gogSession": "Sesión de gogdl", "pv.itchSaved": "Clave API personal guardada", "pv.itchHint": "Clave API personal para tu biblioteca" });
Object.assign(I18N.de, { "pv.epicBuiltin": "Integrierte epicdl-Engine · kein Konto verbunden", "pv.epicSession": "epicdl-Sitzung", "pv.epicDirect": "Direkte Verbindung", "pv.gogMissing": "gogdl ist nicht installiert", "pv.gogInstalled": "gogdl installiert · kein Konto verbunden", "pv.gogSession": "gogdl-Sitzung", "pv.itchSaved": "Persönlicher API-Schlüssel gespeichert", "pv.itchHint": "Persönlicher API-Schlüssel für deine Bibliothek" });
Object.assign(I18N.pt, { "pv.epicBuiltin": "Motor epicdl integrado · conta não conectada", "pv.epicSession": "Sessão epicdl", "pv.epicDirect": "Conexão direta", "pv.gogMissing": "O gogdl não está instalado", "pv.gogInstalled": "gogdl instalado · conta não conectada", "pv.gogSession": "Sessão do gogdl", "pv.itchSaved": "Chave API pessoal salva", "pv.itchHint": "Chave API pessoal para sua biblioteca" });

Object.assign(I18N.fr, { "x.logo": "Logo", "x.icon": "Icône", "art.search": "Rechercher une illustration" });
Object.assign(I18N.en, { "x.logo": "Logo", "x.icon": "Icon", "art.search": "Search artwork" });
Object.assign(I18N.es, { "x.logo": "Logotipo", "x.icon": "Icono", "art.search": "Buscar ilustración" });
Object.assign(I18N.de, { "x.logo": "Logo", "x.icon": "Symbol", "art.search": "Artwork suchen" });
Object.assign(I18N.pt, { "x.logo": "Logotipo", "x.icon": "Ícone", "art.search": "Pesquisar arte" });

Object.assign(I18N.fr, { "st.specials": "Offres spéciales", "st.topSellers": "Meilleures ventes", "st.newReleases": "Nouveautés", "st.comingSoon": "Prochainement", "st.popular": "Populaires sur Steam" });
Object.assign(I18N.en, { "st.specials": "Specials", "st.topSellers": "Top sellers", "st.newReleases": "New releases", "st.comingSoon": "Coming soon", "st.popular": "Popular on Steam" });
Object.assign(I18N.es, { "st.specials": "Ofertas", "st.topSellers": "Más vendidos", "st.newReleases": "Novedades", "st.comingSoon": "Próximamente", "st.popular": "Populares en Steam" });
Object.assign(I18N.de, { "st.specials": "Angebote", "st.topSellers": "Bestseller", "st.newReleases": "Neuerscheinungen", "st.comingSoon": "Demnächst", "st.popular": "Beliebt auf Steam" });
Object.assign(I18N.pt, { "st.specials": "Ofertas", "st.topSellers": "Mais vendidos", "st.newReleases": "Novidades", "st.comingSoon": "Em breve", "st.popular": "Populares na Steam" });

Object.assign(I18N.fr, { "pv.filter.all": "Tous les statuts" });
Object.assign(I18N.en, { "pv.filter.all": "All statuses" });
Object.assign(I18N.es, { "pv.filter.all": "Todos los estados" });
Object.assign(I18N.de, { "pv.filter.all": "Alle Status" });
Object.assign(I18N.pt, { "pv.filter.all": "Todos os estados" });

Object.assign(I18N.fr, {
  "deck.mode": "Mode Deck", "deck.exit": "Quitter le mode Deck", "deck.quit": "Quitter Quark", "deck.menu": "Menu Deck",
  "deck.hint.open": "Ouvrir", "deck.hint.back": "Retour", "deck.hint.play": "Jouer", "deck.hint.favorite": "Favori",
  "deck.hint.tabs": "Onglets", "deck.hint.menu": "Menu",
});
Object.assign(I18N.en, {
  "deck.mode": "Deck mode", "deck.exit": "Exit Deck mode", "deck.quit": "Quit Quark", "deck.menu": "Deck menu",
  "deck.hint.open": "Open", "deck.hint.back": "Back", "deck.hint.play": "Play", "deck.hint.favorite": "Favorite",
  "deck.hint.tabs": "Tabs", "deck.hint.menu": "Menu",
});
Object.assign(I18N.es, {
  "deck.mode": "Modo Deck", "deck.exit": "Salir del modo Deck", "deck.quit": "Salir de Quark", "deck.menu": "Menú Deck",
  "deck.hint.open": "Abrir", "deck.hint.back": "Atrás", "deck.hint.play": "Jugar", "deck.hint.favorite": "Favorito",
  "deck.hint.tabs": "Pestañas", "deck.hint.menu": "Menú",
});
Object.assign(I18N.de, {
  "deck.mode": "Deck-Modus", "deck.exit": "Deck-Modus verlassen", "deck.quit": "Quark beenden", "deck.menu": "Deck-Menü",
  "deck.hint.open": "Öffnen", "deck.hint.back": "Zurück", "deck.hint.play": "Spielen", "deck.hint.favorite": "Favorit",
  "deck.hint.tabs": "Tabs", "deck.hint.menu": "Menü",
});
Object.assign(I18N.pt, {
  "deck.mode": "Modo Deck", "deck.exit": "Sair do modo Deck", "deck.quit": "Sair do Quark", "deck.menu": "Menu Deck",
  "deck.hint.open": "Abrir", "deck.hint.back": "Voltar", "deck.hint.play": "Jogar", "deck.hint.favorite": "Favorito",
  "deck.hint.tabs": "Abas", "deck.hint.menu": "Menu",
});

Object.assign(I18N.fr, {
  "pv.transfers": "Téléchargements", "pv.noTransfers": "Aucun téléchargement en cours.", "pv.cancel": "Annuler",
  "pv.cancelling": "Annulation…", "pv.cancelled": "Téléchargement annulé.", "pv.preparing": "Préparation…",
  "pv.installFailed": "Le téléchargement a échoué.", "pv.installDone": "Installation terminée.",
});
Object.assign(I18N.en, {
  "pv.transfers": "Downloads", "pv.noTransfers": "No download in progress.", "pv.cancel": "Cancel",
  "pv.cancelling": "Cancelling…", "pv.cancelled": "Download cancelled.", "pv.preparing": "Preparing…",
  "pv.installFailed": "The download failed.", "pv.installDone": "Installation complete.",
});
Object.assign(I18N.es, {
  "pv.transfers": "Descargas", "pv.noTransfers": "No hay descargas en curso.", "pv.cancel": "Cancelar",
  "pv.cancelling": "Cancelando…", "pv.cancelled": "Descarga cancelada.", "pv.preparing": "Preparando…",
  "pv.installFailed": "La descarga falló.", "pv.installDone": "Instalación terminada.",
});
Object.assign(I18N.de, {
  "pv.transfers": "Downloads", "pv.noTransfers": "Kein Download läuft.", "pv.cancel": "Abbrechen",
  "pv.cancelling": "Wird abgebrochen…", "pv.cancelled": "Download abgebrochen.", "pv.preparing": "Vorbereitung…",
  "pv.installFailed": "Der Download ist fehlgeschlagen.", "pv.installDone": "Installation abgeschlossen.",
});
Object.assign(I18N.pt, {
  "pv.transfers": "Downloads", "pv.noTransfers": "Nenhum download em andamento.", "pv.cancel": "Cancelar",
  "pv.cancelling": "Cancelando…", "pv.cancelled": "Download cancelado.", "pv.preparing": "Preparando…",
  "pv.installFailed": "O download falhou.", "pv.installDone": "Instalação concluída.",
});

Object.assign(I18N.fr, {
  "scan.title": "Scanner un dossier", "scan.placeholder": "Dossier contenant les jeux", "scan.hint": "Choisissez un dossier : Quark détecte les exécutables et ignore les doublons.",
  "scan.scanning": "Analyse…", "scan.found": "{n} jeu(x) trouvé(s).", "scan.none": "Aucun exécutable trouvé.", "scan.add": "Ajouter la sélection", "scan.pickFirst": "Choisissez d'abord un dossier.", "scan.added": "{n} jeu(x) ajouté(s).",
  "art.choose": "Choisir une image", "art.loading": "Recherche des illustrations…", "art.none": "Aucune illustration trouvée.", "art.cover": "Couverture", "art.hero": "Bannière", "art.logo": "Logo", "art.icon": "Icône",
});
Object.assign(I18N.en, {
  "scan.title": "Scan a folder", "scan.placeholder": "Folder containing games", "scan.hint": "Pick a folder: Quark finds executables and skips duplicates.",
  "scan.scanning": "Scanning…", "scan.found": "{n} game(s) found.", "scan.none": "No executable found.", "scan.add": "Add selected", "scan.pickFirst": "Pick a folder first.", "scan.added": "{n} game(s) added.",
  "art.choose": "Choose an image", "art.loading": "Finding artwork…", "art.none": "No artwork found.", "art.cover": "Cover", "art.hero": "Banner", "art.logo": "Logo", "art.icon": "Icon",
});
Object.assign(I18N.es, {
  "scan.title": "Escanear una carpeta", "scan.placeholder": "Carpeta con los juegos", "scan.hint": "Elige una carpeta: Quark detecta ejecutables y evita duplicados.",
  "scan.scanning": "Analizando…", "scan.found": "{n} juego(s) encontrado(s).", "scan.none": "No se encontró ningún ejecutable.", "scan.add": "Añadir selección", "scan.pickFirst": "Elige primero una carpeta.", "scan.added": "{n} juego(s) añadido(s).",
  "art.choose": "Elegir una imagen", "art.loading": "Buscando ilustraciones…", "art.none": "No se encontró ninguna ilustración.", "art.cover": "Portada", "art.hero": "Banner", "art.logo": "Logo", "art.icon": "Icono",
});
Object.assign(I18N.de, {
  "scan.title": "Ordner scannen", "scan.placeholder": "Ordner mit den Spielen", "scan.hint": "Einen Ordner wählen: Quark findet Programme und überspringt Duplikate.",
  "scan.scanning": "Wird analysiert…", "scan.found": "{n} Spiel(e) gefunden.", "scan.none": "Kein Programm gefunden.", "scan.add": "Auswahl hinzufügen", "scan.pickFirst": "Zuerst einen Ordner wählen.", "scan.added": "{n} Spiel(e) hinzugefügt.",
  "art.choose": "Bild auswählen", "art.loading": "Illustrationen werden gesucht…", "art.none": "Keine Illustration gefunden.", "art.cover": "Cover", "art.hero": "Banner", "art.logo": "Logo", "art.icon": "Icon",
});
Object.assign(I18N.pt, {
  "scan.title": "Digitalizar uma pasta", "scan.placeholder": "Pasta com os jogos", "scan.hint": "Escolha uma pasta: o Quark encontra executáveis e ignora duplicados.",
  "scan.scanning": "A analisar…", "scan.found": "{n} jogo(s) encontrado(s).", "scan.none": "Nenhum executável encontrado.", "scan.add": "Adicionar seleção", "scan.pickFirst": "Escolha primeiro uma pasta.", "scan.added": "{n} jogo(s) adicionado(s).",
  "art.choose": "Escolher uma imagem", "art.loading": "A procurar ilustrações…", "art.none": "Nenhuma ilustração encontrada.", "art.cover": "Capa", "art.hero": "Banner", "art.logo": "Logo", "art.icon": "Ícone",
});

Object.assign(I18N.fr, { "web.title": "Chercher un jeu", "web.placeholder": "Nom du jeu", "web.search": "Rechercher", "web.none": "Aucun résultat.", "web.use": "Utiliser ce nom" });
Object.assign(I18N.en, { "web.title": "Find a game", "web.placeholder": "Game name", "web.search": "Search", "web.none": "No result.", "web.use": "Use this name" });
Object.assign(I18N.es, { "web.title": "Buscar un juego", "web.placeholder": "Nombre del juego", "web.search": "Buscar", "web.none": "Sin resultados.", "web.use": "Usar este nombre" });
Object.assign(I18N.de, { "web.title": "Spiel suchen", "web.placeholder": "Spielname", "web.search": "Suchen", "web.none": "Kein Ergebnis.", "web.use": "Namen übernehmen" });
Object.assign(I18N.pt, { "web.title": "Procurar um jogo", "web.placeholder": "Nome do jogo", "web.search": "Pesquisar", "web.none": "Sem resultados.", "web.use": "Usar este nome" });

Object.assign(I18N.fr, { "batch.favorite": "Favori", "batch.status": "Statut" });
Object.assign(I18N.en, { "batch.favorite": "Favorite", "batch.status": "Status" });
Object.assign(I18N.es, { "batch.favorite": "Favorito", "batch.status": "Estado" });
Object.assign(I18N.de, { "batch.favorite": "Favorit", "batch.status": "Status" });
Object.assign(I18N.pt, { "batch.favorite": "Favorito", "batch.status": "Estado" });


Object.assign(I18N.fr, { "pv.count": "Tous les jeux · {n}", "pv.sort.title": "Nom", "pv.sort.installed": "Installés d'abord", "pv.sort.synced": "Synchronisés récemment", "pv.layout.grid": "Vue grille", "pv.layout.list": "Vue liste" });
Object.assign(I18N.en, { "pv.count": "All games · {n}", "pv.sort.title": "Name", "pv.sort.installed": "Installed first", "pv.sort.synced": "Recently synced", "pv.layout.grid": "Grid view", "pv.layout.list": "List view" });
Object.assign(I18N.es, { "pv.count": "Todos los juegos · {n}", "pv.sort.title": "Nombre", "pv.sort.installed": "Instalados primero", "pv.sort.synced": "Sincronizados recientemente", "pv.layout.grid": "Vista de cuadrícula", "pv.layout.list": "Vista de lista" });
Object.assign(I18N.de, { "pv.count": "Alle Spiele · {n}", "pv.sort.title": "Name", "pv.sort.installed": "Installierte zuerst", "pv.sort.synced": "Zuletzt synchronisiert", "pv.layout.grid": "Rasteransicht", "pv.layout.list": "Listenansicht" });
Object.assign(I18N.pt, { "pv.count": "Todos os jogos · {n}", "pv.sort.title": "Nome", "pv.sort.installed": "Instalados primeiro", "pv.sort.synced": "Sincronizados recentemente", "pv.layout.grid": "Vista de grelha", "pv.layout.list": "Vista de lista" });

Object.assign(I18N.fr, { "pv.menu": "Plus d'options", "pv.folder": "Ouvrir le dossier", "pv.copyPath": "Copier le chemin", "pv.copied": "Chemin copié", "pv.details": "Détails", "pv.provider": "Boutique", "pv.productId": "Identifiant", "pv.stateLabel": "État", "pv.path": "Chemin" });
Object.assign(I18N.en, { "pv.menu": "More options", "pv.folder": "Open folder", "pv.copyPath": "Copy path", "pv.copied": "Path copied", "pv.details": "Details", "pv.provider": "Store", "pv.productId": "Identifier", "pv.stateLabel": "State", "pv.path": "Path" });
Object.assign(I18N.es, { "pv.menu": "Más opciones", "pv.folder": "Abrir carpeta", "pv.copyPath": "Copiar ruta", "pv.copied": "Ruta copiada", "pv.details": "Detalles", "pv.provider": "Tienda", "pv.productId": "Identificador", "pv.stateLabel": "Estado", "pv.path": "Ruta" });
Object.assign(I18N.de, { "pv.menu": "Weitere Optionen", "pv.folder": "Ordner öffnen", "pv.copyPath": "Pfad kopieren", "pv.copied": "Pfad kopiert", "pv.details": "Details", "pv.provider": "Shop", "pv.productId": "Kennung", "pv.stateLabel": "Status", "pv.path": "Pfad" });
Object.assign(I18N.pt, { "pv.menu": "Mais opções", "pv.folder": "Abrir pasta", "pv.copyPath": "Copiar caminho", "pv.copied": "Caminho copiado", "pv.details": "Detalhes", "pv.provider": "Loja", "pv.productId": "Identificador", "pv.stateLabel": "Estado", "pv.path": "Caminho" });

Object.assign(I18N.fr, { "web.sites": "Sites de téléchargement", "web.hint": "Quark ne télécharge aucun fichier depuis ces sites.", "web.results": "résultat(s)", "web.siteSearch": "Chercher sur le site", "web.error": "Erreur", "web.filterAll": "Toutes", "web.open": "Ouvrir" });
Object.assign(I18N.en, { "web.sites": "Download sites", "web.hint": "Quark does not download any file from these sites.", "web.results": "result(s)", "web.siteSearch": "Search this site", "web.error": "Error", "web.filterAll": "All", "web.open": "Open" });
Object.assign(I18N.es, { "web.sites": "Sitios de descarga", "web.hint": "Quark no descarga ningún archivo de estos sitios.", "web.results": "resultado(s)", "web.siteSearch": "Buscar en el sitio", "web.error": "Error", "web.filterAll": "Todos", "web.open": "Abrir" });
Object.assign(I18N.de, { "web.sites": "Download-Seiten", "web.hint": "Quark lädt keine Dateien von diesen Seiten herunter.", "web.results": "Ergebnis(se)", "web.siteSearch": "Auf der Seite suchen", "web.error": "Fehler", "web.filterAll": "Alle", "web.open": "Öffnen" });
Object.assign(I18N.pt, { "web.sites": "Sites de download", "web.hint": "O Quark não baixa nenhum ficheiro destes sites.", "web.results": "resultado(s)", "web.siteSearch": "Procurar no site", "web.error": "Erro", "web.filterAll": "Todos", "web.open": "Abrir" });

Object.assign(I18N.fr, { "web.httpError": "Le site a refusé la recherche (HTTP {code}).", "web.unreachable": "Le site est injoignable.", "web.expired": "La recherche a expiré, réessayez.", "web.loading": "Recherche en cours…", "web.disclaimer": "Quark ne télécharge aucun fichier depuis ces sites.", "web.retry": "Réessayer", "web.steam": "Voir sur Steam", "pv.menu.openFolder": "Ouvrir le dossier", "pv.menu.copyPath": "Copier le chemin", "pv.menu.details": "Détails" });
Object.assign(I18N.en, { "web.httpError": "The site refused the search (HTTP {code}).", "web.unreachable": "The site is unreachable.", "web.expired": "The search expired, try again.", "web.loading": "Searching…", "web.disclaimer": "Quark does not download any file from these sites.", "web.retry": "Retry", "web.steam": "View on Steam", "pv.menu.openFolder": "Open folder", "pv.menu.copyPath": "Copy path", "pv.menu.details": "Details" });
Object.assign(I18N.es, { "web.httpError": "El sitio rechazó la búsqueda (HTTP {code}).", "web.unreachable": "El sitio no está disponible.", "web.expired": "La búsqueda caducó, inténtalo de nuevo.", "web.loading": "Buscando…", "web.disclaimer": "Quark no descarga ningún archivo de estos sitios.", "web.retry": "Reintentar", "web.steam": "Ver en Steam", "pv.menu.openFolder": "Abrir carpeta", "pv.menu.copyPath": "Copiar ruta", "pv.menu.details": "Detalles" });
Object.assign(I18N.de, { "web.httpError": "Die Seite hat die Suche abgelehnt (HTTP {code}).", "web.unreachable": "Die Seite ist nicht erreichbar.", "web.expired": "Die Suche ist abgelaufen, bitte erneut versuchen.", "web.loading": "Suche läuft…", "web.disclaimer": "Quark lädt keine Dateien von diesen Seiten herunter.", "web.retry": "Erneut versuchen", "web.steam": "Auf Steam ansehen", "pv.menu.openFolder": "Ordner öffnen", "pv.menu.copyPath": "Pfad kopieren", "pv.menu.details": "Details" });
Object.assign(I18N.pt, { "web.httpError": "O site recusou a pesquisa (HTTP {code}).", "web.unreachable": "O site está inacessível.", "web.expired": "A pesquisa expirou, tente novamente.", "web.loading": "A pesquisar…", "web.disclaimer": "O Quark não baixa nenhum ficheiro destes sites.", "web.retry": "Tentar novamente", "web.steam": "Ver na Steam", "pv.menu.openFolder": "Abrir pasta", "pv.menu.copyPath": "Copiar caminho", "pv.menu.details": "Detalhes" });

Object.assign(I18N.fr, {
  "settings.extensions": "Extensions",
  "ext.title": "Extensions de recherche",
  "ext.hint": "Quark n'installe aucune extension par défaut. Ajoute un manifeste HTTPS pour activer des sites de téléchargement. Quark ne télécharge aucun fichier depuis ces sites.",
  "web.disabled": "Aucune extension active. Ajoute un manifeste dans Réglages → Extensions pour activer la recherche de sites.",
  "ext.urlPlaceholder": "https://exemple.com/quark-extension.json",
  "ext.add": "Ajouter",
  "ext.empty": "Aucune extension active. La recherche de sites est désactivée.",
  "ext.refresh": "Actualiser",
  "ext.remove": "Retirer",
  "ext.sites": "{n} site(s)",
  "ext.updated": "Actualisée le {date}",
  "ext.stale": "À actualiser",
  "ext.template": "Modèle et guide : docs/extensions/README.md",
  "ext.unknown": "Extension sans nom",
  "ext.urlRequired": "Colle l'adresse HTTPS du manifeste.",
  "ext.added": "Extension ajoutée.",
  "ext.refreshed": "Extension actualisée.",
  "ext.removed": "Extension retirée.",
  "ext.removeConfirm": "Retirer cette extension et masquer ses sites ?",
  "ext.test": "Tester",
  "ext.testing": "Test en cours…",
  "ext.testOk": "Réponse OK : {n} résultat(s)",
  "ext.import": "Importer un fichier",
  "ext.imported": "Manifeste importé.",
});
Object.assign(I18N.en, {
  "settings.extensions": "Extensions",
  "ext.title": "Search extensions",
  "ext.hint": "Quark installs no extension by default. Add an HTTPS manifest to enable download sites. Quark never downloads files from them.",
  "web.disabled": "No active extension. Add a manifest in Settings → Extensions to enable site search.",
  "ext.urlPlaceholder": "https://exemple.com/quark-extension.json",
  "ext.add": "Add",
  "ext.empty": "No active extension. Site search is disabled.",
  "ext.refresh": "Refresh",
  "ext.remove": "Remove",
  "ext.sites": "{n} site(s)",
  "ext.updated": "Updated {date}",
  "ext.stale": "Needs refresh",
  "ext.template": "Template and guide: docs/extensions/README.md",
  "ext.unknown": "Unnamed extension",
  "ext.urlRequired": "Paste the manifest HTTPS address.",
  "ext.added": "Extension added.",
  "ext.refreshed": "Extension refreshed.",
  "ext.removed": "Extension removed.",
  "ext.removeConfirm": "Remove this extension and hide its sites?",
  "ext.test": "Test",
  "ext.testing": "Testing…",
  "ext.testOk": "Response OK: {n} result(s)",
  "ext.import": "Import a file",
  "ext.imported": "Manifest imported.",
});
Object.assign(I18N.es, {
  "settings.extensions": "Extensiones",
  "ext.title": "Extensiones de búsqueda",
  "ext.hint": "Quark no instala ninguna extensión por defecto. Añade un manifiesto HTTPS para activar sitios de descarga. Quark no descarga archivos de ellos.",
  "web.disabled": "Ninguna extensión activa. Añade un manifiesto en Ajustes → Extensiones para activar la búsqueda en sitios.",
  "ext.urlPlaceholder": "https://exemple.com/quark-extension.json",
  "ext.add": "Añadir",
  "ext.empty": "Ninguna extensión activa. La búsqueda en sitios está desactivada.",
  "ext.refresh": "Actualizar",
  "ext.remove": "Quitar",
  "ext.sites": "{n} sitio(s)",
  "ext.updated": "Actualizada el {date}",
  "ext.stale": "Necesita actualización",
  "ext.template": "Plantilla y guía: docs/extensions/README.md",
  "ext.unknown": "Extensión sin nombre",
  "ext.urlRequired": "Pega la dirección HTTPS del manifiesto.",
  "ext.added": "Extensión añadida.",
  "ext.refreshed": "Extensión actualizada.",
  "ext.removed": "Extensión eliminada.",
  "ext.removeConfirm": "¿Quitar esta extensión y ocultar sus sitios?",
  "ext.test": "Probar",
  "ext.testing": "Probando…",
  "ext.testOk": "Respuesta correcta: {n} resultado(s)",
  "ext.import": "Importar un archivo",
  "ext.imported": "Manifiesto importado.",
});
Object.assign(I18N.de, {
  "settings.extensions": "Erweiterungen",
  "ext.title": "Such-Erweiterungen",
  "ext.hint": "Quark installiert standardmäßig keine Erweiterung. Füge ein HTTPS-Manifest hinzu, um Download-Seiten zu aktivieren. Quark lädt dort keine Dateien herunter.",
  "web.disabled": "Keine aktive Erweiterung. Füge ein Manifest unter Einstellungen → Erweiterungen hinzu, um die Seitensuche zu aktivieren.",
  "ext.urlPlaceholder": "https://exemple.com/quark-extension.json",
  "ext.add": "Hinzufügen",
  "ext.empty": "Keine aktive Erweiterung. Die Seitensuche ist deaktiviert.",
  "ext.refresh": "Aktualisieren",
  "ext.remove": "Entfernen",
  "ext.sites": "{n} Seite(n)",
  "ext.updated": "Aktualisiert am {date}",
  "ext.stale": "Aktualisierung nötig",
  "ext.template": "Vorlage und Anleitung: docs/extensions/README.md",
  "ext.unknown": "Unbenannte Erweiterung",
  "ext.urlRequired": "Füge die HTTPS-Adresse des Manifests ein.",
  "ext.added": "Erweiterung hinzugefügt.",
  "ext.refreshed": "Erweiterung aktualisiert.",
  "ext.removed": "Erweiterung entfernt.",
  "ext.removeConfirm": "Diese Erweiterung entfernen und ihre Seiten ausblenden?",
  "ext.test": "Testen",
  "ext.testing": "Wird getestet…",
  "ext.testOk": "Antwort OK: {n} Ergebnis(se)",
  "ext.import": "Datei importieren",
  "ext.imported": "Manifest importiert.",
});
Object.assign(I18N.pt, {
  "settings.extensions": "Extensões",
  "ext.title": "Extensões de pesquisa",
  "ext.hint": "O Quark não instala nenhuma extensão por predefinição. Adiciona um manifesto HTTPS para ativar sites de download. O Quark não descarrega ficheiros desses sites.",
  "web.disabled": "Nenhuma extensão ativa. Adiciona um manifesto em Definições → Extensões para ativar a pesquisa em sites.",
  "ext.urlPlaceholder": "https://exemple.com/quark-extension.json",
  "ext.add": "Adicionar",
  "ext.empty": "Nenhuma extensão ativa. A pesquisa em sites está desativada.",
  "ext.refresh": "Atualizar",
  "ext.remove": "Remover",
  "ext.sites": "{n} site(s)",
  "ext.updated": "Atualizada a {date}",
  "ext.stale": "Precisa de atualização",
  "ext.template": "Modelo e guia: docs/extensions/README.md",
  "ext.unknown": "Extensão sem nome",
  "ext.urlRequired": "Cola o endereço HTTPS do manifesto.",
  "ext.added": "Extensão adicionada.",
  "ext.refreshed": "Extensão atualizada.",
  "ext.removed": "Extensão removida.",
  "ext.removeConfirm": "Remover esta extensão e ocultar os seus sites?",
  "ext.test": "Testar",
  "ext.testing": "A testar…",
  "ext.testOk": "Resposta OK: {n} resultado(s)",
  "ext.import": "Importar um ficheiro",
  "ext.imported": "Manifesto importado.",
});

Object.assign(I18N.fr, { "steam.title": "Associer une fiche Steam", "steam.hint": "Choisissez la fiche qui correspond au jeu : elle remplit l'AppID, les métadonnées et les illustrations manquantes.", "steam.placeholder": "Nom du jeu sur Steam", "steam.search": "Chercher sur Steam", "steam.none": "Aucune fiche trouvée.", "steam.linked": "Fiche Steam associée" });
Object.assign(I18N.en, { "steam.title": "Link a Steam page", "steam.hint": "Pick the page that matches the game: it fills the AppID, the metadata and any missing artwork.", "steam.placeholder": "Game name on Steam", "steam.search": "Search Steam", "steam.none": "No page found.", "steam.linked": "Steam page linked" });
Object.assign(I18N.es, { "steam.title": "Vincular una ficha de Steam", "steam.hint": "Elige la ficha que corresponde al juego: rellena el AppID, los metadatos y las ilustraciones que falten.", "steam.placeholder": "Nombre del juego en Steam", "steam.search": "Buscar en Steam", "steam.none": "No se encontró ninguna ficha.", "steam.linked": "Ficha de Steam vinculada" });
Object.assign(I18N.de, { "steam.title": "Steam-Seite verknüpfen", "steam.hint": "Wähle die passende Seite: sie füllt AppID, Metadaten und fehlende Bilder.", "steam.placeholder": "Spielname auf Steam", "steam.search": "Auf Steam suchen", "steam.none": "Keine Seite gefunden.", "steam.linked": "Steam-Seite verknüpft" });
Object.assign(I18N.pt, { "steam.title": "Associar uma ficha da Steam", "steam.hint": "Escolha a ficha que corresponde ao jogo: preenche o AppID, os metadados e as ilustrações em falta.", "steam.placeholder": "Nome do jogo na Steam", "steam.search": "Procurar na Steam", "steam.none": "Nenhuma ficha encontrada.", "steam.linked": "Ficha da Steam associada" });

Object.assign(I18N.fr, { "remove.folder": "Supprimer aussi le dossier d'installation ({path})", "remove.chooseFolder": "Choisir un autre dossier" });
Object.assign(I18N.en, { "remove.folder": "Also delete the install folder ({path})", "remove.chooseFolder": "Choose another folder" });
Object.assign(I18N.es, { "remove.folder": "Borrar también la carpeta de instalación ({path})", "remove.chooseFolder": "Elegir otra carpeta" });
Object.assign(I18N.de, { "remove.folder": "Installationsordner ebenfalls löschen ({path})", "remove.chooseFolder": "Anderen Ordner wählen" });
Object.assign(I18N.pt, { "remove.folder": "Apagar também a pasta de instalação ({path})", "remove.chooseFolder": "Escolher outra pasta" });

Object.assign(I18N.fr, { "pv.importProgress": "{done} / {n} jeux importés" });
Object.assign(I18N.en, { "pv.importProgress": "{done} / {n} games imported" });
Object.assign(I18N.es, { "pv.importProgress": "{done} / {n} juegos importados" });
Object.assign(I18N.de, { "pv.importProgress": "{done} / {n} Spiele importiert" });
Object.assign(I18N.pt, { "pv.importProgress": "{done} / {n} jogos importados" });
Object.assign(I18N.fr, { "scan.capped": "Seuls les {n} premiers résultats sont affichés.", "scan.already": "Déjà dans la bibliothèque" });
Object.assign(I18N.en, { "scan.capped": "Only the first {n} results are shown.", "scan.already": "Already in the library" });
Object.assign(I18N.es, { "scan.capped": "Solo se muestran los primeros {n} resultados.", "scan.already": "Ya está en la biblioteca" });
Object.assign(I18N.de, { "scan.capped": "Nur die ersten {n} Ergebnisse werden angezeigt.", "scan.already": "Bereits in der Bibliothek" });
Object.assign(I18N.pt, { "scan.capped": "Apenas os primeiros {n} resultados são apresentados.", "scan.already": "Já está na biblioteca" });
Object.assign(I18N.ru, { "scan.capped": "Показаны только первые {n} результатов.", "scan.already": "Уже в библиотеке" });

// 2.2.9 : dossiers de sauvegarde personnalisés.
Object.assign(I18N.fr, { "saves.removeFolder": "Retirer ce dossier" });
Object.assign(I18N.en, { "saves.removeFolder": "Remove this folder" });
Object.assign(I18N.es, { "saves.removeFolder": "Quitar esta carpeta" });
Object.assign(I18N.de, { "saves.removeFolder": "Diesen Ordner entfernen" });
Object.assign(I18N.pt, { "saves.removeFolder": "Remover esta pasta" });
Object.assign(I18N.ru, { "saves.removeFolder": "Удалить эту папку" });

// 2.3.0 : détection des dossiers de sauvegarde GOG.
Object.assign(I18N.fr, { "saves.detect": "Détecter", "saves.detectNone": "Aucun dossier de sauvegarde détecté.", "saves.detectTitle": "Dossiers de sauvegarde détectés", "saves.detectHint": "Choisis le dossier utilisé par le jeu. Quark le mémorise pour cette installation.", "saves.detectUse": "Utiliser", "saves.detectOther": "Choisir un autre dossier", "saves.detectMemory": "Dossier actuel", "saves.detectPreset": "Dossier connu", "saves.detectHeuristic": "Suggestion", "saves.currentPath": "Dossier synchronisé", "saves.clearPath": "Oublier ce dossier", "saves.notSet": "Aucun dossier" });
Object.assign(I18N.en, { "saves.detect": "Detect", "saves.detectNone": "No save folder detected.", "saves.detectTitle": "Detected save folders", "saves.detectHint": "Pick the folder the game uses. Quark remembers it for this installation.", "saves.detectUse": "Use", "saves.detectOther": "Choose another folder", "saves.detectMemory": "Current folder", "saves.detectPreset": "Known folder", "saves.detectHeuristic": "Suggestion", "saves.currentPath": "Synced folder", "saves.clearPath": "Forget this folder", "saves.notSet": "No folder" });
Object.assign(I18N.es, { "saves.detect": "Detectar", "saves.detectNone": "No se detectó ninguna carpeta de partidas.", "saves.detectTitle": "Carpetas de partidas detectadas", "saves.detectHint": "Elige la carpeta que usa el juego. Quark la recuerda para esta instalación.", "saves.detectUse": "Usar", "saves.detectOther": "Elegir otra carpeta", "saves.detectMemory": "Carpeta actual", "saves.detectPreset": "Carpeta conocida", "saves.detectHeuristic": "Sugerencia", "saves.currentPath": "Carpeta sincronizada", "saves.clearPath": "Olvidar esta carpeta", "saves.notSet": "Sin carpeta" });
Object.assign(I18N.de, { "saves.detect": "Erkennen", "saves.detectNone": "Kein Spielstand-Ordner erkannt.", "saves.detectTitle": "Erkannte Spielstand-Ordner", "saves.detectHint": "Wähle den Ordner, den das Spiel verwendet. Quark merkt ihn sich für diese Installation.", "saves.detectUse": "Verwenden", "saves.detectOther": "Anderen Ordner wählen", "saves.detectMemory": "Aktueller Ordner", "saves.detectPreset": "Bekannter Ordner", "saves.detectHeuristic": "Vorschlag", "saves.currentPath": "Synchronisierter Ordner", "saves.clearPath": "Diesen Ordner vergessen", "saves.notSet": "Kein Ordner" });
Object.assign(I18N.pt, { "saves.detect": "Detetar", "saves.detectNone": "Nenhuma pasta de saves detetada.", "saves.detectTitle": "Pastas de saves detetadas", "saves.detectHint": "Escolhe a pasta usada pelo jogo. O Quark memoriza-a para esta instalação.", "saves.detectUse": "Usar", "saves.detectOther": "Escolher outra pasta", "saves.detectMemory": "Pasta atual", "saves.detectPreset": "Pasta conhecida", "saves.detectHeuristic": "Sugestão", "saves.currentPath": "Pasta sincronizada", "saves.clearPath": "Esquecer esta pasta", "saves.notSet": "Sem pasta" });
Object.assign(I18N.ru, { "saves.detect": "Найти", "saves.detectNone": "Папка сохранений не найдена.", "saves.detectTitle": "Найденные папки сохранений", "saves.detectHint": "Выберите папку, которую использует игра. Quark запомнит её для этой установки.", "saves.detectUse": "Использовать", "saves.detectOther": "Выбрать другую папку", "saves.detectMemory": "Текущая папка", "saves.detectPreset": "Известная папка", "saves.detectHeuristic": "Предложение", "saves.currentPath": "Синхронизируемая папка", "saves.clearPath": "Забыть эту папку", "saves.notSet": "Папка не задана" });

// 2.3.0 : médias et métadonnées RAWG.
Object.assign(I18N.fr, { "rawg.key": "Clé RAWG (facultative)", "rawg.keyHint": "Pour les captures, bandes-annonces et infos des jeux non Steam.", "rawg.search": "Chercher sur RAWG", "rawg.searchTitle": "Associer une fiche RAWG", "rawg.link": "Associer", "rawg.linked": "Fiche RAWG associée.", "rawg.noResult": "Aucune fiche RAWG trouvée.", "rawg.openPage": "Ouvrir RAWG", "rawg.attribution": "Données et médias fournis par RAWG", "rawg.complete": "Compléter avec RAWG", "rawg.completed": "Fiche complétée avec RAWG.", "rawg.missingKey": "Ajoute une clé RAWG dans les paramètres." , "rawg.refresh": "Actualiser avec RAWG" });
Object.assign(I18N.en, { "rawg.key": "RAWG key (optional)", "rawg.keyHint": "For screenshots, trailers and info on non-Steam games.", "rawg.search": "Search RAWG", "rawg.searchTitle": "Link a RAWG page", "rawg.link": "Link", "rawg.linked": "RAWG page linked.", "rawg.noResult": "No RAWG page found.", "rawg.openPage": "Open RAWG", "rawg.attribution": "Data and media provided by RAWG", "rawg.complete": "Complete with RAWG", "rawg.completed": "Details completed with RAWG.", "rawg.missingKey": "Add a RAWG key in the settings." , "rawg.refresh": "Refresh with RAWG" });
Object.assign(I18N.es, { "rawg.key": "Clave RAWG (opcional)", "rawg.keyHint": "Para capturas, tráileres e información de juegos que no son de Steam.", "rawg.search": "Buscar en RAWG", "rawg.searchTitle": "Vincular una ficha de RAWG", "rawg.link": "Vincular", "rawg.linked": "Ficha de RAWG vinculada.", "rawg.noResult": "No se encontró ninguna ficha de RAWG.", "rawg.openPage": "Abrir RAWG", "rawg.attribution": "Datos y medios proporcionados por RAWG", "rawg.complete": "Completar con RAWG", "rawg.completed": "Ficha completada con RAWG.", "rawg.missingKey": "Añade una clave RAWG en los ajustes." , "rawg.refresh": "Actualizar con RAWG" });
Object.assign(I18N.de, { "rawg.key": "RAWG-Schlüssel (optional)", "rawg.keyHint": "Für Screenshots, Trailer und Infos zu Nicht-Steam-Spielen.", "rawg.search": "Auf RAWG suchen", "rawg.searchTitle": "RAWG-Seite verknüpfen", "rawg.link": "Verknüpfen", "rawg.linked": "RAWG-Seite verknüpft.", "rawg.noResult": "Keine RAWG-Seite gefunden.", "rawg.openPage": "RAWG öffnen", "rawg.attribution": "Daten und Medien von RAWG", "rawg.complete": "Mit RAWG ergänzen", "rawg.completed": "Details mit RAWG ergänzt.", "rawg.missingKey": "Füge einen RAWG-Schlüssel in den Einstellungen hinzu." , "rawg.refresh": "Mit RAWG aktualisieren" });
Object.assign(I18N.pt, { "rawg.key": "Chave RAWG (opcional)", "rawg.keyHint": "Para capturas, trailers e informações de jogos que não são da Steam.", "rawg.search": "Procurar na RAWG", "rawg.searchTitle": "Associar uma ficha da RAWG", "rawg.link": "Associar", "rawg.linked": "Ficha da RAWG associada.", "rawg.noResult": "Nenhuma ficha da RAWG encontrada.", "rawg.openPage": "Abrir RAWG", "rawg.attribution": "Dados e media fornecidos pela RAWG", "rawg.complete": "Completar com RAWG", "rawg.completed": "Ficha completada com RAWG.", "rawg.missingKey": "Adiciona uma chave RAWG nas definições." , "rawg.refresh": "Atualizar com RAWG" });
Object.assign(I18N.ru, { "rawg.key": "Ключ RAWG (необязательно)", "rawg.keyHint": "Для скриншотов, трейлеров и информации об играх не из Steam.", "rawg.search": "Искать в RAWG", "rawg.searchTitle": "Связать страницу RAWG", "rawg.link": "Связать", "rawg.linked": "Страница RAWG связана.", "rawg.noResult": "Страница RAWG не найдена.", "rawg.openPage": "Открыть RAWG", "rawg.attribution": "Данные и медиа предоставлены RAWG", "rawg.complete": "Дополнить из RAWG", "rawg.completed": "Данные дополнены из RAWG.", "rawg.missingKey": "Добавьте ключ RAWG в настройках." , "rawg.refresh": "Обновить из RAWG" });

// 2.3.0 : installateurs .exe / .msi.
Object.assign(I18N.fr, { "installer.run": "Lancer l'installateur", "installer.title": "Installateur Windows", "installer.hint": "Lance un .exe ou .msi dans le préfixe du jeu, puis choisis l'exécutable installé.", "installer.file": "Fichier", "installer.confirm": "Lancer cet installateur ?", "installer.running": "Installation en cours…", "installer.cancel": "Annuler", "installer.done": "Installation terminée", "installer.failed": "L'installateur a échoué", "installer.openLog": "Ouvrir le journal", "installer.chooseExe": "Choisir l'exécutable installé", "installer.exeUpdated": "Exécutable du jeu mis à jour.", "installer.msiUnsupported": "Ce runtime Proton ne fournit pas msiexec.exe. Utilise un installateur .exe ou un préfixe déjà initialisé." });
Object.assign(I18N.en, { "installer.run": "Run installer", "installer.title": "Windows installer", "installer.hint": "Run a .exe or .msi in the game prefix, then pick the installed executable.", "installer.file": "File", "installer.confirm": "Run this installer?", "installer.running": "Installation in progress…", "installer.cancel": "Cancel", "installer.done": "Installation complete", "installer.failed": "The installer failed", "installer.openLog": "Open log", "installer.chooseExe": "Choose installed executable", "installer.exeUpdated": "Game executable updated.", "installer.msiUnsupported": "This Proton runtime does not provide msiexec.exe. Use a .exe installer or an initialized prefix." });
Object.assign(I18N.es, { "installer.run": "Ejecutar el instalador", "installer.title": "Instalador de Windows", "installer.hint": "Ejecuta un .exe o .msi en el prefijo del juego y luego elige el ejecutable instalado.", "installer.file": "Archivo", "installer.confirm": "¿Ejecutar este instalador?", "installer.running": "Instalación en curso…", "installer.cancel": "Cancelar", "installer.done": "Instalación completada", "installer.failed": "El instalador falló", "installer.openLog": "Abrir el registro", "installer.chooseExe": "Elegir el ejecutable instalado", "installer.exeUpdated": "Ejecutable del juego actualizado.", "installer.msiUnsupported": "Este runtime de Proton no incluye msiexec.exe. Usa un instalador .exe o un prefijo ya inicializado." });
Object.assign(I18N.de, { "installer.run": "Installationsprogramm starten", "installer.title": "Windows-Installationsprogramm", "installer.hint": "Starte eine .exe oder .msi im Spiel-Präfix und wähle danach die installierte ausführbare Datei.", "installer.file": "Datei", "installer.confirm": "Dieses Installationsprogramm starten?", "installer.running": "Installation läuft…", "installer.cancel": "Abbrechen", "installer.done": "Installation abgeschlossen", "installer.failed": "Das Installationsprogramm ist fehlgeschlagen", "installer.openLog": "Protokoll öffnen", "installer.chooseExe": "Installierte ausführbare Datei wählen", "installer.exeUpdated": "Spiel-Executable aktualisiert.", "installer.msiUnsupported": "Dieser Proton-Runtime enthält kein msiexec.exe. Verwende eine .exe oder ein bereits initialisiertes Präfix." });
Object.assign(I18N.pt, { "installer.run": "Executar o instalador", "installer.title": "Instalador do Windows", "installer.hint": "Executa um .exe ou .msi no prefixo do jogo e escolhe o executável instalado.", "installer.file": "Ficheiro", "installer.confirm": "Executar este instalador?", "installer.running": "Instalação em curso…", "installer.cancel": "Cancelar", "installer.done": "Instalação concluída", "installer.failed": "O instalador falhou", "installer.openLog": "Abrir o registo", "installer.chooseExe": "Escolher o executável instalado", "installer.exeUpdated": "Executável do jogo atualizado.", "installer.msiUnsupported": "Este runtime Proton não fornece msiexec.exe. Usa um instalador .exe ou um prefixo já inicializado." });
Object.assign(I18N.ru, { "installer.run": "Запустить установщик", "installer.title": "Установщик Windows", "installer.hint": "Запустите .exe или .msi в префиксе игры, затем выберите установленный исполняемый файл.", "installer.file": "Файл", "installer.confirm": "Запустить этот установщик?", "installer.running": "Установка…", "installer.cancel": "Отмена", "installer.done": "Установка завершена", "installer.failed": "Установщик завершился с ошибкой", "installer.openLog": "Открыть журнал", "installer.chooseExe": "Выбрать установленный файл", "installer.exeUpdated": "Исполняемый файл игры обновлён.", "installer.msiUnsupported": "Этот Proton не содержит msiexec.exe. Используйте .exe или уже инициализированный префикс." });

// 2.3.0 : profils de lancement.
Object.assign(I18N.fr, { "profile.title": "Profils de lancement", "profile.new": "Nouveau profil", "profile.edit": "Modifier", "profile.delete": "Supprimer", "profile.apply": "Appliquer un profil", "profile.name": "Nom du profil", "profile.empty": "Aucun profil enregistré.", "profile.saved": "Profil enregistré.", "profile.deleted": "Profil supprimé.", "profile.confirm": "Supprimer ce profil ?", "profile.applied": "Profil appliqué à {n} jeu(x).", "profile.none": "Crée d'abord un profil dans les paramètres.", "profile.neutralized": "{n} réglage(s) de lancement ignoré(s) : scripts, wrappers et variables dangereuses ne sont jamais importés." });
Object.assign(I18N.en, { "profile.title": "Launch profiles", "profile.new": "New profile", "profile.edit": "Edit", "profile.delete": "Delete", "profile.apply": "Apply a profile", "profile.name": "Profile name", "profile.empty": "No saved profiles.", "profile.saved": "Profile saved.", "profile.deleted": "Profile deleted.", "profile.confirm": "Delete this profile?", "profile.applied": "Profile applied to {n} game(s).", "profile.none": "Create a profile in settings first.", "profile.neutralized": "{n} launch setting(s) ignored: scripts, wrappers and dangerous variables are never imported." });
Object.assign(I18N.es, { "profile.title": "Perfiles de lanzamiento", "profile.new": "Nuevo perfil", "profile.edit": "Editar", "profile.delete": "Eliminar", "profile.apply": "Aplicar un perfil", "profile.name": "Nombre del perfil", "profile.empty": "No hay perfiles guardados.", "profile.saved": "Perfil guardado.", "profile.deleted": "Perfil eliminado.", "profile.confirm": "¿Eliminar este perfil?", "profile.applied": "Perfil aplicado a {n} juego(s).", "profile.none": "Crea primero un perfil en los ajustes.", "profile.neutralized": "{n} ajuste(s) de lanzamiento ignorado(s): los scripts, wrappers y variables peligrosas nunca se importan." });
Object.assign(I18N.de, { "profile.title": "Startprofile", "profile.new": "Neues Profil", "profile.edit": "Bearbeiten", "profile.delete": "Löschen", "profile.apply": "Profil anwenden", "profile.name": "Profilname", "profile.empty": "Keine gespeicherten Profile.", "profile.saved": "Profil gespeichert.", "profile.deleted": "Profil gelöscht.", "profile.confirm": "Dieses Profil löschen?", "profile.applied": "Profil auf {n} Spiel(e) angewendet.", "profile.none": "Erstelle zuerst ein Profil in den Einstellungen.", "profile.neutralized": "{n} Starteinstellung(en) ignoriert: Skripte, Wrapper und gefährliche Variablen werden nie importiert." });
Object.assign(I18N.pt, { "profile.title": "Perfis de arranque", "profile.new": "Novo perfil", "profile.edit": "Editar", "profile.delete": "Eliminar", "profile.apply": "Aplicar um perfil", "profile.name": "Nome do perfil", "profile.empty": "Nenhum perfil guardado.", "profile.saved": "Perfil guardado.", "profile.deleted": "Perfil eliminado.", "profile.confirm": "Eliminar este perfil?", "profile.applied": "Perfil aplicado a {n} jogo(s).", "profile.none": "Cria primeiro um perfil nas definições.", "profile.neutralized": "{n} configuração(ões) de lançamento ignorada(s): scripts, wrappers e variáveis perigosas nunca são importados." });
Object.assign(I18N.ru, { "profile.title": "Профили запуска", "profile.new": "Новый профиль", "profile.edit": "Изменить", "profile.delete": "Удалить", "profile.apply": "Применить профиль", "profile.name": "Название профиля", "profile.empty": "Нет сохранённых профилей.", "profile.saved": "Профиль сохранён.", "profile.deleted": "Профиль удалён.", "profile.confirm": "Удалить этот профиль?", "profile.applied": "Профиль применён к {n} играм.", "profile.none": "Сначала создайте профиль в настройках.", "profile.neutralized": "Пропущено настроек запуска: {n}. Скрипты, обёртки и опасные переменные никогда не импортируются." });

// 2.3.0 : entretien des préfixes et caches.
Object.assign(I18N.fr, { "igdb.search": "Chercher sur IGDB", "igdb.linked": "Fiche IGDB associée.", "igdb.clientId": "Client ID IGDB", "igdb.clientIdHint": "Identifiant d'application Twitch/IGDB.", "igdb.clientSecret": "Secret IGDB", "igdb.clientSecretHint": "Stocké localement, jamais affiché ni journalisé." });
Object.assign(I18N.en, { "igdb.search": "Search IGDB", "igdb.linked": "IGDB page linked.", "igdb.clientId": "IGDB client ID", "igdb.clientIdHint": "Twitch/IGDB application identifier.", "igdb.clientSecret": "IGDB secret", "igdb.clientSecretHint": "Stored locally, never displayed or logged." });
Object.assign(I18N.es, { "igdb.search": "Buscar en IGDB", "igdb.linked": "Ficha de IGDB vinculada.", "igdb.clientId": "Client ID de IGDB", "igdb.clientIdHint": "Identificador de la aplicación Twitch/IGDB.", "igdb.clientSecret": "Secreto de IGDB", "igdb.clientSecretHint": "Guardado localmente, nunca mostrado ni registrado." });
Object.assign(I18N.de, { "igdb.search": "Auf IGDB suchen", "igdb.linked": "IGDB-Seite verknüpft.", "igdb.clientId": "IGDB-Client-ID", "igdb.clientIdHint": "Twitch/IGDB-Anwendungskennung.", "igdb.clientSecret": "IGDB-Geheimnis", "igdb.clientSecretHint": "Lokal gespeichert, niemals angezeigt oder protokolliert." });
Object.assign(I18N.pt, { "igdb.search": "Procurar na IGDB", "igdb.linked": "Ficha da IGDB associada.", "igdb.clientId": "Client ID da IGDB", "igdb.clientIdHint": "Identificador da aplicação Twitch/IGDB.", "igdb.clientSecret": "Segredo da IGDB", "igdb.clientSecretHint": "Guardado localmente, nunca apresentado nem registado." });
Object.assign(I18N.ru, { "igdb.search": "Искать в IGDB", "igdb.linked": "Страница IGDB связана.", "igdb.clientId": "Client ID IGDB", "igdb.clientIdHint": "Идентификатор приложения Twitch/IGDB.", "igdb.clientSecret": "Секрет IGDB", "igdb.clientSecretHint": "Хранится локально и никогда не показывается в журналах." });

Object.assign(I18N.fr, { "maint.title": "Entretien", "maint.orphans": "Préfixes orphelins", "maint.noOrphans": "Aucun préfixe orphelin.", "maint.deletePrefix": "Supprimer", "maint.confirmPrefix": "Supprimer ce préfixe et tout son contenu ?", "maint.missing": "Jeux à vérifier", "maint.noMissing": "Aucun jeu problématique.", "maint.verify": "Vérifier", "maint.caches": "Caches de shaders", "maint.noCaches": "Aucun cache de shaders.", "maint.clearCache": "Vider", "maint.confirmCache": "Vider ce cache de shaders ?", "maint.cleared": "Cache vidé.", "maint.removed": "Préfixe supprimé.", "maint.duplicates": "Fiches en double", "maint.duplicatesHint": "Même exécutable ou même AppID Steam. La fusion garde une fiche, reprend installations et données, et ne supprime aucun fichier.", "maint.noDuplicates": "Aucune fiche en double détectée.", "maint.dupExe": "Même exécutable", "maint.dupSteam": "Même AppID Steam", "maint.merge": "Fusionner", "maint.merged": "Fiches fusionnées.", "maint.mergeConfirm": "Fusionner « {remove} » dans « {keep} » ? Les fichiers sur le disque ne sont pas modifiés.", "maint.keep": "Conserver", "maint.checkOk": "OK", "maint.checkWarning": "Attention", "maint.checkFail": "Échec", "maint.checkExe": "Exécutable", "maint.checkInstall": "Installation", "maint.checkPath": "Chemin", "maint.checkPrefix": "Préfixe", "maint.checkCache": "Cache" });
Object.assign(I18N.en, { "maint.title": "Maintenance", "maint.orphans": "Orphan prefixes", "maint.noOrphans": "No orphan prefixes.", "maint.deletePrefix": "Delete", "maint.confirmPrefix": "Delete this prefix and all its contents?", "maint.missing": "Games to check", "maint.noMissing": "No problematic games.", "maint.verify": "Check", "maint.caches": "Shader caches", "maint.noCaches": "No shader caches.", "maint.clearCache": "Clear", "maint.confirmCache": "Clear this shader cache?", "maint.cleared": "Cache cleared.", "maint.removed": "Prefix deleted.", "maint.duplicates": "Duplicate entries", "maint.duplicatesHint": "Same executable or same Steam AppID. Merging keeps one entry, takes over installations and data, and deletes no files.", "maint.noDuplicates": "No duplicate entries found.", "maint.dupExe": "Same executable", "maint.dupSteam": "Same Steam AppID", "maint.merge": "Merge", "maint.merged": "Entries merged.", "maint.mergeConfirm": "Merge \"{remove}\" into \"{keep}\"? Files on disk are not changed.", "maint.keep": "Keep", "maint.checkOk": "OK", "maint.checkWarning": "Warning", "maint.checkFail": "Fail", "maint.checkExe": "Executable", "maint.checkInstall": "Installation", "maint.checkPath": "Path", "maint.checkPrefix": "Prefix", "maint.checkCache": "Cache" });
Object.assign(I18N.es, { "maint.title": "Mantenimiento", "maint.orphans": "Prefijos huérfanos", "maint.noOrphans": "No hay prefijos huérfanos.", "maint.deletePrefix": "Eliminar", "maint.confirmPrefix": "¿Eliminar este prefijo y todo su contenido?", "maint.missing": "Juegos a comprobar", "maint.noMissing": "No hay juegos problemáticos.", "maint.verify": "Comprobar", "maint.caches": "Cachés de shaders", "maint.noCaches": "No hay cachés de shaders.", "maint.clearCache": "Vaciar", "maint.confirmCache": "¿Vaciar esta caché de shaders?", "maint.cleared": "Caché vaciada.", "maint.removed": "Prefijo eliminado.", "maint.duplicates": "Fichas duplicadas", "maint.duplicatesHint": "Mismo ejecutable o mismo AppID de Steam. La fusión conserva una ficha, recoge instalaciones y datos y no borra ningún archivo.", "maint.noDuplicates": "No se detectaron fichas duplicadas.", "maint.dupExe": "Mismo ejecutable", "maint.dupSteam": "Mismo AppID de Steam", "maint.merge": "Fusionar", "maint.merged": "Fichas fusionadas.", "maint.mergeConfirm": "¿Fusionar «{remove}» en «{keep}»? No se modifican los archivos del disco.", "maint.keep": "Conservar", "maint.checkOk": "OK", "maint.checkWarning": "Atención", "maint.checkFail": "Fallo", "maint.checkExe": "Ejecutable", "maint.checkInstall": "Instalación", "maint.checkPath": "Ruta", "maint.checkPrefix": "Prefijo", "maint.checkCache": "Caché" });
Object.assign(I18N.de, { "maint.title": "Wartung", "maint.orphans": "Verwaiste Präfixe", "maint.noOrphans": "Keine verwaisten Präfixe.", "maint.deletePrefix": "Löschen", "maint.confirmPrefix": "Dieses Präfix mit allen Inhalten löschen?", "maint.missing": "Zu prüfende Spiele", "maint.noMissing": "Keine problematischen Spiele.", "maint.verify": "Prüfen", "maint.caches": "Shader-Caches", "maint.noCaches": "Keine Shader-Caches.", "maint.clearCache": "Leeren", "maint.confirmCache": "Diesen Shader-Cache leeren?", "maint.cleared": "Cache geleert.", "maint.removed": "Präfix gelöscht.", "maint.duplicates": "Doppelte Einträge", "maint.duplicatesHint": "Gleiche ausführbare Datei oder gleiche Steam-AppID. Beim Zusammenführen bleibt ein Eintrag, Installationen und Daten werden übernommen, es werden keine Dateien gelöscht.", "maint.noDuplicates": "Keine doppelten Einträge gefunden.", "maint.dupExe": "Gleiche ausführbare Datei", "maint.dupSteam": "Gleiche Steam-AppID", "maint.merge": "Zusammenführen", "maint.merged": "Einträge zusammengeführt.", "maint.mergeConfirm": "„{remove}“ in „{keep}“ zusammenführen? Dateien auf der Festplatte werden nicht geändert.", "maint.keep": "Behalten", "maint.checkOk": "OK", "maint.checkWarning": "Achtung", "maint.checkFail": "Fehler", "maint.checkExe": "Executable", "maint.checkInstall": "Installation", "maint.checkPath": "Pfad", "maint.checkPrefix": "Präfix", "maint.checkCache": "Cache" });
Object.assign(I18N.pt, { "maint.title": "Manutenção", "maint.orphans": "Prefixos órfãos", "maint.noOrphans": "Nenhum prefixo órfão.", "maint.deletePrefix": "Eliminar", "maint.confirmPrefix": "Eliminar este prefixo e todo o seu conteúdo?", "maint.missing": "Jogos a verificar", "maint.noMissing": "Nenhum jogo problemático.", "maint.verify": "Verificar", "maint.caches": "Caches de shaders", "maint.noCaches": "Nenhum cache de shaders.", "maint.clearCache": "Limpar", "maint.confirmCache": "Limpar este cache de shaders?", "maint.cleared": "Cache limpo.", "maint.removed": "Prefixo eliminado.", "maint.duplicates": "Fichas duplicadas", "maint.duplicatesHint": "Mesmo executável ou mesmo AppID da Steam. A fusão mantém uma ficha, reúne instalações e dados e não apaga nenhum ficheiro.", "maint.noDuplicates": "Nenhuma ficha duplicada encontrada.", "maint.dupExe": "Mesmo executável", "maint.dupSteam": "Mesmo AppID da Steam", "maint.merge": "Fundir", "maint.merged": "Fichas fundidas.", "maint.mergeConfirm": "Fundir «{remove}» em «{keep}»? Os ficheiros no disco não são alterados.", "maint.keep": "Manter", "maint.checkOk": "OK", "maint.checkWarning": "Atenção", "maint.checkFail": "Falha", "maint.checkExe": "Executável", "maint.checkInstall": "Instalação", "maint.checkPath": "Caminho", "maint.checkPrefix": "Prefixo", "maint.checkCache": "Cache" });
Object.assign(I18N.ru, { "maint.title": "Обслуживание", "maint.orphans": "Осиротевшие префиксы", "maint.noOrphans": "Осиротевших префиксов нет.", "maint.deletePrefix": "Удалить", "maint.confirmPrefix": "Удалить этот префикс со всем содержимым?", "maint.missing": "Игры для проверки", "maint.noMissing": "Проблемных игр нет.", "maint.verify": "Проверить", "maint.caches": "Кэши шейдеров", "maint.noCaches": "Кэшей шейдеров нет.", "maint.clearCache": "Очистить", "maint.confirmCache": "Очистить этот кэш шейдеров?", "maint.cleared": "Кэш очищен.", "maint.removed": "Префикс удалён.", "maint.duplicates": "Дублирующиеся записи", "maint.duplicatesHint": "Одинаковый исполняемый файл или Steam AppID. При объединении остаётся одна запись, установки и данные переносятся, файлы не удаляются.", "maint.noDuplicates": "Дублирующихся записей не найдено.", "maint.dupExe": "Одинаковый исполняемый файл", "maint.dupSteam": "Одинаковый Steam AppID", "maint.merge": "Объединить", "maint.merged": "Записи объединены.", "maint.mergeConfirm": "Объединить «{remove}» с «{keep}»? Файлы на диске не изменяются.", "maint.keep": "Оставить", "maint.checkOk": "OK", "maint.checkWarning": "Внимание", "maint.checkFail": "Ошибка", "maint.checkExe": "Исполняемый файл", "maint.checkInstall": "Установка", "maint.checkPath": "Путь", "maint.checkPrefix": "Префикс", "maint.checkCache": "Кэш" });

// 2.3.0 : jeux récents dans le tray.
Object.assign(I18N.fr, { "tray.recent": "Jeux récents", "tray.noRecent": "Aucun jeu récent." });
Object.assign(I18N.en, { "tray.recent": "Recent games", "tray.noRecent": "No recent games." });
Object.assign(I18N.es, { "tray.recent": "Juegos recientes", "tray.noRecent": "No hay juegos recientes." });
Object.assign(I18N.de, { "tray.recent": "Zuletzt gespielt", "tray.noRecent": "Keine zuletzt gespielten Spiele." });
Object.assign(I18N.pt, { "tray.recent": "Jogos recentes", "tray.noRecent": "Nenhum jogo recente." });
Object.assign(I18N.ru, { "tray.recent": "Недавние игры", "tray.noRecent": "Недавних игр нет." });

// Accueil : sélection aléatoire de Mes jeux.
Object.assign(I18N.fr, { "x.discover": "À découvrir dans Mes jeux", "x.shuffle": "Mélanger" });
Object.assign(I18N.en, { "x.discover": "Discover in My games", "x.shuffle": "Shuffle" });
Object.assign(I18N.es, { "x.discover": "Descubrir en Mis juegos", "x.shuffle": "Mezclar" });
Object.assign(I18N.de, { "x.discover": "In Meine Spiele entdecken", "x.shuffle": "Mischen" });
Object.assign(I18N.pt, { "x.discover": "Descobrir em Meus jogos", "x.shuffle": "Baralhar" });
Object.assign(I18N.ru, { "x.discover": "Открыть в Моих играх", "x.shuffle": "Перемешать" });

Object.assign(I18N.fr, { "saves.pickFolder": "Choisir…", "saves.scanAll": "Analyser et sauvegarder", "saves.backupOnStart": "Analyser les sauvegardes au démarrage", "saves.backupOnStartHint": "Lance Ludusavi sur tous les jeux au démarrage et affiche la progression.", "saves.scanTitle": "Sauvegarde Ludusavi", "saves.scanDone": "Sauvegarde terminée", "saves.scanPreparing": "Préparation…", "saves.savedFiles": "fichiers sauvegardés", "saves.savedGames": "jeux", "saves.scanSummary": "{files} fichiers dans {games} jeux", "saves.scanEmpty": "Aucun jeu à analyser.", "onboarding.saves": "Dossier des sauvegardes", "onboarding.saveAuto": "Analyser les sauvegardes au démarrage" });
Object.assign(I18N.en, { "saves.pickFolder": "Choose…", "saves.scanAll": "Analyze and back up", "saves.backupOnStart": "Analyze saves at startup", "saves.backupOnStartHint": "Runs Ludusavi on every game at startup and shows progress.", "saves.scanTitle": "Ludusavi backup", "saves.scanDone": "Backup finished", "saves.scanPreparing": "Preparing…", "saves.savedFiles": "files backed up", "saves.savedGames": "games", "saves.scanSummary": "{files} files in {games} games", "saves.scanEmpty": "No game to analyze.", "onboarding.saves": "Save backup folder", "onboarding.saveAuto": "Analyze saves at startup" });
Object.assign(I18N.es, { "saves.pickFolder": "Elegir…", "saves.scanAll": "Analizar y guardar", "saves.backupOnStart": "Analizar partidas al iniciar", "saves.backupOnStartHint": "Ejecuta Ludusavi en todos los juegos al iniciar y muestra el progreso.", "saves.scanTitle": "Copia de Ludusavi", "saves.scanDone": "Copia terminada", "saves.scanPreparing": "Preparando…", "saves.savedFiles": "archivos guardados", "saves.savedGames": "juegos", "saves.scanSummary": "{files} archivos en {games} juegos", "saves.scanEmpty": "Ningún juego que analizar.", "onboarding.saves": "Carpeta de copias", "onboarding.saveAuto": "Analizar partidas al iniciar" });
Object.assign(I18N.de, { "saves.pickFolder": "Wählen…", "saves.scanAll": "Analysieren und sichern", "saves.backupOnStart": "Spielstände beim Start analysieren", "saves.backupOnStartHint": "Startet Ludusavi beim Start für alle Spiele und zeigt den Fortschritt.", "saves.scanTitle": "Ludusavi-Sicherung", "saves.scanDone": "Sicherung abgeschlossen", "saves.scanPreparing": "Vorbereitung…", "saves.savedFiles": "gesicherte Dateien", "saves.savedGames": "Spiele", "saves.scanSummary": "{files} Dateien in {games} Spielen", "saves.scanEmpty": "Kein Spiel zu analysieren.", "onboarding.saves": "Sicherungsordner", "onboarding.saveAuto": "Spielstände beim Start analysieren" });
Object.assign(I18N.pt, { "saves.pickFolder": "Escolher…", "saves.scanAll": "Analisar e guardar", "saves.backupOnStart": "Analisar saves ao iniciar", "saves.backupOnStartHint": "Executa o Ludusavi em todos os jogos ao iniciar e mostra o progresso.", "saves.scanTitle": "Backup Ludusavi", "saves.scanDone": "Backup concluído", "saves.scanPreparing": "A preparar…", "saves.savedFiles": "ficheiros guardados", "saves.savedGames": "jogos", "saves.scanSummary": "{files} ficheiros em {games} jogos", "saves.scanEmpty": "Nenhum jogo para analisar.", "onboarding.saves": "Pasta de backups", "onboarding.saveAuto": "Analisar saves ao iniciar" });
Object.assign(I18N.ru, { "saves.pickFolder": "Выбрать…", "saves.scanAll": "Анализировать и сохранить", "saves.backupOnStart": "Анализировать сохранения при запуске", "saves.backupOnStartHint": "Запускает Ludusavi для всех игр при старте и показывает прогресс.", "saves.scanTitle": "Резервное копирование Ludusavi", "saves.scanDone": "Копирование завершено", "saves.scanPreparing": "Подготовка…", "saves.savedFiles": "файлов сохранено", "saves.savedGames": "игр", "saves.scanSummary": "{files} файлов в {games} играх", "saves.scanEmpty": "Нет игр для анализа.", "onboarding.saves": "Папка резервных копий", "onboarding.saveAuto": "Анализировать сохранения при запуске" });

// Chaînes dynamiques passées à L() ou construites avec des compteurs.
Object.assign(I18N.fr, { "mods.installedCount": "{count} mod(s) installé(s).", "st.ports": "{n} portage(s) sur {total}", "st.recoHint": "D'après {source} · aucune donnée de navigation n'est envoyée à Steam" });
Object.assign(I18N.en, { "mods.installedCount": "{count} mod(s) installed.", "st.ports": "{n} port(s) of {total}", "st.recoHint": "Based on {source} · no browsing data is sent to Steam" });
Object.assign(I18N.es, { "mods.installedCount": "{count} mod(s) instalado(s).", "st.ports": "{n} port(s) de {total}", "st.recoHint": "Según {source} · no se envían datos de navegación a Steam" });
Object.assign(I18N.de, { "mods.installedCount": "{count} Mod(s) installiert.", "st.ports": "{n} Port(s) von {total}", "st.recoHint": "Basierend auf {source} · es werden keine Browserdaten an Steam gesendet" });
Object.assign(I18N.pt, { "mods.installedCount": "{count} mod(s) instalado(s).", "st.ports": "{n} port(s) de {total}", "st.recoHint": "Com base em {source} · nenhum dado de navegação é enviado à Steam" });
Object.assign(I18N.ru, { "mods.installedCount": "Установлено модов: {count}.", "st.ports": "{n} порт(ов) из {total}", "st.recoHint": "На основе {source} · данные просмотра не отправляются в Steam" });

// Confirmation de sortie.
Object.assign(I18N.fr, { "quit.title": "Quitter Quark ?", "quit.body": "{sessions} partie(s) et {installers} installation(s) sont en cours. Quitter les arrêtera.", "quit.confirm": "Quitter quand même" });
Object.assign(I18N.en, { "quit.title": "Quit Quark?", "quit.body": "{sessions} game(s) and {installers} installation(s) are running. Quitting will stop them.", "quit.confirm": "Quit anyway" });
Object.assign(I18N.es, { "quit.title": "¿Salir de Quark?", "quit.body": "{sessions} partida(s) y {installers} instalación(es) están en curso. Salir las detendrá.", "quit.confirm": "Salir de todos modos" });
Object.assign(I18N.de, { "quit.title": "Quark beenden?", "quit.body": "{sessions} Spiel(e) und {installers} Installation(en) laufen. Beim Beenden werden sie gestoppt.", "quit.confirm": "Trotzdem beenden" });
Object.assign(I18N.pt, { "quit.title": "Sair do Quark?", "quit.body": "{sessions} jogo(s) e {installers} instalação(ões) estão em curso. Sair irá pará-los.", "quit.confirm": "Sair mesmo assim" });
Object.assign(I18N.ru, { "quit.title": "Выйти из Quark?", "quit.body": "Запущено игр: {sessions}, установок: {installers}. При выходе они будут остановлены.", "quit.confirm": "Всё равно выйти" });
Object.assign(I18N.fr, { "secret.configured": "Configurée" });
Object.assign(I18N.en, { "secret.configured": "Configured" });
Object.assign(I18N.es, { "secret.configured": "Configurada" });
Object.assign(I18N.de, { "secret.configured": "Konfiguriert" });
Object.assign(I18N.pt, { "secret.configured": "Configurada" });
Object.assign(I18N.ru, { "secret.configured": "Настроено" });

// 2.4.2 : mise à jour, barre HowLongToBeat et grille.
Object.assign(I18N.fr, {
  "hltb.you": "Ton temps de jeu", "hltb.current": "Ton temps de jeu : {hours}",
  "update.current": "Version actuelle", "update.latest": "Dernière version", "update.changelog": "Résumé des changements", "update.upToDate": "Quark est à jour.",
});
Object.assign(I18N.en, {
  "hltb.you": "Your playtime", "hltb.current": "Your playtime: {hours}",
  "update.current": "Current version", "update.latest": "Latest version", "update.changelog": "Change summary", "update.upToDate": "Quark is up to date.",
});
Object.assign(I18N.es, {
  "hltb.you": "Tu tiempo de juego", "hltb.current": "Tu tiempo de juego: {hours}",
  "update.current": "Versión actual", "update.latest": "Última versión", "update.changelog": "Resumen de cambios", "update.upToDate": "Quark está actualizado.",
});
Object.assign(I18N.de, {
  "hltb.you": "Deine Spielzeit", "hltb.current": "Deine Spielzeit: {hours}",
  "update.current": "Aktuelle Version", "update.latest": "Neueste Version", "update.changelog": "Änderungsübersicht", "update.upToDate": "Quark ist aktuell.",
});
Object.assign(I18N.pt, {
  "hltb.you": "O teu tempo de jogo", "hltb.current": "O teu tempo de jogo: {hours}",
  "update.current": "Versão atual", "update.latest": "Versão mais recente", "update.changelog": "Resumo das alterações", "update.upToDate": "O Quark está atualizado.",
});
Object.assign(I18N.ru, {
  "hltb.you": "Ваше время игры", "hltb.current": "Ваше время игры: {hours}",
  "update.current": "Текущая версия", "update.latest": "Последняя версия", "update.changelog": "Сводка изменений", "update.upToDate": "Quark обновлён.",
});

Object.assign(I18N.fr, { "x.logoResize": "Redimensionner le logo", "x.logoResizeHint": "Ajuste la taille du logo dans la fiche du jeu." });
Object.assign(I18N.en, { "x.logoResize": "Resize logo", "x.logoResizeHint": "Adjust the logo size in the game page." });
Object.assign(I18N.es, { "x.logoResize": "Redimensionar el logotipo", "x.logoResizeHint": "Ajusta el tamaño del logotipo en la ficha del juego." });
Object.assign(I18N.de, { "x.logoResize": "Logo skalieren", "x.logoResizeHint": "Passe die Logogröße auf der Spielseite an." });
Object.assign(I18N.pt, { "x.logoResize": "Redimensionar logotipo", "x.logoResizeHint": "Ajusta o tamanho do logotipo na ficha do jogo." });
Object.assign(I18N.ru, { "x.logoResize": "Изменить размер логотипа", "x.logoResizeHint": "Настройте размер логотипа на странице игры." });

Object.assign(I18N.fr, { "saves.root": "Dossier des sauvegardes", "saves.rootHint": "Vide = sauvegardes Ludusavi désactivées", "saves.disabled": "Sauvegardes Ludusavi désactivées", "saves.clear": "Effacer", "saves.ludusaviDetected": "Ludusavi détecté", "saves.ludusaviMissing": "Ludusavi absent : installe-le pour activer les sauvegardes.", "saves.firstRun": "Activer les sauvegardes ?", "saves.firstRunHint": "Choisis un dossier central pour les sauvegardes Ludusavi. Tu pourras le changer plus tard.", "saves.skip": "Plus tard", "saves.chooseRoot": "Choisir un dossier", "saves.lastOperation": "Les sauvegardes sont gérées automatiquement au lancement et à la fermeture du jeu." });
Object.assign(I18N.en, { "saves.root": "Save folder", "saves.rootHint": "Empty = Ludusavi saves disabled", "saves.disabled": "Ludusavi saves disabled", "saves.clear": "Clear", "saves.ludusaviDetected": "Ludusavi detected", "saves.ludusaviMissing": "Ludusavi missing: install it to enable saves.", "saves.firstRun": "Enable saves?", "saves.firstRunHint": "Choose a central folder for Ludusavi saves. You can change it later.", "saves.skip": "Later", "saves.chooseRoot": "Choose a folder", "saves.lastOperation": "Saves are handled automatically when the game starts and exits." });
Object.assign(I18N.es, { "saves.root": "Carpeta de partidas", "saves.rootHint": "Vacía = partidas de Ludusavi desactivadas", "saves.disabled": "Partidas de Ludusavi desactivadas", "saves.clear": "Borrar", "saves.ludusaviDetected": "Ludusavi detectado", "saves.ludusaviMissing": "Falta Ludusavi: instálalo para activar las partidas.", "saves.firstRun": "¿Activar las partidas?", "saves.firstRunHint": "Elige una carpeta central para las partidas de Ludusavi. Podrás cambiarla más tarde.", "saves.skip": "Más tarde", "saves.chooseRoot": "Elegir una carpeta", "saves.lastOperation": "Las partidas se gestionan automáticamente al iniciar y cerrar el juego." });
Object.assign(I18N.de, { "saves.root": "Spielstand-Ordner", "saves.rootHint": "Leer = Ludusavi-Sicherungen deaktiviert", "saves.disabled": "Ludusavi-Sicherungen deaktiviert", "saves.clear": "Löschen", "saves.ludusaviDetected": "Ludusavi erkannt", "saves.ludusaviMissing": "Ludusavi fehlt: installiere es, um Sicherungen zu aktivieren.", "saves.firstRun": "Sicherungen aktivieren?", "saves.firstRunHint": "Wähle einen zentralen Ordner für Ludusavi-Sicherungen. Du kannst ihn später ändern.", "saves.skip": "Später", "saves.chooseRoot": "Ordner wählen", "saves.lastOperation": "Sicherungen werden beim Start und Beenden des Spiels automatisch verwaltet." });
Object.assign(I18N.pt, { "saves.root": "Pasta de saves", "saves.rootHint": "Vazia = saves do Ludusavi desativados", "saves.disabled": "Saves do Ludusavi desativados", "saves.clear": "Limpar", "saves.ludusaviDetected": "Ludusavi detetado", "saves.ludusaviMissing": "Ludusavi ausente: instala-o para ativar os saves.", "saves.firstRun": "Ativar os saves?", "saves.firstRunHint": "Escolhe uma pasta central para os saves do Ludusavi. Podes alterá-la mais tarde.", "saves.skip": "Mais tarde", "saves.chooseRoot": "Escolher uma pasta", "saves.lastOperation": "Os saves são geridos automaticamente ao iniciar e fechar o jogo." });
Object.assign(I18N.ru, { "saves.root": "Папка сохранений", "saves.rootHint": "Пусто = сохранения Ludusavi отключены", "saves.disabled": "Сохранения Ludusavi отключены", "saves.clear": "Очистить", "saves.ludusaviDetected": "Ludusavi обнаружен", "saves.ludusaviMissing": "Ludusavi не найден: установите его, чтобы включить сохранения.", "saves.firstRun": "Включить сохранения?", "saves.firstRunHint": "Выберите центральную папку для сохранений Ludusavi. Позже её можно изменить.", "saves.skip": "Позже", "saves.chooseRoot": "Выбрать папку", "saves.lastOperation": "Сохранения обрабатываются автоматически при запуске и закрытии игры." });

Object.assign(I18N.fr, { "ext.themes": "{n} thème(s)" });
Object.assign(I18N.en, { "ext.themes": "{n} theme(s)" });
Object.assign(I18N.es, { "ext.themes": "{n} tema(s)" });
Object.assign(I18N.de, { "ext.themes": "{n} Theme(s)" });
Object.assign(I18N.pt, { "ext.themes": "{n} tema(s)" });
Object.assign(I18N.ru, { "ext.themes": "{n} тем" });

Object.assign(I18N.fr, { "theme.extension": "Extension" });
Object.assign(I18N.en, { "theme.extension": "Extension" });
Object.assign(I18N.es, { "theme.extension": "Extensión" });
Object.assign(I18N.de, { "theme.extension": "Erweiterung" });
Object.assign(I18N.pt, { "theme.extension": "Extensão" });
Object.assign(I18N.ru, { "theme.extension": "Расширение" });

Object.assign(I18N.fr, {
  "installer.addOption": "Installer avec Wine", "installer.addHint": "Lance un installateur Windows (.exe ou .msi) avant d'ajouter le jeu.", "installer.filePlaceholder": "Chemin de l'installateur .exe ou .msi", "installer.fileRequired": "Choisis un installateur.",
  "mods.search": "Rechercher dans cette source…", "mods.count": "{n} mod(s)", "mods.page": "Page {page} / {pages}", "mods.previous": "Précédent", "mods.next": "Suivant", "mods.noMatch": "Aucun mod ne correspond à cette recherche.", "mods.empty": "Aucun mod trouvé pour ce jeu. Vérifie les sources dans les réglages du jeu.", "mods.nexusMissing": "Ajoute une clé API Nexus pour afficher les mods Nexus.", "mods.nexusConfigure": "Configurer Nexus", "mods.nexusHint": "Colle ta clé API personnelle Nexus Mods. Elle reste dans la configuration locale de Quark.", "mods.nexusKey": "Clé API Nexus Mods", "mods.nexusOpen": "Obtenir une clé", "mods.nexusSaved": "Clé Nexus enregistrée.", "mods.nexusRequired": "Colle une clé API Nexus.",
  "pv.installName": "Jeu", "pv.installFolder": "Dossier", "pv.installSize": "Taille", "pv.installSizeUnknown": "Inconnue", "pv.installInfoUnavailable": "Taille indisponible : l'installation peut continuer.",
});
Object.assign(I18N.en, {
  "installer.addOption": "Install with Wine", "installer.addHint": "Run a Windows installer (.exe or .msi) before adding the game.", "installer.filePlaceholder": "Path to the .exe or .msi installer", "installer.fileRequired": "Choose an installer.",
  "mods.search": "Search this source…", "mods.count": "{n} mod(s)", "mods.page": "Page {page} / {pages}", "mods.previous": "Previous", "mods.next": "Next", "mods.noMatch": "No mod matches this search.", "mods.empty": "No mods found for this game. Check the sources in the game settings.", "mods.nexusMissing": "Add a Nexus API key to show Nexus mods.", "mods.nexusConfigure": "Set up Nexus", "mods.nexusHint": "Paste your personal Nexus Mods API key. It stays in Quark's local configuration.", "mods.nexusKey": "Nexus Mods API key", "mods.nexusOpen": "Get a key", "mods.nexusSaved": "Nexus key saved.", "mods.nexusRequired": "Paste a Nexus API key.",
  "pv.installName": "Game", "pv.installFolder": "Folder", "pv.installSize": "Size", "pv.installSizeUnknown": "Unknown", "pv.installInfoUnavailable": "Size unavailable: installation can still continue.",
});
Object.assign(I18N.es, {
  "installer.addOption": "Instalar con Wine", "installer.addHint": "Ejecuta un instalador de Windows (.exe o .msi) antes de añadir el juego.", "installer.filePlaceholder": "Ruta del instalador .exe o .msi", "installer.fileRequired": "Elige un instalador.",
  "mods.search": "Buscar en esta fuente…", "mods.count": "{n} mod(s)", "mods.page": "Página {page} / {pages}", "mods.previous": "Anterior", "mods.next": "Siguiente", "mods.noMatch": "Ningún mod coincide con esta búsqueda.", "mods.empty": "No se encontraron mods para este juego. Revisa las fuentes en los ajustes del juego.", "mods.nexusMissing": "Añade una clave API de Nexus para mostrar los mods de Nexus.", "mods.nexusConfigure": "Configurar Nexus", "mods.nexusHint": "Pega tu clave API personal de Nexus Mods. Se guarda en la configuración local de Quark.", "mods.nexusKey": "Clave API de Nexus Mods", "mods.nexusOpen": "Obtener una clave", "mods.nexusSaved": "Clave de Nexus guardada.", "mods.nexusRequired": "Pega una clave API de Nexus.",
  "pv.installName": "Juego", "pv.installFolder": "Carpeta", "pv.installSize": "Tamaño", "pv.installSizeUnknown": "Desconocido", "pv.installInfoUnavailable": "Tamaño no disponible: la instalación puede continuar.",
});
Object.assign(I18N.de, {
  "installer.addOption": "Mit Wine installieren", "installer.addHint": "Führe einen Windows-Installer (.exe oder .msi) aus, bevor du das Spiel hinzufügst.", "installer.filePlaceholder": "Pfad zum .exe- oder .msi-Installer", "installer.fileRequired": "Wähle einen Installer.",
  "mods.search": "Diese Quelle durchsuchen…", "mods.count": "{n} Mod(s)", "mods.page": "Seite {page} / {pages}", "mods.previous": "Zurück", "mods.next": "Weiter", "mods.noMatch": "Kein Mod passt zu dieser Suche.", "mods.empty": "Keine Mods für dieses Spiel gefunden. Prüfe die Quellen in den Spieleinstellungen.", "mods.nexusMissing": "Füge einen Nexus-API-Schlüssel hinzu, um Nexus-Mods anzuzeigen.", "mods.nexusConfigure": "Nexus einrichten", "mods.nexusHint": "Füge deinen persönlichen Nexus-Mods-API-Schlüssel ein. Er bleibt in Quarks lokaler Konfiguration.", "mods.nexusKey": "Nexus-Mods-API-Schlüssel", "mods.nexusOpen": "Schlüssel erhalten", "mods.nexusSaved": "Nexus-Schlüssel gespeichert.", "mods.nexusRequired": "Füge einen Nexus-API-Schlüssel ein.",
  "pv.installName": "Spiel", "pv.installFolder": "Ordner", "pv.installSize": "Größe", "pv.installSizeUnknown": "Unbekannt", "pv.installInfoUnavailable": "Größe nicht verfügbar: Die Installation kann fortgesetzt werden.",
});
Object.assign(I18N.pt, {
  "installer.addOption": "Instalar com Wine", "installer.addHint": "Executa um instalador do Windows (.exe ou .msi) antes de adicionar o jogo.", "installer.filePlaceholder": "Caminho do instalador .exe ou .msi", "installer.fileRequired": "Escolhe um instalador.",
  "mods.search": "Pesquisar nesta fonte…", "mods.count": "{n} mod(s)", "mods.page": "Página {page} / {pages}", "mods.previous": "Anterior", "mods.next": "Seguinte", "mods.noMatch": "Nenhum mod corresponde a esta pesquisa.", "mods.empty": "Nenhum mod encontrado para este jogo. Verifica as fontes nas definições do jogo.", "mods.nexusMissing": "Adiciona uma chave API da Nexus para mostrar os mods da Nexus.", "mods.nexusConfigure": "Configurar Nexus", "mods.nexusHint": "Cola a tua chave API pessoal da Nexus Mods. Fica na configuração local do Quark.", "mods.nexusKey": "Chave API da Nexus Mods", "mods.nexusOpen": "Obter uma chave", "mods.nexusSaved": "Chave Nexus guardada.", "mods.nexusRequired": "Cola uma chave API da Nexus.",
  "pv.installName": "Jogo", "pv.installFolder": "Pasta", "pv.installSize": "Tamanho", "pv.installSizeUnknown": "Desconhecido", "pv.installInfoUnavailable": "Tamanho indisponível: a instalação pode continuar.",
});
Object.assign(I18N.ru, {
  "installer.addOption": "Установить через Wine", "installer.addHint": "Запустите установщик Windows (.exe или .msi) перед добавлением игры.", "installer.filePlaceholder": "Путь к установщику .exe или .msi", "installer.fileRequired": "Выберите установщик.",
  "mods.search": "Поиск в этом источнике…", "mods.count": "{n} мод(ов)", "mods.page": "Страница {page} / {pages}", "mods.previous": "Назад", "mods.next": "Вперёд", "mods.noMatch": "Ни один мод не соответствует запросу.", "mods.empty": "Для этой игры моды не найдены. Проверьте источники в настройках игры.", "mods.nexusMissing": "Добавьте ключ API Nexus, чтобы показывать моды Nexus.", "mods.nexusConfigure": "Настроить Nexus", "mods.nexusHint": "Вставьте личный ключ API Nexus Mods. Он хранится в локальной конфигурации Quark.", "mods.nexusKey": "Ключ API Nexus Mods", "mods.nexusOpen": "Получить ключ", "mods.nexusSaved": "Ключ Nexus сохранён.", "mods.nexusRequired": "Вставьте ключ API Nexus.",
  "pv.installName": "Игра", "pv.installFolder": "Папка", "pv.installSize": "Размер", "pv.installSizeUnknown": "Неизвестно", "pv.installInfoUnavailable": "Размер недоступен: установка может продолжиться.",
});

Object.assign(I18N.fr, {
  "mods.openPage": "Ouvrir la page du mod",
  "mods.nexusManual": "Nexus : la page du mod s'ouvre pour un téléchargement manuel.",
});
Object.assign(I18N.en, {
  "mods.openPage": "Open mod page",
  "mods.nexusManual": "Nexus: the mod page opens for a manual download.",
});
Object.assign(I18N.es, {
  "mods.openPage": "Abrir la página del mod",
  "mods.nexusManual": "Nexus: la página del mod se abre para una descarga manual.",
});
Object.assign(I18N.de, {
  "mods.openPage": "Mod-Seite öffnen",
  "mods.nexusManual": "Nexus: Die Mod-Seite wird für einen manuellen Download geöffnet.",
});
Object.assign(I18N.pt, {
  "mods.openPage": "Abrir a página do mod",
  "mods.nexusManual": "Nexus: a página do mod abre para uma transferência manual.",
});
Object.assign(I18N.ru, {
  "mods.openPage": "Открыть страницу мода",
  "mods.nexusManual": "Nexus: страница мода откроется для ручной загрузки.",
});

Object.assign(I18N.fr, { "pv.estimating": "Estimation de la taille…", "pv.sizeUnavailable": "Taille indisponible" });
Object.assign(I18N.en, { "pv.estimating": "Estimating size…", "pv.sizeUnavailable": "Size unavailable" });
Object.assign(I18N.es, { "pv.estimating": "Estimando el tamaño…", "pv.sizeUnavailable": "Tamaño no disponible" });
Object.assign(I18N.de, { "pv.estimating": "Größe wird geschätzt…", "pv.sizeUnavailable": "Größe nicht verfügbar" });
Object.assign(I18N.pt, { "pv.estimating": "A estimar o tamanho…", "pv.sizeUnavailable": "Tamanho indisponível" });
Object.assign(I18N.ru, { "pv.estimating": "Оценка размера…", "pv.sizeUnavailable": "Размер недоступен" });

Object.assign(I18N.fr, {
  "proton.title": "Gestionnaire Proton",
  "proton.hint": "Installe les builds Proton proposés aux jeux. Seuls les builds installés ici apparaissent dans les réglages.",
  "proton.installed": "Installé",
  "proton.notInstalled": "Non installé",
  "proton.install": "Installer",
  "proton.update": "Mettre à jour",
  "proton.remove": "Supprimer",
  "proton.removeConfirm": "Supprimer ce build Proton ? Les préfixes des jeux sont conservés.",
  "proton.installing": "Installation du build Proton…",
  "proton.done": "Build Proton installé.",
  "proton.removed": "Build Proton supprimé.",
  "proton.autoUpdated": "Mise à jour Proton : {names}.",
  "proton.autoUpdateFailed": "Mise à jour Proton impossible : {names}.",
});
Object.assign(I18N.en, {
  "proton.title": "Proton manager",
  "proton.hint": "Installs the Proton builds offered to games. Only builds installed here appear in settings.",
  "proton.installed": "Installed",
  "proton.notInstalled": "Not installed",
  "proton.install": "Install",
  "proton.update": "Update",
  "proton.remove": "Remove",
  "proton.removeConfirm": "Remove this Proton build? Game prefixes are kept.",
  "proton.installing": "Installing the Proton build…",
  "proton.done": "Proton build installed.",
  "proton.removed": "Proton build removed.",
  "proton.autoUpdated": "Proton updated: {names}.",
  "proton.autoUpdateFailed": "Proton update failed: {names}.",
});
Object.assign(I18N.es, {
  "proton.title": "Gestor Proton",
  "proton.hint": "Instala las builds Proton ofrecidas a los juegos. Solo las builds instaladas aquí aparecen en los ajustes.",
  "proton.installed": "Instalado",
  "proton.notInstalled": "No instalado",
  "proton.install": "Instalar",
  "proton.update": "Actualizar",
  "proton.remove": "Eliminar",
  "proton.removeConfirm": "¿Eliminar esta build Proton? Los prefijos de los juegos se conservan.",
  "proton.installing": "Instalando la build Proton…",
  "proton.done": "Build Proton instalada.",
  "proton.removed": "Build Proton eliminada.",
  "proton.autoUpdated": "Proton actualizado: {names}.",
  "proton.autoUpdateFailed": "No se pudo actualizar Proton: {names}.",
});
Object.assign(I18N.de, {
  "proton.title": "Proton-Verwaltung",
  "proton.hint": "Installiert die Proton-Builds, die den Spielen angeboten werden. Nur hier installierte Builds erscheinen in den Einstellungen.",
  "proton.installed": "Installiert",
  "proton.notInstalled": "Nicht installiert",
  "proton.install": "Installieren",
  "proton.update": "Aktualisieren",
  "proton.remove": "Entfernen",
  "proton.removeConfirm": "Diesen Proton-Build entfernen? Die Spielpräfixe bleiben erhalten.",
  "proton.installing": "Proton-Build wird installiert…",
  "proton.done": "Proton-Build installiert.",
  "proton.removed": "Proton-Build entfernt.",
  "proton.autoUpdated": "Proton aktualisiert: {names}.",
  "proton.autoUpdateFailed": "Proton-Aktualisierung fehlgeschlagen: {names}.",
});
Object.assign(I18N.pt, {
  "proton.title": "Gerenciador Proton",
  "proton.hint": "Instala as builds Proton oferecidas aos jogos. Apenas as builds instaladas aqui aparecem nos ajustes.",
  "proton.installed": "Instalado",
  "proton.notInstalled": "Não instalado",
  "proton.install": "Instalar",
  "proton.update": "Atualizar",
  "proton.remove": "Remover",
  "proton.removeConfirm": "Remover esta build Proton? Os prefixos dos jogos são mantidos.",
  "proton.installing": "Instalando a build Proton…",
  "proton.done": "Build Proton instalada.",
  "proton.removed": "Build Proton removida.",
  "proton.autoUpdated": "Proton atualizado: {names}.",
  "proton.autoUpdateFailed": "Falha ao atualizar o Proton: {names}.",
});

Object.assign(I18N.fr, {
  "proton.broken": "Installation incomplète",
  "proton.repair": "Réparer",
  "proton.repairing": "Réparation du build Proton…",
  "proton.repaired": "{n} lien(s) Proton réparé(s).",
  "proton.repairNone": "Aucun lien à réparer.",
  "proton.repairIncomplete": "Réparation incomplète : clique sur Mettre à jour pour retélécharger le build.",
  "proton.needsUpdate": "Mise à jour requise : les liens du préfixe ne sont pas tous restaurés.",
  "proton.repairPartial": "Liens connus réparés. Clique sur Mettre à jour pour restaurer tous les liens.",
});
Object.assign(I18N.en, {
  "proton.broken": "Incomplete installation",
  "proton.repair": "Repair",
  "proton.repairing": "Repairing the Proton build…",
  "proton.repaired": "{n} Proton link(s) repaired.",
  "proton.repairNone": "No link to repair.",
  "proton.repairIncomplete": "Repair incomplete: click Update to download the build again.",
  "proton.needsUpdate": "Update required: not all prefix links are restored.",
  "proton.repairPartial": "Known links repaired. Click Update to restore every link.",
});
Object.assign(I18N.es, {
  "proton.broken": "Instalación incompleta",
  "proton.repair": "Reparar",
  "proton.repairing": "Reparando la build Proton…",
  "proton.repaired": "{n} enlace(s) de Proton reparado(s).",
  "proton.repairNone": "No hay enlaces que reparar.",
  "proton.repairIncomplete": "Reparación incompleta: pulsa Actualizar para volver a descargar la build.",
  "proton.needsUpdate": "Actualización necesaria: no se han restaurado todos los enlaces del prefijo.",
  "proton.repairPartial": "Enlaces conocidos reparados. Pulsa Actualizar para restaurar todos los enlaces.",
});
Object.assign(I18N.de, {
  "proton.broken": "Unvollständige Installation",
  "proton.repair": "Reparieren",
  "proton.repairing": "Proton-Build wird repariert…",
  "proton.repaired": "{n} Proton-Link(s) repariert.",
  "proton.repairNone": "Kein Link zu reparieren.",
  "proton.repairIncomplete": "Reparatur unvollständig: Klicke auf Aktualisieren, um den Build erneut herunterzuladen.",
  "proton.needsUpdate": "Aktualisierung erforderlich: Nicht alle Präfix-Links sind wiederhergestellt.",
  "proton.repairPartial": "Bekannte Links repariert. Klicke auf Aktualisieren, um alle Links wiederherzustellen.",
});
Object.assign(I18N.pt, {
  "proton.broken": "Instalação incompleta",
  "proton.repair": "Reparar",
  "proton.repairing": "A reparar a build Proton…",
  "proton.repaired": "{n} ligação(ões) do Proton reparada(s).",
  "proton.repairNone": "Nenhuma ligação para reparar.",
  "proton.repairIncomplete": "Reparação incompleta: clica em Atualizar para transferir a build novamente.",
  "proton.needsUpdate": "Atualização necessária: nem todos os links do prefixo foram restaurados.",
  "proton.repairPartial": "Links conhecidos reparados. Clica em Atualizar para restaurar todos os links.",
});
Object.assign(I18N.ru, {
  "proton.broken": "Неполная установка",
  "proton.repair": "Исправить",
  "proton.repairing": "Исправление сборки Proton…",
  "proton.repaired": "Исправлено ссылок Proton: {n}.",
  "proton.repairNone": "Нет ссылок для исправления.",
  "proton.repairIncomplete": "Исправление неполное: нажмите «Обновить», чтобы загрузить сборку заново.",
  "proton.needsUpdate": "Требуется обновление: восстановлены не все ссылки префикса.",
  "proton.repairPartial": "Известные ссылки восстановлены. Нажмите «Обновить», чтобы восстановить все ссылки.",
});

// 2.6.0 : restauration guidée, mods complets, Quark Wrapped et Winetricks.
Object.assign(I18N.fr, {
  "saves.restoreTitle": "Restaurer une sauvegarde", "saves.restoreHint": "Choisis un jeu, puis une sauvegarde. L'aperçu ne modifie rien.", "saves.load": "Afficher les sauvegardes", "saves.noBackups": "Aucune sauvegarde trouvée pour ce jeu.", "saves.preview": "Prévisualiser", "saves.restore": "Restaurer", "saves.restoreConfirm": "Restaurer cette sauvegarde ? Les fichiers actuels du jeu seront remplacés.", "saves.restored": "Sauvegarde restaurée.", "saves.previewTitle": "Fichiers concernés", "saves.previewEmpty": "Rien à afficher.",
  "mods.installedTitle": "Mods installés", "mods.installedHint": "Active, désactive ou retire un mod sans quitter le jeu.", "mods.noInstalled": "Aucun mod installé par Quark pour ce jeu.", "mods.enable": "Activer", "mods.disable": "Désactiver", "mods.enabled": "Actif", "mods.disabled": "Désactivé", "mods.uninstall": "Désinstaller", "mods.uninstallConfirm": "Désinstaller ce mod et retirer ses fichiers ?", "mods.conflict": "Conflit", "mods.conflictHint": "Ces fichiers sont fournis par plusieurs mods : le dernier installé gagne.", "mods.installedTag": "Installé", "mods.uninstalled": "Mod désinstallé.", "mods.uninstallModifiedConfirm": "{n} fichier(s) de ce mod ont été modifiés ou sont ambigus. Quark va désinstaller le mod mais conserver ces fichiers et une copie de récupération. Continuer ?", "mods.uninstalledPreserved": "Mod désinstallé. Les fichiers modifiés ont été conservés.",
  "wrapped.open": "Ouvrir Quark Wrapped", "wrapped.hint": "Ton année de jeu en quelques écrans.", "wrapped.intro": "Ton année de jeu", "wrapped.total": "de jeu", "wrapped.sessions": "sessions", "wrapped.games": "jeux", "wrapped.days": "jours joués", "wrapped.topGame": "Ton jeu le plus joué", "wrapped.topFive": "Ton top 5", "wrapped.genre": "Ton genre favori", "wrapped.bestDay": "Ton meilleur jour", "wrapped.longest": "Ta plus longue session", "wrapped.streak": "Ta meilleure série", "wrapped.months": "Tes mois de jeu", "wrapped.empty": "Aucune session cette année.", "wrapped.prev": "Précédent", "wrapped.next": "Suivant", "wrapped.close": "Fermer", "wrapped.year": "Année", "wrapped.shareHint": "Tout reste sur cette machine.",
  "wt.title": "Winetricks", "wt.hint": "Applique des verbes Windows au préfixe d'un jeu. Le préfixe doit déjà exister.", "wt.missing": "Winetricks introuvable. Installe-le avec le paquet de ta distribution.", "wt.noWine": "Wine système absent : le Wine du runtime Proton du jeu sera utilisé.", "wt.game": "Jeu", "wt.custom": "Verbe personnalisé", "wt.run": "Exécuter", "wt.running": "Winetricks travaille…", "wt.done": "Verbes appliqués.", "wt.logEmpty": "Aucune sortie.", "wt.noGame": "Aucun jeu", "wt.chooseVerbs": "Choisis au moins un verbe.",
});
Object.assign(I18N.en, {
  "saves.restoreTitle": "Restore a save", "saves.restoreHint": "Pick a game, then a backup. The preview changes nothing.", "saves.load": "Show backups", "saves.noBackups": "No backup found for this game.", "saves.preview": "Preview", "saves.restore": "Restore", "saves.restoreConfirm": "Restore this backup? The current game files will be replaced.", "saves.restored": "Backup restored.", "saves.previewTitle": "Files involved", "saves.previewEmpty": "Nothing to show.",
  "mods.installedTitle": "Installed mods", "mods.installedHint": "Enable, disable or remove a mod without leaving the game.", "mods.noInstalled": "Quark installed no mod for this game.", "mods.enable": "Enable", "mods.disable": "Disable", "mods.enabled": "Enabled", "mods.disabled": "Disabled", "mods.uninstall": "Uninstall", "mods.uninstallConfirm": "Uninstall this mod and remove its files?", "mods.conflict": "Conflict", "mods.conflictHint": "Several mods provide these files: the last installed one wins.", "mods.installedTag": "Installed", "mods.uninstalled": "Mod uninstalled.", "mods.uninstallModifiedConfirm": "{n} file(s) of this mod were modified or are ambiguous. Quark will uninstall the mod but keep those files and a recovery copy. Continue?", "mods.uninstalledPreserved": "Mod uninstalled. Modified files were kept.",
  "wrapped.open": "Open Quark Wrapped", "wrapped.hint": "Your gaming year in a few screens.", "wrapped.intro": "Your gaming year", "wrapped.total": "of play", "wrapped.sessions": "sessions", "wrapped.games": "games", "wrapped.days": "days played", "wrapped.topGame": "Your most played game", "wrapped.topFive": "Your top 5", "wrapped.genre": "Your favourite genre", "wrapped.bestDay": "Your best day", "wrapped.longest": "Your longest session", "wrapped.streak": "Your best streak", "wrapped.months": "Your gaming months", "wrapped.empty": "No session this year.", "wrapped.prev": "Previous", "wrapped.next": "Next", "wrapped.close": "Close", "wrapped.year": "Year", "wrapped.shareHint": "Everything stays on this machine.",
  "wt.title": "Winetricks", "wt.hint": "Apply Windows verbs to a game prefix. The prefix must already exist.", "wt.missing": "Winetricks not found. Install it with your distribution package.", "wt.noWine": "No system Wine: the game's Proton runtime Wine will be used.", "wt.game": "Game", "wt.custom": "Custom verb", "wt.run": "Run", "wt.running": "Winetricks is working…", "wt.done": "Verbs applied.", "wt.logEmpty": "No output.", "wt.noGame": "No games", "wt.chooseVerbs": "Choose at least one verb.",
});
Object.assign(I18N.es, {
  "saves.restoreTitle": "Restaurar una partida guardada", "saves.restoreHint": "Elige un juego y una copia. La vista previa no cambia nada.", "saves.load": "Mostrar copias", "saves.noBackups": "No hay copias para este juego.", "saves.preview": "Vista previa", "saves.restore": "Restaurar", "saves.restoreConfirm": "¿Restaurar esta copia? Se reemplazarán los archivos actuales del juego.", "saves.restored": "Partida restaurada.", "saves.previewTitle": "Archivos afectados", "saves.previewEmpty": "Nada que mostrar.",
  "mods.installedTitle": "Mods instalados", "mods.installedHint": "Activa, desactiva o quita un mod sin salir del juego.", "mods.uninstallModifiedConfirm": "{n} archivo(s) de este mod fueron modificados o son ambiguos. Quark desinstalará el mod pero conservará esos archivos y una copia de recuperación. ¿Continuar?", "mods.uninstalledPreserved": "Mod desinstalado. Los archivos modificados se conservaron.", "mods.noInstalled": "Quark no instaló ningún mod para este juego.", "mods.enable": "Activar", "mods.disable": "Desactivar", "mods.enabled": "Activo", "mods.disabled": "Desactivado", "mods.uninstall": "Desinstalar", "mods.uninstallConfirm": "¿Desinstalar este mod y quitar sus archivos?", "mods.conflict": "Conflicto", "mods.conflictHint": "Varios mods aportan estos archivos: gana el último instalado.", "mods.installedTag": "Instalado", "mods.uninstalled": "Mod desinstalado.",
  "wrapped.open": "Abrir Quark Wrapped", "wrapped.hint": "Tu año de juego en unas pantallas.", "wrapped.intro": "Tu año de juego", "wrapped.total": "de juego", "wrapped.sessions": "sesiones", "wrapped.games": "juegos", "wrapped.days": "días jugados", "wrapped.topGame": "Tu juego más jugado", "wrapped.topFive": "Tu top 5", "wrapped.genre": "Tu género favorito", "wrapped.bestDay": "Tu mejor día", "wrapped.longest": "Tu sesión más larga", "wrapped.streak": "Tu mejor racha", "wrapped.months": "Tus meses de juego", "wrapped.empty": "No hay sesiones este año.", "wrapped.prev": "Anterior", "wrapped.next": "Siguiente", "wrapped.close": "Cerrar", "wrapped.year": "Año", "wrapped.shareHint": "Todo se queda en este equipo.",
  "wt.title": "Winetricks", "wt.hint": "Aplica verbos de Windows al prefijo de un juego. El prefijo ya debe existir.", "wt.missing": "Winetricks no está instalado. Instálalo con el paquete de tu distribución.", "wt.noWine": "Wine del sistema ausente: se usará el Wine del runtime Proton del juego.", "wt.game": "Juego", "wt.custom": "Verbo personalizado", "wt.run": "Ejecutar", "wt.running": "Winetricks trabaja…", "wt.done": "Verbos aplicados.", "wt.logEmpty": "Sin salida.", "wt.noGame": "No hay juegos", "wt.chooseVerbs": "Elige al menos un verbo.",
});
Object.assign(I18N.de, {
  "saves.restoreTitle": "Spielstand wiederherstellen", "saves.restoreHint": "Wähle ein Spiel und eine Sicherung. Die Vorschau ändert nichts.", "saves.load": "Sicherungen anzeigen", "saves.noBackups": "Keine Sicherung für dieses Spiel gefunden.", "saves.preview": "Vorschau", "saves.restore": "Wiederherstellen", "saves.restoreConfirm": "Diese Sicherung wiederherstellen? Die aktuellen Spieldateien werden ersetzt.", "saves.restored": "Sicherung wiederhergestellt.", "saves.previewTitle": "Betroffene Dateien", "saves.previewEmpty": "Nichts anzuzeigen.",
  "mods.installedTitle": "Installierte Mods", "mods.installedHint": "Aktiviere, deaktiviere oder entferne einen Mod, ohne das Spiel zu verlassen.", "mods.noInstalled": "Quark hat für dieses Spiel keinen Mod installiert.", "mods.enable": "Aktivieren", "mods.disable": "Deaktivieren", "mods.enabled": "Aktiv", "mods.disabled": "Deaktiviert", "mods.uninstall": "Deinstallieren", "mods.uninstallConfirm": "Diesen Mod deinstallieren und seine Dateien entfernen?", "mods.conflict": "Konflikt", "mods.conflictHint": "Mehrere Mods liefern diese Dateien: der zuletzt installierte gewinnt.", "mods.installedTag": "Installiert", "mods.uninstalled": "Mod deinstalliert.", "mods.uninstallModifiedConfirm": "{n} Datei(en) dieses Mods wurden geändert oder sind unklar. Quark deinstalliert den Mod, behält aber diese Dateien und eine Wiederherstellungskopie. Fortfahren?", "mods.uninstalledPreserved": "Mod deinstalliert. Geänderte Dateien wurden behalten.",
  "wrapped.open": "Quark Wrapped öffnen", "wrapped.hint": "Dein Spieljahr in wenigen Bildschirmen.", "wrapped.intro": "Dein Spieljahr", "wrapped.total": "Spielzeit", "wrapped.sessions": "Sitzungen", "wrapped.games": "Spiele", "wrapped.days": "Spieltage", "wrapped.topGame": "Dein meistgespieltes Spiel", "wrapped.topFive": "Deine Top 5", "wrapped.genre": "Dein Lieblingsgenre", "wrapped.bestDay": "Dein bester Tag", "wrapped.longest": "Deine längste Sitzung", "wrapped.streak": "Deine beste Serie", "wrapped.months": "Deine Spielmonate", "wrapped.empty": "Keine Sitzung in diesem Jahr.", "wrapped.prev": "Zurück", "wrapped.next": "Weiter", "wrapped.close": "Schließen", "wrapped.year": "Jahr", "wrapped.shareHint": "Alles bleibt auf diesem Rechner.",
  "wt.title": "Winetricks", "wt.hint": "Wendet Windows-Verben auf das Präfix eines Spiels an. Das Präfix muss schon existieren.", "wt.missing": "Winetricks fehlt. Installiere es mit dem Paket deiner Distribution.", "wt.noWine": "Kein System-Wine: Das Wine der Proton-Laufzeit des Spiels wird verwendet.", "wt.game": "Spiel", "wt.custom": "Eigenes Verb", "wt.run": "Ausführen", "wt.running": "Winetricks arbeitet…", "wt.done": "Verben angewendet.", "wt.logEmpty": "Keine Ausgabe.", "wt.noGame": "Keine Spiele", "wt.chooseVerbs": "Wähle mindestens ein Verb.",
});
Object.assign(I18N.pt, {
  "saves.restoreTitle": "Restaurar um save", "saves.restoreHint": "Escolhe um jogo e uma cópia. A pré-visualização não altera nada.", "saves.load": "Mostrar cópias", "saves.noBackups": "Nenhuma cópia encontrada para este jogo.", "saves.preview": "Pré-visualizar", "saves.restore": "Restaurar", "saves.restoreConfirm": "Restaurar esta cópia? Os ficheiros atuais do jogo serão substituídos.", "saves.restored": "Save restaurado.", "saves.previewTitle": "Ficheiros afetados", "saves.previewEmpty": "Nada para mostrar.",
  "mods.installedTitle": "Mods instalados", "mods.installedHint": "Ativa, desativa ou remove um mod sem sair do jogo.", "mods.uninstallModifiedConfirm": "{n} ficheiro(s) deste mod foram modificados ou são ambíguos. O Quark vai desinstalar o mod mas manter esses ficheiros e uma cópia de recuperação. Continuar?", "mods.uninstalledPreserved": "Mod desinstalado. Os ficheiros modificados foram mantidos.", "mods.noInstalled": "O Quark não instalou nenhum mod para este jogo.", "mods.enable": "Ativar", "mods.disable": "Desativar", "mods.enabled": "Ativo", "mods.disabled": "Desativado", "mods.uninstall": "Desinstalar", "mods.uninstallConfirm": "Desinstalar este mod e remover os seus ficheiros?", "mods.conflict": "Conflito", "mods.conflictHint": "Vários mods fornecem estes ficheiros: o último instalado ganha.", "mods.installedTag": "Instalado", "mods.uninstalled": "Mod desinstalado.",
  "wrapped.open": "Abrir o Quark Wrapped", "wrapped.hint": "O teu ano de jogo em poucos ecrãs.", "wrapped.intro": "O teu ano de jogo", "wrapped.total": "de jogo", "wrapped.sessions": "sessões", "wrapped.games": "jogos", "wrapped.days": "dias jogados", "wrapped.topGame": "O teu jogo mais jogado", "wrapped.topFive": "O teu top 5", "wrapped.genre": "O teu género favorito", "wrapped.bestDay": "O teu melhor dia", "wrapped.longest": "A tua sessão mais longa", "wrapped.streak": "A tua melhor sequência", "wrapped.months": "Os teus meses de jogo", "wrapped.empty": "Nenhuma sessão este ano.", "wrapped.prev": "Anterior", "wrapped.next": "Seguinte", "wrapped.close": "Fechar", "wrapped.year": "Ano", "wrapped.shareHint": "Tudo fica neste computador.",
  "wt.title": "Winetricks", "wt.hint": "Aplica verbos do Windows ao prefixo de um jogo. O prefixo já deve existir.", "wt.missing": "Winetricks não encontrado. Instala-o com o pacote da tua distribuição.", "wt.noWine": "Wine do sistema ausente: será usado o Wine do runtime Proton do jogo.", "wt.game": "Jogo", "wt.custom": "Verbo personalizado", "wt.run": "Executar", "wt.running": "O Winetricks está a trabalhar…", "wt.done": "Verbos aplicados.", "wt.logEmpty": "Sem saída.", "wt.noGame": "Sem jogos", "wt.chooseVerbs": "Escolhe pelo menos um verbo.",
});
Object.assign(I18N.ru, {
  "saves.restoreTitle": "Восстановить сохранение", "saves.restoreHint": "Выбери игру и резервную копию. Предпросмотр ничего не меняет.", "saves.load": "Показать копии", "saves.noBackups": "Для этой игры копий не найдено.", "saves.preview": "Предпросмотр", "saves.restore": "Восстановить", "saves.restoreConfirm": "Восстановить эту копию? Текущие файлы игры будут заменены.", "saves.restored": "Сохранение восстановлено.", "saves.previewTitle": "Затронутые файлы", "saves.previewEmpty": "Нечего показать.",
  "mods.installedTitle": "Установленные моды", "mods.installedHint": "Включай, отключай и удаляй моды, не выходя из игры.", "mods.noInstalled": "Quark не устанавливал моды для этой игры.", "mods.enable": "Включить", "mods.disable": "Отключить", "mods.enabled": "Включён", "mods.disabled": "Отключён", "mods.uninstall": "Удалить", "mods.uninstallConfirm": "Удалить этот мод и его файлы?", "mods.conflict": "Конфликт", "mods.conflictHint": "Эти файлы дают несколько модов: побеждает установленный последним.", "mods.installedTag": "Установлен", "mods.uninstalled": "Мод удалён.", "mods.uninstallModifiedConfirm": "{n} файл(ов) этого мода изменены или неоднозначны. Quark удалит мод, но сохранит эти файлы и копию для восстановления. Продолжить?", "mods.uninstalledPreserved": "Мод удалён. Изменённые файлы сохранены.",
  "wrapped.open": "Открыть Quark Wrapped", "wrapped.hint": "Твой игровой год на нескольких экранах.", "wrapped.intro": "Твой игровой год", "wrapped.total": "игры", "wrapped.sessions": "сеансов", "wrapped.games": "игр", "wrapped.days": "дней игры", "wrapped.topGame": "Самая играемая игра", "wrapped.topFive": "Твой топ-5", "wrapped.genre": "Любимый жанр", "wrapped.bestDay": "Лучший день", "wrapped.longest": "Самый долгий сеанс", "wrapped.streak": "Лучшая серия", "wrapped.months": "Твои игровые месяцы", "wrapped.empty": "В этом году сеансов нет.", "wrapped.prev": "Назад", "wrapped.next": "Далее", "wrapped.close": "Закрыть", "wrapped.year": "Год", "wrapped.shareHint": "Всё остаётся на этом компьютере.",
  "wt.title": "Winetricks", "wt.hint": "Применяет Windows-вербы к префиксу игры. Префикс должен уже существовать.", "wt.missing": "Winetricks не найден. Установи его пакетом своей системы.", "wt.noWine": "Системный Wine не найден: будет использован Wine из Proton-рантайма игры.", "wt.game": "Игра", "wt.custom": "Свой верб", "wt.run": "Запустить", "wt.running": "Winetricks работает…", "wt.done": "Вербы применены.", "wt.logEmpty": "Нет вывода.", "wt.noGame": "Нет игр", "wt.chooseVerbs": "Выбери хотя бы один верб.",
});
Object.assign(I18N.fr, { "saves.locked": "verrouillée", "saves.bytes": "o", "saves.kb": "Ko", "saves.mb": "Mo", "wrapped.daysUnit": "jours" });
Object.assign(I18N.en, { "saves.locked": "locked", "saves.bytes": "B", "saves.kb": "KB", "saves.mb": "MB", "wrapped.daysUnit": "days" });
Object.assign(I18N.es, { "saves.locked": "bloqueada", "saves.bytes": "B", "saves.kb": "KB", "saves.mb": "MB", "wrapped.daysUnit": "días" });
Object.assign(I18N.de, { "saves.locked": "gesperrt", "saves.bytes": "B", "saves.kb": "KB", "saves.mb": "MB", "wrapped.daysUnit": "Tage" });
Object.assign(I18N.pt, { "saves.locked": "bloqueada", "saves.bytes": "B", "saves.kb": "KB", "saves.mb": "MB", "wrapped.daysUnit": "dias" });
Object.assign(I18N.ru, { "saves.locked": "заблокирована", "saves.bytes": "Б", "saves.kb": "КБ", "saves.mb": "МБ", "wrapped.daysUnit": "дней" });

// 2.6.2 : aide au lancement, instantané et export de sauvegarde.
Object.assign(I18N.fr, {
  "saves.export": "Exporter", "saves.exported": "Sauvegarde exportée : {path}",
  "saves.restoreConfirm": "Un instantané des sauvegardes actuelles est créé, puis cette sauvegarde est restaurée. Continuer ?",
  "launch.helpTitle": "Le lancement n'a pas abouti", "launch.helpHint": "Vérifie le journal, le runtime Proton et l'anti-triche. Ces pistes couvrent la plupart des échecs sous Linux.", "launch.helpLog": "Ouvrir le journal", "launch.helpVerify": "Vérifier le jeu", "launch.helpProton": "Gestionnaire Proton", "launch.helpProtonDB": "Voir sur ProtonDB", "launch.helpClose": "Fermer",
  "settings.saveSummary": "Résumé de sauvegarde en fin de session", "settings.saveSummaryHint": "Désactivé par défaut. La sauvegarde reste automatique.",
  "add.adding": "Ajout…", "add.autoArtHint": "Les images sont téléchargées automatiquement pendant l'ajout.", "artwork.filled": "{n} jeu(x) complété(s) avec des images."
});
Object.assign(I18N.en, {
  "saves.export": "Export", "saves.exported": "Save exported: {path}",
  "saves.restoreConfirm": "A snapshot of the current saves is created, then this backup is restored. Continue?",
  "launch.helpTitle": "The launch did not succeed", "launch.helpHint": "Check the log, the Proton runtime and the anti-cheat. These causes cover most failures on Linux.", "launch.helpLog": "Open the log", "launch.helpVerify": "Check the game", "launch.helpProton": "Proton manager", "launch.helpProtonDB": "View on ProtonDB", "launch.helpClose": "Close",
  "settings.saveSummary": "Save summary after a session", "settings.saveSummaryHint": "Off by default. Saving stays automatic.",
  "add.adding": "Adding…", "add.autoArtHint": "Artwork is downloaded automatically during the add.", "artwork.filled": "{n} game(s) filled with artwork."
});
Object.assign(I18N.es, {
  "saves.export": "Exportar", "saves.exported": "Partida exportada: {path}",
  "saves.restoreConfirm": "Se crea una instantánea de las partidas actuales y luego se restaura esta copia. ¿Continuar?",
  "launch.helpTitle": "El lanzamiento no ha funcionado", "launch.helpHint": "Revisa el registro, el runtime de Proton y el anti-trampas. Estas causas cubren la mayoría de los fallos en Linux.", "launch.helpLog": "Abrir el registro", "launch.helpVerify": "Comprobar el juego", "launch.helpProton": "Gestor de Proton", "launch.helpProtonDB": "Ver en ProtonDB", "launch.helpClose": "Cerrar",
  "settings.saveSummary": "Resumen de partida al terminar la sesión", "settings.saveSummaryHint": "Desactivado por defecto. La copia sigue siendo automática.",
  "add.adding": "Añadiendo…", "add.autoArtHint": "Las imágenes se descargan automáticamente durante el alta.", "artwork.filled": "{n} juego(s) completado(s) con imágenes."
});
Object.assign(I18N.de, {
  "saves.export": "Exportieren", "saves.exported": "Spielstand exportiert: {path}",
  "saves.restoreConfirm": "Zuerst wird ein Schnappschuss der aktuellen Spielstände erstellt, dann wird diese Sicherung wiederhergestellt. Fortfahren?",
  "launch.helpTitle": "Der Start ist fehlgeschlagen", "launch.helpHint": "Prüfe das Protokoll, die Proton-Laufzeit und den Anti-Cheat. Diese Ursachen decken die meisten Fehler unter Linux ab.", "launch.helpLog": "Protokoll öffnen", "launch.helpVerify": "Spiel prüfen", "launch.helpProton": "Proton-Verwaltung", "launch.helpProtonDB": "Auf ProtonDB ansehen", "launch.helpClose": "Schließen",
  "settings.saveSummary": "Spielstand-Zusammenfassung nach einer Sitzung", "settings.saveSummaryHint": "Standardmäßig aus. Das Speichern bleibt automatisch.",
  "add.adding": "Wird hinzugefügt…", "add.autoArtHint": "Die Bilder werden beim Hinzufügen automatisch geladen.", "artwork.filled": "{n} Spiel(e) mit Bildern ergänzt."
});
Object.assign(I18N.pt, {
  "saves.export": "Exportar", "saves.exported": "Save exportado: {path}",
  "saves.restoreConfirm": "É criado um instantâneo dos saves atuais e depois esta cópia é restaurada. Continuar?",
  "launch.helpTitle": "O lançamento não funcionou", "launch.helpHint": "Verifica o registo, o runtime Proton e o anti-cheat. Estas causas cobrem a maioria das falhas no Linux.", "launch.helpLog": "Abrir o registo", "launch.helpVerify": "Verificar o jogo", "launch.helpProton": "Gestor Proton", "launch.helpProtonDB": "Ver no ProtonDB", "launch.helpClose": "Fechar",
  "settings.saveSummary": "Resumo do save no fim de uma sessão", "settings.saveSummaryHint": "Desativado por predefinição. O save continua automático.",
  "add.adding": "A adicionar…", "add.autoArtHint": "As imagens são transferidas automaticamente durante a adição.", "artwork.filled": "{n} jogo(s) completado(s) com imagens."
});
Object.assign(I18N.ru, {
  "saves.export": "Экспорт", "saves.exported": "Сохранение экспортировано: {path}",
  "saves.restoreConfirm": "Сначала создаётся снимок текущих сохранений, затем восстанавливается эта копия. Продолжить?",
  "launch.helpTitle": "Запуск не удался", "launch.helpHint": "Проверь журнал, рантайм Proton и античит. Эти причины покрывают большинство сбоев в Linux.", "launch.helpLog": "Открыть журнал", "launch.helpVerify": "Проверить игру", "launch.helpProton": "Менеджер Proton", "launch.helpProtonDB": "Посмотреть на ProtonDB", "launch.helpClose": "Закрыть",
  "settings.saveSummary": "Сводка сохранения после сеанса", "settings.saveSummaryHint": "Отключено по умолчанию. Сохранение остаётся автоматическим.",
  "add.adding": "Добавление…", "add.autoArtHint": "Изображения загружаются автоматически при добавлении.", "artwork.filled": "Изображения добавлены для {n} игр(ы)."
});
Object.assign(I18N.fr, {
  "st.trending": "Tendances", "gs.savesTab": "Sauvegardes",
  "gs.savesLocalHint": "Ludusavi garde des copies locales. Une sauvegarde est aussi créée au lancement et à la fermeture du jeu.",
  "gs.savesCloudTitle": "Sauvegarde cloud", "gs.savesCloudHint": "Le dossier choisi est synchronisé avec le cloud de la boutique.", "gs.savesCloudOnly": "La synchronisation cloud demande une installation GOG ou Epic.",
  "gs.savesBackupNow": "Sauvegarder maintenant", "gs.savesRefresh": "Actualiser", "gs.savesRoot": "Dossier des sauvegardes", "gs.savesLastSync": "Dernière synchronisation",
  "gs.savesUnavailable": "Ludusavi est absent. Installe-le dans Réglages → Boutiques & outils.", "gs.savesConflict": "Les copies locale et cloud ont changé. Choisis la copie à garder.",
  "debug.title": "Debugging", "debug.enable": "Messages d'erreur détaillés", "debug.hint": "Affiche le détail technique des erreurs et les erreurs inattendues de l'interface. Désactivé par défaut.",
  "debug.log": "Journal de débogage", "debug.copy": "Copier", "debug.clear": "Vider", "debug.empty": "Aucune erreur enregistrée.", "debug.copied": "Journal copié."
});
Object.assign(I18N.en, {
  "st.trending": "Trending", "gs.savesTab": "Saves",
  "gs.savesLocalHint": "Ludusavi keeps local copies. A backup also runs when the game starts and exits.",
  "gs.savesCloudTitle": "Cloud saves", "gs.savesCloudHint": "The chosen folder is synced with the store cloud.", "gs.savesCloudOnly": "Cloud sync needs a GOG or Epic install.",
  "gs.savesBackupNow": "Back up now", "gs.savesRefresh": "Refresh", "gs.savesRoot": "Save folder", "gs.savesLastSync": "Last sync",
  "gs.savesUnavailable": "Ludusavi is missing. Install it in Settings → Stores & tools.", "gs.savesConflict": "The local and cloud copies both changed. Choose the copy to keep.",
  "debug.title": "Debugging", "debug.enable": "Detailed error messages", "debug.hint": "Shows the technical detail of errors and unexpected interface errors. Off by default.",
  "debug.log": "Debug log", "debug.copy": "Copy", "debug.clear": "Clear", "debug.empty": "No error recorded.", "debug.copied": "Log copied."
});
Object.assign(I18N.es, {
  "st.trending": "Tendencias", "gs.savesTab": "Partidas",
  "gs.savesLocalHint": "Ludusavi guarda copias locales. También se crea una copia al iniciar y cerrar el juego.",
  "gs.savesCloudTitle": "Partidas en la nube", "gs.savesCloudHint": "La carpeta elegida se sincroniza con la nube de la tienda.", "gs.savesCloudOnly": "La sincronización en la nube requiere una instalación de GOG o Epic.",
  "gs.savesBackupNow": "Guardar ahora", "gs.savesRefresh": "Actualizar", "gs.savesRoot": "Carpeta de partidas", "gs.savesLastSync": "Última sincronización",
  "gs.savesUnavailable": "Falta Ludusavi. Instálalo en Ajustes → Tiendas y herramientas.", "gs.savesConflict": "Las copias local y en la nube cambiaron. Elige la copia que quieres conservar.",
  "debug.title": "Debugging", "debug.enable": "Mensajes de error detallados", "debug.hint": "Muestra el detalle técnico de los errores y los errores inesperados de la interfaz. Desactivado por defecto.",
  "debug.log": "Registro de depuración", "debug.copy": "Copiar", "debug.clear": "Vaciar", "debug.empty": "Ningún error registrado.", "debug.copied": "Registro copiado."
});
Object.assign(I18N.de, {
  "st.trending": "Im Trend", "gs.savesTab": "Spielstände",
  "gs.savesLocalHint": "Ludusavi behält lokale Kopien. Beim Start und Beenden des Spiels läuft ebenfalls eine Sicherung.",
  "gs.savesCloudTitle": "Cloud-Spielstände", "gs.savesCloudHint": "Der gewählte Ordner wird mit der Cloud des Shops synchronisiert.", "gs.savesCloudOnly": "Cloud-Sync braucht eine GOG- oder Epic-Installation.",
  "gs.savesBackupNow": "Jetzt sichern", "gs.savesRefresh": "Aktualisieren", "gs.savesRoot": "Spielstand-Ordner", "gs.savesLastSync": "Letzte Synchronisierung",
  "gs.savesUnavailable": "Ludusavi fehlt. Installiere es unter Einstellungen → Shops & Werkzeuge.", "gs.savesConflict": "Lokale und Cloud-Kopie haben sich beide geändert. Wähle die Kopie, die bleiben soll.",
  "debug.title": "Debugging", "debug.enable": "Ausführliche Fehlermeldungen", "debug.hint": "Zeigt technische Details und unerwartete Fehler der Oberfläche. Standardmäßig aus.",
  "debug.log": "Debug-Protokoll", "debug.copy": "Kopieren", "debug.clear": "Leeren", "debug.empty": "Kein Fehler aufgezeichnet.", "debug.copied": "Protokoll kopiert."
});
Object.assign(I18N.pt, {
  "st.trending": "Em alta", "gs.savesTab": "Saves",
  "gs.savesLocalHint": "O Ludusavi guarda cópias locais. Também cria uma cópia ao iniciar e fechar o jogo.",
  "gs.savesCloudTitle": "Saves na nuvem", "gs.savesCloudHint": "A pasta escolhida é sincronizada com a nuvem da loja.", "gs.savesCloudOnly": "A sincronização na nuvem exige uma instalação GOG ou Epic.",
  "gs.savesBackupNow": "Guardar agora", "gs.savesRefresh": "Atualizar", "gs.savesRoot": "Pasta dos saves", "gs.savesLastSync": "Última sincronização",
  "gs.savesUnavailable": "O Ludusavi está ausente. Instala-o em Definições → Lojas e ferramentas.", "gs.savesConflict": "As cópias local e na nuvem mudaram. Escolhe a cópia a manter.",
  "debug.title": "Debugging", "debug.enable": "Mensagens de erro detalhadas", "debug.hint": "Mostra o detalhe técnico dos erros e os erros inesperados da interface. Desativado por padrão.",
  "debug.log": "Registo de depuração", "debug.copy": "Copiar", "debug.clear": "Limpar", "debug.empty": "Nenhum erro registado.", "debug.copied": "Registo copiado."
});
Object.assign(I18N.ru, {
  "st.trending": "В тренде", "gs.savesTab": "Сохранения",
  "gs.savesLocalHint": "Ludusavi хранит локальные копии. Копия также создаётся при запуске и закрытии игры.",
  "gs.savesCloudTitle": "Облачные сохранения", "gs.savesCloudHint": "Выбранная папка синхронизируется с облаком магазина.", "gs.savesCloudOnly": "Для синхронизации нужна установка GOG или Epic.",
  "gs.savesBackupNow": "Сохранить сейчас", "gs.savesRefresh": "Обновить", "gs.savesRoot": "Папка сохранений", "gs.savesLastSync": "Последняя синхронизация",
  "gs.savesUnavailable": "Ludusavi не найден. Установите его в Настройки → Магазины и инструменты.", "gs.savesConflict": "Локальная копия и облако изменились. Выберите копию, которую нужно оставить.",
  "debug.title": "Debugging", "debug.enable": "Подробные сообщения об ошибках", "debug.hint": "Показывает технические детали ошибок и неожиданные ошибки интерфейса. По умолчанию выключено.",
  "debug.log": "Журнал отладки", "debug.copy": "Копировать", "debug.clear": "Очистить", "debug.empty": "Ошибок не записано.", "debug.copied": "Журнал скопирован."
});
