# Itération 4 — Langue de l'interface (français / anglais)

> Exigences fonctionnelles **soumises à validation** (rédigées le 2026-12-22). Aucun code avant accord
> explicite (`design.md` puis `tasks.md`). Les points marqués **[Hypothèse]** sont des choix par défaut,
> réversibles tant que `design.md` n'est pas validé.

## 1. Objectif et contexte

Tous les libellés, infobulles et messages d'erreur de l'interface sont aujourd'hui écrits en français
directement dans le code (`src/main.rs`, `src/appearance.rs`, `src/crypto.rs`, `src/engine.rs`,
`src/jar.rs`, `src/config.rs`). L'outil étant publié publiquement sur GitHub, un utilisateur anglophone ne
peut pas changer la langue. L'objectif est d'ajouter un choix de langue **français / anglais** dans la
barre supérieure, mémorisé comme le thème, avec **un fichier de traduction par langue embarqué dans
l'exécutable** : l'outil reste un binaire portable unique, sans fichier externe à côté de l'exécutable ni
dossier de ressources à installer.

Le périmètre couvre toute l'interface et les messages d'erreur propres à l'outil. La documentation
(README, `documentation/`), les captures d'écran et les messages bruts émis par le JAR ne sont pas traduits.

## 2. Récits utilisateur et critères d'acceptation

### US-1 — Choisir la langue de l'interface

*En tant qu'utilisateur, je veux basculer l'interface entre le français et l'anglais, afin de l'utiliser
dans la langue qui me convient.*

- **CA-1.1** Un sélecteur de langue est visible en permanence dans la barre supérieure, à côté du bouton de
  thème, avec les deux entrées `Français` et `English` — chaque langue est nommée dans sa propre langue,
  jamais traduite.
- **CA-1.2** Au tout premier lancement (aucune configuration existante), la langue par défaut est le
  **français**.
- **CA-1.3** Le changement de langue est **immédiat** : tous les libellés, titres de blocs, boutons,
  cases, listes, infobulles, textes d'aide, indicateurs d'état et messages d'erreur affichés sont
  réaffichés dans la langue choisie, sans redémarrage.
- **CA-1.4** Le changement de langue ne perd ni la clé, ni le texte saisi, ni le résultat affiché, ni les
  options cochées, ni l'état du moteur/JAR : seule la langue des textes change.
- **CA-1.5** Comme pour le thème, le choix est **manuel** : la langue n'est pas déduite de la locale du
  système et ne suit pas l'environnement. Aucun redémarrage n'est imposé.

### US-2 — Retrouver sa langue au lancement suivant

*En tant qu'utilisateur, je veux que la langue choisie soit conservée, afin de ne pas la re-sélectionner à
chaque fois.*

- **CA-2.1** Le choix est écrit dans `config.json` (champ `language`, valeurs `fr` / `en`) **dès le
  changement**, comme le thème et les cases, pour survivre à une fermeture brutale.
- **CA-2.2** Le schéma de configuration passe en version 3 ; un fichier existant en version 2 sans champ
  `language` reste lisible et donne le français par défaut (`#[serde(default)]`). Aucune donnée existante
  (moteur, chemin du JAR, thème, zoom, géométrie, cases) n'est perdue.
- **CA-2.3** Une valeur de langue inconnue ou corrompue dans le fichier retombe sur le français sans
  erreur ni plantage.
- **CA-2.4** Le fichier de configuration ne contient toujours ni clé, ni texte saisi, ni résultat.

### US-3 — Un fichier de traduction par langue, embarqué dans l'exécutable

*En tant que mainteneur, je veux que tous les textes soient rassemblés dans un fichier par langue intégré
au binaire à la compilation, afin que l'outil reste portable et qu'aucun libellé ne reste codé en dur.*

- **CA-3.1** Les textes sont regroupés dans deux fichiers **JSON** plats à clés pointées
  (`i18n/fr.json`, `i18n/en.json`) : par exemple `app.titre`, `bloc.chiffrement`, `bouton.chiffrer`,
  `erreur.cle_vide`. Le français est la langue de référence (contenu actuel).
- **CA-3.2** Les deux fichiers sont **intégrés au binaire à la compilation** (`include_str!` ou
  équivalent) : l'exécutable est autonome, portable, et fonctionne sans aucun fichier externe à côté de
  lui. Aucun fichier n'est lu ni extrait au démarrage.
- **CA-3.3** **Aucun texte visible par l'utilisateur ne reste codé en dur** dans `src/main.rs`,
  `src/appearance.rs`, `src/crypto.rs`, `src/engine.rs`, `src/jar.rs` ou `src/config.rs` : libellés,
  boutons, cases, titres, infobulles, textes d'aide, placeholders (hints), pastilles d'état, libellés de
  thème (« Sombre »/« Clair ») et indicateur de clé passent par le fichier de langue.
- **CA-3.4** Les messages d'erreur produits par l'outil sont traduits eux aussi (y compris ceux de
  `crypto.rs`, `engine.rs`, `jar.rs`, `config.rs` : clé invalide, JAR introuvable, Java absent, échec de
  vérification, etc.). La traduction ne s'applique jamais à une chaîne déjà formatée :
  - **chaque module retourne une erreur typée** — variante d'énumération sans aucun texte, portant ses
    paramètres (longueur reçue, longueur attendue, détail brut de Java…) ; `crypto::process` et
    `engine` cessent de retourner `Result<String, String>`, `JarError::message()` cesse de contenir du
    français en dur ;
  - la résolution `erreur → clé de message + paramètres → texte dans la langue active` est faite **dans
    un module i18n séparé et indépendant**, au moment de l'affichage (les modules de calcul ne dépendent
    ni de la langue ni des fichiers de traduction) ;
  - le message affiché est résolu à chaque rendu : une erreur affichée avant un changement de langue est
    réaffichée traduite, sans relancer l'opération ;
  - les messages bruts émis par Java/JAR restent portés tels quels par la variante d'erreur et affichés
    sous le message traduit.
- **CA-3.5** Les tests vérifient les **variantes d'erreur** (et leurs paramètres), pas des sous-chaînes de
  texte français ou anglais : un remaniement de libellé ne casse aucun test de comportement.
- **CA-3.6** Ne sont **pas** traduits : les noms d'algorithmes et de modes (`AES`, `CBC`, `DESede`…),
  les noms de moteur soulignés (`JAR`, `Java`), les exemples techniques pré-remplis s'ils sont des
  valeurs (`gmhxU9Ir4kk8AGO/NHD3cQ==`, `secret`), les raccourcis clavier (`Ctrl+Entrée` → `Ctrl+Enter`
  selon la plateforme, formulation à figer en design), le titre de fenêtre `encrypt-decryptR`.

### US-4 — Aucun texte manquant ni divergent entre les langues

*En tant que mainteneur, je veux être averti automatiquement si une clé existe dans une langue et pas dans
l'autre, afin d'éviter les écrans à moitié traduits.*

- **CA-4.1** Un test automatisé vérifie que `fr.json` et `en.json` ont **exactement le même ensemble de
  clés** (ni clé manquante, ni clé orpheline) et qu'aucune valeur n'est vide.
- **CA-4.2** En cas de clé manquante à l'exécution, l'application affiche la valeur **française** de
  repli ; si la clé manque aussi côté français, elle affiche la clé elle-même (visible et diagnosticable)
  plutôt qu'un blanc ou un plantage. Aucun panic.
- **CA-4.3** Les valeurs acceptent accents, caractères spéciaux, apostrophes et retours à la ligne selon
  les besoins des messages (JSON UTF-8).
- **CA-4.4** Les libellés paramétrés (par exemple « Clé (N octets) » / « Key (N bytes) », messages avec
  longueur reçue/attendue, nom du JAR) utilisent des emplacements de paramètres et sont produits dans la
  langue active.

### US-5 — Les longs libellés restent lisibles

*En tant qu'utilisateur anglophone, je veux que les textes anglais (souvent plus longs ou plus courts) ne
cassent pas la mise en page.*

- **CA-5.1** Dans la taille de fenêtre **minimale**, avec l'anglais actif, aucun libellé n'est coupé de
  façon illisible ni ne fait déborder la fenêtre ; le bouton d'action reste visible sans défilement dans
  les deux moteurs.
- **CA-5.2** Les libellés des listes, boutons et cases restent accessibles au clavier après changement de
  langue (ordre de tabulation inchangé, tests existants toujours verts).

## 3. Cas limites et comportements attendus

- Configuration en version 2 (sans `language`) → français, fichier réécrit en version 3 à la prochaine
  modification, sans perte des autres champs.
- Configuration avec `"language": "de"` ou valeur invalide → français, pas de message bloquant.
- Bascule FR → EN → FR pendant une opération en cours (moteur JAR) → le résultat et les messages
  s'affichent dans la langue active au moment du rendu, sans relancer l'opération.
- Message d'erreur déjà affiché au moment de la bascule → il est réaffiché traduit (les erreurs sont
  portées sous forme de clé + paramètres, pas de texte figé).
- Traduction manquante dans un sens → repli français (US-4 CA-4.2).
- Fichier JSON de traduction mal formé → échec de compilation ou de test, jamais un binaire sans textes.
- Valeur JSON contenant des guillemets, accents, sauts de ligne `\n` → restituée correctement.

## 4. Hors périmètre

- Une troisième langue (mais la structure fichiers + énumération + sélecteur doit permettre d'en ajouter
  une sans refonte : un fichier `xx.json`, une variante d'énumération, une entrée de sélecteur).
- La traduction du README, de `documentation/`, des commentaires de code et des captures d'écran.
- La traduction des messages bruts du JAR ou de la JVM (restitués tels quels).
- La détection automatique de la langue du système ou du navigateur.
- Le formatage localisé des nombres/dates (seuls les libellés et textes sont traduits).
- La traduction du titre de fenêtre et des noms d'algorithmes/modes.
- La mise à jour du `README.md` du projet : elle est traitée à part (correction de la première phrase
  devenue fausse depuis l'ajout du choix du moteur, ajout du lien de téléchargement du JAR officiel
  `https://docs.mulesoft.com/mule-runtime/latest/_attachments/secure-properties-tool.jar` dans la
  section « Mode JAR MuleSoft »), pas dans la présente itération.

## 5. Limites connues à documenter

- L'anglais et le français peuvent avoir des largeurs de texte différentes : la mise en page a été
  vérifiée à la taille minimale de fenêtre, pas dans toutes les tailles intermédiaires.
- Les captures d'écran du README restent en français.
- Toute nouvelle chaîne ajoutée dans le code doit être ajoutée dans les deux fichiers ; le test de parité
  des clés le signale, pas un outil de vérification des chaînes codées en dur.

## 6. Questions ouvertes (à trancher avant `design.md`)

1. Le français reste-t-il la langue par défaut au premier lancement (recommandé, cohérent avec le choix
   manuel du thème), ou faut-il suivre la locale système une seule fois si aucune config n'existe ?
2. Format des fichiers de traduction : JSON plat à clés pointées (recommandé, `serde_json` déjà présent)
   ou TOML (plus lisible, ajoute le crate `toml`) ?
3. Libellé du sélecteur : liste déroulante `Français` / `English`, ou deux boutons radio, ou un bouton
   qui bascule (FR ⇄ EN) comme le thème ?
4. Les messages d'erreur doivent-ils être refactorisés en clés + paramètres **dans cette itération** (plus
   sûr, déjà prévu par l'itération algorithmes/modes) ou l'itération langue se limite-t-elle à l'UI ?
