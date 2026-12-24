"use strict";

/// Dossier de synchronisation cloud de l'installation active, avec détection
/// dans le préfixe et choix manuel. Les jeux hors boutique n'en ont pas.
function saveSyncPathRow(g) {
  if (!["gog", "epic"].includes(g.provider)) return "";
  const installation = (g.installations || []).find((i) => i.active) || (g.installations || [])[0];
  const path = installation?.savePath || "";
  return `<div class="kv"><span>${esc(t("saves.currentPath"))}</span><b class="path">${esc(path || t("saves.notSet"))}</b></div>
    <div class="foot l"><button class="btn sec sm" id="sv-sync-detect">${ic("search")}${esc(t("saves.detect"))}</button><button class="btn sec sm" id="sv-sync-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button>${path ? `<button class="btn sec sm" id="sv-sync-clear">${esc(t("saves.clearPath"))}</button>` : ""}</div>`;
}

function renderSavesPanel(g) {
  const root = (app.cfg.save_root || "").trim();
  const status = app.data.ludusaviInstalled ? t("saves.ludusaviDetected") : t("saves.ludusaviMissing");
  return `<div class="sec0" id="saves"><h3>${esc(t("saves.title"))}</h3>
    <p class="hint">${esc(t("saves.hint"))}</p>
    <div class="kv"><span>${esc(t("saves.root"))}</span><b class="path">${esc(root || t("saves.disabled"))}</b></div>
    <div class="kv"><span>Ludusavi</span><b>${esc(status)}</b></div>${saveSyncPathRow(g)}
    <div class="foot l"><button class="btn sec sm" id="sv-root-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button>${root ? `<button class="btn sec sm" id="sv-root-clear">${esc(t("saves.clear"))}</button>` : ""}<button class="btn sec sm" id="sv-cloud">${ic("refresh")}${esc(t("saves.cloud"))}</button></div>
    <div id="sv-out" class="dim">${esc(t("saves.lastOperation"))}</div>
    <div id="sv-cloud-extras" class="svcloud" data-sv-game="${esc(g.id)}">
      <div class="svcloud-block">
        <div class="svcloud-head"><b>${esc(L("Journal cloud", "Cloud journal"))}</b><button class="btn sec sm" data-sv-cloud-refresh>${ic("refresh")}${esc(L("Actualiser", "Refresh"))}</button></div>
        <div id="sv-cloud-journal" class="sv-journal"><div class="sv-emptynote dim">${esc(t("log.loading"))}</div></div>
      </div>
      <div class="svcloud-block">
        <div class="svcloud-head"><b>${esc(L("Instantanés", "Snapshots"))}</b></div>
        <div id="sv-cloud-snapshots" class="sv-journal"><div class="sv-emptynote dim">${esc(t("log.loading"))}</div></div>
      </div>
    </div></div>`;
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
  const detectSync = $("#sv-sync-detect");
  if (detectSync) detectSync.onclick = () => run(async () => {
    const list = await invoke("save_detect", { id: g.id });
    if (!list.length) { toast(t("saves.detectNone"), true); return; }
    const sources = { memory: "saves.detectMemory", preset: "saves.detectPreset", heuristic: "saves.detectHeuristic" };
    modal(`<h2>${esc(t("saves.detectTitle"))}</h2><p class="hint">${esc(t("saves.detectHint"))}</p><div class="viewlist">${list.map((c) => `<div class="viewrow"><div><b>${esc(t(sources[c.source] || c.source))}</b><small>${esc(c.label)}</small><code>${esc(c.path)}</code></div><button class="btn sec sm" data-use="${esc(c.path)}">${esc(t("saves.detectUse"))}</button></div>`).join("")}</div><div class="foot"><button class="btn sec" data-other>${esc(t("saves.detectOther"))}</button><button class="btn sec" data-act="close">${esc(t("x.close"))}</button></div>`, true);
    $$("[data-use]").forEach((button) => (button.onclick = () => run(async () => {
      setGame(await invoke("save_set_path", { id: g.id, path: button.dataset.use }));
      closeModal();
      toast(t("toast.saved"));
      renderSheet();
    })));
    $("[data-other]").onclick = () => run(async () => {
      const path = await invoke("pick_folder");
      if (!path) return;
      setGame(await invoke("save_set_path", { id: g.id, path }));
      closeModal();
      toast(t("toast.saved"));
      renderSheet();
    });
  });
  const pickSync = $("#sv-sync-pick");
  if (pickSync) pickSync.onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (!path) return;
    setGame(await invoke("save_set_path", { id: g.id, path }));
    toast(t("toast.saved"));
    renderSheet();
  });
  const clearSync = $("#sv-sync-clear");
  if (clearSync) clearSync.onclick = () => run(async () => {
    setGame(await invoke("save_clear_path", { id: g.id }));
    toast(t("toast.saved"));
    renderSheet();
  });
  const cloud = $("#sv-cloud");
  if (cloud) cloud.onclick = () => run(async () => {
    try {
      const result = await invoke("cloud_sync", { id: g.id });
      toast(result.message || t("saves.cloudDone"));
      const out = $("#sv-out");
      if (out) out.textContent = result.message || t("saves.cloudDone");
    } catch (error) {
      if (String(error).includes("conflit")) return cloudConflictModal(g.id, String(error));
      throw error;
    } finally {
      if (app.sel === g.id) await loadCloudExtras(g);
    }
  });
  bindCloudExtras(g);
}

// ---------- journal cloud et instantanés ----------
let svCloudSeq = 0;

function svCloudJournalMarkup(entries) {
  const labels = {
    ok: L("Réussie", "Succeeded"),
    conflict: L("Conflit", "Conflict"),
    error: L("Échec", "Failed"),
  };
  if (!entries.length) return `<div class="sv-emptynote dim">${esc(L("Aucune synchronisation enregistrée pour ce jeu.", "No sync recorded for this game yet."))}</div>`;
  const rows = entries
    .slice()
    .sort((a, b) => (Number(b.at) || 0) - (Number(a.at) || 0))
    .slice(0, 10)
    .map((entry) => {
      const outcome = ["ok", "conflict", "error"].includes(entry.outcome) ? entry.outcome : "ok";
      return `<div class="sv-journal-row" data-outcome="${esc(outcome)}">
        <span class="sv-journal-when"><b>${esc(svDate(entry.at))}</b><small>${esc(String(entry.provider || "").toUpperCase())}</small></span>
        <span class="sv-journal-body"><span>${esc(entry.message || "")}</span>${entry.snapshot ? `<small class="path">${esc(entry.snapshot)}</small>` : ""}</span>
        <span class="sv-journal-outcome ${esc(outcome)}">${esc(labels[outcome])}</span>
      </div>`;
    })
    .join("");
  return rows;
}

function svCloudSnapshotsMarkup(snapshots) {
  if (!snapshots.length) return `<div class="sv-emptynote dim">${esc(L("Aucun instantané local.", "No local snapshot yet."))}</div>`;
  const filesLabel = (n) => L("{n} fichiers", "{n} files").replace("{n}", String(Number(n) || 0));
  const total = snapshots.reduce((sum, snap) => sum + (Number(snap.bytes) || 0), 0);
  const header = `<div class="sv-snapshot-row"><span class="svwhen"><b>${esc(L("Espace utilisé", "Space used"))}</b><small>${esc(svBytes(total))}</small></span></div>`;
  return header + snapshots
    .slice()
    .sort((a, b) => (Number(b.createdAt) || 0) - (Number(a.createdAt) || 0))
    .map((snap) => {
      const tag = snap.protected
        ? `<small>${esc(L("Protégé", "Protected"))}</small>`
        : snap.verified === false
          ? `<small>${esc(L("Non vérifié", "Unverified"))}</small>`
          : "";
      return `<div class="sv-snapshot-row">
      <span class="svwhen"><b>${esc(svDate(snap.createdAt))}</b><small>${esc(filesLabel(snap.files))} · ${esc(svBytes(snap.bytes))}</small>${tag}<small class="path">${esc(snap.path || "")}</small></span>
      <span class="svacts"><button class="btn sec sm" data-sv-snapshot-restore="${esc(snap.id)}" ${snap.verified === false ? "disabled" : ""}>${esc(L("Restaurer", "Restore"))}</button></span>
    </div>`;
    })
    .join("");
}

async function loadCloudExtras(g) {
  if (!g) return;
  const container = $("#sv-cloud-extras");
  if (!container || container.dataset.svGame !== g.id) return;
  const seq = ++svCloudSeq;
  const journalBox = $("#sv-cloud-journal", container);
  const snapshotsBox = $("#sv-cloud-snapshots", container);
  const stillCurrent = () => seq === svCloudSeq && container.isConnected && container.dataset.svGame === g.id;
  const [journalResult, snapshotsResult] = await Promise.allSettled([
    invoke("cloud_journal", { id: g.id }),
    invoke("cloud_snapshots", { id: g.id }),
  ]);
  if (!stillCurrent()) return;
  if (journalBox) {
    journalBox.innerHTML = journalResult.status === "fulfilled"
      ? svCloudJournalMarkup(Array.isArray(journalResult.value) ? journalResult.value : [])
      : `<div class="sv-emptynote dim">${esc(L("Journal cloud indisponible.", "Cloud journal unavailable."))}</div>`;
  }
  if (snapshotsBox) {
    snapshotsBox.innerHTML = snapshotsResult.status === "fulfilled"
      ? svCloudSnapshotsMarkup(Array.isArray(snapshotsResult.value) ? snapshotsResult.value : [])
      : `<div class="sv-emptynote dim">${esc(L("Instantanés indisponibles.", "Snapshots unavailable."))}</div>`;
  }
  $$("[data-sv-snapshot-restore]", container).forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled) return;
    if (!confirm(L("Remplacer la sauvegarde locale par cet instantané ? Un instantané de sécurité de l'état actuel est créé avant.", "Replace the local save with this snapshot? A safety snapshot of the current state is created first."))) return;
    svSetBusy(container, true);
    try {
      const result = await invoke("cloud_snapshot_restore", { id: g.id, snapshotId: button.dataset.svSnapshotRestore });
      const safety = result?.snapshot || "";
      const message = result?.message || L("Instantané restauré.", "Snapshot restored.");
      toast(safety ? `${message} · ${safety}` : message);
    } catch (error) {
      toast(String(error), true);
    } finally {
      svSetBusy(container, false);
      if (container.isConnected && container.dataset.svGame === g.id) await loadCloudExtras(g);
    }
  })));
}

function bindCloudExtras(g) {
  const container = $("#sv-cloud-extras");
  if (!container) return;
  const refresh = $("[data-sv-cloud-refresh]", container);
  if (refresh) refresh.onclick = () => run(async () => {
    if (refresh.disabled) return;
    refresh.disabled = true;
    try {
      await loadCloudExtras(g);
    } finally {
      refresh.disabled = false;
    }
  });
  loadCloudExtras(g);
}

// ---------- conflit de sauvegarde cloud ----------
function cloudConflictModal(id, message) {
  modal(`<h2>${esc(L("Conflit de sauvegarde cloud", "Cloud save conflict"))}</h2>
    <p class="desc">${esc(message || L("Les sauvegardes locale et cloud ont changé toutes les deux.", "Both the local and cloud saves changed."))}</p>
    <div class="conflict">
      <button class="btn sec conflict-opt" data-conflict="local"><b>${esc(L("Garder la sauvegarde locale", "Keep the local save"))}</b><small>${esc(L("La copie locale remplace le cloud.", "The local copy replaces the cloud."))}</small></button>
      <button class="btn sec conflict-opt" data-conflict="cloud"><b>${esc(L("Prendre la sauvegarde cloud", "Take the cloud save"))}</b><small>${esc(L("Le cloud remplace la copie locale.", "The cloud replaces the local copy."))}</small></button>
      <button class="btn sec conflict-opt" data-conflict="both"><b>${esc(L("Garder les deux", "Keep both"))}</b><small>${esc(L("La copie locale reste dans un instantané, puis le cloud est restauré.", "The local copy is kept in a snapshot, then the cloud is restored."))}</small></button>
    </div>
    <p class="hint">${esc(L("Un instantané de la sauvegarde locale est créé avant toute résolution.", "A snapshot of the local save is made before any resolution."))}</p>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("add.cancel"))}</button></div>`, true);
  $$("[data-conflict]").forEach((button) => (button.onclick = () => run(async () => {
    button.disabled = true;
    $$("[data-conflict]").forEach((item) => (item.disabled = true));
    let result;
    try {
      result = await invoke("cloud_conflict_resolve", { id, choice: button.dataset.conflict });
    } catch (error) {
      $$("[data-conflict]").forEach((item) => (item.disabled = false));
      throw error;
    }
    closeModal();
    toast(result.snapshot ? L("Conflit résolu. Instantané : {path}", "Conflict resolved. Snapshot: {path}").replace("{path}", result.snapshot) : L("Conflit résolu.", "Conflict resolved."));
    if (app.sel === id) renderSheet();
    else await loadCloudExtras(game(id) || { id });
  })));
}

function svBytes(n) {
  const value = Number(n) || 0;
  if (value < 1024) return `${value} ${t("saves.bytes")}`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} ${t("saves.kb")}`;
  return `${(value / (1024 * 1024)).toFixed(1)} ${t("saves.mb")}`;
}

function svSetBusy(box, busy) {
  $$("[data-sv-preview], [data-sv-export], [data-sv-restore], [data-sv-snapshot-restore], [data-sv-cloud-refresh]", box).forEach((button) => (button.disabled = busy));
}

function svDate(when) {
  if (!when) return "—";
  // Les horodatages backend sont en secondes ; les anciennes sauvegardes
  // Ludusavi utilisent une chaîne ISO. On accepte les deux.
  const value = typeof when === "number" && when < 1e12 ? when * 1000 : when;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? when : date.toLocaleString(locale());
}

function renderSaveBackups() {
  const box = $("#sv-backups");
  const state = app.svBackups;
  if (!box || !state) return;
  if (!state.entries.length) {
    box.innerHTML = `<div class="dim">${esc(t("saves.noBackups"))}</div>`;
    return;
  }
  box.innerHTML = `<div class="svlist">${state.entries.map((entry) => `<div class="svrow">
    <span class="svwhen"><b>${esc(svDate(entry.when))}</b><small>${esc(svBytes(entry.size))}${entry.locked ? " · " + esc(t("saves.locked")) : ""}</small></span>
    <span class="svacts"><button class="btn sec sm" data-sv-preview="${esc(entry.id)}">${esc(t("saves.preview"))}</button><button class="btn sec sm" data-sv-export="${esc(entry.id)}">${esc(t("saves.export"))}</button><button class="btn sm" data-sv-restore="${esc(entry.id)}">${esc(t("saves.restore"))}</button></span>
  </div>`).join("")}</div>`;
  $$("[data-sv-preview]", box).forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled) return;
    svSetBusy(box, true);
    try {
      const preview = $("#sv-preview");
      if (preview) preview.innerHTML = `<pre class="logbox">${esc(t("log.loading"))}</pre>`;
      const text = await invoke("ludusavi_preview", { id: state.id, backupId: button.dataset.svPreview });
      if (preview) preview.innerHTML = `<h4>${esc(t("saves.previewTitle"))}</h4><pre class="logbox">${esc(text || t("saves.previewEmpty"))}</pre>`;
    } finally {
      svSetBusy(box, false);
    }
  })));
  $$("[data-sv-export]", box).forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled) return;
    const destination = await invoke("pick_folder");
    if (!destination) return;
    svSetBusy(box, true);
    try {
      const path = await invoke("ludusavi_export", { id: state.id, backupId: button.dataset.svExport, destination });
      toast(t("saves.exported", { path }));
    } finally {
      svSetBusy(box, false);
    }
  })));
  $$("[data-sv-restore]", box).forEach((button) => (button.onclick = () => run(async () => {
    if (button.disabled || !confirm(t("saves.restoreConfirm"))) return;
    svSetBusy(box, true);
    try {
      const text = await invoke("ludusavi_restore", { id: state.id, backupId: button.dataset.svRestore });
      toast(t("saves.restored"));
      const preview = $("#sv-preview");
      if (preview) preview.innerHTML = text ? `<pre class="logbox">${esc(text)}</pre>` : "";
    } finally {
      svSetBusy(box, false);
    }
  })));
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
    if (app.view === "settings") renderSheetKeepScroll();
    else if (app.open && game(app.sel)) renderSheet();
    else renderAll();
  });
}
