"use strict";

function renderSavesPanel(g) {
  const root = (app.cfg.save_root || "").trim();
  const status = app.data.ludusaviInstalled ? t("saves.ludusaviDetected") : t("saves.ludusaviMissing");
  return `<div class="sec0" id="saves"><h3>${esc(t("saves.title"))}</h3>
    <p class="hint">${esc(t("saves.hint"))}</p>
    <div class="kv"><span>${esc(t("saves.root"))}</span><b class="path">${esc(root || t("saves.disabled"))}</b></div>
    <div class="kv"><span>Ludusavi</span><b>${esc(status)}</b></div>
    <div class="foot l"><button class="btn sec sm" id="sv-root-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button>${root ? `<button class="btn sec sm" id="sv-root-clear">${esc(t("saves.clear"))}</button>` : ""}<button class="btn sec sm" id="sv-cloud">${ic("refresh")}${esc(t("saves.cloud"))}</button></div>
    <div id="sv-out" class="dim">${esc(t("saves.lastOperation"))}</div></div>`;
}

function bindSavesPanel(g) {
  const pick = $("#sv-root-pick");
  if (pick) pick.onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (!path) return;
    await cfgSet({ save_root: path });
    toast(t("toast.saved"));
    renderAll();
  });
  const clear = $("#sv-root-clear");
  if (clear) clear.onclick = () => run(async () => {
    await cfgSet({ save_root: null });
    toast(t("toast.saved"));
    renderAll();
  });
  const cloud = $("#sv-cloud");
  if (cloud) cloud.onclick = () => run(async () => {
    const result = await invoke("cloud_sync", { id: g.id });
    toast(result.message || t("saves.cloudDone"));
  });
}

function savesFirstRunModal() {
  modal(`<h2>${esc(t("saves.firstRun"))}</h2><p class="desc">${esc(t("saves.firstRunHint"))}</p>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("saves.skip"))}</button><button class="btn" id="ok">${esc(t("saves.chooseRoot"))}</button></div>`, true);
  $("#ok").onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (!path) return;
    await cfgSet({ save_root: path });
    closeModal();
    toast(t("toast.saved"));
  });
}
