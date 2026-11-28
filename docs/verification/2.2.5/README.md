# Vérification visuelle 2.2.5

Interface gelée à la 2.1.1 : la bibliothèque garde la liste à gauche et la fiche
à droite, la barre supérieure et les réglages ne changent pas de structure.

## Captures

Les captures sont prises sur la même machine, en `1600×1000`, avec la fenêtre
`1360×860`, le thème AMOLED et les données de démonstration (`--demo`).

| Écran | Avant (`main`, UI 2.1.1) | Après (2.2.5) |
| --- | --- | --- |
| Bibliothèque | `before/library.png` | `after/library.png` |
| Réglages | `before/settings.png` | `after/settings.png` |
| Réglages d'un jeu | — | `after/game-settings.png`, `after/game-settings-proton.png` |

## Mesure

```sh
compare -metric AE -fuzz 1% before/library.png after/library.png null:
# 0
```

La bibliothèque est identique au pixel près (tolérance de quantification PNG).
La seule différence des réglages est le libellé de l'onglet
« Nouveaux jeux » → « Valeurs par défaut », demandé par la fonctionnalité
d'héritage. Les captures « après » de la fiche de jeu montrent uniquement les
ajouts autorisés : un point sur les champs hérités, le bouton « Défaut » sur les
champs personnalisés et une phrase d'explication.

## Reproductibilité

```sh
Xvfb :99 -screen 0 1600x1000x24 &
DISPLAY=:99 VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 cargo run -p quark-tauri -- --demo
```

Aucun fichier de `quark-tauri/ui/` lié à la mise en page (HTML de la
bibliothèque, feuille de style principale, navigation) n'a été modifié.
