#![no_main]

use libfuzzer_sys::fuzz_target;
use std::path::Path;

// Fichiers de succès locaux (INI ou JSON) : le dossier d'icônes est
// volontairement absent pour n'exercer que l'analyse du contenu.
fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = quark::achievements_file::parse(&text, Path::new("/nonexistent-quark-fuzz"));
});
