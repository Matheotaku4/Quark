"use strict";
// Mode Deck et mode console : activation, focus spatial, navigation manette,
// clavier à l'écran et icônes adaptées à la famille de manette.

const QuarkDeck = (() => {
  const state = {
    active: false,
    ready: false,
    mode: "auto",
    console: false,
    status: { steam_deck: false, gamescope: false, gamepad: false, gamepad_family: "xbox", gamepad_name: null },
    previousFullscreen: false,
    osk: null,
  };
  const dirs = new Set(["up", "down", "left", "right"]);
  const PAD_GLYPHS = {
    xbox: { confirm: "A", back: "B", play: "X", favorite: "Y", prev: "LB", next: "RB", menu: "Start" },
    playstation: { confirm: "✕", back: "○", play: "□", favorite: "△", prev: "L1", next: "R1", menu: "Options" },
    nintendo: { confirm: "A", back: "B", play: "X", favorite: "Y", prev: "L", next: "R", menu: "+" },
    generic: { confirm: "A", back: "B", play: "X", favorite: "Y", prev: "L1", next: "R1", menu: "Start" },
  };
  const OSK_ROWS = [
    "azertyuiop",
    "qsdfghjklm",
    "wxcvbn12345",
    "67890-_.'",
  ];

  const modalOpen = () => !!$("#modal .modal");
  const scope = () => (state.osk ? state.osk.root : modalOpen() ? $("#modal") : $("#shell"));
  const family = () => {
    const value = state.status.gamepad_family || "xbox";
    return PAD_GLYPHS[value] ? value : "xbox";
  };
  const glyphs = () => PAD_GLYPHS[family()] || PAD_GLYPHS.xbox;

  function visible(el) {
    if (!el || el.disabled || el.hidden || el.getAttribute("aria-hidden") === "true") return false;
    if (el.closest("[hidden]")) return false;
    const style = getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") return false;
    const rect = el.getBoundingClientRect();
    return rect.width > 1 && rect.height > 1;
  }

  function focusables() {
    const root = scope();
    if (!root) return [];
    return $$("button, a[href], input, select, textarea, summary, [tabindex]", root).filter((el) => {
      if (el.tabIndex < 0) return false;
      if (el.type === "hidden") return false;
      // Les conteneurs défilants (liste, fiche) ne sont pas des cibles : ils
      // masquaient les lignes et bloquaient la sortie de la barre de recherche.
      if (el.matches("#list, #sheet, .side-resize")) return false;
      if (el.closest("#deck-hints")) return false;
      return visible(el);
    });
  }

  function mark(el) {
    $$(".deck-focus").forEach((node) => node.classList.remove("deck-focus"));
    if (el) el.classList.add("deck-focus");
  }

  function ensureFocus(forceFirst = false) {
    if (!state.active) return null;
    if (state.osk) {
      const keys = $$("[data-osk-key]", state.osk.root).filter(visible);
      if (!keys.length) return null;
      let currentKey = document.activeElement;
      if (forceFirst || !keys.includes(currentKey)) {
        currentKey = keys[0];
        currentKey.focus({ preventScroll: true });
        mark(currentKey);
      }
      return currentKey;
    }
    const list = focusables();
    if (!list.length) return null;
    let current = document.activeElement;
    if (!forceFirst && list.includes(current)) return current;
    current = list[0];
    current.focus({ preventScroll: true });
    current.scrollIntoView({ block: "nearest", inline: "nearest" });
    mark(current);
    return current;
  }

  function focusElement(el) {
    el.focus({ preventScroll: true });
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
    mark(el);
  }

  // ---------- clavier à l'écran ----------
  function oskApply() {
    const osk = state.osk;
    if (!osk) return;
    osk.input.value = osk.value;
    const display = $(".osk-value", osk.root);
    if (display) display.textContent = osk.value || "…";
    osk.input.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function closeOsk(restore = true) {
    const osk = state.osk;
    if (!osk) return;
    state.osk = null;
    osk.root.remove();
    if (restore && osk.input.isConnected) {
      osk.input.focus({ preventScroll: true });
      mark(osk.input);
    }
    refocus();
  }

  function openOsk(input) {
    if (state.osk) return;
    const value = String(input.value ?? "");
    const root = document.createElement("div");
    root.id = "osk";
    root.className = "osk";
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-label", L("Clavier à l'écran", "On-screen keyboard"));
    const keys = (list, cls = "") =>
      list
        .split("")
        .map((ch) => `<button type="button" class="osk-key ${cls}" data-osk-key="${ch}">${ch}</button>`)
        .join("");
    root.innerHTML = `<div class="osk-head"><b>${esc(L("Clavier à l'écran", "On-screen keyboard"))}</b><span class="osk-value">${esc(value || "…")}</span></div>
      <div class="osk-row">${keys(OSK_ROWS[0])}</div>
      <div class="osk-row">${keys(OSK_ROWS[1])}</div>
      <div class="osk-row">${keys(OSK_ROWS[2])}</div>
      <div class="osk-row">${keys(OSK_ROWS[3])}<button type="button" class="osk-key wide" data-osk-key="back">⌫ ${esc(L("Effacer", "Delete"))}</button></div>
      <div class="osk-row"><button type="button" class="osk-key wide" data-osk-key="space">${esc(L("Espace", "Space"))}</button><button type="button" class="osk-key" data-osk-key="clear">${esc(L("Vider", "Clear"))}</button><button type="button" class="osk-key ok" data-osk-key="done">${esc(L("OK", "OK"))}</button></div>`;
    document.body.append(root);
    state.osk = { root, input, value };
    root.addEventListener("click", (event) => {
      const button = event.target.closest("[data-osk-key]");
      if (button) applyOskKey(button.dataset.oskKey);
    });
    const first = $("[data-osk-key]", root);
    if (first) focusElement(first);
  }

  function applyOskKey(key) {
    const osk = state.osk;
    if (!osk) return;
    if (key === "done") return closeOsk();
    if (key === "back") osk.value = osk.value.slice(0, -1);
    else if (key === "space") osk.value += " ";
    else if (key === "clear") osk.value = "";
    else if (key.length === 1) osk.value += key;
    oskApply();
    const active = document.activeElement;
    if (active && state.osk?.root.contains(active)) mark(active);
  }

  function move(direction) {
    if (state.osk) {
      const list = $$("[data-osk-key]", state.osk.root).filter(visible);
      const current = document.activeElement;
      if (!list.length) return;
      if (!list.includes(current)) return ensureFocus(true);
      const base = current.getBoundingClientRect();
      const bx = base.left + base.width / 2, by = base.top + base.height / 2;
      let best = null, bestScore = Infinity;
      for (const el of list) {
        if (el === current) continue;
        const rect = el.getBoundingClientRect();
        const dx = rect.left + rect.width / 2 - bx, dy = rect.top + rect.height / 2 - by;
        const primary = direction === "up" ? -dy : direction === "down" ? dy : direction === "left" ? -dx : dx;
        if (primary < 8) continue;
        const secondary = direction === "up" || direction === "down" ? Math.abs(dx) : Math.abs(dy);
        const score = primary + secondary * 1.45;
        if (score < bestScore) { bestScore = score; best = el; }
      }
      if (best) focusElement(best);
      return;
    }
    const list = focusables();
    if (!list.length) return;
    let current = document.activeElement;
    if (!list.includes(current)) {
      ensureFocus(true);
      return;
    }
    // Curseur (volume des bandes-annonces…) : gauche/droite modifie la valeur.
    if (current.matches?.('input[type="range"]') && (direction === "left" || direction === "right")) {
      const min = Number(current.min || 0), max = Number(current.max || 100);
      const step = Number(current.step) > 0 ? Number(current.step) : (max - min) / 20;
      const delta = direction === "right" ? step : -step;
      current.value = String(Math.min(max, Math.max(min, Number(current.value) + delta)));
      current.dispatchEvent(new Event("input", { bubbles: true }));
      current.dispatchEvent(new Event("change", { bubbles: true }));
      return;
    }
    const base = current.getBoundingClientRect();
    const bx = base.left + base.width / 2;
    const by = base.top + base.height / 2;
    let best = null;
    let bestScore = Infinity;
    for (const el of list) {
      if (el === current) continue;
      const rect = el.getBoundingClientRect();
      const x = rect.left + rect.width / 2;
      const y = rect.top + rect.height / 2;
      const dx = x - bx;
      const dy = y - by;
      const primary =
        direction === "up" ? -dy : direction === "down" ? dy : direction === "left" ? -dx : dx;
      if (primary < 8) continue;
      const secondary =
        direction === "up" || direction === "down" ? Math.abs(dx) : Math.abs(dy);
      const overlap =
        direction === "up" || direction === "down"
          ? Math.max(0, Math.min(base.right, rect.right) - Math.max(base.left, rect.left))
          : Math.max(0, Math.min(base.bottom, rect.bottom) - Math.max(base.top, rect.top));
      const score = primary + secondary * 1.45 - overlap * 0.28;
      if (score < bestScore) {
        bestScore = score;
        best = el;
      }
    }
    if (best) {
      focusElement(best);
      return;
    }
    // Liste virtualisée : la ligne suivante n'existe pas encore dans le DOM.
    // On fait défiler, on rend la fenêtre voisine puis on reprend le focus.
    if (window.QuarkList?.step(direction)) mark(document.activeElement);
  }

  function activate(el) {
    if (!el) return;
    if (el.matches?.('input[type="checkbox"], input[type="radio"]')) {
      el.click();
      refocus();
      return;
    }
    if (el.matches?.('input:not([type]), input[type="text"], input[type="search"], input[type="password"], input[type="number"], textarea')) {
      openOsk(el);
      return;
    }
    if (el.matches?.("select")) {
      el.focus();
      el.click();
      return;
    }
    if (el.matches?.("input")) {
      el.focus();
      return;
    }
    el.click();
    setTimeout(() => refocus(), 0);
  }

  function back() {
    if (state.osk) {
      closeOsk();
      return;
    }
    if (modalOpen()) {
      // Les réglages de jeu demandent confirmation avant de fermer.
      if (typeof QuarkGameSettings !== "undefined" && typeof QuarkGameSettings.requestClose === "function" && $("#modal .gs-shell")) {
        QuarkGameSettings.requestClose();
        refocus();
        return;
      }
      closeModal();
      refocus();
      return;
    }
    if (state.console) {
      if (app.view === "bigpicture") return;
      app.view = "bigpicture";
      app.open = false;
      renderAll();
      refocus();
      return;
    }
    if (app.view === "library" && app.open) {
      app.open = false;
      renderSheet();
      refocus();
      return;
    }
    if (app.view !== "library") {
      app.view = "library";
      app.open = false;
      renderAll();
      refocus();
    }
  }

  function menu() {
    const items = [
      ["bigpicture", L("Accueil console", "Console home"), "home"],
      ["home", t("x.home"), "home"],
      ["library", t("nav.library"), "grid"],
      ["mygames", t("pv.mygames"), "download"],
      ["transfers", t("pv.transfers"), "download"],
      ["updates", t("pv.checkUpdates"), "refresh"],
      ["settings", t("settings.title"), "gear"],
      ["exit", t("deck.exit"), "back"],
      ["quit", t("deck.quit"), "x"],
    ];
    modal(`<h2>${esc(t("deck.menu"))}</h2>${state.status.gamepad_name ? `<p class="hint">${ic("gamepad")}${esc(state.status.gamepad_name)}</p>` : ""}<div class="deck-menu">${items
      .map(
        ([action, label, icon]) =>
          `<button class="btn sec" data-deck-menu="${action}">${ic(icon)}<span>${esc(label)}</span></button>`,
      )
      .join("")}</div>`);
    $$("#modal [data-deck-menu]").forEach((button) => {
      button.onclick = () => {
        const action = button.dataset.deckMenu;
        closeModal();
        if (action === "exit") return disable();
        if (action === "quit") return invoke("quit_request");
        if (action === "transfers") { transfersModal(); return; }
        if (action === "updates") { updatesModal(); return; }
        if (action === "settings") app.stab = "appearance";
        if (action === "bigpicture") { app.view = "bigpicture"; app.open = false; renderAll(); refocus(); return; }
        app.view = ["home", "library", "mygames"].includes(action) ? action : "settings";
        app.open = false;
        renderAll();
        refocus();
      };
    });
    refocus();
  }

  function hints() {
    let el = $("#deck-hints");
    if (!el) {
      el = document.createElement("div");
      el.id = "deck-hints";
      el.className = "deck-hints";
      document.body.append(el);
    }
    const g = glyphs();
    const ps = family() === "playstation" ? " ps" : "";
    const key = (value) => `<b class="pad-glyph${ps}">${esc(value)}</b>`;
    el.innerHTML = [
      `<span>${key(g.confirm)}${esc(t("deck.hint.open"))}</span>`,
      `<span>${key(g.back)}${esc(t("deck.hint.back"))}</span>`,
      `<span>${key(g.play)}${esc(t("deck.hint.play"))}</span>`,
      `<span>${key(g.favorite)}${esc(t("deck.hint.favorite"))}</span>`,
      `<span>${key(`${g.prev}/${g.next}`)}${esc(t("deck.hint.tabs"))}</span>`,
      `<span>${key(g.menu)}${esc(t("deck.hint.menu"))}</span>`,
    ].join("");
    el.hidden = !state.active;
  }

  function info(status) {
    if (!status) return;
    state.status = Object.assign({}, state.status, status);
    if (state.active) hints();
  }

  function enable() {
    if (state.active) return;
    state.active = true;
    document.body.classList.add("deck");
    hints();
    invoke("win_set_fullscreen", { active: true }).catch(() => {});
    refocus();
  }

  function disable() {
    if (!state.active) return;
    closeOsk(false);
    state.active = false;
    document.body.classList.remove("deck");
    const el = $("#deck-hints");
    if (el) el.hidden = true;
    mark(null);
    invoke("win_set_fullscreen", { active: state.previousFullscreen }).catch(() => {});
    refocus();
  }

  function toggle() {
    state.active ? disable() : enable();
  }

  function applyMode() {
    if (!state.ready) return;
    state.console = !!app.cfg?.console_mode || !!app.data?.deck;
    if (state.mode === "on" || state.console) enable();
    else if (state.mode === "off") disable();
    else if (state.status.steam_deck || state.status.gamescope || state.status.gamepad) enable();
  }

  function handle(action, pressed) {
    if (!pressed) return;
    if (app.running.size && !state.console) return;
    if (!state.active) {
      if (state.mode === "auto" && !app.running.size) enable();
      return;
    }
    if (app.running.size) return;
    if (dirs.has(action)) return move(action);
    if (action === "confirm") return activate(document.activeElement);
    if (action === "back") return back();
    if (action === "menu") return menu();
    if (action === "play") return acts.play();
    if (action === "favorite") return acts.fav();
    if (action === "tab_prev" || action === "tab_next") {
      if (app.view === "bigpicture") {
        setView(action === "tab_next" ? "library" : "store");
        refocus();
        return;
      }
      const tabs = $$("#top-tabs [data-view]");
      if (!tabs.length) return;
      const current = tabs.findIndex((tab) => tab.dataset.view === app.view);
      const delta = action === "tab_next" ? 1 : -1;
      const next = tabs[(Math.max(0, current) + delta + tabs.length) % tabs.length];
      if (next) {
        setView(next.dataset.view);
        refocus();
      }
    }
  }

  function handleKey(event) {
    if (!state.active) return false;
    if (state.osk) {
      const map = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Enter: "confirm", Escape: "back" };
      const action = map[event.key];
      if (!action) return false;
      event.preventDefault();
      handle(action, true);
      return true;
    }
    if (/INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName || "")) {
      if (event.key === "Escape") {
        document.activeElement.blur();
        refocus();
        return true;
      }
      return false;
    }
    const map = {
      ArrowUp: "up",
      ArrowDown: "down",
      ArrowLeft: "left",
      ArrowRight: "right",
      Enter: "confirm",
      Escape: "back",
      Home: "menu",
    };
    const action = map[event.key];
    if (!action) return false;
    event.preventDefault();
    handle(action, true);
    return true;
  }

  function refocus() {
    if (!state.active) return;
    requestAnimationFrame(() => ensureFocus(false));
  }

  async function init() {
    state.mode = app.cfg.deck_mode || "auto";
    state.previousFullscreen = false;
    try {
      state.status = await invoke("deck_status");
    } catch {
      state.status = { steam_deck: false, gamescope: false, gamepad: false, gamepad_family: "xbox", gamepad_name: null };
    }
    state.status.gamepad_family = state.status.gamepad_family || "xbox";
    state.ready = true;
    applyMode();
    const observer = new MutationObserver(() => refocus());
    observer.observe(document.body, { childList: true, subtree: true });
    document.addEventListener("focusin", () => {
      if (state.active) mark(document.activeElement);
    });
    document.addEventListener("keydown", (event) => {
      if (handleKey(event)) event.stopImmediatePropagation();
    }, true);
    renderTop();
  }

  return {
    init,
    handle,
    handleKey,
    info,
    enable,
    disable,
    toggle,
    applyMode,
    refocus,
    available: () => state.active || state.status.gamepad || state.status.steam_deck || state.status.gamescope,
    active: () => state.active,
    console: () => state.console,
    family,
    gamepadName: () => state.status.gamepad_name || "",
    mode: (value) => {
      state.mode = value;
      applyMode();
    },
  };
})();
