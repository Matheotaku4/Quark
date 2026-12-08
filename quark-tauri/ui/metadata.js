(function (global) {
  function state(game, config = {}) {
    if (game.steamAppId) return "hidden";
    if (game.rawgId || game.igdbId) return "refresh";
    if (config.rawg_api_key_set || (config.igdb_client_id && config.igdb_client_secret_set)) return "link";
    return "hidden";
  }
  global.QuarkMetadata = { state };
})(globalThis);
