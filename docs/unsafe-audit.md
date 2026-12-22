# Audit du code `unsafe`

Inventaire au 22 décembre 2026 (Quark 3.6.2). Chaque bloc est justifié par une
opération système bornée ; aucun ne déréférence un pointeur fourni par le
réseau ou par un fichier. Périmètre : crate cœur `quark` (`src/`) et crate
Tauri (`quark-tauri/src/`).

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

## Crate Tauri

### `quark-tauri/src/window.rs` — `release_free_memory` et `configure_wayland_rendering`

- `release_free_memory`, sous `#[cfg(target_os = "linux")]`, appelle
  `libc::malloc_trim(0)` après la destruction de la WebView. L'appel ne prend
  aucun pointeur et rend seulement les pages libres de l'allocateur au
  système.
- `configure_wayland_rendering`, sous `#[cfg(target_os = "linux")]`, écrit
  `WEBKIT_DISABLE_DMABUF_RENDERER` et
  `WEBKIT_DISABLE_COMPOSITING_MODE` avec `std::env::set_var`, uniquement si la
  variable est absente. L'appel a lieu au démarrage, avant GTK, WebKitGTK et
  Tauri. Le thread d'écoute de l'instance unique (`claim_single_instance`)
  peut déjà tourner, mais il ne lit ni ne modifie ces variables.

### `quark-tauri/src/screenshot.rs` — `capture_x11`

Les appels Xlib passent par `x11_dl`. `XOpenDisplay` est vérifié avant usage,
`XGetImage` aussi. Les dimensions sont contrôlées avant la boucle, qui lit
`XGetPixel` dans les bornes de l'image retournée. `XCloseDisplay` ferme la
connexion sur tous les chemins, y compris les retours d'erreur ;
`XDestroyImage` libère l'image quand elle existe. Aucun pointeur ne vient du
réseau ou d'un fichier.

### `quark-tauri/src/main.rs` — `process_tree_rss_mb`

`libc::sysconf(_SC_PAGESIZE)` ne prend aucun pointeur. La valeur est bornée à
4096 octets au minimum pour calculer la mémoire des processus à partir de
`/proc`.

## Règle

Tout nouveau bloc `unsafe` doit être ajouté ici avec son invariant, et rester
couvert par un test quand l'invariant est testable. `cargo geiger` n'est pas
utilisé : l'inventaire ci-dessus tient lieu de revue et reste petit.
