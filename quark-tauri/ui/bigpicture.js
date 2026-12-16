"use strict";
// Interface Big Picture du mode console : grands visuels, tuiles et navigation
// entièrement à la manette. Aucun état propre : tout vient de la bibliothèque.

function bpClockText() {
  const now = new Date();
  return `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
}

function bpTile(g) {
  const art = g.coverUrl || g.heroUrl;
  const live = app.running.has(g.id);
  return `<button type="button" class="bp-tile${live ? " live" : ""}" data-bp-open="${esc(g.id)}" style="${accent(g)}">
    <span class="bp-cover" style="${art ? `background-image:url('${esc(art)}')` : ""}">${art ? "" : `<b>${esc(g.monogram)}</b>`}${live ? `<i class="bp-live">${ic("play")}</i>` : ""}</span>
    <span class="bp-meta"><b>${esc(g.name)}</b><small>${live ? esc(t("detail.playingNow")) : esc(hm(g.playtimeSecs))}</small></span>
  </button>`;
}

function renderBigPicture() {
  const games = app.data.games.slice();
  const recent = games.slice().sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0) || b.addedAt - a.addedAt);
  const runningGame = games.find((g) => app.running.has(g.id));
  const hero = runningGame || recent[0] || games[0] || null;
  const gname = QuarkDeck.gamepadName?.() || "";
  const header = `<header class="bp-head">
    <div class="bp-brand"><img src="quark.png" alt=""><b>QUARK</b></div>
    <div class="bp-head-right">${gname ? `<span class="bp-pad">${ic("gamepad")}${esc(gname)}</span>` : ""}<span class="bp-clock" id="bp-clock">${bpClockText()}</span><button type="button" class="bp-icon" data-act="settings" tabindex="-1" title="${esc(t("settings.title"))}">${ic("gear")}</button></div>
  </header>`;

  if (!hero) {
    return `<div class="bp"><div class="bp-scroll">
      ${header}
      <section class="bp-hero empty"><div class="bp-hero-in"><span class="bp-kicker">${esc(t("library.title"))}</span><h1>${esc(t("empty.title"))}</h1><p>${esc(t("empty.subtitle"))}</p>
        <div class="bp-actions"><button type="button" class="bp-play" data-act="add">${ic("plus")}${esc(t("empty.add"))}</button></div></div></section>
      <div class="bp-tiles">${bpNavTiles()}</div>
    </div></div>`;
  }

  const art = hero.heroUrl || hero.coverUrl;
  const heroTitle = hero.logoUrl ? `<img class="bp-logo" src="${esc(hero.logoUrl)}" alt="${esc(hero.name)}">` : `<h1>${esc(hero.name)}</h1>`;
  const resume = app.running.has(hero.id) ? t("detail.stop") : t("detail.play");
  const tiles = recent.filter((g) => g.id !== hero.id).slice(0, 8);
  return `<div class="bp"><div class="bp-scroll">
    ${header}
    <section class="bp-hero" style="${accent(hero)}">
      <div class="bp-art" style="${art ? `background-image:url('${esc(art)}')` : ""}"></div>${art ? "" : `<span class="bp-mono">${esc(hero.monogram)}</span>`}<div class="bp-shade"></div>
      <div class="bp-hero-in">
        <span class="bp-kicker">${app.running.has(hero.id) ? esc(t("detail.playingNow")) : esc(L("Reprendre", "Continue"))}</span>
        ${heroTitle}
        <p>${esc([hero.genres[0], hm(hero.playtimeSecs), hero.lastPlayed ? rel(hero.lastPlayed) : ""].filter(Boolean).join(" · "))}</p>
        <div class="bp-actions">
          <button type="button" class="bp-play${app.running.has(hero.id) ? " run" : ""}" data-bp-play="${esc(hero.id)}">${ic(app.running.has(hero.id) ? "stop" : "play")}${esc(resume)}</button>
          <button type="button" class="bp-sec" data-bp-open="${esc(hero.id)}">${esc(L("Fiche du jeu", "Game page"))}</button>
        </div>
      </div>
    </section>
    <div class="bp-body">
      ${tiles.length ? `<section class="bp-section"><h2>${esc(L("Reprendre une partie", "Jump back in"))}</h2><div class="bp-row">${tiles.map(bpTile).join("")}</div></section>` : ""}
      <section class="bp-section"><h2>${esc(L("Explorer", "Browse"))}</h2><div class="bp-tiles">${bpNavTiles()}</div></section>
    </div>
  </div></div>`;
}

function bpNavTiles() {
  const item = (action, label, sub, icon, attrs = "") =>
    `<button type="button" class="bp-nav" ${attrs}>${ic(icon)}<span><b>${esc(label)}</b><small>${esc(sub)}</small></span></button>`;
  const count = app.data.games.length;
  return [
    item("library", t("nav.library"), L("{n} jeux", "{n} games").replace("{n}", count), "grid", 'data-bp-view="library"'),
    item("store", t("x.store"), L("Découvrir et acheter", "Discover and buy"), "tag", 'data-bp-view="store"'),
    item("mygames", t("x.mygames"), L("Boutiques connectées", "Connected stores"), "download", 'data-bp-view="mygames"'),
    item("search", t("x.search"), L("Trouver un jeu", "Find a game"), "search", "data-bp-search=\"1\""),
    item("transfers", t("pv.transfers"), L("Téléchargements en cours", "Current downloads"), "download", 'data-act="transfers"'),
    item("settings", t("settings.title"), L("Réglages de Quark", "Quark settings"), "gear", 'data-act="settings"'),
  ].join("");
}

function bindBigPicture() {
  $$("#sheet [data-bp-open]").forEach((button) => {
    button.onclick = () => {
      const id = button.dataset.bpOpen;
      if (!game(id)) return;
      setView("library");
      select(id);
    };
  });
  $$("#sheet [data-bp-play]").forEach((button) => {
    button.onclick = () => {
      const id = button.dataset.bpPlay;
      if (!game(id)) return;
      app.sel = id;
      app.tab = defaultDetailTab(game(id));
      acts.play();
    };
  });
  $$("#sheet [data-bp-view]").forEach((button) => {
    button.onclick = () => {
      setView(button.dataset.bpView);
      refocusBigPicture();
    };
  });
  const search = $("#sheet [data-bp-search]");
  if (search) search.onclick = () => { acts.palette(); QuarkDeck.refocus(); };
}

function refocusBigPicture() {
  QuarkDeck.refocus();
}
