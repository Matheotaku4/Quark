# Themes and appearance

> [Home](Home) · [Getting started](Getting-Started) · **Themes and
> appearance** · [Settings](Settings)

![General settings in French](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-fr.png)

## A full-screen page, not a small dialog

**Settings** fills the window. A sidebar on the left lists the pages, the
active page is outlined with the accent colour, and each section is separated
by a title and a rule. The **×** button in the top right closes settings.
Content scrolls independently of the navigation.

The pages are: **General**, **Game defaults**, **In game**, **Artwork**,
**Saves**, **Stores & tools**, **Extensions**, **Statistics**, **Disk** and
**About**. The
[Settings](Settings) page describes each one.

## Interface language

**General → Interface language** offers **Français**, **English**,
**Español**, **Deutsch**, **Português** and **Русский**. The change is
immediate: the whole interface is rebuilt with the new catalogue, without
restarting Quark. The choice is stored in `settings.ui_language`.

This language is **separate** from `settings.language`, which asks the Steam API
for descriptions in a given language. You can keep the interface in French and
Steam pages in English, or the opposite.

Game names, tags and personal genres are not translated: they are your data.
Application labels, tooltips, buttons, statuses and error messages are.

## The built-in themes

The **General → Theme** gallery shows a real preview of each palette (window,
sidebar, rows and accent colour). One click applies the theme to the whole
interface immediately and saves it. The active theme has a checkmark; each card
carries a **Sombre**, **Clair** or **Personnalisé** badge.

| Theme | Mood |
| --- | --- |
| **AMOLED** | Pure black, maximum contrast, blue accent. |
| **Graphite** | Neutral grey, softer than pure black. |
| **Catppuccin Mocha** | Warm dark base, pastel accents. |
| **Catppuccin Macchiato** | Slightly lighter Catppuccin variant. |
| **Catppuccin Frappé** | Softer Catppuccin variant. |
| **Dracula** | Dark purple and magenta accents. |
| **Nord** | Cold blue-grey, Arctic inspiration. |
| **Gruvbox Dark** | Warm brown and yellow/green accents. |
| **Tokyo Night** | Night blue and electric purple. |
| **Rosé Pine** | Dark plum and dusty pink. |
| **Everforest** | Forest green and natural tones. |
| **One Dark** | Blue-grey with subdued colourful accents. |
| **Kanagawa** | Deep blue inspired by Japanese prints. |

Each palette defines the background, panels, surfaces, text, borders and an
accent colour with hover and pressed variants. The theme does not change a
game's own accent colour: it is still computed from its artwork.

## Custom themes and the visual editor

**Créer un thème** (Create a theme) opens a visual editor. The top of the modal
previews the theme on a small interface; changes to colours, corner radius,
row height or font update the preview as you edit. The editor contains:

- **Name** and **Contrast ratio** (WCAG text on background, with a warning
  when it is too low).
- **Couleurs** (Colours): 17 hex fields (`#rrggbb` or `#rgb`), each with a
  colour swatch: `--bg`, `--panel`, `--surface`, `--surface-hover`, `--border`,
  `--row-selected`, `--header`, `--input`, `--text`, `--text-dim`,
  `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`,
  `--success`, `--warning`.
- **Arrondi des coins** (corner radius) from 0 to 200 % and **Hauteur des
  lignes** (library row height) from 36 to 72 px.
- **Police** (UI font): Archivo or DejaVu Sans.

**Enregistrer** (Save) validates the theme and applies it; **Annuler** closes
without saving. **Modifier** edits an existing custom theme and keeps its
identifier; **Supprimer** asks for confirmation. Up to 64 custom themes are
stored in `settings.custom_themes` of `config.json`. Existing built-in and
extension themes stay available, and deleting the active custom theme falls
back to a built-in theme. Custom themes are declarative only: no CSS, script
or downloaded code runs. The gallery offers **Export JSON** and **Export CSS**
(copied to the clipboard) and **Import JSON** (paste a version 1 theme, then
import). There is no online theme catalogue. A light custom theme is
supported; a few hard-coded colours may still need adjustment on some
screens.

## Themes supplied by extensions

A search extension can also contain a `themes` array. Each entry has an `id`, a
`name`, an optional `author` and a `vars` object with fourteen colours (the
built-in palettes use seventeen). Colours must use `#RGB` or `#RRGGBB`; any other value
rejects the whole manifest.

Extension themes appear in the same **General → Theme** grid with an
**Extension** badge. Their identifier is stable:
`ext:<extension-id>:<theme-id>`. It is stored as a string in
`settings.theme`, so a theme keeps working after a restart and old built-in
names such as `catppuccin_mocha` are still read correctly.

If the selected extension is removed, Quark falls back to the first available
theme instead of leaving the interface unstyled. Adding, refreshing or removing
an extension updates its themes at once, without restarting Quark.

![General settings in English](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png)

## Startup page

**General → Startup → Startup page**:

- **Home** (default);
- **Library**;
- **Store**;
- **My games**.

The choice is read once when the window opens. Changing the setting does not
move you immediately: it applies on the next start. An older configuration
without this field starts on Home.

## Library display

**General → Library** controls:

- the default view, **list** or **grid**;
- the Home sort: last session, date added or playtime;
- automatic carousel advance and its interval;
- the notification icon.

Sorting, filters and grouping are described in
[Library and views](Library-and-Views).

## Notifications and tray icon

The tray icon keeps Quark in the background: the close button hides the window in
the icon instead of quitting. Left-clicking the icon toggles the window: it opens
Quark when the window is closed or minimised, and closes it back to the icon when
it is already visible. Right-click opens the menu and closes the application. Desktop notifications can also
announce the end of an installation, a save backup or a game session. These
settings are in **General** and **In game**.

The icon uses StatusNotifierItem. KDE, Cinnamon and Xfce support it natively;
GNOME needs the AppIndicator extension. On environments without a notification
area, the icon may not appear: Quark then quits normally from its close button.

## Game accent colours

Each game page can derive an accent colour from its artwork. It applies to the
page's buttons and markers without changing the rest of the interface. It does
not change the global theme and is not saved as a separate theme.

## Reset the appearance

To return to the defaults without losing the library:

1. **Settings → General**.
2. Choose **AMOLED**, **Home** and the **List** view.
3. If needed, set the language back to French.

There is no "reset everything" button that erases the library. A full reset would
mean deleting `config.json`, which also deletes games, installations and
statistics. Prefer changing settings one at a time.

## See also

- [Settings](Settings) for the other pages.
- [Library and views](Library-and-Views) for filters and grouping.
- [Troubleshooting](Troubleshooting) if a text stays in the wrong language.

---

[Home](Home) · [Settings](Settings) · [Library](Library-and-Views) · [Achievements](Achievements)
