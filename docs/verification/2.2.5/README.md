# Vérification visuelle 2.2.5

Interface gelée à la 2.1.1 : la bibliothèque garde la liste à gauche et la fiche
à droite, la barre supérieure et les réglages ne changent pas de structure.

## Captures (non versionnées)

Les captures de vérification ont été prises sur la même machine, en `1600×1000`,
avec la fenêtre `1360×860`, le thème AMOLED et les données de démonstration
(`--demo`). Elles n'ont pas été versionnées dans le dépôt.

Écrans comparés avant (`main`, UI 2.1.1) et après (2.2.5) :

- bibliothèque ;
- réglages ;
- réglages d'un jeu (après : onglet général et onglet Proton).

## Mesure

La comparaison d'images a été faite avec `compare -metric AE -fuzz 1%` sur les
captures locales de la bibliothèque : résultat `0`. La bibliothèque est donc
identique au pixel près (tolérance de quantification PNG).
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
