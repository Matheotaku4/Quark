// Cache UI borné : limite d'entrées, expiration et éviction des entrées les
// plus anciennes. Les données restent invalidées par `clearCaches()` quand la
// fenêtre passe en arrière-plan, et par les actions de rafraîchissement.
(function (global) {
  const LIMIT = 32;
  const TTL = 10 * 60 * 1000;
  function create(getStore, now = () => Date.now(), limit = LIMIT, ttl = TTL) {
    const hasOwn = (object, key) => Object.prototype.hasOwnProperty.call(object, key);
    const bucket = (name) => (getStore()[name] ||= {});
    function put(name, key, value, entryTtl = ttl) {
      const entries = bucket(name);
      delete entries[key];
      entries[key] = { value, at: now(), ttl: entryTtl };
      const keys = Object.keys(entries);
      for (const old of keys.slice(0, Math.max(0, keys.length - limit))) delete entries[old];
      return value;
    }
    function get(name, key) {
      const store = getStore();
      if (!hasOwn(store, name)) return undefined;
      const entries = store[name];
      if (!entries || !hasOwn(entries, key)) return undefined;
      const entry = entries[key];
      if (now() - entry.at > entry.ttl) {
        delete entries[key];
        return undefined;
      }
      // Remise en fin d'ordre : l'entrée lue récemment est évincée en dernier.
      delete entries[key];
      entries[key] = entry;
      return entry.value;
    }
    function has(name, key) {
      return get(name, key) !== undefined;
    }
    function remove(name, key) {
      const store = getStore();
      if (hasOwn(store, name) && store[name]) delete store[name][key];
    }
    return { get, put, has, remove, limit, ttl };
  }
  global.QuarkCache = { create, LIMIT, TTL };
})(typeof globalThis !== "undefined" ? globalThis : this);
