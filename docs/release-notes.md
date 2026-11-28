# Quark 2.2.7 — la mise à jour automatique est réparée

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Correction

Depuis la 2.2.6, Quark vérifiait le binaire téléchargé en lançant `--help` et en
lisant la première ligne. Or `--help` affiche
`Usage: quark [--demo | --demo-empty | --deck]`, pas la version. Toute mise à
jour échouait donc avec le message :

> la version du binaire (Usage: quark [--demo | --demo-empty | --deck]) ne
> correspond pas à la release v2.2.6

La 2.2.7 lance désormais `--version`, dont la sortie est `Quark 2.2.7`, et
compare cette valeur au tag de la release. Le test du vérificateur utilise un
faux binaire qui répond différemment à `--help` et à `--version`, afin de
bloquer la régression.

## Mise à jour depuis la 2.2.6

La 2.2.6 ne peut pas s'auto-mettre à jour, puisque le défaut est dans son propre
vérificateur. Téléchargez l'archive 2.2.7 une fois et remplacez le binaire.
Ensuite, les mises à jour depuis l'application fonctionnent de nouveau.

## Inclus depuis la 2.2.6

- **Boutiques & outils** s'ouvre de nouveau, et **Mes jeux → Comptes** mène à la
  page des comptes de boutiques.
- Les pastilles « Hérité » ont été retirées des réglages d'un jeu.
- Le libellé « Vérifier les mises à jour » du premier lancement est traduit.
- Les captures du README, du wiki et du site utilisent les vrais visuels Steam.

## Vérifications

- Test unitaire du vérificateur de version avec un binaire simulé.
- `cargo test`, Clippy, format et tests UI passent avant publication.
- L'interface reste celle de la 2.1.1 : liste à gauche, fiche à droite.
