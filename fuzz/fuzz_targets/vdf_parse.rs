#![no_main]

use libfuzzer_sys::fuzz_target;

// Parseurs VDF/ACF : temps de jeu Steam, chemins de bibliothèques et
// manifestes d'installation. Les limites de taille, de profondeur et de
// nombre de jetons sont dans `src/steamlib.rs`.
fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = quark::steamlib::parse_playtimes(&text);
    let _ = quark::steamlib::vdf_paths(&text);
    let _ = quark::steamlib::manifest(&text);
});
