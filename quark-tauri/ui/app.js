"use strict";
// Actions, événements globaux, palette de commandes et démarrage.

const acts = {
  play: () => {
    const g = game(app.sel); if (!g) return;
    if (app.running.has(g.id)) return acts.stop();
    const launching = (app.launching ||= new Set());
    if (launching.has(g.id)) return;
    launching.add(g.id);
    return run(async () => {
      try {
        setGame(await invoke("launch_game", { id: g.id }));
        // Un jeu Steam est lancé par Steam : Quark ne peut pas suivre son PID
        // et ne doit donc pas afficher un faux bouton Stop.
        if (!g.launchViaSteam) app.running.set(g.id, { id: g.id, elapsed: 0, at: Date.now(), label: "" });
        toast(t("toast.launched", { name: g.name }));
        renderList(); renderSheet();
      } finally {
        launching.delete(g.id);
      }
    });
  },
  // La manette et le mode Deck passent aussi par ici : un appui involontaire
  // ne doit pas tuer une partie sans confirmation.
  stop: () => {
    const g = game(app.sel); if (!g || !app.running.has(g.id)) return;
    modal(`<h2>${esc(t("detail.stop"))}</h2><p class="desc">${esc(t("detail.stopBody", { name: g.name }))}</p>${foot(t("detail.stop"), "red")}`);
    $("#ok").onclick = () => run(async () => {
      closeModal();
      const r = await invoke("stop_game", { id: g.id });
      app.running.set(g.id, { ...app.running.get(g.id), ...r, at: Date.now(), stopping: true });
      renderList(); renderSheet();
    });
  },
  fav: () => run(async () => { const g = game(app.sel); if (!g) return; setGame(await invoke("set_favorite", { id: g.id, favorite: !g.favorite })); renderList(); renderSheet(); }),
  gsettings: () => gameSettingsModal(), customize: () => customizeModal(), log: () => logModal(), remove: () => removeModal(), add: () => addModal(),
  settings: () => { if (app.view === "settings") setView("library"); else { app.settingsQuery = ""; setView("settings"); } }, close: () => closeModal(), palette: () => palette(), updates: () => updatesModal(), deck: () => QuarkDeck.toggle(), transfers: () => transfersModal(),
  back: () => goBack(),
  "shuffle-home": () => { app.homeRandom = null; renderSheet(); },
  proton: () => protonManagerModal(),
  "toggle-view": () => run(async () => { rememberNav(); await cfgSet({ view: app.cfg.view === "grid" ? "list" : "grid" }); app.open = false; app.view = "library"; renderAll(); }),
  "news-refresh": () => { const g = game(app.sel); g && loadNews(g, true); },
  "reset-filters": () => { app.f = { status: "", genre: "", tag: "", fav: false }; renderSide(); renderList(); renderSheet(); },
  "open-folder": () => run(() => invoke("open_folder", { id: app.sel })),
  "remove-marked": () => batchRemoveModal(), "batch-remove": () => batchRemoveModal(), "batch-status": () => batchStatusModal(), "batch-fav": () => batchFavorite(),
  "batch-clear": () => { app.marked.clear(); renderMarks(); },
};

// ---------- historique de navigation (boutons souris) ----------
function navSnapshot() { return { view: app.view, sel: app.sel, open: app.open, tab: app.tab }; }
function sameNav(a, b) { return !!a && !!b && a.view === b.view && a.sel === b.sel && a.open === b.open && a.tab === b.tab; }
function rememberNav() {
  if (app.navLock) return;
  const current = navSnapshot(), last = app.nav.back[app.nav.back.length - 1];
  if (sameNav(current, last)) return;
  app.nav.back.push(current);
  if (app.nav.back.length > 80) app.nav.back.shift();
  app.nav.fwd.length = 0;
}
function applyNav(state) {
  app.navLock = true;
  app.view = state.view;
  app.sel = state.sel;
  app.open = state.open;
  app.tab = state.tab || defaultDetailTab(game(state.sel));
  try { state.sel && localStorage.setItem("quark.sel", state.sel); } catch {}
  renderAll();
  app.navLock = false;
}
function goBack() {
  if ($("#modal").firstChild) return closeModal();
  if (app.cinema) return exitCinema();
  const previous = app.nav.back.pop();
  if (!previous) {
    if (app.open && document.body.classList.contains("grid")) { app.open = false; renderSheet(); }
    return;
  }
  app.nav.fwd.push(navSnapshot());
  applyNav(previous);
}
function goForward() {
  const next = app.nav.fwd.pop();
  if (!next) return;
  app.nav.back.push(navSnapshot());
  applyNav(next);
}

let navButtonAt = 0;
function mouseNavigation(event) {
  if (event.button !== 3 && event.button !== 4) return;
  event.preventDefault();
  const now = Date.now();
  if (now - navButtonAt < 180) return;
  navButtonAt = now;
  event.button === 3 ? goBack() : goForward();
}
document.addEventListener("mouseup", mouseNavigation);
document.addEventListener("auxclick", mouseNavigation);

function quitConfirm(payload) {
  const sessions = payload?.sessions || 0, installers = payload?.installers || 0;
  if (!sessions && !installers) return;
  modal(`<h2>${esc(t("quit.title"))}</h2><p class="desc">${esc(t("quit.body", { sessions, installers }))}</p>${foot(t("quit.confirm"), "red")}`);
  $("#ok").onclick = () => run(async () => {
    closeModal();
    await invoke("quit_app");
  });
}

let ctxGame = null;
function closeContextMenu() { const m = $("#ctxmenu"); ctxGame = null; document.body.classList.remove("ctx-open"); if (m) { m.hidden = true; m.innerHTML = ""; } }
function showLogoMenu(event, g) {
  event.preventDefault();
  ctxGame = g.id;
  const m = $("#ctxmenu");
  m.innerHTML = `<div class="ctxhead">${esc(g.name)}</div><button data-ctx="logo-scale">${ic("scaling")}<span>${esc(t("x.logoResize"))}</span></button>`;
  m.hidden = false;
  document.body.classList.add("ctx-open");
  const r = m.getBoundingClientRect();
  m.style.left = `${Math.min(event.clientX, innerWidth - r.width - 8)}px`;
  m.style.top = `${Math.min(event.clientY, innerHeight - r.height - 8)}px`;
}

function showContextMenu(event, g) {
  event.preventDefault();
  ctxGame = g.id;
  // Un clic droit dans la sélection garde tous les jeux marqués ; hors
  // sélection, il repart d'une seule fiche comme un gestionnaire de fichiers.
  const multi = app.marked.has(g.id) && app.marked.size > 1;
  if (!app.marked.has(g.id)) {
    app.marked.clear();
    renderMarks();
  }
  const changed = app.sel !== g.id;
  const gridClosed = document.body.classList.contains("grid") && !app.open;
  app.sel = g.id; app.open = true;
  if (changed) { app.tab = defaultDetailTab(game(g.id)); try { localStorage.setItem("quark.sel", g.id); } catch {} }
  updateSelection();
  if (multi) renderBatch();
  if ((changed || gridClosed) && app.view === "library") renderSheet();
  const item = (action, icn, label, color) => `<button data-ctx="${action}" style="--c:${color || "currentColor"}">${ic(icn)}<span>${esc(label)}</span></button>`;
  const providerUninstall = (g.provider === "epic" || g.provider === "gog") && g.providerProductId;
  const deleteItem = multi
    ? item("remove-marked", "trash", `${t("batch.remove")} · ${app.marked.size}`, "var(--danger)")
    : providerUninstall ? item("provider-uninstall", "trash", t("pv.uninstall"), "var(--danger)") : item("remove", "trash", t("x.remove"), "var(--danger)");
  const m = $("#ctxmenu");
  m.innerHTML = `<div class="ctxhead">${esc(multi ? t("batch.selected", { n: app.marked.size }) : g.name)}</div>
    ${item("play", app.running.has(g.id) ? "stop" : "play", t(app.running.has(g.id) ? "detail.stop" : "detail.play"), "var(--accent)")}
    ${item("gsettings", "gear", t("x.settingsGame"), "var(--accent)")}${item("customize", "edit", t("x.customize"), "#ffc94d")}
    ${item("log", "log", t("x.logBtn"), "#4cd07d")}${item("open-folder", "folder", t("detail.openFolder"))}
    <div class="ctxsep"></div>${item("fav", "star", t(g.favorite ? "detail.unfavorite" : "detail.favorite"), "#ffc94d")}
    <div class="ctxsep"></div>
    <div class="ctxgroup"><button data-ctx="status-menu" class="has-sub" aria-haspopup="menu" aria-expanded="false"><i class="ctxdot" style="background:${g.status === "none" ? "var(--text-faint)" : g.statusColor}"></i><span>${esc(t("status.menu"))}</span><em>${esc(t("status." + g.status))}</em></button>
    <div class="ctxsub" role="menu">${ST_ORDER.map((s) => `<button data-ctx="status:${s}" class="${g.status === s ? "on" : ""}"><span>${esc(t("status." + s))}</span></button>`).join("")}</div></div>
    <div class="ctxsep"></div>${deleteItem}`;
  m.hidden = false;
  document.body.classList.add("ctx-open");
  const r = m.getBoundingClientRect();
  m.style.left = `${Math.min(event.clientX, innerWidth - r.width - 8)}px`;
  m.style.top = `${Math.min(event.clientY, innerHeight - r.height - 8)}px`;
}

// ---------- palette (Ctrl+K) ----------
function palette() {
  app.pal = { q: "", i: 0 };
  const root = $("#modal");
  if (!root.firstChild) modalReturnFocus = document.activeElement && document.activeElement !== document.body ? document.activeElement : null;
  modalCloseHook = null;
  root.innerHTML = `<div class="scrim" data-act="close-scrim"><div class="pal" role="dialog" aria-modal="true"><input id="pq" placeholder="${esc(t("x.palette"))}" autocomplete="off" spellcheck="false"><div class="res" id="pres"></div></div></div>`;
  const input = $("#pq"); input.focus(); input.oninput = () => { app.pal = { q: input.value, i: 0 }; palList(); }; palList();
}
function palItems() {
  const q = norm(app.pal.q.trim());
  const games = app.data.games.filter((g) => !q || norm(g.name).includes(q)).sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0)).slice(0, 8).map((g) => ({ label: g.name, hint: rel(g.lastPlayed), go: () => { app.view = "library"; renderAll(); select(g.id); }, play: g.id }));
  const providerGames = (app.pv?.data?.games || []).filter((g) => !q || norm(g.title).includes(q)).slice(0, 6).map((g) => ({ label: g.title, hint: PV_LABEL[g.provider] || g.provider, icon: "grid", action: true, go: () => {
    if (typeof pvLoadPrefs === "function") pvLoadPrefs();
    app.pv.q = g.title;
    app.pv.providers?.clear?.();
    app.pv.state = "all";
    app.pv.shown = typeof PV_PAGE === "number" ? PV_PAGE : 24;
    clearTimeout(app.pv.searchT);
    app.view = "mygames";
    renderAll();
    $("#sheet").scrollTop = 0;
  } }));
  const settingHits = q && typeof settingsPaletteMatches === "function"
    ? (() => { try { return (settingsPaletteMatches(app.pal.q.trim()) || []).slice(0, 8).map((entry) => ({ label: L("Réglages · ", "Settings · ") + entry.label, hint: L("Ouvrir ce réglage", "Open this setting"), icon: "gear", action: true, go: () => { app.stab = entry.id; app.settingsQuery = ""; setView("settings"); } })); } catch { return []; } })()
    : [];
  const actions = [[t("add.title"), addModal, "plus"], [t("settings.title"), () => { app.settingsQuery = ""; setView("settings"); }, "gear"], [t("pv.transfers"), () => setView("downloads"), "download"], [t("x.home"), () => setView("home"), "home"], [t("nav.library"), () => setView("library"), "grid"], ...(app.pal.q.trim().length >= 2 ? [[t("web.title"), () => webSearchModal(app.pal.q.trim()), "search"]] : [])].filter(([l]) => !q || norm(l).includes(q)).map(([label, go, icon]) => ({ label, hint: "", go, icon, action: true }));
  return [...games, ...providerGames, ...settingHits, ...actions];
}
function palList() {
  const items = palItems(); app.pal.items = items;
  $("#pres").innerHTML = items.length ? items.map((x, n) => `<button data-n="${n}" class="${n === app.pal.i ? "on" : ""}">${ic(x.action ? x.icon : "play")}<span>${esc(x.label)}</span><small>${esc(x.hint)}</small></button>`).join("") : `<div class="none">${esc(t("x.none"))}</div>`;
}
function palGo(n, play) { const x = app.pal.items[n]; if (!x) return; closeModal(); x.go(); if (play && x.play) setTimeout(acts.play, 0); }

// ---------- événements ----------
document.addEventListener("click", (e) => {
  const trailer = e.target.closest("[data-trailer]");
  if (trailer) { playTrailer(trailer); return; }
  const shot = e.target.closest("[data-shot]");
  if (shot) { e.preventDefault(); openImage(shot.dataset.shot); return; }
  const ctx = e.target.closest("[data-ctx]");
  if (ctx) {
    const action = ctx.dataset.ctx, id = ctxGame;
    if (action === "status-menu") {
      const sub = $("#ctxmenu .ctxsub"), button = $("#ctxmenu .has-sub");
      if (!sub) return;
      const open = !sub.classList.contains("open");
      sub.classList.toggle("open", open);
      button?.setAttribute("aria-expanded", String(open));
      if (open) {
        const group = $("#ctxmenu .ctxgroup")?.getBoundingClientRect();
        if (group) sub.classList.toggle("left", QuarkContextMenu.submenuSide(group.left, group.width, sub.offsetWidth || 190, innerWidth) === "left");
      }
      return;
    }
    closeContextMenu();
    const g = game(id);
    if (!g) return;
    if (action.startsWith("status:")) return run(async () => { setGame(await invoke("set_status", { id: g.id, status: action.slice(7) })); renderList(); renderSheet(); });
    if (action === "open-folder") return run(() => invoke("open_folder", { id: g.id }));
    if (action === "provider-uninstall") return confirmUninstall(g.provider, g.providerProductId);
    if (action === "logo-scale") return startLogoResize();
    app.sel = g.id;
    acts[action]?.();
    return;
  }
  if (!e.target.closest("#ctxmenu")) closeContextMenu();
  const row = e.target.closest("#list .row, #sheet .tile");
  if (row && row.dataset.id) {
    const now = Date.now(), prev = app.lastClick;
    if (prev && prev.id === row.dataset.id && now - prev.at < 360) {
      app.lastClick = null;
      const id = row.dataset.id;
      if (app.sel !== id) select(id);
      setTimeout(acts.play, 0);
      return;
    }
    app.lastClick = { id: row.dataset.id, at: now };
  } else app.lastClick = null;
  const a = e.target.closest("[data-act]");
  if (a && a.dataset.act === "close-scrim") { if (e.target === a) closeModal(); }
  else if (a) { const d = a.closest("details"); d && (d.open = false); acts[a.dataset.act]?.(); }
  // Le body porte aussi data-view : sans ce test, chaque clic relance un rendu complet.
  const v = e.target.closest("[data-view]"); if (v && v.dataset.view !== app.view) setView(v.dataset.view);
  const ph = e.target.closest("[data-pv-home]");
  if (ph) {
    const rec = (app.pv?.data?.games || []).find((g) => g.provider === ph.dataset.provider && g.productId === ph.dataset.product);
    if (rec?.quarkGameId && game(rec.quarkGameId)) {
      app.view = "library"; app.open = true; renderAll(); select(rec.quarkGameId);
    } else {
      app.pv.q = rec?.title || ""; app.pv.providers.clear(); app.pv.state = "all"; app.pv.shown = PV_PAGE;
      app.view = "mygames"; renderAll(); $("#sheet").scrollTop = 0;
    }
    return;
  }
  const inst = e.target.closest("[data-installation]");
  if (inst) { e.preventDefault(); return run(async () => { const g = await invoke("activate_installation", { id: app.sel, installationId: inst.dataset.installation }); setGame(g); renderAll(); toast(t("toast.saved")); }); }
  const r = e.target.closest(".row, .tile") || e.target.closest("[data-go][data-id]");
  if (r && r.dataset.id) {
    if (e.ctrlKey || e.metaKey) { app.marked.has(r.dataset.id) ? app.marked.delete(r.dataset.id) : app.marked.add(r.dataset.id); renderMarks(); return; }
    if (r.dataset.go) {
      rememberNav();
      app.navLock = true;
      app.view = "library"; app.open = true; renderAll(); select(r.dataset.id);
      app.navLock = false;
      if (r.dataset.launch) setTimeout(acts.play, 0);
    } else select(r.dataset.id);
  }
  const gr = e.target.closest("[data-group]"); if (gr) { const k = gr.dataset.group; app.collapsed.has(k) ? app.collapsed.delete(k) : app.collapsed.add(k); renderList(); }
  const tb = e.target.closest("[data-tab]"); if (tb) { app.tab = tb.dataset.tab; $$(".tabs [data-tab]").forEach((b) => b.classList.toggle("on", b === tb)); const g = game(app.sel); g && renderTab(g); }
  const mr = e.target.closest("[data-mods-refresh]"); if (mr) { const g = game(app.sel); if (g) { mr.disabled = true; loadMods(g, true); } }
  const mi = e.target.closest("[data-mods-install]"); if (mi) { installMod(mi.dataset.modsInstall); return; }
  const st = e.target.closest("[data-stab]"); if (st) { app.stab = st.dataset.stab; renderSheet(); $("#sheet").scrollTop = 0; }
  const th = e.target.closest("[data-theme]"); if (th) run(async () => { await cfgSet({ theme: th.dataset.theme }); renderSheet(); });
  const nx = e.target.closest("[data-nexus-key]"); if (nx) { e.preventDefault(); return nexusKeyModal(); }
  const o = e.target.closest("[data-open]"); if (o && o.dataset.open) run(() => invoke("open_url", { target: o.dataset.open }));
  const hi = e.target.closest("[data-hi]"); if (hi) { app.hi = +hi.dataset.hi; app.hTick = 0; renderSheet(); }
  const w = e.target.closest("[data-win]"); if (w) invoke(w.dataset.win, {});
  const pn = e.target.closest("#pres [data-n]"); if (pn) palGo(+pn.dataset.n);
  $$("details.menu[open]").forEach((d) => d.contains(e.target) || (d.open = false));
});
document.addEventListener("contextmenu", (e) => {
  const logo = e.target.closest("#sheet .logo");
  if (logo) { const g = game(app.sel); if (g) showLogoMenu(e, g); return; }
  const title = e.target.closest("#sheet .gh-main h1");
  if (title) { e.preventDefault(); customizeModal(false, "images"); return; }
  const row = e.target.closest("#list .row, #sheet .tile");
  if (!row || !row.dataset.id) return;
  const g = game(row.dataset.id); if (g) showContextMenu(e, g);
});
let qTimer;
$("#q").addEventListener("input", (e) => {
  app.query = e.target.value;
  clearTimeout(qTimer);
  qTimer = setTimeout(() => { renderList(); if (document.body.classList.contains("grid")) renderSheet(); }, 90);
});
document.addEventListener("change", (e) => {
  const id = e.target.id; if (!id) return;
  if (id === "sort") run(() => cfgSet({ library_sort: e.target.value })).then(renderList);
  else if (id === "group") run(() => cfgSet({ group_by: e.target.value })).then(renderList);
  else if (id.startsWith("f-")) { app.f = { status: $("#f-status").value, genre: $("#f-genre").value, tag: $("#f-tag").value, fav: $("#f-fav").checked }; renderList(); if (document.body.classList.contains("grid")) renderSheet(); }
});
document.addEventListener("keydown", (e) => {
  if ($("#wrapped")) return;
  if (app.pal) {
    const n = app.pal.items.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); app.pal.i = (app.pal.i + (e.key === "ArrowDown" ? 1 : n - 1)) % Math.max(1, n); palList(); }
    else if (e.key === "Enter") palGo(app.pal.i, e.shiftKey); else if (e.key === "Escape") closeModal();
    return;
  }
  const ae = document.activeElement;
  // Un bouton focalisé capte Entrée : sans cela, valider un bouton lançait
  // aussi le jeu sélectionné. En grille, la fiche doit être ouverte.
  const typing = /INPUT|TEXTAREA|SELECT/.test(ae.tagName) || !!ae.closest?.("button,a,[role=button]"), lib = app.view === "library" && !$("#modal").firstChild;
  const sheetClosed = document.body.classList.contains("grid") && !app.open;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "q") { e.preventDefault(); run(() => invoke("quit_request")); }
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); palette(); }
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); palette(); }
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a" && lib) { e.preventDefault(); app.marked = new Set(filtered().map((g) => g.id)); renderMarks(); }
  else if (e.key === "Escape") { if (!$("#ctxmenu")?.hidden) { const sub = $("#ctxmenu .ctxsub.open"); if (sub) { sub.classList.remove("open"); $("#ctxmenu .has-sub")?.setAttribute("aria-expanded", "false"); } else closeContextMenu(); } else if ($("#modal").firstChild) closeModal(); else if (app.query) { app.query = $("#q").value = ""; $("#q").blur(); renderList(); } else if (app.view === "settings") setView("library"); }
  else if (e.key === "/" && !typing && lib) { e.preventDefault(); palette(); }
  else if (!typing && lib && !document.body.classList.contains("grid") && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
    e.preventDefault(); const l = filtered(), i = l.findIndex((g) => g.id === app.sel), n = l[Math.max(0, Math.min(l.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))]; n && select(n.id);
  } else if (!typing && lib && !sheetClosed && e.key === "Enter") { e.preventDefault(); acts.play(); }
});

function tick() {
  if (document.hidden) return;
  $$("[data-live]").forEach((el) => (el.textContent = clock(elapsed(el.dataset.live))));
  const bpClock = $("#bp-clock"); if (bpClock) bpClock.textContent = bpClockText();
  if (app.view === "home" && app.cfg.carousel_auto && !$("#modal").firstChild) { app.hTick = (app.hTick || 0) + 1; if (app.hTick >= (app.cfg.carousel_secs || 8)) { app.hTick = 0; app.hi = (app.hi || 0) + 1; renderSheet(); } }
}

function wireSideResize() {
  const handle = $("#side-resize"); if (!handle) return;
  let startX = 0, startWidth = 0, dragging = false;
  handle.addEventListener("mousedown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    dragging = true;
    startX = event.clientX;
    startWidth = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--sidew")) || 300;
    document.body.classList.add("resizing");
  });
  window.addEventListener("mousemove", (event) => {
    if (!dragging) return;
    const width = Math.max(240, Math.min(480, Math.round(startWidth + event.clientX - startX)));
    document.documentElement.style.setProperty("--sidew", `${width}px`);
    app.cfg.sidebar_width = width;
  });
  window.addEventListener("mouseup", () => {
    if (!dragging) return;
    dragging = false;
    document.body.classList.remove("resizing");
    cfgSet({ sidebar_width: Math.round(app.cfg.sidebar_width || 300) }).catch(() => {});
  });
}

function wireVisibility() {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      clearCaches();
      stopMedia();
      if (app.hls) { app.hls.destroy(); app.hls = null; }
      return;
    }
    if (!document.querySelector("#modal .scrim")) { renderList(); if (app.view === "library") renderSheet(); }
  });
}

// ---------- bilan de santé ----------
function healthIssueSignature(report) {
  return (report?.issues || []).filter((issue) => issue.severity === "critical" || issue.severity === "warning").map((issue) => issue.id || issue.code).sort().join(",");
}
function healthBannerDismissed(signature) {
  try { return sessionStorage.getItem("quark.health.dismissed") === signature; } catch { return false; }
}
function renderHealthBanner() {
  const existing = $("#health-banner");
  const issues = app.health?.issues || [];
  const important = issues.filter((issue) => issue.severity === "critical" || issue.severity === "warning");
  if (!important.length || !app.data || app.data.perfProbe) { if (existing) existing.remove(); return; }
  const signature = healthIssueSignature(app.health);
  if (healthBannerDismissed(signature)) { if (existing) existing.remove(); return; }
  let el = existing;
  if (!el) {
    el = document.createElement("div");
    el.id = "health-banner";
    el.className = "health-banner";
    el.setAttribute("role", "status");
    const main = document.querySelector(".main");
    if (main && main.parentNode) main.parentNode.insertBefore(el, main); else document.body.append(el);
  }
  const critical = important.filter((issue) => issue.severity === "critical").length;
  el.innerHTML = `<div class="health-banner-in"><span class="health-banner-dot"></span><span class="health-banner-text">${esc(`${L("Bilan de santé : ", "Health check: ")}${important.length} ${L("point(s) à vérifier", "item(s) to review")}`)}${critical ? ` <small>${esc(`${L("dont ", "including ")}${critical} ${L("critique(s)", "critical")}`)}</small>` : ""}</span><button type="button" class="btn sec sm" data-health-view>${esc(L("Voir", "View"))}</button><button type="button" class="tb" data-health-dismiss aria-label="${esc(L("Masquer", "Dismiss"))}">×</button></div>`;
  const view = el.querySelector("[data-health-view]");
  if (view) view.onclick = () => { app.stab = "about"; app.settingsQuery = ""; setView("settings"); };
  const dismiss = el.querySelector("[data-health-dismiss]");
  if (dismiss) dismiss.onclick = () => { try { sessionStorage.setItem("quark.health.dismissed", signature); } catch {} el.remove(); };
}

/// Remplit les illustrations absentes. Au démarrage, le travail est silencieux
/// (plusieurs jeux peuvent être corrigés d'un coup) ; après un import ou un
/// scan, l'interface annonce le nombre de fiches complétées.
async function backfillArtwork(silent = true) {
  if (app.data?.demo) return 0;
  try {
    const updated = await invoke("backfill_artwork");
    if (Array.isArray(updated) && updated.length) {
      updated.forEach(setGame);
      renderList();
      if (app.view === "library") renderSheet();
      if (!silent) toast(t("artwork.filled", { n: updated.length }));
    }
    return Array.isArray(updated) ? updated.length : 0;
  } catch { return 0; }
}

/// Aide proposée quand un lancement échoue ou quand le jeu s'arrête aussitôt.
/// Un seul endroit pour le journal, la vérification, Proton et ProtonDB.
function launchHelpModal(failure) {
  const failureId = failure.id;
  const name = failure.name || "";
  modal(`<h2>${esc(t("launch.helpTitle"))}</h2>
    <p class="desc">${esc([name, failure.message].filter(Boolean).join(" · "))}</p>
    <p class="hint">${esc(t("launch.helpHint"))}</p>
    <div class="foot l">
      <button class="btn sec sm" data-help-log>${ic("file-text")}${esc(t("launch.helpLog"))}</button>
      <button class="btn sec sm" data-help-verify>${ic("search")}${esc(t("launch.helpVerify"))}</button>
      <button class="btn sec sm" data-help-proton>${ic("wine")}${esc(t("launch.helpProton"))}</button>
      <button class="btn sec sm" data-open="https://www.protondb.com/search?q=${esc(encodeURIComponent(name))}">${ic("ext")}${esc(t("launch.helpProtonDB"))}</button>
    </div>
    <div class="foot"><button class="btn" data-act="close">${esc(t("launch.helpClose"))}</button></div>`, true);
  const log = $("[data-help-log]");
  log && (log.onclick = () => { app.sel = failureId; closeModal(); logModal(); });
  const verify = $("[data-help-verify]");
  verify && (verify.onclick = () => { closeModal(); run(async () => maintCheckModal(await invoke("game_verify", { id: failureId }))); });
  const proton = $("[data-help-proton]");
  proton && (proton.onclick = () => { closeModal(); protonManagerModal(); });
}

async function resolveMissingIds() {
  if (app.idsBusy || app.data?.demo) return;
  app.idsBusy = true;
  try {
    const games = await invoke("resolve_missing_ids");
    if (Array.isArray(games) && games.length) {
      games.forEach(setGame);
      renderList();
      if (app.view === "library") renderSheet();
    }
  } catch {} finally { app.idsBusy = false; }
}
function wireWindow() {
  const d = $("#top");
  d.addEventListener("mousedown", (e) => e.button === 0 && !e.target.closest("button,input") && invoke("win_start_drag", {}));
  d.addEventListener("dblclick", (e) => !e.target.closest("button,input") && invoke("win_toggle_maximize", {}));
  const E = { n: "top:0;left:6px;right:6px;height:4px;cursor:ns-resize", s: "bottom:0;left:6px;right:6px;height:4px;cursor:ns-resize", e: "right:0;top:6px;bottom:6px;width:4px;cursor:ew-resize", w: "left:0;top:6px;bottom:6px;width:4px;cursor:ew-resize", ne: "top:0;right:0;width:8px;height:8px;cursor:nesw-resize", nw: "top:0;left:0;width:8px;height:8px;cursor:nwse-resize", se: "bottom:0;right:0;width:8px;height:8px;cursor:nwse-resize", sw: "bottom:0;left:0;width:8px;height:8px;cursor:nesw-resize" };
  for (const [dir, css] of Object.entries(E)) { const h = Object.assign(document.createElement("div"), { className: "rz" }); h.style.cssText = css; h.onmousedown = (e) => { e.preventDefault(); invoke("win_start_resize", { direction: dir }); }; document.body.append(h); }
}

/// Attend la première image réellement peinte (jaquette de la liste ou logo).
function firstPaintImage() {
  const images = $$("#list img, .tile img, .brand img").slice(0, 12);
  const pending = images.filter((img) => !(img.complete && img.naturalWidth > 0));
  if (!pending.length) return Promise.resolve();
  return new Promise((resolve) => {
    let left = pending.length;
    const timer = setTimeout(done, 4000);
    function done() { clearTimeout(timer); resolve(); }
    function step() { if (--left <= 0) done(); }
    pending.forEach((img) => {
      img.addEventListener("load", step, { once: true });
      img.addEventListener("error", step, { once: true });
    });
  });
}

/// Mesure unique du budget de performance, puis quitte avec le code du seuil.
/// Toute erreur intermédiaire envoie des valeurs au-delà des seuils : le probe
/// quitte vite avec un échec au lieu d'attendre le délai du workflow.
async function runPerfProbe() {
  let firstImageMs = 999999, sheetMs = 999999, idleRssMb = 0, listRows = 99999;
  try {
    await firstPaintImage();
    firstImageMs = Math.round(performance.now());
    await new Promise((resolve) => setTimeout(resolve, 250));
    idleRssMb = await invoke("perf_idle");
    const started = performance.now();
    select(app.data.games[0].id);
    sheetMs = Math.round(performance.now() - started);
    await new Promise((resolve) => setTimeout(resolve, 200));
    listRows = $$("#list .row").length;
  } catch {}
  invoke("perf_report", {
    firstImageMs,
    sheetMs,
    listRows,
    games: app.data?.games?.length || 0,
    idleRssMb,
  }).catch((error) => { document.body.textContent = String(error); });
}

// ---------- captures de référence (--ui-shot) ----------
/// Fige le temps et le hasard pour que deux exécutions donnent le même écran.
function prepareUiShot(data) {
  const nowMs = (Number(data.uiShotNow) || 0) * 1000;
  if (nowMs) {
    const RealDate = Date;
    class FrozenDate extends RealDate {
      constructor(...args) { if (args.length === 0) super(nowMs); else super(...args); }
      static now() { return nowMs; }
    }
    globalThis.Date = FrozenDate;
  }
  let seed = 0x5eed1234;
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let value = seed;
    value = Math.imul(value ^ (value >>> 15), value | 1);
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
  };
  const still = document.createElement("style");
  still.id = "ui-shot-still";
  still.textContent = "*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important;scroll-behavior:auto!important}";
  document.head.append(still);
  // Aucun appel réseau pendant une capture : HowLongToBeat reste vide.
  loadExtras = async () => {
    const box = $("#hltb");
    if (box) box.innerHTML = `<h3 class="blue">HowLongToBeat</h3><div class="dim">—</div>`;
  };
}

/// Scénarios des écrans de référence. Chaque nom existe dans
/// tools/ui-screenshots.sh et dans ui-tests/reference/ui/.
async function runUiShot(screen) {
  try {
    const demoGame = app.data.games.find((item) => item.name === "Hollow Knight") || app.data.games[0] || null;
    if (demoGame) {
      app.sel = demoGame.id;
      app.open = true;
      try { localStorage.setItem("quark.sel", demoGame.id); } catch {}
    }
    const listLayout = () => { app.cfg.view = "list"; applySettings(); };
    const settleOverview = async () => {
      if (demoGame) await Promise.allSettled([loadRecommendations(demoGame), loadExtendedMetadata(demoGame)]);
    };
    if (screen === "library") {
      listLayout();
      app.view = "library";
      app.open = true;
      app.tab = "overview";
      renderAll();
      await settleOverview();
    } else if (screen === "library-grid") {
      app.cfg.view = "grid";
      applySettings();
      app.view = "library";
      app.open = false;
      renderAll();
    } else if (screen === "game-history") {
      listLayout();
      app.view = "library";
      app.open = true;
      app.tab = "hist";
      renderAll();
    } else if (screen === "home") {
      app.pv.data = await invoke("providers_data");
      setView("home");
    } else if (screen === "mygames") {
      app.pv.data = await invoke("providers_data");
      setView("mygames");
    } else if (screen === "settings-appearance") {
      app.stab = "appearance";
      app.settingsQuery = "";
      setView("settings");
    } else if (screen === "settings-defaults") {
      app.stab = "defaults";
      app.settingsQuery = "";
      setView("settings");
    } else if (screen === "add-dialog") {
      listLayout();
      app.view = "library";
      app.open = true;
      app.tab = "overview";
      renderAll();
      await settleOverview();
      addModal();
    } else if (screen === "bigpicture") {
      app.view = "bigpicture";
      app.open = false;
      renderAll();
    } else if (screen === "empty-library") {
      listLayout();
      app.view = "library";
      app.sel = null;
      app.open = true;
      renderAll();
    } else {
      throw new Error(`écran de capture inconnu : ${screen}`);
    }
    await document.fonts.ready.catch(() => {});
    await firstPaintImage();
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await new Promise((resolve) => setTimeout(resolve, 350));
    await invoke("ui_shot_ready");
  } catch (error) {
    await invoke("ui_shot_error", { message: String((error && error.stack) || error) }).catch(() => {});
  }
}

async function boot() {
  wireWindow();
  wireSideResize();
  wireVisibility();
  app.data = await invoke("bootstrap_data");
  if (app.data.uiShot) prepareUiShot(app.data);
  Object.assign(app.cfg, await invoke("get_settings_raw"));
  setRunning(app.data.running);
  applySettings();
  app.view = ({ home: "home", library: "library", store: "store", my_games: "mygames" })[app.cfg.start_page] || "library";
  // Mode console : démarrage direct sur l'accueil Big Picture.
  if (app.cfg.console_mode || app.data.deck) app.view = "bigpicture";
  let saved = null; try { saved = localStorage.getItem("quark.sel"); } catch {}
  app.sel = game(saved) ? saved : filtered()[0]?.id ?? null; app.open = app.cfg.view !== "grid";
  app.tab = defaultDetailTab(game(app.sel));
  renderAll();
  if (app.data.perfProbe) { runPerfProbe(); return; }
  if (app.data.uiShot) { runUiShot(app.data.uiShot); return; }
  invoke("health_check").then((report) => {
    if (!report) return;
    app.health = report;
    renderHealthBanner();
    if (app.view === "settings" && app.stab === "about") renderSheetKeepScroll();
  }).catch(() => {});
  providersLoad().catch(() => {});
  await QuarkDeck.init();
  // Une bibliothèque illisible n'est pas une première installation : le
  // bandeau explique l'erreur au lieu de rejouer l'onboarding.
  if (!app.data.loadError) {
    if (!app.cfg.onboarding_done) onboardingModal();
    else if (app.cfg.last_seen_version !== app.data.version) whatsNewModal();
  }
  invoke("list_runtimes").then((r) => (app.runtimes = r)).catch(() => (app.runtimes = []));
  setTimeout(() => { loadSystemDeps(); }, 700);
  if (app.cfg.onboarding_done && !app.cfg.console_mode && !app.data.deck) setTimeout(() => { checkOrphanPrefixes(); }, 1600);
  if (app.cfg.auto_update) invoke("check_update").then((u) => { app.upd = u; renderTop(); }).catch(() => {});
  await listen("quark://session-started", (e) => { app.running.set(e.payload.id, { id: e.payload.id, elapsed: 0, at: Date.now(), label: e.payload.label }); app.view === "library" && renderList(); app.sel === e.payload.id && renderSheet(); });
  await listen("quark://session-stopping", (e) => { const r = app.running.get(e.payload.id); r && (r.stopping = true); app.view === "library" && app.sel === e.payload.id && renderSheet(); });
  await listen("quark://session-ended", (e) => {
    const { id, secs, game: g } = e.payload; app.running.delete(id); g && setGame(g);
    const n = game(id); n && toast(t("toast.stopped", { name: n.name }) + ` · ${hm(secs)}`); app.view === "library" && renderList(); app.sel === id && app.view === "library" && renderSheet();
  });
  await listen("quark://quit-requested", (e) => quitConfirm(e.payload));
  await listen("quark://gamepad", (e) => QuarkDeck.handle(e.payload.action, e.payload.pressed));
  await listen("quark://gamepad-info", (e) => { QuarkDeck.info(e.payload); if (app.view === "bigpicture" || app.view === "settings") renderSheetKeepScroll(); });
  await listen("quark://auto-backup", (e) => {
    const payload = e.payload || {};
    if (payload.ok) toast(L("Sauvegarde planifiée terminée : {games} jeux, {files} fichiers.", "Scheduled backup finished: {games} games, {files} files.").replace("{games}", payload.games).replace("{files}", payload.files));
    else toast(`${L("Sauvegarde planifiée impossible", "Scheduled backup failed")} : ${payload.error || ""}`, true);
  });
  await listen("quark://provider-install-progress", (e) => providerProgress(e.payload));
  await listen("quark://proton-progress", (e) => protonProgress(e.payload));
  await listen("quark://proton-auto-update", (e) => {
    const payload = e.payload || {};
    const updated = (payload.updated || []).map((u) => `${u.label} ${u.to}`).join(", ");
    if (updated) toast(t("proton.autoUpdated", { names: updated }));
    const failed = (payload.failed || []).map((u) => u.label).join(", ");
    if (failed) toast(t("proton.autoUpdateFailed", { names: failed }), true);
    if ((payload.updated || []).length) {
      invoke("list_runtimes").then((runtimes) => {
        app.runtimes = runtimes;
        if (app.view === "settings") renderSheetKeepScroll();
      }).catch(() => {});
    }
    if (document.querySelector("#proton-rows")) renderProtonManager();
  });
  await listen("quark://launch-failed", (e) => {
    const failure = e.payload || {};
    if (failure.id) { app.running.delete(failure.id); renderList(); }
    launchHelpModal(failure);
  });
  await listen("quark://notice", (e) => toast(e.payload.message, !!e.payload.error));
  await listen("quark://cloud-conflict", (e) => cloudConflictModal(e.payload.id, e.payload.message));
  await listen("quark://screenshot-saved", (e) => {
    toast(t("toast.screenshot", { path: e.payload.path }));
    if (e.payload.id && app.sel === e.payload.id && app.tab === "shots") {
      delete (app.cache.shots ||= {})[app.sel];
      const selected = game(app.sel);
      if (selected) loadShots(selected);
    }
  });
  await listen("quark://extensions-updated", async () => {
    try {
      app.data = await invoke("bootstrap_data");
      if (app.view === "settings" && app.stab === "extensions") renderSheetKeepScroll();
    } catch {}
  });
  await listen("quark://artwork-filled", (e) => {
    const games = Array.isArray(e.payload) ? e.payload : [];
    if (!games.length) return;
    games.forEach(setGame);
    renderList();
    if (app.view === "library" && games.some((g) => g.id === app.sel)) renderSheet();
  });
  await listen("quark://steam-imported", async (e) => {
    const payload = e.payload || {};
    const added = Number(payload.added) || 0;
    const updated = Number(payload.updated) || 0;
    if (!added && !updated) return;
    try {
      const previous = app.sel;
      app.data = await invoke("bootstrap_data");
      setRunning(app.data.running || []);
      if (!app.sel || !game(app.sel)) app.sel = filtered()[0]?.id ?? app.data.games[0]?.id ?? null;
      if (app.sel !== previous) app.tab = defaultDetailTab(game(app.sel));
      renderAll();
      if (added > 0) toast(`${L("Jeux Steam importés : ", "Steam games imported: ")}${added}`);
    } catch {}
    if (app.view === "home" || app.view === "mygames" || (app.view === "settings" && app.stab === "providers")) providersLoad(true).catch(() => {});
  });
  setInterval(tick, 1000);
  setInterval(() => { if (document.hidden) return; run(async () => { setRunning(await invoke("running_games")); if (app.view === "library") renderList(); }); }, 15000);
  setTimeout(resolveMissingIds, 2500);
  setTimeout(() => backfillArtwork(true), 5000);
  if (app.cfg.onboarding_done && !(app.cfg.save_root || "").trim() && !localStorage.getItem("quark.savesFirstRun")) {
    localStorage.setItem("quark.savesFirstRun", "1");
    setTimeout(savesFirstRunModal, 900);
  }
}
boot().catch((e) => { document.body.textContent = String(e); });
