# Quark 2.2.6 — Boutiques & outils de nouveau accessibles

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Corrections

L'onglet **Boutiques & outils** des réglages s'ouvre de nouveau. La page affiche
les comptes Steam, Epic Games, GOG et itch.io avec leur état, puis les outils
gérés par Quark.

Le bouton **Comptes** de **Mes jeux** mène maintenant à cette page sans échouer.
Les actions disponibles sont celles attendues : identifiants Steam, clé API
itch.io, connexion ou déconnexion Epic/GOG, et installation des outils manquants.

Une réponse incomplète de la part du service de boutiques n'empêche plus le
rendu : les sections comptes et outils restent visibles.

Les pastilles « Hérité » ont été retirées des réglages d'un jeu. Le bouton
**Défaut** reste là pour rétablir une valeur globale.

Le libellé « Vérifier les mises à jour » du premier lancement est maintenant
traduit dans les six langues de l'interface.

Les captures du README, du wiki et du site utilisent désormais les jaquettes et
les bannières Steam réelles de chaque jeu.

## Vérifications

- Nouveau test UI qui rend la page avec des comptes et des outils réels, puis
  avec une réponse partielle.
- `cargo test`, Clippy, format et tests UI passent avant publication.
- L'interface reste celle de la 2.1.1 : liste à gauche, fiche à droite.
