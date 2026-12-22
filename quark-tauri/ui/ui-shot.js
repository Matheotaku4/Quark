"use strict";

// Captures de référence de l'interface (--ui-shot). Ce fichier n'agit que
// lorsque bootstrap_data renvoie uiShot : il fige le temps et le hasard, coupe
// les animations puis ouvre l'écran demandé. La liste des écrans vit dans
// ui-tests/ui-screens.txt.

/// Fige le temps et le hasard pour que deux exécutions donnent le même écran.
function prepareUiShot(data) {
  const nowMs = (Number(data.uiShotNow) || 0) * 1000;
  if (nowMs) {
    const RealDate = Date;
    class FrozenDate extends RealDate {
      constructor(...args) { if (args.length === 0) super(nowMs); else super(...args); }
      static now() { return nowMs; }
    }
    globalThis.Date = FrozenDate;
  }
  let seed = 0x5eed1234;
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let value = seed;
    value = Math.imul(value ^ (value >>> 15), value | 1);
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
  };
  const still = document.createElement("style");
  still.id = "ui-shot-still";
  still.textContent = "*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important;scroll-behavior:auto!important}";
  document.head.append(still);
  // Aucun appel réseau pendant une capture : HowLongToBeat reste vide.
  loadExtras = async () => {
    const box = $("#hltb");
    if (box) box.innerHTML = `<h3 class="blue">HowLongToBeat</h3><div class="dim">—</div>`;
  };
}

const listLayout = () => { app.cfg.view = "list"; applySettings(); };
/// Affiche de remplacement locale pour la boutique : aucune image réseau pendant
/// une capture, donc aucun écart si le CDN Steam change ou répond mal.
function uiShotPoster(item) {
  const hue = (Number(item.appId) * 47) % 360;
  const letter = ((item.name || "?").trim().charAt(0) || "?").toUpperCase();
  // Canvas plutôt qu'un SVG en image : le texte SVG dépend des polices du
  // système et WebKitGTK 2.52 ne le dessine plus dans les images de fond.
  // Le canevas utilise la police Archivo embarquée, identique partout.
  const canvas = document.createElement("canvas");
  canvas.width = 460;
  canvas.height = 215;
  const ctx = canvas.getContext("2d");
  const gradient = ctx.createLinearGradient(0, 0, 460, 215);
  gradient.addColorStop(0, `hsl(${hue} 55% 38%)`);
  gradient.addColorStop(1, `hsl(${(hue + 60) % 360} 60% 22%)`);
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, 460, 215);
  ctx.font = "700 84px Archivo, sans-serif";
  ctx.textAlign = "center";
  ctx.textBaseline = "alphabetic";
  ctx.fillStyle = "rgba(255,255,255,0.35)";
  ctx.fillText(letter, 230, 133);
  return canvas.toDataURL("image/png");
}
const settleOverview = async (demoGame) => {
  if (demoGame) await Promise.allSettled([loadRecommendations(demoGame), loadExtendedMetadata(demoGame)]);
};

/// Scénarios des écrans de référence. Chaque clé existe dans
/// ui-tests/ui-screens.txt et possède sa capture dans ui-tests/reference/ui/.
const UI_SHOT_SCENARIOS = {
  "library": async (demoGame) => {
    listLayout();
    app.view = "library";
    app.open = true;
    app.tab = "overview";
    renderAll();
    await settleOverview(demoGame);
  },
  "library-grid": async () => {
    app.cfg.view = "grid";
    applySettings();
    app.view = "library";
    app.open = false;
    renderAll();
  },
  "game-history": async () => {
    listLayout();
    app.view = "library";
    app.open = true;
    app.tab = "hist";
    renderAll();
  },
  "home": async () => {
    app.pv.data = await invoke("providers_data");
    setView("home");
  },
  "mygames": async () => {
    app.pv.data = await invoke("providers_data");
    setView("mygames");
  },
  "store": async () => {
    // Attend la police embarquée pour que les affiches de démonstration
    // soient identiques sur toutes les machines.
    try { await document.fonts.load("700 84px Archivo"); } catch (_) {}
    const page = await invoke("store_load");
    if (page) {
      const paint = (list) => (list || []).map((item) => ({ ...item, artworkUrl: uiShotPoster(item) }));
      page.sections = (page.sections || []).map((section) => ({ ...section, items: paint(section.items) }));
      page.recommendations = paint(page.recommendations);
    }
    app.store.tab = "steam";
    app.store.page = page;
    app.store.started = true;
    setView("store");
  },
  "settings-appearance": async () => {
    app.stab = "appearance";
    app.settingsQuery = "";
    setView("settings");
  },
  "settings-defaults": async () => {
    app.stab = "defaults";
    app.settingsQuery = "";
    setView("settings");
  },
  "game-settings": async (demoGame) => {
    listLayout();
    app.view = "library";
    app.open = true;
    app.tab = "overview";
    renderAll();
    await settleOverview(demoGame);
    await gameSettingsModal();
  },
  "add-dialog": async (demoGame) => {
    listLayout();
    app.view = "library";
    app.open = true;
    app.tab = "overview";
    renderAll();
    await settleOverview(demoGame);
    addModal();
  },
  "bigpicture": async () => {
    app.view = "bigpicture";
    app.open = false;
    renderAll();
  },
  "empty-library": async () => {
    listLayout();
    app.view = "library";
    app.sel = null;
    app.open = true;
    renderAll();
  },
};

async function runUiShot(screen) {
  try {
    const scenario = UI_SHOT_SCENARIOS[screen];
    if (!scenario) throw new Error(`écran de capture inconnu : ${screen}`);
    const demoGame = app.data.games.find((item) => item.name === "Hollow Knight") || app.data.games[0] || null;
    if (demoGame) {
      app.sel = demoGame.id;
      app.open = true;
      try { localStorage.setItem("quark.sel", demoGame.id); } catch {}
    }
    await scenario(demoGame);
    await document.fonts.ready.catch(() => {});
    await firstPaintImage();
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await new Promise((resolve) => setTimeout(resolve, 350));
    await invoke("ui_shot_ready");
  } catch (error) {
    await invoke("ui_shot_error", { message: String((error && error.stack) || error) }).catch(() => {});
  }
}
