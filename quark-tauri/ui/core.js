"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

Object.assign(I18N.fr, {
  "x.home": "Accueil", "x.store": "Boutique", "x.mygames": "Mes jeux", "x.inGame": "En jeu", "x.palette": "Aller à un jeu ou une action…",
  "x.none": "Aucun résultat", "x.filters": "Filtres", "x.groupBy": "Grouper", "x.back": "Bibliothèque", "x.news": "Actualités", "x.ach": "Succès", "x.hist": "Historique",
  "x.mods": "Mods", "x.tabs": "Onglets", "x.overview": "Aperçu", "x.refresh": "Actualiser", "x.noNews": "Aucune actualité pour ce jeu.", "x.noAppId": "Ce jeu n'a pas d'identifiant Steam : les actualités et les notes ne sont pas disponibles.",
  "x.settingsGame": "Paramètres du jeu", "x.customize": "Personnaliser", "x.logBtn": "Journal de la session", "x.remove": "Retirer de la bibliothèque", "x.weeks": "12 dernières semaines",
  "x.main": "Histoire principale", "x.extra": "Histoire + extras", "x.compl": "Complétionniste", "x.hltbLink": "Voir sur HowLongToBeat", "x.search": "Rechercher", "x.updates": "Mises à jour",
  "x.view": "Affichage", "x.add": "Ajouter un jeu", "x.sessions": "Sessions", "x.allStatuses": "Tous les statuts",
  "x.allGenres": "Tous les genres", "x.allTags": "Tous les tags", "x.favOnly": "Favoris uniquement", "x.reset": "Réinitialiser", "x.continue": "Continuer", "x.favorites": "Favoris", "x.backlog": "À jouer",
  "x.save": "Enregistrer", "x.general": "Général", "x.proton": "Proton", "x.env": "Variables", "x.data": "Données", "x.dll": "DLL overrides", "x.settingsTab": "Réglages",
  "x.noEnv": "Aucune variable.", "x.addVar": "Ajouter une variable", "x.addDll": "Ajouter une DLL", "x.noDll": "Aucun override.", "x.native": "native", "x.builtin": "builtin",
  "x.updateInstall": "Installer et redémarrer", "x.updateInstalling": "Téléchargement et vérification…",
  "x.useDefault": "Utiliser le défaut", "x.envInherited": "Identique aux variables par défaut.", "x.envCustom": "Variables personnalisées pour ce jeu.",
});
Object.assign(I18N.en, {
  "x.home": "Home", "x.store": "Store", "x.mygames": "My games", "x.inGame": "Playing", "x.palette": "Jump to a game or action…",
  "x.none": "No results", "x.filters": "Filters", "x.groupBy": "Group by", "x.back": "Library", "x.news": "News", "x.ach": "Achievements", "x.hist": "History",
  "x.mods": "Mods", "x.tabs": "Tabs", "x.overview": "Overview", "x.refresh": "Refresh", "x.noNews": "No news for this game.", "x.noAppId": "This game has no Steam id: news and ratings are unavailable.",
  "x.settingsGame": "Game settings", "x.customize": "Customize", "x.logBtn": "Session log", "x.remove": "Remove from library", "x.weeks": "Last 12 weeks",
  "x.main": "Main story", "x.extra": "Main + extras", "x.compl": "Completionist", "x.hltbLink": "View on HowLongToBeat", "x.search": "Search", "x.updates": "Updates",
  "x.view": "Layout", "x.add": "Add a game", "x.sessions": "Sessions", "x.allStatuses": "All statuses",
  "x.allGenres": "All genres", "x.allTags": "All tags", "x.favOnly": "Favorites only", "x.reset": "Reset", "x.continue": "Continue", "x.favorites": "Favorites", "x.backlog": "Backlog",
  "x.save": "Save", "x.general": "General", "x.proton": "Proton", "x.env": "Variables", "x.data": "Data", "x.dll": "DLL overrides", "x.settingsTab": "Settings",
  "x.noEnv": "No variables.", "x.addVar": "Add a variable", "x.addDll": "Add a DLL", "x.noDll": "No overrides.", "x.native": "native", "x.builtin": "builtin",
  "x.updateInstall": "Install and restart", "x.updateInstalling": "Downloading and verifying…",
  "x.useDefault": "Use default", "x.envInherited": "Same as the default variables.", "x.envCustom": "Custom variables for this game.",
});

const app = { data: null, cfg: {}, lang: "fr", view: "library", sel: null, query: "", f: { status: "", genre: "", tag: "", fav: false }, running: new Map(), tab: "overview", marked: new Set(),
  offline: navigator.onLine === false,
  cache: {}, transfers: new Map(), open: true, collapsed: new Set(), pal: null, stab: "appearance", homeRandom: null,
  proton: { rows: [], busy: false, stage: "", percent: null, error: null },
  nav: { back: [], fwd: [] }, navLock: false, idsBusy: false, debugErrors: [], health: null, launching: new Set(), themeVars: [] };
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
const esc = QuarkHTML.esc;
const html = QuarkHTML.html;
const raw = QuarkHTML.raw;
const cssColor = QuarkHTML.cssColor;
const norm = (s) => String(s).normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
const cacheStore = QuarkCache.create(() => app.cache);
const cacheGet = (name, key) => cacheStore.get(name, key);
const cachePut = (name, key, value, ttl) => cacheStore.put(name, key, value, ttl);
const cacheHas = (name, key) => cacheStore.has(name, key);
const cacheDelete = (name, key) => cacheStore.remove(name, key);
const clearCaches = () => { app.cache = {}; };
const locale = () => LOCALES[app.lang] || "fr-FR";
function t(key, vars) {
  let s = (I18N[app.lang] || {})[key] ?? I18N.fr[key] ?? key;
  for (const [k, v] of Object.entries(vars || {})) s = s.split(`{${k}}`).join(v);
  return s;
}
// Libellé français/anglais commun à tous les écrans, traduit en es/de/pt/ru
// par `i18n-l10n.js`.
const L = (fr, en) => {
  if (app.lang === "fr") return fr;
  const index = L10N_LANGS.indexOf(app.lang);
  return index >= 0 ? (L10N[en]?.[index] ?? en) : en;
};

// WebKitGTK bascule bien la case mais n'émet pas toujours `change` :
// on le rejoue après le clic seulement si le `change` natif n'a pas eu lieu,
// sinon le changement serait traité deux fois.
const checkboxNativeChange = new WeakMap();
document.addEventListener("change", (event) => {
  const box = event.target;
  if (box && box.type === "checkbox") checkboxNativeChange.set(box, performance.now());
}, true);
document.addEventListener("click", (event) => {
  const box = event.target.closest?.('input[type="checkbox"]');
  if (!box || box.disabled) return;
  const clickedAt = performance.now();
  setTimeout(() => {
    if (!box.isConnected || box.disabled) return;
    if ((checkboxNativeChange.get(box) || 0) >= clickedAt) return;
    box.dispatchEvent(new Event("change", { bubbles: true }));
  }, 0);
}, true);


function renderSheetKeepScroll() {
  const sheet = $("#sheet"), top = sheet.scrollTop;
  renderSheet();
  sheet.scrollTop = top;
}
function renderAllKeepScroll() {
  const sheet = $("#sheet"), top = sheet.scrollTop;
  renderAll();
  sheet.scrollTop = top;
}

const hm = (s) => (!s || s < 60 ? "0 min" : s < 3600 ? `${Math.floor(s / 60)} min` : `${new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }).format(s / 3600)} h`);
const hrs = (v) => (v == null ? "—" : `${new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }).format(v)} h`);
const clock = (s) => { s = Math.max(0, Math.floor(s)); const p = (n) => String(n).padStart(2, "0"); return s >= 3600 ? `${Math.floor(s / 3600)}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${Math.floor(s / 60)}:${p(s % 60)}`; };
function rel(ts) {
  if (!ts) return t("detail.never");
  const d = ts - Date.now() / 1000, a = Math.abs(d), f = new Intl.RelativeTimeFormat(locale(), { numeric: "auto" });
  return a < 3600 ? f.format(Math.round(d / 60), "minute") : a < 86400 ? f.format(Math.round(d / 3600), "hour") : a < 5184000 ? f.format(Math.round(d / 86400), "day") : f.format(Math.round(d / 2592000), "month");
}
const date = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" });
const elapsed = (id) => { const r = app.running.get(id); return r ? r.elapsed + (Date.now() - r.at) / 1000 : 0; };
const game = (id) => app.data.games.find((g) => g.id === id);
const DETAIL_TABS = [
  ["overview", "x.overview"],
  ["media", "x.media"],
  ["shots", "x.shots"],
  ["ach", "x.ach"],
  ["news", "x.news"],
  ["hist", "x.hist"],
  ["notes", "tab.notes"],
  ["launch", "tab.launch"],
  ["log", "tab.log"],
  ["mods", "x.mods"],
];
function gameTabs(g) {
  const allowed = Array.isArray(g?.tabs) && g.tabs.length ? new Set(g.tabs) : null;
  return DETAIL_TABS.filter(([id]) => !allowed || allowed.has(id));
}
function defaultDetailTab(g) {
  const tabs = gameTabs(g);
  return tabs.some(([id]) => id === app.cfg.detail_tab) ? app.cfg.detail_tab : tabs[0]?.[0] || "overview";
}
const accent = (g) => `--h:${g.hue};--g:hsl(${g.hue} 78% 66%)`;
const bytes = (n) => {
  const value = Number(n) || 0;
  if (value < 1024) return `${value} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let size = value / 1024, unit = 0;
  while (size >= 1024 && unit < units.length - 1) { size /= 1024; unit++; }
  return `${size.toFixed(unit ? 1 : 0)} ${units[unit]}`;
};

function setGame(g) { const i = app.data.games.findIndex((x) => x.id === g.id); i >= 0 ? (app.data.games[i] = g) : app.data.games.push(g); }
const runningSignature = (map) => Array.from(map.values()).map((r) => `${r.id}:${r.label ?? ""}:${r.stopping ? 1 : 0}`).sort().join("|");
function setRunning(list) {
  const previous = app.running instanceof Map ? runningSignature(app.running) : "";
  const next = new Map(list.map((r) => [r.id, { ...r, at: Date.now() }]));
  app.running = next;
  return runningSignature(next) !== previous;
}
const BACKEND_I18N = {
  "Les succès sont disponibles pour les jeux de boutique installés.": "ach.storeOnly",
  "Ce jeu n'a pas d'AppID Steam.": "x.noSteamId",
  "Jeu introuvable.": "x.noGame",
  "Aucune installation de boutique vérifiée.": "x.noStoreInstall",
};
function backendText(raw, values, tail = "") {
  const index = BACKEND_LANGS.indexOf(app.lang);
  return index >= 0 ? values[index] + tail : raw;
}
// Un échec réseau répété bascule le bandeau global « Hors ligne ».
const NETWORK_ERROR = /(network|fetch|réseau|reseau|connexion|connection|connect|dns|timed out|timeout|service unavailable|bad gateway|gateway timeout|http 5\d\d)/i;
function isNetworkError(message) {
  return NETWORK_ERROR.test(String(message || ""));
}
function updateOfflineBanner() {
  const el = $("#offline");
  if (!el) return;
  el.hidden = !app.offline;
  if (!app.offline) return;
  const title = $(".offline-title", el), hint = $(".offline-hint", el), retry = $("[data-offline-retry]", el);
  if (title) title.textContent = L("Hors ligne", "Offline");
  if (hint) hint.textContent = L("Certaines fonctions réseau sont indisponibles.", "Some network features are unavailable.");
  if (retry) retry.textContent = L("Réessayer", "Retry");
}
function setOffline(value) {
  app.offline = !!value;
  updateOfflineBanner();
}
function retryNetwork() {
  clearCaches();
  setOffline(false);
  if (app.data) renderAll();
}
const bt = (msg) => {
  const raw = String(msg);
  if (isNetworkError(raw)) setOffline(true);
  const key = BACKEND_I18N[raw];
  if (key) return t(key);
  const exact = BACKEND_L10N[raw];
  if (exact) return backendText(raw, exact);
  for (const [prefix, values] of BACKEND_PREFIX) {
    if (raw.startsWith(prefix)) return backendText(raw, values, raw.slice(prefix.length));
  }
  return raw;
};
// Mode Debugging : désactivé par défaut. Il garde les erreurs techniques et
// affiche les erreurs inattendues que l'interface ignore habituellement.
const debugOn = () => !!app.cfg?.debug_logging;
function debugDetail(error) {
  if (error == null) return "";
  if (typeof error === "string") return error;
  try { return error.stack || JSON.stringify(error); } catch { return String(error); }
}
function debugError(where, error) {
  if (!debugOn()) return;
  const detail = debugDetail(error);
  app.debugErrors.push({ at: Date.now(), where: String(where), detail });
  if (app.debugErrors.length > 100) app.debugErrors.splice(0, app.debugErrors.length - 100);
  try { console.error(`[quark:${where}]`, error); } catch {}
}
function debugLogText() {
  return app.debugErrors
    .map((entry) => `${new Date(entry.at).toISOString()} [${entry.where}] ${entry.detail}`)
    .join("\n");
}
window.addEventListener("error", (event) => debugError("interface", event.error || event.message));
window.addEventListener("unhandledrejection", (event) => debugError("promesse", event.reason));
async function run(fn) {
  try {
    return await fn();
  } catch (e) {
    debugError("action", e);
    const message = bt(e);
    const detail = String(e);
    toast(debugOn() && detail && detail !== message ? `${message} — ${detail}` : message, true);
  }
}
function toast(msg, err) {
  const el = Object.assign(document.createElement("div"), { className: "toast" + (err ? " err" : ""), textContent: msg });
  $("#toasts").append(el); setTimeout(() => el.remove(), err ? (debugOn() ? 12000 : 6000) : 2800);
}
/** Écrit un ou plusieurs réglages du cœur (JSON brut) et met à jour le cache local. */
async function cfgSet(patch) { Object.assign(app.cfg, await invoke("patch_settings_raw", { patch })); applySettings(); return app.cfg; }
async function gameSet(id, patch) { const g = await invoke("patch_game_raw", { id, patch }); setGame(g); return g; }

// ---------- fenêtres modales ----------
let modalCloseHook = null;
let modalReturnFocus = null;
function setModalCloseHook(fn) { modalCloseHook = typeof fn === "function" ? fn : null; }
function syncModalAria(box) {
  if (!box) return;
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  if (!box.hasAttribute("tabindex")) box.setAttribute("tabindex", "-1");
  const title = box.querySelector("h2, h3");
  if (title) {
    if (!title.id) title.id = "modal-title";
    box.setAttribute("aria-labelledby", title.id);
  } else box.removeAttribute("aria-labelledby");
}
function focusModal(box) {
  if (!box) return;
  const preferred = box.querySelector('input[type="text"]:not([disabled]), input[type="search"]:not([disabled]), input[type="password"]:not([disabled]), input:not([type]):not([disabled]), select:not([disabled]), textarea:not([disabled])');
  if (preferred && preferred.getClientRects().length) { preferred.focus(); return; }
  const first = box.querySelector('button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])');
  if (first && first.getClientRects().length) { first.focus(); return; }
  box.focus();
}
function modal(html, wide) {
  modalCloseHook = null;
  const root = $("#modal"), scrim = root.querySelector(".scrim"), existing = scrim?.querySelector(".modal");
  if (existing) {
    const top = existing.scrollTop;
    existing.className = `modal${wide ? " wide" : ""}`;
    existing.innerHTML = html;
    existing.scrollTop = top;
    document.body.classList.add("modal-open");
    syncModalAria(existing);
    if (!existing.contains(document.activeElement)) focusModal(existing);
    return;
  }
  if (!scrim) modalReturnFocus = document.activeElement && document.activeElement !== document.body ? document.activeElement : null;
  root.innerHTML = `<div class="scrim" data-act="close-scrim"><div class="modal${wide ? " wide" : ""}" role="dialog" aria-modal="true" tabindex="-1">${html}</div></div>`;
  document.body.classList.add("modal-open");
  const box = root.querySelector(".modal");
  syncModalAria(box);
  focusModal(box);
}
function closeModal() {
  const root = $("#modal"), hook = modalCloseHook;
  modalCloseHook = null;
  if (hook) {
    let result;
    try { result = hook(); } catch (error) { debugError("modale", error); }
    if (result === false) { modalCloseHook = hook; return false; }
  }
  if (!root.firstChild) { app.pal = null; document.body.classList.remove("modal-open"); return true; }
  root.innerHTML = "";
  document.body.classList.remove("modal-open");
  app.pal = null;
  const back = modalReturnFocus;
  modalReturnFocus = null;
  if (back && back.isConnected && typeof back.focus === "function") { try { back.focus(); } catch {} }
  return true;
}
// Piège le focus clavier dans la modale ouverte.
document.addEventListener("keydown", (event) => {
  if (event.key !== "Tab") return;
  const box = $("#modal .modal");
  if (!box) return;
  const focusables = $$('button:not([disabled]), a[href], input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])', box).filter((el) => !el.hidden && el.getClientRects().length);
  if (!focusables.length) { event.preventDefault(); box.focus(); return; }
  const first = focusables[0], last = focusables[focusables.length - 1], active = document.activeElement;
  if (event.shiftKey) {
    if (active === first || !box.contains(active)) { event.preventDefault(); last.focus(); }
  } else if (active === last || !box.contains(active)) {
    event.preventDefault(); first.focus();
  }
}, true);
const foot = (ok, cls = "") => `<div class="foot"><button class="btn sec" data-act="close">${esc(t("add.cancel"))}</button><button class="btn ${cls}" id="ok">${esc(ok)}</button></div>`;

// ---------- petits composants de formulaire ----------
const sw = (id, label, hint, on) => `<div class="sw"><span>${esc(label)}${hint ? `<small>${esc(hint)}</small>` : ""}</span><input type="checkbox" id="${id}" ${on ? "checked" : ""}></div>`;
const sel = (id, opts, cur, cls = "") => `<select id="${id}" class="${cls}">${opts.map(([v, l]) => `<option value="${esc(v)}" ${String(v) === String(cur) ? "selected" : ""}>${esc(l)}</option>`).join("")}</select>`;
const inp = (id, v, ph = "", extra = "") => `<input type="text" id="${id}" value="${esc(v ?? "")}" placeholder="${esc(ph)}" ${extra}>`;
const lab = (l, body) => `<label class="fl"><span>${esc(l)}</span>${body}</label>`;
function applySettings() {
  const c = app.cfg, th = app.data.themes.find((x) => x.id === c.theme) || app.data.themes[0], root = document.documentElement.style;
  if (Array.isArray(app.themeVars)) for (const k of app.themeVars) root.removeProperty(`--${k}`);
  app.themeVars = [];
  if (th) {
    for (const [k, v] of Object.entries(th.vars || {})) { root.setProperty(`--${k}`, v); app.themeVars.push(k); }
    if (c.theme !== th.id) c.theme = th.id;
    const lum = (h) => { const n = parseInt(h.slice(1), 16); return (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255; };
    root.setProperty("--on-accent", lum(th.vars.accent) > 0.6 ? "#05070a" : "#fff");
  }
  root.setProperty("--sidew", `${Math.round(c.sidebar_width || 300)}px`);
  document.body.classList.toggle("compact", !!c.ui_compact);
  app.lang = LANGS[c.ui_language] || "fr"; document.documentElement.lang = app.lang;
  const labels = [["#sysdeps-dismiss", t("x.close")], ["#side-resize", L("Redimensionner", "Resize")], ["#add-game", t("x.add")], ["#fl-btn summary", L("Filtres", "Filters")], ["#sort", t("sort.by")], ["#group", t("group.by")]];
  for (const [selector, text] of labels) {
    const element = document.querySelector(selector);
    if (!element) continue;
    element.setAttribute("aria-label", text);
    if (selector === "#side-resize" || selector === "#add-game") element.setAttribute("title", text);
  }
  let customCss = document.getElementById("custom-css");
  if (!customCss) { customCss = document.createElement("style"); customCss.id = "custom-css"; document.head.append(customCss); }
  const css = typeof c.custom_css === "string" ? c.custom_css : "";
  if (customCss.textContent !== css) customCss.textContent = css;
  updateOfflineBanner();
}

window.addEventListener("offline", () => setOffline(true));
window.addEventListener("online", () => {
  clearCaches();
  setOffline(false);
  if (app.data) renderAll();
  toast(L("Connexion revenue.", "Back online."));
});
document.addEventListener("click", (event) => {
  if (event.target.closest("[data-offline-retry]")) retryNetwork();
});

// ---------- sélecteurs de la barre du bas (maintenir, glisser, relâcher) ----------
// Un appui ouvre le menu ; tant que le doigt ou le bouton reste enfoncé, le
// survol met l'option en surbrillance et le relâcher sur l'option la choisit.
// Un clic simple laisse le menu ouvert : un second clic choisit l'option.
const pickDrag = { el: null, button: null, index: -1, id: null, startX: 0, startY: 0, moved: false };
let pickSwallowAt = 0;

function highlightPick() {
  if (!pickDrag.el) return;
  let active = "";
  $$(".qpick-opt", pickDrag.el).forEach((option, index) => {
    const hot = index === pickDrag.index;
    option.classList.toggle("hot", hot);
    if (hot) active = option.id;
  });
  if (active) pickDrag.button?.setAttribute("aria-activedescendant", active);
  else pickDrag.button?.removeAttribute("aria-activedescendant");
}
function openPick(button) {
  const box = button?.closest(".qpick"); if (!box) return;
  closePick();
  pickDrag.el = box; pickDrag.button = button;
  const options = $$(".qpick-opt", box);
  pickDrag.index = Math.max(0, options.findIndex((option) => option.classList.contains("on")));
  box.classList.add("open");
  button.setAttribute("aria-expanded", "true");
  highlightPick();
}
function closePick() {
  if (pickDrag.el) {
    pickDrag.el.classList.remove("open");
    $$(".qpick-opt.hot", pickDrag.el).forEach((option) => option.classList.remove("hot"));
    pickDrag.button?.setAttribute("aria-expanded", "false");
    pickDrag.button?.removeAttribute("aria-activedescendant");
  }
  pickDrag.el = null; pickDrag.button = null; pickDrag.index = -1; pickDrag.id = null; pickDrag.moved = false;
}
function pickOptionAt(x, y) {
  const hit = document.elementFromPoint(x, y)?.closest?.(".qpick-opt");
  return hit && pickDrag.el?.contains(hit) ? hit : null;
}
async function commitPick(button, value) {
  const key = button?.dataset.pick, previous = app.cfg[key];
  closePick();
  if (!key || String(previous) === String(value)) return;
  app.cfg[key] = value; paintPick(button, value);
  try {
    await cfgSet({ [key]: value });
  } catch (error) {
    app.cfg[key] = previous; renderPicks(); toast(String(error), true); return;
  }
  renderPicks();
  renderList();
  try { button.focus({ preventScroll: true }); } catch { /* bouton retiré */ }
}
document.addEventListener("pointerdown", (event) => {
  if (event.pointerType === "mouse" && event.button !== 0) return;
  const option = event.target.closest?.(".qpick-opt");
  if (option && pickDrag.el?.contains(option)) return;
  const button = event.target.closest?.(".qpick-btn");
  if (!button) { if (pickDrag.el && !event.target.closest?.(".qpick")) closePick(); return; }
  if (pickDrag.el && pickDrag.button === button) { closePick(); return; }
  event.preventDefault();
  try { button.focus({ preventScroll: true }); } catch { button.focus(); }
  openPick(button);
  pickDrag.id = event.pointerId; pickDrag.startX = event.clientX; pickDrag.startY = event.clientY; pickDrag.moved = false;
});
document.addEventListener("pointermove", (event) => {
  if (!pickDrag.el || pickDrag.id !== event.pointerId) return;
  if (Math.hypot(event.clientX - pickDrag.startX, event.clientY - pickDrag.startY) > 6) pickDrag.moved = true;
  const option = pickOptionAt(event.clientX, event.clientY); if (!option) return;
  pickDrag.index = $$(".qpick-opt", pickDrag.el).indexOf(option);
  highlightPick();
});
document.addEventListener("pointerup", (event) => {
  if (!pickDrag.el || pickDrag.id !== event.pointerId) return;
  const button = pickDrag.button, moved = pickDrag.moved;
  pickDrag.id = null;
  const option = pickOptionAt(event.clientX, event.clientY);
  if (option) { commitPick(button, option.dataset.pickValue); return; }
  if (moved) closePick();
});
document.addEventListener("pointercancel", () => { if (pickDrag.el) closePick(); });
document.addEventListener("click", (event) => {
  const option = event.target.closest?.(".qpick-opt");
  if (option) {
    const box = option.closest(".qpick");
    if (box?.classList.contains("open")) { event.preventDefault(); commitPick($(".qpick-btn", box), option.dataset.pickValue); }
    return;
  }
  const button = event.target.closest?.(".qpick-btn");
  if (!button || event.detail !== 0) return;
  if (pickSwallowAt && performance.now() - pickSwallowAt < 500) { pickSwallowAt = 0; return; }
  if (pickDrag.el && pickDrag.button === button) closePick(); else openPick(button);
});
document.addEventListener("keydown", (event) => {
  if (!pickDrag.el) return;
  const button = pickDrag.button;
  if (event.target !== button && !pickDrag.el.contains(event.target)) return;
  const options = $$(".qpick-opt", pickDrag.el); if (!options.length) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    pickDrag.index = (pickDrag.index + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length;
    highlightPick();
  } else if (event.key === "Home" || event.key === "End") {
    event.preventDefault(); pickDrag.index = event.key === "Home" ? 0 : options.length - 1; highlightPick();
  } else if (event.key === "Enter" || event.key === " ") {
    event.preventDefault();
    if (event.key === " ") pickSwallowAt = performance.now();
    const option = options[pickDrag.index]; if (option) commitPick(button, option.dataset.pickValue);
  } else if (event.key === "Escape" || event.key === "Tab") {
    if (event.key === "Escape") event.preventDefault();
    closePick();
  }
});
