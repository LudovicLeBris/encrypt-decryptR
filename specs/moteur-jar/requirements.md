# Itération 2 — Moteur « JAR MuleSoft »

> Exigences fonctionnelles **soumises à validation**. Le code ne commence qu'après accord explicite
> (`design.md` puis `tasks.md`). Les points marqués **[Hypothèse]** sont des choix par défaut proposés
> faute de réponse ; ils sont réversibles tant que `design.md` n'est pas validé.

## 1. Objectif et contexte

L'outil produit aujourd'hui ses valeurs avec une implémentation Rust reproduisant l'algorithme MuleSoft
(`src/crypto.rs`). Un intégrateur qui doit **garantir** la conformité de l'outil officiel sur un projet
donné — autre version de Mule, autre algorithme, cas limite inconnu — n'a aucun moyen de le faire depuis
l'interface. L'itération 2 ajoute un second moteur : l'exécution du `secure-properties-tool.jar` officiel
via une JVM locale, choisi par l'utilisateur, et mémorisé entre deux lancements.

Le moteur est un **détail d'implémentation pour l'interface** : une fois le moteur choisi, l'opération, les
options et le résultat s'affichent exactement comme aujourd'hui.

## 2. Récits utilisateur et critères d'acceptation

### US-1 — Choisir le moteur de calcul

*En tant qu'intégrateur, je veux choisir entre le calcul interne et le JAR officiel MuleSoft, afin de
pouvoir recouper le résultat avec l'outil de référence quand j'en ai besoin.*

- **CA-1.1** Un sélecteur « Moteur » à deux états (Interne / JAR MuleSoft) est visible en permanence en
  haut de la fenêtre ; le défaut au tout premier lancement est **Interne**.
- **CA-1.2** Le changement de moteur ne modifie ni l'opération, ni la clé, ni le texte saisi, ni les
  options (Random IV, Format Mule) déjà positionnés.
- **CA-1.3** Le libellé des champs, du bouton d'action et du champ « Résultat » est identique quel que
  soit le moteur : l'utilisateur ne voit qu'une différence, l'encart de prérequis de US-5.
- **CA-1.4** Le moteur s'applique aux deux opérations (chiffrement et déchiffrement).

### US-2 — Sélectionner et mémoriser le JAR

*En tant qu'intégrateur, je veux désigner une fois le fichier JAR de MuleSoft et le retrouver ensuite,
afin de ne pas le rechercher à chaque lancement.*

- **CA-2.1** En mode JAR, un bouton « Choisir le JAR… » ouvre un sélecteur de fichiers filtré sur `*.jar` ;
  le chemin retenu s'affiche dans un champ en lecture seule.
- **CA-2.2** Le chemin est écrit sur disque immédiatement après sélection ; après fermeture et
  réouverture de l'application, le champ est de nouveau renseigné et le moteur JAR est utilisable sans
  nouvelle sélection.
- **CA-2.3** Le fichier de configuration vit dans le dossier de configuration standard du système
  (`~/.config/encrypt-decryptR/config.json` sous Linux, `%APPDATA%\encrypt-decryptR\config.json` sous
  Windows, `~/Library/Application Support/encrypt-decryptR/config.json` sous macOS), en JSON lisible.
  Il ne contient **aucune clé de chiffrement**, seulement le chemin et le moteur.
- **CA-2.4** Si le chemin mémorisé n'existe plus ou n'est plus un fichier, l'application démarre
  normalement, affiche le chemin tel que mémorisé accompagné du message
  « Fichier JAR introuvable : <chemin> » et refuse l'opération tant qu'un fichier valide n'a pas été
  choisi. Aucun plantage, aucune suppression silencieuse du réglage.
- **CA-2.5** Une sélection de fichier annulée par l'utilisateur laisse le réglage précédent intact.

### US-3 — Chiffrer via le JAR

*En tant qu'intégrateur, je veux chiffrer une valeur avec le JAR officiel, afin de produire une valeur
dont je suis certain qu'elle est acceptée par le runtime Mule du projet.*

- **CA-3.1** Étant donné un JAR valide, `java` disponible, une clé de 16, 24 ou 32 octets et un texte non
  vide, quand je clique sur « Chiffrer », alors le champ « Résultat » contient la valeur produite par le
  JAR, encadrée de `![...]` si la case « Format Mule » est cochée, nue sinon.
- **CA-3.2** L'option Random IV cochée est transmise au JAR (`--use-random-iv`).
- **CA-3.3** L'algorithme et le mode sélectionnés dans l'interface sont transmis au JAR ; un algorithme
  non supporté par le JAR produit une erreur remontée à l'utilisateur, jamais un résultat vide.
- **CA-3.4** Toute enveloppe `![...]` éventuellement produite par le JAR est normalisée : le résultat
  affiché ne contient jamais de double enrobage (`![[...]]`).

### US-4 — Déchiffrer via le JAR

*En tant qu'intégrateur, je veux déchiffrer avec le JAR officiel une valeur rencontrée dans un fichier de
configuration, afin de vérifier ce que le runtime lira réellement.*

- **CA-4.1** Une valeur collée **avec** son enrobage `![...]` est acceptée, sans manipulation préalable
  (même tolérance qu'au moteur interne : `trim()` puis retrait de l'enrobage).
- **CA-4.2** Le texte en clair est restitué tel quel, accents et UTF-8 multi-octets compris.
- **CA-4.3** Une clé erronée produit un message explicite (voir US-6), et non un texte partiel.

### US-5 — Connaître les prérequis et diagnostiquer

*En tant qu'utilisateur du mode JAR, je veux savoir ce qu'il me faut et pourquoi ça échoue, afin de ne pas
chercher à l'aveugle.*

- **CA-5.1** En mode JAR, un encart de prérequis affiche en clair, sans clic : Java doit être installé
  **et présent dans le `PATH`** (Java 17 recommandé, Java 8 minimum accepté par le `secure-properties-tool.jar`
  historique, tandis que `secure-properties-tool-j17.jar` exige Java 17) ; le fichier choisi doit être le
  JAR officiel MuleSoft, pas une archive quelconque ni une version d'une autre branche.
- **CA-5.2** Un bouton « Vérifier » exécute un contrôle réel et affiche son verdict : présence de `java`,
  version détectée, capacité du JAR à démarrer. Les trois issues sont distinguées : Java absent, JAR
  invalide, tout est bon (avec la version de Java affichée).
- **CA-5.3** Aucune opération n'est lancée tant que ce contrôle n'a pas réussi au moins une fois dans la
  session ; en cas d'échec, le message nomme la cause (« Java introuvable dans le PATH », « Le fichier
  n'est pas un JAR MuleSoft exploitable »).
- **CA-5.4** En cas d'échec d'une opération, la sortie brute de Java est restituée à l'utilisateur
  (stdout/stderr) en plus du message français, sans être tronquée à un seul caractère ni masquée.

### US-6 — Obtenir des erreurs explicites

*En tant qu'utilisateur, je veux comprendre pourquoi le mode JAR échoue, et ne jamais recevoir un résultat
périmé.*

- **CA-6.1** Les cas suivants produisent chacun un message distinct : Java absent du `PATH` ; JAR
  introuvable ; JAR qui ne démarre pas (`Main-Class` absente ou erreur JVM) ; JAR sortant en code ≠ 0 ;
  JAR ne rendant aucune valeur exploitable ; délai d'exécution dépassé.
- **CA-6.2** En cas d'erreur, le champ « Résultat » est vidé (même règle qu'au moteur interne) et le
  message est affiché en rouge sous le bouton d'action.
- **CA-6.3** Un JAR qui ne rend pas la main est interrompu au bout de 15 secondes ; l'application reste
  réactive (aucun gel de la fenêtre pendant l'exécution).

### US-7 — Garantir l'équivalence des deux moteurs

*En tant que mainteneur, je veux une preuve automatisée que les deux moteurs produisent les mêmes valeurs,
afin qu'un écart soit détecté avant livraison.*

- **CA-7.1** Les trois vecteurs de référence de `documentation/02-specifications-iteration-1.md` §4,
  rejoués via le JAR, donnent exactement le même Base64 qu'au moteur interne.
- **CA-7.2** Le déchiffrement JAR de ces trois valeurs restitue le texte d'origine.
- **CA-7.3** Le round-trip chiffrer/déchiffrer via le JAR fonctionne avec et sans `--use-random-iv`.
- **CA-7.4** Ces vérifications sont exécutables par une commande documentée, et se désactivent proprement
  (test ignoré, pas en échec) sur une machine sans JVM ou sans JAR.

## 3. Cas limites et comportements attendus

- Chemin de JAR contenant des espaces ou des caractères non ASCII → transmis sans réinterprétation par un
  shell (lancement direct du processus, jamais via `sh -c`).
- Valeur à chiffrer contenant des espaces, des guillemets ou des caractères `!` → transmise intacte.
- Valeur de plusieurs kilooctets → acceptée, la limite étant celle du JAR.
- Deux clics rapides sur le bouton d'action → une seule exécution en cours, le bouton est inactif pendant
  le calcul.
- Configuration corrompue ou illisible → moteur Interne par défaut, avertissement non bloquant, fichier
  réécrit à la prochaine modification.
- Passage JAR → Interne avec une opération déjà affichée : le résultat précédent reste affiché jusqu'à la
  prochaine action ; il n'est pas recalculé automatiquement.

## 4. Hors périmètre

- Les opérations `file` et `file-level` du JAR (traitement de fichiers `.properties` / `.yaml` entiers).
- L'encapsulation de la JVM ou l'appel des classes Java depuis Rust (JNI, `jni` crate) : seul le lancement
  du processus `java` est retenu.
- La détection automatique du JAR dans les dossiers d'Anypoint Studio **[Hypothèse : non retenu, choix
  manuel uniquement, YAML/config extensible plus tard]**.
- La mémorisation du dernier moteur utilisé au démarrage **[Hypothèse : oui, mémorisé avec le chemin —
  l'outil rouvre dans le moteur du dernier usage]**.
- La bascule automatique vers le moteur interne quand le JAR échoue **[Hypothèse : non — message explicite
  et opération refusée, aucune substitution silencieuse]**.
- Toute modification des releases (version, tag, binaires publiés sur le miroir GitHub) : elle
  n'intervient qu'après validation explicite de la fonctionnalité.

## 5. Limites connues à documenter

- La clé transite en argument de ligne de commande : elle est visible dans la table des processus
  (`ps`) pendant la fraction de seconde que dure l'exécution. Le JAR officiel n'offre pas d'entrée
  standard pour la clé.
- La vitesse dépend de la JVM : environ 0,3 à 1 s par opération, contre quelques microsecondes en interne.
- Le mode JAR exige un environnement Java fonctionnel sur le poste, ce que le mode interne évite.
- Les messages d'erreur du JAR sont en anglais ; ils sont restitués bruts, accompagnés d'un message
  français.

## 6. Questions ouvertes (à trancher avant `design.md`)

1. **Vérification réelle** : aucune JVM n'est installée sur la machine de développement. Un JRE 17 portable
   (Temurin, archive extraite dans `~/.hermes/tools`, sans `apt` ni root) peut-il être téléchargé pour
   exécuter les tests de US-7 ? Sans cela, l'implémentation serait livrée non exécutée.
2. Les hypothèses marquées **[Hypothèse]** au §2 et au §4 sont-elles validées ?
3. Faut-il exposer dès cette itération un bouton « comparer les deux moteurs » (exécution interne + JAR et
   signalement d'un écart), ou ce contrôle reste-t-il dans les tests automatisés ?
