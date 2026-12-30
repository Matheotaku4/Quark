# Plan d'implémentation 4.3 : thèmes et finitions de l'interface

Ce plan décrit la version 4.3 : une galerie de thèmes, un éditeur visuel et
des finitions de l'interface native. Il s'appuie sur le chantier 7 de
[`roadmap-suite-native.md`](roadmap-suite-native.md).

## Objectif

Remplacer la grille compacte de 13 thèmes et le CSS limité par un vrai système
de thèmes :

- une **galerie** lisible avec un aperçu réel de chaque thème, les thèmes
  personnalisés et leur gestion ;
- un **éditeur visuel** pour créer ou modifier un thème sans écrire de code,
  avec un aperçu en direct et un contrôle de contraste ;
- des **finitions** de l'interface : recherche, captures de référence, focus
  clavier/manette, rangement du code des réglages et simplification de l'onglet
  Disque.

Hors périmètre 4.3 : overlay en jeu, Sunshine, plugins WASM, catalogue
communautaire en ligne, thèmes payants, CSS ou code exécuté dans un thème.

## Format de thème v1

Un thème est déclaratif et versionné (`version: 1`). Il est enregistré dans
`config.json` (`settings.custom_themes`) et s'échange dans un fichier JSON de
16 Ko maximum.

```json
{
  "version": 1,
  "id": "custom:mon-theme",
  "label": "Mon thème",
  "author": "",
  "license": "",
  "base": "graphite",
  "colors": {
    "--bg": "#0b0e11",
    "--accent": "#ff8800"
  },
  "radius_scale": 1.0,
  "row_h": 44.0,
  "font": "archivo"
}
```

Règles de validation (`src/config/theme.rs`) :

- `id` : préfixe `custom:` obligatoire, slug minuscule `[a-z0-9-]` (40
  caractères au plus), accents repliés (`è` → `e`) ; un identifiant libre est
  suffixé `-2`, `-3`… en cas de collision ;
- `label` : 48 caractères au plus, « Custom » si vide ;
- `base` : identifiant d'un thème intégré ; une base inconnue retombe sur
  AMOLED ;
- `colors` : uniquement les 17 clés `--bg`, `--panel`, `--surface`,
  `--surface-hover`, `--border`, `--row-selected`, `--header`, `--input`,
  `--text`, `--text-dim`, `--text-faint`, `--accent`, `--accent-hover`,
  `--accent-pressed`, `--danger`, `--success`, `--warning`, en `#rgb` ou
  `#rrggbb` (normalisé en `#rrggbb`) ; les clés inconnues sont ignorées, une
  couleur invalide ou une palette vide est refusée ; les couleurs sont
  appliquées et exportées dans cet ordre canonique, pour que `--input`
  (champs) ne soit pas écrasé par `--panel` (panneau) ;
- `radius_scale` : 0 à 2 (1 = valeurs par défaut) ;
- `row_h` : 36 à 72 px, ou absent (hauteur par défaut de la bibliothèque) ;
- `font` : `archivo` ou `dejavu` ;
- 64 thèmes personnalisés au plus.

La lecture de `config.json` est tolérante : un thème invalide, en double ou
au-delà de la limite est ignoré sans rendre la configuration illisible. Un
`settings.theme` qui pointe vers un thème supprimé retombe sur AMOLED.

Le CSS personnalisé existant reste appliqué par-dessus le thème actif
(`--bg`, `--accent`, `--radius-md`, `--row-h`, `--font-ui`…). Le format v1
ajoute `--success` et `--warning` au CSS accepté. Les clés CSS inconnues du
format JSON ne sont pas importées dans un thème.

## Découpage en lots

État au 2026-12-30 : les lots 1 et 4 sont livrés dans la 4.3.0 ; les lots 2 et
3 (partage/export et confort) restent à faire pour une version ultérieure.

### Lot 1 — Socle et galerie (livré)

- `src/config/theme.rs` : `CustomTheme`, validation, identifiants uniques,
  import/export JSON et CSS, tests unitaires ; champ
  `Settings.custom_themes` avec désérialisation tolérante.
- `quark/src/theme.rs` : conversion thème personnalisé → `Theme`, galerie
  unifiée (13 thèmes intégrés + personnalisés), résolution du thème actif avec
  secours, contraste WCAG, clarté d'un thème, tests.
- `quark/src/app.rs` : cache de thème tenant compte du thème personnalisé,
  création, modification, enregistrement, suppression, bascule sur la base
  quand le thème actif est supprimé.
- `quark/src/views/settings.rs` : cartes de galerie avec miniature d'interface
  réelle, badge `Personnalisé` (complété par `Clair` pour un thème clair),
  `Clair` ou `Sombre` pour les thèmes intégrés, coche du thème actif, boutons
  `Créer un thème`, `Modifier` et `Supprimer` (avec confirmation).
- `quark/src/views/theme_editor.rs` : modale d'édition avec aperçu en direct
  des couleurs, de l'arrondi, de la hauteur des lignes et de la police, nom,
  grille des 17 couleurs (pastille + champ hexadécimal), curseurs d'arrondi
  et de hauteur de ligne, choix de police, ratio de contraste et
  avertissement de contraste faible, validation à l'enregistrement.
  L'auteur et la licence éventuels sont conservés pendant la modification.
- Traductions des nouveaux libellés dans les six langues.
- Vues `--render` `settings-themes` et `theme-editor` pour les captures.

### Lot 2 — Partage et compatibilité

- Bouton `Exporter` sur un thème personnalisé : dialogue d'enregistrement
  natif, fichier `<nom>.quark-theme.json` via `CustomTheme::to_json_pretty`.
- Bouton `Importer` dans la galerie : dialogue d'ouverture natif,
  `CustomTheme::from_json`, contrôle de taille et de version, aperçu de la
  palette avant ajout, renommage si l'identifiant existe déjà. Aucun accès
  réseau, aucun catalogue en ligne.
- Export CSS : bouton pour copier `CustomTheme::to_css()` dans le champ de CSS
  personnalisé ou le presse-papiers.
- Conversion du CSS existant : bouton `Convertir le CSS en thème` dans la
  carte CSS ; les variables reconnues préremplissent l'éditeur, le CSS n'est
  pas effacé sans action explicite.
- Colonnes auteur et licence renseignées à l'export ; affichées dans la fiche
  du thème si présentes.

### Lot 3 — Confort de la galerie et de l'éditeur

- Retour au thème précédent en un clic (`settings.theme_previous`, mémorisé
  dans `config.json`).
- Aperçu avant application sur la carte (survol).
- Raccourci clavier et navigation manette complets dans la modale ; ordre de
  tabulation naturel ; focus initial sur le nom.
- Sélecteur de couleur visuel en plus du champ hexadécimal (palette de
  teintes et curseur de luminosité dessinés en natif, sans dépendance).
- Ajustements pour les petites fenêtres : si la hauteur disponible est
  insuffisante, la modale passe en défilement au lieu de tasser les champs.
- Noms longs : troncature à l'affichage et info-bulle avec le nom complet.
- Vérification visuelle des thèmes clairs : corriger les couleurs codées en
  dur restantes dans l'interface (le thème `Papier` de démonstration sert de
  cas de test).

### Lot 4 — Finitions de l'interface (livré dans la 4.3.0)

- **Rangement des réglages** : sortir l'onglet Disque de
  `quark/src/views/settings.rs` (plus de 2 000 lignes sur le stockage) vers
  `quark/src/views/storage.rs`, avec les mêmes identifiants de widgets et les
  mêmes tests de recherche.
- **Onglet Disque** : regrouper la vue par disque et l'entretien dans une
  carte « Stockage » (sections Vue par disque et Entretien ; les actions
  restent dans leurs cartes Jeux, Suggestions et Archives), pour supprimer la
  répétition entre les deux cartes sans retirer d'action.
- **Captures de référence** : ajouter Crash Doctor, Disque, galerie de thèmes
  et éditeur aux captures hors écran (`tools/visual-captures.sh`, vues
  `settings-themes` et `theme-editor` déjà ajoutées) et les vérifier avant la
  sortie.
- **Recherche des réglages** : mots-clés galerie, éditeur, personnalisé,
  couleur, police, contraste (fait dans ce lot) et vérification dans la
  palette de commandes.
- **Tests d'interface sans écran** : tests de rendu qui ouvrent les écrans et
  modales et cliquent les boutons principaux (un test de fumée galerie +
  éditeur est ajouté dans ce lot).
- **Documentation** : README, wiki et captures anglaises refaites avec la
  nouvelle galerie ; fiche `docs/verification/4.3/README.md` et notes de
  version.
- **Hors plan livré aussi** : correction de la désinstallation Epic Games /
  GOG (plus d'édition locale factice après désinstallation, réparation au
  chargement) et filtrage renforcé des paquets Unreal/Fab dans Mes jeux.

## Fichiers touchés

| Fichier | Rôle |
| --- | --- |
| `src/config/theme.rs` | format v1, validation, identifiants, JSON/CSS |
| `src/config/settings.rs`, `src/config/types.rs` | `custom_themes`, préfixe `custom:` |
| `src/config/mod.rs` | export du module |
| `quark/src/theme.rs` | conversion, galerie, résolution, contraste |
| `quark/src/app.rs` | état, cache et actions des thèmes personnalisés |
| `quark/src/views/theme_editor.rs` | modale et aperçu |
| `quark/src/views/settings.rs` | galerie et actions |
| `quark/src/views/modals.rs`, `quark/src/views/mod.rs` | enregistrement de la modale |
| `quark/assets/locales/*.json` | 43 libellés × 6 langues |
| `quark/src/main.rs`, `tools/visual-captures.sh` | vues de capture |
| `src/providers/epic_bridge.rs`, `quark/src/backend.rs` | filtre Unreal/Fab (correctif joint) |

## Correctif joint : paquets Unreal Engine et Fab dans « Mes jeux »

Cause : `merge_provider_sync` réajoutait toutes les fiches Epic de l'ancien
cache absentes de la liste fraîche. Un paquet Fab au titre générique
(par exemple « Ultra Dynamic Sky ») restait donc visible indéfiniment, même
quand le catalogue le filtrait.

Correctifs :

- `merge_provider_sync` ne réajoute plus les fiches Epic absentes de la liste
  synchronisée ; la liste fraîche fait foi (les jeux installés restent inclus
  par la fusion Epic) ;
- cache vide après filtrage : les paquets Unreal/Fab connus sont retirés au
  lieu de garder tout l'ancien cache ;
- filtre renforcé : mots entiers (`Fab Plugin`, `SomeFabContent`,
  `Fable` reste un jeu), namespaces `fab`, `fab-…`, `fab_…` et UUID Fab (un
  éditeur comme `fabraz` reste un jeu), catégories en chaînes ou avec chemin
  imbriqué (`/games/action` reste un jeu), marqueurs RealityScan, Unreal
  Editor et Fab Asset/Plugin/Content ;
- tests : noms, catégories et non-résurrection des fiches filtrées.

Limite : une fiche Epic déjà enregistrée dont le titre générique ne contient
aucun indice Unreal n'est reconnaissable que lors d'une synchronisation
complète réussie (le catalogue fournit alors les catégories). Sans compte
Epic connecté ou hors ligne, elle reste visible jusqu'à la prochaine
synchronisation.

## Tests et vérifications

- Cœur : `cargo test -p quark-core --lib config::` et
  `providers::epic_bridge` (format, validation, tolérance, filtre, aller-retour
  des 17 couleurs et ordre canonique du CSS).
- Application : `cargo test --manifest-path quark/Cargo.toml --bin quark`
  (thèmes, éditeur, application, confirmation de suppression, fusion Epic,
  test de rendu de la galerie et de la modale).
- Contrôles du dépôt : `tools/ci-rust-checks.sh`, `tools/check-version.sh`,
  `tools/check-flatpak.sh`.
- Visuel : `tools/visual-captures.sh` et inspection des captures `settings`,
  `settings-themes`, `theme-editor`.

## Risques et limites connus

- **Thèmes clairs** : les 13 thèmes intégrés sont sombres. Les thèmes clairs
  personnalisés sont possibles mais certaines couleurs codées en dur restent
  à corriger (lot 3). L'aperçu de l'éditeur montre la police choisie, mais le
  reste de l'interface garde la police du thème actif jusqu'à l'enregistrement.
- **Identifiants** : l'identifiant d'un thème créé n'est pas modifiable par
  le nom ; renommer un thème garde son identifiant, ce qui préserve les
  futures références.
- **Performance** : le cache de thème compare le thème personnalisé actif en
  plus du CSS ; le coût par image reste une comparaison de petite structure.
