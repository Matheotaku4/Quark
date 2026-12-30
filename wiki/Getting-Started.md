# Getting started

> [Home](Home) · [Installation](Installation) · **Getting started** ·
> [Library](Library-and-Views) · [Settings](Settings)

![Welcome guide](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/onboarding-en.png)

## The welcome guide

A new configuration opens a welcome panel. It is not blocking: **Later**
closes it immediately. The panel sets the interface language, theme, startup
page and the folder used for store games; **Get started** saves the choices and
marks the guide as done.

To see it again: **Settings → About → Review the guide**.

### Language and startup page

- **Interface language**: French, English, Spanish, German, Portuguese or
  Russian. This is separate from the language requested from Steam APIs, which
  controls store descriptions.
- **Startup page**: Home (default), Library, Store or My games. It is read on the
  next launch, not on every click.
- Both settings remain available in **Settings → General**.

### The release summary

After an update, Quark shows **What's new** once per version. It summarizes the
concrete changes in a few sentences, not a commit log. Once closed, the version
is stored in `last_seen_version`.

## Add a game

The **+** button in the bottom bar of the library, between **Sort** and
**Group by**, opens the add form.

### Local game

1. Choose a name: Quark can infer it from the folder.
2. Select the executable. A `.exe`, `.bat` or `.msi` is treated as a Windows
   game; a Linux binary runs natively.
3. Check the runtime: **Automatic** is right in most cases.
4. Optionally add arguments, a prefix, anti-cheat or graphics options.
5. **Add**. The game page can then receive artwork and tags.

### Scan a folder

**Add → Choose a folder…** walks a directory and proposes detected games. The
scan moves and installs nothing: it creates entries pointing at the executables
it found. Always check the proposed executable before adding, because a folder
can contain a launcher, an installer or a server build.

### Steam store

Steam store discovery and metadata search are available without a Steam
account. **Settings → Stores & tools → Steam** also imports the games that are
installed in the local Steam libraries. Only installed entries are added, and
they launch through `steam://launch/APPID`. Import runs automatically by default
(about 20 seconds after startup, then every 10 minutes) and can be turned off
in the Steam settings card without a restart. A removed Steam game is not
imported again automatically; the **Import** button remains available. Quark
does not connect a Steam account, request a Web API key or read Steam
achievements.

### Add from Epic or GOG

1. Epic is built in; install gogdl from **Settings → Stores & tools** if you
   use GOG.
2. Connect the account with the code shown by the browser page.
3. Open **My games**, choose the store, then install or open the game.

Credentials are written by `epicdl`/gogdl in their own private files and never
sent to a Quark server.

## Choose the right launch mode

| Case | Setting |
| --- | --- |
| Windows game with a managed Proton build | **Automatic** or a specific Proton runtime |
| Windows game without a managed build | Install one from the Proton manager, or use umu-launcher |
| Native Linux game | **Native** (no Proton) |
| Old game or video that rejects DXVK | Try Proton, then a compatibility variable |
| Game with anti-cheat | Check BattlEye and/or EasyAntiCheat in the game settings; the two boxes are independent and show the runtime found in Steam, Heroic or Lutris |

Automatic mode looks at the executable extension: an `.exe` goes through
Proton, a Linux binary stays native. To force a choice, open the game page and
use the **Launch** tab.

## A useful first launch

1. Open **Settings → Game defaults**: choose the default Proton runtime and the
   installation folder proposed for Epic/GOG. In **Settings → In game**, check
   the FPS overlay and the screenshot shortcut.
2. Install Ludusavi from **Settings → Stores & tools** and choose a central
   save folder in **Settings → Saves** if you want automatic backups.
3. Add at least one game and launch it. The first Proton prefix can take several
   tens of seconds to be created; this is normal.
5. If the game starts but shows a black screen, read
   [Proton, Wine and options](Proton-Wine-and-Launch-Options) before deleting the
   prefix.

## Where are my settings?

Every page is described in [Settings](Settings). The most useful ones at the
beginning:

- **General**: language, theme, startup page and home page.
- **Extensions**: opt-in manifests for multi-site search.
- **Game defaults**: global values copied into a game when it is added. Changing
  a default later does not modify existing games; a game can reset a field to
  the current default from its settings dialog.
- **In game**: FPS overlay, screenshot shortcut, desktop notifications and
  cloud saves.
- **Stores & tools**: accounts, synchronization, gogdl and Ludusavi.
- **Saves**: the central Ludusavi folder and backup status.

## What next?

- [Library and views](Library-and-Views) to organize games.
- [Stores and saves](Stores-and-Saves) for Epic, GOG and cloud saves.
- [Themes and appearance](Themes-and-Appearance) for the built-in and extension
  themes.

---

[Home](Home) · [Installation](Installation) · [Library](Library-and-Views) · [Settings](Settings)
