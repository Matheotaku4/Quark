"use strict";
// Onboarding, nouveautés et sélection multiple.

function onboardingModal() {
  const langOpts = app.data.languages.map((l) => [l.id, l.label]);
  const themeOpts = app.data.themes.map((th) => [th.id, th.id.startsWith("ext:") ? `${th.label} · ${t("theme.extension")}` : th.label]);
  const pages = [["library", t("nav.library")], ["home", t("x.home")], ["store", t("x.store")], ["my_games", t("x.mygames")]];
  modal(`<h2>${esc(t("onboarding.title"))}</h2><p class="desc">${esc(t("onboarding.subtitle"))}</p>
    <div class="row2">${lab(t("onboarding.language"), sel("ob-lang", langOpts, app.cfg.ui_language))}${lab(t("onboarding.theme"), sel("ob-theme", themeOpts, app.cfg.theme))}</div>
    ${lab(t("onboarding.start"), sel("ob-start", pages, app.cfg.start_page))}
    ${lab(t("onboarding.install"), inp("ob-install", app.cfg.default_install_dir || "~/Games", "~/Games"))}
    ${lab(t("onboarding.saves"), `<div class="row2">${inp("ob-saves", app.cfg.save_root || "", "~/Sauvegardes")}<button class="btn sec sm" id="ob-saves-pick">${ic("folder")}${esc(t("saves.pickFolder"))}</button></div>`)}
    <label class="check"><input type="checkbox" id="ob-auto" ${app.cfg.auto_update ? "checked" : ""}> ${esc(t("onboarding.autoUpdate"))}</label>
    <div class="foot"><button class="btn sec" data-act="close">${esc(t("onboarding.skip"))}</button><button class="btn" id="ok">${esc(t("onboarding.finish"))}</button></div>`, true);
  $("#ob-saves-pick").onclick = () => run(async () => {
    const path = await invoke("pick_folder");
    if (path) $("#ob-saves").value = path;
  });
  $("#ok").onclick = () => run(async () => {
    await cfgSet({
      ui_language: $("#ob-lang").value, theme: $("#ob-theme").value, start_page: $("#ob-start").value,
      default_install_dir: $("#ob-install").value.trim() || null,
      save_root: $("#ob-saves").value.trim() || null,
      auto_update: $("#ob-auto").checked,
      onboarding_done: true, last_seen_version: app.data.version,
    });
    closeModal(); applySettings(); app.view = ({ home: "home", library: "library", store: "store", my_games: "mygames" })[app.cfg.start_page] || "library";
    renderAll(); toast(t("toast.saved"));
  });
}

function whatsNewModal() {
  modal(`<h2>${esc(t("whatsnew.title"))}</h2><p class="desc">${esc(t("whatsnew.body"))}</p>
    <div class="card mini"><b>Quark ${esc(app.data.version)}</b><p class="hint">${esc(t("pv.subtitle"))}</p></div>
    ${foot(t("onboarding.finish"))}`);
  $("#ok").onclick = () => run(async () => { await cfgSet({ last_seen_version: app.data.version }); closeModal(); });
}

function batchRemoveModal() {
  const n = app.marked.size;
  if (!n) return;
  modal(`<h2>${esc(t("batch.remove"))}</h2><p class="desc">${esc(t("batch.removeBody", { n }))}</p><p class="hint">${esc(t("remove.batchNote"))}</p>${foot(t("batch.remove"), "red")}`);
  $("#ok").onclick = () => run(async () => {
    const ids = [...app.marked];
    const removed = await invoke("remove_games", { ids });
    // Le backend conserve les jeux en cours : ne les retire pas de l'écran.
    const gone = new Set(ids.filter((id) => !app.running.has(id)));
    app.data.games = app.data.games.filter((g) => !gone.has(g.id));
    app.marked.clear(); closeModal(); app.sel = filtered()[0]?.id ?? null; renderAll(); toast(t("toast.removed") + (removed ? ` · ${removed}` : ""));
  });
}

function batchStatusModal() {
  const ids = [...app.marked];
  modal(`<h2>${esc(t("batch.status"))}</h2><div class="pills">${ST_ORDER.map((status) => `<button data-batch-status="${status}">${esc(t("status." + status))}</button>`).join("")}</div>${foot(t("x.close"))}`);
  $("#ok").onclick = closeModal;
  $$("[data-batch-status]").forEach((button) => (button.onclick = () => run(async () => {
    for (const id of ids) setGame(await invoke("set_status", { id, status: button.dataset.batchStatus }));
    app.marked.clear(); closeModal(); renderAll(); toast(t("toast.saved"));
  })));
}
function batchFavorite() {
  const ids = [...app.marked];
  const enable = ids.some((id) => !game(id)?.favorite);
  run(async () => {
    for (const id of ids) setGame(await invoke("set_favorite", { id, favorite: enable }));
    app.marked.clear(); renderAll(); toast(t("toast.saved"));
  });
}
function renderBatch() {
  const bar = $("#batchbar"); if (!bar) return;
  bar.hidden = !app.marked.size;
  if (!app.marked.size) { bar.innerHTML = ""; return; }
  bar.innerHTML = `<span>${esc(t("batch.selected", { n: app.marked.size }))}</span><button class="btn sec sm" data-act="batch-fav">${ic("star")}${esc(t("batch.favorite"))}</button><button class="btn sec sm" data-act="batch-status">${ic("tag")}${esc(t("batch.status"))}</button><button class="btn sec sm" data-act="batch-clear">${esc(t("batch.clear"))}</button><button class="btn red sm" data-act="batch-remove">${esc(t("batch.remove"))}</button>`;
}
