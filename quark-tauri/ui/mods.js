const MOD_COLORS = { thunderstore: "#4fc3f7", gamebanana: "#ffd54f", nexus: "#e57373" };
const MOD_PAGE_SIZE = 20;
app.mods = { id: null, loading: false, report: null, error: null, installing: null, updates: null, updateErrors: [], checkingUpdates: false, updating: null };
const modsUi = { source: "all", q: { all: "" }, page: { all: 1 } };
let modsSearchTimer = null;

const modNum = (value) => new Intl.NumberFormat(locale(), { notation: "compact" }).format(Number(value) || 0);

function modsReset() {
  modsUi.source = null;
  modsUi.q = {};
  modsUi.page = {};
  clearTimeout(modsSearchTimer);
  if (app.mods) {
    app.mods.updates = null;
    app.mods.updateErrors = [];
    app.mods.checkingUpdates = false;
    app.mods.updating = null;
  }
}

function modsQuery(source) {
  return modsUi.q[source] ?? "";
}

function modSourceChip(source, active) {
  const tone = source.status === "ok" ? "on" : source.status === "error" ? "err" : "off";
  return `<button type="button" class="modsrc ${tone}${active ? " active" : ""}" data-mod-source="${esc(source.id)}" title="${esc(source.detail)}" aria-pressed="${active}" style="--mc:${MOD_COLORS[source.id] || "var(--accent)"}">
    <i></i>${esc(source.label)}${source.count ? ` · ${source.count}` : ""}</button>`;
}

function modCard(mod, index) {
  const image = mod.image ? `<span class="modimg" data-open="${esc(mod.url)}" style="cursor:pointer;background-image:url('${esc(mod.image)}')"></span>` : `<span class="modimg mono" data-open="${esc(mod.url)}" style="cursor:pointer">${esc((mod.name || "?").slice(0, 2).toUpperCase())}</span>`;
  const meta = [mod.author, mod.version && `v${mod.version}`, mod.downloads ? `${modNum(mod.downloads)} ${L("téléch.", "downloads")}` : "", mod.updated ? mod.updated.slice(0, 10) : ""].filter(Boolean);
  const canInstall = !mod.installed && ((mod.source === "thunderstore" && Boolean(mod.downloadUrl)) || mod.source === "gamebanana" || (mod.source === "nexus" && Boolean(app.cfg.nexus_api_key_set)));
  const busy = app.mods.installing === mod.name;
  const action = mod.installed
    ? `<button class="btn sec sm" data-mods-uninstall="${esc(mod.name)}">${esc(t("mods.uninstall"))}</button>`
    : canInstall
      ? `<button class="btn sm" data-mods-install="${index}" ${app.mods.installing ? "disabled" : ""}>${ic("down")}${esc(busy ? L("Installation…", "Installing…") : L("Installer", "Install"))}</button>`
      : `<button class="btn sec sm" data-open="${esc(mod.url)}">${ic("ext")}${esc(L("Voir", "View"))}</button>`;
  return `<div class="modcard" style="--mc:${MOD_COLORS[mod.source] || "var(--accent)"}">
    ${image}
    <span class="modbody"><b data-open="${esc(mod.url)}" style="cursor:pointer">${esc(mod.name)}</b><small>${esc(meta.join(" · "))}</small><span>${esc(mod.summary || mod.category || "")}</span>
    ${mod.dependencies?.length ? `<small class="moddeps">${esc(L("Requiert", "Requires"))} ${esc(mod.dependencies.join(", "))}</small>` : ""}</span>
    <span class="modtag">${esc(mod.sourceLabel)}</span>
    <div class="modactions">${action}<button class="tb modopen" data-open="${esc(mod.url)}" title="${esc(t("mods.openPage"))}" aria-label="${esc(t("mods.openPage"))}">${ic("ext")}</button></div>
  </div>`;
}

function modsFiltered(report) {
  const source = modsUi.source;
  const query = norm(modsQuery(source));
  return report.items
    .map((item, index) => ({ item, index }))
    .filter(({ item }) => !source || item.source === source)
    .filter(({ item }) => !query || norm([item.name, item.author, item.summary, item.category, item.sourceLabel].join(" ")).includes(query));
}

function modsInstalled(report) {
  const installed = report.installed || [];
  const updates = Array.isArray(app.mods?.updates) ? app.mods.updates : [];
  const updateFor = new Map(updates.map((update) => [update.id, update]));
  const busy = Boolean(app.mods?.checkingUpdates || app.mods?.updating);
  const owners = new Map();
  for (const mod of installed) {
    if (mod.enabled === false) continue;
    for (const file of mod.files || []) {
      const key = file.toLowerCase();
      owners.set(key, (owners.get(key) || 0) + 1);
    }
  }
  const rows = installed.map((mod) => {
    const conflicts = (mod.files || []).filter((file) => (owners.get(file.toLowerCase()) || 0) > 1).length;
    const update = updateFor.get(mod.id);
    const updateMarkup = update
      ? `<span class="instmod-update"><span class="mod-update-badge">${esc(L("Mise à jour {v} disponible", "Update {v} available").replace("{v}", update.latestVersion || ""))}</span><button class="btn sm mod-update-btn" data-mods-update="${esc(mod.id)}" ${app.mods?.updating ? "disabled" : ""}>${ic("down")}${esc(L("Mettre à jour", "Update"))}</button></span>`
      : "";
    return `<div class="instmod">      <div><b>${esc(mod.name)}</b><small>${esc([mod.author, mod.version && `v${mod.version}`, mod.source].filter(Boolean).join(" · "))}</small></div>
      <span class="instmod-state ${mod.enabled === false ? "off" : "on"}">${esc(t(mod.enabled === false ? "mods.disabled" : "mods.enabled"))}</span>
      ${conflicts ? `<span class="instmod-conflict" title="${esc(t("mods.conflictHint"))}">${esc(t("mods.conflict"))} · ${conflicts}</span>` : ""}
      ${updateMarkup}
      <span class="instmod-actions"><button class="btn sec sm" data-mods-toggle="${esc(mod.id)}" data-enabled="${mod.enabled === false}">${esc(t(mod.enabled === false ? "mods.enable" : "mods.disable"))}</button><button class="btn sec sm" data-mods-remove="${esc(mod.id)}">${ic("trash")}${esc(t("mods.uninstall"))}</button></span></div>`;
  }).join("");
  const updateErrors = Array.isArray(app.mods?.updateErrors) ? app.mods.updateErrors : [];
  const updateErrorsBox = updateErrors.length
    ? `<div class="moderr">${updateErrors.map((error) => `<span>${esc(error)}</span>`).join("")}</div>`
    : "";
  const tools = installed.length
    ? `<div class="modshead-actions">${updates.length ? `<button class="btn sec sm mods-update-all" data-mods-update-all ${busy ? "disabled" : ""}>${ic("down")}${esc(L("Tout mettre à jour", "Update all"))}</button>` : ""}<button class="btn sec sm mods-check-updates" data-mods-check-updates ${busy ? "disabled" : ""}>${ic("refresh")}${esc(app.mods?.checkingUpdates ? L("Vérification…", "Checking…") : L("Vérifier les mises à jour", "Check for updates"))}</button><span class="dim">${installed.length}</span></div>`
    : `<span class="dim">${installed.length}</span>`;
  return `<section class="modsinstalled"><div class="modshead"><div><b>${esc(t("mods.installedTitle"))}</b><small>${esc(t("mods.installedHint"))}</small></div>${tools}</div>${updateErrorsBox}${rows || `<div class="dim">${esc(t("mods.noInstalled"))}</div>`}</section>`;
}

function modsBody(g, report) {
  const sources = report.sources;
  if (!sources.some((source) => source.id === modsUi.source)) modsUi.source = sources[0]?.id ?? null;
  const chips = sources.map((source) => modSourceChip(source, modsUi.source === source.id)).join("");
  const errors = report.errors.length ? `<div class="moderr">${report.errors.map((error) => `<span>${esc(error)}</span>`).join("")}</div>` : "";
  const nexusMissing = !app.cfg.nexus_api_key_set && report.sources.some((source) => source.id === "nexus");
  const filtered = modsFiltered(report);
  const pages = Math.max(1, Math.ceil(filtered.length / MOD_PAGE_SIZE));
  const page = Math.min(Math.max(1, modsUi.page[modsUi.source] || 1), pages);
  modsUi.page[modsUi.source] = page;
  const visible = filtered.slice((page - 1) * MOD_PAGE_SIZE, page * MOD_PAGE_SIZE);
  const empty = `<div class="none">${esc(report.items.length ? t("mods.noMatch") : t("mods.empty"))}</div>`;
  const pager = pages > 1 ? `<div class="modpager"><button class="btn sec sm" data-mod-page="prev" ${page <= 1 ? "disabled" : ""}>${ic("back")}${esc(t("mods.previous"))}</button><span>${esc(t("mods.page", { page, pages }))}</span><button class="btn sec sm" data-mod-page="next" ${page >= pages ? "disabled" : ""}>${esc(t("mods.next"))}${ic("next")}</button></div>` : "";
  return `${modsInstalled(report)}<div class="modshead"><div class="modsources">${chips}</div><button class="btn sec sm" data-mods-refresh>${ic("refresh")}${esc(L("Actualiser", "Refresh"))}</button></div>
    <div class="modstools"><input type="search" id="mods-q" value="${esc(modsQuery(modsUi.source))}" placeholder="${esc(t("mods.search"))}" autocomplete="off"><span class="dim">${esc(t("mods.count", { n: filtered.length }))}</span></div>
    ${report.cached ? `<p class="webnote">${esc(report.stale ? L("Cache ancien affiché.", "Showing a stale cache.") : L("Résultats en cache.", "Cached results."))}</p>` : ""}
    ${nexusMissing ? `<div class="moderr"><span>${esc(t("mods.nexusMissing"))}</span><button class="btn sec sm" data-nexus-key>${esc(t("mods.nexusConfigure"))}</button></div>` : ""}
    ${errors}
    ${visible.length ? `<div class="modgrid">${visible.map(({ item, index }) => modCard(item, index)).join("")}</div>` : empty}
    ${pager}`;
}

function paintMods(g, report) {
  const box = $("#tabc");
  if (!box || app.sel !== g.id || app.tab !== "mods") return;
  box.innerHTML = modsBody(g, report);
  bindMods(g, report);
}

function bindMods(g, report) {
  if (!report) return;
  $$("[data-mod-source]").forEach((button) => (button.onclick = () => {
    modsUi.source = button.dataset.modSource;
    modsUi.page[modsUi.source] = 1;
    paintMods(g, report);
  }));
  const query = $("#mods-q");
  if (query) query.oninput = () => {
    modsUi.q[modsUi.source] = query.value;
    modsUi.page[modsUi.source] = 1;
    clearTimeout(modsSearchTimer);
    modsSearchTimer = setTimeout(() => {
      paintMods(g, report);
      const next = $("#mods-q");
      if (next) { next.focus(); next.setSelectionRange(next.value.length, next.value.length); }
    }, 140);
  };
  $$("[data-mod-page]").forEach((button) => (button.onclick = () => {
    const page = modsUi.page[modsUi.source] || 1;
    modsUi.page[modsUi.source] = button.dataset.modPage === "next" ? page + 1 : Math.max(1, page - 1);
    paintMods(g, report);
  }));
  $$("[data-mods-toggle]").forEach((button) => (button.onclick = () => run(async () => {
    button.disabled = true;
    await invoke("mod_toggle", { id: g.id, modId: button.dataset.modsToggle, enabled: button.dataset.enabled === "true" });
    await loadMods(g, true);
    toast(t("toast.saved"));
  })));
  const confirmAndUninstall = async (modId) => {
    let modified = 0;
    try {
      modified = Number(await invoke("mod_uninstall_modified", { id: g.id, modId })) || 0;
    } catch {
      modified = 0;
    }
    const message = modified > 0
      ? t("mods.uninstallModifiedConfirm").replace("{n}", String(modified))
      : t("mods.uninstallConfirm");
    if (!confirm(message)) return false;
    await invoke("mod_uninstall", { id: g.id, modId });
    await loadMods(g, true);
    toast(t(modified > 0 ? "mods.uninstalledPreserved" : "mods.uninstalled"));
    return true;
  };
  $$("[data-mods-remove]").forEach((button) => (button.onclick = () => run(async () => {
    await confirmAndUninstall(button.dataset.modsRemove);
  })));
  $$("[data-mods-uninstall]").forEach((button) => (button.onclick = () => run(async () => {
    await confirmAndUninstall(button.dataset.modsUninstall);
  })));
  $$("[data-mods-check-updates]").forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled || app.mods.checkingUpdates || app.mods.updating) return;
    app.mods.checkingUpdates = true;
    app.mods.updateErrors = [];
    if (app.mods.report) paintMods(g, app.mods.report);
    let updates = [];
    let errors = [];
    try {
      const result = await invoke("mod_updates", { id: g.id });
      if (Array.isArray(result)) {
        updates = result;
      } else {
        updates = Array.isArray(result?.updates) ? result.updates : [];
        errors = Array.isArray(result?.errors) ? result.errors : [];
      }
    } catch (error) {
      if (app.mods.id === g.id) app.mods.checkingUpdates = false;
      if (app.mods.report) paintMods(g, app.mods.report);
      toast(String(error), true);
      return;
    }
    if (app.mods.id !== g.id) return;
    app.mods.checkingUpdates = false;
    app.mods.updates = updates;
    app.mods.updateErrors = errors;
    if (app.mods.report) paintMods(g, app.mods.report);
    toast(updates.length
      ? L("Mises à jour disponibles : {n}", "Updates available: {n}").replace("{n}", updates.length)
      : errors.length
        ? L("Vérification partielle : {n} erreur(s)", "Partial check: {n} error(s)").replace("{n}", errors.length)
        : L("Tous les mods sont à jour.", "All mods are up to date."), !updates.length && errors.length > 0);
  })));
  $$("[data-mods-update]").forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled || app.mods.updating) return;
    await applyModUpdates(g, [button.dataset.modsUpdate]);
  })));
  $$("[data-mods-update-all]").forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled || app.mods.updating) return;
    const ids = (app.mods.updates || []).map((update) => update.id);
    if (ids.length) await applyModUpdates(g, ids);
  })));
}

async function applyModUpdates(g, ids) {
  if (!Array.isArray(ids) || !ids.length || app.mods.updating || app.mods.id !== g.id) return;
  app.mods.updating = ids.length === 1 ? ids[0] : "*";
  if (app.mods.report) paintMods(g, app.mods.report);
  const successes = [];
  const failures = [];
  for (const modId of ids) {
    if (app.mods.id !== g.id) break;
    try {
      await invoke("mod_update", { id: g.id, modId });
      successes.push(modId);
      app.mods.updates = (app.mods.updates || []).filter((update) => update.id !== modId);
    } catch (error) {
      failures.push(String(error));
    }
  }
  app.mods.updating = null;
  if (app.mods.id !== g.id) return;
  if (ids.length === 1) {
    if (successes.length) toast(L("Mod mis à jour.", "Mod updated."));
    else if (failures.length) toast(failures[0], true);
  } else {
    if (successes.length) toast(L("Mods mis à jour : {n}", "Mods updated: {n}").replace("{n}", successes.length));
    if (failures.length) toast(L("Mises à jour en échec : {n}", "Updates failed: {n}").replace("{n}", failures.length), true);
  }
  await loadMods(g, true);
}

function renderMods(g) {
  if (app.mods.id !== g.id) {
    modsReset();
    loadMods(g);
    return `<div class="none">${esc(t("log.loading"))}</div>`;
  }
  if (app.mods.error) {
    return `<div class="none">${esc(bt(app.mods.error))}<button class="btn sec sm" data-mods-refresh>${ic("refresh")}${esc(L("Réessayer", "Retry"))}</button></div>`;
  }
  if (!app.mods.report) return `<div class="none">${esc(t("log.loading"))}</div>`;
  return modsBody(g, app.mods.report);
}

async function loadMods(g, refresh = false) {
  if (!g) return;
  if (!refresh && app.mods.id === g.id && app.mods.loading) return;
  if (refresh && app.mods.loading) return;
  const prev = app.mods || {};
  const same = prev.id === g.id;
  app.mods = {
    id: g.id,
    loading: true,
    report: same ? prev.report : null,
    error: null,
    installing: prev.installing ?? null,
    updates: same ? (prev.updates ?? null) : null,
    updateErrors: same ? (prev.updateErrors ?? []) : [],
    checkingUpdates: false,
    updating: same ? (prev.updating ?? null) : null,
  };
  try {
    const report = await invoke("game_mods", { id: g.id, refresh });
    if (app.mods.id !== g.id) return;
    const installedIds = new Set((report?.installed || []).map((mod) => mod.id));
    const updates = Array.isArray(app.mods.updates) ? app.mods.updates.filter((update) => installedIds.has(update.id)) : app.mods.updates;
    app.mods = { ...app.mods, loading: false, report, error: null, updates, checkingUpdates: false };
    paintMods(g, report);
  } catch (error) {
    if (app.mods.id !== g.id) return;
    app.mods = { ...app.mods, loading: false, report: null, error: String(error), checkingUpdates: false };
    const box = $("#tabc");
    if (box && app.sel === g.id && app.tab === "mods") box.innerHTML = `<div class="none">${esc(bt(error))}</div>`;
  }
}

async function installMod(index) {
  const g = game(app.sel), mod = app.mods.report?.items?.[Number(index)];
  if (!g || !mod || app.mods.installing) return;
  app.mods.installing = mod.name;
  paintMods(g, app.mods.report);
  try {
    const report = await invoke("mod_install", { id: g.id, item: mod });
    const count = report?.installed?.length || 0;
    toast(count ? t("mods.installedCount", { count }) : L("Aucun mod installé.", "No mod installed."));
    if (report?.errors?.length) toast(report.errors.join(" · "));
    await loadMods(g, true);
  } catch (error) {
    const message = String(error);
    // L'API Nexus ne fournit un lien CDN qu'aux comptes Premium. Un compte
    // gratuit télécharge depuis la page du mod : on l'ouvre sans erreur.
    if (mod.source === "nexus" && message.includes("téléchargement manuel nécessaire")) {
      try {
        await invoke("open_url", { target: mod.url });
        toast(t("mods.nexusManual"));
      } catch (openError) {
        toast(String(openError));
      }
    } else {
      toast(message);
    }
  } finally {
    app.mods.installing = null;
    if (app.mods.report) paintMods(g, app.mods.report);
  }
}
