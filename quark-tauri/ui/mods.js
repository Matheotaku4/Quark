const MOD_COLORS = { thunderstore: "#4fc3f7", gamebanana: "#ffd54f", nexus: "#e57373" };
app.mods = { id: null, loading: false, report: null, error: null, installing: null };

const modNum = (value) => new Intl.NumberFormat(locale(), { notation: "compact" }).format(Number(value) || 0);

function modSourceChip(source) {
  const tone = source.status === "ok" ? "on" : source.status === "error" ? "err" : "off";
  return `<span class="modsrc ${tone}" title="${esc(source.detail)}" style="--mc:${MOD_COLORS[source.id] || "var(--accent)"}">
    <i></i>${esc(source.label)}${source.count ? ` · ${source.count}` : ""}</span>`;
}

function modCard(mod, index) {
  const image = mod.image ? `<span class="modimg" data-open="${esc(mod.url)}" style="cursor:pointer;background-image:url('${esc(mod.image)}')"></span>` : `<span class="modimg mono" data-open="${esc(mod.url)}" style="cursor:pointer">${esc((mod.name || "?").slice(0, 2).toUpperCase())}</span>`;
  const meta = [mod.author, mod.version && `v${mod.version}`, mod.downloads ? `${modNum(mod.downloads)} ${L("téléch.", "downloads")}` : "", mod.updated ? mod.updated.slice(0, 10) : ""].filter(Boolean);
  const canInstall = mod.source === "thunderstore" && Boolean(mod.downloadUrl) && !mod.installed;
  const canDownload = !mod.installed && (mod.source === "gamebanana" || (mod.source === "nexus" && Boolean(app.cfg.nexus_api_key_set)));
  const busy = app.mods.installing === mod.name;
  return `<div class="modcard" style="--mc:${MOD_COLORS[mod.source] || "var(--accent)"}">
    ${image}
    <span class="modbody"><b data-open="${esc(mod.url)}" style="cursor:pointer">${esc(mod.name)}</b><small>${esc(meta.join(" · "))}</small><span>${esc(mod.summary || mod.category || "")}</span>
    ${mod.dependencies?.length ? `<small class="moddeps">${esc(L("Requiert", "Requires"))} ${esc(mod.dependencies.join(", "))}</small>` : ""}</span>
    <span class="modtag">${esc(mod.sourceLabel)}</span>
    ${canInstall ? `<button class="btn sm" data-mods-install="${index}" ${app.mods.installing ? "disabled" : ""}>${ic("down")}${esc(busy ? L("Installation…", "Installing…") : L("Installer", "Install"))}</button>` : canDownload ? `<button class="btn sm" data-mods-download="${index}" ${app.mods.installing ? "disabled" : ""}>${ic("down")}${esc(busy ? L("Téléchargement…", "Downloading…") : L("Télécharger", "Download"))}</button>` : mod.installed ? `<button class="btn sec sm" data-mods-uninstall="${esc(mod.name)}">${esc(L("Désinstaller", "Uninstall"))}</button>` : `<button class="btn sec sm" data-open="${esc(mod.url)}">${ic("ext")}${esc(L("Voir", "View"))}</button>`}
  </div>`;
}

function modsBody(g, report) {
  const chips = report.sources.map(modSourceChip).join("");
  const errors = report.errors.length ? `<div class="moderr">${report.errors.map((error) => `<span>${esc(error)}</span>`).join("")}</div>` : "";
  const empty = `<div class="none">${esc(L("Aucun mod trouvé pour ce jeu. Vérifie les sources dans les réglages du jeu.", "No mods found for this game. Check the sources in the game settings."))}</div>`;
  return `<div class="modshead"><div class="modsources">${chips}</div><button class="btn sec sm" data-mods-refresh>${ic("refresh")}${esc(L("Actualiser", "Refresh"))}</button></div>
    ${report.cached ? `<p class="webnote">${esc(report.stale ? L("Cache ancien affiché.", "Showing a stale cache.") : L("Résultats en cache.", "Cached results."))}</p>` : ""}
    ${errors}
    ${report.items.length ? `<div class="modgrid">${report.items.map(modCard).join("")}</div>` : empty}`;
}

function renderMods(g) {
  if (app.mods.id !== g.id) {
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
  app.mods = { id: g.id, loading: true, report: app.mods.id === g.id ? app.mods.report : null, error: null, installing: app.mods.installing };
  const box = () => $("#tabc");
  try {
    const report = await invoke("game_mods", { id: g.id, refresh });
    if (app.mods.id !== g.id) return;
    app.mods = { id: g.id, loading: false, report, error: null, installing: app.mods.installing };
    if (app.sel === g.id && app.tab === "mods" && box()) box().innerHTML = modsBody(g, report);
  } catch (error) {
    if (app.mods.id !== g.id) return;
    app.mods = { id: g.id, loading: false, report: null, error: String(error), installing: app.mods.installing };
    if (app.sel === g.id && app.tab === "mods" && box()) box().innerHTML = `<div class="none">${esc(bt(error))}</div>`;
  }
}

async function installMod(index) {
  const g = game(app.sel), mod = app.mods.report?.items?.[Number(index)];
  if (!g || !mod || app.mods.installing) return;
  app.mods.installing = mod.name;
  if (app.sel === g.id && app.tab === "mods" && $("#tabc")) $("#tabc").innerHTML = modsBody(g, app.mods.report);
  try {
    const report = await invoke("mod_install", { id: g.id, item: mod });
    const count = report?.installed?.length || 0;
    toast(count ? t("mods.installedCount", { count }) : L("Aucun mod installé.", "No mod installed."));
    if (report?.errors?.length) toast(report.errors.join(" · "));
    await loadMods(g, true);
  } catch (error) {
    toast(String(error));
  } finally {
    app.mods.installing = null;
    if (app.sel === g.id && app.tab === "mods" && app.mods.report && $("#tabc")) $("#tabc").innerHTML = modsBody(g, app.mods.report);
  }
}

async function downloadMod(index) {
  const g = game(app.sel), mod = app.mods.report?.items?.[Number(index)];
  if (!g || !mod || app.mods.installing) return;
  app.mods.installing = mod.name;
  if (app.sel === g.id && app.tab === "mods" && $("#tabc")) $("#tabc").innerHTML = modsBody(g, app.mods.report);
  try {
    const path = await invoke("mod_download", { id: g.id, item: mod });
    toast(L(`Téléchargé dans ${path}`, `Downloaded to ${path}`));
  } catch (error) {
    toast(String(error));
  } finally {
    app.mods.installing = null;
    if (app.sel === g.id && app.tab === "mods" && app.mods.report && $("#tabc")) $("#tabc").innerHTML = modsBody(g, app.mods.report);
  }
}

async function uninstallMod(modId) {
  const g = game(app.sel);
  if (!g || !modId) return;
  try {
    await invoke("mod_uninstall", { id: g.id, modId });
    toast(L("Mod désinstallé.", "Mod uninstalled."));
    await loadMods(g, true);
  } catch (error) {
    toast(String(error));
  }
}
