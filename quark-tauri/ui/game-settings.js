"use strict";
// Réglages d'un jeu : modale refondue, état local typé et recherche en direct.
// Les composants sont des fonctions pures qui renvoient du HTML ; la délégation
// d'événements sur #modal garde un seul point d'entrée.

function gameSettingsModal() { return QuarkGameSettings.open(); }

const QuarkGameSettings = (() => {
  const tabs = () => [
    ["compatibility", "wine", L("Compatibilité", "Compatibility")],
    ["graphics", "scaling", L("Graphiques et gamescope", "Graphics & Gamescope")],
    ["performance", "gauge", L("Performances et outils", "Performance & Tools")],
    ["mangohud", "activity", "MangoHud"],
    ["launch", "play", L("Lancement et scripts", "Launch & Scripts")],
    ["saves", "database", t("gs.savesTab")],
    ["data", "database", L("Données et mods", "Data & Mods")],
    ["dll", "settings", t("x.dll")],
  ];
  /** Un interrupteur par backend : les trois sont indépendants. */
  const wineSyncDefaults = () => ({ esync: false, fsync: false, ntsync: false });
  const wineSyncValue = (raw) => {
    const value = raw?.launch?.wine_sync;
    if (value && typeof value === "object") return { ...wineSyncDefaults(), ...value };
    const legacy = String(value || "");
    return { esync: legacy === "esync", fsync: legacy === "fsync", ntsync: legacy === "ntsync" };
  };
  const MANGO_TOGGLES = [
    ["fps", "FPS"], ["frame_time", L("Temps par image", "Frame time")],
    ["gpu_stats", L("Charge GPU", "GPU load")], ["cpu_stats", L("Charge CPU", "CPU load")],
    ["gpu_temp", L("Température GPU", "GPU temperature")], ["cpu_temp", L("Température CPU", "CPU temperature")],
    ["gpu_load", L("Détail GPU", "GPU details")], ["cpu_load", L("Détail CPU", "CPU details")],
    ["ram", "RAM"], ["vram", "VRAM"], ["battery", L("Batterie", "Battery")],
    ["network", L("Réseau", "Network")], ["fan", L("Ventilateur", "Fan")],
    ["resolution", L("Résolution", "Resolution")], ["engine", L("Moteur", "Engine")],
    ["api", "API"], ["refresh_rate", L("Fréquence d'écran", "Refresh rate")],
    ["gpu_name", L("Nom du GPU", "GPU name")], ["vulkan_driver", L("Pilote Vulkan", "Vulkan driver")],
    ["wine", "Wine"],
  ];
  const MANGO_POSITIONS = [["top-left", L("Haut gauche", "Top left")], ["top-center", L("Haut centre", "Top center")], ["top-right", L("Haut droite", "Top right")], ["bottom-left", L("Bas gauche", "Bottom left")], ["bottom-center", L("Bas centre", "Bottom center")], ["bottom-right", L("Bas droite", "Bottom right")]];
  const MANGO_PRESETS = {
    minimal: { fps: true, gpu_stats: true, cpu_stats: true, gpu_temp: true, cpu_temp: true, frame_time: false, gpu_load: false, cpu_load: false, ram: false, vram: false, battery: false, network: false, fan: false, resolution: false, engine: false, api: false, refresh_rate: false, gpu_name: false, vulkan_driver: false, wine: false },
    detailed: { fps: true, gpu_stats: true, cpu_stats: true, gpu_temp: true, cpu_temp: true, frame_time: true, gpu_load: true, cpu_load: true, ram: true, vram: true, battery: true, network: true, fan: true, resolution: true, engine: true, api: true, refresh_rate: true, gpu_name: true, vulkan_driver: true, wine: false },
    performance: { fps: true, gpu_stats: true, cpu_stats: true, gpu_temp: false, cpu_temp: false, frame_time: true, gpu_load: true, cpu_load: true, ram: true, vram: true, battery: false, network: false, fan: false, resolution: false, engine: true, api: false, refresh_rate: true, gpu_name: false, vulkan_driver: false, wine: false },
  };
  const ON = () => L("Activé", "On");
  const OFF = () => L("Désactivé", "Off");
  const UNSAVED = () => L("Modifications non enregistrées", "Unsaved changes");
  const SAVE_CHANGES = () => L("Enregistrer les modifications", "Save Changes");
  const SAVING = () => L("Enregistrement…", "Saving…");
  const KEEP_EDITING = () => L("Continuer la saisie", "Keep editing");
  const DISCARD = () => L("Fermer sans enregistrer", "Discard changes");
  const DISCARD_BODY = () => L("Des modifications ne sont pas enregistrées. Les fermer ?", "You have unsaved changes. Discard them?");

  /**
   * État local de la modale, aligné sur les champs du cœur.
   * @typedef {Object} GameSettings
   * @property {string} name
   * @property {string} exe
   * @property {string} args
   * @property {{mode:string, runtime?:string}} proton
   * @property {string|null} prefix
   * @property {string} anticheat
   * @property {boolean} umu
   * @property {string} umu_game_id
   * @property {boolean} proton_log
   * @property {Object} launch
   * @property {Array<{name:string,value:string}>} env
   * @property {number|null} steam_app_id
   * @property {number|null} sgdb_id
   * @property {number|null} rawg_id
   * @property {number|null} igdb_id
   * @property {string|null} dll_source
   * @property {string[]} tabs
   * @property {{thunderstore:string,gamebanana:string,nexus:string}} mod_sources
   */
  /** @type {null | {id:string, raw:GameSettings, initialProton:string, original:string, tab:string, runtimes:any[], compat:any, ratioLocked:boolean, ratio:number, dirty:boolean, dll:{folder:string, rows:any[]|null, busy:boolean, error:string}}} */
  let s = null;

  const card = (title, hint, body) => `<section class="gs-card">
    <header class="gs-card-head"><h3>${esc(title)}</h3>${hint ? `<p>${esc(hint)}</p>` : ""}</header>
    ${body}
  </section>`;

  const fieldPath = (control) => /data-gs-field="([^"]+)"/.exec(control)?.[1] || "";
  const hasDefault = (path) => !!path && getPath(s.raw.quarkDefaults || {}, path) !== undefined;
  const resetButton = (path) => hasDefault(path) ? `<button type="button" class="gs-reset" data-gs-default="${esc(path)}" title="${esc(t("x.useDefault"))}" aria-label="${esc(t("x.useDefault"))}">${ic("refresh")}</button>` : "";
  const resetText = (path) => hasDefault(path) ? `<button type="button" class="gs-reset-text" data-gs-default="${esc(path)}">${ic("refresh")}${esc(t("x.useDefault"))}</button>` : "";

  const field = (label, control, search, hint = "", defaultPath = "") => `<div class="gs-field" data-gs-item data-gs-search="${esc(search)}">
    <span class="gs-label">${esc(label)}${resetButton(defaultPath || fieldPath(control))}</span>
    ${hint ? `<p class="gs-hint">${esc(hint)}</p>` : ""}
    ${control}
  </div>`;

  const textInput = (path, value, placeholder = "", extra = "") =>
    `<input type="text" data-gs-field="${path}" value="${esc(value ?? "")}" placeholder="${esc(placeholder)}" ${extra}>`;

  const switchLabel = (checked) => `<i class="gs-track"></i><em>${esc(checked ? ON() : OFF())}</em>`;

  const tile = (path, icon, label, search, sub = "") => {
    const checked = !!getPath(s.raw, path);
    return `<label class="gs-tile" data-gs-item data-gs-search="${esc(search)}">
      <span class="gs-tile-title">${ic(icon)}<span class="gs-tile-name"><b>${esc(label)}</b>${sub ? `<small>${esc(sub)}</small>` : ""}</span>${resetButton(path)}</span>
      <span class="gs-switch"><input type="checkbox" data-gs-field="${path}" ${checked ? "checked" : ""}>${switchLabel(checked)}</span>
    </label>`;
  };

  const inlineSwitch = (path, label, search) => {
    const checked = !!getPath(s.raw, path);
    return `<label class="gs-switch gs-switch-row" data-gs-item data-gs-search="${esc(search)}">
      <input type="checkbox" data-gs-field="${path}" ${checked ? "checked" : ""}>${switchLabel(checked)}<b>${esc(label)}</b>
    </label>`;
  };

  function protonChoice() {
    const proton = s.raw.proton || { mode: "default" };
    return proton.mode === "runtime" ? proton.runtime : proton.mode === "native" ? "native" : "default";
  }

  function protonLabel(value = protonChoice()) {
    if (s.compat?.selected && value === s.initialProton) return s.compat.selected;
    if (value === "default") return L("Auto", "Auto");
    if (value === "native") return t("launch.native");
    return s.runtimes.find((runtime) => runtime.key === value)?.name || value;
  }

  function protonOptions() {
    return [["default", L("Auto", "Auto")], ["native", t("launch.native")], ...s.runtimes.map((runtime) => [runtime.key, runtime.version ? `${runtime.name} · ${runtime.version}` : runtime.name])]
      .map(([value, label]) => `<option value="${esc(value)}" ${value === protonChoice() ? "selected" : ""}>${esc(label)}</option>`).join("");
  }

  function envRows() {
    return (s.raw.env || []).map((variable, index) => ({ variable, index }))
      .filter(({ variable }) => variable.name !== "WINEDLLOVERRIDES")
      .map(({ variable, index }) => `<div class="gs-env-row" data-gs-item data-gs-search="${esc(`variable ${variable.name} ${variable.value}`)}">
        <input type="text" data-gs-env="name" data-i="${index}" value="${esc(variable.name)}" placeholder="NAME">
        <input type="text" data-gs-env="value" data-i="${index}" value="${esc(variable.value)}" placeholder="value">
        <button type="button" class="gs-icon-btn" data-gs-action="env-del" data-i="${index}" title="${esc(L("Supprimer", "Remove"))}">${ic("x")}</button>
      </div>`).join("") || `<p class="gs-muted">${esc(t("x.noEnv"))}</p>`;
  }

  function tabIds() {
    const list = Array.isArray(s.raw.tabs) ? s.raw.tabs : [];
    return list.length ? list : DETAIL_TABS.map(([id]) => id);
  }

  // ---------- panneaux ----------
  function CompatibilityCard() {
    const compat = protonLabel();
    return `${card(L("Compatibilité et environnement", "Compatibility & Environment"), "",
      field(L("Version de Proton", "Proton Version"), `<div class="gs-inline">
          <select id="gs-proton" data-gs-proton>${protonOptions()}</select>
          <button type="button" class="gs-badge" id="gs-compat" data-gs-action="compat">${ic("circle-help")}<span>${esc(L("Infos de compatibilité :", "Compatibility info:"))} ${esc(compat)}</span></button>
        </div>`, "proton version runtime compatibility", "", "proton")
      + field(L("Chemin du préfixe", "Prefix Path"), `<div class="gs-inline">
          <input type="text" id="gs-prefix" data-gs-field="prefix" data-gs-nullable value="${esc(s.raw.prefix ?? "")}" placeholder="${esc(t("launch.automatic"))}">
          <button type="button" class="gs-icon-btn" data-gs-action="pick-prefix" title="${esc(L("Choisir un dossier", "Choose a folder"))}">${ic("folder")}</button>
          <button type="button" class="gs-icon-btn" data-gs-action="open-prefix" title="${esc(t("detail.openFolder"))}">${ic("ext")}</button>
          <button type="button" class="btn sec sm" data-gs-action="clear-prefix">${esc(t("launch.automatic"))}</button>
        </div>`, "prefix prefix path wine proton folder")
      + field(L("Anti-triche", "Anti-cheat"), `<select data-gs-field="anticheat">${ANTICHEAT.map(([value, label]) => `<option value="${value}" ${s.raw.anticheat === value ? "selected" : ""}>${esc(label)}</option>`).join("")}</select>`, "anticheat battle eye easy anti cheat battleye eac")
      + field(L("Compatibilité umu", "umu Compatibility"), `<div class="gs-inline gs-umu">
          ${inlineSwitch("umu", L("Activer umu", "Enable umu"), "umu enable compatibility")}
          <input type="text" id="gs-umu-id" data-gs-field="umu_game_id" value="${esc(s.raw.umu_game_id ?? "")}" placeholder="umu GAMEID">
        </div>`, "umu gameid compatibility launcher")
    )}
    ${card(t("x.env"), `${L("Variables passées au jeu avant Proton.", "Variables passed to the game before Proton.")} ${new Set(s.raw.quarkInherited || []).has("env") ? t("x.envInherited") : t("x.envCustom")}`,
      `<div class="gs-card-tools">${resetText("env")}</div>
       <div class="gs-env-list" id="gs-env-list">${envRows()}</div>
       <button type="button" class="btn sec sm" data-gs-action="env-add">${ic("plus")}${esc(t("x.addVar"))}</button>`
    )}`;
  }

  function GamescopeCard() {
    const checked = !!s.raw.launch?.gamescope;
    return `${card(L("Gamescope et affichage", "Gamescope & Display"), "",
      `<div class="gs-field" data-gs-item data-gs-search="gamescope enable display composer">
        <span class="gs-switch-line"><span class="gs-switch gs-switch-row"><input type="checkbox" data-gs-field="launch.gamescope" ${checked ? "checked" : ""}>${switchLabel(checked)}<b>${esc(L("Activer Gamescope", "Enable Gamescope"))}</b></span>${resetButton("launch.gamescope")}</span>
      </div>
      <div class="gs-res" data-gs-gsdep>
        <div class="gs-res-grid">
          <div class="gs-small-field"><span>${esc(L("Largeur", "Width"))}${resetButton("launch.gamescope_width")}</span><input type="text" id="gs-width" data-gs-field="launch.gamescope_width" data-gs-num data-gs-dim="w" value="${s.raw.launch?.gamescope_width ?? 1920}"></div>
          <button type="button" class="gs-lock" id="gs-ratio" data-gs-action="ratio" title="${esc(L("Verrouiller le ratio", "Lock the ratio"))}">${ic("lock")}</button>
          <div class="gs-small-field"><span>${esc(L("Hauteur", "Height"))}${resetButton("launch.gamescope_height")}</span><input type="text" id="gs-height" data-gs-field="launch.gamescope_height" data-gs-num value="${s.raw.launch?.gamescope_height ?? 1080}"></div>
          <div class="gs-small-field"><span>${esc(L("Limite d'images (FPS)", "Framerate Limit (FPS)"))}${resetButton("launch.gamescope_fps")}</span><input type="text" data-gs-field="launch.gamescope_fps" data-gs-num value="${s.raw.launch?.gamescope_fps ?? 0}"></div>
        </div>
      </div>
      <div class="gs-presets" data-gs-item data-gs-search="quick presets deck 40 hz 90 hdr vrr">
        <span class="gs-label">${esc(L("Préréglages rapides", "Quick Presets"))}</span>
        <div class="gs-preset-row">
          <button type="button" class="gs-preset" data-gs-preset="deck">Deck 1280×800</button>
          <button type="button" class="gs-preset" data-gs-preset="40">40 Hz</button>
          <button type="button" class="gs-preset" data-gs-preset="90">90 Hz</button>
          <button type="button" class="gs-preset" data-gs-preset="hdr">HDR</button>
          <button type="button" class="gs-preset" data-gs-preset="vrr">VRR</button>
        </div>
      </div>
      <div class="gs-toggle-row" data-gs-gsdep>
        <span class="gs-toggle">${inlineSwitch("launch.gamescope_hdr", "HDR", "hdr gamescope")}${resetButton("launch.gamescope_hdr")}</span>
        <span class="gs-toggle">${inlineSwitch("launch.gamescope_vrr", "VRR", "vrr adaptive sync gamescope")}${resetButton("launch.gamescope_vrr")}</span>
        <span class="gs-toggle">${inlineSwitch("launch.gamescope_fsr", "FSR", "fsr upscaling gamescope")}${resetButton("launch.gamescope_fsr")}</span>
      </div>`, "gamescope resolution framerate display hdr vrr fsr")}`;
  }

  function PerformanceCard() {
    return `${card(L("Performances et optimisation", "Performance & Optimization"), "",
      `<div class="gs-tile-grid">
        ${tile("launch.gamemode", "gamepad", "GameMode", "gamemode performance cpu governour")}
        ${tile("launch.prime", "monitor", "PRIME", "prime dedicated gpu nvidia optimus", L("GPU dédiée", "Dedicated GPU"))}
        ${tile("proton_log", "log", "PROTON_LOG", "proton log journal debugging")}
      </div>`)}
    ${card(L("Synchronisation Wine", "Wine sync"), L("Chaque interrupteur est indépendant : active plusieurs backends, un seul, ou aucun. Aucun backend laisse Proton choisir ; NTSYNC demande Linux 6.10 ou plus.", "Each switch is independent: enable several backends, one, or none. None lets Proton choose; NTSYNC needs Linux 6.10 or later."),
      `<div class="gs-card-tools">${resetText("launch.wine_sync")}</div>
      <div class="gs-tile-grid gs-sync-grid" role="group" aria-label="${esc(L("Synchronisation Wine", "Wine sync"))}">
        ${tile("launch.wine_sync.esync", "wine", "ESYNC", "wine sync esync", L("Rapide, historique", "Fast, legacy"))}
        ${tile("launch.wine_sync.fsync", "wine", "FSYNC", "wine sync fsync", L("Synchronisation par fichier", "File-based sync"))}
        ${tile("launch.wine_sync.ntsync", "wine", "NTSYNC", "wine sync ntsync", L("Noyau Linux 6.10+", "Linux kernel 6.10+"))}
      </div>
      <p class="gs-hint">${esc(L("Aucun interrupteur = Auto (recommandé).", "No switch = Auto (recommended)."))}</p>`)}`;
  }

  function MangoHudCard() {
    const options = s.raw.launch?.mangohud_options || {};
    const enabled = !!s.raw.launch?.mangohud;
    const config = mangoConfigPreview(options);
    return `${card("MangoHud", L("Surcouche de mesures pour Vulkan/OpenGL. Le paquet mangohud doit être installé.", "Performance overlay for Vulkan/OpenGL. The mangohud package must be installed."),
      `<div class="gs-field" data-gs-item data-gs-search="mangohud enable overlay mesure fps">
        <span class="gs-switch-line"><span class="gs-switch gs-switch-row"><input type="checkbox" data-gs-field="launch.mangohud" ${enabled ? "checked" : ""}>${switchLabel(enabled)}<b>${esc(L("Activer MangoHud", "Enable MangoHud"))}</b></span>${resetButton("launch.mangohud")}</span>
      </div>
      <div class="gs-presets" data-gs-item data-gs-search="mangohud preset minimal detailed performance">
        <span class="gs-label">${esc(L("Préréglages", "Presets"))}</span>
        <div class="gs-preset-row">
          <button type="button" class="gs-preset" data-gs-mh-preset="minimal">${esc(L("Minimal", "Minimal"))}</button>
          <button type="button" class="gs-preset" data-gs-mh-preset="detailed">${esc(L("Détaillé", "Detailed"))}</button>
          <button type="button" class="gs-preset" data-gs-mh-preset="performance">${esc(L("Performance", "Performance"))}</button>
        </div>
      </div>
      <div class="gs-mh-grid">
        ${field(L("Position", "Position"), `<select data-gs-field="launch.mangohud_options.position">${MANGO_POSITIONS.map(([value, label]) => `<option value="${value}" ${(options.position || "top-left") === value ? "selected" : ""}>${esc(label)}</option>`).join("")}</select>`, "mangohud position emplacement")}
        ${field(L("Taille de police", "Font size"), `<input type="number" min="8" max="72" data-gs-field="launch.mangohud_options.font_size" data-gs-num value="${Number(options.font_size ?? 20)}">`, "mangohud font size police")}
        ${field(L("Opacité du fond (%)", "Background opacity (%)"), `<input type="number" min="0" max="100" data-gs-field="launch.mangohud_options.background_alpha" data-gs-num value="${Number(options.background_alpha ?? 40)}">`, "mangohud background alpha opacite")}
        ${field(L("Touche d'affichage", "Toggle key"), `<input type="text" data-gs-field="launch.mangohud_options.toggle_key" value="${esc(options.toggle_key ?? "F12")}" placeholder="F12">`, "mangohud toggle key raccourci")}
        ${field(L("Limite d'images affichée", "Displayed FPS limit"), `<input type="number" min="0" max="1000" data-gs-field="launch.mangohud_options.fps_limit" data-gs-num value="${Number(options.fps_limit ?? 0)}">`, "mangohud fps limit")}
        ${field(L("Couleur des FPS", "FPS color"), `<input type="text" data-gs-field="launch.mangohud_options.fps_color" value="${esc(options.fps_color ?? "")}" placeholder="#00ff00">`, "mangohud couleur fps color")}
      </div>
      <div class="gs-tile-grid gs-mh-toggles">${MANGO_TOGGLES.map(([key, label]) => tile(`launch.mangohud_options.${key}`, "activity", label, `mangohud ${key} ${label}`)).join("")}</div>
      <div class="gs-field" data-gs-item data-gs-search="mangohud config preview">
        <span class="gs-label">MANGOHUD_CONFIG</span>
        <code class="gs-config" id="gs-mh-preview">${esc(config || L("Valeurs par défaut de MangoHud", "MangoHud defaults"))}</code>
      </div>`)}`;
  }

  function mangoConfigPreview(options) {
    const parts = [];
    if (options.position) parts.push(`position=${options.position}`);
    if (Number(options.font_size) > 0) parts.push(`font_size=${Math.max(8, Math.min(72, Number(options.font_size)))}`);
    const alpha = Number(options.background_alpha);
    if (alpha > 0) parts.push(`background_alpha=${(Math.min(100, alpha) / 100).toFixed(2)}`);
    const key = String(options.toggle_key || "").trim();
    if (key) parts.push(`toggle_hud=${key}`);
    for (const [field, configKey] of [["fps", "fps"], ["frame_time", "frame_timing"], ["gpu_stats", "gpu_stats"], ["cpu_stats", "cpu_stats"], ["gpu_temp", "gpu_temp"], ["cpu_temp", "cpu_temp"], ["gpu_load", "gpu_load"], ["cpu_load", "cpu_load"], ["ram", "ram"], ["vram", "vram"], ["battery", "battery"], ["network", "network"], ["fan", "fan"], ["resolution", "resolution"], ["engine", "engine"], ["api", "api"], ["refresh_rate", "refresh_rate"], ["gpu_name", "gpu_name"], ["vulkan_driver", "vulkan_driver"], ["wine", "wine"]]) {
      if (options[field]) parts.push(configKey);
    }
    if (Number(options.fps_limit) > 0) parts.push(`fps_limit=${Math.max(1, Math.min(1000, Number(options.fps_limit)))}`);
    if (/^#[0-9a-f]{6}$/i.test(String(options.fps_color || ""))) parts.push(`fps_color=${options.fps_color}`);
    return parts.join(",");
  }

  function LaunchCommandsCard() {
    return `${card(L("Jeu", "Game"), "",
      field(t("add.name"), textInput("name", s.raw.name, t("add.name")), "name game title")
      + field(t("add.exe"), `<div class="gs-inline"><input type="text" id="gs-exe" data-gs-field="exe" value="${esc(s.raw.exe ?? "")}"><button type="button" class="gs-icon-btn" data-gs-action="pick-exe" title="${esc(t("add.browse"))}">${ic("folder")}</button></div>`, "exe executable binary path")
      + field(t("add.args"), textInput("args", s.raw.args, t("add.args")), "arguments args command line")
    )}
    ${card(L("Arguments et commandes de lancement", "Launch Arguments & Commands"), "",
      field(L("Commande wrapper", "Wrapper command"), textInput("launch.wrapper", s.raw.launch?.wrapper, "wrapper %command%"), "wrapper command steam %command%")
      + field(L("Script avant lancement", "Pre-launch script"), textInput("launch.pre_launch_script", s.raw.launch?.pre_launch_script, "setxkbmap fr"), "pre launch script setxkbmap keyboard", L("Exécuté avant le jeu, par exemple setxkbmap fr.", "Runs before the game, for example setxkbmap fr."))
      + `<div class="gs-inline gs-keyboard" data-gs-item data-gs-search="keyboard qwerty azerty setxkbmap">
          <button type="button" class="btn sec sm" data-gs-action="pre" data-value="setxkbmap us">${esc(L("Clavier US (QWERTY)", "US keyboard (QWERTY)"))}</button>
          <button type="button" class="btn sec sm" data-gs-action="pre" data-value="setxkbmap fr">${esc(L("Clavier FR (AZERTY)", "FR keyboard (AZERTY)"))}</button>
        </div>`)}`;
  }

  function metadataField(label, path, id, kind) {
    return field(label, `<div class="gs-inline">
      <input type="text" id="${id}" data-gs-field="${path}" data-gs-num data-gs-nullable value="${esc(s.raw[path] ?? "")}">
      ${kind ? `<button type="button" class="btn sec sm" data-gs-action="meta-search" data-gs-kind="${kind}">${ic("search")}${esc(kind === "steam" ? t("steam.search") : kind === "rawg" ? t("rawg.search") : t("igdb.search"))}</button>` : ""}
    </div>`, `${label} ${path} metadata identifier search`);
  }

  function DataModsCard() {
    return `${card(L("Métadonnées", "Metadata"), "",
      metadataField("Steam AppID", "steam_app_id", "gs-steam", "steam")
      + metadataField("SteamGridDB ID", "sgdb_id", "gs-sgdb", "")
      + metadataField("RAWG ID", "rawg_id", "gs-rawg", "rawg")
      + metadataField("IGDB ID", "igdb_id", "gs-igdb", "igdb")
      + `<div class="gs-meta-results" id="gs-meta-results"></div>`)}
    ${card(L("Onglets visibles", "Visible tabs"), L("Choisis les onglets visibles dans la fiche de ce jeu.", "Choose which tabs are visible on this game's page."),
      `<div class="gs-card-tools">${resetText("tabs")}</div>
      <div class="gs-chip-grid">${DETAIL_TABS.map(([id, key]) => `<label class="gs-chip-switch" data-gs-item data-gs-search="${esc(t(key))}">
        <input type="checkbox" data-gs-tab="${id}" ${tabIds().includes(id) ? "checked" : ""}><span>${esc(t(key))}</span>
      </label>`).join("")}</div>`)}
    ${card(L("Sources de mods", "Mod sources"), L("Laisse vide pour détecter automatiquement le jeu.", "Leave empty to detect the game automatically."),
      field("Thunderstore", textInput("mod_sources.thunderstore", s.raw.mod_sources?.thunderstore, "lethal-company"), "thunderstore mods source")
      + field("GameBanana", textInput("mod_sources.gamebanana", s.raw.mod_sources?.gamebanana, "ID numérique"), "gamebanana mods source id")
      + field("Nexus Mods", textInput("mod_sources.nexus", s.raw.mod_sources?.nexus, "skyrimspecialedition"), "nexus mods source"))}`;
  }

  // ---------- sauvegardes ----------
  function activeInstallation() {
    const list = Array.isArray(s.raw.installations) ? s.raw.installations : [];
    return list.find((item) => item.id === s.raw.active_installation)
      || list.find((item) => item.installed)
      || list[0] || null;
  }

  /// Seules les installations GOG et Epic ont une sauvegarde cloud.
  function saveProvider() {
    const provider = String(activeInstallation()?.provider || "");
    return provider === "gog" || provider === "epic" ? provider : "";
  }

  const savePath = () => activeInstallation()?.save_path || "";

  function saveSyncLabel(inst) {
    if (!inst?.last_synced) return "—";
    try { return new Date(inst.last_synced * 1000).toLocaleString(locale()); } catch { return "—"; }
  }

  function savesList() {
    const st = s.saves;
    if (st.busy) return `<p class="gs-muted">${esc(t("log.loading"))}</p>`;
    if (st.error) return `<p class="gs-error">${esc(st.error)}</p>`;
    if (!Array.isArray(st.entries)) return `<p class="gs-muted">${esc(t("saves.load"))}</p>`;
    if (!st.entries.length) return `<p class="gs-muted">${esc(t("saves.noBackups"))}</p>`;
    return `<div class="svlist">${st.entries.map((entry) => `<div class="svrow"><span class="svwhen"><b>${esc(svDate(entry.when))}</b><small>${esc(svBytes(entry.size))}${entry.locked ? " · " + esc(t("saves.locked")) : ""}</small></span><span class="svacts">
      <button type="button" class="btn sec sm" data-gs-action="saves-preview" data-id="${esc(entry.id)}" ${st.busy ? "disabled" : ""}>${esc(t("saves.preview"))}</button>
      <button type="button" class="btn sec sm" data-gs-action="saves-export" data-id="${esc(entry.id)}" ${st.busy ? "disabled" : ""}>${esc(t("saves.export"))}</button>
      <button type="button" class="btn sm" data-gs-action="saves-restore" data-id="${esc(entry.id)}" ${st.busy ? "disabled" : ""}>${esc(t("saves.restore"))}</button>
    </span></div>`).join("")}</div>`;
  }

  function saveCandidates() {
    const list = s.saves.candidates;
    if (!Array.isArray(list)) return "";
    if (!list.length) return `<p class="gs-muted">${esc(t("saves.detectNone"))}</p>`;
    const sources = { memory: "saves.detectMemory", preset: "saves.detectPreset", heuristic: "saves.detectHeuristic" };
    return `<div class="svlist gs-save-candidates">${list.map((candidate) => `<div class="svrow"><span class="svwhen"><b>${esc(t(sources[candidate.source] || candidate.source))}</b><small class="path">${esc(candidate.path)}</small></span><span class="svacts"><button type="button" class="btn sec sm" data-gs-action="saves-use" data-path="${esc(candidate.path)}">${esc(t("saves.detectUse"))}</button></span></div>`).join("")}</div>`;
  }

  function saveConflict() {
    if (!s.saves.conflict) return "";
    return `<div class="gs-save-conflict"><p class="gs-error">${esc(s.saves.conflict)}</p><div class="foot l">
      <button type="button" class="btn sec sm" data-gs-action="saves-conflict" data-choice="local">${esc(L("Garder le local", "Keep local"))}</button>
      <button type="button" class="btn sec sm" data-gs-action="saves-conflict" data-choice="cloud">${esc(L("Prendre le cloud", "Take cloud"))}</button>
      <button type="button" class="btn sec sm" data-gs-action="saves-conflict" data-choice="both">${esc(L("Garder les deux", "Keep both"))}</button>
    </div></div>`;
  }

  function SavesCard() {
    const root = (app.cfg.save_root || "").trim();
    const st = s.saves;
    const installed = !!app.data.ludusaviInstalled;
    return card(t("saves.title"), t("gs.savesLocalHint"),
      `<div class="kv"><span>${esc(t("gs.savesRoot"))}</span><b class="path">${esc(root || t("saves.disabled"))}</b></div>
      <div class="kv"><span>Ludusavi</span><b>${esc(installed ? t("saves.ludusaviDetected") : t("saves.ludusaviMissing"))}</b></div>
      <div class="foot l">
        <button type="button" class="btn sec sm" data-gs-action="saves-root">${ic("folder")}${esc(t("saves.pickFolder"))}</button>
        <button type="button" class="btn" data-gs-action="saves-backup" ${st.busy || !installed || !root ? "disabled" : ""}>${ic("database")}${esc(t("gs.savesBackupNow"))}</button>
        <button type="button" class="btn sec sm" data-gs-action="saves-refresh" ${st.busy ? "disabled" : ""}>${ic("refresh")}${esc(t("gs.savesRefresh"))}</button>
      </div>
      ${!installed ? `<p class="gs-hint">${esc(t("gs.savesUnavailable"))}</p>` : ""}
      ${savesList()}
      ${st.preview ? `<pre class="logbox gs-save-preview">${esc(st.preview)}</pre>` : ""}`);
  }

  function CloudSavesCard() {
    const inst = activeInstallation();
    const provider = saveProvider();
    if (!provider) return card(t("gs.savesCloudTitle"), "", `<p class="gs-muted">${esc(t("gs.savesCloudOnly"))}</p>`);
    const path = savePath();
    return card(t("gs.savesCloudTitle"), t("gs.savesCloudHint"),
      `<div class="kv"><span>${esc(provider === "gog" ? "GOG" : "Epic Games")}</span><b>${esc(inst?.label || provider)}</b></div>
      <div class="kv"><span>${esc(t("saves.currentPath"))}</span><b class="path">${esc(path || t("saves.notSet"))}</b></div>
      <div class="kv"><span>${esc(t("gs.savesLastSync"))}</span><b>${esc(saveSyncLabel(inst))}</b></div>
      <div class="foot l">
        <button type="button" class="btn sec sm" data-gs-action="saves-detect">${ic("search")}${esc(t("saves.detect"))}</button>
        <button type="button" class="btn sec sm" data-gs-action="saves-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button>
        ${path ? `<button type="button" class="btn sec sm" data-gs-action="saves-clear">${esc(t("saves.clearPath"))}</button>` : ""}
        <button type="button" class="btn" data-gs-action="saves-cloud" ${provider === "gog" && !path ? "disabled" : ""}>${ic("refresh")}${esc(t("saves.cloud"))}</button>
      </div>
      ${saveCandidates()}${saveConflict()}`);
  }

  function SavesPanel() {
    const search = "sauvegardes saves ludusavi cloud gog epic backup restore dossier";
    return `<div data-gs-item data-gs-search="${search}">${SavesCard()}</div><div data-gs-item data-gs-search="${search}">${CloudSavesCard()}</div>`;
  }

  function paintSaves() {
    const panel = $('[data-gs-panel="saves"]');
    if (!panel || !s) return;
    panel.innerHTML = SavesPanel();
    filter($("#gs-search")?.value || "");
  }

  async function refreshSaves() {
    if (!s || s.saves.busy) return;
    s.saves.busy = true;
    s.saves.error = "";
    paintSaves();
    try {
      s.saves.entries = await invoke("ludusavi_backups", { id: s.id });
    } catch (error) {
      s.saves.entries = [];
      s.saves.error = bt(error);
    }
    if (!s) return;
    s.saves.busy = false;
    paintSaves();
  }

  /// Le changement de dossier est immédiat : il ne passe pas par « Enregistrer »
  /// et ne touche pas aux autres réglages en cours d'édition.
  async function applySavePath(path) {
    if (!path) return;
    const dto = await invoke("save_set_path", { id: s.id, path });
    setGame(dto);
    const updated = (dto.installations || []).find((item) => item.active);
    const target = (s.raw.installations || []).find((item) => item.id === updated?.id);
    if (target) target.save_path = updated.savePath;
    s.saves.candidates = null;
    s.saves.conflict = "";
    paintSaves();
    toast(t("toast.saved"));
  }

  function DllOverridesCard() {
    return `<div id="gs-dll-body">${dllBody()}</div>`;
  }

  function activeOverrides() {
    return parseDll((s.raw.env || []).find((variable) => variable.name === "WINEDLLOVERRIDES")?.value);
  }

  function dllBody() {
    const rows = s.dll.rows || [];
    const overrides = activeOverrides();
    const found = s.dll.busy
      ? `<p class="gs-muted">${esc(t("log.loading"))}</p>`
      : s.dll.error ? `<p class="gs-error">${esc(s.dll.error)}</p>`
        : rows.length ? `<div class="gs-dll-grid">${rows.map((row) => {
          const on = overrides.some((item) => dllEq(item.name, row.name));
          return `<label class="gs-dll-row" data-gs-item data-gs-search="${esc(`dll ${row.name} ${row.relative}`)}"><input type="checkbox" data-gs-dll="${esc(row.name)}" ${on ? "checked" : ""}><span><b>${esc(row.name)}.dll</b><small>${esc(row.relative)}</small></span></label>`;
        }).join("")}</div>` : `<p class="gs-muted">${esc(t("x.dllNone"))}</p>`;
    return `${card(t("x.dll"), "",
      `<div class="gs-field" data-gs-item data-gs-search="dll folder scan source">
        <span class="gs-label">${esc(t("x.dllFolder"))}</span>
        <div class="gs-inline"><input type="text" id="gs-dll-folder" readonly value="${esc(s.dll.folder || "")}">
          <button type="button" class="gs-icon-btn" data-gs-action="dll-pick" title="${esc(t("x.dllChange"))}">${ic("folder")}</button>
          <button type="button" class="btn sec sm" data-gs-action="dll-scan">${ic("refresh")}${esc(t("x.dllScan"))}</button>
        </div>
      </div>`)}
    ${card(L("DLL trouvées", "DLLs found"), "", found)}
    ${card(t("x.dllActive"), "",
      `<div class="gs-dll-active-list">${overrides.map((item, index) => `<div class="gs-dll-active" data-gs-item data-gs-search="dll ${item.name} ${item.native ? "native" : ""} ${item.builtin ? "builtin" : ""}">
        <b>${esc(item.name)}</b>
        <label class="gs-chip-switch small"><input type="checkbox" data-gs-dn="${index}" ${item.native ? "checked" : ""}><span>${esc(t("x.native"))}</span></label>
        <label class="gs-chip-switch small"><input type="checkbox" data-gs-db="${index}" ${item.builtin ? "checked" : ""}><span>${esc(t("x.builtin"))}</span></label>
        <button type="button" class="gs-icon-btn" data-gs-action="dll-del" data-i="${index}">${ic("x")}</button>
      </div>`).join("") || `<p class="gs-muted">${esc(t("x.noDll"))}</p>`}</div>
      <div class="gs-inline" data-gs-item data-gs-search="dll add override"><input type="text" id="gs-dll-new" placeholder="winmm, d3d11…"><button type="button" class="btn sec sm" data-gs-action="dll-add">${ic("plus")}${esc(t("x.addDll"))}</button></div>`)}`;
  }

  // ---------- coquille ----------
  function SettingsSidebar() {
    return `<nav class="gs-nav" aria-label="${esc(L("Sections des réglages", "Settings sections"))}">
      ${tabs().map(([key, icon, label]) => `<button type="button" data-gs-tabnav="${key}" class="${key === "compatibility" ? "on" : ""}">${ic(icon)}<span>${esc(label)}</span></button>`).join("")}
    </nav>`;
  }

  function GameSettingsModal(base) {
    const art = base.iconUrl || base.coverUrl;
    return `<div class="gs-modal">
      <header class="gs-head">
        <div class="gs-head-main">
          <i class="gs-avatar" style="${art ? `background-image:url('${esc(art)}')` : ""}">${art ? "" : esc(base.monogram || (s.raw.name || "?")[0])}</i>
          <div><h2 id="gs-title">${esc(s.raw.name || "")}</h2><p>${esc(L("Configuration et réglages du jeu", "Game Configuration & Settings"))}</p></div>
        </div>
        <div class="gs-head-tools">
          <label class="gs-search">${ic("search")}<input type="search" id="gs-search" placeholder="${esc(L("Rechercher un réglage…", "Search settings…"))}" aria-label="${esc(L("Rechercher un réglage", "Search settings"))}" autocomplete="off" spellcheck="false"></label>
          <button type="button" class="gs-close" data-gs-action="close" aria-label="${esc(L("Fermer", "Close"))}">${ic("x")}</button>
        </div>
      </header>
      <div class="gs-main">
        ${SettingsSidebar()}
        <div class="gs-content" id="gs-content">
          <section class="gs-panel" data-gs-panel="compatibility">${CompatibilityCard()}</section>
          <section class="gs-panel" data-gs-panel="graphics" hidden>${GamescopeCard()}</section>
          <section class="gs-panel" data-gs-panel="performance" hidden>${PerformanceCard()}</section>
          <section class="gs-panel" data-gs-panel="mangohud" hidden>${MangoHudCard()}</section>
          <section class="gs-panel" data-gs-panel="launch" hidden>${LaunchCommandsCard()}</section>
          <section class="gs-panel" data-gs-panel="saves" hidden>${SavesPanel()}</section>
          <section class="gs-panel" data-gs-panel="data" hidden>${DataModsCard()}</section>
          <section class="gs-panel" data-gs-panel="dll" hidden>${DllOverridesCard()}</section>
          <p class="gs-empty" id="gs-empty" hidden>${esc(L("Aucun réglage ne correspond.", "No settings match."))}</p>
        </div>
      </div>
      <footer class="gs-foot">
        <div class="gs-confirm" id="gs-confirm" hidden>
          <span>${esc(DISCARD_BODY())}</span>
          <button type="button" class="btn sec sm" data-gs-action="keep">${esc(KEEP_EDITING())}</button>
          <button type="button" class="btn red sm" data-gs-action="discard">${esc(DISCARD())}</button>
        </div>
        <div class="gs-foot-row">
          <span class="gs-dirty" id="gs-dirty" hidden>${esc(UNSAVED())}</span>
          <div class="gs-actions">
            <button type="button" class="btn sec" data-gs-action="cancel">${esc(t("add.cancel"))}</button>
            <button type="button" class="btn" data-gs-action="save" id="gs-save">${esc(SAVE_CHANGES())}</button>
          </div>
        </div>
      </footer>
    </div>`;
  }

  // ---------- état ----------
  function patch() {
    const launch = s.raw.launch || {};
    const number = (value) => (value === "" || value == null ? null : Number(value));
    const wineSync = wineSyncValue(s.raw);
    return {
      name: String(s.raw.name || "").trim(),
      exe: String(s.raw.exe || "").trim(),
      args: s.raw.args || "",
      proton: s.raw.proton || { mode: "default" },
      prefix: s.raw.prefix?.trim() || null,
      anticheat: s.raw.anticheat || "none",
      umu: !!s.raw.umu,
      umu_game_id: s.raw.umu_game_id || "",
      proton_log: !!s.raw.proton_log,
      launch: {
        gamemode: !!launch.gamemode,
        mangohud: !!launch.mangohud,
        gamescope: !!launch.gamescope,
        gamescope_width: Number(launch.gamescope_width) || 1920,
        gamescope_height: Number(launch.gamescope_height) || 1080,
        gamescope_fsr: !!launch.gamescope_fsr,
        gamescope_hdr: !!launch.gamescope_hdr,
        gamescope_vrr: !!launch.gamescope_vrr,
        gamescope_fps: Number(launch.gamescope_fps) || 0,
        prime: !!launch.prime,
        wrapper: launch.wrapper || "",
        pre_launch_script: launch.pre_launch_script || "",
        wine_sync: wineSync,
        mangohud_options: { ...(launch.mangohud_options || {}) },
      },
      env: (s.raw.env || []).filter((variable) => String(variable.name || "").trim()),
      steam_app_id: number(s.raw.steam_app_id),
      sgdb_id: number(s.raw.sgdb_id),
      rawg_id: number(s.raw.rawg_id),
      igdb_id: number(s.raw.igdb_id),
      dll_source: s.raw.dll_source?.trim() || null,
      tabs: Array.isArray(s.raw.tabs) ? s.raw.tabs : [],
      mod_sources: {
        thunderstore: s.raw.mod_sources?.thunderstore || "",
        gamebanana: s.raw.mod_sources?.gamebanana || "",
        nexus: s.raw.mod_sources?.nexus || "",
      },
    };
  }

  function touch() {
    if (!s) return;
    s.dirty = JSON.stringify(patch()) !== s.original;
    const dirty = $("#gs-dirty");
    if (dirty) dirty.hidden = !s.dirty;
  }

  function syncTabs() {
    const visible = tabIds();
    $$("[data-gs-tab]").forEach((box) => { box.checked = visible.includes(box.dataset.gsTab); });
  }

  function applyDefault(path) {
    if (!s) return;
    const defaults = s.raw.quarkDefaults || {};
    if (path === "env") {
      s.raw.env = (defaults.env || []).map((variable) => ({ ...variable }));
      paintEnv();
    } else if (path === "tabs") {
      s.raw.tabs = Array.isArray(defaults.tabs) ? defaults.tabs.slice() : [];
      syncTabs();
    } else if (path === "proton") {
      s.raw.proton = defaults.proton ? { ...defaults.proton } : { mode: "default" };
      syncForm();
    } else {
      setPath(s.raw, path, getPath(defaults, path));
      syncForm();
    }
    updateCompat();
    touch();
  }

  function close() {
    s = null;
    closeModal();
  }

  function requestClose() {
    if (!s) return;
    if (!s.dirty) return close();
    const confirm = $("#gs-confirm");
    if (!confirm) return close();
    confirm.hidden = !confirm.hidden;
  }

  function updateSwitch(input) {
    const label = input.closest(".gs-switch");
    if (!label) return;
    const text = label.querySelector("em");
    if (text) text.textContent = input.checked ? ON() : OFF();
  }

  function updateCompat() {
    const badge = $("#gs-compat");
    if (!badge) return;
    badge.innerHTML = `${ic("circle-help")}<span>${esc(L("Infos de compatibilité :", "Compatibility info:"))} ${esc(protonLabel())}</span>`;
    badge.disabled = !s.compat?.url;
  }

  function syncSync() {
    $$("[data-gs-sync]").forEach((button) => button.classList.remove("on"));
  }

  function syncDeps() {
    if (!s) return;
    const gamescope = !!s.raw.launch?.gamescope;
    $$("[data-gs-gsdep]").forEach((box) => {
      box.classList.toggle("off", !gamescope);
      $$("input, button, select", box).forEach((control) => { control.disabled = !gamescope; });
    });
    const umu = $("#gs-umu-id");
    if (umu) umu.disabled = !s.raw.umu;
    $$(".gs-switch input[type=checkbox]").forEach(updateSwitch);
    const ratio = $("#gs-ratio");
    if (ratio) ratio.classList.toggle("on", s.ratioLocked);
  }

  function syncForm() {
    $$("[data-gs-field]").forEach((control) => {
      const value = getPath(s.raw, control.dataset.gsField);
      if (control.type === "checkbox") control.checked = !!value;
      else control.value = value ?? "";
    });
    const proton = $("#gs-proton");
    if (proton) proton.value = protonChoice();
    const title = $("#gs-title");
    if (title) title.textContent = s.raw.name || "";
    syncDeps();
    syncSync();
    updateCompat();
  }

  function showTab(key) {
    if (!s) return;
    s.tab = key;
    $$("[data-gs-panel]").forEach((panel) => { panel.hidden = panel.dataset.gsPanel !== key; });
    $$("[data-gs-tabnav]").forEach((button) => button.classList.toggle("on", button.dataset.gsTabnav === key));
    const content = $("#gs-content");
    if (content) content.scrollTop = 0;
    if (key === "dll" && s.dll.rows === null && !s.dll.busy) refreshDlls();
    if (key === "saves" && s.saves.entries === null && !s.saves.busy) {
      if ((app.cfg.save_root || "").trim()) refreshSaves();
      else s.saves.entries = [];
    }
  }

  function filter(query) {
    if (!s) return;
    const needle = norm(String(query || "").trim());
    let first = null;
    for (const button of $$("[data-gs-tabnav]")) {
      const key = button.dataset.gsTabnav;
      const panel = $(`[data-gs-panel="${key}"]`);
      if (!panel) continue;
      let count = 0;
      for (const box of $$(".gs-card", panel)) {
        const items = $$("[data-gs-item]", box);
        if (!items.length) {
          const hit = !needle || norm(box.textContent || "").includes(needle);
          box.hidden = !hit;
          if (hit) count++;
          continue;
        }
        let visibleItems = 0;
        items.forEach((item) => {
          const hit = !needle || norm(`${item.dataset.gsSearch || ""} ${item.textContent || ""}`).includes(needle);
          item.hidden = !hit;
          if (hit) visibleItems++;
        });
        box.hidden = visibleItems === 0;
        count += visibleItems;
      }
      $$("[data-gs-item]", panel).forEach((item) => {
        if (item.closest(".gs-card")) return;
        const hit = !needle || norm(`${item.dataset.gsSearch || ""} ${item.textContent || ""}`).includes(needle);
        item.hidden = !hit;
        if (hit) count++;
      });
      button.classList.toggle("gs-nav-empty", !!needle && count === 0);
      if (count && !first) first = key;
    }
    const empty = $("#gs-empty");
    if (empty) empty.hidden = !needle || !!first;
    if (needle && first) {
      const current = $(`[data-gs-panel="${s.tab}"]`);
      const visible = !!current && ($$("[data-gs-item]", current).some((item) => !item.hidden)
        || $$(".gs-card", current).some((box) => !box.hidden));
      if (!visible) showTab(first);
    }
  }

  // ---------- détection DLL ----------
  async function refreshDlls() {
    if (!s || s.dll.busy) return;
    s.dll.busy = true;
    s.dll.error = "";
    paintDlls();
    try {
      s.dll.rows = await invoke("detect_game_dlls", { id: s.id, folder: s.dll.folder || null });
    } catch (error) {
      s.dll.rows = [];
      s.dll.error = bt(error);
    }
    if (!s) return;
    s.dll.busy = false;
    paintDlls();
  }

  function paintDlls() {
    const body = $("#gs-dll-body");
    if (!body) return;
    body.innerHTML = dllBody();
    filter($("#gs-search")?.value || "");
  }

  function paintEnv() {
    const list = $("#gs-env-list");
    if (!list) return;
    list.innerHTML = envRows();
    filter($("#gs-search")?.value || "");
  }

  function setDll(overrides) {
    const env = (s.raw.env ||= []);
    const index = env.findIndex((variable) => variable.name === "WINEDLLOVERRIDES");
    const value = dllValue(overrides);
    if (!overrides.length) {
      if (index >= 0) env.splice(index, 1);
    } else if (index >= 0) env[index].value = value;
    else env.push({ name: "WINEDLLOVERRIDES", value });
  }

  // ---------- métadonnées ----------
  async function metaSearch(kind) {
    const box = $("#gs-meta-results");
    if (!box) return;
    if (kind === "igdb") {
      const found = await run(() => invoke("game_resolve_igdb", { id: s.id }));
      if (!found || !s) return;
      s.raw.igdb_id = found.igdbId;
      const input = $("#gs-igdb");
      if (input) input.value = found.igdbId ?? "";
      touch();
      return;
    }
    const query = String(s.raw.name || "").trim();
    if (query.length < 2) return;
    box.innerHTML = `<p class="gs-muted">${esc(t("log.loading"))}</p>`;
    let hits = [];
    try {
      hits = kind === "steam" ? await invoke("steam_search", { query }) : await invoke("rawg_search", { query });
    } catch (error) {
      box.innerHTML = `<p class="gs-error">${esc(bt(error))}</p>`;
      return;
    }
    if (!s) return;
    box.innerHTML = (hits || []).slice(0, 6).map((hit) => {
      const id = kind === "steam" ? hit.appId : hit.id;
      const image = kind === "steam" ? hit.image : hit.background;
      return `<button type="button" class="gs-hit" data-gs-meta="${kind}" data-gs-id="${id}">${image ? `<img src="${esc(image)}" alt="" loading="lazy">` : `<i>${ic("image")}</i>`}<span><b>${esc(hit.name)}</b><small>${esc(kind === "steam" ? id : hit.released || "")}</small></span></button>`;
    }).join("") || `<p class="gs-muted">${esc(t("steam.none"))}</p>`;
  }

  function metadataPick(kind, id) {
    s.raw[kind === "steam" ? "steam_app_id" : "rawg_id"] = Number(id);
    const input = $(kind === "steam" ? "#gs-steam" : "#gs-rawg");
    if (input) input.value = id;
    const box = $("#gs-meta-results");
    if (box) box.innerHTML = "";
    touch();
  }

  // ---------- enregistrement ----------
  async function save() {
    if (!s) return;
    if (!tabIds().length) {
      toast(L("Garde au moins un onglet.", "Keep at least one tab."), true);
      return;
    }
    const button = $("#gs-save");
    if (!button || button.disabled) return;
    const label = button.textContent;
    button.disabled = true;
    button.textContent = SAVING();
    const result = await run(() => invoke("save_game_settings", { id: s.id, settings: patch() }));
    if (!s) return;
    button.disabled = false;
    button.textContent = label;
    if (!result) return;
    setGame(result.game);
    close();
    renderAll();
    toast(t("toast.saved"));
  }

  // ---------- événements ----------
  function onInput(event) {
    if (!s || !event.target.closest?.("#modal .gs-shell")) return;
    const target = event.target;
    if (target.id === "gs-search") {
      filter(target.value);
      return;
    }
    if (target.matches("[data-gs-env]")) {
      const index = Number(target.dataset.i);
      const variable = s.raw.env?.[index];
      if (!variable) return;
      variable[target.dataset.gsEnv] = target.value;
      touch();
      return;
    }
    if (!target.matches("[data-gs-field]") || target.type === "checkbox" || target.tagName === "SELECT") return;
    const path = target.dataset.gsField;
    let value = target.value;
    if (target.dataset.gsNum != null) {
      value = target.value.trim() === ""
        ? (target.dataset.gsNullable != null ? null : 0)
        : Math.max(0, Number(target.value) || 0);
    } else if (target.dataset.gsNullable != null && value === "") {
      value = null;
    }
    setPath(s.raw, path, value);
    if (path === "name") {
      const title = $("#gs-title");
      if (title) title.textContent = value || "";
    }
    if (path === "launch.gamescope_width" && s.ratioLocked) {
      const height = Math.max(1, Math.round((Number(value) || 0) / (s.ratio || 16 / 9)));
      setPath(s.raw, "launch.gamescope_height", height);
      const input = $("#gs-height");
      if (input) input.value = height;
    }
    touch();
  }

  function onChange(event) {
    if (!s || !event.target.closest?.("#modal .gs-shell")) return;
    const target = event.target;
    if (target.matches("[data-gs-tab]")) {
      const checked = $$("[data-gs-tab]").filter((box) => box.checked).map((box) => box.dataset.gsTab);
      if (!checked.length) {
        target.checked = true;
        toast(L("Garde au moins un onglet.", "Keep at least one tab."), true);
        return;
      }
      s.raw.tabs = checked;
      touch();
      return;
    }
    if (target.matches("[data-gs-dll]")) {
      const overrides = activeOverrides();
      const index = overrides.findIndex((item) => dllEq(item.name, target.dataset.gsDll));
      if (target.checked && index < 0) overrides.push({ name: target.dataset.gsDll, native: true, builtin: true });
      if (!target.checked && index >= 0) overrides.splice(index, 1);
      setDll(overrides);
      paintDlls();
      touch();
      return;
    }
    if (target.matches("[data-gs-dn]") || target.matches("[data-gs-db]")) {
      const overrides = activeOverrides();
      const item = overrides[Number(target.dataset.gsDn ?? target.dataset.gsDb)];
      if (!item) return;
      if (target.dataset.gsDn != null) item.native = target.checked;
      else item.builtin = target.checked;
      setDll(overrides);
      touch();
      return;
    }
    if (target.id === "gs-proton") {
      const value = target.value;
      s.raw.proton = value === "default" || value === "native" ? { mode: value } : { mode: "runtime", runtime: value };
      updateCompat();
      touch();
      return;
    }
    if (target.matches("[data-gs-field]")) {
      const path = target.dataset.gsField;
      let value = target.type === "checkbox" ? target.checked : target.value;
      if (target.tagName === "SELECT" && target.dataset.gsNum != null) value = Number(value);
      if (target.dataset.gsNullable != null && value === "") value = null;
      setPath(s.raw, path, value);
      if (target.type === "checkbox") updateSwitch(target);
      if (path === "umu" || path.startsWith("launch.gamescope")) syncDeps();
      touch();
    }
  }

  function onClick(event) {
    if (!s) return;
    const shell = event.target.closest?.("#modal .gs-shell");
    if (!shell) return;
    const nav = event.target.closest("[data-gs-tabnav]");
    if (nav) {
      if (nav.classList.contains("gs-nav-empty")) return;
      return showTab(nav.dataset.gsTabnav);
    }
    const preset = event.target.closest("[data-gs-preset]");
    if (preset) return applyPreset(preset.dataset.gsPreset);
    const mangoPreset = event.target.closest("[data-gs-mh-preset]");
    if (mangoPreset) {
      const preset = MANGO_PRESETS[mangoPreset.dataset.gsMhPreset];
      if (preset) {
        s.raw.launch.mangohud = true;
        s.raw.launch.mangohud_options = { ...(s.raw.launch.mangohud_options || {}), ...preset };
        syncForm();
        touch();
      }
      return;
    }
    const hit = event.target.closest("[data-gs-meta]");
    if (hit) return metadataPick(hit.dataset.gsMeta, hit.dataset.gsId);
    const action = event.target.closest("[data-gs-action]")?.dataset.gsAction;
    if (!action) return;
    switch (action) {
      case "close":
      case "cancel":
        return requestClose();
      case "discard":
        return close();
      case "keep": {
        const confirm = $("#gs-confirm");
        if (confirm) confirm.hidden = true;
        return;
      }
      case "save":
        return save();
      case "compat":
        if (s.compat?.url) return run(() => invoke("open_url", { target: s.compat.url }));
        return;
      case "pick-prefix":
        return run(async () => {
          const picked = await invoke("pick_prefix_folder");
          if (!picked || !s) return;
          s.raw.prefix = picked;
          const input = $("#gs-prefix");
          if (input) input.value = picked;
          touch();
        });
      case "clear-prefix":
        s.raw.prefix = null;
        if ($("#gs-prefix")) $("#gs-prefix").value = "";
        return touch();
      case "open-prefix": {
        if (s.raw.prefix) return run(() => invoke("open_url", { target: s.raw.prefix }));
        return;
      }
      case "pick-exe":
        return run(async () => {
          const picked = await invoke("pick_executable");
          if (!picked || !s) return;
          s.raw.exe = picked;
          if ($("#gs-exe")) $("#gs-exe").value = picked;
          touch();
        });
      case "ratio":
        if (!s.ratioLocked) {
          const width = Number(s.raw.launch?.gamescope_width) || 1920;
          const height = Number(s.raw.launch?.gamescope_height) || 1080;
          s.ratio = width > 0 && height > 0 ? width / height : 16 / 9;
          s.ratioLocked = true;
        } else {
          s.ratioLocked = false;
        }
        return syncDeps();
      case "pre": {
        const value = event.target.closest("[data-value]")?.dataset.value || "setxkbmap fr";
        s.raw.launch.pre_launch_script = value;
        const input = $('[data-gs-field="launch.pre_launch_script"]');
        if (input) input.value = value;
        return touch();
      }
      case "env-add":
        (s.raw.env ||= []).push({ name: "", value: "" });
        paintEnv();
        return touch();
      case "env-del":
        s.raw.env.splice(Number(event.target.closest("[data-i]").dataset.i), 1);
        paintEnv();
        return touch();
      case "dll-pick":
        return run(async () => {
          const picked = await invoke("pick_folder");
          if (!picked || !s) return;
          s.dll.folder = picked;
          s.raw.dll_source = picked;
          s.dll.rows = null;
          touch();
          refreshDlls();
        });
      case "dll-scan":
        s.dll.rows = null;
        return refreshDlls();
      case "dll-del": {
        const overrides = activeOverrides();
        overrides.splice(Number(event.target.closest("[data-i]").dataset.i), 1);
        setDll(overrides);
        paintDlls();
        return touch();
      }
      case "dll-add": {
        const input = $("#gs-dll-new");
        const names = String(input?.value || "").split(",").map((name) => name.trim()).filter(Boolean);
        if (!names.length) return;
        const overrides = activeOverrides();
        for (const name of names) if (!overrides.some((item) => dllEq(item.name, name))) overrides.push({ name, native: true, builtin: true });
        setDll(overrides);
        if (input) input.value = "";
        paintDlls();
        return touch();
      }
      case "meta-search":
        return metaSearch(event.target.closest("[data-gs-kind]")?.dataset.gsKind);
      case "saves-root":
        return run(async () => {
          const path = await invoke("pick_folder");
          if (!path) return;
          await cfgSet({ save_root: path });
          s.saves.entries = null;
          s.saves.preview = "";
          toast(t("toast.saved"));
          return refreshSaves();
        });
      case "saves-backup":
        return run(async () => {
          if (!s || s.saves.busy) return;
          s.saves.busy = true;
          s.saves.error = "";
          paintSaves();
          try {
            s.saves.entries = await invoke("ludusavi_backup", { id: s.id });
            toast(t("saves.backupDone"));
          } finally {
            if (s) { s.saves.busy = false; paintSaves(); }
          }
        });
      case "saves-refresh":
        return refreshSaves();
      case "saves-detect":
        return run(async () => {
          s.saves.candidates = await invoke("save_detect", { id: s.id });
          s.saves.conflict = "";
          paintSaves();
          if (!s.saves.candidates.length) toast(t("saves.detectNone"), true);
        });
      case "saves-use": {
        const path = event.target.closest("[data-path]")?.dataset.path;
        return run(() => applySavePath(path));
      }
      case "saves-pick":
        return run(async () => {
          const path = await invoke("pick_folder");
          await applySavePath(path);
        });
      case "saves-clear":
        return run(async () => {
          const dto = await invoke("save_clear_path", { id: s.id });
          setGame(dto);
          const updated = (dto.installations || []).find((item) => item.active);
          const target = (s.raw.installations || []).find((item) => item.id === updated?.id);
          if (target) target.save_path = null;
          s.saves.candidates = null;
          s.saves.conflict = "";
          paintSaves();
          toast(t("toast.saved"));
        });
      case "saves-cloud":
        return run(async () => {
          try {
            const result = await invoke("cloud_sync", { id: s.id });
            const inst = activeInstallation();
            if (inst) inst.last_synced = Math.floor(Date.now() / 1000);
            paintSaves();
            toast(result.message || t("saves.cloudDone"));
          } catch (error) {
            if (String(error).includes("conflit")) {
              s.saves.conflict = bt(error);
              paintSaves();
              return;
            }
            throw error;
          }
        });
      case "saves-conflict":
        return run(async () => {
          const choice = event.target.closest("[data-choice]")?.dataset.choice;
          const result = await invoke("cloud_conflict_resolve", { id: s.id, choice });
          const inst = activeInstallation();
          if (inst) inst.last_synced = Math.floor(Date.now() / 1000);
          s.saves.conflict = "";
          paintSaves();
          toast(result.snapshot ? L("Conflit résolu. Instantané : {path}", "Conflict resolved. Snapshot: {path}").replace("{path}", result.snapshot) : L("Conflit résolu.", "Conflict resolved."));
        });
      case "saves-preview":
        return run(async () => {
          const id = event.target.closest("[data-id]")?.dataset.id;
          if (!id) return;
          s.saves.preview = await invoke("ludusavi_preview", { id: s.id, backupId: id });
          paintSaves();
        });
      case "saves-export":
        return run(async () => {
          const id = event.target.closest("[data-id]")?.dataset.id;
          if (!id) return;
          const destination = await invoke("pick_folder");
          if (!destination) return;
          const path = await invoke("ludusavi_export", { id: s.id, backupId: id, destination });
          toast(t("saves.exported", { path }));
        });
      case "saves-restore":
        return run(async () => {
          const id = event.target.closest("[data-id]")?.dataset.id;
          if (!id || !confirm(t("saves.restoreConfirm"))) return;
          s.saves.preview = await invoke("ludusavi_restore", { id: s.id, backupId: id });
          toast(t("saves.restored"));
          paintSaves();
        });
      default:
        return;
    }
  }

  function applyPreset(name) {
    const launch = (s.raw.launch ||= {});
    launch.gamescope = true;
    if (name === "deck") {
      launch.gamescope_width = 1280;
      launch.gamescope_height = 800;
    }
    if (name === "40" || name === "90") launch.gamescope_fps = Number(name);
    if (name === "hdr") launch.gamescope_hdr = true;
    if (name === "vrr") launch.gamescope_vrr = true;
    syncForm();
    touch();
  }

  async function open() {
    if (!app.sel) return;
    const pack = await run(() => invoke("load_game_settings", { id: app.sel }));
    if (!pack) return;
    const data = pack.game;
    if (!data.launch) data.launch = {};
    if (!data.env) data.env = [];
    if (!data.mod_sources) data.mod_sources = {};
    if (!Array.isArray(data.tabs)) data.tabs = [];
    // Une configuration 3.0 garde ses trois booléens ; une ancienne valeur
    // unique est convertie en interrupteur équivalent.
    const legacySync = String(data.launch.wine_sync || "");
    data.launch.wine_sync = wineSyncValue(data);
    if (legacySync === "esync" || legacySync === "fsync" || legacySync === "ntsync") {
      data.launch.wine_sync[legacySync] = true;
    }
    if (!data.launch.mangohud_options || typeof data.launch.mangohud_options !== "object") data.launch.mangohud_options = {};
    const proton = data.proton || { mode: "default" };
    const initialProton = proton.mode === "runtime" ? proton.runtime : proton.mode === "native" ? "native" : "default";
    s = {
      id: app.sel,
      raw: data,
      initialProton,
      original: "",
      tab: "compatibility",
      runtimes: pack.runtimes || [],
      compat: pack.compatibility || {},
      ratioLocked: false,
      ratio: 16 / 9,
      dirty: false,
      dll: { folder: data.dll_source || dirOf(data.exe), rows: null, busy: false, error: "" },
      saves: { entries: null, busy: false, error: "", preview: "", candidates: null, conflict: "" },
    };
    const base = game(app.sel) || {};
    modal(GameSettingsModal(base), true);
    const box = $("#modal .modal");
    const scrim = $("#modal .scrim");
    if (box) box.classList.add("gs-shell");
    if (scrim) scrim.classList.add("gs-scrim");
    syncForm();
    s.original = JSON.stringify(patch());
    touch();
    filter("");
  }

  // Un seul jeu d'écouteurs pour toutes les ouvertures : les contrôles sont
  // recréés à chaque fois, mais la délégation reste valide.
  document.addEventListener("input", onInput);
  document.addEventListener("change", onChange);
  document.addEventListener("click", onClick);
  document.addEventListener("keydown", (event) => {
    if (!s || !$("#modal .gs-shell")) return;
    const active = document.activeElement;
    if (event.key === "Escape" && active?.id === "gs-search" && active.value) {
      event.preventDefault();
      event.stopImmediatePropagation();
      active.value = "";
      filter("");
      return;
    }
    if (event.key === "Enter" && active?.id === "gs-search") {
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      requestClose();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      event.stopImmediatePropagation();
      save();
    }
  }, true);
  document.addEventListener("click", (event) => {
    if (!s) return;
    const reset = event.target.closest?.("[data-gs-default]");
    if (reset) {
      event.preventDefault();
      event.stopImmediatePropagation();
      applyDefault(reset.dataset.gsDefault);
      return;
    }
    if (!event.target.classList?.contains("scrim")) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    requestClose();
  }, true);

  return { open, requestClose };
})();
