# Troubleshooting

> [Home](Home) · [Installation](Installation) ·
> [Proton and Wine](Proton-Wine-and-Launch-Options) · **Troubleshooting**

Before changing a prefix or deleting a file, back up the folder involved. Most
problems are diagnosed with a log, not by resetting the library.

## Check the environment

```bash
quark --doctor
```

This command checks the local elements Quark needs: display, tools and paths. It
changes nothing.

For a launch outside the interface:

```bash
quark list
quark launch "Hollow Knight"
quark --doctor
```

## A game does not start

1. Open the game page and check **Game settings**.
2. Check that the executable still exists. A moved or uninstalled game leaves an
   entry with a dead path; Quark shows it in red.
3. Check the Proton runtime. **Automatic** chooses an installed runtime; if none
   is detected, open the Proton manager (wine-glass button) and install a build.
   Quark lists only the builds installed from that manager. BattlEye and
   EasyAntiCheat runtimes are still detected separately.
4. Enable **PROTON_LOG** and launch again.
5. Read the log in `~/.local/share/quark/logs/<game>/`.
6. Try another Proton runtime before touching the prefix.

### Common errors

| Message | Likely cause | Action |
| --- | --- | --- |
| `Executable not found` | Path moved or game uninstalled | Fix the executable on the game page. |
| `Runtime ... not found` | Proton runtime deleted | Choose another runtime or reinstall Proton. |
| `umu-run not found` | umu-launcher missing | Install umu or uncheck the option. |
| `gamemoderun is not installed` | GameMode missing | Install GameMode or uncheck the option; the game still starts. |
| `gamescope is not installed` | gamescope missing | Install gamescope or uncheck the option. |
| Anti-cheat runtime not found | BattlEye/EAC runtime missing | Install the matching Steam runtime, then detect again. |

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

- Enable `PROTON_LOG=1` and read the last lines of the log.
- Try another Proton runtime.
- Try `PROTON_USE_WINED3D=1` only as a compatibility test: if the game starts,
  the problem is probably DXVK/VKD3D or the driver.
- Update the graphics driver.
- Check whether the game needs an extra Windows DLL or component. Quark does not
  run `winetricks` automatically.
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
- Try X11/XWayland if the Wayland compositor refuses to create the window.
- Check OpenGL and the drivers.
- Run `quark --doctor`.
- Read the terminal output: a font or graphics-context loading error appears
  there.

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

- **Fullscreen trailer is black**: use the cinema button in the player. Quark
  now keeps playback inside its own window instead of relying on WebKitGTK
  native fullscreen.
- **The trailer stutters or only advances when the mouse moves**: current builds
  schedule their own repaints instead of waiting for an input event. Update
  Quark if the problem persists on an older build.
- **No volume slider under the trailer**: the slider appears once the embedded
  player starts. It controls the player directly and remembers its position
  between videos and launches; if it is missing, update Quark.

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
- **Epic**: `epicdl` compares local and cloud, the most recent wins. A custom
  folder may be required. Quark passes the game's Wine prefix and asks before a
  real conflict replaces a save.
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
- **Invalid checksum**: the archive is refused. Download the archive and
  `.sha256` again from the release.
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
