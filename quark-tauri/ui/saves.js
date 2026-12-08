let saveProgTimer;

function saveBackupProgress(p) {
  const el = $("#saveprog"); if (!el) return;
  clearTimeout(saveProgTimer);
  const files = Number(p.savedFiles) || 0, games = Number(p.savedGames) || 0;
  if (p.phase === "done") {
    const errors = Array.isArray(p.errors) ? p.errors : [];
    el.hidden = false;
    el.className = `saveprog ${errors.length ? "err" : "ok"}`;
    el.innerHTML = `<div class="sptop"><b>${esc(t("saves.scanDone"))}</b><span>${files} ${esc(t("saves.savedFiles"))} · ${games} ${esc(t("saves.savedGames"))}</span></div>
      <div class="spmeta"><span>${esc(errors.length ? errors[errors.length - 1] : t("saves.scanSummary", { files, games }))}</span><span>${p.total || 0}/${p.total || 0}</span></div>`;
    saveProgTimer = setTimeout(() => { el.hidden = true; }, errors.length ? 12000 : 6000);
    return;
  }
  const total = Number(p.total) || 0, current = Number(p.current) || 0;
  const pct = total ? Math.min(100, Math.round((current / total) * 100)) : 0;
  el.hidden = false;
  el.className = "saveprog";
  el.innerHTML = `<div class="sptop"><b>${esc(t("saves.scanTitle"))}</b><span>${current}/${total}</span></div>
    <div class="spbar"><i style="width:${pct}%"></i></div>
    <div class="spmeta"><span>${esc(p.game || t("saves.scanPreparing"))}</span><span>${files} ${esc(t("saves.savedFiles"))} · ${games} ${esc(t("saves.savedGames"))}</span></div>`;
}

async function saveBackupAll(auto = false) {
  if (app.savesRunning) return;
  app.savesRunning = true;
  try {
    const report = await invoke("save_backup_all");
    if (!auto && report?.skippedReason) toast(report.skippedReason, true);
    else if (!auto && !report?.total) toast(t("saves.scanEmpty"), true);
  } catch (error) { if (!auto) toast(String(error), true); }
  finally { app.savesRunning = false; }
}

function saveFilesTable(preview) {
  return `<div class="savelist">${preview.files.map((f) => `<div class="saverow ${f.failed ? "bad" : ""}"><span class="path" title="${esc(f.path)}">${esc(f.path)}</span><em>${esc(f.change || "")}</em><small>${f.bytes != null ? fmtBytes(f.bytes) : ""}</small></div>`).join("") || `<div class="dim">${esc(t("saves.none"))}</div>`}</div>
    ${preview.errors.length ? `<div class="sline err">${preview.errors.map(esc).join("<br>")}</div>` : ""}`;
}

const BYTE_UNITS = {
  fr: ["o", "Ko", "Mo", "Go"],
  en: ["B", "KB", "MB", "GB"],
  es: ["B", "KB", "MB", "GB"],
  de: ["B", "KB", "MB", "GB"],
  pt: ["B", "KB", "MB", "GB"],
  ru: ["Б", "КБ", "МБ", "ГБ"],
};

function fmtBytes(bytes) {
  const units = BYTE_UNITS[app.lang] || BYTE_UNITS.en;
  let value = Math.max(0, Number(bytes) || 0), unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1; }
  return `${unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

function renderSavesPanel(g) {
  return `<div class="sec0" id="saves"><h3>${esc(t("saves.title"))}</h3>
    <p class="hint">${esc(t("saves.hint"))}</p>
    <div class="foot l"><button class="btn sec sm" id="sv-detect">${ic("search")}${esc(t("saves.detect"))}</button><button class="btn sec sm" id="sv-preview">${esc(t("saves.preview"))}</button><button class="btn sm" id="sv-backup">${esc(t("saves.backup"))}</button><button class="btn sec sm" id="sv-list">${esc(t("saves.backups"))}</button><button class="btn sec sm" id="sv-cloud">${ic("refresh")}${esc(t("saves.cloud"))}</button></div>
    <div class="row2"><input type="text" id="sv-folder" placeholder="${esc(t("saves.folder"))}"><button class="btn sec sm" id="sv-add">${ic("plus")}${esc(t("saves.addFolder"))}</button></div>
    <div id="sv-folders"></div>
    <div id="sv-out"></div></div>`;
}

function bindSavesPanel(g) {
  const out = $("#sv-out");
  const folders = $("#sv-folders");
  const refreshFolders = async () => {
    try {
      const list = await invoke("save_folders", { id: g.id });
      const current = list[0]
        ? `<div class="viewrow"><div><small>${esc(t("saves.currentPath"))}</small><code>${esc(list[0])}</code></div><button class="btn sec sm" data-clear title="${esc(t("saves.clearPath"))}">${ic("x")}</button></div>`
        : "";
      folders.innerHTML = current + list.map((path) => `<div class="viewrow"><code>${esc(path)}</code><button class="btn sec sm" data-rm="${esc(path)}" title="${esc(t("saves.removeFolder"))}">${ic("x")}</button></div>`).join("");
      const clear = $("[data-clear]", folders);
      if (clear) clear.onclick = () => run(async () => {
        await invoke("save_clear_path", { id: g.id });
        await refreshFolders();
        toast(t("toast.saved"));
      });
      $$("[data-rm]", folders).forEach((button) => (button.onclick = () => run(async () => {
        await invoke("save_remove_folder", { id: g.id, path: button.dataset.rm });
        await refreshFolders();
        toast(t("toast.saved"));
      })));
    } catch {
      folders.innerHTML = "";
    }
  };
  refreshFolders();
  $("#sv-detect").onclick = () => run(async () => {
    const list = await invoke("save_detect", { id: g.id });
    if (!list.length) { toast(t("saves.detectNone"), true); return; }
    const sources = { memory: "saves.detectMemory", preset: "saves.detectPreset", heuristic: "saves.detectHeuristic" };
    modal(`<h2>${esc(t("saves.detectTitle"))}</h2><p class="hint">${esc(t("saves.detectHint"))}</p><div class="viewlist">${list.map((c) => `<div class="viewrow"><div><b>${esc(t(sources[c.source] || c.source))}</b><small>${esc(c.label)}</small><code>${esc(c.path)}</code></div><button class="btn sec sm" data-use="${esc(c.path)}">${esc(t("saves.detectUse"))}</button></div>`).join("")}</div><div class="foot"><button class="btn sec" data-other>${esc(t("saves.detectOther"))}</button><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
    $$("[data-use]").forEach((button) => (button.onclick = () => run(async () => {
      await invoke("save_set_path", { id: g.id, path: button.dataset.use });
      closeModal();
      await refreshFolders();
      toast(t("toast.saved"));
    })));
    $("[data-other]").onclick = () => run(async () => {
      const path = await invoke("pick_folder");
      if (!path) return;
      await invoke("save_set_path", { id: g.id, path });
      closeModal();
      await refreshFolders();
      toast(t("toast.saved"));
    });
  });
  $("#sv-preview").onclick = () => run(async () => { out.innerHTML = `<div class="dim">${esc(t("log.loading"))}</div>`; const p = await invoke("save_preview", { id: g.id }); out.innerHTML = `<div class="kv"><span>${esc(t("saves.changed"))}</span><b>${p.changedGames ?? "—"} · ${p.processedBytes != null ? fmtBytes(p.processedBytes) : "—"}</b></div>${saveFilesTable(p)}`; });
  $("#sv-backup").onclick = () => run(async () => { $("#sv-backup").disabled = true; try { await invoke("save_backup", { id: g.id, phase: "before" }); toast(t("saves.backupDone")); } finally { $("#sv-backup").disabled = false; } });
  $("#sv-list").onclick = () => run(async () => { const list = await invoke("save_backups", { id: g.id }); modal(`<h2>${esc(t("saves.backups"))}</h2>${list.length ? `<div class="viewlist">${list.map((b) => `<div class="viewrow"><div><b>${esc(b.when)}</b><small>${b.locked ? ic("lock") : ""}</small></div><button class="btn sec sm" data-restore="${esc(b.id)}">${esc(t("saves.restore"))}</button></div>`).join("")}</div>` : `<p class="dim">${esc(t("saves.none"))}</p>`}<div class="foot"><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
    $$("[data-restore]").forEach((b) => (b.onclick = () => restoreBackup(g, b.dataset.restore))); });
  $("#sv-cloud").onclick = () => run(async () => { const r = await invoke("cloud_sync", { id: g.id }); toast(r.message || t("saves.cloudDone")); });
  $("#sv-add").onclick = () => run(async () => {
    const typed = $("#sv-folder").value.trim();
    const path = typed || await invoke("pick_folder");
    if (!path) return;
    await invoke("save_add_folder", { id: g.id, path });
    $("#sv-folder").value = "";
    await refreshFolders();
    toast(t("toast.saved"));
  });
}

async function restoreBackup(g, backupId) {
  const preview = await invoke("save_restore_preview", { id: g.id, backupId });
  modal(`<h2>${esc(t("saves.restore"))}</h2><p class="desc">${esc(t("saves.confirmRestore"))}</p>${saveFilesTable(preview)}${foot(t("saves.restore"), "red")}`, true);
  $("#ok").onclick = () => run(async () => { await invoke("save_restore", { id: g.id, backupId, expectedPaths: preview.files.map((f) => f.path) }); closeModal(); toast(t("saves.restoreDone")); });
}
