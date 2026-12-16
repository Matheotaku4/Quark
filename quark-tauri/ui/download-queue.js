"use strict";
// File de téléchargements persistante : une installation à la fois, pause,
// reprise, priorités et reprise après redémarrage. La file vit dans le
// localStorage de la WebView ; les outils de boutique reprennent leurs fichiers
// partiels au prochain lancement.

const QuarkQueue = (() => {
  const KEY = "quark.downloads.queue.v1";
  let entries = load();
  let running = null;
  let runner = null;
  let onChange = null;

  function load() {
    try {
      const raw = JSON.parse(localStorage.getItem(KEY) || "[]");
      return Array.isArray(raw) ? raw.filter((entry) => entry && entry.provider && entry.productId) : [];
    } catch {
      return [];
    }
  }

  function save() {
    try {
      localStorage.setItem(KEY, JSON.stringify(entries));
    } catch {}
  }

  function emit() {
    try {
      onChange?.(entries, running);
    } catch {}
  }

  const keyOf = (entry) => `${entry.provider}:${entry.productId}`;
  const find = (key) => entries.find((entry) => keyOf(entry) === key);

  function enqueue(items) {
    const list = Array.isArray(items) ? items : [items];
    for (const item of list) {
      if (!item?.provider || !item?.productId) continue;
      const existing = find(keyOf(item));
      if (existing) {
        existing.title = item.title || existing.title;
        existing.destination = item.destination || existing.destination;
        existing.steamAppId = item.steamAppId ?? existing.steamAppId;
        existing.update = !!item.update;
        existing.repair = !!item.repair;
        if (item.language !== undefined) existing.language = item.language;
        if (Array.isArray(item.dlcs)) existing.dlcs = item.dlcs;
        // Réinstaller ou mettre à jour un jeu déjà terminé doit repartir :
        // sinon l'entrée reste « done » et la file ne relance jamais rien.
        if (!["running", "pausing"].includes(existing.state)) existing.state = "queued";
        existing.error = "";
        continue;
      }
      entries.push({
        provider: item.provider,
        productId: item.productId,
        title: item.title || item.productId,
        destination: item.destination || null,
        steamAppId: item.steamAppId ?? null,
        update: !!item.update,
        repair: !!item.repair,
        language: item.language ?? null,
        // `null` laisse le backend reprendre la langue et les DLC enregistrés
        // (réparation) ; un tableau vide veut dire « aucun DLC ».
        dlcs: Array.isArray(item.dlcs) ? item.dlcs : null,
        priority: Number(item.priority) || 0,
        state: "queued",
        error: "",
        addedAt: Date.now(),
      });
    }
    save();
    emit();
    pump();
  }

  async function pump() {
    if (running || !runner) return;
    const next = entries
      .filter((entry) => entry.state === "queued")
      .sort((a, b) => (b.priority || 0) - (a.priority || 0) || a.addedAt - b.addedAt)[0];
    if (!next) return;
    next.state = "running";
    next.startedAt = Date.now();
    next.error = "";
    running = next;
    save();
    emit();
    try {
      await runner({ ...next });
      if (!entries.includes(next)) return;
      next.state = "done";
    } catch (error) {
      if (!entries.includes(next)) return;
      next.state = next.state === "pausing" ? "paused" : "failed";
      next.error = next.state === "paused" ? "" : String(error || "");
    } finally {
      running = null;
      save();
      emit();
      setTimeout(pump, 350);
    }
  }

  function pause(key) {
    const entry = find(key);
    if (!entry) return;
    if (running && keyOf(running) === key) {
      entry.state = "pausing";
      save();
      emit();
      invoke("provider_cancel", { provider: entry.provider, productId: entry.productId }).catch(() => {});
      return;
    }
    if (entry.state === "queued" || entry.state === "failed") {
      entry.state = "paused";
      save();
      emit();
    }
  }

  function resume(key) {
    const entry = find(key);
    if (!entry) return;
    entry.state = "queued";
    entry.error = "";
    save();
    emit();
    pump();
  }

  function cancel(key) {
    const entry = find(key);
    if (!entry) return;
    if (running && keyOf(running) === key) {
      invoke("provider_cancel", { provider: entry.provider, productId: entry.productId }).catch(() => {});
    }
    entries = entries.filter((item) => keyOf(item) !== key);
    save();
    emit();
  }

  function bump(key, delta) {
    const entry = find(key);
    if (!entry) return;
    entry.priority = Math.max(-10, Math.min(10, (Number(entry.priority) || 0) + delta));
    save();
    emit();
    if (!running) pump();
  }

  function clearDone() {
    const next = entries.filter((entry) => entry.state !== "done");
    if (next.length !== entries.length) {
      entries = next;
      save();
    }
    emit();
  }

  /// Ferme uniquement la ligne terminée demandée, sans toucher aux autres.
  function dismiss(key) {
    const entry = find(key);
    if (!entry || entry.state !== "done") return;
    entries = entries.filter((item) => keyOf(item) !== key);
    save();
    emit();
  }

  function resumeAfterRestart() {
    let changed = false;
    for (const entry of entries) {
      if (entry.state === "running" || entry.state === "pausing") {
        entry.state = "queued";
        changed = true;
      }
    }
    if (changed) {
      save();
      emit();
      setTimeout(pump, 1200);
    }
  }

  function setRunner(fn) {
    runner = fn;
    pump();
  }

  function subscribe(fn) {
    onChange = fn;
    emit();
  }

  const state = (key) => find(key)?.state || null;
  const items = () => entries.slice();

  return {
    enqueue,
    pause,
    resume,
    cancel,
    bump,
    clearDone,
    dismiss,
    resumeAfterRestart,
    setRunner,
    subscribe,
    state,
    items,
    running: () => running,
    active: () => entries.some((entry) => entry.state === "queued" || entry.state === "running" || entry.state === "pausing"),
    key: keyOf,
  };
})();
