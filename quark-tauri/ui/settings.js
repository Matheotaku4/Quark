"use strict";
// Page Paramètres : 10 onglets, recherche, enregistrement automatique (aucun bouton « Appliquer »).

const swk = (k, label, hint) => `<div class="sw" data-s="${esc(label + " " + (hint || ""))}"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><input type="checkbox" data-k="${k}" ${getPath(app.cfg, k) ? "checked" : ""}></div>`;
const selk = (k, label, opts, hint, extra = "") => `<div class="sw" data-s="${esc(label + " " + (hint || ""))}"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><select data-k="${k}" ${extra}>${opts.map(([v, l]) => `<option value="${esc(v)}" ${String(getPath(app.cfg, k) ?? "") === String(v) ? "selected" : ""}>${esc(l)}</option>`).join("")}</select></div>`;
const rangek = (k, label, min, max, step, hint) => `<div class="sw" data-s="${esc(label + " " + (hint || ""))}"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><span class="rg"><input type="range" data-k="${k}" min="${min}" max="${max}" step="${step}" value="${getPath(app.cfg, k) ?? min}"><output>${getPath(app.cfg, k) ?? min}</output></span></div>`;
const textk = (k, label, hint, ph = "", nullable = true, wide = true) => `<div class="fl2" data-s="${esc(label + " " + (hint || ""))}"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><input type="text" data-k="${k}" ${/gamescope_(width|height|fps)/.test(k) ? "data-num" : ""} ${nullable ? "data-nullable" : ""} value="${esc(getPath(app.cfg, k) ?? "")}" placeholder="${esc(ph)}"></div>`;
const secretk = (k, label, hint) => {
  const set = !!getPath(app.cfg, k + "_set");
  return `<div class="fl2" data-s="${esc(label + " " + (hint || ""))}"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><div class="row2 secret-row"><input type="password" autocomplete="off" spellcheck="false" data-k="${k}" value="" placeholder="${set ? esc(t("secret.configured")) : ""}"><button type="button" class="btn sec sm" data-secret-clear="${k}" ${set ? "" : "hidden"}>${esc(L("Effacer", "Clear"))}</button></div></div>`;
};
const card = (title, ...rows) => `<div class="card"><h3>${esc(title)}</h3>${rows.join("")}</div>`;
const STEAM_LANGS = [["english", "English"], ["french", "Français"], ["german", "Deutsch"], ["spanish", "Español"], ["portuguese", "Português"], ["italian", "Italiano"], ["russian", "Русский"], ["japanese", "日本語"], ["korean", "한국어"], ["schinese", "简体中文"], ["polish", "Polski"], ["turkish", "Türkçe"]];

function autoBackupCard() {
  const c = app.cfg;
  const last = c.auto_backup_last ? new Date(c.auto_backup_last * 1000).toLocaleString(locale()) : "—";
  const dir = c.auto_backup_dir || "";
  const keepOpts = [[1, "1"], [2, "2"], [3, "3"], [4, "4"], [5, "5"], [10, "10"]];
  return card(L("Sauvegardes planifiées", "Scheduled backups"),
    `<p class="hint">${esc(L("Copie les sauvegardes détectées ou les préfixes de tes jeux dans un dossier, à la fréquence choisie. Les copies les plus anciennes sont supprimées au-delà du nombre conservé.", "Copies detected game saves or your game prefixes to a folder at the chosen frequency. Older copies are removed beyond the kept count."))}</p>`,
    swk("auto_backup", L("Activer les sauvegardes planifiées", "Enable scheduled backups")),
    selk("auto_backup_frequency", L("Fréquence", "Frequency"), [["daily", L("Quotidienne", "Daily")], ["weekly", L("Hebdomadaire", "Weekly")]]),
    selk("auto_backup_scope", L("Contenu", "Content"), [["saves", L("Sauvegardes des jeux", "Game saves")], ["prefixes", L("Préfixes Proton", "Proton prefixes")], ["both", L("Sauvegardes et préfixes", "Saves and prefixes")]]),
    textk("auto_backup_dir", L("Dossier de destination", "Destination folder"), L("Vide = dossier de données de Quark (auto-backups).", "Empty = Quark data folder (auto-backups)."), "~/.local/share/quark/auto-backups"),
    `<div class="foot l"><button class="btn sec sm" id="abk-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button>${dir ? `<button class="btn sec sm" id="abk-clear">${esc(t("saves.clear"))}</button>` : ""}</div>`,
    selk("auto_backup_keep", L("Copies conservées", "Copies kept"), keepOpts, "", "data-num"),
    selk("snapshot_keep", L("Instantanés de sauvegarde conservés par jeu", "Save snapshots kept per game"), [[5, "5"], [10, "10"], [20, "20"], [50, "50"], [100, "100"]], L("Les instantanés créés avant une restauration sont toujours conservés.", "Snapshots created before a restore are always kept."), "data-num"),
    selk("snapshot_max_age_days", L("Ancienneté maximale des instantanés", "Maximum snapshot age"), [[7, L("7 jours", "7 days")], [30, L("30 jours", "30 days")], [90, L("90 jours", "90 days")], [365, L("1 an", "1 year")], [0, L("Sans limite", "No limit")]], L("Le plus récent instantané vérifié est toujours gardé.", "The newest verified snapshot is always kept."), "data-num"),
    `<div class="kv"><span>${esc(L("Dernière sauvegarde planifiée", "Last scheduled backup"))}</span><b>${esc(last)}</b></div>`,
    `<div class="foot l"><button class="btn" id="abk-run">${ic("database")}${esc(L("Sauvegarder maintenant", "Back up now"))}</button></div>`);
}

function sysdepsCurrentHint(dep) {
  const family = app.sysdeps?.family || "other";
  return dep.install.find((hint) => hint.family === family) || dep.install.find((hint) => hint.family === "debian") || dep.install[0];
}

function renderSysdepsBox() {
  const report = app.sysdeps;
  if (!report) return `<div class="dim">${esc(t("log.loading"))}</div>`;
  const rows = report.dependencies.map((dep) => {
    const hint = sysdepsCurrentHint(dep);
    const others = dep.install.filter((item) => item !== hint);
    return `<div class="sysdep-row ${dep.found ? "ok" : dep.essential ? "missing" : "warn"}">
      <div class="sysdep-main"><b>${esc(dep.name)}</b><small>${esc(dep.purpose)}</small>${dep.found ? `<code class="sysdep-path">${esc(dep.path || "")}</code>` : ""}</div>
      <span class="sysdep-state">${esc(dep.found ? L("Installé", "Installed") : dep.essential ? L("Manquant", "Missing") : L("Facultatif manquant", "Optional, missing"))}</span>
      ${dep.found ? "" : `<div class="sysdep-fix">${hint ? `<code>${esc(hint.command)}</code><button class="btn sec sm" data-copy-dep="${esc(dep.id)}">${esc(L("Copier", "Copy"))}</button>` : ""}${others.length ? `<details><summary>${esc(L("Autres distributions", "Other distributions"))}</summary>${others.map((item) => `<code>${esc(item.command)}</code>`).join("")}</details>` : ""}</div>`}
    </div>`;
  }).join("");
  const intro = L("Détection automatique ({distro}) : {missing} manquante(s), dont {essential} essentielle(s). Les binaires sont cherchés dans le PATH, sans être lancés.", "Automatic check ({distro}): {missing} missing, {essential} essential. Binaries are looked up in PATH without running them.")
    .replace("{distro}", report.label).replace("{missing}", report.missing).replace("{essential}", report.missingEssential);
  return `<p class="hint">${esc(intro)}</p><div class="sysdep-list">${rows}</div>`;
}

function renderSysdepsBanner() {
  const el = $("#sysdeps-banner");
  if (!el) return;
  const report = app.sysdeps;
  let dismissed = false;
  try { dismissed = sessionStorage.getItem("quark.sysdeps.dismiss") === "1"; } catch {}
  if (!report || !report.missingEssential || dismissed) { el.hidden = true; return; }
  const names = report.dependencies.filter((dep) => !dep.found && dep.essential).map((dep) => dep.name);
  $(".offline-title", el).textContent = L("Dépendances système manquantes", "Missing system dependencies");
  $(".offline-hint", el).textContent = `${names.join(", ")} · ${L("Voir le guide d'installation dans À propos.", "See the install guide in About.")}`;
  const open = $("#sysdeps-open", el);
  open.textContent = L("Voir", "View");
  open.onclick = () => { app.stab = "about"; setView("settings"); $("#sysdeps-box")?.scrollIntoView({ block: "center" }); QuarkDeck.refocus(); };
  $("#sysdeps-dismiss", el).onclick = () => { try { sessionStorage.setItem("quark.sysdeps.dismiss", "1"); } catch {} el.hidden = true; };
  el.hidden = false;
}

function paintSysdeps() {
  const box = $("#sysdeps-box");
  if (box) {
    box.innerHTML = renderSysdepsBox();
    $$("[data-copy-dep]", box).forEach((button) => (button.onclick = () => {
      const dep = app.sysdeps?.dependencies.find((item) => item.id === button.dataset.copyDep);
      const hint = dep && sysdepsCurrentHint(dep);
      if (!hint) return;
      navigator.clipboard?.writeText(hint.command).then(() => toast(L("Commande copiée.", "Command copied."))).catch(() => toast(L("Copie impossible.", "Copy failed."), true));
    }));
  }
  renderSysdepsBanner();
}

async function loadSystemDeps() {
  try { app.sysdeps = await invoke("system_dependencies"); } catch { app.sysdeps = null; }
  paintSysdeps();
  return app.sysdeps;
}

function tabsDef() {
  const c = app.cfg, runtimes = [["", L("Automatique", "Automatic")], ...(app.runtimes || []).map((r) => [r.key, r.name])];
  const overlayPositions = [["top-left", L("Haut gauche", "Top left")], ["top-center", L("Haut centre", "Top center")], ["top-right", L("Haut droite", "Top right")], ["middle-left", L("Milieu gauche", "Middle left")], ["middle-right", L("Milieu droite", "Middle right")], ["bottom-left", L("Bas gauche", "Bottom left")], ["bottom-center", L("Bas centre", "Bottom center")], ["bottom-right", L("Bas droite", "Bottom right")]];
  return {
    appearance: () => [
      card(L("Langue et thème", "Language and theme"), selk("ui_language", L("Langue de l'interface", "Interface language"), app.data.languages.map((l) => [l.id, l.label])),
        `<div class="sw col" data-s="theme thème"><span>${esc(t("settings.theme"))}</span><div class="themes">${app.data.themes.map((th) => `<button class="th${th.id === c.theme ? " on" : ""}" data-theme="${th.id}" style="background:${th.vars.bg};color:${th.vars.text}"><i style="background:${th.vars.accent}"></i>${esc(th.label)}${th.id.startsWith("ext:") ? `<em class="thx">${esc(t("theme.extension"))}</em>` : ""}</button>`).join("")}</div></div>`),
      card(L("CSS personnalisé", "Custom CSS"), `<p class="hint">${esc(L("Pour utilisateurs avancés : ces règles CSS sont ajoutées après les styles de Quark. 64 Ko maximum.", "For advanced users: these CSS rules are added after Quark's styles. 64 KB maximum."))}</p><textarea id="custom-css-input" class="cssbox" maxlength="65536" spellcheck="false" placeholder=".row.sel { border-color: #ff69b4; }">${esc(c.custom_css || "")}</textarea><div class="foot l"><small class="dim" id="custom-css-count"></small><button class="btn sec sm" id="custom-css-reset">${esc(L("Réinitialiser", "Reset"))}</button><button class="btn sm" id="custom-css-apply">${esc(L("Appliquer", "Apply"))}</button></div>`),
      card(L("Démarrage", "Startup"), selk("start_page", L("Page d'ouverture", "Startup page"), [["home", t("x.home")], ["library", t("nav.library")], ["store", t("x.store")], ["my_games", t("x.mygames")]])),
      card(t("nav.library"), selk("view", L("Affichage", "Layout"), [["list", L("Liste", "List")], ["grid", L("Grille", "Grid")]]), swk("ui_compact", t("settings.compact"), t("settings.compactHint")),
        selk("game_actions", L("Boutons d'action du jeu", "Game action buttons"), [["top_right", L("En haut à droite", "Top right")], ["beside_play", L("À côté de Jouer", "Beside Play")]])),
      card(L("Mode Deck", "Deck mode"), selk("deck_mode", L("Manette et plein écran", "Gamepad and fullscreen"), [["auto", L("Automatique", "Automatic")], ["on", L("Toujours", "Always")], ["off", L("Désactivé", "Disabled")]], L("Auto : Steam Deck, gamescope ou première manette connectée.", "Auto: Steam Deck, gamescope or the first connected gamepad.")),
        swk("console_mode", L("Mode console (Big Picture)", "Console mode (Big Picture)"), L("Démarre directement sur l'interface Big Picture, en plein écran, et revient à l'accueil console avec B. La manette est détectée automatiquement (Xbox, DualSense, Switch Pro…).", "Starts directly on the Big Picture interface in fullscreen, and returns to console home with B. The gamepad is detected automatically (Xbox, DualSense, Switch Pro…)."))),
      card(L("Proton", "Proton"), swk("proton_auto_update", L("Mettre à jour Proton au démarrage", "Update Proton at startup"), L("Télécharge les nouvelles versions CachyOS et GE-Proton.", "Downloads new CachyOS and GE-Proton builds."))),
      card(t("debug.title"), swk("debug_logging", t("debug.enable"), t("debug.hint")),
        `<div class="foot l"><button class="btn sec sm" id="dbg-show">${ic("file-text")}${esc(t("debug.log"))}</button><button class="btn sec sm" id="dbg-copy">${esc(t("debug.copy"))}</button><button class="btn sec sm" id="dbg-clear">${esc(t("debug.clear"))}</button></div>`),
      card(L("Fiche de jeu", "Game page"), selk("detail_tab", L("Onglet par défaut", "Default tab"), DETAIL_TABS.map(([id, label]) => [id, t(label)]), L("Onglet ouvert quand tu sélectionnes un jeu.", "Tab opened when you select a game."))),
      card(t("x.home"), selk("home_sort", L("Tri du carrousel", "Carousel sort"), [["recent", t("sort.recent")], ["added", t("sort.added")], ["playtime", t("sort.playtime")], ["favorites", t("detail.favorite")]]), swk("carousel_auto", L("Défilement automatique", "Auto advance")), rangek("carousel_secs", L("Intervalle (s)", "Interval (s)"), 3, 30, 1)),
      card(L("Zone de notification", "Notification area"), swk("tray_icon", L("Garder Quark dans la zone de notification", "Keep Quark in the tray"), L("Quark reste accessible dans la zone de notification.", "Keep Quark available from the notification area.")),
        swk("start_at_login", L("Ouvrir Quark à la connexion", "Open Quark at login"), L("Ouvre l'icône seule, sans fenêtre ni WebView. La fenêtre apparaît au clic.", "Opens the tray icon only, without a window or WebView. The window appears on click."))),
    ],
    defaults: () => [
      card(L("Valeurs par défaut des jeux", "Game defaults"), `<p class="hint">${esc(L("Les jeux qui suivent ces valeurs les reprennent quand tu les changes. Un jeu peut les personnaliser depuis sa fiche.", "Games that follow these values use them when you change them. A game can customize them from its settings."))}</p>`,
        textk("default_prefix", L("Préfixe Proton", "Proton prefix"), L("Vide = préfixe automatique par jeu.", "Empty = automatic prefix per game."), "~/.local/share/quark/prefixes/<jeu>"),
        textk("default_install_dir", L("Dossier d'installation des boutiques", "Store install folder"), L("Vide = ~/Games.", "Empty = ~/Games."), "~/Games"), textk("default_args", L("Arguments", "Arguments"), "", "", false),
        selk("default_proton", L("Runtime Proton", "Proton runtime"), runtimes, "", "data-nullable"),
        selk("default_anticheat", t("launch.anticheat"), ANTICHEAT)),
      card(L("Onglets des fiches de jeu", "Game page tabs"), `<p class="hint">${esc(L("Onglets proposés par défaut dans la fiche d'un nouveau jeu. Chaque jeu peut ensuite choisir les siens.", "Tabs shown by default in a new game's page. Each game can then choose its own."))}</p><div class="sw2" data-s="${esc(L("onglets tabs mods", "tabs mods"))}">${DETAIL_TABS.map(([id, label]) => `<label class="ck"><input type="checkbox" data-default-tab="${id}" ${(c.default_tabs || DETAIL_TABS.map(([key]) => key)).includes(id) ? "checked" : ""}><span>${esc(t(label))}</span></label>`).join("")}</div>`),
      card(t("launch.options"), swk("default_launch.gamemode", "GameMode"), swk("default_launch.mangohud", "MangoHud"), swk("default_launch.prime", "PRIME"), swk("default_launch.gamescope", "gamescope"), swk("default_launch.gamescope_fsr", "gamescope FSR"), swk("default_launch.gamescope_hdr", "gamescope HDR"), swk("default_launch.gamescope_vrr", "gamescope VRR"),
        textk("default_launch.gamescope_width", "gamescope · L", "", "0", false), textk("default_launch.gamescope_height", "gamescope · H", "", "0", false), textk("default_launch.wrapper", t("launch.wrapper"), "", "", false), textk("default_launch.pre_launch_script", L("Script avant lancement", "Pre-launch script"), L("Exécuté avant le jeu, par exemple setxkbmap fr.", "Runs before the game, for example setxkbmap fr."), "setxkbmap fr"), swk("default_proton_log", "PROTON_LOG"), swk("default_umu", "umu")),
      card(t("launch.env"), `<div class="envs" id="denv">${(c.default_env || []).map((e, i) => `<div class="row2"><input type="text" data-de="name" data-i="${i}" value="${esc(e.name)}" placeholder="NAME"><input type="text" data-de="value" data-i="${i}" value="${esc(e.value)}" placeholder="value"><button class="ib sm" data-dedel="${i}">${ic("x")}</button></div>`).join("") || `<div class="dim">${esc(t("x.noEnv"))}</div>`}</div><button class="btn sec sm" id="denv-add">${ic("plus")}${esc(t("x.addVar"))}</button>`),
      card(L("Runtimes détectés", "Detected runtimes"), `<div class="chips">${(app.runtimes || []).map((r) => `<span>${esc(r.name)}</span>`).join("") || `<span class="dim">—</span>`}</div><button class="btn sec sm" id="rt-redo">${ic("refresh")}${esc(L("Détecter à nouveau", "Detect again"))}</button>`),
      card(L("Overlay FPS", "FPS overlay"),
        swk("fps_overlay.enabled", L("Afficher l'overlay FPS", "Show FPS overlay"), L("Petit compteur de FPS, de la taille de celui de Steam, dans les jeux lancés par Quark. MangoHud doit être installé.", "Small FPS counter, the size of Steam's, in games launched by Quark. MangoHud must be installed.")),
        textk("fps_overlay.toggle_key", L("Touche d'affichage", "Toggle key"), L("Affiche ou masque le compteur pendant la partie (F8 par défaut).", "Shows or hides the counter while playing (F8 by default)."), "F8", false),
        selk("fps_overlay.position", L("Position", "Position"), overlayPositions),
        rangek("fps_overlay.font_size", L("Taille de police", "Font size"), 8, 72, 1, L("16 px = taille du compteur Steam.", "16 px = Steam counter size.")),
        textk("fps_overlay.color", L("Couleur des FPS", "FPS color"), L("Format hexadécimal, par exemple #00ff00.", "Hex format, for example #00ff00."), "#00ff00", false),
        rangek("fps_overlay.background_alpha", L("Opacité du fond (%)", "Background opacity (%)"), 0, 100, 5, L("0 % = sans fond, comme Steam.", "0% = no background, like Steam."))),
      card(L("Captures d'écran", "Screenshots"), textk("screenshot_key", L("Raccourci de capture", "Screenshot shortcut"), L("Uniquement pendant une partie.", "Only while playing."), "F12", false)),
      card("Notifications", swk("notify_install_done", L("Fin d'une installation", "Installation finished")), swk("notify_save_done", L("Sauvegarde Ludusavi terminée", "Ludusavi backup done")), swk("notify_session_done", L("Fin d'une session de jeu", "Game session ended")), swk("notify_save_summary", t("settings.saveSummary"), t("settings.saveSummaryHint"))),
      card(L("Sauvegardes cloud", "Cloud saves"), swk("cloud_saves", L("Synchronisation Epic/GOG", "Epic/GOG sync"), L("Après l'installation et à la sortie du jeu.", "After install and on exit."))),
    ],
    artworks: () => [card(L("Sources d'illustrations", "Artwork sources"), secretk("sgdb_api_key", L("Clé SteamGridDB (facultative)", "SteamGridDB key (optional)"), L("Stockée dans la configuration locale.", "Stored in the local configuration.")),
      secretk("rawg_api_key", t("rawg.key"), t("rawg.keyHint")), `<a class="btn sec sm" data-open="https://rawg.io/apidocs">RAWG API</a>`,
      textk("igdb_client_id", t("igdb.clientId"), t("igdb.clientIdHint"), "", false),
      secretk("igdb_client_secret", t("igdb.clientSecret"), t("igdb.clientSecretHint")), `<a class="btn sec sm" data-open="https://api-docs.igdb.com/#account-creation">IGDB API</a>`,
      secretk("nexus_api_key", L("Clé API Nexus Mods (facultative)", "Nexus Mods API key (optional)"), L("Nécessaire pour l'onglet Mods via Nexus. Stockée dans la configuration locale.", "Needed for the Mods tab through Nexus. Stored in the local configuration.")), `<button class="btn sec sm" data-nexus-key>Nexus API</button>`,
      selk("language", L("Langue des métadonnées", "Metadata language"), STEAM_LANGS), textk("country", L("Pays de la boutique", "Store country"), "", "FR", false)), card(L("Cache", "Cache"), `<button class="btn sec sm" data-open="${esc(app.data.dataDir)}">${ic("folder")}${esc(t("settings.openFolder"))}</button>`)],
    saves: () => [
      autoBackupCard(),
      card(L("Ludusavi", "Ludusavi"),
        `<p class="hint">${esc(t("saves.hint"))}</p>`,
        textk("save_root", t("saves.root"), t("saves.rootHint"), "~/Sauvegardes"),
        `<div class="foot l"><button class="btn sec sm" id="sv-pick-root">${ic("folder")}${esc(t("saves.pickFolder"))}</button><button class="btn sec sm" id="sv-clear-root">${esc(t("saves.clear"))}</button></div>`,
        `<p class="dim">${esc(app.data.ludusaviInstalled ? t("saves.ludusaviDetected") : t("saves.ludusaviMissing"))}</p>`),
      card(t("saves.restoreTitle"), `<p class="hint">${esc(t("saves.restoreHint"))}</p>
        <div class="row2"><select id="sv-restore-game">${app.data.games.map((g) => `<option value="${esc(g.id)}">${esc(g.name)}</option>`).join("")}</select><button class="btn sec sm" id="sv-restore-load">${ic("refresh")}${esc(t("saves.load"))}</button></div>
        <div id="sv-backups" class="svbackups"></div><div id="sv-preview"></div>`),
      profileCard(),
    ],
    providers: () => [providersSettings()],
    extensions: () => [extensionsSettings()],
    stats: () => [renderStats()],
    disk: () => [card(L("Espace disque", "Disk usage"), `<button class="btn sm" id="disk-go">${esc(L("Analyser", "Analyze"))}</button><div id="disk"></div>`), `<div id="maint"></div>`, `<div id="dups"></div>`],
    about: () => [card(t("settings.about"), `<div class="kv"><span>${esc(t("settings.version"))}</span><b>${esc(app.data.version)}</b></div>${app.data.memoryMb ? `<div class="kv"><span>${esc(t("settings.memory"))}</span><b>${app.data.memoryMb} MB</b></div>` : ""}<div class="kv"><span>${esc(t("settings.configPath"))}</span><b class="path">${esc(app.data.configPath)}</b></div><div class="kv"><span>${esc(t("settings.dataDir"))}</span><b class="path">${esc(app.data.dataDir)}</b></div>${app.data.demo ? `<div class="kv"><span>${esc(t("settings.demo"))}</span><b>✓</b></div>` : ""}`,
      swk("auto_update", L("Vérifier les mises à jour au démarrage", "Check for updates at startup")),
      `<div class="foot l"><button class="btn sec sm" id="ab-upd">${esc(t("x.updates"))}</button><button class="btn sec sm" data-open="${esc(app.data.configPath)}">${esc(t("settings.openFolder"))}</button><button class="btn sec sm" id="ab-reload">${esc(t("settings.reload"))}</button><button class="btn sec sm" id="ab-guide">${esc(L("Revoir le guide", "Review the guide"))}</button><button class="btn sec sm" data-open="https://github.com/Matheotaku4/Quark">GitHub</button></div>`),
      healthCard(),
      card(L("Dépendances système", "System dependencies"), `<div id="sysdeps-box"><div class="dim">${esc(t("log.loading"))}</div></div><div class="foot l"><button class="btn sec sm" id="sysdep-refresh">${ic("refresh")}${esc(L("Vérifier à nouveau", "Check again"))}</button></div>`),
      card(L("Diagnostic", "Diagnostics"), `<p class="hint">${esc(L("Version, session, pilote graphique, outils et état des fournisseurs. Aucun secret n'est inclus.", "Version, session, graphics driver, tools and provider status. No secret is included."))}</p><pre class="logbox diagbox" id="doctor-out">${esc(L("Aucun rapport généré.", "No report generated."))}</pre><div class="foot l"><button class="btn" id="doctor-quick">${ic("down")}${esc(L("Exporter en un clic", "Export in one click"))}</button><button class="btn sec sm" id="doctor-run">${ic("file-text")}${esc(L("Générer le rapport", "Generate report"))}</button><button class="btn sec sm" id="doctor-copy" disabled>${esc(L("Copier", "Copy"))}</button><button class="btn sec sm" id="doctor-save" disabled>${esc(L("Enregistrer", "Save"))}</button></div>`)],
  };
}
const STABS = [["appearance", "Général", "General", "settings"], ["defaults", "Valeurs par défaut", "Game defaults", "gamepad"], ["artworks", "Illustrations", "Artwork", "image"], ["saves", "Sauvegardes", "Saves", "database"], ["providers", "Boutiques & outils", "Stores & tools", "grid"], ["extensions", "Extensions", "Extensions", "plus"], ["stats", "Statistiques", "Statistics", "gauge"], ["disk", "Disque", "Disk", "trash"], ["about", "À propos", "About", "circle-help"]];

function extensionDate(ts) {
  if (!ts) return "";
  try { return new Date(ts * 1000).toLocaleString(locale()); } catch { return ""; }
}

function extensionsSettings() {
  const list = app.data.extensions || [];
  const cards = list.map((ext) => {
    const name = ext.name || ext.id || t("ext.unknown");
    const meta = [ext.version, t("ext.sites", { n: ext.siteCount || 0 }), ext.themeCount ? t("ext.themes", { n: ext.themeCount }) : "", ext.providerCount ? L("{n} fournisseurs de métadonnées", "{n} metadata providers").replace("{n}", ext.providerCount) : ""].filter(Boolean).join(" · ");
    const updated = ext.fetchedAt ? t("ext.updated", { date: extensionDate(ext.fetchedAt) }) : "";
    return `<div class="extcard">
      <div class="exthead"><div><b>${esc(name)}</b><small>${esc(meta)}</small></div>
        <div class="extactions"><button class="btn sec sm" data-ext-refresh="${esc(ext.url)}">${ic("refresh")}${esc(t("ext.refresh"))}</button><button class="btn sec sm" data-ext-remove="${esc(ext.url)}">${ic("trash")}${esc(t("ext.remove"))}</button></div></div>
      <div class="exturl">${esc(ext.url)}</div>
      <div class="extmeta">${esc(updated)}${ext.stale ? ` · <b>${esc(t("ext.stale"))}</b>` : ""}</div>
      ${ext.error ? `<p class="weberr">${esc(ext.error)}</p>` : ""}
      ${(ext.sites || []).length ? `<div class="extsites">${ext.sites.map((site) => `<div class="extsite"><label class="ck"><input type="checkbox" data-ext-site="${esc(site.uid)}" ${site.enabled ? "checked" : ""}><span>${esc(site.label || site.id)}</span></label><button class="btn sec sm" data-ext-test="${esc(site.uid)}" ${site.enabled ? "" : "disabled"}>${ic("search")}${esc(t("ext.test"))}</button><span class="exttest" data-ext-test-out="${esc(site.uid)}"></span></div>`).join("")}</div>` : ""}
    </div>`;
  }).join("");
  return card(t("settings.extensions"), `<p class="hint">${esc(t("ext.hint"))}</p>
    <div class="row2"><input type="text" id="ext-url" placeholder="${esc(t("ext.urlPlaceholder"))}" spellcheck="false" autocomplete="off"><button class="btn" id="ext-add">${ic("plus")}${esc(t("ext.add"))}</button></div>
    <div class="foot l"><button class="btn sec sm" id="ext-import">${ic("folder")}${esc(t("ext.import"))}</button></div>
    <p class="hint">${esc(t("ext.template"))}</p>
    <div class="extlist">${cards || `<div class="extempty">${esc(t("ext.empty"))}</div>`}</div>`);
}

function syncDependent(root, masterKey, selector) {
  const master = root.querySelector(`[data-k="${masterKey}"]`);
  if (!master) return;
  const apply = () => {
    $$(selector, root).forEach((el) => {
      el.disabled = !master.checked;
      const row = el.closest(".sw,.fl2,.fl");
      row && row.classList.toggle("dep-off", !master.checked);
    });
  };
  master.addEventListener("change", apply);
  apply();
}

function syncLaunchDeps(root, prefix) {
  syncDependent(root, `${prefix}gamescope`, `[data-k^="${prefix}gamescope_"]`);
  syncDependent(root, "umu", '[data-k="umu_game_id"]');
}

function renderStats() {
  const day = (ts) => Math.floor(ts / 86400), today = day(Date.now() / 1000), per = new Map();
  let total = 0;
  for (const g of app.data.games) { total += g.playtimeSecs; for (const s of g.sessions) per.set(day(s.start), (per.get(day(s.start)) || 0) + s.secs); }
  const wk = (n) => { let s = 0; for (let i = 0; i < 7; i++) s += per.get(today - n * 7 - i) || 0; return s; }, weeks = Array.from({ length: 12 }, (_, i) => wk(11 - i)), max = Math.max(1, ...weeks);
  let streak = 0; for (let d = per.has(today) ? today : today - 1; per.has(d); d--) streak++;
  const cells = []; const hv = [...per.values()].sort((a, b) => a - b), q = (p) => hv[Math.floor(p * (hv.length - 1))] || 1;
  for (let c = 25; c >= 0; c--) for (let r = 6; r >= 0; r--) { const v = per.get(today - c * 7 - r) || 0; cells.push(`<i class="hc l${!v ? 0 : v <= q(.33) ? 1 : v <= q(.66) ? 2 : 3}" title="${hm(v)}"></i>`); }
  const top = app.data.games.slice().sort((a, b) => b.playtimeSecs - a.playtimeSecs).slice(0, 8), tm = Math.max(1, top[0]?.playtimeSecs || 1);
  return `<div class="card"><h3>${esc(L("Vue d'ensemble", "Overview"))}</h3><div class="stats3"><div><b>${hm(total)}</b><span>${esc(L("Temps de jeu total", "Total playtime"))}</span></div><div><b>${hm(wk(0))}</b><span>${esc(L("Cette semaine", "This week"))}</span></div><div><b>${streak} ${esc(L("j", "d"))}</b><span>${esc(L("Série de jours", "Day streak"))}</span></div></div></div>
    <div class="card"><h3>${esc(t("x.weeks"))}</h3><div class="bars">${weeks.map((v, i) => `<i class="${i === 11 ? "now " : ""}${v ? "v" : ""}" style="height:${Math.max(6, (v / max) * 100)}%" title="${hm(v)}"></i>`).join("")}</div></div>
    <div class="card"><h3>${esc(L("26 dernières semaines", "Last 26 weeks"))}</h3><div class="heat">${cells.join("")}</div></div>
    <div class="card wrappedteaser"><div><h3>Quark Wrapped</h3><p class="hint">${esc(t("wrapped.hint"))}</p></div><button class="btn" id="wrapped-open">${esc(t("wrapped.open"))}</button></div>
    <div class="card"><h3>${esc(L("Jeux les plus joués", "Most played"))}</h3>${top.map((g) => `<div class="topg"><span>${esc(g.name)}</span><i style="width:${(g.playtimeSecs / tm) * 60}%"></i><b>${hm(g.playtimeSecs)}</b></div>`).join("")}</div>`;
}

function maintCheckModal(checks) {
  modal(`<h2>${esc(t("maint.verify"))}</h2><div class="maintchecks">${checks.map((check) => `<div class="maintcheck ${esc(check.status)}"><b>${esc(t(check.key))}</b><span>${esc(check.detail || "—")}</span></div>`).join("")}</div>${foot(t("x.close"))}`);
  $("#ok").onclick = closeModal;
}

function orphanSize(bytes) {
  const fr = app.lang === "fr", fmt = (value) => (fr ? value.replace(".", ",") : value);
  if (bytes >= 1073741824) return `${fmt((bytes / 1073741824).toFixed(1))} ${fr ? "Go" : "GB"}`;
  return `${Math.max(1, Math.round(bytes / 1048576))} ${fr ? "Mo" : "MB"}`;
}

function orphanAge(days) {
  return L("il y a {n} j", "{n} days old").replace("{n}", days ?? 0);
}

function orphanConfirmModal(title, entries, onDone) {
  const total = entries.reduce((sum, item) => sum + (item.bytes || 0), 0);
  modal(`<h2>${esc(title)}</h2><p class="hint">${esc(L("Ces dossiers ne sont utilisés par aucun jeu. Vérifie la liste avant de supprimer : l'action est définitive.", "No game uses these folders. Check the list before deleting: this cannot be undone."))}</p>
    <div class="orphanlist">${entries.map((p) => `<div class="orphanrow"><b class="path">${esc(p.path)}</b><small>${p.human ? `${esc(p.human)} · ` : ""}${esc(orphanAge(p.ageDays))}</small></div>`).join("")}</div>
    ${total > 0 ? `<div class="kv"><span>${esc(L("Espace libéré", "Space freed"))}</span><b>${esc(orphanSize(total))}</b></div>` : ""}
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("add.cancel"))}</button><button class="btn red" id="orphan-confirm">${esc(L("Supprimer ({n})", "Delete ({n})").replace("{n}", entries.length))}</button></div>`, true);
  if (typeof QuarkDeck !== "undefined") QuarkDeck.refocus();
  $("#orphan-confirm").onclick = () => run(async () => {
    const button = $("#orphan-confirm");
    if (button) button.disabled = true;
    let removed = 0, freed = 0;
    for (const entry of entries) {
      try { freed += await invoke("maintenance_remove_prefix", { path: entry.path }); removed += 1; } catch (error) { debugError("nettoyage", error); }
    }
    closeModal();
    toast(L("{n} préfixe(s) supprimé(s), {size} libérés.", "{n} prefix(es) deleted, {size} freed.").replace("{n}", removed).replace("{size}", orphanSize(freed)));
    if (onDone) await onDone();
  });
}

async function checkOrphanPrefixes() {
  try {
    if (document.querySelector("#modal .modal")) return;
    const report = await invoke("maintenance_orphans_quick");
    const olds = (report || []).filter((p) => p.old).map((p) => ({ ...p, bytes: 0, human: "" }));
    if (!olds.length) return;
    const key = "quark.orphans." + olds.map((p) => p.path).join("|");
    try { if (sessionStorage.getItem(key)) return; sessionStorage.setItem(key, "1"); } catch {}
    const refresh = async () => { const dg = $("#disk-go"); if (dg) dg.click(); };
    orphanConfirmModal(L("Vieux préfixes orphelins détectés", "Old orphan prefixes found"), olds, refresh);
  } catch {}
}

function renderMaintenance(m) {
  const prefix = (p) => `<div class="maintrow"><div><b class="path">${esc(p.path)}</b><small>${esc(p.human)} · ${esc(orphanAge(p.ageDays))}${p.old ? " · " + esc(L("ancien", "old")) : ""}</small></div><button class="btn red sm" data-maint-prefix="${esc(p.path)}">${ic("trash")}${esc(t("maint.deletePrefix"))}</button></div>`;
  const cache = (c) => `<div class="maintrow"><div><b>${esc(c.name)}</b><small>${esc(c.human)} · ${esc(c.path)}</small></div><button class="btn red sm" data-maint-cache="${esc(c.id)}">${ic("trash")}${esc(t("maint.clearCache"))}</button></div>`;
  const missing = (g) => `<div class="maintrow"><div><b>${esc(g.name)}</b><small>${esc(g.reason)}</small></div><button class="btn sec sm" data-maint-verify="${esc(g.id)}">${ic("search")}${esc(t("maint.verify"))}</button></div>`;
  const oldOnes = (m.prefixes || []).filter((p) => p.old);
  const oldRow = oldOnes.length ? `<div class="maintold"><span>${esc(L("Vieux préfixes orphelins (30 jours et plus) : {n}", "Old orphan prefixes (30 days and older): {n}").replace("{n}", oldOnes.length))}</span><button class="btn red sm" id="maint-clean-old">${ic("trash")}${esc(L("Nettoyer les anciens", "Clean up old ones"))}</button></div>` : "";
  return `<div class="card"><h3>${esc(t("maint.title"))}</h3><div class="kv"><span>${esc(L("Espace récupérable", "Reclaimable space"))}</span><b>${esc(m.human)}</b></div>
    <h4>${esc(t("maint.orphans"))}</h4>${oldRow}${m.prefixes.map(prefix).join("") || `<div class="dim">${esc(t("maint.noOrphans"))}</div>`}
    <h4>${esc(t("maint.missing"))}</h4>${m.missing.map(missing).join("") || `<div class="dim">${esc(t("maint.noMissing"))}</div>`}
    <h4>${esc(t("maint.caches"))}</h4>${m.caches.map(cache).join("") || `<div class="dim">${esc(t("maint.noCaches"))}</div>`}</div>`;
}

function renderDuplicates(groups) {
  const rows = (groups || []).map((group, index) => {
    const reason = group.reason === "steam" ? t("maint.dupSteam") : t("maint.dupExe");
    const names = group.games.map((game) => esc(game.name)).join(" · ");
    const options = group.games.map((game) => `<option value="${esc(game.id)}">${esc(game.name)}</option>`).join("");
    return `<div class="maintrow"><div><b>${names}</b><small>${esc(reason)} · ${esc(group.label)}</small><label class="dupswap">${esc(t("maint.keep"))}<select data-dup-keep="${index}">${options}</select></label></div><button class="btn sec sm" data-dup-merge="${index}">${ic("arrow-right")}${esc(t("maint.merge"))}</button></div>`;
  }).join("");
  return `<div class="card"><h3>${esc(t("maint.duplicates"))}</h3>
    <p class="hint">${esc(t("maint.duplicatesHint"))}</p>
    ${rows || `<div class="dim">${esc(t("maint.noDuplicates"))}</div>`}</div>`;
}

const PF_CATS = [
  ["settings", () => L("Réglages", "Settings")],
  ["status", () => L("Statuts", "Statuses")],
  ["notes", () => L("Notes", "Notes")],
  ["favorite", () => L("Favoris", "Favorites")],
  ["tags", () => L("Étiquettes", "Tags")],
  ["playtime", () => L("Temps de jeu", "Playtime")],
];

function profileCard() {
  return card(L("Migration et diagnostic", "Migration and diagnostics"),
    `<p class="hint">${esc(L("Un seul fichier contient tes réglages, tes données de jeux et un rapport de diagnostic expurgé. Aucun secret n'est inclus.", "One file holds your settings, game data and a redacted diagnostic report. No secret is included."))}</p>
    <div class="foot l"><button class="btn" id="pf-bundle">${ic("download")}${esc(L("Exporter en un clic", "Export in one click"))}</button><button class="btn sec" id="pf-bundle-import">${ic("file-text")}${esc(L("Importer une migration", "Import a migration"))}</button></div>
    <details><summary>${esc(L("Profil seul", "Profile only"))}</summary><div class="foot l"><button class="btn sec sm" id="pf-export">${esc(L("Exporter le profil", "Export profile"))}</button><button class="btn sec sm" id="pf-import">${esc(L("Importer un profil", "Import profile"))}</button></div></details>`);
}

async function profileImportModal() {
  const path = await invoke("pick_profile_import_path");
  if (!path) return;
  const p = await invoke("read_profile", { path });
  const dateText = p.exportedAt ? new Date(p.exportedAt * 1000).toLocaleDateString(locale()) : "—";
  const names = (items) => `<ul class="pflist">${items.map((name) => `<li>${esc(name)}</li>`).join("")}</ul>`;
  modal(`<h2>${esc(L("Importer un profil", "Import profile"))}</h2>
    <p class="desc">${esc(L("Profil du {date} · {games} jeux · {matched} reconnus sur cette machine.", "Profile from {date} · {games} games · {matched} matched on this machine.").replace("{date}", dateText).replace("{games}", p.games).replace("{matched}", p.matched))}</p>
    <h4>${esc(L("Données à importer", "Data to import"))}</h4>
    <div class="sw2">${PF_CATS.map(([id, label]) => `<label class="ck"><input type="checkbox" id="pf-cat-${id}" checked><span>${esc(label())}</span></label>`).join("")}</div>
    <h4>${esc(L("Mode", "Mode"))}</h4>
    <label class="ck"><input type="radio" name="pf-mode" value="merge" checked><span>${esc(L("Fusionner (garde mes données)", "Merge (keep my data)"))}</span></label>
    <label class="ck"><input type="radio" name="pf-mode" value="replace"><span>${esc(L("Remplacer les catégories choisies", "Replace the selected categories"))}</span></label>
    ${p.unmatched.length ? `<h4>${esc(L("Jeux introuvables ici (ignorés)", "Games not found here (skipped)"))}</h4>${names(p.unmatched)}` : ""}
    ${p.missingPaths.length ? `<h4>${esc(L("Chemins absents à relier", "Missing paths to relink"))}</h4>${names(p.missingPaths)}` : ""}
    ${p.neutralized ? `<p class="hint">${esc(t("profile.neutralized").replace("{n}", p.neutralized))}</p>` : ""}
    ${foot(L("Importer", "Import"))}`, true);
  $("#ok").onclick = () => run(async () => {
    const categories = Object.fromEntries(PF_CATS.map(([id]) => [id, !!$(`#pf-cat-${id}`)?.checked]));
    const mode = $('input[name="pf-mode"]:checked')?.value || "merge";
    const report = await invoke("import_profile", { path, mode, categories });
    app.data = await invoke("reload_library");
    app.cfg = Object.assign({}, await invoke("get_settings_raw"));
    setRunning(app.data.running);
    applySettings();
    closeModal();
    renderAll();
    toast(L("Profil importé : {matched} jeux reconnus.", "Profile imported: {matched} games matched.").replace("{matched}", report.matched));
  });
}

// ---------- bilan de santé ----------
function healthSeverityLabel(severity) {
  if (severity === "critical") return L("Critique", "Critical");
  if (severity === "warning") return L("À vérifier", "Needs attention");
  return L("Information", "Information");
}

function healthIssueCopy(code) {
  switch (code) {
    case "config_unreadable":
      return { title: L("Configuration illisible", "Configuration unreadable"), body: L("Quark n'a pas pu lire sa configuration. Tes données ne sont pas modifiées.", "Quark could not read its configuration. Your data has not been changed.") };
    case "config_readonly":
      return { title: L("Dossier de configuration non inscriptible", "Configuration folder is not writable"), body: L("Quark ne peut pas enregistrer ses réglages. Vérifie les droits du dossier.", "Quark cannot save its settings. Check the folder permissions.") };
    case "data_readonly":
      return { title: L("Dossier de données non inscriptible", "Data folder is not writable"), body: L("Quark ne peut pas écrire ses sauvegardes et caches. Vérifie les droits du dossier.", "Quark cannot write its saves and caches. Check the folder permissions.") };
    case "save_root_missing":
      return { title: L("Dossier de sauvegarde introuvable", "Save folder not found"), body: L("Le dossier configuré pour Ludusavi n'existe pas ou n'est pas un dossier.", "The folder configured for Ludusavi does not exist or is not a folder.") };
    case "save_root_unset":
      return { title: L("Dossier de sauvegarde non configuré", "Save folder not set"), body: L("Choisis un dossier pour activer les sauvegardes Ludusavi et les sauvegardes planifiées.", "Choose a folder to enable Ludusavi backups and scheduled backups.") };
    case "gogdl_missing":
      return { title: L("gogdl n'est pas installé", "gogdl is not installed"), body: L("gogdl est nécessaire pour les jeux GOG.", "gogdl is needed for GOG games.") };
    case "ludusavi_missing":
      return { title: L("Ludusavi n'est pas installé", "Ludusavi is not installed"), body: L("Ludusavi gère les sauvegardes locales de tes jeux.", "Ludusavi manages local backups of your games.") };
    case "proton_missing":
      return { title: L("Runtime Proton introuvable", "Proton runtime not found"), body: L("Le runtime Proton choisi par défaut n'est plus détecté. Choisis-en un autre ou réinstalle-le.", "The default Proton runtime is no longer detected. Pick another one or install it again.") };
    case "no_proton":
      return { title: L("Aucun runtime Proton détecté", "No Proton runtime detected"), body: L("Des jeux nécessitent Proton. Installe un runtime depuis le gestionnaire Proton.", "Some games need Proton. Install a runtime from the Proton manager.") };
    case "orphan_prefixes":
      return { title: L("Préfixes orphelins", "Orphan prefixes"), body: L("Des dossiers de préfixes ne sont utilisés par aucun jeu et peuvent être nettoyés.", "Some prefix folders are not used by any game and can be cleaned up.") };
    default:
      return { title: L("Point à vérifier", "Item to review"), body: L("Le bilan de santé a signalé ce point.", "The health check reported this item.") };
  }
}

function healthFixLabel(fix) {
  switch (fix) {
    case "open-config":
    case "open-data": return L("Ouvrir le dossier", "Open folder");
    case "pick-save-root": return L("Choisir un dossier", "Choose a folder");
    case "install-gogdl": return L("Installer gogdl", "Install gogdl");
    case "install-ludusavi": return L("Installer Ludusavi", "Install Ludusavi");
    case "open-proton": return L("Ouvrir Proton", "Open Proton");
    case "open-disk": return L("Voir le disque", "Open disk usage");
    default: return "";
  }
}

function healthCard() {
  const report = app.health;
  const issues = Array.isArray(report?.issues) ? report.issues : [];
  let body;
  if (!report) {
    body = `<div class="dim">${esc(t("log.loading"))}</div>`;
  } else if (report.error || report.unavailable) {
    body = `<p class="weberr">${esc(L("Le bilan de santé n'est pas disponible.", "Health check is unavailable."))}</p>${report.error ? `<p class="hint">${esc(report.error)}</p>` : ""}`;
  } else if (!issues.length) {
    body = `<p class="health-ok">${ic("check")}<span>${esc(L("Aucun problème détecté.", "No issues found."))}</span></p>`;
  } else {
    body = `<div class="health-list">${issues.map((issue) => {
      const copy = healthIssueCopy(issue.code);
      const fix = issue.fix ? healthFixLabel(issue.fix) : "";
      return `<div class="health-issue ${esc(issue.severity || "info")}">
        <div class="health-issue-main"><span class="health-tag">${esc(healthSeverityLabel(issue.severity))}</span><b>${esc(copy.title)}</b><p>${esc(copy.body)}</p>${issue.detail ? `<code class="path">${esc(issue.detail)}</code>` : ""}</div>
        ${fix ? `<button type="button" class="btn sec sm" data-health-fix="${esc(issue.fix)}" data-health-detail="${esc(issue.detail || "")}">${esc(fix)}</button>` : ""}
      </div>`;
    }).join("")}</div>`;
  }
  return `<div class="card health-card" id="health-card"><h3>${esc(L("Bilan de santé", "Health check"))}</h3><p class="hint">${esc(L("Contrôle rapide de la configuration, des dossiers, des outils et des runtimes Proton. Aucune donnée n'est envoyée.", "Quick check of configuration, folders, tools and Proton runtimes. No data is sent."))}</p><div class="health-body" id="health-body">${body}</div><div class="foot l"><button type="button" class="btn sec sm" data-health-refresh>${ic("refresh")}${esc(L("Relancer le contrôle", "Run check again"))}</button></div></div>`;
}

async function loadHealth(rerender = true) {
  let report;
  try {
    report = await invoke("health_check");
  } catch (error) {
    report = { checkedAt: 0, issues: [], error: String(error) };
  }
  if (!report || typeof report !== "object") report = { checkedAt: 0, issues: [], unavailable: true };
  if (!Array.isArray(report.issues)) report.issues = [];
  app.health = report;
  if (typeof renderHealthBanner === "function") {
    try { renderHealthBanner(); } catch {}
  }
  if (rerender && app.view === "settings" && app.stab === "about") renderSheetKeepScroll();
  return report;
}

function bindHealthActions(root) {
  $$("[data-health-refresh]", root).forEach((button) => (button.onclick = () => run(async () => {
    button.disabled = true;
    try {
      await loadHealth(false);
      renderSheetKeepScroll();
    } finally {
      button.disabled = false;
    }
  })));
  $$("[data-health-fix]", root).forEach((button) => (button.onclick = () => run(async () => {
    const fix = button.dataset.healthFix || "";
    const detail = button.dataset.healthDetail || "";
    if (fix === "open-config" || fix === "open-data") {
      const target = (fix === "open-config" ? app.data?.configPath : app.data?.dataDir) || detail || "";
      if (target) await invoke("open_url", { target });
      return;
    }
    if (fix === "pick-save-root") {
      const path = await invoke("pick_folder");
      if (!path) return;
      await cfgSet({ save_root: path });
      await loadHealth(false);
      renderSheetKeepScroll();
      toast(t("toast.saved"));
      return;
    }
    if (fix === "install-gogdl" || fix === "install-ludusavi") {
      const tool = fix === "install-gogdl" ? "gogdl" : "ludusavi";
      button.disabled = true;
      toast(t("pv.toolInstalling"));
      try {
        await invoke("provider_tool_install", { tool });
        if (typeof providersLoad === "function") await providersLoad(true).catch(() => {});
        await loadHealth(false);
        renderSheetKeepScroll();
        toast(t("pv.toolDone"));
      } finally {
        button.disabled = false;
      }
      return;
    }
    if (fix === "open-proton") {
      if (typeof protonManagerModal === "function") protonManagerModal();
      return;
    }
    if (fix === "open-disk") {
      app.stab = "disk";
      renderSheetKeepScroll();
      const dg = $("#disk-go");
      if (dg) dg.click();
    }
  })));
}

// ---------- recherche globale des réglages ----------
const SETTINGS_KEYWORDS = {
  appearance: "langue language thème theme apparence appearance css personnalisé custom démarrage startup page accueil home bibliothèque library vue view grille grid liste list deck manette gamepad console big picture proton mise à jour update notification tray zone de notification connexion login auto log debug journal fiche jeu game page onglets tabs carrousel carousel",
  defaults: "valeurs par défaut defaults préfixe prefix proton dossier folder installation args arguments runtime anticheat onglets tabs lancement launch gamemode mangohud prime gamescope fsr hdr vrr script environnement env variables umu proton_log capture screenshot capture d'écran raccourci shortcut f12 notification notifications installation sauvegarde ludusavi session cloud sync synchronisation epic gog overlay fps compteur counter moyenne average f8 touche key couleur color taille font position fond background opacité opacity",
  artworks: "illustration artwork image cover jaquette steamgriddb sgdb rawg igdb clé api key nexus langue métadonnées metadata pays country cache dossier folder",
  saves: "sauvegarde sauvegardes saves ludusavi dossier root restaurer restore migration profil profile export import diagnostic sauvegarde planifiée scheduled backup auto_backup auto backup",
  providers: "boutique boutiques stores outils tools epic gog itch steam import automatique auto import jeux steam nexus mods compte accounts sync synchronisation gogdl ludusavi clé api key",
  extensions: "extension extensions thème theme search recherche fournisseur provider url",
  stats: "statistique statistiques stats temps de jeu playtime heatmap wrapped",
  disk: "disque disk espace stockage space nettoyage clean orphelin orphan prefix préfixe cache espace disque analyze analyser maintenance",
  about: "à propos about version santé health bilan diagnostic dépendances dependencies système system mise à jour update vérifier check github mémoire memory config données data limites licence",
};

function settingsTabNeedle(defs, id, needle) {
  try {
    const holder = document.createElement("div");
    holder.innerHTML = defs[id]().join("");
    const cards = $$(".card", holder);
    if (!cards.length) return norm(holder.textContent || "").includes(needle);
    return cards.some((card) => {
      const rows = $$("[data-s]", card);
      if (rows.some((row) => norm(`${row.dataset.s || ""} ${row.textContent || ""}`).includes(needle))) return true;
      return norm(`${card.textContent || ""} ${rows.map((row) => row.dataset.s || "").join(" ")}`).includes(needle);
    });
  } catch {
    return false;
  }
}

function settingsTabHits(defs, needle) {
  const hits = new Set();
  if (!needle) return hits;
  for (const [id] of STABS) if (settingsTabNeedle(defs, id, needle)) hits.add(id);
  return hits;
}

function applySettingsSearch(restoreFocus = false) {
  const sheet = $("#sheet");
  if (!sheet) return;
  const query = String(app.settingsQuery || "");
  const needle = norm(query.trim());
  const input = $("#settings-search", sheet);
  const clear = $("[data-settings-clear]", sheet);
  if (clear) clear.hidden = !query;
  const body = $(".sbody", sheet);
  const empty = $("#settings-empty", sheet);
  if (!body) return;
  const cards = $$(".card", body);
  if (!needle) {
    cards.forEach((card) => {
      card.hidden = false;
      $$("[data-s]", card).forEach((row) => { row.hidden = false; });
    });
    if (empty) empty.hidden = true;
    $$("[data-stab]", sheet).forEach((button) => button.classList.remove("hit"));
    return;
  }
  const defs = tabsDef();
  const hits = settingsTabHits(defs, needle);
  let visible = 0;
  cards.forEach((card) => {
    const rows = $$("[data-s]", card);
    const rowHits = rows.map((row) => norm(`${row.dataset.s || ""} ${row.textContent || ""}`).includes(needle));
    const anyRow = rowHits.some(Boolean);
    const text = norm(`${card.textContent || ""} ${rows.map((row) => row.dataset.s || "").join(" ")}`);
    const hit = anyRow || text.includes(needle);
    card.hidden = !hit;
    if (!hit) {
      rows.forEach((row) => { row.hidden = false; });
      return;
    }
    if (anyRow) {
      rows.forEach((row, index) => { row.hidden = !rowHits[index]; });
      visible += rowHits.filter(Boolean).length;
    } else {
      rows.forEach((row) => { row.hidden = false; });
      visible += 1;
    }
  });
  if (!cards.length && norm(body.textContent || "").includes(needle)) visible = 1;
  if (!visible && hits.size) {
    const first = STABS.find(([id]) => hits.has(id))?.[0];
    if (first && first !== app.stab) {
      const wasFocused = document.activeElement === input;
      const cursor = wasFocused && input ? input.selectionStart : null;
      app.stab = first;
      renderSheet();
      const fresh = $("#settings-search");
      if (fresh) {
        fresh.value = query;
        if (restoreFocus || wasFocused) {
          fresh.focus();
          const end = cursor == null ? fresh.value.length : Math.min(cursor, fresh.value.length);
          try { fresh.setSelectionRange(end, end); } catch {}
        }
      }
      return;
    }
  }
  if (empty) empty.hidden = visible > 0;
  $$("[data-stab]", sheet).forEach((button) => button.classList.toggle("hit", hits.has(button.dataset.stab)));
}

function bindSettingsSearch(root) {
  const input = $("#settings-search", root);
  const clear = $("[data-settings-clear]", root);
  if (input) {
    input.value = app.settingsQuery || "";
    input.oninput = () => { app.settingsQuery = input.value; applySettingsSearch(true); };
    input.onkeydown = (event) => {
      if (event.key === "Escape" && input.value) {
        event.preventDefault();
        event.stopPropagation();
        input.value = "";
        app.settingsQuery = "";
        applySettingsSearch(true);
      } else if (event.key === "Enter") {
        event.preventDefault();
      }
    };
  }
  if (clear) {
    clear.onclick = () => {
      app.settingsQuery = "";
      if (input) input.value = "";
      applySettingsSearch(true);
      if (input) input.focus();
    };
  }
  $$("[data-stab]", root).forEach((button) => {
    button.onclick = () => { if (app.settingsQuery) app.settingsQuery = ""; };
  });
  applySettingsSearch(false);
}

let settingsPaletteCache = null;
let settingsPaletteCacheKey = "";
function settingsPaletteIndex() {
  const key = `${app.lang || "fr"}|${(app.data?.themes || []).map((theme) => theme.id).join(",")}|${(app.data?.extensions || []).length}`;
  if (settingsPaletteCache && settingsPaletteCacheKey === key) return settingsPaletteCache;
  let defs = null;
  try { defs = tabsDef(); } catch {}
  const index = STABS.map(([id, fr, en]) => {
    let text = "";
    if (defs) {
      try {
        text = defs[id]().join("").replace(/<[^>]*>/g, " ").replace(/&[a-z#0-9]+;/gi, " ");
      } catch {}
    }
    return { id, label: L(fr, en), hay: norm(`${fr} ${en} ${SETTINGS_KEYWORDS[id] || ""} ${text}`) };
  });
  settingsPaletteCache = index;
  settingsPaletteCacheKey = key;
  return index;
}

function settingsPaletteMatches(query) {
  const tokens = norm(String(query || "").trim()).split(/\s+/).filter(Boolean);
  if (!tokens.length) return [];
  let index;
  try { index = settingsPaletteIndex(); } catch { index = []; }
  return index.filter((entry) => tokens.every((token) => entry.hay.includes(token))).map(({ id, label }) => ({ id, label }));
}

function renderSettings() {
  app.settingsQuery ||= "";
  const defs = tabsDef();
  const body = defs[app.stab]().join("");
  const current = STABS.find((x) => x[0] === app.stab) || STABS[0];
  const needle = norm(String(app.settingsQuery || "").trim());
  const hits = needle ? settingsTabHits(defs, needle) : new Set();
  return `<div class="settings"><nav class="snav" aria-label="${esc(L("Sections des réglages", "Settings sections"))}">
    <div class="ssearch"><span class="ssearch-ic">${ic("search")}</span><input id="settings-search" class="ssearch-input" type="search" autocomplete="off" spellcheck="false" placeholder="${esc(L("Rechercher un réglage…", "Search settings…"))}" aria-label="${esc(L("Rechercher un réglage", "Search settings"))}" value="${esc(app.settingsQuery)}"><button type="button" class="ssearch-clear" data-settings-clear ${app.settingsQuery ? "" : "hidden"} aria-label="${esc(L("Effacer la recherche", "Clear search"))}">×</button></div>
    ${STABS.map(([id, fr, en, icon]) => `<button data-stab="${id}" class="${app.stab === id ? "on" : ""}${hits.has(id) ? " hit" : ""}">${ic(icon)}<span>${esc(L(fr, en))}</span></button>`).join("")}</nav><div class="sbody"><h2>${ic(current[3])}<span>${esc(L(current[1], current[2]))}</span></h2>${body}<div class="s-empty" id="settings-empty" hidden>${esc(L("Aucun réglage ne correspond.", "No setting matches."))}</div></div></div>`;
}
function nexusKeyModal() {
  modal(`<h2>Nexus Mods</h2><p class="desc">${esc(t("mods.nexusHint"))}</p>
    <label class="fl"><span>${esc(t("mods.nexusKey"))}</span><input type="password" id="nexus-key-input" autocomplete="off" spellcheck="false" placeholder="${app.cfg.nexus_api_key_set ? esc(t("secret.configured")) : ""}"></label>
    <div class="foot l"><button class="btn sec sm" data-open="https://www.nexusmods.com/users/myaccount?tab=api">${ic("ext")}${esc(t("mods.nexusOpen"))}</button></div>
    ${foot(t("x.save"))}`, true);
  $("#ok").onclick = () => run(async () => {
    const key = $("#nexus-key-input").value.trim();
    if (!key) return toast(t("mods.nexusRequired"), true);
    await cfgSet({ nexus_api_key: key });
    clearCaches();
    app.mods = { id: null, loading: false, report: null, error: null, installing: null };
    closeModal();
    const selected = game(app.sel);
    await providersLoad(true).catch(() => {});
    if (app.view === "settings") renderSheetKeepScroll();
    else if (selected && app.tab === "mods") loadMods(selected, true);
    toast(t("mods.nexusSaved"));
  });
}

function bindSettings() {
  const root = $("#sheet");
  app.settingsQuery ||= "";
  bindSettingsSearch(root);
  $$("[data-secret-clear]", root).forEach((button) => (button.onclick = () => run(async () => {
    const key = button.dataset.secretClear;
    if (!key) return;
    button.disabled = true;
    try {
      await cfgSet({ [key]: "" });
      clearCaches();
      if (key === "nexus_api_key") app.mods = { id: null, loading: false, report: null, error: null };
      renderSheetKeepScroll();
      toast(L("Clé effacée.", "Key cleared."));
    } finally {
      button.disabled = false;
    }
  })));
  const healthBox = $("#health-card", root);
  if (healthBox) {
    bindHealthActions(root);
    if (!app.health) loadHealth(true);
  }
  const cssInput = $("#custom-css-input");
  if (cssInput) {
    const count = $("#custom-css-count");
    const paintCount = () => { if (count) count.textContent = L("{n} caractères sur 65 536", "{n} characters of 65,536").replace("{n}", cssInput.value.length); };
    paintCount();
    cssInput.oninput = paintCount;
    const applyCss = () => run(async () => {
      if (cssInput.value.length > 65536) return toast(L("CSS personnalisé trop long : 64 Ko maximum.", "Custom CSS too long: 64 KB maximum."), true);
      await cfgSet({ custom_css: cssInput.value });
      toast(t("toast.saved"));
    });
    const cssApply = $("#custom-css-apply"); cssApply && (cssApply.onclick = applyCss);
    cssInput.addEventListener("blur", () => { if ((app.cfg.custom_css || "") !== cssInput.value && cssInput.value.length <= 65536) applyCss(); });
    const cssReset = $("#custom-css-reset"); cssReset && (cssReset.onclick = () => run(async () => { cssInput.value = ""; paintCount(); await cfgSet({ custom_css: "" }); toast(L("CSS personnalisé réinitialisé.", "Custom CSS reset.")); }));
  }
  bindModel(root, app.cfg, (k) => {
    const top = k.split(".")[0], patch = { [top]: app.cfg[top] };
    run(() => cfgSet(patch)).then(() => {
      const secret = k === "sgdb_api_key" || k === "rawg_api_key" || k === "igdb_client_secret" || k === "nexus_api_key";
      if (secret || k === "igdb_client_id") clearCaches();
      if (k === "nexus_api_key") app.mods = { id: null, loading: false, report: null, error: null };
      if (secret) renderSheetKeepScroll();
      if (k === "tray_icon" || k === "ui_language" || k === "start_at_login") invoke("tray_visibility", { visible: !!app.cfg.tray_icon || !!app.cfg.start_at_login }).catch(() => toast(t("x.trayUnavailable"), true));
      if (k === "deck_mode") { QuarkDeck.mode(app.cfg.deck_mode); renderTop(); } else if (k === "console_mode") { if (app.cfg.console_mode) app.view = "bigpicture"; QuarkDeck.applyMode(); renderAll(); } else if (k === "ui_language" || k === "ui_compact" || k === "game_actions") { renderAllKeepScroll(); } else if (k === "view") renderTop();
    });
  });
  $$('[data-k="screenshot_key"]', root).forEach((el) =>
    el.addEventListener("change", () => run(async () => {
      await cfgSet({ screenshot_key: app.cfg.screenshot_key });
      await invoke("refresh_shortcuts");
    })),
  );
  syncLaunchDeps(root, "default_launch.");
  $$("[data-default-tab]", root).forEach((box) => (box.onchange = () => {
    const ids = $$("[data-default-tab]", root).filter((item) => item.checked).map((item) => item.dataset.defaultTab);
    if (!ids.length) { box.checked = true; return toast(L("Garde au moins un onglet.", "Keep at least one tab."), true); }
    app.cfg.default_tabs = ids;
    run(() => cfgSet({ default_tabs: ids }));
  }));
  const commitEnv = () => run(() => cfgSet({ default_env: app.cfg.default_env }));
  $$("[data-de]", root).forEach((el) => (el.oninput = () => { app.cfg.default_env[+el.dataset.i][el.dataset.de] = el.value; })); $$("[data-de]", root).forEach((el) => (el.onchange = commitEnv));
  $$("[data-dedel]", root).forEach((b) => (b.onclick = async () => { app.cfg.default_env.splice(+b.dataset.dedel, 1); await commitEnv(); renderSheetKeepScroll(); }));
  const ea = $("#denv-add"); ea && (ea.onclick = () => { (app.cfg.default_env ||= []).push({ name: "", value: "" }); renderSheetKeepScroll(); });
  const abkPick = $("#abk-pick"); abkPick && (abkPick.onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (!path) return;
    await cfgSet({ auto_backup_dir: path });
    renderSheetKeepScroll();
    toast(t("toast.saved"));
  }));
  const abkClear = $("#abk-clear"); abkClear && (abkClear.onclick = () => run(async () => {
    await cfgSet({ auto_backup_dir: null });
    renderSheetKeepScroll();
    toast(t("toast.saved"));
  }));
  const abkRun = $("#abk-run"); abkRun && (abkRun.onclick = () => run(async () => {
    abkRun.disabled = true;
    try {
      const report = await invoke("backup_run_now");
      app.cfg.auto_backup_last = report.createdAt;
      renderSheetKeepScroll();
      toast(L("Sauvegarde terminée : {games} jeux, {files} fichiers.", "Backup finished: {games} games, {files} files.").replace("{games}", report.games).replace("{files}", report.files));
    } finally { abkRun.disabled = false; }
  }));
  const sysdepRefresh = $("#sysdep-refresh"); sysdepRefresh && (sysdepRefresh.onclick = () => run(loadSystemDeps));
  if ($("#sysdeps-box")) { paintSysdeps(); if (!app.sysdeps) loadSystemDeps(); }
  const pickRoot = $("#sv-pick-root"); pickRoot && (pickRoot.onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (!path) return;
    await cfgSet({ save_root: path });
    renderSheetKeepScroll();
    toast(t("toast.saved"));
  }));
  const clearRoot = $("#sv-clear-root"); clearRoot && (clearRoot.onclick = () => run(async () => {
    await cfgSet({ save_root: null });
    renderSheetKeepScroll();
    toast(t("toast.saved"));
  }));
  const svLoad = $("#sv-restore-load"); svLoad && (svLoad.onclick = () => run(async () => {
    const id = $("#sv-restore-game")?.value;
    const box = $("#sv-backups");
    if (!id || !box) return;
    box.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`;
    $("#sv-preview").innerHTML = "";
    const entries = await invoke("ludusavi_backups", { id });
    app.svBackups = { id, entries };
    renderSaveBackups();
  }));
  const dbgShow = $("#dbg-show"); dbgShow && (dbgShow.onclick = () => {
    const text = debugLogText();
    modal(`<h2>${esc(t("debug.log"))}</h2><pre class="logbox">${esc(text || t("debug.empty"))}</pre><div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  });
  const dbgCopy = $("#dbg-copy"); dbgCopy && (dbgCopy.onclick = () => {
    navigator.clipboard?.writeText(debugLogText()).then(() => toast(t("debug.copied"))).catch((error) => toast(String(error), true));
  });
  const dbgClear = $("#dbg-clear"); dbgClear && (dbgClear.onclick = () => {
    app.debugErrors.length = 0;
    toast(t("debug.clear"));
  });
  const wrappedOpen = $("#wrapped-open"); wrappedOpen && (wrappedOpen.onclick = () => run(openWrapped));
  const rr = $("#rt-redo"); rr && (rr.onclick = () => run(async () => { app.runtimes = await invoke("list_runtimes"); renderSheetKeepScroll(); }));
  const refreshDisk = async () => { const dg = $("#disk-go"); if (dg) dg.click(); };
  const bindMaint = () => {
    const box = $("#maint"); if (!box) return;
    $$("[data-maint-prefix]", box).forEach((b) => (b.onclick = () => {
      const entry = (app.maintReport?.prefixes || []).find((p) => p.path === b.dataset.maintPrefix) || { path: b.dataset.maintPrefix, human: "", bytes: 0, ageDays: 0 };
      orphanConfirmModal(L("Supprimer le préfixe orphelin", "Delete orphan prefix"), [entry], refreshDisk);
    }));
    const cleanOld = $("#maint-clean-old", box);
    cleanOld && (cleanOld.onclick = () => {
      const olds = (app.maintReport?.prefixes || []).filter((p) => p.old);
      if (olds.length) orphanConfirmModal(L("Nettoyer les vieux préfixes orphelins", "Clean up old orphan prefixes"), olds, refreshDisk);
    });
    $$("[data-maint-cache]", box).forEach((b) => (b.onclick = () => run(async () => {
      if (!confirm(t("maint.confirmCache"))) return;
      await invoke("maintenance_clear_cache", { id: b.dataset.maintCache });
      await loadMaint();
      toast(t("maint.cleared"));
    })));
    $$("[data-maint-verify]", box).forEach((b) => (b.onclick = () => run(async () => {
      maintCheckModal(await invoke("game_verify", { id: b.dataset.maintVerify }));
    })));
  };
  const loadMaint = async () => {
    const box = $("#maint"); if (!box) return;
    const report = await invoke("maintenance_report");
    app.maintReport = report;
    box.innerHTML = renderMaintenance(report);
    bindMaint();
  };
  const dg = $("#disk-go"); dg && (dg.onclick = () => run(async () => {
    dg.disabled = true; dg.textContent = t("log.loading");
    try {
      const [d] = await Promise.all([invoke("disk_report"), loadMaint()]), m = Math.max(1, ...d.rows.map((r) => r.bytes));
      $("#disk").innerHTML = `<div class="kv"><span>Total</span><b>${esc(d.human)}</b></div>` + d.rows.map((r) => `<div class="drow"><div><b>${esc(r.label)}</b><small>${esc(r.detail || r.path)}</small></div><i style="width:${(r.bytes / m) * 140}px"></i><span>${esc(r.human)}</span><button class="ib sm" data-open="${esc(r.path)}">${ic("folder")}</button></div>`).join("");
    } finally { dg.disabled = false; dg.textContent = L("Analyser", "Analyze"); }
  }));
  const refreshExtensionData = async () => {
    const data = await invoke("bootstrap_data");
    app.data.extensions = data.extensions || [];
    app.data.searchSites = data.searchSites || [];
    if (Array.isArray(data.themes)) app.data.themes = data.themes;
    if (Array.isArray(data.languages)) app.data.languages = data.languages;
    applySettings();
  };
  const loadDuplicates = async () => {
    const box = $("#dups"); if (!box) return;
    const groups = await invoke("duplicate_games");
    box.innerHTML = renderDuplicates(groups);
    $$("[data-dup-merge]", box).forEach((button) => (button.onclick = () => run(async () => {
      const group = groups[Number(button.dataset.dupMerge)];
      if (!group || group.games.length < 2) return;
      const select = Array.from(box.querySelectorAll("[data-dup-keep]")).find((el) => el.dataset.dupKeep === button.dataset.dupMerge);
      const keepId = select?.value || group.games[0].id;
      const keepName = group.games.find((game) => game.id === keepId)?.name || keepId;
      const others = group.games.filter((game) => game.id !== keepId);
      if (!others.length) return;
      const question = t("maint.mergeConfirm", { remove: others.map((game) => game.name).join(", "), keep: keepName });
      if (!confirm(question)) return;
      button.disabled = true;
      try {
        for (const other of others) await invoke("merge_games", { keepId, removeId: other.id });
      } finally { button.disabled = false; }
      app.data = await invoke("reload_library");
      app.cfg = Object.assign({}, await invoke("get_settings_raw"));
      setRunning(app.data.running);
      applySettings();
      renderAll();
      toast(t("maint.merged"));
    })));
  };
  if ($("#dups")) run(loadDuplicates);
  const extAdd = $("#ext-add");
  extAdd && (extAdd.onclick = () => run(async () => {
    const url = $("#ext-url").value.trim();
    if (!url) return toast(t("ext.urlRequired"), true);
    extAdd.disabled = true;
    try {
      app.data.extensions = await invoke("extensions_add", { url });
      await refreshExtensionData();
      renderSheetKeepScroll();
      toast(t("ext.added"));
    } finally { extAdd.disabled = false; }
  }));
  $$("[data-ext-refresh]", root).forEach((button) => (button.onclick = () => run(async () => {
    button.disabled = true;
    try {
      app.data.extensions = await invoke("extensions_refresh", { url: button.dataset.extRefresh });
      await refreshExtensionData();
      renderSheetKeepScroll();
      toast(t("ext.refreshed"));
    } finally { button.disabled = false; }
  })));
  $$("[data-ext-remove]", root).forEach((button) => (button.onclick = () => run(async () => {
    if (!confirm(t("ext.removeConfirm"))) return;
    app.data.extensions = await invoke("extensions_remove", { url: button.dataset.extRemove });
    await refreshExtensionData();
    renderSheetKeepScroll();
    toast(t("ext.removed"));
  })));
  $$("[data-ext-site]", root).forEach((box) => (box.onchange = () => run(async () => {
    app.data.extensions = await invoke("extensions_site_enabled", { uid: box.dataset.extSite, enabled: box.checked });
    await refreshExtensionData();
    renderSheetKeepScroll();
  })));
  $$("[data-ext-test]", root).forEach((button) => (button.onclick = () => run(async () => {
    const out = Array.from(root.querySelectorAll("[data-ext-test-out]")).find((el) => el.dataset.extTestOut === button.dataset.extTest);
    button.disabled = true;
    if (out) { out.textContent = t("ext.testing"); out.classList.remove("bad"); }
    try {
      const result = await invoke("extensions_test_site", { uid: button.dataset.extTest });
      if (out) {
        out.textContent = result.ok ? t("ext.testOk", { n: result.hits }) : result.message;
        out.classList.toggle("bad", !result.ok);
      }
      if (result.ok) toast(t("ext.testOk", { n: result.hits })); else toast(result.message, true);
    } finally { button.disabled = false; }
  })));
  const extImport = $("#ext-import");
  extImport && (extImport.onclick = () => run(async () => {
    extImport.disabled = true;
    try {
      const statuses = await invoke("extensions_import_file");
      if (!statuses) return;
      app.data.extensions = statuses;
      await refreshExtensionData();
      renderSheetKeepScroll();
      toast(t("ext.imported"));
    } finally { extImport.disabled = false; }
  }));
  const doctorQuick = $("#doctor-quick"); doctorQuick && (doctorQuick.onclick = () => run(async () => {
    doctorQuick.disabled = true;
    try {
      const report = await invoke("doctor_report");
      const path = await invoke("save_doctor_report", { report: JSON.stringify(report, null, 2) });
      if (path) toast(t("toast.saved"));
    } finally { doctorQuick.disabled = false; }
  }));
  const doctorRun = $("#doctor-run"); doctorRun && (doctorRun.onclick = () => run(async () => {
    doctorRun.disabled = true;
    try {
      app.doctor = await invoke("doctor_report");
      $("#doctor-out").textContent = JSON.stringify(app.doctor, null, 2);
      $("#doctor-copy").disabled = false;
      $("#doctor-save").disabled = false;
    } finally { doctorRun.disabled = false; }
  }));
  const doctorCopy = $("#doctor-copy"); doctorCopy && (doctorCopy.onclick = () => {
    if (!app.doctor) return;
    navigator.clipboard?.writeText(JSON.stringify(app.doctor, null, 2)).catch(() => {});
    toast(t("pv.copied"));
  });
  const doctorSave = $("#doctor-save"); doctorSave && (doctorSave.onclick = () => run(async () => {
    if (!app.doctor) return;
    const path = await invoke("save_doctor_report", { report: JSON.stringify(app.doctor, null, 2) });
    if (path) toast(t("toast.saved"));
  }));
  const pfBundle = $("#pf-bundle"); pfBundle && (pfBundle.onclick = () => run(async () => {
    const path = await invoke("pick_migration_export_path");
    if (!path) return;
    const report = await invoke("export_migration_bundle", { path });
    toast(L("Migration et diagnostic exportés : {games} jeux.", "Migration and diagnostics exported: {games} games.").replace("{games}", report.games));
  }));
  const pfBundleImport = $("#pf-bundle-import"); pfBundleImport && (pfBundleImport.onclick = () => run(async () => {
    const path = await invoke("pick_migration_import_path");
    if (!path) return;
    const report = await invoke("import_migration_bundle", { path });
    app.data = await invoke("reload_library");
    setRunning(app.data.running);
    app.cfg = Object.assign({}, await invoke("get_settings_raw"));
    applySettings();
    renderAll();
    toast(L("Migration importée : {matched} jeux reconnus.", "Migration imported: {matched} games matched.").replace("{matched}", report.matched));
  }));
  const pfExport = $("#pf-export"); pfExport && (pfExport.onclick = () => run(async () => {
    const path = await invoke("pick_profile_export_path");
    if (!path) return;
    const report = await invoke("export_profile", { path });
    toast(L("Profil exporté : {games} jeux.", "Profile exported: {games} games.").replace("{games}", report.games));
  }));
  const pfImport = $("#pf-import"); pfImport && (pfImport.onclick = () => run(profileImportModal));
  const au = $("#ab-upd"); au && (au.onclick = updatesModal);
  const ar = $("#ab-reload"); ar && (ar.onclick = () => run(async () => { app.data = await invoke("reload_library"); setRunning(app.data.running); app.cfg = Object.assign({}, await invoke("get_settings_raw")); applySettings(); renderAll(); toast(t("toast.saved")); }));
  const ag = $("#ab-guide"); ag && (ag.onclick = onboardingModal);
}
