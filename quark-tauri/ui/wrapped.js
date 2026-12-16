"use strict";
// Quark Wrapped : bilan annuel inspiré de Spotify Wrapped.
// Toutes les données viennent de `wrapped_data` et restent locales.

const WRAPPED_THEMES = 7;

function wrappedGame(gameId) {
  return (app.data?.games || []).find((item) => item.id === gameId) || null;
}

function wrappedDate(ts) {
  if (!ts) return "—";
  return new Date(ts * 1000).toLocaleDateString(locale(), { day: "numeric", month: "long", timeZone: "UTC" });
}

function wrappedMonth(year, index) {
  return new Date(year, index, 1).toLocaleDateString(locale(), { month: "short" });
}

function wrappedSlides(data) {
  if (!data || !data.sessions) {
    return `<section class="wslide wintro"><p class="wkicker">Quark Wrapped</p><h1>${esc(data?.year || "")}</h1><p class="wlead">${esc(t("wrapped.empty"))}</p></section>`;
  }
  const top = data.topGames || [];
  const first = top[0];
  const max = Math.max(1, ...top.map((game) => game.secs));
  const months = data.months || [];
  const monthMax = Math.max(1, ...months);
  const cover = first ? wrappedGame(first.id)?.coverUrl : null;
  return [
    `<section class="wslide wintro"><p class="wkicker">Quark Wrapped</p><h1>${esc(data.year)}</h1><p class="wlead">${esc(t("wrapped.intro"))}</p><p class="wbig">${esc(hm(data.totalSecs))}</p><p class="wsub">${esc(t("wrapped.total"))}</p></section>`,
    `<section class="wslide wcounts"><p class="wkicker">${esc(t("wrapped.intro"))}</p><div class="wgrid"><div><b>${data.sessions}</b><span>${esc(t("wrapped.sessions"))}</span></div><div><b>${data.gamesPlayed}</b><span>${esc(t("wrapped.games"))}</span></div><div><b>${data.daysPlayed}</b><span>${esc(t("wrapped.days"))}</span></div></div><p class="wlead">${esc(t("wrapped.streak"))} · ${data.bestStreak} ${esc(t("wrapped.daysUnit"))}</p></section>`,
    first
      ? `<section class="wslide wtopgame">${cover ? `<div class="wart" style="background-image:url('${esc(cover)}')"></div>` : `<div class="wart mono">${esc((first.name || "?").slice(0, 2).toUpperCase())}</div>`}<div class="wshade"></div><div class="wcontent"><p class="wkicker">${esc(t("wrapped.topGame"))}</p><h2>${esc(first.name)}</h2><p class="wbig">${esc(hm(first.secs))}</p><p class="wsub">${first.sessions} ${esc(t("wrapped.sessions"))}</p></div></section>`
      : "",
    `<section class="wslide wtopfive"><p class="wkicker">${esc(t("wrapped.topFive"))}</p><div class="wlist">${top.map((game, index) => `<div class="wrow"><span class="wnum">${index + 1}</span><div><b>${esc(game.name)}</b><i style="width:${(game.secs / max) * 100}%"></i></div><span>${esc(hm(game.secs))}</span></div>`).join("")}</div></section>`,
    `<section class="wslide wdetails"><p class="wkicker">${esc(t("wrapped.intro"))}</p><div class="wduo"><div><span>${esc(t("wrapped.genre"))}</span><b>${esc(data.topGenre || "—")}</b></div><div><span>${esc(t("wrapped.bestDay"))}</span><b>${esc(wrappedDate(data.bestDayTs))} · ${esc(hm(data.bestDaySecs))}</b></div><div><span>${esc(t("wrapped.longest"))}</span><b>${esc(data.longestGame || "—")} · ${esc(hm(data.longestSecs))}</b></div><div><span>${esc(t("wrapped.days"))}</span><b>${data.daysPlayed}</b></div></div></section>`,
    `<section class="wslide wmonths"><p class="wkicker">${esc(t("wrapped.months"))}</p><div class="wmbars">${months.map((secs, index) => `<div><i style="height:${secs ? Math.max(2, (secs / monthMax) * 100) : 0}%"></i><span>${esc(wrappedMonth(data.year, index))}</span></div>`).join("")}</div></section>`,
    `<section class="wslide woutro"><p class="wkicker">Quark Wrapped</p><h1>${esc(data.year)}</h1><p class="wlead">${esc(t("wrapped.shareHint"))}</p><p class="wbig">${esc(hm(data.totalSecs))}</p><p class="wsub">${esc(t("wrapped.total"))}</p></section>`,
  ].filter(Boolean);
}

function wrappedOverlay() {
  let root = $("#wrapped");
  if (!root) {
    root = document.createElement("div");
    root.id = "wrapped";
    document.body.append(root);
  }
  return root;
}

function renderWrapped() {
  const root = wrappedOverlay();
  const state = app.wrapped;
  const data = state?.data;
  if (!data) return;
  const slides = wrappedSlides(data);
  state.index = Math.max(0, Math.min(state.index || 0, slides.length - 1));
  const years = (data.years || []).includes(data.year) ? data.years : [data.year, ...(data.years || [])];
  root.className = `wrapped wtheme-${state.index % WRAPPED_THEMES}`;
  root.innerHTML = `<header class="whead"><span>QUARK WRAPPED</span><span class="whead-right"><select id="wrapped-year" aria-label="${esc(t("wrapped.year"))}">${years.map((year) => `<option value="${year}" ${year === data.year ? "selected" : ""}>${year}</option>`).join("")}</select><button class="wclose" data-wrapped-close aria-label="${esc(t("wrapped.close"))}">${ic("x")}</button></span></header>
    <div class="wbody">${slides[state.index]}</div>
    <footer class="wfoot"><button class="btn sec" data-wrapped-nav="prev" ${state.index === 0 ? "disabled" : ""}>${ic("back")}${esc(t("wrapped.prev"))}</button><span class="wdots">${slides.map((_, index) => `<i class="${index === state.index ? "on" : ""}"></i>`).join("")}</span><button class="btn" data-wrapped-nav="next" ${state.index === slides.length - 1 ? "disabled" : ""}>${esc(t("wrapped.next"))}${ic("next")}</button></footer>`;
  bindWrapped(slides.length);
}

function bindWrapped(count) {
  const root = $("#wrapped");
  const close = $("[data-wrapped-close]", root);
  if (close) close.onclick = closeWrapped;
  $$("[data-wrapped-nav]", root).forEach((button) => (button.onclick = () => {
    app.wrapped.index += button.dataset.wrappedNav === "next" ? 1 : -1;
    if (app.wrapped.index < 0) app.wrapped.index = 0;
    if (app.wrapped.index >= count) app.wrapped.index = count - 1;
    renderWrapped();
  }));
  const year = $("#wrapped-year", root);
  if (year) year.onchange = () => run(() => openWrapped(Number(year.value)));
}

function closeWrapped() {
  const root = $("#wrapped");
  if (root) root.remove();
  document.removeEventListener("keydown", wrappedKeys, true);
  if (app.wrapped) app.wrapped.keybound = false;
}

function wrappedKeys(event) {
  if (!app.wrapped?.data) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopImmediatePropagation();
    closeWrapped();
    return;
  }
  if (event.key === "ArrowRight") {
    event.preventDefault();
    event.stopImmediatePropagation();
    app.wrapped.index += 1;
    renderWrapped();
  } else if (event.key === "ArrowLeft") {
    event.preventDefault();
    event.stopImmediatePropagation();
    app.wrapped.index = Math.max(0, app.wrapped.index - 1);
    renderWrapped();
  }
}

async function openWrapped(year = null) {
  app.wrapped ||= { data: null, index: 0, keybound: false };
  const data = await invoke("wrapped_data", { year: year ?? null });
  app.wrapped.data = data;
  app.wrapped.index = 0;
  renderWrapped();
  if (!app.wrapped.keybound) {
    document.addEventListener("keydown", wrappedKeys, true);
    app.wrapped.keybound = true;
  }
}
