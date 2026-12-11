"use strict";
// Gestionnaire des builds Proton installés par Quark.

const WT_VERBS = ["corefonts", "vcrun2022", "dotnet48", "d3dx9", "xact", "faudio", "dxvk", "vkd3d"];

function protonRows() {
  const rows = app.proton.rows || [];
  return rows
    .map((row) => {
      const broken = row.installed && row.broken;
      const needsUpdate = row.installed && row.needsUpdate;
      const detail = broken
        ? t("proton.broken")
        : needsUpdate
          ? t("proton.needsUpdate")
          : row.installed
            ? `${t("proton.installed")}${row.version ? ` · ${esc(row.version)}` : ""} · ${esc(row.source)}`
            : t("proton.notInstalled");
      const action = broken
        ? `<button class="btn sm" data-proton-repair="${esc(row.id)}">${ic("refresh")}${esc(t("proton.repair"))}</button><button class="btn sec sm" data-proton-install="${esc(row.id)}">${ic("down")}${esc(t("proton.update"))}</button><button class="btn sec sm" data-proton-remove="${esc(row.id)}">${ic("trash")}${esc(t("proton.remove"))}</button>`
        : needsUpdate
          ? `<button class="btn sm" data-proton-install="${esc(row.id)}">${ic("down")}${esc(t("proton.update"))}</button><button class="btn sec sm" data-proton-remove="${esc(row.id)}">${ic("trash")}${esc(t("proton.remove"))}</button>`
          : row.installed
            ? `<button class="btn sec sm" data-proton-install="${esc(row.id)}">${ic("refresh")}${esc(t("proton.update"))}</button><button class="btn sec sm" data-proton-remove="${esc(row.id)}">${ic("trash")}${esc(t("proton.remove"))}</button>`
            : `<button class="btn sm" data-proton-install="${esc(row.id)}">${ic("down")}${esc(t("proton.install"))}</button>`;
      return `<div class="tool"><div><b>${esc(row.label)}</b><small>${detail}</small></div><span class="pva">${action}</span></div>`;
    })
    .join("");
}

function protonProgressLine() {
  if (!app.proton.busy) return "";
  const percent = app.proton.percent == null ? "" : ` · ${Math.round(app.proton.percent)} %`;
  return `<p class="hint" id="proton-progress">${esc((app.proton.stage || t("proton.installing")) + percent)}</p>`;
}

function renderProtonManager() {
  const rows = $("#proton-rows");
  if (rows) rows.innerHTML = protonRows();
  const progress = $("#proton-progress");
  if (progress) progress.outerHTML = protonProgressLine();
  else if (app.proton.busy) {
    const box = $("#proton-rows");
    box?.insertAdjacentHTML("afterend", protonProgressLine());
  }
}

function winetricksBox() {
  const games = app.data?.games || [];
  const options = games.map((g) => `<option value="${esc(g.id)}">${esc(g.name)}</option>`).join("");
  return `<div class="wt" id="wt-box"><h3>${esc(t("wt.title"))}</h3><p class="hint">${esc(t("wt.hint"))}</p>
    <p class="hint" id="wt-status"></p>
    <div class="row2"><select id="wt-game" aria-label="${esc(t("wt.game"))}">${options || `<option value="">${esc(t("wt.noGame"))}</option>`}</select><input id="wt-custom" type="text" placeholder="${esc(t("wt.custom"))}" spellcheck="false"></div>
    <div class="chips" id="wt-verbs">${WT_VERBS.map((verb) => `<button type="button" class="chip" data-wt-verb="${verb}">${verb}</button>`).join("")}</div>
    <div class="foot l"><button class="btn sm" id="wt-run">${ic("play")}${esc(t("wt.run"))}</button></div>
    <pre class="logbox" id="wt-log">${esc(t("wt.logEmpty"))}</pre></div>`;
}

function winetricksStatus(status) {
  const line = $("#wt-status");
  const button = $("#wt-run");
  if (!line) return;
  if (!status?.installed) line.textContent = t("wt.missing");
  else if (!status.wine) line.textContent = `${status.path} · ${t("wt.noWine")}`;
  else line.textContent = `${status.path} · ${status.wine}`;
  // Le Wine du runtime Proton suffit : ne bloque pas sur le Wine système.
  if (button) button.disabled = !status?.installed || !app.data?.games?.length;
}

function protonManagerModal() {
  app.proton.busy = false;
  app.proton.error = null;
  modal(`<h2>${ic("wine")}${esc(t("proton.title"))}</h2><p class="desc">${esc(t("proton.hint"))}</p><div class="tools" id="proton-rows">${protonRows()}</div><p class="hint" id="proton-progress"></p>${app.proton.error ? `<p class="err">${esc(app.proton.error)}</p>` : ""}${winetricksBox()}<div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`);
  bindProtonManager();
  run(async () => {
    const data = await invoke("proton_manager_status");
    app.proton.rows = data.rows || [];
    renderProtonManager();
    winetricksStatus(await invoke("winetricks_status"));
  });
}

function bindProtonManager() {
  const box = $("#proton-rows");
  if (!box) return;
  box.onclick = (event) => {
    const install = event.target.closest("[data-proton-install]");
    if (install) return protonInstall(install.dataset.protonInstall);
    const repair = event.target.closest("[data-proton-repair]");
    if (repair) return protonRepair(repair.dataset.protonRepair);
    const remove = event.target.closest("[data-proton-remove]");
    if (remove) return protonRemove(remove.dataset.protonRemove);
  };
  $$("[data-wt-verb]").forEach((button) => (button.onclick = () => button.classList.toggle("on")));
  const wtRun = $("#wt-run");
  if (wtRun) wtRun.onclick = () => run(async () => {
    const id = $("#wt-game")?.value;
    if (!id) return toast(t("wt.noGame"), true);
    const verbs = $$("[data-wt-verb].on").map((button) => button.dataset.wtVerb);
    const custom = ($("#wt-custom")?.value || "").split(/[\s,]+/).filter(Boolean);
    if (!verbs.length && !custom.length) return toast(t("wt.chooseVerbs"), true);
    const log = $("#wt-log");
    wtRun.disabled = true;
    if (log) log.textContent = t("wt.running");
    try {
      const text = await invoke("winetricks_run", { id, verbs: [...verbs, ...custom] });
      if (log) log.textContent = text || t("wt.done");
      toast(t("wt.done"));
    } catch (error) {
      if (log) log.textContent = String(error);
      toast(String(error), true);
    } finally {
      wtRun.disabled = false;
    }
  });
}

async function protonInstall(id) {
  if (app.proton.busy) return;
  app.proton.busy = true;
  app.proton.stage = t("proton.installing");
  app.proton.percent = null;
  app.proton.error = null;
  renderProtonManager();
  toast(t("proton.installing"));
  try {
    const data = await invoke("proton_install", { channelId: id });
    app.proton.rows = data.rows || [];
    toast(t("proton.done"));
  } catch (error) {
    app.proton.error = String(error);
    toast(String(error), true);
  } finally {
    app.proton.busy = false;
    renderProtonManager();
  }
}

async function protonRepair(id) {
  if (app.proton.busy) return;
  app.proton.busy = true;
  app.proton.stage = t("proton.repairing");
  app.proton.percent = null;
  app.proton.error = null;
  renderProtonManager();
  try {
    const data = await invoke("proton_repair", { channelId: id });
    app.proton.rows = data.rows || [];
    const row = app.proton.rows.find((item) => item.id === id);
    if (row?.broken) toast(t("proton.repairIncomplete"), true);
    else if (row?.needsUpdate) toast(t("proton.repairPartial"), true);
    else toast(data.repaired ? t("proton.repaired", { n: data.repaired }) : t("proton.repairNone"));
  } catch (error) {
    app.proton.error = String(error);
    toast(String(error), true);
  } finally {
    app.proton.busy = false;
    renderProtonManager();
  }
}

async function protonRemove(id) {
  if (app.proton.busy) return;
  if (!window.confirm(t("proton.removeConfirm"))) return;
  app.proton.busy = true;
  renderProtonManager();
  try {
    const data = await invoke("proton_remove", { channelId: id });
    app.proton.rows = data.rows || [];
    toast(t("proton.removed"));
  } catch (error) {
    app.proton.error = String(error);
    toast(String(error), true);
  } finally {
    app.proton.busy = false;
    renderProtonManager();
  }
}

function protonProgress(state) {
  if (!state) return;
  app.proton.busy = !state.done;
  app.proton.stage = state.stage || "";
  app.proton.percent = state.percent;
  if (state.error) app.proton.error = state.error;
  renderProtonManager();
}
