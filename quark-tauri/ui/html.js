(function (global) {
  "use strict";

  const ESCAPES = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  const esc = (value) => String(value ?? "").replace(/[&<>"']/g, (c) => ESCAPES[c]);
  const RAW = Symbol("raw");

  function raw(value) {
    return { [RAW]: String(value ?? "") };
  }

  function html(strings, ...values) {
    let out = "";
    strings.forEach((part, index) => {
      out += part;
      if (index >= values.length) return;
      const value = values[index];
      if (Array.isArray(value)) out += value.map(render).join("");
      else out += render(value);
    });
    return out;
  }

  function render(value) {
    if (value && typeof value === "object" && RAW in value) return value[RAW];
    return esc(value);
  }

  const NAMED = new Set([
    "transparent", "currentcolor", "black", "white", "red", "orange", "yellow",
    "green", "blue", "purple", "pink", "gray", "grey", "silver", "gold",
    "cyan", "magenta", "lime", "navy", "teal", "maroon", "olive",
  ]);

  function cssColor(value, fallback = "transparent") {
    const text = String(value ?? "").trim().toLowerCase();
    if (NAMED.has(text)) return text;
    if (/^#[0-9a-f]{3,8}$/.test(text)) return text;
    if (/^(rgb|hsl)a?\([0-9.,%\s/]+\)$/.test(text)) return text;
    return fallback;
  }

  /** Découpe une liste en pages, sans jamais sortir de la dernière page. */
  function paginate(total, perPage, page) {
    const count = Math.max(0, Math.floor(Number(total) || 0));
    const size = Math.max(1, Math.floor(Number(perPage) || 1));
    const pages = Math.max(1, Math.ceil(count / size));
    const current = Math.min(pages - 1, Math.max(0, Math.floor(Number(page) || 0)));
    return {
      page: current,
      pages,
      start: current * size,
      end: Math.min(count, (current + 1) * size),
    };
  }

  /**
   * Fenêtre visible d'une liste virtualisée. `offsets` contient la position de
   * chaque entrée suivie de la hauteur totale : offsets[i] est le haut de
   * l'entrée i, offsets[count] la fin de la liste.
   */
  function visibleRange(offsets, scrollTop, viewport, overscan = 3) {
    const count = Math.max(0, (offsets?.length || 0) - 1);
    if (!count) return [0, 0];
    const top = Math.max(0, Number(scrollTop) || 0);
    const height = Math.max(1, Number(viewport) || 1);
    const pad = Math.max(0, Math.floor(Number(overscan) || 0));
    let low = 0;
    let high = count - 1;
    let first = 0;
    while (low <= high) {
      const mid = (low + high) >> 1;
      if (offsets[mid] <= top) {
        first = mid;
        low = mid + 1;
      } else {
        high = mid - 1;
      }
    }
    const start = Math.max(0, first - pad);
    const edge = top + height;
    let last = first;
    while (last < count && offsets[last] < edge) last++;
    return [start, Math.min(count, Math.max(start, last + pad))];
  }

  const api = { esc, html, raw, cssColor, paginate, visibleRange };
  global.QuarkHTML = api;
  if (typeof module !== "undefined") module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : this);
