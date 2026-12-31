#![no_main]

use libfuzzer_sys::fuzz_target;

// Parseurs JSON d'entrées non fiables : manifestes d'extension, catalogue et
// releases RecompLauncher, sauvegardes Ludusavi et identifiant SteamGridDB.
fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = quark::extensions::parse_manifest(data);
    let _ = quark::recomp::parse_catalog(&text);
    let _ = quark::recomp::parse_release_assets(&text, "owner/repo");
    let _ = quark::ludusavi::parse_backups(data);
    let _ = quark::artwork::parse_sgdb_game_id(&text);
});
