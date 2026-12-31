#![no_main]

use libfuzzer_sys::fuzz_target;

// Analyse de journaux de plantage (Crash Doctor) : texte borné pour garder
// chaque exécution rapide malgré les expressions régulières.
const MAX_INPUT: usize = 128 * 1024;

fuzz_target!(|data: &[u8]| {
    let slice = &data[..data.len().min(MAX_INPUT)];
    let text = String::from_utf8_lossy(slice);
    let prefix_broken = slice.first().is_some_and(|byte| byte & 1 == 1);
    let _ = quark::crash::analyze(&text, prefix_broken);
});
