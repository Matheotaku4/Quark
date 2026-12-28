# Audit du code `unsafe`

Inventaire au 24 décembre 2026 (Quark 3.7.4). Chaque bloc est justifié par une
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

L'`unsafe` de l'application native est limité à trois modules :
`quark-native/src/main.rs` (boucle d'événements),
`quark-native/src/wayland.rs` (FFI XKB et tampons partagés Wayland) et
`quark-native/src/gfx.rs` (accélération AVX2 du rendu logiciel). Aucun autre
module n'utilise `unsafe` ; `keys.rs`, `shots.rs`, `window.rs` et
`native_dialog.rs` n'en contiennent pas.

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

### `quark-native/src/wayland.rs` — FFI `libxkbcommon` chargée à l'exécution

`libxkbcommon.so.0` (ou `.so`) est ouverte par `libc::dlopen(RTLD_NOW |
RTLD_LOCAL)` une seule fois dans un `OnceLock`. Le descripteur de la
bibliothèque n'est jamais fermé : elle reste chargée jusqu'à la fin du
processus. Chaque symbole est résolu par `libc::dlsym`, vérifié non nul, puis
converti en pointeur de fonction `unsafe extern "C"` par `transmute_copy`. Les
signatures recopiées sont celles de l'API C publique de `libxkbcommon` ; tous
les appels ne passent que des pointeurs rendus par la bibliothèque elle-même,
un `CString` construit localement (texte du keymap tronqué au premier octet nul
et validé par `CString::new`) et des entiers. `unsafe impl Send/Sync for XkbApi`
est justifié par le fait que la table ne contient que des pointeurs de fonction
immuables ; les objets XKB (`context`, `keymap`, `state`) ne sont utilisés que
par le fil d'interface et libérés exactement une fois dans `Drop` via
`xkb_state_unref`, `xkb_keymap_unref` et `xkb_context_unref`, dans l'ordre
inverse de création.

`state_key_get_utf8` écrit dans un tampon `[u8; 64]` de la pile ; la longueur
passée est `buffer.len()` et la valeur rendue est bornée à cette longueur avant
`from_utf8_lossy`. `state_key_get_one_sym` ne renvoie qu'un keysym entier.

### `quark-native/src/wayland.rs` — tampons partagés `wl_shm`

- `new_buffer` crée un descripteur avec `libc::memfd_create(MFD_CLOEXEC)`, vérifie
  `fd >= 0`, puis le confie aussitôt à `File::from_raw_fd` (le descripteur est
  ainsi fermé par `File` à la fin de la fonction, sans double fermeture).
- `libc::ftruncate(fd, len)` fixe la taille `largeur × hauteur × 4` ; le retour
  non nul est une erreur. `libc::mmap(NULL, len, PROT_READ | PROT_WRITE,
  MAP_SHARED, fd, 0)` projette ensuite la mémoire ; `MAP_FAILED` est vérifié
  avant de conserver le pointeur dans `ShmBuffer { ptr, len, width, height }`.
  La projection reste valide après la fermeture du descripteur.
- `present` vérifie que `pixels.len() >= expected == width × height × 4` et que
  le tampon vient d'être créé avec exactement ces dimensions (les tampons hors
  taille et non occupés sont libérés, quatre tampons au plus) avant
  `ptr::copy_nonoverlapping(pixels.as_ptr(), buffer.ptr, expected)`. Les deux
  zones ne se recouvrent pas : la source est le tampon BGRX du rendu logiciel,
  la destination la projection `mmap` du `memfd`. Aucune taille supérieure à
  `i32::MAX` n'est atteignable pour une fenêtre XDG.
- `Drop for ShmBuffer` détruit le `wl_buffer` puis appelle `libc::munmap` avec le
  même pointeur et la même longueur, seulement si le pointeur n'est pas nul. Un
  tampon n'est réutilisé qu'après `wl_buffer.release`.

### `quark-native/src/gfx.rs` — accélération AVX2 du rendu

Cinq fonctions AVX2 (`fill_span_opaque_avx2`, `fill_span_alpha_avx2`,
`blend_gradient_span_avx2`, `blend_row_opaque_avx2` et
`blend_row_translucent_avx2`) portent `#[target_feature(enable = "avx2")]` et
ne sont appelées qu'après `simd_avx2()`, qui met en cache le résultat de
`is_x86_feature_detected!("avx2")`. Les blocs `unsafe` correspondants sont donc
toujours exécutés sur un processeur qui possède AVX2.

- Chaque fonction reçoit des tranches Rust (`&mut [u8]`, `&[u8]`, `&[u32]`) et
  n'obtient de pointeur que par `as_ptr()`/`as_mut_ptr()`. Les chargements et
  magasins utilisent `_mm256_loadu_si256`/`_mm256_storeu_si256` (alignement non
  requis) et ne dépassent jamais les tranches : la boucle vérifie la place
  restante avant chaque bloc de 32 octets.
- `fill_span_opaque_avx2` n'écrit que des blocs complets dans `bytes` ;
  `fill_span_alpha_avx2` renvoie le nombre d'octets traités et l'appelant termine
  le reliquat avec `fill_span_alpha_swar`.
- `blend_gradient_span_avx2` lit huit couleurs empaquetées (`packed`) et écrit
  huit pixels (`data`) seulement si `si + 8 <= packed.len()` et
  `dp + 32 <= data.len()` ; elle renvoie la première colonne non traitée et
  l'appelant finit la rangée en scalaire.
- `blend_row_opaque_avx2` et `blend_row_translucent_avx2` lisent 32 octets dans
  `src` (indice `source`) et écrivent 32 octets dans `data` (ligne `row`,
  colonne `x`) après vérification des bornes ; elles s'arrêtent au premier pixel
  non opaque ou en fin de rangée et renvoient la colonne atteinte. Le reliquat
  est traité par `blend_row_slice_scalar`. La source d'une couche est une
  tranche distincte du canevas : les zones ne se recouvrent pas.
- Les distances, arrondis et canaux prémultipliés suivent les mêmes formules
  que le chemin scalaire (`div255_round`), et le test
  `les_melanges_avx2_correspondent_au_scalaire` compare les sorties AVX2 aux
  sorties scalaires de référence sur des pixels opaques et translucides variés.

## Règle

Tout nouveau bloc `unsafe` doit être ajouté ici avec son invariant, et rester
couvert par un test quand l'invariant est testable. `cargo geiger` n'est pas
utilisé : l'inventaire ci-dessus tient lieu de revue et reste petit.
