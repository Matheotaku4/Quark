# Audit du code `unsafe`

Inventaire au 10 décembre 2026 (Quark 2.5.0). Chaque bloc est justifié par une
opération système bornée ; aucun ne déréférence un pointeur fourni par le
réseau ou par un fichier.

## `src/process.rs` — `terminate_group`

`libc::kill(-pid, ...)` vise le groupe créé par `Command::process_group(0)`.
Le pid vient de `Child::id`, jamais d'une entrée utilisateur. Les erreurs sont
ignorées : un groupe déjà mort est le résultat attendu. La boucle d'attente est
bornée par `grace`, puis `SIGKILL` termine le groupe.

## `src/session.rs` — arrêt et surveillance

- `group_alive` teste `kill(-pid, 0)`. `EPERM` est traité comme « vivant ».
- `pre_exec` appelle seulement `libc::signal(SIGPIPE, SIG_IGN)`, une fonction
  sûre entre `fork` et `exec`. Aucun accès à l'allocateur ni à l'état Rust.
- `stop` et `force_kill` envoient `SIGTERM`/`SIGKILL` au groupe du jeu ou au
  wrapper. `stop_target` choisit un pid déjà enregistré et positif.

## `src/providers/runner.rs` — `kill_process_group`

Le processus fournisseur est lancé avec `process_group(0)`. Le pid négatif
désigne donc son groupe. L'appel est suivi de `Child::kill` et `Child::wait`.

## `src/disk.rs` — `statvfs`

Un `libc::statvfs` zéro-initialisé est rempli par `statvfs`. Le chemin est un
`CString` construit sans octet nul. Le code vérifie le retour avant de lire
`f_bavail` et `f_frsize`.

## `src/providers/legendary.rs` — tests

`std::env::set_var` et `remove_var` sont `unsafe` en Rust 2024. Ils ne servent
que dans un test qui restaure la valeur précédente. La variable
`LEGENDARY_CONFIG_PATH` n'est lue que par les fonctions de métadonnées.

## Règle

Tout nouveau bloc `unsafe` doit être ajouté ici avec son invariant, et rester
couvert par un test quand l'invariant est testable. `cargo geiger` n'est pas
utilisé : l'inventaire ci-dessus tient lieu de revue et reste petit.
