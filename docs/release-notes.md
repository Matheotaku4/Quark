# Quark 2.2.5 — réglages hérités et livraison fiable

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Réglages hérités

Les valeurs de la page **Valeurs par défaut des jeux** sont désormais de vrais
défauts globaux. Un jeu qui suit une valeur la reprend automatiquement quand
elle change ; un jeu qui la personnalise garde la sienne. Le dialogue de réglages
d'un jeu indique **Hérité** sur chaque ligne concernée et propose **Défaut** pour
revenir à l'héritage. Une liste de variables personnalisée remplace la liste
globale pour ce jeu ; tant qu'elle est héritée, le jeu suit la liste globale.

La migration est automatique et idempotente : une valeur égale au défaut global
devient héritée, une valeur différente reste personnalisée. Aucun jeu existant ne
change de ligne de commande au premier lancement.

## itch.io

Enregistrer une clé API vérifie maintenant le compte, stocke la clé et
synchronise la bibliothèque possédée dans la même action. Les clés refusées et
les erreurs HTTP sont affichées. Une réponse vide ne supprime plus le cache
existant.

## Livraison

- Le workflow de release ne se déclenche plus sur un push de `main` : il exige
  un tag `v*` et un job de format, Clippy et tests réussi avant la compilation.
- Les versions de `Cargo.toml`, `quark-tauri/Cargo.toml` et
  `tauri.conf.json` sont vérifiées par `tools/check-version.sh` et mises à jour
  ensemble par `tools/bump-version.sh`.
- `quark --doctor` affiche le type de session, les runtimes Proton détectés et
  la présence des outils utiles au support.
- Le README et le wiki ne documentent plus que les options réellement présentes
  dans le binaire.

## Interface

L'interface visuelle reste celle de la 2.1.1 : liste des jeux à gauche, fiche à
droite. Seules les pages de réglages changent, avec les indicateurs d'héritage.
