# Vérification de Quark 3.3.2

Date : 2026-12-15.

## Corrections vérifiées

- **Délai de synchro cloud Epic.** Le délai de 45 s avant lancement couvre
  maintenant tout l'appel : aperçu de conflit, téléchargement et envoi. À
  l'échéance, le jeton d'annulation d'epicdl est activé et la synchro dispose
  d'une seconde pour s'arrêter proprement. Les 10 minutes d'une synchro
  manuelle sont aussi plafonnées.
- **Temps de jeu GOG.** La lecture utilise d'abord les sessions authentifiées
  du compte (`gameplay.gog.com`, `time_sum` en minutes), qui restent lisibles
  avec un profil privé. La page de profil publique reste un repli. La commande
  `game_playtime` est rétablie et la fiche d'un jeu GOG ou Epic installé affiche
  la valeur dans la ligne **Temps de jeu boutique**.
- **CSS personnalisé.** Un test vérifie que le CSS n'est ni exporté dans un
  profil ni importé depuis un profil tiers. Le wiki précise que des règles
  peuvent charger des images HTTPS.
- **Fiches de vérification 3.x.** Cette fiche et celles de 3.1.5, 3.2.0, 3.3.0
  et 3.3.1 couvrent les tests manuels de la série 3.x.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy -p quark --locked --all-targets -- -D warnings` | OK |
| `cargo test -p quark --locked` | 578 verts, 5 ignorés, 2 tests de parcours |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo check --manifest-path quark-tauri/Cargo.toml --locked` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 33 verts + 1 |
| `node --test ui-tests/*.test.mjs` | 97 verts |
| `tools/check-version.sh` | `Version alignée : 3.3.2` |

Vérification d'interface : fiche GOG simulée, ligne **Temps de jeu boutique**
visible (`screenshots/ui-preview/58-store-playtime-1440.png`), sans erreur.

## Tests ajoutés

- `providers::epic_bridge::tests::le_budget_de_synchro_expire_a_l_echeance`
- `providers::epic_bridge::tests::le_delai_borne_une_synchro_bloquee_et_renvoie_le_message`
- `providers::gog_library::tests::le_temps_de_jeu_gog_somme_les_sessions_et_accepte_plusieurs_formes`
  (réponse agrégée `time_sum`)
- `providers::gog_library::tests::la_lecture_gog_des_sessions_utilise_le_jeu_authentifie_avant_le_profil`
- `providers::gog_library::tests::la_lecture_gog_des_sessions_signale_une_session_refusee`
- `providers::gog_library::tests::le_temps_gog_bascule_sur_le_profil_public_si_les_sessions_manquent`
- `profile::tests::le_css_personnalise_ne_voyage_pas_dans_un_profil`

## Contrôles manuels restants

1. Connecter un compte Epic et un compte GOG dans **Réglages → Boutiques &
   outils**, puis vérifier bibliothèque, installation et déconnexion.
2. Synchroniser les sauvegardes cloud sur deux machines avec un vrai conflit
   (modifier la sauvegarde locale et la sauvegarde cloud) et vérifier le choix
   proposé.
3. Ouvrir un jeu GOG qui a des succès et vérifier la liste et le déblocage.
4. Ouvrir la fiche d'un jeu GOG installé et vérifier la ligne **Temps de jeu
   boutique** avec un profil public, puis avec un profil privé : la lecture
   doit répondre dans les deux cas.
5. Installer un jeu GOG dont le dossier publié est imbriqué (par exemple
   `Pack/Jeu`) et vérifier l'installation et le lancement.
6. Lancer Quark avec une vraie session graphique et vérifier l'interface.
7. Lancer `cargo tauri build` pour produire les paquets AppImage et `.deb`.

Ces contrôles n'ont pas été exécutés dans l'environnement de rédaction : pas de
compte réel, pas de manette, pas de serveur graphique ni de paquet Tauri
construit ici.
