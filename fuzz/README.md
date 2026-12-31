# Fuzzing de Quark

Les cibles couvrent les parseurs d'entrées non fiables : images (artwork), tar,
ELF de mise à jour, chemins de zip, VDF/ACF Steam, manifestes JSON, succès
locaux et journaux Crash Doctor.

```bash
cargo install cargo-fuzz
for target in artwork_image_size archive_extract_member update_verify_elf \
  unpack_safe_relative vdf_parse json_manifests achievements_local crash_analyze; do
  cargo +nightly fuzz run "$target" -- -max_total_time=60
done
```

- `fuzz/corpus/<cible>/` : graines versionnées, rejouées à chaque exécution ;
  ajoute une entrée à ce dossier pour chaque nouveau format ou cas limite.
- `fuzz/artifacts/<cible>/` : entrées qui provoquent un panic ou un dépassement
  de délai. Le workflow `fuzz.yml` conserve ce dossier comme artefact
  téléchargeable quand un fuzzer échoue ; copie la graine dans
  `fuzz/corpus/<cible>/` comme test de non-régression.

Le workflow tourne chaque nuit, sur chaque tag `v*` et à la demande
(`workflow_dispatch`). Les cibles sont listées dans la matrice de
`.github/workflows/fuzz.yml`.
