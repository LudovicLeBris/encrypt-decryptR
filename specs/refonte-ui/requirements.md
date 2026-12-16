# Itération 3 — Refonte de l'interface

> Exigences fonctionnelles **soumises à validation**. Aucun code avant accord explicite (`design.md` puis
> `tasks.md`). Les points marqués **[Hypothèse]** sont des choix par défaut, proposés pour ne pas bloquer la
> rédaction ; ils sont réversibles tant que `design.md` n'est pas validé.

## 1. Objectif et contexte

L'interface actuelle (itérations 1 et 2, `src/main.rs`) est une colonne unique où les sept contrôles sont
présentés au même niveau : rien ne distingue les paramètres de chiffrement de la saisie, le bloc « JAR
MuleSoft » s'insère au milieu du formulaire et repousse le bouton d'action, les champs ont une hauteur fixe
qui laisse un grand vide en bas de fenêtre, et aucune action secondaire (coller, effacer, échanger) n'existe.
L'objectif de cette itération est de réorganiser l'écran et de soigner la lisibilité **sans changer une seule
règle de calcul** : mêmes entrées, mêmes sorties, mêmes messages métier.

Le périmètre est exclusivement visuel et ergonomique. Toute tentation fonctionnelle (nouvel algorithme,
traitement par fichier, historique) est hors périmètre et renvoyée à une itération ultérieure.

## 2. Récits utilisateur et critères d'acceptation

> US-1 à US-7 validées par Ludovic le 2026-12-15. US-8 (thème) et US-9 (zoom) ajoutées à sa demande le
> même jour ; elles ne modifient aucune décision antérieure.

### US-1 — Lire l'écran d'un coup d'œil

*En tant qu'intégrateur, je veux repérer immédiatement où je choisis mes paramètres, où je saisis, et où je
lis le résultat, afin de ne pas hésiter entre deux contrôles voisins.*

- **CA-1.1** L'écran est structuré en blocs visuellement distincts et titrés : **Moteur**, **Chiffrement**
  (opération, algorithme, mode, options, clé), **Entrée**, **Résultat**. Un bloc possède un titre lisible et
  un espacement supérieur à celui qui sépare deux champs du même bloc.
- **CA-1.2** Les libellés d'un même groupe sont alignés sur une même colonne de texte ; les contrôles
  associés forment une seconde colonne alignée. Aucun libellé n'est dessiné à la main dans une ligne
  contenant déjà un contrôle interactif (fin des compositions `Clé (N octets) :` + case à cocher).
- **CA-1.3** Un même type d'information est rendu de la même façon partout : pastilles d'état pour les
  vérifications, texte rouge pour les erreurs, texte gris secondaire pour les indications.
- **CA-1.4** La hiérarchie typographique distingue au plus trois niveaux (titre d'application, titre de bloc,
  texte courant) et reste identique entre les deux opérations.
- **CA-1.5** Le titre du panneau « RÉSULTAT » utilise exactement le même format que les titres de blocs du
  corps (majuscules, graisse forte, couleur d'accent, même corps) : il ne doit pas apparaître plus petit ni
  en couleur de texte courant.

### US-2 — Ne plus être gêné par le mode JAR quand il n'est pas utilisé

*En tant qu'utilisateur du moteur interne, je ne veux pas que les réglages JAR occupent l'écran, afin de
garder le formulaire compact.*

- **CA-2.1** En moteur Interne, aucun élément propre au JAR (chemin, bouton de sélection, bouton « Vérifier »,
  prérequis) n'est visible ; l'écran tient alors sans défilement dans la taille minimale de fenêtre.
- **CA-2.2** En moteur JAR, le détail (chemin du fichier, bouton « Choisir le JAR… », bouton « Vérifier »,
  prérequis) est replié sous un en-tête d'une seule ligne, mais l'**état** du moteur reste visible en
  permanence sous forme de pastille et de libellé court (« JAR vérifié — Java 17 », « JAR non vérifié »,
  « Java introuvable »).
- **CA-2.3** Le repli du bloc JAR n'empêche jamais de vérifier : la pastille d'état reste cliquable ou
  accompagnée d'un bouton d'action accessible sans déplier l'encart.
- **CA-2.4** Le bouton d'action principal (Chiffrer / Déchiffrer) reste visible **sans défilement** dans les
  deux moteurs, à la taille de fenêtre **par défaut**.
- **CA-2.5** L'encart de détails se replie de lui-même dès qu'une vérification **réussit** ; il se déplie
  au lancement d'une vérification, pour montrer la progression ou l'erreur.

### US-3 — Voir d'un coup d'œil si ma clé est utilisable

*En tant qu'utilisateur, je veux savoir si ma clé a la bonne taille avant de lancer l'opération, afin de ne
pas attendre un message d'erreur pour le découvrir.*

- **CA-3.1** Un indicateur de validité accompagne le champ clé, avec trois états distincts : vide,
  valide (16, 24 ou 32 octets UTF-8), invalide. Chaque état a une couleur et un libellé propres
  (« clé vide », « 16 octets — OK », « 18 octets — taille invalide »).
- **CA-3.2** Le compteur continue d'afficher des **octets** UTF-8 et non des caractères, comportement actuel
  conservé.
- **CA-3.3** L'indicateur est purement informatif : il ne bloque pas le clic sur le bouton d'action (le
  moteur et, en mode JAR, le JAR lui-même restent seuls juges de la validité de la clé). Une régression sur
  ce point est interdite.
- **CA-3.4** Le masquage de la clé reste actif par défaut, et le contrôle « Afficher » devient un bouton
  d'icône œil accessible au clavier, avec une infobulle explicite.

### US-4 — Manipuler le texte sans passer par le clavier système

*En tant qu'utilisateur, je veux coller, vider et récupérer le résultat depuis l'interface, afin d'éviter les
sélections à la souris dans des champs longs.*

- **CA-4.1** Le champ d'entrée propose les actions « Coller » et « Effacer » ; le champ de résultat propose
  « Copier » et « Effacer ». Chaque action est inactive quand elle n'a pas de sens (effacer un champ vide,
  copier un résultat vide).
- **CA-4.2** « Coller » insère le contenu du presse-papier système dans le champ d'entrée ; si le
  presse-papier est vide ou non textuel, l'état du champ est inchangé et aucun message d'erreur bloquant
  n'apparaît.
- **CA-4.3** « Copier » signale visuellement le succès (libellé ou infobulle « Copié ») pendant quelques
  secondes, sans changer le contenu du champ.
- **CA-4.4** Un bouton d'échange entrée ↔ résultat n'est **pas** requis **[Hypothèse : hors périmètre —
  ambigu entre chiffrer et déchiffrer, source de confusion]**.

### US-5 — Confort clavier

*En tant qu'utilisateur régulier, je veux lancer une opération et copier le résultat au clavier, afin de
travailler sans lâcher mes mains.*

- **CA-5.1** `Ctrl+Entrée` (et `Cmd+Entrée` sur macOS) lance l'opération courante quand une opération est
  possible ; la combinaison est sans effet pendant un calcul en cours.
- **CA-5.2** `Ctrl+Maj+C` copie le résultat non vide.
- **CA-5.3** Les raccourcis sont rappelés dans l'infobulle des boutons concernés, pas dans un écran d'aide.
- **CA-5.4** Aucun raccourci ne capture une frappe destinée à un champ de saisie : la saisie de texte dans
  les champs Entrée, Clé et Résultat conserve son comportement natif.
- **CA-5.5** `Tab` et `Maj+Tab` parcourent **tous** les éléments interactifs dans l'ordre visuel de l'écran,
  zones de saisie comprises, puis reviennent au début. Aucun bouton inactif (atténué) n'interrompt ce
  parcours, et la poignée de redimensionnement en est exclue.

### US-6 — Fenêtre qui s'adapte à mon usage

*En tant qu'utilisateur, je veux que la fenêtre garde la taille et la position de mon dernier usage, afin de
ne pas la redimensionner à chaque lancement.*

- **CA-6.1** La taille et la position de la fenêtre sont mémorisées à la fermeture et restaurées au
  lancement suivant.
- **CA-6.2** Une taille mémorisée aberrante (négative, nulle, hors de tout écran) est ignorée au profit de
  la taille par défaut ; l'application démarre toujours normalement.
- **CA-6.3** La zone « RÉSULTAT » occupe par défaut environ un tiers de la hauteur disponible (part bornée
  entre 15 % et 75 %), réglable en tirant la poignée située entre les paramètres et le résultat. Sa hauteur
  ne doit **jamais** dépendre de son propre contenu : aucune dérive ni repositionnement spontané au
  déplacement de la souris ou au redimensionnement de la fenêtre.
- **CA-6.8** Quand le contenu des paramètres grandit (dépliage du bloc JAR), la zone Résultat **cède la
  place** jusqu'à un plancher de 120 points, au lieu d'imposer un défilement pour atteindre le bouton
  d'action. Le bouton « Chiffrer » / « Déchiffrer » reste donc visible sans défiler tant que la fenêtre
  offre la place minimale.
- **CA-6.5** La taille est mémorisée même quand la position ne l'est pas (compositeur Wayland) : la fenêtre
  rouvre à la bonne taille, placée par le système.
- **CA-6.6** La taille mémorisée est indépendante du facteur de zoom : un zoom à 130 % ne fait pas
  rétrécir la fenêtre au lancement suivant.
- **CA-6.7** Taille par défaut 780 × 900, minimum 600 × 560 : les blocs MOTEUR, CHIFFREMENT, ENTRÉE et le
  bouton d'action sont visibles sans défilement au premier lancement.
- **CA-6.4** Le fichier de configuration reste en JSON lisible, dans le même dossier, et ne contient
  toujours **aucune clé de chiffrement ni texte saisi**. Un fichier au format de la version 1 (moteur et
  chemin du JAR) est lu sans perte de réglage.

### US-7 — Ne rien casser

*En tant que mainteneur, je veux que cette refonte soit strictement présentationnelle, afin qu'aucune valeur
calculée ne change.*

- **CA-7.1** Les 24 tests unitaires et les 6 tests d'intégration existants passent sans modification de
  leurs assertions.
- **CA-7.2** Les trois vecteurs de référence de `documentation/02-specifications-iteration-1.md` §4
  produisent toujours les mêmes valeurs, via l'interface et via les tests.
- **CA-7.3** `cargo fmt --check` et `cargo clippy --all-targets -- -D warnings` sont propres.
- **CA-7.4** Le libellé des boutons et des champs fonctionnels (« Chiffrer », « Déchiffrer », « Copier »,
  « Résultat ») reste identique, à l'exception des ajouts prévus ci-dessus.

### US-8 — Choisir mon thème et le retrouver

*En tant qu'utilisateur, je veux basculer l'interface en clair ou en sombre et que mon choix soit conservé,
afin de travailler dans le confort visuel correspondant à mon écran et à mon moment de la journée.*

- **CA-8.1** Le thème **sombre est appliqué par défaut** au tout premier lancement.
- **CA-8.2** Un contrôle de bascule, visible en permanence dans la barre supérieure, permet de passer de
  sombre à clair et inversement en un clic ; son libellé ou son infobulle annonce le thème vers lequel il
  bascule.
- **CA-8.3** Le choix est écrit sur disque immédiatement et restauré au lancement suivant, y compris après
  une fermeture brutale de l'application (écriture atomique existante réutilisée).
- **CA-8.4** Le basculement n'altère ni les champs saisis, ni la clé, ni le résultat affiché, ni le moteur,
  ni le facteur de zoom courant.
- **CA-8.5** Les deux thèmes conservent les contrastes prévus par les critères de US-1 : titres de blocs,
  textes secondaires, pastilles d'état et messages d'erreur restent lisibles et distinguables dans les deux.
  Les pastilles dessinent leur point, elles ne s'appuient pas sur un caractère absent de la police font.
- **CA-8.6** Le thème est une préférence **fixe** (jamais un suivi automatique du thème du système), un
  basculement manuel étant la seule façon d'en changer.

### US-9 — Ajuster la taille d'affichage

*En tant qu'utilisateur, je veux agrandir ou réduire toute l'interface et revenir à 100 %, afin de lire
confortablement sur un écran dense ou un écran éloigné.*

- **CA-9.1** Trois contrôles sont visibles en permanence dans la barre supérieure : réduire, valeur courante
  exprimée en pourcentage (ex. `100 %`), agrandir. Cliquer sur le pourcentage remet le zoom à 100 %.
- **CA-9.2** Le zoom s'applique à l'ensemble de l'interface (textes, champs, boutons), pas seulement aux
  polices.
- **CA-9.3** Le facteur de zoom est borné à l'intervalle 20 % – 500 % et avance par pas de 10 points de
  pourcentage ; les contrôles sont inactifs aux bornes.
- **CA-9.4** Le facteur de zoom est mémorisé et restauré au lancement suivant ; une valeur mémorisée hors
  bornes ou non numérique est ramenée dans l'intervalle, sans avertissement bloquant.
- **CA-9.5** Les raccourcis natifs de l'outil (`Ctrl`/`Cmd` + `+`, `-`, `0`) restent fonctionnels et
  modifient le même facteur que les boutons — une seule source de vérité, pas deux zooms concurrents.
- **CA-9.6** Le redimensionnement de la fenêtre reste fluide : la mise en page suit la largeur disponible
  (champs et champs multilignes en pleine largeur, résultat extensible), sans débordement horizontal à
  20 % ni à 500 %.

### US-10 — Reconnaître la fenêtre dans le système

*En tant qu'utilisateur, je veux identifier l'application dans le sélecteur de tâches, afin de la
distinguer des autres fenêtres quand plusieurs sont ouvertes.*

Demandée le 2026-12-15, après constat dans le sélecteur Alt+Tab : application affichée comme « inconnu »,
sans icône.

- **CA-10.1** La fenêtre porte une icône dès le lancement ; l'icône embarquée est identique dans les trois
  archives publiées (aucun fichier externe à installer).
- **CA-10.2** L'application déclare une identité stable (`encrypt-decryptR`) au gestionnaire de fenêtres :
  le sélecteur de tâches affiche ce nom et non plus « inconnu ».
- **CA-10.3** Un fichier `.desktop` est fourni dans le dépôt pour une installation sur le bureau Linux,
  avec `StartupWMClass` identique à l'identité déclarée, afin que la fenêtre soit rattachée à l'entrée.
- **CA-10.4** Si l'image embarquée ne se décode pas, l'application démarre normalement avec l'icône par
  défaut du système : aucune erreur bloquante.
- **CA-10.6** Le titre de la fenêtre système, le titre affiché dans l'application et le nom déclaré au
  gestionnaire de fenêtres sont identiques : `encrypt-decryptR`. Le logo (même image que l'icône) est
  affiché à gauche du titre dans la barre supérieure.
- **CA-10.5** L'icône applicative du bundle macOS (`.icns`/`CFBundleIconFile`) et la ressource d'exécutable
  Windows restent **hors périmètre** de cette itération : elles exigent une fabrication d'icônes par
  plateforme dans la chaîne de build.

### US-11 — Retrouver mes options de format au lancement

*En tant qu'utilisateur, je veux que les cases « Format Mule » (enrobage `![...]`) et « Random IV » gardent
leur état d'un lancement à l'autre, afin de ne pas les recorriger à chaque ouverture.*

- **CA-11.1** L'état des deux cases est écrit dans le fichier de configuration dès qu'il change, et
  restauré au lancement (valeurs par défaut : Format Mule coché, Random IV décoché).
- **CA-11.2** Un fichier de configuration antérieur, sans ces champs, reste lisible : les valeurs par défaut
  s'appliquent.
- **CA-11.3** La clé, le texte saisi et le résultat ne sont **jamais** enregistrés.

## 3. Cas limites et comportements attendus

- Fenêtre réduite à sa taille minimale, en mode JAR déplié → défilement vertical possible, bouton d'action
  jamais inaccessible.
- Résultat très long (plusieurs kilooctets) → le champ de résultat défile, la mise en page ne s'élargit pas.
- Message d'erreur long (sortie brute de Java) → retour à la ligne dans un encart dédié, largeur de fenêtre
  respectée, pas de débordement horizontal.
- Changement de moteur pendant une vérification en cours → l'état affiché reste cohérent (aucune pastille
  verte héritée d'un moteur abandonné).
- Configuration illisible ou version inconnue → réglages par défaut, taille de fenêtre par défaut,
  avertissement non bloquant (comportement actuel conservé).
- Zoom à 500 % sur la taille minimale de fenêtre → défilement vertical et horizontal maîtrisé, bouton
  d'action toujours atteignable, aucun texte tronqué dans les champs.
- Zoom et taille de fenêtre mémorisés simultanément → l'application rouvre à la taille demandée et au
  facteur de zoom demandé, sans dépasser les bornes de l'écran.
- Basculement de thème pendant un calcul en cours → le calcul continue, le résultat s'affiche normalement
  dans le nouveau thème.

## 4. Hors périmètre

- Toute modification de `crypto.rs`, de `jar.rs` ou des règles de calcul.
- Ajout d'algorithmes (Blowfish, ECB, CFB, OFB) ou de traitements de fichiers (`file`, `file-level`).
- Historique des opérations, multi-valeurs, onglets, presse-papier persistant.
- Suivi automatique du thème système : **écarté**, le thème est un choix manuel mémorisé (US-8).
- Choix de la police, des couleurs d'accent ou d'un thème tiers : deux thèmes seulement.
- Mise en page à deux colonnes : **écartée**, colonne unique validée.
- Toute modification de version, de tag ou du miroir GitHub : après validation seulement.

## 5. Limites connues à documenter

- Le dialogue de sélection de fichier reste celui d'egui (limite L-13 de l'itération 2), toujours non natif
  sous Linux.
- La mise en page est contrainte par egui : pas de marges CSS, pas d'animations élaborées ; le rendu final
  peut différer légèrement entre les trois systèmes.
- Le zoom agrandit l'interface, mais la fenêtre ne s'ajuste pas automatiquement : à fort facteur, le
  contenu défile au lieu de tout tenir à l'écran.
- La capture d'écran de recette est produite par l'utilisateur : la machine de développement n'a pas de
  serveur d'affichage.

## 6. Questions ouvertes (à trancher avant `design.md`)

Tranchées le 2026-12-15 avec Ludovic :

1. **Format d'écran** : colonne unique réorganisée — retenu ; deux colonnes écartées.
2. **Direction esthétique** : sobre, proche du rendu actuel, simplement mieux agencé — retenu.
3. **Thème** : bascule manuelle clair/sombre, **sombre par défaut**, choix mémorisé (US-8) — retenu ;
   suivi du système écarté.
4. **Zoom** : boutons − / % / + avec retour à 100 % par clic, mémoire du facteur (US-9) — retenu, en plus
   de la fluidité du redimensionnement.
5. Les **[Hypothèse]** du §2 et du §3 sont validées (colonne unique, pas de bouton d'échange
   entrée ↔ résultat, indicateur de clé non bloquant).

