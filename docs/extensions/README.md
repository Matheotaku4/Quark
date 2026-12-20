# Extensions de recherche Quark

Quark n'installe **aucune extension par défaut**. La recherche de sites reste
vide tant que l'utilisateur n'a pas ajouté un manifeste dans
**Réglages → Extensions**.

Une extension est un simple fichier JSON hébergé en HTTPS. Elle ne contient
aucun code exécutable : Quark lit le manifeste, affiche ses sites et ouvre les
résultats dans le navigateur. Toute la recherche d'un site est décrite dans le
manifeste : un correctif de site se fait donc par une simple actualisation de
l'extension, sans mise à jour du launcher.

## Ajouter une extension

1. Publie un fichier JSON sur un dépôt ou un serveur HTTPS public.
2. Ouvre le fichier brut (par exemple l'URL `raw.githubusercontent.com`).
3. Dans **Réglages → Extensions**, colle l'URL et clique sur **Ajouter**.
4. Les sites de l'extension apparaissent dans la recherche multi-sites. Le même
   onglet permet de l'actualiser, de la retirer, de désactiver un site ou de
   tester un site (la cause d'un échec est affichée : DNS/TLS, HTTP, délai,
   réponse vide ou sélecteur introuvable ; une requête de test sans résultat
   signale un sélecteur possiblement introuvable).

Un manifeste peut aussi être importé depuis un fichier JSON local avec
**Importer un fichier**. La source est alors conservée sous la forme
`file:///chemin/absolu` : elle n'est lisible que sur cette machine et
l'actualisation relit le fichier. Les mêmes règles de validation s'appliquent.
Le champ d'URL HTTPS refuse `file://` : un fichier local passe uniquement par
**Importer un fichier**.

Un site décoché reste déclaré dans l'extension mais n'est plus interrogé par la
recherche multi-sites ; il peut être réactivé à tout moment.

## Sites inconnus de Quark

Une extension peut déclarer n'importe quel site public. Tous les sites passent par
l'un des trois drivers génériques `json`, `html` ou `flow` : l'extension décrit
elle-même les requêtes, les sélecteurs et les étapes à exécuter. Aucun
identifiant de site n'est imposé par le launcher.

## Format du manifeste

Exemple avec le driver HTML générique :

```json
{
  "schemaVersion": 1,
  "id": "my-sites",
  "name": "My sites",
  "version": "1.0.0",
  "description": "Mes sites de recherche",
  "sites": [
    {
      "id": "example",
      "label": "Example",
      "host": "example.com",
      "searchUrl": "https://example.com/search?q={query}",
      "driver": "html",
      "request": {
        "method": "GET",
        "url": "https://example.com/search?q={query}"
      },
      "items": "article.result",
      "title": { "selector": "h2" },
      "url": { "selector": "a", "attr": "href" },
      "detail": [{ "selector": ".size" }],
      "cover": { "selector": "img", "attr": "src" },
      "limit": 8
    }
  ]
}
```

| Champ | Obligatoire | Règle |
| --- | --- | --- |
| `schemaVersion` | oui | `1` |
| `id` | oui | `[a-z0-9._-]{1,64}`, unique parmi les extensions installées |
| `name` | oui | 1 à 80 caractères |
| `version` | oui | 1 à 32 caractères |
| `description` | non | texte libre |
| `homepage` | non | URL HTTPS publique |
| `sites` | non* | 1 à 64 sites, identifiants uniques |
| `searchUrl` | oui | HTTPS public, contient `{query}` |
| `driver` | oui | `json`, `html` ou `flow` pour un site arbitraire |
| `providers` | non* | 1 à 16 fournisseurs de métadonnées, identifiants uniques |

\* Le manifeste doit contenir au moins un site, un thème ou un fournisseur.

### Driver JSON

Pour une API JSON. `list`, `title`, `cover` sont des chemins à points ; les
accolades sont remplacées par le champ correspondant.

```json
{
  "id": "example-api",
  "label": "Example API",
  "host": "example.com",
  "searchUrl": "https://example.com/search?q={query}",
  "driver": "json",
  "request": {
    "method": "GET",
    "url": "https://example.com/api/search?q={query}",
    "headers": { "Accept": "application/json" }
  },
  "list": "data.results",
  "title": "title",
  "url": "https://example.com/game/{slug}",
  "detail": ["{size}", "{version}"],
  "cover": ["cover", "poster"],
  "limit": 8
}
```

### Driver HTML

Chaque champ accepte `selector`, `attr`, `template`, `stripPrefix`, `stripSuffix`
et `format`. Sans `attr`, le texte de l'élément est lu. Les URL relatives sont
résolues par rapport à l'adresse de la requête. `format: "bytes"` convertit un
nombre d'octets en Ko/Mo/Go localisés ; `format: "text"` est le défaut.

### Champs communs aux drivers

- `request.headers` : 16 en-têtes de navigateur autorisés (voir Sécurité).
- `request.encoding` : `utf-8` (défaut) ou `windows-1251`.
- `request.blocked` : motifs de page de vérification, par exemple
  `{"contains": "Just a moment", "message": "Le site demande une vérification"}`.
  Si le texte contient le motif, la recherche s'arrête avec ce message.
- `limit` : 1 à 20 résultats.
- `dedupe` (`json`, `html`, `flow`) : supprime les doublons d'adresse, `true` par
  défaut.
- `relevance` : filtre de pertinence appliqué aux titres.
  `{"mode": "all"}` (défaut), `"any"` ou `"off"`, et `aliases` pour rapprocher
  deux mots : `{"aliases": {"3": ["iii"]}}`.

### Driver `flow`

Pour un site qui demande plusieurs appels (jeton à relire dans la page ou dans
les scripts, relance après expiration, repli de requête). Le flux est une suite
d'étapes déclaratives ; aucun code n'est exécuté.

```json
{
  "id": "example-flow",
  "label": "Example Flow",
  "host": "example.com",
  "searchUrl": "https://example.com/search?q={query}",
  "driver": "flow",
  "cache": ["token"],
  "steps": [
    {
      "type": "request",
      "url": "https://example.com/search?q={queryUrl}",
      "save": "page"
    },
    {
      "type": "extract",
      "input": "page",
      "pattern": "token=([a-z0-9]+)",
      "group": 1,
      "save": "token",
      "optional": true
    },
    {
      "type": "request",
      "method": "POST",
      "url": "https://example.com/api/search",
      "headers": { "Content-Type": "application/json" },
      "body": "{\"q\":\"{queryJson}\",\"token\":\"{token}\"}",
      "save": "response"
    },
    {
      "type": "if",
      "equals": { "var": "token", "value": "" },
      "then": [{ "type": "fail", "message": "Jeton absent" }]
    }
  ],
  "parse": {
    "source": "response",
    "format": "json",
    "list": "results",
    "title": "name",
    "url": "https://example.com/game/{slug}",
    "limit": 8
  }
}
```

Variables disponibles : `{query}`, `{queryUrl}`, `{queryJson}`, `{queryWord}`
(premier mot), `{queryWordUrl}`, `{queryWordJson}`, et chaque variable enregistrée
par `save` ou `set`. Les variables listées dans `cache` sont conservées en
mémoire d'une recherche à l'autre, séparément pour chaque extension ;
`unset` les oublie. Le cache mémoire est borné à 64 entrées de 4 Ko au plus
chacune.

| Étape | Rôle |
| --- | --- |
| `request` | Requête HTTP (`method`, `url`, `headers`, `body`, `encoding`, `blocked`, `save`, `allowStatus`, `optional`) |
| `extract` | Lit un motif `regex` dans une variable (`input`, `pattern`, `group`, `save`, `optional`) |
| `find_urls` | Relève des liens dans une variable (`input`, `pattern`, `base`, `host`, `prefer`, `limit`, `save`) |
| `foreach` | Répète un bloc sur chaque ligne d'une variable (`input`, `bind`, `steps`, `stop`) |
| `if` | Exécute `then` ou `otherwise` selon `missing`, `present`, `equals` ou `notEquals` |
| `repeat` | Répète un bloc `times` fois (1 à 4) ou jusqu'à `until` |
| `set` / `unset` | Écrit ou oublie une variable |
| `fail` | Arrête la recherche avec un message court |

`parse` accepte `format: "json"` (avec `lines: {"prefix": "1:"}` pour les
réponses en lignes JSON, par exemple Next.js) ou `format: "html"` (avec `base`
optionnel). Un flux est limité par recherche à 256 étapes exécutées, 32 requêtes
HTTP et 64 éléments de `foreach`, avec 6 niveaux d'imbrication et des motifs
`regex` de 512 caractères au plus. Au-delà, la recherche échoue proprement avec
« flux trop coûteux ».

## Fournisseurs de métadonnées

Un fournisseur ajoute des images, des descriptions ou des notes à la fiche
d'un jeu. Il utilise les mêmes lecteurs `json` et `html` qu'un site (le driver
`flow` est réservé aux sites), mais indique son `kind` :

- `image` : le champ `cover` doit donner une URL HTTPS d'image ;
- `description` : le texte vient de `detail`, puis du `title` ;
- `rating` : la note vient du `title`.

```json
{
  "schemaVersion": 1,
  "id": "my-metadata",
  "name": "Mes métadonnées",
  "version": "1.0.0",
  "providers": [
    {
      "id": "backloggd",
      "name": "Backloggd",
      "kind": "description",
      "driver": "html",
      "request": { "url": "https://backloggd.com/search/?q={query}" },
      "items": "div.game-card",
      "title": { "selector": ".game-title" },
      "url": { "selector": "a", "attr": "href" },
      "detail": [{ "selector": ".game-desc" }],
      "limit": 3
    }
  ]
}
```

Les sélecteurs dépendent du site et peuvent changer : c'est à l'auteur de
l'extension de les maintenir. Les résultats apparaissent dans **Métadonnées
étendues** sur la fiche du jeu, avec un lien vers la source. Aucun code du
manifeste n'est exécuté.

## Sécurité

- HTTPS obligatoire pour les sources distantes, hôte public uniquement ; un
  fichier local importé passe par la même validation.
- Aucun cookie, aucun `Authorization`, aucun code exécuté.
- Un seul site invalide rejette tout le manifeste.
- 256 Kio maximum, 64 sites, 16 fournisseurs et 20 résultats par requête au
  maximum (`limit` est borné à 20).
- En-têtes autorisés : `Accept`, `Accept-Language`, `Cache-Control`,
  `Content-Type`, `Next-Action`, `Origin`, `Pragma`, `Referer`, `Sec-CH-UA`,
  `Sec-CH-UA-Mobile`, `Sec-CH-UA-Platform`, `Sec-Fetch-Dest`, `Sec-Fetch-Mode`,
  `Sec-Fetch-Site`, `User-Agent`, `X-Requested-With`.
- Chaque redirection est revalidée : HTTPS et hôte public uniquement.
- Les réponses sont limitées à 8 Mo (HTML) ou 4 Mo (JSON) et ne sont jamais
  renvoyées dans un message d'erreur.

## Dépannage

| Symptôme | Cause probable |
| --- | --- |
| `HTTP 404` | mauvaise branche, fichier renommé ou dépôt privé |
| `manifeste illisible` | JSON invalide ou driver absent de `json`, `html` ou `flow` (y compris un ancien driver intégré) |
| `HTTPS obligatoire` | adresse en `http://` |
| `hôte local ou privé interdit` | `localhost`, `127.0.0.1`, `192.168.x.x` |
| `site en double` | deux sites avec le même `id` |
| aucun résultat | extension absente de **Réglages → Extensions**, ou cache vide |

Le guide destiné à un agent IA est dans
[`AGENT_BUILD_EXTENSION.md`](AGENT_BUILD_EXTENSION.md).
