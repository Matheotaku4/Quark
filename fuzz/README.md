# Fuzzing de Quark

Les cibles couvrent les parseurs d'entrées non fiables : images (artwork), tar,
ELF de mise à jour et chemins de zip.

```bash
cargo install cargo-fuzz
cargo +nightly fuzz run artwork_image_size -- -max_total_time=60
cargo +nightly fuzz run archive_extract_member -- -max_total_time=60
cargo +nightly fuzz run update_verify_elf -- -max_total_time=60
cargo +nightly fuzz run unpack_safe_relative -- -max_total_time=60
```

Une entrée qui provoque un panic est écrite dans `fuzz/artifacts/<cible>/`.
Ajoute-la dans `fuzz/corpus/<cible>/` comme test de non-régression.
