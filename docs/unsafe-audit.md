# Audit du code `unsafe`

Inventaire au 22 décembre 2026 (Quark 3.6.2). Chaque bloc est justifié par une
opération système bornée ; aucun ne déréférence un pointeur fourni par le
réseau ou par un fichier. Périmètre : crate cœur `quark` (`src/`) et application native
`quark-native` (`quark-native/src/`).

## Crate cœur

### `src/process.rs` — `terminate_group`

`libc::kill(-pid, ...)` vise le groupe créé par `Command::process_group(0)`.
Le pid vient de `Child::id`, jamais d'une entrée utilisateur. Les erreurs sont
ignorées : un groupe déjà mort est le résultat attendu. La boucle d'attente est
bornée par `grace`, puis `SIGKILL` termine le groupe.

### `src/session.rs` — arrêt et surveillance

- `group_alive` teste `kill(-pid, 0)`. `EPERM` est traité comme « vivant ».
- `signal_group` n'agit que si `pid > 0`. Le pid vient de `Child::id()` du
  script avant lancement, démarré avec `process_group(0)` ; `-pid` cible donc
  le groupe du script. Seuls `SIGTERM` puis `SIGKILL` sont envoyés, après le
  délai.
- Deux `pre_exec` (lancement du jeu et installateur) appellent seulement
  `libc::signal(SIGPIPE, SIG_IGN)`, une fonction sûre entre `fork` et `exec`.
  Aucun accès à l'allocateur ni à l'état Rust.
- `stop` et `force_kill` envoient `SIGTERM`/`SIGKILL` au groupe choisi par
  `stop_target` : `-game_pid` si le pid du jeu est enregistré et positif, sinon
  `-wrapper_pid`. `force_kill_wrapper` envoie `SIGKILL` au groupe du wrapper
  Ludusavi (`-session.pid`). Dans tous les cas, le pid vient de `Child::id()`.

### `src/providers/runner.rs` — `kill_process_group`

Le processus fournisseur est lancé avec `process_group(0)`. Le pid négatif
désigne donc son groupe. L'appel est suivi de `Child::kill` et `Child::wait`.

### `src/disk.rs` — `statvfs`

Un `libc::statvfs` zéro-initialisé est rempli par `statvfs`. Le chemin est un
`CString` construit sans octet nul. Le code vérifie le retour avant de lire
`f_bavail` et `f_frsize`.

### `src/winetricks.rs` — `kill_group`

Winetricks est lancé avec `process_group(0)` et un délai de dix minutes. À
l'échéance, `kill_group` envoie `SIGKILL` à `-pid` pour arrêter le groupe
entier, y compris les programmes Windows qu'un verbe a lancés. Le pid vient de
`Child::id()` ; il est positif. Les erreurs sont ignorées, puis `Child::kill`
et `Child::wait` récoltent l'enfant. Aucun pid ne vient de l'utilisateur ni du
journal.

### `src/steamlib.rs` — `stop_app` et `kill_app`

Les deux fonctions n'envoient un signal qu'aux pid retournés par `app_pids` :
entrées numériques de `/proc`, pid du processus courant exclu, processus
zombies exclus, et environnement contenant exactement `SteamAppId=<id>` ou
`SteamGameId=<id>` (un id `0` ne retourne rien). Chaque pid est positif et
reçoit `SIGTERM` (`stop_app`) ou `SIGKILL` (`kill_app`) directement, jamais un
groupe. Les erreurs sont ignorées. Seuls les processus du jeu sont visés : ni
le client Steam ni les autres jeux ne portent cet identifiant.

## Application native (`quark-native`)

Tout `unsafe` de l'application native est dans `quark-native/src/main.rs`, dans
la boucle d'événements fenêtrée. Aucun autre module n'utilise `unsafe`.

### `quark-native/src/main.rs` — réveil `eventfd`

- `create_waker` ouvre un descripteur avec `libc::eventfd(0, EFD_NONBLOCK |
  EFD_CLOEXEC)`, vérifie `fd >= 0` et le publie dans une variable atomique. Le
  `Waker` partagé entre les threads de fond écrit une valeur `u64` de 1 via
  `libc::write(fd, &value, 8)` sur ce descripteur non bloquant ; un échec
  (réveil déjà en attente) est sans conséquence. Le descripteur est un entier
  du noyau, jamais un pointeur.
- La boucle principale appelle `libc::poll` sur deux `pollfd` construits sur la
  pile : la connexion X11 et le `eventfd`, avec un délai borné. Le résultat est
  vérifié ; `EINTR` relance l'itération. Les champs `revents` sont lus après
  l'appel.
- Quand `POLLIN` est présent sur le `eventfd`, `libc::read` lit 8 octets dans un
  tampon `[u8; 8]` de la pile pour vider le compteur, puis la boucle redessine.
- Le descripteur n'est pas fermé explicitement : il reste valide jusqu'à la fin
  du processus, car des threads de fond peuvent encore le signaler pendant la
  sortie.

## Règle

Tout nouveau bloc `unsafe` doit être ajouté ici avec son invariant, et rester
couvert par un test quand l'invariant est testable. `cargo geiger` n'est pas
utilisé : l'inventaire ci-dessus tient lieu de revue et reste petit.
