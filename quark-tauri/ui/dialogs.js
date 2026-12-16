"use strict";
// Ajout, personnalisation, réglages d'un jeu (Réglages / DLL overrides), journal, retrait.

const getPath = (o, p) => p.split(".").reduce((x, k) => (x == null ? x : x[k]), o);
function setPath(o, p, v) { const ks = p.split("."); const last = ks.pop(); ks.reduce((x, k) => (x[k] ??= {}), o)[last] = v; }
/** Lie les champs [data-k] de `root` à l'objet `model` ; `onChange(chemin)` est appelé après chaque modification. */
function bindModel(root, model, onChange) {
  $$("[data-k]", root).forEach((el) => {
    const k = el.dataset.k, ev = el.type === "checkbox" || el.type === "password" || el.tagName === "SELECT" ? "change" : "input";
    el.addEventListener(ev, () => {
      let v = el.type === "checkbox" ? el.checked : el.value;
      if (el.dataset.num != null) v = v === "" ? (el.dataset.nullable != null ? null : 0) : Number(v);
      else if (el.dataset.nullable != null && v === "") v = null;
      if (el.type === "range") { v = Number(v); const o = el.nextElementSibling; o && (o.textContent = v); }
      setPath(model, k, v); onChange && onChange(k, el);
    });
  });
}
const bind = (k, extra = "") => `data-k="${k}" ${extra}`;
const wireBrowse = () => { const b = $("#browse"); b && (b.onclick = () => run(async () => { const p = await invoke("pick_executable"); if (p) $("#f-exe").value = p; })); };

let addSearchTimer;
function addModal(initialName = "") {
  let selected = null;
  let preview = null;
  let hits = [];
  modal(`<h2>${esc(t("add.title"))}</h2>
    ${lab(t("add.name"), inp("f-name", initialName, t("add.name")))}
    <div class="hint">${esc(t("add.steamHint"))}</div>
    <div class="steamlist" id="add-steam-list"></div>
    ${lab(t("add.exe"), `<div class="row2">${inp("f-exe", "", t("add.exePlaceholder"))}<button class="btn sec sm" id="browse">${esc(t("add.browse"))}</button></div>`)}
    ${lab(t("add.args"), inp("f-args", "", t("add.argsPlaceholder")))}
    <div class="row2"><button class="btn sec sm" id="run-installer">${ic("down")}${esc(t("installer.run"))}</button><button class="btn sec sm" id="scan-open">${ic("search")}${esc(t("scan.title"))}</button><button class="btn sec sm" id="web-open">${ic("ext")}${esc(t("web.title"))}</button></div>
    ${foot(t("add.add"))}`);
  wireBrowse();
  const scan = $("#scan-open"); scan && (scan.onclick = scanModal);
  const web = $("#web-open"); web && (web.onclick = () => webSearchModal());
  const name = $("#f-name"), list = $("#add-steam-list");
  let sequence = 0;
  const wirePick = () => $$("[data-steam-pick]", list).forEach((button) => (button.onclick = () => {
    const hit = hits.find((item) => item.appId === +button.dataset.steamPick);
    if (hit) pick(hit);
  }));
  const pick = (hit) => run(async () => {
    selected = hit;
    preview = null;
    name.value = hit.name;
    list.innerHTML = steamPickList(hits, hit.appId);
    wirePick();
    const data = await invoke("steam_preview", { appId: hit.appId }).catch(() => null);
    if (!data || selected !== hit) return;
    preview = data;
  });
  const search = async () => {
    const query = name.value.trim();
    if (query.length < 2) { hits = []; selected = null; list.innerHTML = ""; return; }
    const current = ++sequence;
    list.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`;
    const found = await invoke("steam_search", { query }).catch(() => []);
    if (current !== sequence) return;
    hits = found;
    list.innerHTML = hits.length ? steamPickList(hits, selected?.appId ?? null) : `<div class="dim">${esc(t("steam.none"))}</div>`;
    wirePick();
  };
  name.oninput = () => { selected = null; preview = null; clearTimeout(addSearchTimer); addSearchTimer = setTimeout(search, 300); };
  if (initialName.trim().length >= 2) search();
  const finishAdd = async (g) => {
    // Après un installateur, la modale d'ajout a été remplacée : ses champs
    // ne sont plus dans le DOM, seul le jeu créé compte.
    const argsInput = $("#f-args");
    if (argsInput?.value.trim()) g = await invoke("update_game", { id: g.id, args: argsInput.value });
    if (selected) {
      g = await invoke("patch_game_raw", { id: g.id, patch: {
        steam_app_id: selected.appId,
        developer: preview?.developer || "",
        released: preview?.released || "",
        genres: preview?.genres || [],
        description: preview?.description || "",
      }});
    }
    // L'ajout reste ouvert pendant la recherche d'images : aucun écran
    // « Suivant » séparé, et le jeu apparaît déjà illustré. Une fiche Steam
    // choisie utilise son AppID, jamais une recherche par titre.
    if (selected) g = await invoke("game_link_steam", { id: g.id, appId: selected.appId }).catch(() => g);
    else {
      const filled = await invoke("artwork_fetch", { id: g.id, query: null }).catch(() => null);
      if (filled) g = filled;
    }
    setGame(g); app.sel = g.id; app.open = true;
    closeModal(); renderAll(); select(g.id);
    toast(t("toast.added"));
    invoke("resolve_game_ids", { id: g.id }).then(setGame).catch(() => {});
    // Un jeu déjà joué a peut-être d'anciennes sauvegardes Ludusavi : proposer
    // la plus récente évite d'écraser sa progression avec une partie neuve.
    setTimeout(() => offerOldSave(g), 700);
  };
  $("#run-installer").onclick = () => run(async () => {
    const installer = await invoke("pick_executable");
    if (!installer) return;
    const title = name.value.trim();
    const g = await invoke("add_game_for_installer", { name: title, installer });
    const installed = await installerFlow(g, installer);
    if (!installed) {
      await invoke("remove_game", { id: g.id, deleteFolder: false, folder: null }).catch(() => {});
      addModal(title);
      return;
    }
    await finishAdd(installed);
  });
  $("#ok").onclick = () => run(async () => {
    const exe = $("#f-exe").value.trim();
    const title = name.value.trim();
    if (!exe) return toast(t("add.exeRequired"), true);
    const button = $("#ok");
    if (button) { button.disabled = true; button.textContent = t("add.adding"); }
    try {
      const g = await invoke("add_game", { name: title, exe });
      await finishAdd(g);
    } finally {
      const current = $("#ok");
      if (current) { current.disabled = false; current.textContent = t("add.add"); }
    }
  });
}

// ---------- Scan d'un dossier de jeux ----------
function scanModal() {
  modal(`<h2>${esc(t("scan.title"))}</h2>
    <div class="row2"><input type="text" id="scan-folder" placeholder="${esc(t("scan.placeholder"))}"><button class="btn sec sm" id="scan-pick">${ic("folder")}${esc(t("add.browse"))}</button></div>
    <div class="dim" id="scan-state">${esc(t("scan.hint"))}</div><div class="scanlist" id="scan-list"></div>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button><button class="btn" id="ok">${esc(t("scan.add"))}</button></div>`, true);
  const input = $("#scan-folder"), list = $("#scan-list"), state = $("#scan-state");
  let current = [];
  const LIMIT = 50;
  const load = (folder) => run(async () => {
    state.textContent = t("scan.scanning");
    const result = await invoke("scan_folder", { folder, maxDepth: 3, limit: LIMIT });
    const hits = result.items || [];
    current = hits;
    state.textContent = hits.length
      ? t("scan.found", { n: hits.length }) + (result.truncated ? ` ${t("scan.capped", { n: result.limit || LIMIT })}` : "")
      : t("scan.none");
    list.innerHTML = hits.map((hit, index) => `<label class="scanrow${hit.alreadyAdded ? " already" : ""}"><input type="checkbox" data-scan="${index}" ${hit.alreadyAdded ? "disabled" : "checked"}><span><b>${esc(hit.title)}</b><small>${esc(hit.exe)}</small>${hit.alreadyAdded ? `<em>${esc(t("scan.already"))}</em>` : ""}</span></label>`).join("");
  });
  $("#scan-pick").onclick = () => run(async () => { const folder = await invoke("pick_folder"); if (!folder) return; input.value = folder; await load(folder); });
  $("#ok").onclick = () => run(async () => {
    const folder = input.value.trim(); if (!folder) return toast(t("scan.pickFirst"), true);
    let hits = list.querySelectorAll("[data-scan]:checked"); if (!hits.length) return load(folder);
    const ids = [...hits].map((el) => +el.dataset.scan);
    let added = 0, lastId = null;
    for (const index of ids) {
      const hit = current[index]; if (!hit) continue;
      try { const game = await invoke("add_game", { name: hit.title, exe: hit.exe }); lastId = game.id; added++; } catch {}
    }
    app.data = await invoke("bootstrap_data"); closeModal(); renderAll(); if (lastId) select(lastId); toast(t("scan.added", { n: added }));
    resolveMissingIds();
    backfillArtwork(false);
  });
}
let webSearchSeq = 0;
// Les sites viennent uniquement des manifestes ajoutés par l'utilisateur.
// Aucun site de secours n'est proposé par le launcher.
function siteMeta() {
  const sites = app.data?.searchSites;
  if (!Array.isArray(sites)) return [];
  const seen = new Set();
  return sites
    .filter((site) => {
      const uid = site?.uid || site?.id;
      return uid && !seen.has(uid) && seen.add(uid);
    })
    .map((site) => ({
      uid: site.uid || site.id,
      label: site.label,
      host: site.host,
      search: (q) => String(site.searchUrl || "").replaceAll("{query}", encodeURIComponent(q)),
    }));
}

function siteColor(id) {
  let hash = 0;
  for (const char of String(id)) hash = (hash * 31 + char.codePointAt(0)) | 0;
  return `hsl(${Math.abs(hash) % 360} 65% 60%)`;
}

function webError(message) {
  const text = String(message || "");
  const http = text.match(/HTTP (\d+)/);
  if (http) return t("web.httpError", { code: http[1] });
  if (/expir/i.test(text)) return t("web.expired");
  if (/injoignable|unreachable|timeout/i.test(text)) return t("web.unreachable");
  return t("web.error");
}

function renderWebResults(state) {
  const visible = (hit) => !state.filter || hit.siteId === state.filter;
  const groups = siteMeta()
    .map((site) => ({ site, hits: state.hits.filter((hit) => hit.siteId === site.uid && visible(hit)), errors: state.errors.filter((error) => error.siteId === site.uid) }))
    .filter((group) => !state.filter || group.site.uid === state.filter)
    .filter((group) => group.hits.length || group.errors.length);
  if (!groups.length) return `<div class="webempty">${esc(t(state.loading ? "log.loading" : "web.none"))}</div>`;
  return groups.map(({ site, hits, errors }) => `<section class="webgroup">
    <div class="webhead"><span class="webdot" style="background:${siteColor(site.uid)}"></span><b>${esc(site.label)}</b><small>${esc(site.host)}</small><em>${hits.length} ${esc(t("web.results"))}</em><button class="websearch" data-open="${esc(site.search(state.q))}">${ic("ext")}${esc(t("web.siteSearch"))}</button></div>
    ${errors.map((error) => `<p class="weberr">${esc(webError(error.message))}</p>`).join("")}
    ${hits.map((hit) => `<div class="webhit"><div class="webcover">${hit.cover ? `<img src="${esc(hit.cover)}" alt="" loading="lazy">` : `<span>${esc((hit.title || "?").slice(0, 1).toUpperCase())}</span>`}</div>
      <div class="webmeta"><b>${esc(hit.title)}</b><small>${esc(hit.detail || site.label)}</small></div>
      <button class="btn sec sm" data-web-use="${esc(hit.title)}">${esc(t("web.use"))}</button>
      <button class="btn sm" data-open="${esc(hit.url)}">${ic("ext")}${esc(t("web.open"))}</button></div>`).join("")}
  </section>`).join("");
}

function webSearchModal(query = "") {
  if (typeof query !== "string") query = "";
  if (!siteMeta().length) {
    modal(`<h2>${esc(t("web.title"))}</h2><p class="desc">${esc(t("web.disabled"))}</p>
      <div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button><button class="btn" id="web-settings">${ic("gear")}${esc(t("settings.extensions"))}</button></div>`, true);
    const settings = $("#web-settings");
    if (settings) settings.onclick = () => { closeModal(); app.stab = "extensions"; app.view = "settings"; renderAll(); };
    return;
  }
  const seq = ++webSearchSeq;
  const state = { q: query, loading: false, hits: [], errors: [], filter: null };
  modal(`<h2>${esc(t("web.title"))}</h2>
    <div class="websearchrow"><input type="text" id="web-q" value="${esc(query)}" placeholder="${esc(t("web.placeholder"))}" autocomplete="off" spellcheck="false"><button class="btn" id="web-go">${ic("search")}${esc(t("web.search"))}</button></div>
    <div class="webchips" id="web-chips"></div>
    <p class="webnote">${esc(t("web.hint"))}</p>
    <div id="web-res"></div>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  const drawChips = () => {
    const root = $("#web-chips");
    if (!root) return;
    const chips = [{ uid: null, label: t("web.filterAll") }, ...siteMeta()];
    root.innerHTML = chips.map((site) => `<button class="webchip${state.filter === site.uid ? " on" : ""}" data-webfilter="${esc(site.uid || "")}">${esc(site.label)}</button>`).join("");
    $$("[data-webfilter]", root).forEach((button) => (button.onclick = () => { state.filter = button.dataset.webfilter || null; draw(); }));
  };
  const bindResults = () => {
    $$("[data-web-use]").forEach((button) => (button.onclick = () => { closeModal(); addModal(button.dataset.webUse); }));
  };
  const draw = () => {
    const list = $("#web-res");
    if (seq !== webSearchSeq || !list) return;
    drawChips();
    if (state.loading) list.innerHTML = `<div class="webempty">${esc(t("log.loading"))}</div>`;
    else if (!state.hits.length && !state.errors.length) list.innerHTML = `<div class="webempty">${esc(t("web.none"))}</div>`;
    else list.innerHTML = renderWebResults(state);
    bindResults();
  };
  const search = () => run(async () => {
    const input = $("#web-q");
    if (!input) return;
    const q = input.value.trim();
    if (q.length < 2) return;
    state.q = q; state.loading = true; state.filter = null; draw();
    try {
      const result = await invoke("site_search", { query: q });
      state.hits = result.hits || []; state.errors = result.errors || [];
    } catch (error) {
      state.hits = []; state.errors = siteMeta().map((site) => ({ siteId: site.uid, site: site.label, message: String(error) }));
    }
    state.loading = false; draw();
  });
  $("#web-go").onclick = search;
  $("#web-q").onkeydown = (event) => { if (event.key === "Enter") { event.preventDefault(); search(); } };
  draw();
  if (query.trim().length >= 2) search();
}

function removeModal() {
  const g = game(app.sel);
  const installation = (g.installations || []).find((i) => i.active) || (g.installations || [])[0];
  let folder = installation?.path || dirOf(g.exe || "");
  // Le dossier n'est proposé que s'il est connu et hors de Steam : Steam gère
  // ses fichiers, Quark se contente de retirer la fiche de sa bibliothèque.
  const canDelete = !!folder && !g.launchViaSteam;
  modal(`<h2>${esc(t("remove.title"))}</h2><p class="desc">${esc(g.name)}<br>${esc(t("remove.body"))}</p>
    ${canDelete ? `<label class="ck" id="remove-folder-label"><input type="checkbox" id="remove-folder">${esc(t("remove.folder", { path: folder }))}</label><button type="button" class="btn sec sm" id="remove-pick">${esc(t("remove.chooseFolder"))}</button>` : ""}
    ${foot(t("remove.confirm"), "red")}`);
  const pick = $("#remove-pick");
  if (pick) pick.onclick = () => run(async () => {
    const chosen = await invoke("pick_folder");
    if (!chosen) return;
    folder = chosen;
    const label = $("#remove-folder-label");
    if (label) label.innerHTML = `<input type="checkbox" id="remove-folder" checked>${esc(t("remove.folder", { path: folder }))}`;
  });
  $("#ok").onclick = () => run(async () => {
    const deleteFolder = !!$("#remove-folder")?.checked;
    await invoke("remove_game", { id: g.id, deleteFolder, folder: deleteFolder ? folder : null });
    app.marked.delete(g.id);
    app.data.games = app.data.games.filter((x) => x.id !== g.id); closeModal();
    app.sel = filtered()[0]?.id ?? null; renderAll(); toast(t("toast.removed"));
  });
}
function logModal() {
  const g = game(app.sel); modal(`<h2>${esc(t("x.logBtn"))}</h2><pre class="logbox" id="log-out">${esc(t("log.loading"))}</pre><div class="foot"><button class="btn sec" id="rl">${esc(t("log.refresh"))}</button><button class="btn" data-act="close">${esc(t("settings.close"))}</button></div>`, true);
  const load = () => run(async () => { const txt = await invoke("read_log", { id: g.id }); const o = $("#log-out"); o.textContent = txt.trim() ? txt.split("\n").slice(-300).join("\n") : t("log.empty"); o.scrollTop = o.scrollHeight; });
  $("#rl").onclick = load; load();
}

// ---------- Personnaliser : illustrations, notes, tags ----------
function customizeModal(draft = false, startTab = null) {
  const id = app.sel;
  let tab = startTab || (draft ? "images" : "meta");
  let draftFetched = false;
  let alive = true;
  let candidates = null;
  const KINDS = () => [["cover", t("detail.changeCover")], ["hero", t("detail.changeHero")], ["logo", t("x.logo")], ["icon", t("x.icon")]];
  const artBox = (g, kind, label, url) => `<div class="gs-art"><div class="gs-art-preview" id="th-${kind}" style="${url ? `background-image:url('${esc(url)}')` : ""}">${url ? "" : ic("image")}</div><span>${esc(label)}</span><button type="button" class="btn sec sm" data-art="${kind}">${ic("edit")}${esc(L("Changer", "Change"))}</button></div>`;
  const paintCandidates = () => {
    const grid = $("#art-grid");
    if (!alive || !grid || !candidates) return;
    grid.innerHTML = candidates.length ? candidates.map((item, index) => `<button class="gs-art-candidate" data-cand="${index}" title="${esc(item.source)} · ${esc(item.title)}"><img src="${esc(item.preview || item.url)}" loading="lazy" alt=""><span>${esc(t("art." + item.kind))}</span></button>`).join("") : `<div class="dim">${esc(t("art.none"))}</div>`;
    $$("[data-cand]", grid).forEach((button) => (button.onclick = () => run(async () => {
      const item = candidates[+button.dataset.cand];
      setGame(await invoke("artwork_choose", { id, kind: item.kind, url: item.url }));
      draw(); renderAll(); toast(t("toast.saved"));
    })));
  };
  const draw = () => {
    if (!alive) return;
    const g = game(id); if (!g) return;
    const art = g.iconUrl || g.coverUrl;
    const head = `<header class="gs-head"><div class="gs-head-main"><i class="gs-avatar" style="${art ? `background-image:url('${esc(art)}')` : ""}">${art ? "" : esc((g.name || "?")[0])}</i><div><h2>${esc(draft ? t("add.imagesTitle") : t("x.customize"))}</h2><p>${esc(draft ? t("add.imagesHint") : L("Illustrations et informations du jeu", "Game artwork and information"))}</p></div></div><div class="gs-head-tools"><button type="button" class="gs-close" data-act="close" aria-label="${esc(t("x.close"))}">${ic("x")}</button></div></header>`;
    const nav = draft ? "" : `<nav class="gs-nav">${[["meta", "database", t("customize.metadata")], ["images", "image", L("Images", "Artwork")]].map(([key, ico, label]) => `<button type="button" data-cust="${key}" class="${tab === key ? "on" : ""}">${ic(ico)}<span>${esc(label)}</span></button>`).join("")}</nav>`;
    const images = `<section class="gs-card"><header class="gs-card-head"><h3>${esc(t("customize.images"))}</h3><p>${esc(t("customize.imagesHint"))}</p></header><div class="gs-art-grid">${KINDS().map(([kind, label]) => artBox(g, kind, label, { cover: g.coverUrl, hero: g.heroUrl, logo: g.logoUrl, icon: g.iconUrl }[kind])).join("")}</div></section>
      <section class="gs-card"><header class="gs-card-head"><h3>${esc(t("art.search"))}</h3></header><div class="gs-field"><div class="gs-inline"><input type="text" id="art-q" value="${esc(g.name)}"><button type="button" class="btn sec sm" id="art-auto">${ic("search")}${esc(t("art.auto"))}</button><button type="button" class="btn sec sm" id="art-find">${esc(t("art.choose"))}</button></div></div><div class="gs-art-results"><div class="gs-art-results-grid" id="art-grid"></div></div></section>`;
    const meta = `<section class="gs-card"><header class="gs-card-head"><h3>${esc(t("customize.metadata"))}</h3></header>
      <div class="gs-field"><span class="gs-label">${esc(t("add.name"))}</span><input type="text" id="c-name" value="${esc(g.name)}"></div>
      <div class="gs-inline"><div class="gs-field"><span class="gs-label">${esc(t("overview.developer"))}</span><input type="text" id="c-dev" value="${esc(g.developer)}"></div><div class="gs-field"><span class="gs-label">${esc(t("overview.released"))}</span><input type="text" id="c-rel" value="${esc(g.released)}"></div></div>
      <div class="gs-field"><span class="gs-label">${esc(t("overview.genres"))}</span><input type="text" id="c-gen" value="${esc(g.genres.join(", "))}"></div>
      <div class="gs-field"><span class="gs-label">${esc(t("overview.tags"))}</span><input type="text" id="c-tags" value="${esc(g.tags.join(", "))}"></div>
      <div class="gs-field"><span class="gs-label">${esc(t("overview.about"))}</span><textarea id="c-desc">${esc(g.description)}</textarea></div>
      <div class="gs-field"><span class="gs-label">${esc(t("tab.notes"))}</span><textarea id="c-notes" placeholder="${esc(t("notes.placeholder"))}">${esc(g.notes)}</textarea></div></section>`;
    modal(`<div class="gs-modal">${head}<div class="gs-main${draft ? " solo" : ""}">${nav}<div class="gs-content">${tab === "images" ? images : meta}</div></div>
      <footer class="gs-foot"><div class="gs-foot-row"><span class="gs-dirty"></span><div class="gs-actions">${draft || tab === "meta" ? `<button type="button" class="btn sec" data-act="close">${esc(t("add.cancel"))}</button>` : ""}<button type="button" class="btn" id="ok">${esc(draft ? t("add.add") : tab === "images" ? t("x.close") : t("x.save"))}</button></div></div></footer></div>`, true);
    // Toute fermeture (Échap, fond, bouton) invalide les callbacks asynchrones
    // pour qu'ils ne rouvrent pas la modale après coup.
    setModalCloseHook(() => { alive = false; });
    const root = $("#modal");
    $("#modal .modal")?.classList.add("gs-shell");
    $("#modal .scrim")?.classList.add("gs-scrim");
    if (draft) {
      const discard = async () => {
        alive = false;
        await invoke("remove_game", { id, deleteFolder: false, folder: null }).catch(() => {});
        closeModal(); app.sel = null;
        app.data = await invoke("bootstrap_data").catch(() => app.data);
        renderAll();
      };
      $$('[data-act="close"]', root).forEach((button) => (button.onclick = (event) => { event.stopPropagation(); run(discard); }));
      const scrim = root.querySelector(".scrim");
      if (scrim) scrim.onclick = (event) => { if (event.target === scrim) { event.stopPropagation(); run(discard); } };
    }
    $$("[data-cust]", root).forEach((b) => (b.onclick = () => { tab = b.dataset.cust; draw(); }));
    const list = (value) => value.split(",").map((x) => x.trim()).filter(Boolean);
    if (tab === "meta") {
      const ok = $("#ok");
      if (ok) ok.onclick = () => run(async () => {
        await gameSet(id, { name: $("#c-name").value.trim() || g.name, developer: $("#c-dev").value, released: $("#c-rel").value, genres: list($("#c-gen").value), tags: list($("#c-tags").value), description: $("#c-desc").value, notes: $("#c-notes").value });
        closeModal(); renderAll(); toast(t("toast.saved"));
      });
      return;
    }
    const ok = $("#ok");
    if (ok) ok.onclick = draft ? () => { alive = false; closeModal(); renderAll(); select(id); toast(t("toast.added")); } : closeModal;
    if (draft && !draftFetched) {
      draftFetched = true;
      run(async () => { setGame(await invoke("artwork_fetch", { id, query: null })); draw(); renderAll(); });
    }
    const auto = $("#art-auto");
    if (auto) auto.onclick = () => run(async () => {
      auto.disabled = true;
      try { setGame(await invoke("artwork_fetch", { id, query: $("#art-q").value.trim() || null })); draw(); renderAll(); toast(t("toast.saved")); }
      finally { auto.disabled = false; }
    });
    const find = $("#art-find");
    if (find) find.onclick = () => run(async () => {
      const grid = $("#art-grid");
      find.disabled = true;
      if (grid) grid.innerHTML = `<div class="dim">${esc(t("art.loading"))}</div>`;
      try {
        const result = await invoke("artwork_candidates", { id, query: $("#art-q").value.trim() || null });
        if (!alive) return;
        candidates = result.items || [];
        paintCandidates();
      } finally { find.disabled = false; }
    });
    paintCandidates();
    $$("[data-art]", root).forEach((b) => (b.onclick = () => run(async () => { setGame(await invoke("pick_artwork", { id, kind: b.dataset.art })); draw(); renderAll(); })));
  };
  draw();
}

// ---------- Recherche Steam ----------
/** Lignes de la liste de résultats ; `linked` marque la fiche déjà liée. */
function steamPickList(hits, linked) {
  if (!hits.length) return `<div class="dim">${esc(t("steam.none"))}</div>`;
  return hits.map((hit) => `<button class="steampick${hit.appId === linked ? " on" : ""}" data-steam-pick="${hit.appId}"><i>${hit.image ? `<img src="${esc(hit.image)}" alt="" loading="lazy">` : ic("grid")}</i><span><b>${esc(hit.name)}</b><small>${hit.appId}</small></span></button>`).join("");
}
/** Recherche les fiches Steam du nom saisi, puis rend la liste. */
async function steamFill(id, query, box) {
  box.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`;
  const hits = await invoke("steam_search", { query }).catch((e) => { box.innerHTML = `<div class="sline err">${esc(String(e))}</div>`; return []; });
  box.innerHTML = steamPickList(hits, game(id)?.steamAppId ?? null);
  $$("[data-steam-pick]", box).forEach((b) => (b.onclick = () => run(async () => {
    setGame(await invoke("game_link_steam", { id, appId: +b.dataset.steamPick }));
    closeModal(); renderAll(); toast(t("steam.linked"));
  })));
}

function rawgModal(id, query) {
  const initial = (query || "").trim() || game(id)?.name || "";
  modal(`<h2>${esc(t("rawg.searchTitle"))}</h2><div class="dim">${esc(t("rawg.keyHint"))}</div><div class="row2"><input type="text" id="rawg-q" value="${esc(initial)}" placeholder="${esc(t("rawg.search"))}"><button class="btn sec sm" id="rawg-run">${ic("search")}${esc(t("rawg.search"))}</button></div><div class="steamlist" id="rawg-list"></div><div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  const box = $("#rawg-list"), search = () => run(() => rawgFill(id, $("#rawg-q").value.trim(), box));
  $("#rawg-run").onclick = search;
  $("#rawg-q").onkeydown = (e) => { if (e.key === "Enter") search(); };
  if (initial.length >= 2) search(); else box.innerHTML = `<div class="dim">${esc(t("rawg.noResult"))}</div>`;
}

async function rawgFill(id, query, box) {
  box.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`;
  const hits = await invoke("rawg_search", { query }).catch((e) => { box.innerHTML = `<div class="sline err">${esc(String(e))}</div>`; return []; });
  if (!hits.length) { box.innerHTML = `<div class="dim">${esc(t("rawg.noResult"))}</div>`; return; }
  box.innerHTML = hits.map((hit) => `<button class="steampick" data-rawg-pick="${hit.id}"><i>${hit.background ? `<img src="${esc(hit.background)}" alt="" loading="lazy">` : ic("grid")}</i><span><b>${esc(hit.name)}</b><small>${esc(hit.released || "")}</small></span></button>`).join("");
  $$("[data-rawg-pick]", box).forEach((b) => (b.onclick = () => run(async () => {
    setGame(await invoke("game_link_rawg", { id, rawgId: +b.dataset.rawgPick }));
    closeModal(); clearCaches(); renderAll(); toast(t("rawg.linked"));
  })));
}

// ---------- Paramètres du jeu ----------
const ANTICHEAT = [["none", "—"], ["battle_eye", "BattlEye"], ["easy_anti_cheat", "EasyAntiCheat"], ["both", "BattlEye + EAC"]];
function parseDll(value) { // « winmm=n,b;steam_api64=b » -> [{name,native,builtin}]
  const out = [];
  for (const seg of (value || "").split(";")) { const [names, modes = ""] = seg.split("="); if (!names.trim()) continue;
    for (const name of names.split(",")) out.push({ name: name.trim(), native: modes.includes("n"), builtin: modes.includes("b") }); }
  return out;
}
const dllValue = (l) => l.map((d) => `${d.name}=${[d.native && "n", d.builtin && "b"].filter(Boolean).join(",")}`).join(";");
const dllEq = (left, right) => left.replace(/\.dll$/i, "").toLowerCase() === right.replace(/\.dll$/i, "").toLowerCase();
const dirOf = (path) => path.replace(/[/\\][^/\\]*$/, "");
function steamModal(id, query) {
  const initial = (query || "").trim() || game(id)?.name || "";
  modal(`<h2>${esc(t("steam.title"))}</h2><div class="dim">${esc(t("steam.hint"))}</div><div class="row2"><input type="text" id="steam-q" value="${esc(initial)}" placeholder="${esc(t("steam.placeholder"))}"><button class="btn sec sm" id="steam-run">${ic("search")}${esc(t("steam.search"))}</button></div><div class="steamlist" id="steam-list"></div><div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
  const box = $("#steam-list"), search = () => run(() => steamFill(id, $("#steam-q").value.trim(), box));
  $("#steam-run").onclick = search;
  $("#steam-q").onkeydown = (e) => { if (e.key === "Enter") search(); };
  if (initial.length >= 2) search(); else box.innerHTML = `<div class="dim">${esc(t("steam.none"))}</div>`;
}

async function updatesModal() {
  modal(`<h2>${esc(t("x.updates"))}</h2><div id="upd"><p class="desc">${esc(t("log.loading"))}</p></div><div class="foot"><button class="btn sec" data-act="close">${esc(t("settings.close"))}</button></div>`);
  const u = await run(() => invoke("check_update")); if (!u) return; app.upd = u; renderTop();
  const el = $("#upd"); if (!el) return;
  const html = (u.bodyHtml || "").trim();
  const notes = (u.body || "").trim();
  const changelog = html
    ? `<div class="md">${html}</div>`
    : notes ? `<pre class="updnotes">${esc(notes.slice(0, 6000))}</pre>` : "";
  const summary = changelog ? `<h3>${esc(t("update.changelog"))}</h3>${changelog}` : "";
  const actions = u.newer
    ? u.managed
      ? `<p class="dim">${esc(t("update.managed"))}</p><div class="foot l"><button class="btn sec sm" data-open="${esc(u.url)}">${ic("ext")}${esc(t("x.updates"))}</button></div>`
      : `<div class="foot l"><button class="btn sm" id="upd-install">${ic("down")}${esc(t("x.updateInstall"))}</button><button class="btn sec sm" data-open="${esc(u.url)}">${ic("ext")}${esc(t("x.updates"))}</button></div>`
    : `<p class="dim">${esc(t("update.upToDate"))}</p><div class="foot l"><button class="btn sec sm" data-open="${esc(u.url)}">${ic("ext")}${esc(t("x.updates"))}</button></div>`;
  el.innerHTML = `<div class="updgrid"><div><span>${esc(t("update.current"))}</span><b>${esc(u.current)}</b></div><div><span>${esc(t("update.latest"))}</span><b>${esc(u.tag || u.name || "—")}</b></div></div>${summary}${actions}`;
  const install = $("#upd-install");
  if (install) install.onclick = () => run(async () => {
    const b = $("#upd-install"); if (!b) return;
    b.disabled = true; b.textContent = t("x.updateInstalling");
    await invoke("install_update");
  });
}
