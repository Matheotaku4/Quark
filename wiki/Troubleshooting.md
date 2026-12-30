# Troubleshooting

> [Home](Home) · [Installation](Installation) ·
> [Proton and Wine](Proton-Wine-and-Launch-Options) · **Troubleshooting**

Before changing a prefix or deleting a file, back up the folder involved. Most
problems are diagnosed with a log, not by resetting the library.

## Check the environment

Quark is a graphical application: it has no `--doctor`, `list` or `launch`
command. Use **Settings → About**:

- **Health check** (`Check health`, then `Rerun check`) checks the configuration,
  folders, managed tools and Proton runtimes. It changes nothing and sends no
  data.
- **System dependencies** lists the tools and libraries detected on this
  computer.
- **Diagnostics** shows the version, session, graphics driver, tools and
  provider status. **Copy** or **Save** exports the report; no secret is
  included.

`quark --version` prints the version and `quark --help` lists the available
flags (`--demo`, `--tray`, `--deck`, `--wayland`, `--x11`, `--render`,
`--bench`).

## A game does not start

1. Open the game page and check **Game settings**.
2. Check that the executable still exists. A moved or uninstalled game leaves an
   entry with a dead path; Quark shows it in red.
3. Check the Proton runtime. **Automatic** chooses an installed runtime; if none
   is detected, open the **Proton manager** (Wine icon in the top bar, or
   **Settings → Stores & tools**) and install a build. Quark lists only the
   builds installed from that manager. BattlEye and EasyAntiCheat runtimes are
   still detected separately in every Steam library and in the Heroic and
   Lutris runtime folders; they do not appear in the Proton runtime list.
4. Enable **PROTON_LOG** in the game's settings (**Compatibility**) and launch
   again.
5. Read the logs in `~/.local/share/quark/logs/<game>/`: `session.log`, and the
   Proton log, which is written to the same folder when `PROTON_LOG` is on.
6. Try another Proton runtime before touching the prefix.

### Common errors

| Message | Likely cause | Action |
| --- | --- | --- |
| `Executable not found` | Path moved or game uninstalled | Fix the executable on the game page. |
| `Runtime ... not found` | Proton runtime deleted | Choose another runtime or reinstall Proton. |
| `umu-run not found` | umu-launcher missing | Install umu or uncheck the option. |
| `gamemoderun is not installed` | GameMode missing | Install GameMode or uncheck the option; the game still starts. |
| `gamescope is not installed` | gamescope missing | Install gamescope or uncheck the option. |
| Anti-cheat runtime not found | BattlEye/EAC runtime missing | Install the matching runtime in Steam, Heroic or Lutris, then reopen the game settings and check the detected path next to the checkbox. |

A missing graphics tool is reported and ignored: Quark continues without it
rather than failing. A missing Proton runtime, however, prevents the launch.

### "gogdl a terminé sans dossier d'installation complet."

GOG can publish an install folder with several levels, such as
`Publisher/Game`. Quark resolves the full path. Before a new install, Quark now
clears the old gogdl manifest that could make gogdl exit in 0 without
downloading anything. A completed install also stays valid when an old
`.gogdl-resume` marker is left in the folder.

If the message still appears, read `~/.local/share/quark/gog-install.log`: it
lists the published folder, the expected path, the first subfolders and the end
of the gogdl output. Tokens and passwords are masked. Check that the game folder
exists and that the disk is not full, then install again.

## Black screen, crash or return to desktop

- Open **Crash Doctor** from **Settings → Crash**, the **Crash Doctor** button
  in the game's **Log** tab, or the modal that opens by itself after an
  abnormal exit. It reads the saved session log offline and names the likely
  cause (missing DLL or runtime, graphics error, anti-cheat, prefix, path)
  with the log excerpt, then offers confirmed fixes you can undo.
- Enable `PROTON_LOG=1` and read the last lines of the log.
- Try another Proton runtime.
- Try `PROTON_USE_WINED3D=1` only as a compatibility test: if the game starts,
  the problem is probably DXVK/VKD3D or the driver.
- Update the graphics driver.
- Check whether the game needs an extra Windows DLL or component. Install it
  from the **Winetricks** section of the Proton manager, after backing up the
  prefix; Quark never runs verbs silently.
- Do not delete the prefix immediately: move it first so you can roll back.

## Controller, sound, mouse

- **Controller**: check udev/Steam Input, try without gamescope, read the log. A
  game that uses Steam Input may require launching through Steam.
- **Sound**: try `PULSE_LATENCY_MSEC=60`, check the system's default device, then
  test without a wrapper.
- **Captured mouse**: try the game's windowed mode, `-windowed` in the arguments,
  or disable gamescope.
- **Wrong GPU**: uncheck PRIME on a single-GPU desktop, or check `DRI_PRIME` on
  an AMD laptop.

## The interface does not open

- Check that `DISPLAY` or `WAYLAND_DISPLAY` is set.
- Force a backend: `quark --x11` or `quark --wayland` (or
  `QUARK_BACKEND=x11|wayland`). Without a forced choice, Quark tries Wayland
  and falls back to X11 (XWayland) when it is available.
- Quark draws its interface itself in software: the window needs no OpenGL,
  WebKitGTK or GPU. A graphics driver is only needed by the games.
- Read the terminal output: the reason a window cannot be created is printed
  there.
- If Quark opens but something is wrong, **Settings → About → Health check**
  and **Diagnostics** give a report to attach to a bug report.

## Language problem

- The interface language is changed in **Settings → General → Interface
  language**.
- The Steam page language is a separate setting in **Stores & tools**.
- Game names, tags and personal genres are not translated.
- If a text stays in the source language after switching, it is probably user
  data or a newly added string without a catalogue entry. Note the page and exact
  text to report it.

## Settings

Settings fill the window and scroll. If the **Close** button is not visible,
`Escape` closes the page. If content looks cut off, resize the window: the
layout is responsive but some blocks need a minimum width.

## Media and trailers

- **No trailer, or a notice instead of the video**: Quark plays trailers in-app
  with GStreamer, loaded at runtime. Install GStreamer 1.0 with `app`,
  `playback`, the HLS demuxer and an H.264 decoder (`gstreamer1.0-plugins-base`,
  `-good` and `-libav` on Debian/Ubuntu), then restart Quark. Without GStreamer
  the Media tab stays usable and links to the Steam/RAWG page.
- **Fullscreen trailer**: use the cinema button in the player; playback stays
  inside the Quark window.
- **No volume slider**: the slider appears once the embedded player starts and
  remembers its position between videos and launches.

## Epic, gogdl and accounts

- **Epic is not connected**: use **Connect Epic** in **Stores & tools**. The
  built-in `epicdl` client needs no separate installation and no Python.
- **Epic login refused**: the authorization code is time-limited; start the
  connection again. Quark exchanges it directly with Epic.
- **GOG session expired**: reconnect GOG; the token is in a separate file with
  private permissions.
- **A store game does not appear**: run a synchronization and check that the
  account is connected and the game is owned.
- **GOG installation fails with "Not enough disk space" while the game is
  already installed**: Quark now recognizes the existing `goggame-<id>.info`
  before starting gogdl and adopts the folder instead of downloading it again.
  The folder must be complete: the primary executable and every `game`-category
  executable declared in the manifest's `playTasks` have to exist, and a
  gogdl/Galaxy resume marker blocks adoption. Optional manuals, configuration
  tools and URLTask entries do not block it.
  Retry **Install** once; if the game is in another folder, point the
  installation folder at it first. If a synchronization returns the game to
  **Not installed**, the declared executable is missing: let gogdl repair the
  installation instead of forcing it installed.
- **No Epic overlay in game**: the overlay is a separate download. Install it
  from **Settings → Stores & tools → Install the Epic overlay (EOS)**. Before
  each Epic launch, Quark enables it in the game prefix; an overlay installed
  inside the prefix (Epic Games Launcher, EOS artifacts or `OverlayPath`) is
  recognized too. A missing `user.reg` is created first, so the overlay can be
  active on the first launch. `Shift+F3` opens it in game.
- **An Epic game installed by Quark 2.x is not launched**: Quark adopts the
  existing folder in the `epicdl` registry on the first sync or launch. A
  verify or repair needs the manifest that only a new download writes.

## Cloud saves

- **Before launch**: Quark downloads the cloud copy only, with a 45-second
  limit. A failure shows a notice and the game still starts.
- **Epic**: Quark previews the cloud manifest with `epicdl` and compares it with
  the local saves before launch. If both sides changed, or a file was deleted or
  is missing, both versions are kept and Quark asks how to resolve the conflict.
  A custom folder may be required.
- **GOG**: gogdl requires an explicit save folder. Use **Saves → Detect** on
  the game page to list the folders of the prefix, or **Choose…** for another
  folder. A conflict shows an error and keeps the previous timestamp.
- **Steam**: Steam Cloud remains managed by Steam; Quark does not synchronize it.
- **Conflict**: back up the local folder before letting the cloud overwrite
  anything. Quark never invents a missing save.

## Ludusavi saves

- **No central folder**: choose one in **Settings → Saves**. An empty value
  disables Ludusavi backups on purpose.
- **Ludusavi missing**: install it from **Stores & tools**; Quark cannot wrap a
  launch without the binary.
- **Wrapper failed**: Quark tries a direct backup at the end of the session and
  shows a notice if that fails too. Check the game's log.
- **Wrong save restored**: each game has its own Ludusavi entry; check the
  active installation.
- **Invalid configuration**: Quark regenerates its own Ludusavi configuration at
  each launch and keeps the previous copy in `config.yaml.bak`. The game still
  starts without Ludusavi if the file cannot be written.

### Sauvegarde de secours impossible

Le message affiche maintenant le statut et les trois premières lignes d'erreur
de Ludusavi : la ligne qui nomme le champ fautif n'est plus perdue. La sortie
complète est écrite dans `~/.local/share/quark/ludusavi.log` ; la sortie de
`ludusavi wrap` reste dans le `session.log` du jeu.

Quand le message contient `The config file is invalid`, Quark a déjà réparé sa
configuration au lancement : il régénère `~/.local/share/quark/ludusavi/config.yaml`
à chaque partie. Quark conserve dans sa configuration Ludusavi les jeux déjà
lancés et retire seulement les entrées invalides. L'ancienne copie est dans
`config.yaml.bak`. Relance le jeu ou la sauvegarde : l'erreur ne doit plus
revenir. Si elle revient, joins `ludusavi.log` et `config.yaml` au rapport de bug.

Un deuxième jeu lancé pendant une partie ne casse plus la sauvegarde du
premier : les deux entrées restent dans la configuration.

Ludusavi doit aussi pouvoir télécharger son manifeste au moins une fois. Quand
le réseau manque, Quark continue sans mise à jour : le jeu se lance et la
sauvegarde n'échoue plus pour cette raison. Sans manifeste en cache, Ludusavi ne
sauvegarde rien pour les jeux connus : reconnecte le réseau et relance une
sauvegarde.

## Update blocked

- **Development binary**: automatic updates are ignored.
- **Read-only folder**: download the archive and replace the binary manually.
- **Game running**: close the game before installing.
- **Invalid checksum or signature**: the archive is refused. Download the
  archive and its `.sha256` and `.minisig` files again from the release, then
  check them (see [Installation](Installation)).
- **Old binary kept**: Quark keeps the previous executable until the next
  successful start.

See [Installation](Installation) for the manual procedure.

## Configuration file

`~/.config/quark/config.json` contains games, installations, settings and
statistics. If it is corrupted:

- Quark copies the file to `config.json.corrompu-<timestamp>`;
- the library switches to read-only so data is not overwritten;
- an empty file is never written in its place.

Do not delete this file to solve a launch problem: the problem is almost always
in the prefix, runtime or game files, not in the library.

## Logs and privacy

Session logs are in `~/.local/share/quark/logs/<game>/`, mode `0600`. They do not
contain full environment values, complete command lines or the achievement
token. Before sharing a log, read it again: a game may write personal paths
there.

## Report a bug

Include:

- the Quark version (visible in **About**);
- the distribution, X11/Wayland session and driver version;
- the Proton runtime and enabled options;
- the last lines of the Proton log;
- reproducible steps.

Do not attach `credentials.json`, `user.json`, `gogdl-auth.json` or an API token.
Those files contain account secrets.

## See also

- [Installation](Installation)
- [Proton, Wine and launch options](Proton-Wine-and-Launch-Options)
- [Stores and saves](Stores-and-Saves)
- [Achievements](Achievements)

---

[Home](Home) · [Installation](Installation) · [Proton](Proton-Wine-and-Launch-Options) · [Stores](Stores-and-Saves)
