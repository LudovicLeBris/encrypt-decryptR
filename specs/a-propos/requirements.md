# Itération 5 — Fenêtre « À propos » et vérification de version

> Exigences fonctionnelles **soumises à validation** (rédigées le 2026-12-23). Aucun code avant accord
> explicite (`design.md` puis `tasks.md`). Les points marqués **[Hypothèse]** sont des choix par défaut,
> réversibles tant que `design.md` n'est pas validé.
>
> Périmètre limité aux **paliers 1 et 2** de la note de backlog « À propos, vérification de version et
> installation d'une nouvelle release » : afficher la version, vérifier manuellement si une release est
> disponible, et proposer un lien vers la page de la release. **Aucun téléchargement ni installation
> automatique** (palier 3, hors périmètre).

## 1. Objectif et contexte

L'application n'affiche nulle part sa version (`Cargo.toml`, 0.3.1 aujourd'hui) et rien ne permet de savoir
si la release publiée sur GitHub est plus récente. Avec la multiplication des plateformes (archives macOS,
Windows, Linux) et des fonctionnalités, l'utilisateur qui a téléchargé une archive il y a quelques semaines
n'a aucun point de repère dans l'interface. L'itération ajoute une fenêtre « À propos » accessible en
permanence, qui affiche version, licence et dépôt, et un bouton « Vérifier les mises à jour » qui interroge
l'API publique de GitHub Releases **à la demande uniquement**, puis propose d'ouvrir la page de la release.

## 2. Récits utilisateur et critères d'acceptation

### US-1 — Ouvrir la fenêtre « À propos »

*En tant qu'utilisateur, je veux consulter la version de l'outil, sa licence et son dépôt, afin de savoir
ce que j'utilise et où trouver les sources.*

- **CA-1.1** Un bouton « À propos » (ou une icône d'information avec infobulle) est présent en permanence
  dans la barre supérieure ; il ouvre une fenêtre modale superposée à l'interface.
- **CA-1.2** La fenêtre affiche au minimum : le nom `encrypt-decryptR`, la **version compilée dans le
  binaire** (issue de `Cargo.toml` / `CARGO_PKG_VERSION`, jamais saisie ni codée en dur en double), la
  licence `MIT`, et un lien cliquable vers le dépôt public
  (`https://github.com/LudovicLeBris/encrypt-decryptR`). Le clic sur le lien ouvre le navigateur par défaut
  du système.
- **CA-1.3** La fenêtre se ferme par un bouton « Fermer », par la touche Échap, et par la croix de
  fermeture de la fenêtre si elle en a une. Elle ne bloque pas l'interface principale au point d'empêcher
  la fermeture de l'application.
- **CA-1.4** La fenêtre est entièrement traduite en français et en anglais (clés i18n, `fr.json`/`en.json`),
  et son contenu se retraduit à chaud si la langue change pendant qu'elle est ouverte.

### US-2 — Vérifier manuellement les mises à jour

*En tant qu'utilisateur, je veux demander à l'outil si une release plus récente existe, afin de décider
moi-même si je vais la télécharger.*

- **CA-2.1** La fenêtre « À propos » contient un bouton « Vérifier les mises à jour ». **Aucune requête
  réseau n'est faite au démarrage ni sans clic** : la vérification est manuelle uniquement.
- **CA-2.2** Au clic, l'outil interroge l'API publique de GitHub
  (`GET https://api.github.com/repos/LudovicLeBris/encrypt-decryptR/releases/latest`), **sans
  authentification, sans token, sans cookie**, avec un en-tête `User-Agent` explicite et un `Accept`
  JSON. La requête s'exécute hors du fil d'interface : pendant la vérification, le bouton est désactivé
  et affiche « Vérification… » ; le reste de l'application reste réactif.
- **CA-2.3** Trois issues principales, chacune avec un texte distinct et traduit :
  1. **à jour** : la version de la dernière release est inférieure ou égale à la version courante →
     « Vous utilisez la dernière version (X.Y.Z). » ;
  2. **nouvelle version disponible** : la release est plus récente → « Version X.Y.Z disponible » avec un
     bouton/lien « Ouvrir la page de la release » qui ouvre dans le navigateur par défaut la page
     `html_url` renvoyée par l'API (ou, à défaut, l'URL de la release reconstruite depuis le tag) ;
  3. **échec** : message explicite (voir US-3), l'état précédent n'est pas présenté comme valide.
- **CA-2.4** Le verdict affiche le numéro de version concerné (courante et/ou disponible), et le bouton
  redevient cliquable une fois le résultat rendu pour permettre de revérifier.
- **CA-2.5** Fermer la fenêtre « À propos » pendant une vérification en cours n'arrête pas
  l'application ; le résultat qui arriverait après fermeture est ignoré sans effet (pas de message
  orphelin, pas de panic). Rouvrir la fenêtre repart d'un état neutre (« Vérifier les mises à jour »).
- **CA-2.6** L'état de la vérification (en cours, résultat, erreur, dernière date) n'est **pas** persisté
  dans `config.json` : rien n'est ajouté au fichier de configuration par cette itération.

### US-3 — Comprendre les échecs sans être bloqué

*En tant qu'utilisateur, je veux un message clair quand la vérification échoue, afin de savoir si c'est
le réseau, le service ou l'outil qui pose problème.*

- **CA-3.1** Les cas d'échec suivants produisent chacun un message distinct et traduit :
  - réseau indisponible / erreur DNS / connexion refusée ;
  - délai dépassé (timeout de la requête, valeur fixée en design, **[Hypothèse : 8 secondes]**) ;
  - réponse HTTP non successante : message mentionnant le code (dont `403` / quota GitHub dépassé, et
    `404`) ;
  - réponse non JSON ou JSON sans tag/version exploitable ;
  - tag de release illisible (pas au format de version attendu, US-4).
- **CA-3.2** Un échec de vérification n'affecte **jamais** le fonctionnement du chiffrement/déchiffrement
  ni la fermeture de l'application ; aucune panique, aucun blocage de l'interface.
- **CA-3.3** Le détail technique éventuel (message d'erreur réseau/HTTP) est affiché sous le message
  traduit, comme pour les erreurs du moteur JAR, sans jamais exposer de secret (il n'y en a aucun dans
  cette requête).
- **CA-3.4** Un bouton « Réessayer » (ou le même bouton redevenu actif) permet de relancer la vérification
  après un échec.

### US-4 — Comparer les versions de façon fiable

*En tant que mainteneur, je veux une comparaison de versions déterministe et testée, afin d'éviter les
faux « à jour » et les faux « nouvelle version ».*

- **CA-4.1** La version courante est celle compilée dans le binaire (`CARGO_PKG_VERSION`, ex. `0.4.0`).
  La version distante est lue dans `tag_name` de la release (ex. `v0.4.0`), avec `v` initial optionnel.
- **CA-4.2** La comparaison porte sur `MAJEUR.MINEUR.CORRECTIF`, chaque composante comparée
  numériquement (pas lexicographiquement : `0.10.0` > `0.9.0`). Distant > courant → nouvelle version ;
  distant ≤ courant → à jour. Les suffixes pré-release ou métadonnées (`-rc1`, `+build`) sont traités
  **[Hypothèse : une version avec suffixe n'est jamais considérée comme plus récente que la même version
  sans suffixe ; un tag illisible produit une erreur, pas un verdict]**.
- **CA-4.3** Tests unitaires dédiés : égalité, version distante plus ancienne, plus récente, `v` initial,
  comparaison numérique (`0.10.0` vs `0.9.0`), tag illisible, version à suffixe.

### US-5 — Respect de l'existant

- **CA-5.1** Toutes les chaînes ajoutées existent en français et en anglais ; parité des clés et
  couverture des clés d'erreur étendues aux tests i18n existants.
- **CA-5.2** Le binaire reste portable : aucune bibliothèque système ajoutée ; la dépendance réseau
  éventuelle embarque son TLS (`rustls`, pas OpenSSL) et n'est utilisée que sur clic du bouton.
- **CA-5.3** Les tests existants (75 unitaires + 8 d'intégration JAR) restent verts ; la tabulation
  clavier de l'interface principale est inchangée.
- **CA-5.4** `config.json`, le format des valeurs Mule, les deux moteurs de calcul et les captures
  d'écran existantes ne sont pas modifiés par cette itération (hormis ajout du bouton dans la barre).

## 3. Cas limites et comportements attendus

- Clic multiple sur « Vérifier les mises à jour » : un seul vol en cours, le bouton est désactivé pendant
  ce temps.
- Changement de langue pendant la vérification : l'état affiché suit la langue active au rendu ; le
  résultat rendu après bascule est dans la nouvelle langue.
- Version courante avec suffixe (build de développement, ex. `0.4.0-rc1`) face à une release `v0.4.0` :
  comparée sur la base `0.4.0`, donc « à jour » — cohérent avec l'hypothèse CA-4.2.
- Réponse GitHub contenant `tag_name` vide, `null`, ou un tag non numérique → erreur « tag illisible ».
- `html_url` absente de la réponse JSON → lien reconstruit depuis `tag_name`, ou simple texte sans bouton
  si aucune URL exploitable.
- Réseau absent depuis le lancement : l'application démarre et fonctionne normalement ; seule la
  vérification échoue avec son message.
- **Anti-hallucination** : aucun résultat de vérification n'est inventé ni mis en cache entre deux
  lancements ; l'état « à jour » n'est affiché que sur une réponse HTTP 200 valide et comparée.

## 4. Hors périmètre

- Téléchargement, décompression, remplacement de l'exécutable ou auto-update par OS (palier 3).
- Vérification automatique au démarrage ou en arrière-plan.
- Signature de release, vérification d'empreinte des archives, canaux bêta/pré-release.
- Authentification GitHub, augmentation du quota API, proxy configuré à la main, GitHub Enterprise.
- Persistance du résultat de vérification dans `config.json`.
- Page de changelog intégrée : le bouton ouvre la page web de la release.
- Bump de version et release : traités après cette itération.

## 5. Limites connues à documenter

- L'API GitHub non authentifiée est limitée à 60 requêtes/heure par IP ; un usage intensif peut produire
  un `403` avec un message explicite (pas de repli caché).
- La vérification compare à la **dernière release stable** : une pré-release publiée n'est pas vue.
- Sans réseau (ou derrière un pare-feu bloquant la sortie), seule la fenêtre « À propos » est affectée.
- Le bouton dépend d'un accès HTTPS sortant vers `api.github.com`.

## 6. Questions à trancher avant `design.md`

1. **Dépendance HTTP** : client minimal avec TLS embarqué (`ureq` + `rustls`, léger) ou `reqwest`
   (`rustls`, plus lourd) ? Acceptes-tu l'ajout d'une dépendance réseau dans `Cargo.toml` ?
2. **Emplacement du déclencheur** : bouton texte « À propos » dans la barre supérieure, ou icône
   d'information `ⓘ` avec infobulle ? (proposition : icône + infobulle pour ne pas allonger une barre déjà
   chargée à 600 px)
3. **Ouverture des liens** : crate `webbrowser`/`open` (multi-plateforme) ou commande système explicite ?
4. **Timeout** de la requête : 8 secondes convient-il ?
