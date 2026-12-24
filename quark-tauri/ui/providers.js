"use strict";
// Mes jeux : bibliothèques Epic / GOG / itch.io, comptes et outils.

// Secours pour les tests isolés qui n'exécutent pas core.js (L y est global).
if (typeof L !== "function") globalThis.L = (fr, en) => (app?.lang === "fr" ? fr : en);

Object.assign(app, {
  pv: {
    data: null,
    overlay: null,
    loading: false,
    error: null,
    q: "",
    providers: new Set(),
    state: "all",
    sort: "title",
    shown: 24,
    coverTried: new Set(),
    coverFailures: new Map(),
    coverQueue: new Set(),
    imgObs: null,
    prefsLoaded: false,
    searchT: null,
    updates: new Map(),
  },
});

const PV_LABEL = { epic: "Epic Games", gog: "GOG", itch: "itch.io" };
const PV_COLOR = { epic: "#d8d8d8", gog: "#b56cff", itch: "#fa5c5c" };
const PROVIDER_DETAILS = {
  "Moteur epicdl intégré · compte non connecté": "pv.epicBuiltin",
  "gogdl n'est pas installé": "pv.gogMissing",
  "gogdl installé · compte non connecté": "pv.gogInstalled",
  "Session gogdl": "pv.gogSession",
  "Clé API personnelle enregistrée": "pv.itchSaved",
  "Clé API personnelle, pour la bibliothèque possédée": "pv.itchHint",
};
const pd = (detail) => {
  if (app.lang === "fr") return detail;
  const key = PROVIDER_DETAILS[detail];
  if (key) return t(key);
  if (detail.startsWith("Session epicdl")) return t("pv.epicSession") + detail.replace(/^Session epicdl/, "");
  if (detail.startsWith("Connexion directe")) return t("pv.epicDirect") + detail.replace(/^Connexion directe/, "");
  return detail;
};
const pvStateLabel = (s) => t("pv.state." + s);
const PV_PAGE = 24;
const PV_FILTERS_KEY = "quark.mygames.filters.v1";
const pvInstalled = (g) => g.installState === "installed";
const pvIsLocal = (g) => g.coverCached || String(g.coverUrl || "").startsWith("quarkimg://");

function pvLoadPrefs() {
  if (app.pv.prefsLoaded) return;
  app.pv.prefsLoaded = true;
  try {
    const raw = JSON.parse(localStorage.getItem(PV_FILTERS_KEY) || "{}");
    const providers = Array.isArray(raw.providers) ? raw.providers.filter((id) => PV_LABEL[id]) : [];
    app.pv.providers = new Set(providers);
    if (["all", "installed", "missing"].includes(raw.state)) app.pv.state = raw.state;
    if (["title", "installed", "synced"].includes(raw.sort)) app.pv.sort = raw.sort;
  } catch {}
}

function pvSavePrefs() {
  try {
    localStorage.setItem(PV_FILTERS_KEY, JSON.stringify({
      providers: [...app.pv.providers],
      state: app.pv.state,
      sort: app.pv.sort,
    }));
  } catch {}
}

function pvLayout() {
  return app.cfg.my_games_list ? "list" : "grid";
}

async function providersLoad(force) {
  if (app.pv.loading) {
    if (!force) return app.pv.data;
    try { await app.pv.pending; } catch {}
  }
  if (app.pv.data && !force) return app.pv.data;
  app.pv.loading = true;
  if (app.view === "mygames") repaintMyGamesResults();
  const job = (async () => {
    try {
      app.pv.data = await invoke("providers_data");
      app.pv.overlay = await invoke("epic_overlay_status").catch(() => null);
      app.pv.error = null;
      app.pv.shown = PV_PAGE;
      app.homeRandom = null;
      pvLoadPrefs();
      if (!app.pv.queueResumed) {
        app.pv.queueResumed = true;
        QuarkQueue.resumeAfterRestart();
      }
      if (!app.pv.updatesChecked && app.pv.data?.accounts.some((account) => account.connected)) {
        app.pv.updatesChecked = true;
        setTimeout(async () => {
          try {
            const updates = await invoke("provider_check_updates");
            app.pv.updates = new Map(updates.map((item) => [`${item.provider}:${item.productId}`, item]));
            if (app.view === "mygames") repaintMyGamesResults();
          } catch {}
        }, 5000);
      }
    } catch (e) {
      app.pv.error = String(e);
      app.pv.data ||= { games: [], accounts: [], tools: [], error: String(e) };
    } finally {
      app.pv.loading = false;
      app.pv.pending = null;
    }
  })();
  app.pv.pending = job;
  await job;
  if (app.view === "mygames") {
    if ($("#pv-results")) repaintMyGamesResults();
    else renderSheetKeepScroll();
  } else if (app.view === "settings" && app.stab === "providers") {
    renderSheetKeepScroll();
  } else if (app.view === "home") {
    renderSheetKeepScroll();
  }
  return app.pv.data;
}

function pvMatches(g, q) {
  if (!q) return true;
  return norm([g.title, PV_LABEL[g.provider], g.provider, g.productId].join(" ")).includes(q);
}

function pvSort(a, b) {
  if (app.pv.sort === "installed") {
    const delta = Number(pvInstalled(b)) - Number(pvInstalled(a));
    if (delta) return delta;
  }
  if (app.pv.sort === "synced") {
    const delta = (b.lastSynced || 0) - (a.lastSynced || 0);
    if (delta) return delta;
  }
  return a.title.localeCompare(b.title, locale(), { sensitivity: "base" });
}

function pvGames() {
  const q = norm(app.pv.q.trim());
  return (app.pv.data?.games || [])
    .filter((g) =>
      (!app.pv.providers.size || app.pv.providers.has(g.provider)) &&
      (app.pv.state === "all" || (app.pv.state === "installed" ? pvInstalled(g) : !pvInstalled(g))) &&
      pvMatches(g, q))
    .sort(pvSort);
}

function pvButton(label, action, cls = "sec", attrs = "") {
  return `<button class="btn ${cls} sm" data-pv="${action}" ${attrs}>${esc(label)}</button>`;
}

const pvUpdateKey = (g) => `${g.provider}:${g.productId}`;
const pvUpdate = (g) => app.pv.updates.get(pvUpdateKey(g)) || null;
const pvQueueEntry = (g) => QuarkQueue.items().find((entry) => QuarkQueue.key(entry) === pvUpdateKey(g)) || null;

function pvActions(g) {
  const installed = pvInstalled(g);
  const linked = g.quarkGameId;
  const update = pvUpdate(g);
  const queued = QuarkQueue.state(pvUpdateKey(g));
  const queueEntry = pvQueueEntry(g);
  const actions = [];
  if (g.installState === "installing" || g.installState === "updating" || g.installState === "repairing" || queued === "running" || queued === "queued" || queued === "pausing") {
    const wait = queueEntry?.repair || g.installState === "repairing"
      ? t("pv.repairing")
      : t(g.installState === "updating" ? "pv.updating" : "pv.installing");
    actions.push(`<span class="pvwait">${esc(wait)}</span>`);
  } else if (installed) {
    if (update) {
      actions.push(pvButton(t("pv.update"), "update", "pri", `data-provider="${g.provider}" data-product="${esc(g.productId)}"`));
    }
    actions.push(linked
      ? pvButton(t("pv.open"), "open", update ? "sec" : "pri", `data-game="${esc(linked)}"`)
      : pvButton(t("pv.adopt"), "adopt", update ? "sec" : "pri", `data-provider="${g.provider}" data-product="${esc(g.productId)}"`));
    // Epic et GOG savent vérifier leurs fichiers ; itch.io télécharge une
    // archive sans manifeste, donc rien à comparer.
    if (g.provider === "epic" || g.provider === "gog") {
      actions.push(pvButton(t("pv.repair"), "repair", "sec", `data-provider="${g.provider}" data-product="${esc(g.productId)}"`));
    }
    actions.push(pvButton(t("pv.uninstall"), "uninstall", "sec", `data-provider="${g.provider}" data-product="${esc(g.productId)}"`));
  } else {
    actions.push(pvButton(t("pv.install"), "install", "pri", `data-provider="${g.provider}" data-product="${esc(g.productId)}"`));
  }
  actions.push(`<button class="tb pvmenubtn" data-pv-menu data-provider="${esc(g.provider)}" data-product="${esc(g.productId)}" title="${esc(t("pv.menu"))}">···</button>`);
  return actions.join("");
}

function pvCover(g, cls = "") {
  const cached = pvIsLocal(g);
  const mono = `<span class="pvmono">${esc((g.title || "?").slice(0, 1).toUpperCase())}</span>`;
  const img = g.coverUrl
    ? `<img src="${esc(g.coverUrl)}" loading="lazy" decoding="async" referrerpolicy="no-referrer" alt="" ${cached ? 'data-cover-cached="1"' : ""}>`
    : "";
  return `<div class="pcover ${cls}" data-pv-cover data-provider="${esc(g.provider)}" data-product="${esc(g.productId)}" ${cached ? 'data-cover-cached="1"' : ""}>${mono}${img}</div>`;
}

function pvTransfer(g) {
  return app.transfers.get(`${g.provider}:${g.productId}`);
}

function pvTransferLine(p) {
  const pct = p.percent == null ? null : Math.max(0, Math.min(100, p.percent));
  const size = p.written != null && p.total ? `${bytes(p.written)} / ${bytes(p.total)}` : "";
  const meta = [p.stage || "", p.speed, p.eta ? `ETA ${p.eta}` : "", size].filter(Boolean).join(" · ");
  return `<div class="pvprogress" data-pv-progress data-key="${esc(p.key)}">
    <div class="t-bar${pct == null ? " indeterminate" : ""}"><i style="width:${pct == null ? 35 : pct}%"></i></div>
    <div class="t-meta"><span>${esc(meta || t("pv.preparing"))}</span>${pct == null ? "" : `<b>${Math.round(pct)} %</b>`}</div>
  </div>`;
}

function providerCard(g) {
  const installed = pvInstalled(g), transfer = pvTransfer(g);
  return `<article class="pcard" style="--pc:${PV_COLOR[g.provider] || "var(--accent)"}" data-provider="${esc(g.provider)}" data-product="${esc(g.productId)}">
    ${pvCover(g)}
    <span class="pvsrc">${esc(PV_LABEL[g.provider] || g.provider)}</span>
    <span class="pvstate ${installed ? "on" : ""}">${esc(pvUpdate(g) ? t("pv.updateAvailable") : pvStateLabel(g.installState))}</span>
    <div class="pmeta"><b title="${esc(g.title)}">${esc(g.title)}</b>
      <small>${installed ? esc(t("pv.installedAt", { path: g.installPath || "—" })) : esc(t("pv.owned"))}</small>
      ${transfer ? pvTransferLine(transfer) : ""}
      <div class="pactions">${pvActions(g)}</div>
    </div>
  </article>`;
}

function providerRow(g) {
  const installed = pvInstalled(g), transfer = pvTransfer(g);
  return `<article class="pvrow" data-provider="${esc(g.provider)}" data-product="${esc(g.productId)}">
    ${pvCover(g, "sm")}
    <div class="pvrow-main"><b title="${esc(g.title)}">${esc(g.title)}</b>
      <small>${esc(PV_LABEL[g.provider] || g.provider)} · ${installed ? esc(g.installPath || t("pv.state.installed")) : esc(t("pv.owned"))}</small>
      ${transfer ? pvTransferLine(transfer) : ""}
    </div>
    <span class="pvstate ${installed ? "on" : ""}">${esc(pvStateLabel(g.installState))}</span>
    <div class="pactions">${pvActions(g)}</div>
  </article>`;
}

function pvCount(games) {
  return t("pv.count", { n: games.length });
}

function renderMyGamesResults() {
  const games = pvGames();
  const shown = Math.min(app.pv.shown || PV_PAGE, games.length);
  const visible = games.slice(0, shown);
  if (!games.length) {
    return `<div class="none">${esc(app.pv.data?.games?.length ? t("pv.noMatch") : t("pv.empty"))}</div>`;
  }
  const layout = pvLayout();
  const body = layout === "list" ? visible.map(providerRow).join("") : visible.map(providerCard).join("");
  const more = games.length > shown ? `<button class="pvmore" id="pv-more" type="button">${esc(t("pv.more"))}</button>` : "";
  return `<div class="${layout === "list" ? "pvlist" : "pvgrid"}">${body}${more}</div>`;
}

function repaintMyGamesResults() {
  const count = $("#pv-count"), results = $("#pv-results");
  if (!count || !results) return;
  const games = pvGames();
  count.textContent = pvCount(games);
  results.innerHTML = renderMyGamesResults();
  bindMyGamesResults();
  pvLazyImages();
  pvQueueCovers();
}

function renderMyGames() {
  const data = app.pv.data;
  if (!data && app.pv.loading) return `<div class="pv-skeleton">${Array.from({ length: 8 }, () => `<div class="pcard sk"></div>`).join("")}</div>`;
  if (!data) return `<div class="empty"><h2>${esc(t("pv.title"))}</h2><p>${esc(app.pv.error || t("pv.emptyHint"))}</p><button class="btn" data-pv="reload">${esc(t("pv.reload"))}</button></div>`;
  pvLoadPrefs();
  const chips = [["", t("pv.all")], ["epic", "Epic Games"], ["gog", "GOG"], ["itch", "itch.io"]];
  return `<div class="mygames">
    <div class="pvhero"><div><span class="pill">${esc(t("pv.mygames"))}</span><h2>${esc(t("pv.title"))}</h2><p>${esc(t("pv.subtitle"))}</p></div>
      <div class="pvactions"><button class="btn sec" data-pv="check-updates">${ic("download")}${esc(t("pv.checkUpdates"))}</button><button class="btn sec" data-pv="accounts">${ic("gear")}${esc(t("pv.accounts"))}</button><button class="btn sec" data-pv="sync-all">${ic("refresh")}${esc(t("pv.syncAll"))}</button></div></div>
    ${data.error ? `<div class="sline err">${esc(data.error)}</div>` : ""}
    ${(data.warnings || []).map((w) => `<div class="sline warn" data-pv-warning="${esc(w.code || "")}">${esc(w.message || w.code || "")}</div>`).join("")}
    <div class="pvtoolbar">
      <input type="search" id="pv-q" value="${esc(app.pv.q)}" placeholder="${esc(t("pv.search"))}" autocomplete="off">
      <div class="pchips" id="pv-providers">${chips.map(([id, label]) => {
        const active = id ? app.pv.providers.has(id) : !app.pv.providers.size;
        return `<button data-pvprov="${id}" class="${active ? "on" : ""}">${esc(label)}</button>`;
      }).join("")}</div>
      <select id="pv-state">${["all", "installed", "missing"].map((id) => `<option value="${id}" ${app.pv.state === id ? "selected" : ""}>${esc(t("pv.filter." + id))}</option>`).join("")}</select>
      <select id="pv-sort">${["title", "installed", "synced"].map((id) => `<option value="${id}" ${app.pv.sort === id ? "selected" : ""}>${esc(t("pv.sort." + id))}</option>`).join("")}</select>
      <button class="tb" id="pv-layout" title="${esc(t(pvLayout() === "list" ? "pv.layout.grid" : "pv.layout.list"))}">${ic(pvLayout() === "list" ? "grid" : "list")}</button>
      <button class="tb" data-pv="reload" title="${esc(t("pv.reload"))}">${ic("refresh")}</button>
    </div>
    <div class="pvcount" id="pv-count">${esc(pvCount(pvGames()))}</div>
    <div id="pv-results">${renderMyGamesResults()}</div>
  </div>`;
}

function stopMyGames() {
  clearTimeout(app.pv.searchT);
  app.pv.imgObs?.disconnect();
  app.pv.imgObs = null;
}

function pvMenu(g) {
  const path = g.installPath || g.installRoot || "";
  modal(`<h2>${esc(g.title)}</h2>
    <p class="desc">${esc(PV_LABEL[g.provider] || g.provider)}${path ? ` · ${esc(path)}` : ""}</p>
    <div class="pvmenu">
      <button class="btn sec" id="pv-menu-folder" ${path ? "" : "disabled"}>${ic("folder")}${esc(t("pv.folder"))}</button>
      <button class="btn sec" id="pv-menu-copy" ${path ? "" : "disabled"}>${ic("edit")}${esc(t("pv.copyPath"))}</button>
      <button class="btn sec" id="pv-menu-details">${ic("eye")}${esc(t("pv.details"))}</button>
    </div>
    ${foot(t("x.close"))}`);
  $("#pv-menu-folder").onclick = () => path && run(() => invoke("open_url", { target: path }));
  $("#pv-menu-copy").onclick = () => run(async () => {
    if (!path) return;
    await navigator.clipboard.writeText(path);
    toast(t("pv.copied"));
  });
  $("#pv-menu-details").onclick = () => modal(`<h2>${esc(g.title)}</h2>
    <div class="kv"><span>${esc(t("pv.provider"))}</span><b>${esc(PV_LABEL[g.provider] || g.provider)}</b></div>
    <div class="kv"><span>${esc(t("pv.productId"))}</span><b>${esc(g.productId)}</b></div>
    <div class="kv"><span>${esc(t("pv.stateLabel"))}</span><b>${esc(pvStateLabel(g.installState))}</b></div>
    <div class="kv"><span>${esc(t("pv.path"))}</span><b>${esc(path || "—")}</b></div>
    ${foot(t("x.close"))}`);
}

function bindMyGamesResults() {
  $$("#pv-results [data-pv-menu]").forEach((button) => (button.onclick = (event) => {
    event.preventDefault();
    event.stopPropagation();
    const game = (app.pv.data?.games || []).find((item) => item.provider === button.dataset.provider && item.productId === button.dataset.product);
    if (game) pvMenu(game);
  }));
  const more = $("#pv-more");
  if (more) more.onclick = pvMore;
  const results = $("#pv-results");
  if (results && !results.dataset.bound) {
    results.dataset.bound = "1";
    results.addEventListener("error", (e) => {
      const img = e.target.closest?.("img");
      if (!img) return;
      img.remove();
    }, true);
  }
}

function bindMyGames() {
  const reset = () => { app.pv.shown = PV_PAGE; };
  const q = $("#pv-q");
  if (q) q.oninput = () => {
    app.pv.q = q.value;
    reset();
    clearTimeout(app.pv.searchT);
    app.pv.searchT = setTimeout(repaintMyGamesResults, 120);
  };
  const state = $("#pv-state");
  if (state) state.onchange = () => { app.pv.state = state.value; reset(); pvSavePrefs(); repaintMyGamesResults(); };
  const sort = $("#pv-sort");
  if (sort) sort.onchange = () => { app.pv.sort = sort.value; reset(); pvSavePrefs(); repaintMyGamesResults(); };
  $$("[data-pvprov]").forEach((button) => (button.onclick = () => {
    const id = button.dataset.pvprov;
    if (!id) app.pv.providers.clear();
    else if (app.pv.providers.has(id)) app.pv.providers.delete(id);
    else app.pv.providers.add(id);
    reset();
    pvSavePrefs();
    repaintMyGamesResults();
    $$("[data-pvprov]").forEach((chip) => {
      const key = chip.dataset.pvprov;
      chip.classList.toggle("on", key ? app.pv.providers.has(key) : !app.pv.providers.size);
    });
  }));
  const layout = $("#pv-layout");
  if (layout) layout.onclick = () => run(async () => {
    const next = pvLayout() === "list" ? "grid" : "list";
    await cfgSet({ my_games_list: next === "list" });
    const button = $("#pv-layout");
    if (button) {
      button.innerHTML = ic(next === "list" ? "grid" : "list");
      button.title = t(next === "list" ? "pv.layout.grid" : "pv.layout.list");
    }
    repaintMyGamesResults();
  });
  bindMyGamesResults();
  pvLazyImages();
  pvQueueCovers();
}

function pvLazyImages() {
  const images = $$("#pv-results img[data-src]");
  if (!images.length) return;
  if (!("IntersectionObserver" in window)) {
    images.forEach((img) => { img.src = img.dataset.src; });
    return;
  }
  app.pv.imgObs?.disconnect();
  app.pv.imgObs = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const img = entry.target;
      if (!img.getAttribute("src") && img.dataset.src) img.src = img.dataset.src;
      app.pv.imgObs.unobserve(img);
    }
  }, { root: $("#sheet"), rootMargin: "300px" });
  images.forEach((img) => app.pv.imgObs.observe(img));
}

function pvQueueCovers() {
  const nodes = $$("#pv-results [data-pv-cover]");
  const keys = [];
  for (const node of nodes) {
    if (node.dataset.coverCached === "1") continue;
    const provider = node.dataset.provider;
    const productId = node.dataset.product;
    const key = `${provider}:${productId}`;
    if (app.pv.coverTried.has(key)) continue;
    if ((app.pv.coverFailures.get(key) || 0) >= 3) continue;
    if (app.pv.coverQueue.has(key)) continue;
    app.pv.coverQueue.add(key);
    keys.push({ provider, productId });
    if (keys.length >= 8) break;
  }
  if (!keys.length) return;
  invoke("provider_ensure_covers", { keys })
    .then((updates) => { pvApplyCoverUpdates(updates); pvQueueCovers(); })
    .catch(() => keys.forEach((key) => app.pv.coverQueue.delete(`${key.provider}:${key.productId}`)));
}

function pvApplyCoverUpdates(updates) {
  for (const update of updates) {
    const key = `${update.provider}:${update.productId}`;
    app.pv.coverQueue.delete(key);
    if (!update.coverUrl) {
      app.pv.coverFailures.set(key, (app.pv.coverFailures.get(key) || 0) + 1);
      continue;
    }
    app.pv.coverTried.add(key);
    app.pv.coverFailures.delete(key);
    const node = $(`#pv-results [data-pv-cover][data-provider="${update.provider}"][data-product="${update.productId}"]`);
    if (!node) continue;
    node.dataset.coverCached = "1";
    let img = node.querySelector("img");
    if (!img) {
      img = document.createElement("img");
      img.alt = "";
      img.loading = "lazy";
      img.decoding = "async";
      node.prepend(img);
    }
    img.src = update.coverUrl;
    img.hidden = false;
    node.querySelector(".pvmono")?.remove();
  }
}

function pvMore() {
  const games = pvGames();
  const from = app.pv.shown || PV_PAGE;
  const next = games.slice(from, from + PV_PAGE);
  const more = $("#pv-more");
  if (!next.length) { more?.remove(); return; }
  const layout = pvLayout();
  more?.insertAdjacentHTML("beforebegin", next.map(layout === "list" ? providerRow : providerCard).join(""));
  app.pv.shown = from + next.length;
  if (app.pv.shown >= games.length) more?.remove();
  pvLazyImages();
  pvQueueCovers();
}

function accountBadge(account) {
  const label = account.label || PV_LABEL[account.id] || account.id;
  const detail = pd(account.detail || "");
  const actions = [];
  if (account.connected && account.canDisconnect) {
    actions.push(`<button class="btn sec sm" data-pv="disconnect" data-provider="${esc(account.id)}">${esc(t("pv.disconnect"))}</button>`);
  } else if (!account.connected && account.canConnect) {
    const action = account.id === "itch" ? "itch-key" : "connect";
    const text = account.id === "itch" ? t("pv.itchKey") : t("pv.connect");
    actions.push(`<button class="btn sec sm" data-pv="${action}" data-provider="${esc(account.id)}">${esc(text)}</button>`);
  }
  if (account.connected && account.id === "itch") {
    actions.push(`<button class="btn sec sm" data-pv="itch-key">${esc(t("pv.itchKey"))}</button>`);
  }
  return `<div class="account${account.connected ? " on" : ""}"><i class="pdot"></i><div><b>${esc(label)}</b><small>${esc(detail)}</small></div><span class="pva">${actions.join("")}</span></div>`;
}

function toolRow(tool) {
  const detail = tool.installed ? t("pv.toolReady") : t("pv.toolMissing");
  const meta = tool.version ? ` · ${tool.version}` : "";
  return `<div class="tool"><div><b>${esc(tool.label)}</b><small>${esc(detail + meta)}</small></div>${tool.installed ? `<span class="ok">✓</span>` : `<button class="btn sec sm" data-pv="tool" data-tool="${esc(tool.id)}">${ic("down")}${esc(t("pv.installTool"))}</button>`}</div>`;
}

function overlayRow() {
  const installed = !!app.pv.overlay?.installed;
  const detail = installed ? t("pv.overlayReady") : t("pv.toolMissing");
  return `<div class="tool"><div><b>${esc(t("pv.overlayLabel"))}</b><small>${esc(detail)}</small></div>${installed ? `<span class="ok">✓</span>` : `<button class="btn sec sm" data-pv="overlay">${ic("down")}${esc(t("pv.installTool"))}</button>`}</div>`;
}

function providersSettings() {
  const data = app.pv.data;
  if (!data) return `<div class="card"><h3>${esc(t("pv.accounts"))}</h3><p class="dim">${esc(t("pv.loading"))}</p></div>`;
  const accounts = Array.isArray(data.accounts) ? data.accounts : [];
  const tools = Array.isArray(data.tools) ? data.tools : [];
  const autoImport = !app.cfg || app.cfg.steam_auto_import !== false;
  const warnings = Array.isArray(data.warnings) ? data.warnings : [];
  return `${warnings.map((w) => `<div class="sline warn" data-pv-warning="${esc(w.code || "")}">${esc(w.message || w.code || "")}</div>`).join("")}<div class="card"><h3>${esc(t("pv.accounts"))}</h3><p class="hint">${esc(t("pv.accountsHint"))}</p><div class="accounts col">${accounts.map(accountBadge).join("")}</div></div>
    <div class="card"><h3>${esc(t("pv.sync"))}</h3><p class="hint">${esc(t("pv.syncHint"))}</p><div class="chips">${["epic", "gog", "itch"].map((p) => `<button class="chipbtn" data-pv="sync" data-provider="${p}">${ic("refresh")}${esc(PV_LABEL[p])}</button>`).join("")}</div></div>
    <div class="card"><h3>${esc(t("pv.tools"))}</h3><p class="hint">${esc(t("pv.toolsHint"))}</p><div class="tools">${tools.map(toolRow).join("")}${overlayRow()}</div></div>
    <div class="card"><h3>Steam</h3><p class="hint">${esc(t("pv.importSteamHint"))}</p><p class="hint">${esc(t("pv.steamLaunchHint"))}</p><div class="sw" data-s="steam import automatique auto import"><span>${esc(L("Importer automatiquement les nouveaux jeux Steam", "Automatically import new Steam games"))}<small>${esc(L("Désactive-le pour importer seulement avec le bouton Importer. Un jeu retiré de la bibliothèque n'est pas réimporté automatiquement.", "Turn it off to import only with the Import button. A game removed from the library is not imported again automatically."))}</small></span><input type="checkbox" data-k="steam_auto_import" ${autoImport ? "checked" : ""}></div><div class="foot l"><button class="btn" data-pv="steam-import">${ic("down")}${esc(t("pv.importSteam"))}</button></div></div>
    <div class="card"><h3>Mods</h3><p class="hint">${esc(L("Thunderstore et GameBanana fonctionnent sans compte. Nexus Mods demande une clé API personnelle, stockée dans la configuration locale.", "Thunderstore and GameBanana work without an account. Nexus Mods needs a personal API key, stored in the local configuration."))}</p><div class="fl2"><span>${esc(L("Clé API Nexus Mods (facultative)", "Nexus Mods API key (optional)"))}<small>${esc(L("Nécessaire uniquement pour l'onglet Mods via Nexus.", "Only needed for the Mods tab through Nexus."))}</small></span><input type="password" autocomplete="off" spellcheck="false" data-k="nexus_api_key" value="" placeholder="${app.cfg.nexus_api_key_set ? esc(t("secret.configured")) : ""}"></div><button class="btn sec sm" data-nexus-key>Nexus API</button></div>`;
}

function pvSyncToast(result) {
  const warnings = result?.warnings || [];
  if (warnings.length) {
    toast(t("pv.syncPartial", { detail: warnings.map((w) => w.message || w.code).join(" · ") }), true);
    return;
  }
  toast(t("pv.synced"));
}

async function providerAction(action, data) {
  const p = data.provider || data.pvprov || "";
  if (action === "reload") return providersLoad(true);
  if (action === "accounts") { app.stab = "providers"; app.view = "settings"; renderAll(); providersLoad().catch(() => {}); return; }
  if (action === "sync-all") return run(async () => {
    app.pv.syncing = "all";
    try {
      const failed = [];
      const warned = [];
      for (const k of ["epic", "gog", "itch"]) {
        const a = app.pv.data?.accounts.find((x) => x.id === k);
        if (!a?.connected) continue;
        try {
          const result = await invoke("provider_sync", { provider: k });
          for (const w of result?.warnings || []) warned.push(w.message || w.code || k);
        } catch (e) {
          failed.push(`${PV_LABEL[k] || k} : ${String(e)}`);
        }
      }
      await providersLoad(true);
      if (failed.length) toast(t("pv.syncFailed", { detail: failed.join(" · ") }), true);
      else if (warned.length) toast(t("pv.syncPartial", { detail: [...new Set(warned)].join(" · ") }), true);
      else toast(t("pv.synced"));
    } finally {
      app.pv.syncing = "";
      if (app.view === "mygames") repaintMyGamesResults(); else if (app.view === "settings" && app.stab === "providers") renderSheetKeepScroll();
    }
  });
  if (action === "sync") return run(async () => {
    app.pv.syncing = p;
    $$('[data-pv="sync"][data-provider]').forEach((button) => { if (!p || button.dataset.provider === p) button.disabled = true; });
    try {
      const result = await invoke("provider_sync", { provider: p });
      await providersLoad(true);
      pvSyncToast(result);
    } finally {
      app.pv.syncing = "";
      $$('[data-pv="sync"][data-provider]').forEach((button) => { button.disabled = false; });
      if (app.view === "mygames") repaintMyGamesResults(); else if (app.view === "settings" && app.stab === "providers") renderSheetKeepScroll();
    }
  });
  if (action === "connect") return providerLogin(p);
  if (action === "disconnect") return confirmProviderDisconnect(p);
  if (action === "tool") return run(async () => { toast(t("pv.toolInstalling")); await invoke("provider_tool_install", { tool: data.tool }); await providersLoad(true); toast(t("pv.toolDone")); });
  if (action === "overlay") return run(async () => { toast(t("pv.toolInstalling")); app.pv.overlay = await invoke("epic_overlay_install"); await providersLoad(true); toast(t("pv.toolDone")); });
  if (action === "steam-import") return run(steamImportInstalled);
  if (action === "itch-key") return itchKeyModal();
  if (action === "open") { const g = game(data.game); if (g) { app.view = "library"; app.open = true; renderAll(); select(g.id); } return; }
  if (action === "adopt") return run(async () => {
    const g = await invoke("provider_adopt", { provider: data.provider, productId: data.product });
    setGame(g); app.view = "library"; app.open = true; renderAll(); select(g.id); toast(t("pv.adopted", { name: g.name }));
    offerOldSave(g, data.provider, data.product);
  });
  if (action === "install") return installProviderModal(p, data.product, false);
  if (action === "update") return installProviderModal(p, data.product, true);
  if (action === "repair") return repairProvider(p, data.product);
  if (action === "check-updates") return run(async () => {
    const updates = await invoke("provider_check_updates");
    app.pv.updates = new Map(updates.map((item) => [`${item.provider}:${item.productId}`, item]));
    repaintMyGamesResults();
    toast(updates.length ? t("pv.updatesFound", { n: updates.length }) : t("pv.upToDate"));
  });
  if (action === "uninstall") return confirmUninstall(p, data.product);
}

async function steamImportInstalled() {
  const report = await invoke("steam_import_installed");
  if (!report.found) return toast(t("pv.noSteam"));
  app.data = await invoke("reload_library");
  setRunning(app.data.running);
  renderAll();
  const changed = report.added + report.updated;
  if (!changed) return toast(t("pv.already"));
  toast(t("pv.imported", { n: changed }));
  // L'import remplit les images en arrière-plan, fiche par fiche, et prévient
  // l'interface à chaque fiche terminée (événement quark://artwork-filled).
}

function providerLogin(provider) {
  const epic = provider === "epic";
  const link = epic
    ? (app.pv.data?.epicLoginUrl || "https://www.epicgames.com/id/login")
    : "https://gog.com/auth";
  modal(`<h2>${esc(t("pv.connect") + " · " + PV_LABEL[provider])}</h2>
    <p class="desc">${esc(epic ? t("pv.epicLoginHint") : t("pv.gogLoginHint"))}</p>
    <p><button class="btn sec sm" data-open="${link}">${ic("ext")}${esc(t("pv.openLogin"))}</button></p>
    <label class="fl"><span>${esc(t("pv.authCode"))}</span><input type="text" id="pv-code" autocomplete="off" spellcheck="false" placeholder="${esc(t("pv.authCode"))}"></label>
    ${foot(t("pv.connect"))}`);
  $("#ok").onclick = () => run(async () => {
    const code = $("#pv-code").value.trim();
    if (!code) return toast(t("pv.codeRequired"), true);
    $("#ok").disabled = true; $("#ok").textContent = t("pv.connecting");
    try { toast(await invoke("provider_login", { provider, code })); closeModal(); await providersLoad(true); renderAll(); }
    catch (e) { $("#ok").disabled = false; $("#ok").textContent = t("pv.connect"); toast(String(e), true); }
  });
}

function confirmProviderDisconnect(provider) {
  modal(`<h2>${esc(t("pv.disconnect") + " · " + PV_LABEL[provider])}</h2><p class="desc">${esc(t("pv.disconnectBody"))}</p>${foot(t("pv.disconnect"), "red")}`);
  $("#ok").onclick = () => run(async () => { await invoke("provider_disconnect", { provider }); clearCaches(); closeModal(); await providersLoad(true); renderAll(); toast(t("pv.disconnected")); });
}

function itchKeyModal() {
  modal(`<h2>itch.io</h2><p class="desc">${esc(t("pv.itchHint"))}</p>
    <label class="fl"><span>${esc(t("pv.itchKey"))}</span><input type="password" id="itch-key" autocomplete="off" spellcheck="false"></label>
    ${foot(t("x.save"))}`);
  $("#ok").onclick = () => run(async () => {
    const key = $("#itch-key").value.trim();
    if (!key) return toast(t("pv.codeRequired"), true);
    const button = $("#ok");
    button.disabled = true; button.textContent = t("log.loading");
    try {
      await invoke("provider_test_credentials", { provider: "itch", key });
      await invoke("provider_save_credentials", { provider: "itch", key });
      clearCaches();
      const result = await invoke("provider_sync", { provider: "itch" });
      closeModal(); await providersLoad(true); renderAll(); pvSyncToast(result);
    } catch (e) {
      button.disabled = false; button.textContent = t("x.save");
      toast(String(e), true);
    }
  });
}

async function installProviderModal(provider, productId, update = false) {
  const rec = app.pv.data?.games.find((g) => g.provider === provider && g.productId === productId);
  if (!rec) return;
  let steamHits = [];
  let steamPick = null;
  let steamSeq = 0;
  let info = null;
  let language = rec.installLanguage || "";
  // Nouveau jeu : tous les DLC possédés sont cochés. Mise à jour ou
  // réinstallation : le choix enregistré est repris, même s'il est vide.
  // Une ancienne réponse sans `installChoicesSaved` garde l'ancien critère.
  const choicesSaved = rec.installChoicesSaved === true
    || (rec.installChoicesSaved === undefined && Array.isArray(rec.installDlcs) && rec.installDlcs.length > 0);
  let selected = choicesSaved && Array.isArray(rec.installDlcs) ? new Set(rec.installDlcs) : null;
  const label = update ? L("Mettre à jour", "Update") : t("pv.install");
  modal(`<h2>${esc(label + " · " + rec.title)}</h2>
    <div id="pv-install-info" class="dim">${esc(t("log.loading"))}</div>
    <div id="pv-install-options"></div>
    <label class="fl"><span>${esc(t("pv.destination"))}</span><input type="text" id="pv-dest" value="${esc(rec.installRoot || app.cfg.default_install_dir || "~/Games")}" placeholder="~/Games"></label>
    <div class="pvsteam"><div class="pvsteam-head"><b>${esc(L("Page Steam et images", "Steam page and artwork"))}</b><small>${esc(L("Quark propose la meilleure correspondance. Tu peux en choisir une autre ou ignorer.", "Quark suggests the best match. You can choose another or skip it."))}</small></div><div id="pv-steam-list" class="dim">${esc(t("log.loading"))}</div></div>
    ${foot(label)}`);
  const ok = $("#ok");
  if (ok) { ok.disabled = true; ok.textContent = t("pv.estimating"); }
  const paintSteam = () => {
    const box = $("#pv-steam-list");
    if (!box) return;
    if (!steamHits.length) { box.className = "dim"; box.textContent = t("steam.none"); return; }
    box.className = "";
    box.innerHTML = `<div class="pvsteam-list">${steamHits.map((hit) => `<button type="button" class="pvsteam-hit${hit.appId === steamPick ? " on" : ""}" data-pv-steam="${hit.appId}"><i>${hit.image ? `<img src="${esc(hit.image)}" alt="" loading="lazy">` : ic("grid")}</i><span><b>${esc(hit.name)}</b><small>${hit.appId}</small></span>${hit.appId === steamPick ? `<em>${esc(L("Suggéré", "Suggested"))}</em>` : ""}</button>`).join("")}</div>
      <button type="button" class="btn sec sm${steamPick == null ? " on" : ""}" data-pv-steam="">${esc(L("Ignorer la fiche Steam", "Skip the Steam page"))}</button>`;
    $$("[data-pv-steam]", box).forEach((button) => (button.onclick = () => {
      steamPick = button.dataset.pvSteam === "" ? null : Number(button.dataset.pvSteam);
      paintSteam();
    }));
  };
  const loadSteam = async () => {
    const sequence = ++steamSeq;
    const hits = await invoke("steam_search", { query: rec.title }).catch(() => []);
    if (sequence !== steamSeq || !$("#pv-steam-list")) return;
    steamHits = (hits || []).slice(0, 5);
    const wanted = norm(rec.title);
    const best = steamHits.find((hit) => norm(hit.name) === wanted)
      || steamHits.find((hit) => norm(hit.name).includes(wanted) || wanted.includes(norm(hit.name)))
      || steamHits[0];
    steamPick = best?.appId ?? null;
    paintSteam();
  };
  $("#ok").onclick = () => {
    const destination = $("#pv-dest")?.value || null;
    closeModal();
    QuarkQueue.enqueue({
      provider,
      productId,
      title: rec.title,
      destination,
      steamAppId: steamPick,
      update: !!update,
      language: language || null,
      dlcs: selected ? [...selected] : [],
    });
    toast(L("Ajouté à la file de téléchargements.", "Added to the download queue."));
  };
  const langLabel = (code) => {
    try {
      const name = new Intl.DisplayNames([app.lang || "en"], { type: "language" }).of(code.split("-")[0]);
      return name ? `${name} · ${code}` : code;
    } catch { return code; }
  };
  const totalSize = () => {
    if (!info || info.size == null) return null;
    let total = info.size;
    for (const dlc of info.dlcs || []) if (selected?.has(dlc.id) && dlc.size) total += dlc.size;
    return total;
  };
  const paint = () => {
    const box = $("#pv-install-info");
    if (!box || !info) return;
    box.className = "";
    const total = totalSize();
    box.innerHTML = `<div class="kv"><span>${esc(t("pv.installName"))}</span><b>${esc(info.title)}</b></div>
      <div class="kv"><span>${esc(t("pv.installFolder"))}</span><b class="path">${esc(info.destination)}</b></div>
      <div class="kv"><span>${esc(t("pv.installSize"))}</span><b>${total == null ? esc(t("pv.installSizeUnknown")) : bytes(total)}</b></div>`;
    const options = $("#pv-install-options");
    if (options) {
      const languages = info.languages || [];
      const dlcs = info.dlcs || [];
      options.innerHTML = [
        languages.length > 1
          ? `<label class="fl"><span>${esc(t("pv.gameLanguage"))}</span><select id="pv-lang">${languages.map((code) => `<option value="${esc(code)}" ${code === language ? "selected" : ""}>${esc(langLabel(code))}</option>`).join("")}</select></label>`
          : "",
        dlcs.length
          ? `<div class="pvdcl"><div class="pvdcl-head"><b>${esc(t("pv.dlcs"))}</b><span class="dim">${esc(t("pv.dlcCount", { n: selected?.size || 0 }))}</span></div>${dlcs.map((dlc) => `<label class="fl"><span><input type="checkbox" data-dlc="${esc(dlc.id)}" ${selected?.has(dlc.id) ? "checked" : ""}> ${esc(dlc.title)}</span><small>${dlc.size ? bytes(dlc.size) : esc(t("pv.installSizeUnknown"))}</small></label>`).join("")}<div class="foot l"><button type="button" class="btn sec sm" data-dlc-all>${esc(t("pv.dlcAll"))}</button><button type="button" class="btn sec sm" data-dlc-none>${esc(t("pv.dlcNone"))}</button></div></div>`
          : "",
      ].join("");
      const select = $("#pv-lang", options);
      if (select) select.onchange = () => refresh(select.value);
      $$("[data-dlc]", options).forEach((input) => (input.onchange = () => {
        if (input.checked) selected.add(input.dataset.dlc);
        else selected.delete(input.dataset.dlc);
        paint();
      }));
      const all = $("[data-dlc-all]", options);
      if (all) all.onclick = () => { selected = new Set(dlcs.map((dlc) => dlc.id)); paint(); };
      const none = $("[data-dlc-none]", options);
      if (none) none.onclick = () => { selected = new Set(); paint(); };
    }
    if (ok) { ok.disabled = total == null; ok.textContent = total == null ? t("pv.sizeUnavailable") : label; }
  };
  const refresh = async (next) => {
    const box = $("#pv-install-info");
    if (box) { box.className = "dim"; box.textContent = t("log.loading"); }
    if (ok) { ok.disabled = true; ok.textContent = t("pv.estimating"); }
    info = await invoke("provider_install_info", {
      provider,
      productId,
      destination: null,
      language: next || language || null,
    }).catch(() => null);
    if (!info) {
      if (box) { box.className = ""; box.textContent = t("pv.installInfoUnavailable"); }
      if (ok) { ok.disabled = false; ok.textContent = label; }
      return;
    }
    language = info.language || "";
    if (!selected) {
      selected = new Set((info.dlcs || []).map((dlc) => dlc.id));
    } else {
      const known = new Set((info.dlcs || []).map((dlc) => dlc.id));
      for (const id of [...selected]) if (!known.has(id)) selected.delete(id);
    }
    paint();
  };
  loadSteam();
  await refresh(null);
}

/// Réparer ne télécharge que les fichiers manquants : la file garde la même
/// limite d'un travail à la fois et la même annulation que l'installation.
function repairProvider(provider, productId) {
  const rec = app.pv.data?.games.find((g) => g.provider === provider && g.productId === productId);
  if (!rec) return;
  QuarkQueue.enqueue({ provider, productId, title: rec.title, repair: true });
  toast(t("pv.repairQueued"));
}

// ---------- ancienne sauvegarde d'un jeu ajouté ----------
async function offerOldSave(g, provider, productId) {
  if (!g?.id || !app.cfg.save_root || !app.data?.ludusaviInstalled) return;
  let entries = [];
  try { entries = await invoke("ludusavi_backups", { id: g.id }); } catch { return; }
  if (!entries.length) return;
  const recent = entries.slice(0, 5);
  modal(`<h2>${esc(L("Anciennes sauvegardes trouvées", "Old saves found"))}</h2>
    <p class="desc">${esc(L("Ce jeu a déjà été joué sur cette machine. Choisis une sauvegarde à restaurer avant de commencer, ou ignore cette étape.", "This game was played on this machine before. Choose a save to restore before you start, or skip this step."))}</p>
    <div class="svlist">${recent.map((entry) => `<div class="svrow"><span class="svwhen"><b>${esc(svDate(entry.when))}</b><small>${esc(svBytes(entry.size))}</small></span><span class="svacts"><button class="btn sm" data-old-save="${esc(entry.id)}">${esc(L("Utiliser cette sauvegarde", "Use this save"))}</button></span></div>`).join("")}</div>
    <div class="foot"><button class="btn sec" data-act="close">${esc(L("Ignorer", "Skip"))}</button></div>`);
  $$("[data-old-save]").forEach((button) => (button.onclick = () => run(async () => {
    button.disabled = true;
    await invoke("ludusavi_restore", { id: g.id, backupId: button.dataset.oldSave });
    closeModal();
    toast(L("Ancienne sauvegarde restaurée.", "Old save restored."));
  })));
}

async function confirmUninstall(provider, productId) {
  if (!app.pv.data) await providersLoad();
  const rec = app.pv.data?.games.find((g) => g.provider === provider && g.productId === productId);
  if (!rec) return;
  const label = t("pv.uninstall");
  modal(`<h2>${esc(label)}</h2><p class="desc">${esc(t("pv.uninstallBody", { name: rec.title }))}<br><code>${esc(rec.installPath || "")}</code></p>${foot(label, "red")}`);
  $("#ok").onclick = () => run(async () => {
    closeModal();
    toast(t("pv.uninstalling"));
    const data = await invoke("provider_uninstall", { provider, productId });
    app.pv.data = data || app.pv.data;
    app.pv.updates.delete(`${provider}:${productId}`);
    // Le backend retire aussi la fiche liée de la bibliothèque. Sans ce
    // rechargement, le jeu restait affiché jusqu'au redémarrage.
    app.data = await invoke("bootstrap_data").catch(() => app.data);
    setRunning(app.data.running);
    const alive = new Set(app.data.games.map((g) => g.id));
    for (const id of [...app.marked]) if (!alive.has(id)) app.marked.delete(id);
    if (!game(app.sel)) app.sel = filtered()[0]?.id ?? null;
    await providersLoad(true);
    renderAll();
    toast(t("pv.uninstalled"));
  });
}

// ---------- transferts ----------
/// Débit lisible calculé depuis deux relevés d'octets, quand l'outil de la
/// boutique n'en publie pas.
function rateText(bytesPerSec) {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return "";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytesPerSec, unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit++; }
  return `${value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}/s`;
}

/// Temps restant au format court : 4:05 ou 1:04:05.
function etaText(seconds) {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  const total = Math.min(359999, Math.round(seconds));
  const h = Math.floor(total / 3600), m = Math.floor((total % 3600) / 60), s = total % 60;
  const pad = (n) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

function providerProgress(p) {
  if (!p?.key) return;
  const previous = app.transfers.get(p.key);
  const fresh = !previous;
  const now = Date.now();
  const transfer = { ...p, at: now };
  // La vitesse et l'ETA sont calculées ici pour toutes les boutiques : gogdl
  // et epicdl ne publient pas toujours un débit, mais les octets écrits sont
  // réguliers. On garde la dernière valeur entre deux relevés.
  if (p.written != null && previous?.written != null && now > previous.at) {
    const delta = p.written - previous.written;
    const seconds = (now - previous.at) / 1000;
    if (delta > 0 && seconds >= 0.1 && seconds < 30) {
      const rate = delta / seconds;
      if (!transfer.speed) transfer.speed = rateText(rate);
      if (!transfer.eta && p.total != null && p.total > p.written) transfer.eta = etaText((p.total - p.written) / rate);
    }
  }
  if (!transfer.speed && previous?.speed && p.state === "installing") transfer.speed = previous.speed;
  if (!transfer.eta && previous?.eta && p.state === "installing") transfer.eta = previous.eta;
  app.transfers.set(p.key, transfer);
  renderTop();
  // La file doit suivre les événements du backend en direct, dans la page
  // comme dans la modale. Sans ce rendu, le pourcentage restait figé jusqu'à
  // la prochaine action de l'utilisateur.
  if ($("#queue-list")) paintQueueModal();
  if (app.view === "mygames" && p.state === "installing") {
    const line = [...document.querySelectorAll("[data-pv-progress]")].find((el) => el.dataset.key === p.key);
    if (fresh || !line) repaintMyGamesResults();
    else line.outerHTML = pvTransferLine(p);
  }
  if (app.view === "mygames" && (p.state === "installed" || p.state === "failed")) {
    providersLoad(true).then(() => { if (app.view === "mygames") renderSheetKeepScroll(); });
  }
  if (p.state === "installed" || p.state === "failed") {
    setTimeout(() => {
      app.transfers.delete(p.key);
      renderTop();
      if (app.view === "mygames") renderSheetKeepScroll();
    }, 4500);
  }
}

function liveTransferRow(p) {
  const pct = p.percent == null ? null : Math.max(0, Math.min(100, p.percent));
  const size = p.written != null && p.total ? `${bytes(p.written)} / ${bytes(p.total)}` : "";
  const meta = [p.stage || "", p.speed, p.eta ? `ETA ${p.eta}` : "", size].filter(Boolean).join(" · ");
  return `<div class="transfer">
    <div class="t-top"><b>${esc(p.title || p.productId)}</b><small>${esc(PV_LABEL[p.provider] || p.provider)}</small></div>
    <div class="t-bar${pct == null ? " indeterminate" : ""}"><i style="width:${pct == null ? 35 : pct}%"></i></div>
    <div class="t-meta"><span>${esc(meta || t("pv.preparing"))}</span>${pct == null ? "" : `<b>${Math.round(pct)} %</b>`}</div>
    <div class="qacts"><button class="btn sec sm" data-live-cancel data-provider="${esc(p.provider)}" data-product="${esc(p.productId)}">${esc(t("pv.cancel"))}</button></div>
  </div>`;
}

function transferRow(entry) {
  const key = QuarkQueue.key(entry);
  const live = app.transfers.get(key) || {};
  const pct = live.percent == null ? (entry.state === "done" ? 100 : null) : Math.max(0, Math.min(100, live.percent));
  const size = live.written != null && live.total ? `${bytes(live.written)} / ${bytes(live.total)}` : "";
  const meta = [live.stage || "", live.speed, live.eta ? `ETA ${live.eta}` : "", size].filter(Boolean).join(" · ");
  const state = entry.state === "done" ? "done" : entry.state === "failed" ? "failed" : "";
  const running = entry.state === "running" || entry.state === "pausing";
  const done = entry.state === "done";
  return `<div class="transfer ${state}" data-queue-row="${esc(key)}">
    <div class="t-top"><b>${esc(entry.title || entry.productId)}</b><small>${esc(PV_LABEL[entry.provider] || entry.provider)}${entry.repair ? ` · ${esc(t("pv.repair"))}` : entry.update ? ` · ${esc(L("mise à jour", "update"))}` : ""}</small></div>
    <div class="t-bar${pct == null ? " indeterminate" : ""}"><i style="width:${pct == null ? 35 : pct}%"></i></div>
    <div class="t-meta"><span>${esc(meta || (running ? t("pv.preparing") : entry.state === "queued" ? L("En attente", "Queued") : entry.state === "paused" ? L("En pause", "Paused") : done ? t("pv.installDone") : t("pv.preparing")))}</span>${pct == null ? "" : `<b>${Math.round(pct)} %</b>`}${entry.priority ? `<em class="qprio">P${entry.priority > 0 ? "+" : ""}${entry.priority}</em>` : ""}</div>
    ${entry.state === "failed" ? `<div class="t-error">${esc(entry.error || t("pv.installFailed"))}</div>` : ""}
    <div class="foot qacts">
      ${entry.state === "queued" || entry.state === "paused" || entry.state === "failed" ? `<button class="btn sec sm" data-q="up" data-key="${esc(key)}" title="${esc(L("Monter la priorité", "Raise priority"))}">↑</button><button class="btn sec sm" data-q="down" data-key="${esc(key)}" title="${esc(L("Baisser la priorité", "Lower priority"))}">↓</button>` : ""}
      ${running ? `<button class="btn sec sm" data-q="pause" data-key="${esc(key)}">${esc(L("Pause", "Pause"))}</button>` : ""}
      ${entry.state === "paused" ? `<button class="btn sec sm" data-q="resume" data-key="${esc(key)}">${esc(L("Reprendre", "Resume"))}</button>` : ""}
      ${entry.state === "failed" ? `<button class="btn sec sm" data-q="resume" data-key="${esc(key)}">${esc(L("Réessayer", "Retry"))}</button>` : ""}
      ${done ? `<button class="btn sec sm" data-q="dismiss" data-key="${esc(key)}">${esc(t("x.close"))}</button>` : `<button class="btn red sm" data-q="cancel" data-key="${esc(key)}">${esc(t("pv.cancel"))}</button>`}
    </div>
  </div>`;
}

function paintQueueModal() {
  const box = $("#queue-list");
  if (!box) return;
  const rows = QuarkQueue.items();
  const queued = new Set(rows.map((entry) => QuarkQueue.key(entry)));
  const extra = [...app.transfers.values()].filter((p) => p.state === "installing" && !queued.has(p.key));
  box.innerHTML = rows.length || extra.length
    ? `${extra.map(liveTransferRow).join("")}${rows.map(transferRow).join("")}`
    : `<div class="dim">${esc(t("pv.noTransfers"))}</div>`;
  $$("[data-live-cancel]", box).forEach((button) => (button.onclick = () => {
    button.disabled = true;
    invoke("provider_cancel", { provider: button.dataset.provider, productId: button.dataset.product })
      .then(() => toast(t("pv.cancelled")))
      .catch((error) => toast(String(error), true));
  }));
  $$("[data-q]", box).forEach((button) => (button.onclick = () => {
    const key = button.dataset.key;
    if (button.dataset.q === "pause") QuarkQueue.pause(key);
    else if (button.dataset.q === "resume") QuarkQueue.resume(key);
    else if (button.dataset.q === "cancel") QuarkQueue.cancel(key);
    else if (button.dataset.q === "dismiss") QuarkQueue.dismiss(key);
    else if (button.dataset.q === "up") QuarkQueue.bump(key, 1);
    else if (button.dataset.q === "down") QuarkQueue.bump(key, -1);
    paintQueueModal();
  }));
}

function renderDownloads() {
  return `<div class="downloads"><div class="pvhero"><div><span class="pill">${esc(t("pv.transfers"))}</span><h2>${esc(L("Téléchargements", "Downloads"))}</h2><p>${esc(L("Un téléchargement à la fois. Les priorités élevées passent devant ; la file reprend après un redémarrage.", "One download at a time. Higher priorities go first; the queue resumes after a restart."))}</p></div></div>
    <div class="transfers" id="queue-list"></div></div>`;
}

function transfersModal() {
  modal(`<h2>${esc(t("pv.transfers"))}</h2>
    <p class="hint">${esc(L("Un téléchargement à la fois. Les priorités élevées passent devant ; la file reprend après un redémarrage.", "One download at a time. Higher priorities go first; the queue resumes after a restart."))}</p>
    <div class="transfers" id="queue-list"></div>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  paintQueueModal();
}

// ---------- exécution de la file ----------
QuarkQueue.setRunner(async (entry) => {
  const data = await invoke("provider_install", {
    provider: entry.provider,
    productId: entry.productId,
    destination: entry.destination,
    update: !!entry.update,
    repair: !!entry.repair,
    language: entry.language || null,
    dlcs: Array.isArray(entry.dlcs) ? entry.dlcs : null,
  });
  app.pv.data = data || app.pv.data;
  app.data = await invoke("bootstrap_data").catch(() => app.data);
  const record = (data?.games || []).find((item) => item.provider === entry.provider && item.productId === entry.productId);
  if (entry.update) app.pv.updates.delete(`${entry.provider}:${entry.productId}`);
  if (!entry.repair && entry.steamAppId && record?.quarkGameId) {
    const id = record.quarkGameId;
    await invoke("game_link_steam", { id, appId: entry.steamAppId })
      .then((updated) => { if (updated) setGame(updated); })
      .catch(() => {});
  }
  await providersLoad(true);
  if (app.view === "mygames") renderSheetKeepScroll();
  if (entry.repair) {
    toast(t("pv.repairDone"));
    return;
  }
  if (record?.quarkGameId && game(record.quarkGameId)) {
    app.view = "library";
    app.open = true;
    renderAll();
    select(record.quarkGameId);
    if (!entry.update) setTimeout(() => offerOldSave(game(record.quarkGameId)), 700);
  }
  toast(t("pv.installDone"));
});

QuarkQueue.subscribe(() => {
  paintQueueModal();
  if (app.view === "mygames" && $("#pv-results")) repaintMyGamesResults();
  renderTop();
});

document.addEventListener("click", (e) => {
  const el = e.target.closest("[data-pv]");
  if (el) { e.preventDefault(); providerAction(el.dataset.pv, el.dataset); }
});
