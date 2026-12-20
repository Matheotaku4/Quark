"use strict";
// Navigation, bibliothèque (liste groupée / grille), fiche de jeu et accueil.

const NAV = [["home", "x.home"], ["store", "x.store"], ["mygames", "x.mygames"], ["library", "nav.library"], ["downloads", "pv.transfers"]];
const ST_ORDER = ["playing", "backlog", "finished", "dropped", "none"];
const SORTS = { name: (a, b) => a.name.localeCompare(b.name, locale()), recent: (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0), added: (a, b) => b.addedAt - a.addedAt,
  playtime: (a, b) => b.playtimeSecs - a.playtimeSecs, favorites: (a, b) => (b.favorite - a.favorite) || (b.lastPlayed || 0) - (a.lastPlayed || 0) };

function srcLabel(g) {
  const raw = g.sourceLabel || "";
  if (raw === "Locale" || raw === "Local") return t("source.local");
  if (raw === "Plusieurs" || raw === "Multiple") return t("source.multiple");
  return raw;
}

function renderTop() {
  const activeDownloads = typeof QuarkQueue !== "undefined" && QuarkQueue.active();
  $("#top-tabs").innerHTML = NAV.map(([k, l]) => `<button data-view="${k}" class="${app.view === k ? "on" : ""}">${esc(t(l))}${k === "downloads" && activeDownloads ? '<i class="pip"></i>' : ""}</button>`).join("");
  const grid = app.cfg.view === "grid", upd = app.upd && app.upd.newer;
  $("#top-right").innerHTML = `<button class="tb" data-act="proton" title="${esc(t("proton.title"))}">${ic("wine")}</button><button class="tb" data-act="toggle-view" title="${esc(t("x.view"))}">${ic(grid ? "list" : "grid")}</button>
    <button class="tb" data-act="add" title="${esc(t("x.add"))}">${ic("plus")}</button><button class="tb" data-act="palette" title="${esc(t("x.search"))}">${ic("search")}</button>
    <button class="tb" data-act="updates" title="${esc(t("x.updates"))}">${ic("down")}${upd ? '<i class="pip"></i>' : ""}</button>
    ${QuarkDeck.available() ? `<button class="tb${QuarkDeck.active() ? " on" : ""}" data-act="deck" title="${esc(t("deck.mode"))}">${ic("gamepad")}</button>` : ""}
    <button class="tb ${app.view === "settings" ? "on" : ""}" data-act="settings" title="${esc(t("settings.title"))}">${ic("gear")}</button><span class="vsep"></span>
    <button class="wb" data-win="win_minimize">${ic("min")}</button><button class="wb" data-win="win_toggle_maximize">${ic("max")}</button><button class="wb x" data-win="win_close">${ic("x")}</button>`;
  document.body.dataset.view = app.view; document.body.classList.toggle("grid", grid && app.view === "library");
}

// ---------- liste ----------
function filtered() {
  const q = norm(app.query.trim()), f = app.f;
  return app.data.games.filter((g) => (!f.status || g.status === f.status) && (!f.genre || g.genres.includes(f.genre)) && (!f.tag || g.tags.includes(f.tag)) && (!f.fav || g.favorite)
    && (!q || norm([g.name, g.developer, ...g.tags, ...g.genres].join(" ")).includes(q))).sort(SORTS[app.cfg.library_sort] || SORTS.name);
}
function groupOf(g) {
  switch (app.cfg.group_by) {
    case "status": return [g.status, t("status." + g.status)];
    case "store": return [srcLabel(g), srcLabel(g)];
    case "genre": return [g.genres[0] || "—", g.genres[0] || "—"];
    case "year": return [(g.released || "").slice(0, 4) || "—", (g.released || "").slice(0, 4) || "—"];
    default: return ["", ""];
  }
}
function row(g) {
  const live = app.running.has(g.id), art = g.iconUrl || g.coverUrl;
  const sub = live ? `<em data-live="${g.id}">${clock(elapsed(g.id))}</em>` : `${esc(rel(g.lastPlayed))} · ${hm(g.playtimeSecs)}`;
  return `<button class="row${g.id === app.sel ? " sel" : ""}${live ? " live" : ""}${app.marked.has(g.id) ? " marked" : ""}" data-id="${g.id}" style="${accent(g)}">
    <i class="ico">${art ? `<img src="${esc(art)}" alt="" loading="lazy">` : esc(g.monogram)}</i>
    <span class="meta"><b>${esc(g.name)}</b><small>${sub}</small></span>
    ${app.marked.has(g.id) ? `<i class="check">${ic("check")}</i>` : ""}</button>`;
}
function renderMarks() {
  renderList();
  if (document.body.classList.contains("grid")) renderSheet();
}

// Au-delà de quelques centaines de jeux, seules les lignes visibles existent
// dans le DOM. La bibliothèque reste légère même avec des milliers de fiches.
const VIRTUAL_THRESHOLD = 300;

function listEntries(list) {
  const by = app.cfg.group_by;
  if (by === "none") return list.map((g) => ({ kind: "row", g }));
  const m = new Map();
  for (const g of list) { const [k, l] = groupOf(g); (m.get(k) || m.set(k, { l, items: [], c: g.statusColor }).get(k)).items.push(g); }
  let keys = [...m.keys()];
  keys = by === "status" ? keys.sort((a, b) => ST_ORDER.indexOf(a) - ST_ORDER.indexOf(b)) : by === "year" ? keys.sort().reverse() : keys.sort((a, b) => a.localeCompare(b, locale()));
  const entries = [];
  for (const key of keys) {
    const group = m.get(key), collapsed = app.collapsed.has(key);
    entries.push({ kind: "group", key, label: group.l, count: group.items.length, color: group.c, collapsed, dot: by === "status" && key !== "none" });
    if (!collapsed) for (const g of group.items) entries.push({ kind: "row", g });
  }
  return entries;
}

function entryMarkup(entry) {
  if (entry.kind === "row") return row(entry.g);
  return `<h4 data-group="${esc(entry.key)}" class="${entry.collapsed ? "cl" : ""}">${ic("caret")}${entry.dot ? `<i class="dot" style="background:${entry.color}"></i>` : ""}<span>${esc(entry.label)}</span><em>${entry.count}</em></h4>`;
}

function listMetrics(entries) {
  const rowHeight = parseInt(getComputedStyle(document.body).getPropertyValue("--row-h")) || 54;
  const groupHeight = 36;
  const offsets = [0];
  for (const entry of entries) offsets.push(offsets[offsets.length - 1] + (entry.kind === "group" ? groupHeight : rowHeight));
  return { offsets, rowHeight, total: offsets[offsets.length - 1] };
}

function renderVirtualWindow() {
  const virtual = app.vlist, el = $("#list");
  if (!virtual || !el) return;
  const viewport = el.clientHeight || 640;
  const [start, end] = QuarkHTML.visibleRange(virtual.offsets, el.scrollTop, viewport, 3);
  const top = virtual.offsets[start], bottom = virtual.total - virtual.offsets[end];
  el.innerHTML = `${top ? `<div style="height:${top}px"></div>` : ""}${virtual.entries.slice(start, end).map(entryMarkup).join("")}${bottom ? `<div style="height:${bottom}px"></div>` : ""}`;
}

function revealSelected() {
  const el = $("#list");
  if (!el) return;
  if (!app.vlist) { const active = $(".row.sel", el); active && active.scrollIntoView({ block: "nearest" }); return; }
  const index = app.vlist.entries.findIndex((entry) => entry.kind === "row" && entry.g.id === app.sel);
  if (index < 0) return;
  const top = app.vlist.offsets[index], bottom = app.vlist.offsets[index + 1];
  if (top < el.scrollTop || bottom > el.scrollTop + el.clientHeight) {
    el.scrollTop = Math.max(0, top - 8);
    renderVirtualWindow();
  }
}

let listScrollFrame = 0;
let listScrollBound = false;
function renderVirtualSoon() {
  if (!app.vlist || listScrollFrame) return;
  listScrollFrame = requestAnimationFrame(() => { listScrollFrame = 0; renderVirtualWindow(); });
}
function bindListScroll() {
  if (listScrollBound) return;
  const el = $("#list");
  if (!el) return;
  listScrollBound = true;
  el.addEventListener("scroll", renderVirtualSoon);
  // La largeur et la hauteur visibles changent avec la fenêtre : une liste
  // virtualisée doit recalculer sa fenêtre, sinon des lignes manquent.
  window.addEventListener("resize", renderVirtualSoon);
}

/// Déplace le focus d'une ligne virtualisée au-delà de la fenêtre rendue.
/// Le mode Deck garde ainsi accès à tous les jeux, pas seulement aux lignes
/// présentes dans le DOM.
function stepVirtualRow(direction) {
  if (direction !== "up" && direction !== "down") return false;
  const virtual = app.vlist, el = $("#list"), active = document.activeElement?.closest?.(".row");
  if (!virtual || !el || !active) return false;
  const index = virtual.entries.findIndex((entry) => entry.kind === "row" && entry.g.id === active.dataset.id);
  if (index < 0) return false;
  const delta = direction === "down" ? 1 : -1;
  for (let next = index + delta; next >= 0 && next < virtual.entries.length; next += delta) {
    const entry = virtual.entries[next];
    if (entry.kind !== "row") continue;
    const top = virtual.offsets[next];
    if (top < el.scrollTop || top + virtual.rowHeight > el.scrollTop + el.clientHeight) {
      el.scrollTop = Math.max(0, top - el.clientHeight / 2);
      renderVirtualWindow();
    }
    const row = $$(".row", el).find((node) => node.dataset.id === entry.g.id);
    if (!row) return false;
    row.focus({ preventScroll: true });
    return true;
  }
  return false;
}
if (typeof window !== "undefined") window.QuarkList = { step: stepVirtualRow };

function renderList() {
  const list = filtered(), el = $("#list");
  if (!el) return;
  bindListScroll();
  const entries = listEntries(list);
  const virtual = list.length > VIRTUAL_THRESHOLD;
  app.vlist = virtual ? { entries, ...listMetrics(entries) } : null;
  if (virtual) renderVirtualWindow();
  else el.innerHTML = entries.map(entryMarkup).join("");
  if (!list.length) el.innerHTML = `<div class="none">${esc(app.data.games.length ? t("list.empty") : t("list.emptyLibrary"))}</div>`;
  $("#count").textContent = t(list.length === 1 ? "library.countOne" : "library.countMany", { n: list.length });
  $("#lib-title").textContent = t("nav.library");
  revealSelected();
  $("#fl-btn").classList.toggle("on", !!(app.f.status || app.f.genre || app.f.tag || app.f.fav));
  renderBatch();
}
function savedViews() {
  return Array.isArray(app.cfg?.library_views) ? app.cfg.library_views : [];
}

function applyView(view) {
  app.viewId = view ? view.id : "";
  app.f = { status: view?.status || "", genre: view?.genre || "", tag: view?.tag || "", fav: !!view?.fav };
  app.query = view?.query || "";
  const q = $("#q"); if (q) q.value = app.query;
  const patch = {};
  if (view?.sort && view.sort !== app.cfg.library_sort) patch.library_sort = view.sort;
  if (view?.groupBy && view.groupBy !== app.cfg.group_by) patch.group_by = view.groupBy;
  return Object.keys(patch).length ? cfgSet(patch) : Promise.resolve();
}

function renderSide() {
  $("#q").placeholder = t("search.library");
  const genres = [...new Set(app.data.games.flatMap((g) => g.genres))].sort(), tags = [...new Set(app.data.games.flatMap((g) => g.tags))].sort();
  const views = savedViews();
  const viewOptions = `<option value="">${esc(t("views.none"))}</option>` + views.map((v) => `<option value="${esc(v.id)}" ${app.viewId === v.id ? "selected" : ""}>${esc(v.name)}</option>`).join("");
  $("#fl-pop").innerHTML = `<div class="viewbox"><label>${esc(t("views.label"))}</label><select id="view-select">${viewOptions}</select>
      <div class="vrow"><input type="text" id="view-name" maxlength="40" spellcheck="false" autocomplete="off" placeholder="${esc(t("views.namePlaceholder"))}"><button class="btn sm" id="view-save">${esc(t("views.save"))}</button></div>
      <div class="foot l"><button class="btn sec sm" id="view-delete" ${views.some((v) => v.id === app.viewId) ? "" : "disabled"}>${esc(t("views.delete"))}</button></div></div>
    <label>${esc(t("status.label"))}</label>${sel("f-status", [["", t("x.allStatuses")], ...ST_ORDER.map((s) => [s, t("status." + s)])], app.f.status)}
    <label>${esc(t("overview.genres"))}</label>${sel("f-genre", [["", t("x.allGenres")], ...genres.map((x) => [x, x])], app.f.genre)}
    <label>${esc(t("overview.tags"))}</label>${sel("f-tag", [["", t("x.allTags")], ...tags.map((x) => [x, x])], app.f.tag)}
    ${sw("f-fav", t("x.favOnly"), "", app.f.fav)}<button class="btn sec sm" data-act="reset-filters">${esc(t("x.reset"))}</button>`;
  const nameInput = $("#view-name");
  const activeView = views.find((v) => v.id === app.viewId);
  if (nameInput && activeView) nameInput.value = activeView.name;
  const viewSelect = $("#view-select");
  if (viewSelect) viewSelect.onchange = () => run(async () => {
    const view = views.find((v) => v.id === viewSelect.value) || null;
    await applyView(view);
    renderSide(); renderList(); if (document.body.classList.contains("grid")) renderSheet();
  });
  const viewSave = $("#view-save");
  if (viewSave) viewSave.onclick = () => run(async () => {
    const input = $("#view-name");
    const name = (input?.value || "").trim();
    if (!name) { toast(t("views.nameRequired"), true); input?.focus(); return; }
    if (name.length > 40) { toast(t("views.nameTooLong"), true); return; }
    const list = savedViews().slice();
    const target = list.find((v) => v.name.toLowerCase() === name.toLowerCase()) || list.find((v) => v.id === app.viewId);
    const view = { id: target?.id || `v-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`, name,
      query: app.query.trim(), status: app.f.status || "", genre: app.f.genre || "", tag: app.f.tag || "", fav: !!app.f.fav,
      sort: app.cfg.library_sort || "name", groupBy: app.cfg.group_by || "status" };
    if (target) list[list.indexOf(target)] = view; else list.push(view);
    await cfgSet({ library_views: list });
    app.viewId = view.id;
    renderSide();
    toast(t("views.saved"));
  });
  const viewDelete = $("#view-delete");
  if (viewDelete) viewDelete.onclick = () => run(async () => {
    if (!app.viewId) return;
    await cfgSet({ library_views: savedViews().filter((v) => v.id !== app.viewId) });
    app.viewId = "";
    renderSide();
    toast(t("views.deleted"));
  });
  $("#fl-label").textContent = t("x.filters");
  $("#sort").innerHTML = ["recent", "name", "playtime", "added", "favorites"].map((k) => `<option value="${k}" ${app.cfg.library_sort === k ? "selected" : ""}>${esc(k === "favorites" ? t("detail.favorite") : t("sort." + k))}</option>`).join("");
  $("#group").innerHTML = ["status", "store", "genre", "year", "none"].map((k) => `<option value="${k}" ${app.cfg.group_by === k ? "selected" : ""}>${esc(t("x.groupBy"))} · ${esc(({ status: t("status.label"), store: t("overview.source"), genre: t("overview.genres"), year: t("overview.released"), none: "—" })[k])}</option>`).join("");
}

// ---------- grille ----------
function renderGrid() {
  const list = filtered(), tile = Math.round(app.cfg.grid_tile_width || 170);
  return `<div class="gridwrap"><div class="gridbar"><span>${esc(L("Largeur des vignettes", "Tile width"))}</span><input id="grid-width" type="range" min="120" max="320" step="10" value="${tile}"><output id="grid-width-val">${tile}px</output></div><div class="grid" style="--tile:${tile}px">${list.map((g) => `<button class="tile${app.running.has(g.id) ? " live" : ""}${app.marked.has(g.id) ? " marked" : ""}" data-id="${g.id}" style="${accent(g)}">
    <div class="cover" style="${g.coverUrl ? `background-image:url('${esc(g.coverUrl)}')` : ""}">${g.coverUrl ? "" : `<b>${esc(g.monogram)}</b>`}${g.favorite ? `<span class="fav">${ic("star", "on")}</span>` : ""}${app.marked.has(g.id) ? `<span class="check">${ic("check")}</span>` : ""}</div>
    <span class="meta"><b>${esc(g.name)}</b><small>${hm(g.playtimeSecs)}</small></span></button>`).join("")}</div>${list.length ? "" : `<div class="none">${esc(t("list.empty"))}</div>`}</div>`;
}

let gridWidthTimer;
function bindGridWidth() {
  const input = $("#grid-width"); if (!input) return;
  const apply = (value) => {
    app.cfg.grid_tile_width = value;
    const grid = $("#sheet .grid"); grid && grid.style.setProperty("--tile", `${value}px`);
    const out = $("#grid-width-val"); out && (out.textContent = `${value}px`);
  };
  input.oninput = () => {
    const value = +input.value;
    apply(value);
    clearTimeout(gridWidthTimer);
    gridWidthTimer = setTimeout(() => cfgSet({ grid_tile_width: value }).catch(() => {}), 250);
  };
  input.onchange = () => { clearTimeout(gridWidthTimer); cfgSet({ grid_tile_width: +input.value }).catch(() => {}); };
}

// ---------- fiche de jeu ----------
const iconBtn = (act, icn, color, title, on) => `<button class="ib${on ? " on" : ""}" data-act="${act}" style="--c:${color}" title="${esc(title)}">${ic(icn, on ? "on" : "")}</button>`;
function renderGame(g) {
  const live = app.running.has(g.id), r = app.running.get(g.id), art = g.heroUrl || g.coverUrl;
  const tabs = gameTabs(g);
  if (!tabs.some(([id]) => id === app.tab)) app.tab = tabs[0]?.[0] || "overview";
  const placement = app.cfg.game_actions === "beside_play";
  const actions = `<div class="acts">${iconBtn("fav", "star", "#ffc94d", t(g.favorite ? "detail.unfavorite" : "detail.favorite"), g.favorite)}${iconBtn("gsettings", "gear", "var(--accent)", t("x.settingsGame"))}${iconBtn("customize", "edit", "#ffc94d", t("x.customize"))}${iconBtn("log", "log", "#4cd07d", t("x.logBtn"))}${iconBtn("remove", "trash", "var(--danger)", t("x.remove"))}</div>`;
  return `<div class="gp" style="${accent(g)};--logo-scale:${(g.logoScale || 100) / 100}">
    <div class="gh">
      <div class="gh-art" style="${art ? `background-image:url('${esc(art)}')` : ""}"></div>${art ? "" : `<span class="gh-mono">${esc(g.monogram)}</span>`}<div class="gh-fade"></div>
      <div class="gh-top">${document.body.classList.contains("grid") ? `<button class="btn sec sm back" data-act="back">${ic("back")}${esc(t("x.back"))}</button>` : ""}<span id="pdb"></span><span class="sp"></span>${placement ? "" : actions}</div>
      <div class="gh-main">
        ${g.logoUrl ? `<span class="logo-wrap" id="logo-wrap"><img class="logo" src="${esc(g.logoUrl)}" alt="${esc(g.name)}" draggable="false"></span>` : `<h1>${esc(g.name)}</h1>`}
        <div class="act">
          <button class="play${live ? " run" : ""}" data-act="play">${ic(live ? "stop" : "play")}${esc(t(live ? (r.stopping ? "detail.stopping" : "detail.stop") : "detail.play"))}</button>
          ${live ? `<span class="clock" data-live="${g.id}">${clock(elapsed(g.id))}</span>` : ""}${placement ? actions : ""}
        </div>
        ${g.exeMissing ? `<span class="warn">⚠ ${esc(t("detail.exeMissing"))}</span>` : ""}
      </div>
    </div>
    ${!(app.cfg.save_root || "").trim() ? `<div class="savebanner">${ic("folder")}${esc(t("saves.disabled"))}</div>` : ""}
    <div class="gb"><div class="gcol"><div class="tabs">${tabs.map(([k, l]) => `<button data-tab="${k}" class="${app.tab === k ? "on" : ""}">${esc(t(l))}</button>`).join("")}</div><div id="tabc"></div></div>
      <aside class="ov" id="ov"></aside></div></div>`;
}
function startLogoResize() {
  const g = game(app.sel);
  if (!g?.logoUrl) return;
  const current = Math.max(50, Math.min(200, Number(g.logoScale) || 100));
  modal(`<h2>${esc(t("x.logoResize"))}</h2>
    <p class="desc">${esc(t("x.logoResizeHint"))}</p>
    <div class="logosize"><img class="logo" id="logo-preview" src="${esc(g.logoUrl)}" alt="${esc(g.name)}" style="max-height:calc(130px * ${current / 100});max-width:min(100%, calc(80% * ${current / 100}))"></div>
    <label class="fl"><span>${esc(t("x.logoResize"))}</span><input id="logo-scale" type="range" min="50" max="200" step="1" value="${current}"></label>
    <div class="kv"><span>${esc(t("x.logoResize"))}</span><b id="logo-scale-val">${current} %</b></div>
    ${foot(t("x.save"))}`);
  const input = $("#logo-scale"), output = $("#logo-scale-val"), preview = $("#logo-preview");
  if (!input || !output || !preview) return;
  const apply = (value) => {
    output.textContent = `${value} %`;
    preview.style.maxHeight = `calc(130px * ${value / 100})`;
    preview.style.maxWidth = `min(100%, calc(80% * ${value / 100}))`;
    $("#logo-wrap")?.style.setProperty("--logo-scale", value / 100);
  };
  input.oninput = () => apply(+input.value);
  $("#ok").onclick = () => run(async () => {
    const value = +input.value;
    await gameSet(g.id, { logo_scale: value });
    g.logoScale = value;
    closeModal();
    renderSheet();
    toast(t("toast.saved"));
  });
}

function weeks(g) {
  const w = new Array(12).fill(0), now = Date.now() / 1000;
  for (const s of g.sessions) { const i = 11 - Math.floor((now - s.start) / 604800); if (i >= 0 && i < 12) w[i] += s.secs; }
  return w;
}
function storePlaytimeRow(g) {
  const secs = (app.cache.playtime || {})[g.id];
  return secs ? `<div class="kv"><span>${esc(L("Temps de jeu boutique", "Store playtime"))}</span><b>${esc(hm(secs))}</b></div>` : "";
}
function renderOverview(g) {
  const live = app.running.has(g.id), row2 = (l, v) => (v ? `<div class="kv"><span>${esc(l)}</span><b>${v}</b></div>` : "");
  $("#ov").innerHTML = `<h3>${esc(t("x.overview"))}</h3>${row2(t("overview.playtime"), hm(g.playtimeSecs + (live ? elapsed(g.id) : 0)))}<div id="store-playtime" style="display:contents">${storePlaytimeRow(g)}</div>${row2(t("overview.lastPlayed"), esc(live ? t("detail.playingNow") : rel(g.lastPlayed)))}
    ${row2(t("x.sessions"), g.sessions.length)}${row2(t("overview.genres"), esc(g.genres.join(" · ")))}${row2(t("overview.developer"), esc(g.developer))}${row2(t("overview.released"), esc(g.released))}${row2(t("overview.source"), esc(srcLabel(g)))}
    ${g.installations.length > 1 ? `<div class="hr"></div><h3>${esc(t("installs.title"))}</h3>${g.installations.map((i) => `<button class="instrow${i.active ? " on" : ""}" data-installation="${esc(i.id)}"><b>${esc(i.label)}</b><small>${esc(i.path || i.exe)}</small></button>`).join("")}` : ""}
    <div class="hr"></div><div id="hltb"><h3 class="blue">HowLongToBeat</h3><div class="dim">…</div></div>`;
}
function stopMedia() {
  exitCinema();
  if (app.hls) { app.hls.destroy(); app.hls = null; }
}

function exitCinema() {
  const state = app.cinema;
  if (!state) return;
  app.cinema = null;
  document.body.classList.remove("cinema");
  state.video.classList.remove("cinema-video");
  if (state.holder.isConnected) state.holder.replaceWith(state.video);
  else state.video.remove();
  if (!state.deck) invoke("win_set_fullscreen", { active: false }).catch(() => {});
}

function toggleCinema(video) {
  if (app.cinema) { exitCinema(); return; }
  const holder = document.createElement("div");
  video.before(holder);
  document.body.append(video);
  video.classList.add("cinema-video");
  document.body.classList.add("cinema");
  app.cinema = { video, holder, deck: document.body.classList.contains("deck") };
  if (!app.cinema.deck) invoke("win_set_fullscreen", { active: true }).catch(() => {});
  video.focus?.();
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && app.cinema) { event.preventDefault(); exitCinema(); }
});

function animateTab() {
  const box = $("#tabc"); if (!box) return;
  box.classList.remove("tab-anim"); void box.offsetWidth; box.classList.add("tab-anim");
}

function watchTab() {
  const box = $("#tabc");
  if (!box || box.dataset.watched) return;
  box.dataset.watched = "1";
  new MutationObserver(animateTab).observe(box, { childList: true });
}

function renderTab(g) {
  stopMedia();
  const box = $("#tabc"); if (!box) return;
  watchTab();
  if (app.tab === "news") return loadNews(g);
  if (app.tab === "media") return loadMedia(g);
  if (app.tab === "shots") return loadShots(g);
  if (app.tab === "ach") return loadAchievements(g);
  if (app.tab === "notes") return renderNotesTab(g);
  if (app.tab === "launch") return renderLaunchTab(g);
  if (app.tab === "log") return loadLogTab(g);
  if (app.tab === "mods") { box.innerHTML = renderMods(g); if (app.mods.report) bindMods(g, app.mods.report); return; }
  if (app.tab === "overview") return renderOverviewTab(g);
  const w = weeks(g), max = Math.max(1, ...w), list = g.sessions.slice().reverse().slice(0, 40);
  box.innerHTML = `<div class="sec0"><h3>${esc(t("x.weeks"))}<span>${esc(hm(w[11]))}</span></h3><div class="bars">${w.map((v, i) => `<i class="${i === 11 ? "now " : ""}${v ? "v" : ""}" style="height:${Math.max(6, (v / max) * 100)}%" title="${hm(v)}"></i>`).join("")}</div></div>
    <div class="sec0"><h3>${esc(t("activity.recent"))}</h3>${list.length ? `<div class="sess">${list.map((s) => `<div><span>${date(s.start)}</span><span>${hm(s.secs)}</span></div>`).join("")}</div>` : `<div class="dim">${esc(t("activity.empty"))}</div>`}</div>`;
}

function renderOverviewTab(g) {
  const tags = g.tags.length ? `<div class="taglist">${g.tags.map((tag) => `<span>${esc(tag)}</span>`).join("")}</div>` : "";
  const about = g.description ? `<p class="abouttext">${esc(g.description)}</p>` : `<p class="dim">${esc(t("x.noDescription"))}</p>`;
  const metadataState = QuarkMetadata.state(g, app.cfg);
  const metadata = metadataState === "hidden"
    ? ""
    : `<div class="foot l"><button class="btn sec sm" id="rawg-complete">${ic("refresh")}${esc(t(metadataState === "refresh" ? "rawg.refresh" : "rawg.complete"))}</button></div>`;
  $("#tabc").innerHTML = `<div class="sec0"><h3>${esc(t("overview.about"))}</h3>${about}${tags}${metadata}</div>
    <div class="sec0"><h3>${esc(t("overview.details"))}</h3><div class="kv"><span>${esc(t("overview.developer"))}</span><b>${esc(g.developer || "—")}</b></div>
    <div class="kv"><span>${esc(t("overview.genres"))}</span><b>${esc(g.genres.join(" · ") || "—")}</b></div><div class="kv"><span>${esc(t("overview.released"))}</span><b>${esc(g.released || "—")}</b></div>
    <div class="kv"><span>${esc(t("overview.added"))}</span><b>${esc(date(g.addedAt))}</b></div><div class="kv"><span>${esc(t("overview.source"))}</span><b>${esc(srcLabel(g))}</b></div></div>
    <div class="sec0"><h3>${esc(L("Jeux proches dans ta bibliothèque", "Similar games in your library"))}</h3><div id="reco-list"><div class="dim">${esc(t("log.loading"))}</div></div></div>
    <div class="sec0"><h3>${esc(L("Métadonnées étendues", "Extended metadata"))}</h3><div id="extmeta-box"><div class="dim">${esc(t("log.loading"))}</div></div></div>`;
  const complete = $("#rawg-complete");
  if (complete) complete.onclick = () => {
    if (metadataState === "link") return rawgModal(g.id, g.name);
    run(async () => {
      setGame(await invoke("game_metadata_fetch", { id: g.id }));
      renderAll();
      toast(t("rawg.completed"));
    });
  };
  loadRecommendations(g);
  loadExtendedMetadata(g);
}

function recoReason(r) {
  const parts = [];
  if (r.sharedGenres?.length) parts.push(r.sharedGenres.join(", "));
  if (r.sharedTags?.length) parts.push(r.sharedTags.map((tag) => `#${tag}`).join(" "));
  if (r.sessionBonus) parts.push(L("même période", "same period"));
  return parts.join(" · ");
}

function paintRecommendations(g, list) {
  const box = $("#reco-list"); if (!box || app.sel !== g.id) return;
  if (!list.length) { box.innerHTML = `<div class="dim">${esc(L("Pas encore assez de jeux proches dans la bibliothèque.", "Not enough similar games in the library yet."))}</div>`; return; }
  box.innerHTML = `<div class="reco-grid">${list.map((r) => {
    const x = game(r.id); if (!x) return "";
    const art = x.coverUrl || x.iconUrl;
    return `<button class="tile sm reco-tile" data-id="${esc(x.id)}" data-go="library" style="${accent(x)}"><div class="cover" style="${art ? `background-image:url('${esc(art)}')` : ""}">${art ? "" : `<b>${esc(x.monogram)}</b>`}</div><span class="meta"><b>${esc(x.name)}</b><small>${esc(recoReason(r))}</small></span></button>`;
  }).join("")}</div>`;
}

async function loadRecommendations(g) {
  const cache = (app.cache.reco ||= {});
  if (cache[g.id]) paintRecommendations(g, cache[g.id]);
  try {
    const list = await invoke("game_recommendations", { id: g.id });
    cache[g.id] = list;
    if (app.sel === g.id && app.tab === "overview") paintRecommendations(g, list);
  } catch { const box = $("#reco-list"); if (box && !cache[g.id]) box.innerHTML = `<div class="dim">—</div>`; }
}

function paintExtendedMetadata(g, data) {
  const box = $("#extmeta-box"); if (!box || app.sel !== g.id) return;
  const providers = data?.providers || [];
  if (!providers.length) {
    box.innerHTML = `<p class="hint">${esc(L("Aucune extension ne fournit de métadonnées. Ajoute une extension avec des fournisseurs d'images, de descriptions ou de notes.", "No extension provides metadata. Add an extension with image, description or rating providers."))}</p><div class="foot l"><button class="btn sec sm" data-ext-open>${esc(t("settings.extensions"))}</button></div>`;
    const open = $("[data-ext-open]", box); if (open) open.onclick = () => { app.stab = "extensions"; setView("settings"); };
    return;
  }
  const kindLabel = { image: L("Images", "Images"), description: L("Descriptions", "Descriptions"), rating: L("Notes", "Ratings") };
  box.innerHTML = `<div class="extmeta-providers">${providers.map((p) => {
    const head = `<div class="extmeta-head"><b>${esc(p.providerName)}</b><small>${esc(p.extensionName)} · ${esc(kindLabel[p.kind] || p.kind)}</small></div>`;
    const items = p.items || [];
    if (p.error) return `<div class="extmeta-prov">${head}<p class="weberr">${esc(p.error)}</p></div>`;
    if (!items.length) return `<div class="extmeta-prov">${head}<p class="dim">${esc(L("Aucun résultat.", "No result."))}</p></div>`;
    if (p.kind === "image") return `<div class="extmeta-prov">${head}<div class="extmeta-imgs">${items.map((it) => it.value.startsWith("https://") ? `<button type="button" class="extmeta-img" ${it.link ? `data-open="${esc(it.link)}"` : ""} title="${esc(it.title || p.providerName)}"><img loading="lazy" src="${esc(it.value)}" alt="${esc(it.title || "")}"></button>` : "").join("")}</div></div>`;
    if (p.kind === "rating") return `<div class="extmeta-prov">${head}<div class="extmeta-ratings">${items.map((it) => `<span class="badge">${esc(typeof it.value === "string" && it.value !== it.title ? `${it.value} · ${it.title}` : it.value)}</span>`).join("")}</div>${items[0]?.link ? `<button class="lnk" data-open="${esc(items[0].link)}">${esc(L("Source", "Source"))} →</button>` : ""}</div>`;
    return `<div class="extmeta-prov">${head}<ul class="extmeta-desc">${items.map((it) => `<li>${esc(it.value)}${it.link ? ` <button class="lnk" data-open="${esc(it.link)}">${esc(L("Source", "Source"))}</button>` : ""}</li>`).join("")}</ul></div>`;
  }).join("")}</div><div class="foot l"><button class="btn sec sm" id="extmeta-refresh">${ic("refresh")}${esc(L("Actualiser", "Refresh"))}</button></div>`;
  const refresh = $("#extmeta-refresh", box); refresh && (refresh.onclick = () => { delete (app.cache.extmeta ||= {})[g.id]; loadExtendedMetadata(g, true); });
}

async function loadExtendedMetadata(g, force) {
  const cache = (app.cache.extmeta ||= {});
  if (cache[g.id] && !force) { paintExtendedMetadata(g, cache[g.id]); return; }
  const box = $("#extmeta-box"); if (box && !cache[g.id]) box.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`;
  try {
    const data = await invoke("game_metadata_extended", { id: g.id });
    cache[g.id] = data;
    if (app.sel === g.id && app.tab === "overview") paintExtendedMetadata(g, data);
  } catch (error) { if (box && app.sel === g.id) box.innerHTML = `<div class="dim">${esc(bt(error))}</div>`; }
}

function renderNotesTab(g) {
  $("#tabc").innerHTML = `<div class="sec0"><h3>${esc(t("tab.notes"))}</h3><textarea id="game-notes" class="notesbox" placeholder="${esc(t("notes.placeholder"))}">${esc(g.notes)}</textarea>
    <div class="foot l"><button class="btn sm" id="notes-save">${esc(t("x.save"))}</button></div></div>`;
  $("#notes-save").onclick = () => run(async () => { await invoke("set_notes", { id: g.id, notes: $("#game-notes").value }); g.notes = $("#game-notes").value; toast(t("toast.saved")); });
}

function installerFlow(g, path) {
  return new Promise((resolve) => {
    const type = path.toLowerCase().endsWith(".msi") ? "MSI" : "EXE";
    let settled = false;
    let started = false;
    // Ferme la modale sans rappeler le hook de fermeture, puis résout le flux.
    const finish = (value) => {
      if (settled) return;
      settled = true;
      setModalCloseHook(null);
      closeModal();
      resolve(value);
    };
    // Échap ou clic sur le fond : résout le flux pour que l'appelant ne reste
    // jamais bloqué en attente.
    const armDismiss = (value) => {
      setModalCloseHook(() => {
        if (settled) return;
        settled = true;
        resolve(value);
      });
    };
    modal(`<h2>${esc(t("installer.confirm"))}</h2><div class="kv"><span>${esc(t("installer.file"))}</span><b class="path">${esc(path)}</b></div><div class="kv"><span>${esc(t("launch.prefix"))}</span><b class="path">${esc(g.prefix)}</b></div><div class="kv"><span>Runtime</span><b>${esc(g.proton)}</b></div><div class="kv"><span>Type</span><b>${esc(type)}</b></div><div class="foot"><button class="btn sec" id="installer-abort">${esc(t("add.cancel"))}</button><button class="btn" id="ok">${esc(t("installer.run"))}</button></div>`, true);
    armDismiss(null);
    $("#installer-abort").onclick = () => finish(null);
    $("#ok").onclick = () => {
      if (started) return;
      started = true;
      modal(`<h2>${esc(t("installer.title"))}</h2><p>${esc(t("installer.running"))}</p><div class="foot"><button class="btn sec" id="installer-cancel">${esc(t("installer.cancel"))}</button></div>`, true);
      setModalCloseHook(() => {
        // Pendant l'installation, Échap ou le fond demandent l'annulation mais
        // gardent la modale ouverte jusqu'à la fin du processus.
        invoke("installer_cancel", { id: g.id }).catch(() => {});
        return false;
      });
      const cancel = $("#installer-cancel");
      if (cancel) cancel.onclick = () => invoke("installer_cancel", { id: g.id }).catch((error) => toast(String(error), true));
      invoke("installer_run", { id: g.id, path }).then((result) => {
        if (settled) return;
        const ok = result.exitCode === 0;
        modal(`<h2>${esc(t(ok ? "installer.done" : "installer.failed"))}</h2><div class="kv"><span>Code</span><b>${result.exitCode}</b></div><div class="kv"><span>${esc(L("Durée", "Duration"))}</span><b>${result.durationSecs}s</b></div><div class="foot l"><button class="btn sec sm" id="installer-log">${ic("log")}${esc(t("installer.openLog"))}</button><button class="btn sm" id="installer-exe">${ic("folder")}${esc(t("installer.chooseExe"))}</button><button class="btn sec" id="installer-close">${esc(t("x.close"))}</button></div>`, true);
        // Une installation réussie garde la fiche même si l'exe n'est pas
        // encore choisi ; seule une installation échouée est abandonnée.
        const doneValue = ok ? g : null;
        armDismiss(doneValue);
        const log = $("#installer-log");
        if (log) log.onclick = () => invoke("open_url", { target: result.log }).catch((error) => toast(String(error), true));
        const close = $("#installer-close");
        if (close) close.onclick = () => finish(doneValue);
        const exeButton = $("#installer-exe");
        if (exeButton) exeButton.onclick = () => run(async () => {
          const exe = await invoke("pick_executable");
          if (!exe) return;
          const updated = await invoke("patch_game_raw", { id: g.id, patch: { exe } });
          finish(updated);
        });
      }).catch((error) => {
        if (settled) return;
        modal(`<h2>${esc(t("installer.failed"))}</h2><p class="desc">${esc(String(error))}</p><div class="foot"><button class="btn sec" id="installer-close">${esc(t("x.close"))}</button></div>`, true);
        armDismiss(null);
        const close = $("#installer-close");
        if (close) close.onclick = () => finish(null);
      });
    };
  });
}

function renderLaunchTab(g) {
  const opts = [g.launch.gamemode && "GameMode", g.launch.mangohud && "MangoHud", g.launch.gamescope && `gamescope ${g.launch.gamescope_width}×${g.launch.gamescope_height}`, g.launch.gamescope_fps > 0 && `${g.launch.gamescope_fps} Hz`, g.launch.prime && "PRIME", g.launch.gamescope_fsr && "FSR", g.launch.gamescope_hdr && "HDR", g.launch.gamescope_vrr && "VRR", g.umu && "umu"].filter(Boolean);
  $("#tabc").innerHTML = `<div class="sec0"><h3>${esc(t("tab.launch"))}</h3><div class="kv"><span>Runtime</span><b>${esc(g.proton)}</b></div><div class="kv"><span>${esc(t("launch.prefix"))}</span><b class="path">${esc(g.prefix)}</b></div>
    <div class="kv"><span>${esc(t("add.args"))}</span><b>${esc(g.args || "—")}</b></div><div class="kv"><span>${esc(t("launch.options"))}</span><b>${esc(opts.join(" · ") || "—")}</b></div>
    <div class="kv"><span>${esc(t("launch.anticheat"))}</span><b>${esc(g.anticheat || "—")}</b></div>
    <div class="kv"><span>${esc(t("launch.env"))}</span><b>${esc(g.env.length ? g.env.map((e) => e.name).join(", ") : "—")}</b></div>
    <div class="foot l"><button class="btn sec sm" data-act="gsettings">${ic("gear")}${esc(t("x.settingsGame"))}</button><button class="btn sec sm" data-act="open-folder">${ic("folder")}${esc(t("detail.openFolder"))}</button><button class="btn sec sm" id="game-verify">${ic("search")}${esc(t("maint.verify"))}</button><button class="btn sec sm" id="game-clear-cache">${ic("trash")}${esc(t("maint.clearCache"))}</button></div><div id="verify-out"></div></div>
    ${renderSavesPanel(g)}`;
  bindSavesPanel(g);
  const verify = $("#game-verify");
  if (verify) verify.onclick = () => run(async () => {
    const checks = await invoke("game_verify", { id: g.id });
    $("#verify-out").innerHTML = `<div class="maintchecks">${checks.map((check) => `<div class="maintcheck ${esc(check.status)}"><b>${esc(t(check.key))}</b><span>${esc(check.detail || "—")}</span></div>`).join("")}</div>`;
  });
  const clearCache = $("#game-clear-cache");
  if (clearCache) clearCache.onclick = () => run(async () => {
    if (!confirm(t("maint.confirmCache"))) return;
    await invoke("maintenance_clear_cache", { id: g.id });
    toast(t("maint.cleared"));
  });
}

async function loadLogTab(g) {
  const box = $("#tabc"); if (!box) return;
  box.innerHTML = `<div class="sec0"><div class="newshead"><h3>${esc(t("tab.log"))}</h3><button class="btn sec sm" id="log-refresh">${ic("refresh")}${esc(t("x.refresh"))}</button></div><pre class="logbox" id="log-out">${esc(t("log.loading"))}</pre></div>`;
  const load = async () => {
    const o = $("#log-out"); if (!o) return;
    try { const txt = await invoke("read_log", { id: g.id }); o.textContent = txt.trim() ? txt.split("\n").slice(-300).join("\n") : t("log.empty"); }
    catch { o.textContent = t("log.empty"); }
    o.scrollTop = o.scrollHeight;
  };
  $("#log-refresh").onclick = load; load();
}

async function loadMedia(g) {
  const box = $("#tabc"); if (!box) return;
  const cache = (app.cache.media ||= {});
  let m = cache[g.id];
  if (!m) {
    box.innerHTML = `<div class="none">${esc(t("log.loading"))}</div>`;
    m = await invoke("game_media", { id: g.id }).catch((e) => ({ err: String(e) }));
    // Un échec réseau ne doit pas rester collé jusqu'au redémarrage.
    if (m.err) { if (app.sel === g.id && app.tab === "media" && $("#tabc")) box.innerHTML = `<div class="none">${esc(bt(m.err))}</div>`; return; }
    cache[g.id] = m;
  }
  if (app.sel !== g.id || app.tab !== "media" || !$("#tabc")) return;
  const trailer = m.trailers[0];
  const page = m.source === "RAWG" ? t("rawg.openPage") : "Steam";
  box.innerHTML = `${trailer ? `<div class="trailerwrap"><button class="trailerplay" data-trailer="${esc(trailer.video)}" data-poster="${esc(trailer.thumbnail)}"><img src="${esc(trailer.thumbnail)}" alt=""><span class="tplay">${ic("play")}</span></button><div class="trailerbar"><b>${esc(trailer.title || t("x.trailer"))}</b><div class="trailerbar-actions"><label class="trailervol" title="${esc(t("Volume"))}">${ic("volume")}<input type="range" min="0" max="1" step="0.01" value="${mediaSlider()}" aria-label="${esc(t("Volume"))}"></label><button class="btn sec sm" data-open="${esc(trailer.page)}">${ic("ext")}${esc(page)}</button></div></div><p class="trailerfail" hidden>${esc(t("x.trailerUnavailable"))}</p></div>` : `<div class="none">${esc(t("x.noMedia"))}</div>`}
    ${m.screenshots.length ? `<div class="shots">${m.screenshots.map((p, i) => `<button data-shot="${esc(p.full)}" data-shot-index="${i}"><img loading="lazy" decoding="async" src="${esc(p.thumbnail)}" alt=""></button>`).join("")}</div>` : ""}
    ${m.attribution ? `<div class="hint">${esc(t("rawg.attribution"))} · <button class="btn sec sm" data-open="${esc(m.attributionUrl)}">${esc(m.attribution)}</button></div>` : ""}`;
}

const SHOT_PAGE = 24;
const shotDate = (ts) => new Date(ts * 1000).toLocaleString(locale(), { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

async function loadShots(g) {
  const box = $("#tabc"); if (!box) return;
  const cache = (app.cache.shots ||= {});
  let shots = cache[g.id];
  if (!shots) {
    box.innerHTML = `<div class="none">${esc(t("log.loading"))}</div>`;
    shots = await invoke("game_screenshots", { id: g.id }).catch((e) => ({ err: String(e) }));
    if (shots?.err) { if (app.sel === g.id && app.tab === "shots" && $("#tabc")) box.innerHTML = `<div class="none">${esc(bt(shots.err))}</div>`; return; }
    cache[g.id] = shots;
  }
  if (app.sel !== g.id || app.tab !== "shots" || !$("#tabc")) return;
  const pages = (app.shotPage ||= {});
  const p = QuarkHTML.paginate(shots.length, SHOT_PAGE, pages[g.id] || 0);
  pages[g.id] = p.page;
  const slice = shots.slice(p.start, p.end);
  box.innerHTML = `<div class="sec0"><div class="newshead"><h3>${esc(t("x.shots"))}<span>${shots.length}</span></h3><button class="btn sec sm" id="shots-refresh">${ic("refresh")}${esc(t("x.refresh"))}</button></div>
    ${shots.length ? `<div class="shots shotgrid">${slice.map((shot) => `<div class="shotcard"><button class="shot-open" data-shot="${esc(shot.url)}" title="${esc(shot.name)}"><img loading="lazy" decoding="async" src="${esc(shot.url)}" alt=""></button>
      <div class="shotbar"><small>${esc(shotDate(shot.modified))} · ${esc(bytes(shot.bytes))}</small><button class="ib sm" data-shot-open="${esc(shot.path)}" title="${esc(L("Ouvrir dans le lecteur d'images", "Open in image viewer"))}">${ic("ext")}</button><button class="ib sm" data-shot-del="${esc(shot.path)}" title="${esc(t("x.remove"))}">${ic("trash")}</button></div></div>`).join("")}</div>
      ${p.pages > 1 ? `<div class="pages"><button class="btn sec sm" data-shot-page="${p.page - 1}" ${p.page === 0 ? "disabled" : ""}>‹ ${esc(L("Précédent", "Previous"))}</button><span>${p.page + 1} / ${p.pages}</span><button class="btn sec sm" data-shot-page="${p.page + 1}" ${p.page >= p.pages - 1 ? "disabled" : ""}>${esc(L("Suivant", "Next"))} ›</button></div>` : ""}` : `<div class="none">${esc(L("Aucune capture pour ce jeu. Appuie sur F12 pendant une partie.", "No screenshots for this game. Press F12 during a game."))}</div>`}</div>`;
  const refresh = $("#shots-refresh");
  if (refresh) refresh.onclick = () => { delete cache[g.id]; loadShots(g); };
  $$("[data-shot-page]", box).forEach((button) => (button.onclick = () => { pages[g.id] = +button.dataset.shotPage; loadShots(g); }));
  $$("[data-shot-open]", box).forEach((button) => (button.onclick = () => invoke("screenshot_open", { path: button.dataset.shotOpen }).catch((e) => toast(String(e), true))));
  $$("[data-shot-del]", box).forEach((button) => (button.onclick = () => {
    if (!confirm(L("Supprimer cette capture ?", "Delete this screenshot?"))) return;
    run(async () => {
      await invoke("screenshot_delete", { path: button.dataset.shotDel });
      delete cache[g.id];
      toast(L("Capture supprimée.", "Screenshot deleted."));
      if (app.sel === g.id && app.tab === "shots") loadShots(g);
    });
  }));
}

function openImage(url) {
  if (!url) return;
  modal(`<div class="lightbox"><img src="${esc(url)}" alt=""></div><div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  $("#modal .modal")?.classList.add("viewer");
}

const MEDIA_VOLUME_DEFAULT = 0.8;
function mediaSlider() {
  const value = Number(app.cfg.media_volume);
  return Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : MEDIA_VOLUME_DEFAULT;
}
// Courbe logarithmique (20 dB) : la position du curseur est une sensation
// d'écoute, pas une amplitude linéaire.
const mediaVolume = (position) => (position <= 0 ? 0 : Math.pow(10, (position - 1) * 2));
const mediaSliderFromVolume = (volume) => (volume <= 0 ? 0 : Math.min(1, Math.max(0, 1 + Math.log10(volume) / 2)));
let mediaVolumeTimer;
function persistMediaVolume(position) {
  app.cfg.media_volume = position;
  clearTimeout(mediaVolumeTimer);
  mediaVolumeTimer = setTimeout(() => cfgSet({ media_volume: position }).catch(() => {}), 250);
}

function loadHls() {
  if (window.Hls) return Promise.resolve(true);
  if (!app.hlsLoad) app.hlsLoad = new Promise((resolve) => {
    const s = document.createElement("script");
    s.src = "hls.min.js"; s.onload = () => { if (!window.Hls) app.hlsLoad = null; resolve(!!window.Hls); }; s.onerror = () => { app.hlsLoad = null; resolve(false); };
    document.head.append(s);
  });
  return app.hlsLoad;
}

async function playTrailer(btn) {
  const box = btn.closest(".trailerwrap"); if (!box) return;
  const src = btn.dataset.trailer;
  if (!src) return;
  const hlsSrc = /\.m3u8(?:[?#]|$)/i.test(src);
  if (hlsSrc && !(await loadHls())) { box.querySelector(".trailerfail")?.removeAttribute("hidden"); return; }
  if (!btn.isConnected) return;
  const video = document.createElement("video");
  let hls = null, failed = false;
  const fail = () => {
    if (failed) return;
    failed = true;
    hls?.destroy(); app.hls = null;
    if (app.cinema?.video === video) exitCinema();
    video.replaceWith(btn);
    box.querySelector(".trailerfs")?.remove();
    const warn = $(".trailerfail", box);
    if (warn) warn.hidden = false;
  };
  video.controls = video.autoplay = video.playsInline = true;
  video.poster = btn.dataset.poster || "";
  const slider = $(".trailervol input", box);
  let syncingVolume = false;
  const applyVolume = (position) => {
    syncingVolume = true;
    video.volume = mediaVolume(position);
    if (slider) slider.value = String(position);
    syncingVolume = false;
  };
  applyVolume(mediaSlider());
  if (slider) slider.oninput = () => {
    applyVolume(+slider.value);
    persistMediaVolume(+slider.value);
  };
  video.addEventListener("volumechange", () => {
    if (syncingVolume) return;
    const position = mediaSliderFromVolume(video.volume);
    if (slider) slider.value = String(position);
    persistMediaVolume(position);
  });
  video.addEventListener("error", fail, { once: true });
  if (hlsSrc && window.Hls && Hls.isSupported()) {
    hls = app.hls = new Hls({ enableWorker: false, lowLatencyMode: false, backBufferLength: 30 });
    hls.on(Hls.Events.ERROR, (_evt, data) => { if (data.fatal) fail(); });
    hls.on(Hls.Events.MANIFEST_PARSED, () => video.play().catch(() => {}));
    hls.loadSource(src);
    hls.attachMedia(video);
  } else {
    video.src = src;
  }
  btn.replaceWith(video);
  video.addEventListener("dblclick", () => toggleCinema(video));
  const bar = box.querySelector(".trailerbar");
  if (bar) {
    const full = document.createElement("button");
    full.className = "btn sec sm trailerfs";
    full.innerHTML = `${ic("max")}${esc(t("x.fullscreen"))}`;
    full.onclick = () => toggleCinema(video);
    bar.append(full);
  }
  video.play().catch(() => {});
}

// Une image de succès peut manquer ou être refusée : on montre l'icône du
// succès au lieu de laisser l'image cassée (le « ? » de WebKitGTK).
document.addEventListener("error", (event) => {
  const img = event.target;
  if (!(img instanceof HTMLImageElement) || !img.closest(".achico")) return;
  const unlocked = !!img.closest(".ach")?.classList.contains("on");
  const holder = document.createElement("span");
  holder.innerHTML = ic(unlocked ? "star" : "lock");
  img.replaceWith(holder.firstChild);
}, true);

async function loadAchievements(g) {
  const box = $("#tabc"); if (!box) return;
  const cache = (app.cache.ach ||= {});
  let a = cache[g.id];
  if (!a) {
    box.innerHTML = `<div class="none">${esc(t("log.loading"))}</div>`;
    a = await invoke("game_achievements", { id: g.id }).catch((e) => ({ err: String(e) }));
    if (a.err) { if (app.sel === g.id && app.tab === "ach" && $("#tabc")) box.innerHTML = `<div class="none">${esc(bt(a.err))}</div>`; return; }
    cache[g.id] = a;
  }
  if (app.sel !== g.id || app.tab !== "ach" || !$("#tabc")) return;
  const pct = a.total ? Math.round((a.unlocked / a.total) * 100) : 0;
  box.innerHTML = `<div class="achhead"><h3>${esc(t("x.ach"))}<span>${a.unlocked} / ${a.total}</span></h3><div class="pbar"><i style="width:${pct}%"></i></div><small>${pct} % · ${esc(a.provider === "local" ? L("fichier local", "local file") : a.provider)}</small></div>
    <div class="achlist">${a.rows.map((r) => `<div class="ach ${r.unlocked ? "on" : ""}"><div class="achico">${r.iconUrl ? `<img src="${esc(r.iconUrl)}" alt="">` : ic(r.unlocked ? "star" : "lock")}</div><div><b>${esc(r.name)}</b><small>${esc(r.description)}</small></div><div class="achmeta">${r.rarity != null ? `<em>${r.rarity.toFixed(1)} %</em>` : ""}<span>${r.unlocked ? ic("check") : Math.round((r.progress || 0) * 100) + " %"}</span></div></div>`).join("")}</div>`;
}
async function loadNews(g, force) {
  const box = $("#tabc"), c = (app.cache.news ||= {});
  if (!g.steamAppId) { box.innerHTML = `<div class="none">${esc(t("x.noAppId"))}</div>`; return; }
  if (!c[g.id] || force) {
    box.innerHTML = `<div class="none">${esc(t("log.loading"))}</div>`;
    const r = await invoke("fetch_news", { appId: g.steamAppId, count: 8 }).catch((e) => ({ err: String(e) }));
    if (!r.err) c[g.id] = r;
    if (app.sel !== g.id || app.tab !== "news" || !$("#tabc")) return;
    if (r.err) { $("#tabc").innerHTML = `<div class="none">${esc(bt(r.err))}</div>`; return; }
  }
  if (app.sel !== g.id || app.tab !== "news" || !$("#tabc")) return;
  const d = c[g.id];
  $("#tabc").innerHTML = `<div class="newshead"><h3>${esc(t("x.news"))}</h3><button class="btn sec sm" data-act="news-refresh">${ic("refresh")}${esc(t("x.refresh"))}</button></div>` +
    (d.err ? `<div class="none">${esc(bt(d.err))}</div>` : d.length ? d.map((n, i) => `<details class="news"><summary><small>${esc(n.feed)}${n.author ? " · " + esc(n.author) : ""} · ${esc(rel(n.date))}</small><b>${esc(n.title)}</b><p>${esc(n.excerpt)}</p></summary>
      <div class="nbody">${esc(n.body)}</div><button class="btn sec sm" data-open="${esc(n.url)}">${ic("ext")}${esc(n.url ? "Steam" : "")}</button></details>`).join("") : `<div class="none">${esc(t("x.noNews"))}</div>`);
}
function hltbBar(h, playtimeSecs) {
  const main = Number(h.main) || 0, extra = Number(h.mainExtra) || main, total = Number(h.completionist) || extra || main;
  if (!total) return `<div class="dim">—</div>`;
  const pct = (value) => Math.max(0, Math.min(100, (value / total) * 100));
  const mainPct = pct(main), extraPct = pct(extra);
  const current = (playtimeSecs || 0) / 3600;
  const currentPct = pct(current);
  return `<div class="hltb-bar" title="${esc(t("hltb.current", { hours: hrs(current) }))}">
      <span class="hltb-seg main" style="width:${mainPct}%"></span>
      <span class="hltb-seg extra" style="left:${mainPct}%;width:${Math.max(0, extraPct - mainPct)}%"></span>
      <span class="hltb-seg compl" style="left:${extraPct}%;width:${Math.max(0, 100 - extraPct)}%"></span>
      <i class="hltb-dot" style="left:${currentPct}%"></i>
    </div>
    <div class="hltb-scale"><span>0 h</span><span>${hrs(total)}</span></div>
    <div class="hltb-legend">
      <span style="--c:#2e9bff"><i></i>${esc(t("x.main"))} · ${hrs(main)}</span>
      <span style="--c:#ffc94d"><i></i>${esc(t("x.extra"))} · ${hrs(extra)}</span>
      <span style="--c:#4cd07d"><i></i>${esc(t("x.compl"))} · ${hrs(total)}</span>
      <span style="--c:#fff"><i></i>${esc(t("hltb.you"))} · ${hrs(current)}</span>
    </div>`;
}

async function loadExtras(g) {
  const c = (app.cache.hltb ||= {}), p = (app.cache.pdb ||= {}), pt = (app.cache.playtime ||= {});
  if ((g.provider === "gog" || g.provider === "epic") && g.providerProductId && !(g.id in pt)) {
    invoke("game_playtime", { id: g.id }).then((r) => {
      if (Number.isFinite(r) && r >= 0) pt[g.id] = r;
      if (app.sel === g.id) { const sp = $("#store-playtime"); if (sp) sp.innerHTML = storePlaytimeRow(g); }
    }).catch(() => {});
  }
  if (!(g.id in c)) { const r = await invoke("fetch_hltb", { title: g.name }).catch(() => null); if (r) c[g.id] = r; }
  if (g.steamAppId && !(g.id in p)) { const r = await invoke("fetch_protondb", { appId: g.steamAppId }).catch(() => null); if (r) p[g.id] = r; }
  if (app.sel !== g.id) return;
  const h = c[g.id], box = $("#hltb"), d = p[g.id], b = $("#pdb");
  if (box) {
    const played = g.playtimeSecs + (app.running.has(g.id) ? elapsed(g.id) : 0);
    box.innerHTML = `<h3 class="blue">HowLongToBeat</h3>${h ? `${hltbBar(h, played)}<button class="lnk" data-open="${esc(h.url)}">${esc(t("x.hltbLink"))} →</button>` : `<div class="dim">—</div>`}`;
  }
  if (b && d) b.innerHTML = `<span class="badge" style="--bc:${cssColor(d.color)}" title="${esc(d.label)}">${esc(d.tier)} · ProtonDB</span>`;
}

// ---------- accueil ----------
function homeRandomGames() {
  const pool = (app.pv?.data?.games || []).filter((g) => g.provider !== "steam");
  if (!pool.length) return [];
  if (!app.homeRandom) {
    const shuffled = pool.slice();
    for (let i = shuffled.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
    }
    app.homeRandom = shuffled.slice(0, 8);
  }
  return app.homeRandom;
}

function homeProviderTile(g) {
  const label = PV_LABEL[g.provider] || g.provider;
  const color = PV_COLOR[g.provider] || "var(--accent)";
  const cover = g.coverUrl
    ? `<div class="cover" style="background-image:url('${esc(g.coverUrl)}')"></div>`
    : `<div class="cover"><b>${esc((g.title || "?").slice(0, 1).toUpperCase())}</b></div>`;
  return `<button class="tile sm" data-pv-home data-provider="${esc(g.provider)}" data-product="${esc(g.productId)}" style="--h:210;--g:${color}">${cover}<span class="meta"><b>${esc(g.title)}</b><small>${esc(label)}</small></span></button>`;
}

function renderHome() {
  const games = app.data.games.slice().sort(SORTS[app.cfg.home_sort] || SORTS.recent), list = games.filter((g) => g.heroUrl || g.coverUrl).slice(0, 6), n = list.length;
  app.hi = n ? (app.hi || 0) % n : 0; const g = list[app.hi] || games[0];
  const discover = homeRandomGames();
  if (!g) {
    if (!discover.length) return `<div class="empty"><h2>${esc(t("empty.title"))}</h2><p>${esc(t("empty.subtitle"))}</p><button class="btn" data-act="add">${esc(t("empty.add"))}</button></div>`;
    return `<div class="home"><section class="rail"><h3>${esc(t("x.discover"))}<button class="tb" data-act="shuffle-home" title="${esc(t("x.shuffle"))}" aria-label="${esc(t("x.shuffle"))}">${ic("refresh")}</button></h3><div class="cards">${discover.map(homeProviderTile).join("")}</div></section></div>`;
  }
  const rail = (title, items) => (items.length ? `<section class="rail"><h3>${esc(title)}</h3><div class="cards">${items.slice(0, 12).map((x) => `<button class="tile sm" data-id="${x.id}" data-go="library" style="${accent(x)}"><div class="cover" style="${x.coverUrl ? `background-image:url('${esc(x.coverUrl)}')` : ""}">${x.coverUrl ? "" : `<b>${esc(x.monogram)}</b>`}</div><span class="meta"><b>${esc(x.name)}</b><small>${hm(x.playtimeSecs)}</small></span></button>`).join("")}</div></section>` : "");
  const by = (f) => games.filter(f);
  return `<div class="home"><div class="gh big" style="${accent(g)}"><div class="gh-art" style="${g.heroUrl || g.coverUrl ? `background-image:url('${esc(g.heroUrl || g.coverUrl)}')` : ""}"></div>${g.heroUrl || g.coverUrl ? "" : `<span class="gh-mono">${esc(g.monogram)}</span>`}<div class="gh-fade"></div>
    <div class="gh-main">${g.logoUrl ? `<img class="logo" src="${esc(g.logoUrl)}" alt="">` : `<h1>${esc(g.name)}</h1>`}<div class="sub"><span>${esc(rel(g.lastPlayed))}</span><span>${hm(g.playtimeSecs)}</span></div>
      <div class="act"><button class="play" data-id="${g.id}" data-go="library" data-launch="1">${ic("play")}${esc(t("detail.play"))}</button><button class="btn sec" data-id="${g.id}" data-go="library">${esc(t("x.overview"))}</button></div></div>
    ${n > 1 ? `<div class="dots">${list.map((_, i) => `<button data-hi="${i}" class="${i === app.hi ? "on" : ""}"></button>`).join("")}</div>` : ""}</div>
    ${rail(t("x.continue"), by((x) => x.lastPlayed).sort(SORTS.recent))}${rail(t("x.favorites"), by((x) => x.favorite))}${rail(t("x.backlog"), by((x) => x.status === "backlog"))}
    ${discover.length ? `<section class="rail"><h3>${esc(t("x.discover"))}<button class="tb" data-act="shuffle-home" title="${esc(t("x.shuffle"))}" aria-label="${esc(t("x.shuffle"))}">${ic("refresh")}</button></h3><div class="cards">${discover.map(homeProviderTile).join("")}</div></section>` : ""}</div>`;
}
// ---------- orchestration ----------
function renderLoadError() {
  const message = app.data?.loadError;
  let banner = $("#loaderr");
  if (!message) { banner?.remove(); return; }
  if (!banner) {
    banner = document.createElement("div");
    banner.id = "loaderr";
    banner.className = "loaderr";
    document.body.append(banner);
  }
  banner.innerHTML = `<div><b>${esc(t("load.title"))}</b><span>${esc(message)}</span><code>${esc(app.data.configPath || "")}</code></div><button class="btn sec sm" id="loaderr-copy">${esc(t("pv.copyPath"))}</button>`;
  $("#loaderr-copy").onclick = () => {
    navigator.clipboard?.writeText(app.data.configPath || "").catch(() => {});
    toast(t("pv.copied"));
  };
}

function renderSheet() {
  stopMedia();
  stopMyGames();
  const el = $("#sheet"), v = app.view;
  if (v === "bigpicture") { el.innerHTML = renderBigPicture(); bindBigPicture(); return; }
  if (v === "settings") { el.innerHTML = renderSettings(); bindSettings(); if (app.stab === "providers") providersLoad().catch(() => {}); return; }
  if (v === "home") { el.innerHTML = renderHome(); providersLoad().catch(() => {}); return; }
  if (v === "store") { el.innerHTML = renderStore(); bindStore(); storeEnter(); return; }
  if (v === "mygames") { el.innerHTML = renderMyGames(); bindMyGames(); providersLoad(); return; }
  if (v === "downloads") { el.innerHTML = renderDownloads(); paintQueueModal(); return; }
  if (document.body.classList.contains("grid") && !app.open) { el.innerHTML = renderGrid(); bindGridWidth(); return; }
  const g = game(app.sel);
  if (!g) {
    const empty = !app.data.games.length;
    el.innerHTML = empty
      ? `<div class="empty"><h2>${esc(t("library.title"))}</h2><p>${esc(t("list.emptyLibrary"))}</p><button class="btn" data-act="add">${esc(t("empty.add"))}</button></div>`
      : `<div class="empty"><h2>${esc(t("empty.title"))}</h2><p>${esc(t("empty.subtitle"))}</p><button class="btn" data-act="add">${esc(t("empty.add"))}</button></div>`;
    return;
  }
  el.innerHTML = renderGame(g); renderOverview(g); renderTab(g); loadExtras(g);
}
function renderAll() { renderTop(); renderSide(); renderList(); renderSheet(); renderLoadError(); QuarkDeck.refocus(); }
function updateSelection() {
  if (app.vlist) { renderVirtualWindow(); revealSelected(); return; }
  $$("#list .row").forEach((row) => row.classList.toggle("sel", row.dataset.id === app.sel));
  revealSelected();
}
function select(id) {
  if (!app.navLock) rememberNav();
  app.sel = id; app.open = true; app.tab = defaultDetailTab(game(id));
  try { localStorage.setItem("quark.sel", id); } catch {}
  updateSelection(); renderSheet(); $("#sheet").scrollTop = 0; QuarkDeck.refocus();
}
function setView(v) {
  if (v !== app.view && !app.navLock) rememberNav();
  app.view = v; renderAll(); $("#sheet").scrollTop = 0; if (v === "mygames") providersLoad();
}
