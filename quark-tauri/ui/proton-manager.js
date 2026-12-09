"use strict";
// Gestionnaire des builds Proton installés par Quark.

function protonRows() {
  const rows = app.proton.rows || [];
  return rows
    .map((row) => {
      const detail = row.installed
        ? `${t("proton.installed")}${row.version ? ` · ${esc(row.version)}` : ""} · ${esc(row.source)}`
        : t("proton.notInstalled");
      const action = row.installed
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

function protonManagerModal() {
  app.proton.busy = false;
  app.proton.error = null;
  modal(`<h2>${ic("wine")}${esc(t("proton.title"))}</h2><p class="desc">${esc(t("proton.hint"))}</p><div class="tools" id="proton-rows">${protonRows()}</div><p class="hint" id="proton-progress"></p>${app.proton.error ? `<p class="err">${esc(app.proton.error)}</p>` : ""}<div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`);
  bindProtonManager();
  run(async () => {
    const data = await invoke("proton_manager_status");
    app.proton.rows = data.rows || [];
    renderProtonManager();
  });
}

function bindProtonManager() {
  const box = $("#proton-rows");
  if (!box) return;
  box.onclick = (event) => {
    const install = event.target.closest("[data-proton-install]");
    if (install) return protonInstall(install.dataset.protonInstall);
    const remove = event.target.closest("[data-proton-remove]");
    if (remove) return protonRemove(remove.dataset.protonRemove);
  };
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
