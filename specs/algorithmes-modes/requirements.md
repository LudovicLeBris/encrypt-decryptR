# Itération 4 — Autres algorithmes et modes de chiffrement

> Exigences fonctionnelles **soumises à validation** (rédigées le 2026-12-22). Aucun code avant accord
> explicite (`design.md` puis `tasks.md`). Les points marqués **[Hypothèse]** sont des choix par défaut,
> réversibles tant que `design.md` n'est pas validé.

## 1. Objectif et contexte

L'interface ne propose aujourd'hui qu'un seul algorithme (**AES**) et un seul mode (**CBC**) : les deux
listes déroulantes n'ont qu'une entrée (`src/crypto.rs` : `Algorithm`, `CipherMode` ; `src/main.rs` :
`cipher_section`). Or le `secure-properties-tool.jar` officiel accepte, outre AES, les algorithmes
symétriques **Blowfish**, **DES**, **DESede** et **RC2**, et les modes **CBC**, **CFB**, **ECB**, **OFB** et
**GCM** (énumérations `EncryptionAlgorithm` et `EncryptionMode` relevées dans le JAR livré,
`mule-encryption` 1.9.7). Un intégrateur qui reprend un projet Mule configuré avec Blowfish/CBC ou AES/CFB
ne peut aujourd'hui ni chiffrer ni déchiffrer ces valeurs dans l'outil.

L'objectif est d'exposer ces algorithmes et modes **dans les deux moteurs** (interne et JAR), avec les
mêmes garanties qu'aujourd'hui : sortie compatible octet pour octet avec Mule, indicateur de clé adapté,
messages d'erreur explicites, aucun plantage. Le périmètre est limité aux algorithmes symétriques garantis
par la JVM standard ; tout ce qui exige un provider JCE externe reste dehors.

## 2. Récits utilisateur et critères d'acceptation

### US-1 — Choisir parmi les algorithmes symétriques supportés

*En tant qu'intégrateur MuleSoft, je veux choisir Blowfish, DES, DESede ou RC2 en plus d'AES, afin de
manipuler les valeurs d'un projet configuré avec l'un de ces algorithmes.*

- **CA-1.1** La liste « Algorithme » propose exactement cinq entrées : `AES` (défaut), `Blowfish`, `DES`,
  `DESede`, `RC2`. Les noms affichés sont ceux du JAR (`DESede` compris), sans mise en majuscules
  automatique.
- **CA-1.2** Pour chaque algorithme, le chiffrement d'un texte connu avec une clé connue produit
  exactement le Base64 rendu par le JAR officiel pour le même algorithme, le même mode et la même clé —
  vérifié par des vecteurs générés par le JAR (§ US-5).
- **CA-1.3** Le choix de l'algorithme est conservé (ou ramené au défaut) de façon cohérente quand
  l'utilisateur change d'algorithme : cf. US-2 CA-2.3. L'opération, la clé, le texte saisi et les autres
  options restent inchangés lors d'un changement d'algorithme.
- **CA-1.4** Les algorithmes exigeant un provider JCE externe (Camellia, CAST5, CAST6, Noekeon, Rijndael,
  SEED, Serpent, Skipjack, TEA, Twofish, XTEA, RC5, RC6) et `RSA` ne figurent pas dans la liste.

### US-2 — Choisir parmi les modes supportés, sans combinaison invalide

*En tant qu'intégrateur, je veux choisir le mode utilisé par Mule (CBC, CFB, ECB, OFB, GCM), afin de
reproduire exactement la configuration du projet, sans pouvoir sélectionner un couple algorithme/mode que
le JAR refuserait.*

- **CA-2.1** La liste « Mode » propose `CBC` (défaut), `CFB`, `ECB`, `OFB` et, **uniquement quand
  l'algorithme sélectionné est AES**, `GCM`.
- **CA-2.2** Pour les algorithmes `Blowfish`, `DES`, `DESede` et `RC2`, `GCM` n'est ni affiché ni
  sélectionnable : le JAR n'accepte GCM qu'avec AES (contrainte de `SymmetricEncrypterBuilder`).
- **CA-2.3** Si l'utilisateur est sur `AES` + `GCM` puis choisit un autre algorithme, le mode bascule
  automatiquement sur `CBC` ; aucune combinaison invalide ne peut être lancée. Le changement d'algorithme
  qui ne rend pas le mode courant invalide le conserve.
- **CA-2.4** La paire algorithme/mode sélectionnée est transmise telle quelle au moteur JAR sous la forme
  des noms d'énumération Java attendus (`AES`, `Blowfish`, `DES`, `DESede`, `RC2` ;
  `CBC`, `CFB`, `ECB`, `OFB`, `GCM`), sensibles à la casse.
- **CA-2.5** Un JAR plus ancien qui refuserait un couple pourtant proposé (par exemple `GCM`) produit une
  erreur explicite reprenant la sortie du JAR ; jamais un résultat vide ni un double enrobage.

### US-3 — Comportement de l'IV selon le mode

*En tant qu'intégrateur, je veux que la génération et l'extraction de l'IV suivent les règles exactes de
Mule pour chaque mode, afin que mes valeurs soient interchangeables avec le runtime.*

- **CA-3.1** Pour `CBC`, `CFB` et `OFB` : sans Random IV, l'IV est constitué des **premiers octets de la
  clé, à hauteur de la taille de bloc de l'algorithme** (16 octets pour AES ; 8 octets pour Blowfish,
  DES, DESede et RC2) et n'est pas inclus dans la sortie. Avec Random IV, un IV de cette même taille est
  tiré aléatoirement puis **préfixé** au texte chiffré avant encodage Base64 ; au déchiffrement, les
  premiers octets de même taille sont retirés pour servir d'IV.
- **CA-3.2** Pour `ECB` : aucun IV n'est utilisé, ni au chiffrement ni au déchiffrement ; la case
  « Random IV » est affichée **désactivée** (grisée) et son état est ignoré pour ce mode. Le fait de la
  cocher avant de passer en ECB n'est pas perdu : elle redevient active avec son état antérieur si
  l'utilisateur revient à un autre mode.
- **CA-3.3** Pour `GCM` : la case « Random IV » est **forcée cochée et désactivée**. Le chiffrement tire
  un nonce aléatoire de **12 octets**, utilise un tag d'authentification de **128 bits** et produit
  `Base64(nonce || chiffré || tag)` — format attendu par `GcmEncrypter` du JAR (taille minimale
  28 octets, nonce 12 + tag 16). Le déchiffrement retire les 12 premiers octets comme nonce et vérifie le
  tag ; une valeur altérée ou tronquée produit une erreur d'authentification explicite, jamais un texte
  partiel.
- **CA-3.4** Un mode `GCM` avec `use_random_iv = false` ne peut pas être lancé depuis l'interface ; si un
  appel programmatique (test, API interne) le tente, le moteur retourne une erreur claire au lieu de
  chiffrer sans nonce.
- **CA-3.5** Les modes `CFB` et `OFB` appliquent le même remplissage PKCS#5/PKCS#7 que le JAR
  (`<ALGO>/<MODE>/PKCS5Padding`) : la sortie est un multiple de la taille de bloc, y compris pour un texte
  vide ou dont la longueur est déjà un multiple de la taille de bloc.
- **CA-3.6** Les règles ci-dessus valent à l'identique pour les deux moteurs : le moteur interne produit
  les mêmes octets que le JAR, et le moteur JAR transmet `--use-random-iv` selon la même règle.

### US-4 — Indicateur de clé et aide adaptés à l'algorithme

*En tant qu'utilisateur, je veux savoir si ma clé a la taille attendue pour l'algorithme choisi, afin de ne
pas le découvrir par un message d'erreur.*

- **CA-4.1** L'indication « Clé (N octets) » comptabilise toujours des octets UTF-8. Les tailles jugées
  valides dépendent de l'algorithme choisi, selon le tableau ci-dessous **(bornes confirmées contre le
  JAR lors de la recette)** :

  | Algorithme | Tailles de clé acceptées (octets) | Taille de bloc | IV (hors GCM) |
  |---|---|---|---|
  | AES | 16, 24, 32 | 16 | 16 |
  | Blowfish | 4 à 56 | 8 | 8 |
  | DES | 8 | 8 | 8 |
  | DESede | 24 | 8 | 8 |
  | RC2 | 5 à 128 | 8 | 8 |

  *Écart connu : le JAR accepte aussi les clés Blowfish de 1 à 3 octets (provider interne), que le moteur
  interne refuse (minimum 4 octets imposé par la bibliothèque RustCrypto) ; le mode JAR reste disponible
  pour ces clés.*

- **CA-4.2** Le texte d'aide du champ clé vide s'adapte à l'algorithme : « 16, 24 ou 32 caractères pour
  AES » pour AES, « 8 caractères pour DES », « 24 caractères pour DESede », « 4 à 56 caractères pour
  Blowfish », « 5 à 128 caractères pour RC2 » (formulations à figer en design).
- **CA-4.3** L'indicateur reste **purement informatif** : il ne bloque jamais le lancement de l'opération.
  Le moteur interne ou, en mode JAR, le JAR lui-même restent seuls juges de la validité de la clé.
- **CA-4.4** L'IV dérivé de la clé est `Arrays.copyOf(clé, taille de bloc)` : premiers octets de la clé,
  complétés par des zéros si la clé est plus courte qu'un bloc. Une clé valide pour l'algorithme mais plus
  courte qu'un bloc (RC2 5 à 7 octets en CBC, CFB ou OFB sans Random IV) n'est donc **pas** refusée : elle
  produit le même résultat que le JAR. *(Corrigé après recette contre le JAR : l'hypothèse initiale d'une
  erreur explicite était fausse.)*
- **CA-4.5** La mention « AES » codée en dur dans les libellés actuels (« pour AES », messages d'erreur
  « La clé AES doit faire… ») est remplacée par un libellé/message paramétré par l'algorithme.

### US-5 — Parité octet pour octet avec le JAR sur toutes les combinaisons

*En tant que mainteneur, je veux la preuve automatisée que chaque couple proposé donne exactement le même
résultat que le JAR officiel, afin qu'aucun mode ne soit livré « à peu près compatible ».*

- **CA-5.1** Les 21 combinaisons valides (AES × 5 modes ; Blowfish, DES, DESede, RC2 × 4 modes) sont
  couvertes par au moins un vecteur de référence chacune : clé connue, texte connu, Base64 attendu généré
  par le JAR officiel. Les vecteurs GCM sont vérifiés par déchiffrement (nonce aléatoire : le chiffré
  diffère à chaque appel, le déchiffrement doit restituer le clair et le format respecter nonce 12 +
  tag 16).
- **CA-5.2** Pour chaque combinaison, le déchiffrement d'un vecteur produit le texte d'origine, accents
  et UTF-8 multi-octets compris.
- **CA-5.3** Un test exécuté en CI, sans JVM, rejoue les vecteurs sur le moteur interne ; un test
  conditionnel (recette `PATH=… MULESOFT_JAR=… cargo test`) vérifie en plus la parité directe interne /
  JAR et se désactive proprement sans JVM ni JAR.
- **CA-5.4** La recette de génération des vecteurs est documentée (commande et version du JAR utilisée),
  comme pour les trois vecteurs AES/CBC existants.

### US-6 — Diagnostiquer les erreurs propres aux nouveaux modes et algorithmes

*En tant qu'utilisateur, je veux un message clair quand une clé, une valeur ou une combinaison ne convient
pas, sans que l'application panique ni n'affiche de résultat périmé.*

- **CA-6.1** Messages distincts et traduisibles (clés de message, voir itération langue) au minimum pour :
  longueur de clé invalide pour l'algorithme choisi (avec longueur reçue et attendue) ; clé trop courte
  pour l'IV dérivé ; Base64 invalide ; données trop courtes pour contenir IV/nonce ; échec
  d'authentification GCM ; échec de déchiffrement (mauvaise clé, mauvais mode ou mauvaise option Random
  IV) ; combinaison non prise en charge ; rejet du JAR (sortie brute restituée).
- **CA-6.2** En cas d'erreur, le champ « Résultat » est vidé ; les saisies (clé, texte, options) sont
  conservées.
- **CA-6.3** Aucune entrée ne provoque de panique : les cas limite du § 3 retournent tous `Err`.

### US-7 — Non-régression de l'existant

- **CA-7.1** Les valeurs par défaut au lancement restent `AES` + `CBC`, Random IV décoché.
- **CA-7.2** Les trois vecteurs de référence AES/CBC de `documentation/02-specifications-iteration-1.md` §4
  passent sans modification, dans les deux moteurs.
- **CA-7.3** L'enrobage `![...]` et son retrait automatique au déchiffrement fonctionnent pour tous les
  algorithmes et modes.
- **CA-7.4** L'interface reste utilisable au clavier : l'ordre de tabulation inclut les deux nouvelles
  listes sans régression des tests existants.
- **CA-7.5** Le fichier de configuration reste lisible (aucune clé, aucun texte saisi) ; son schéma n'est
  pas modifié par cette itération.

## 3. Cas limites et comportements attendus

- Clé vide ou texte vide → mêmes erreurs qu'aujourd'hui.
- Clé accentuée → comptée et utilisée en octets UTF-8, comme aujourd'hui.
- Clé de longueur valide pour AES mais invalide pour DES (ex. 16 octets sur DES) → erreur propre à
  l'algorithme, indicateur en « taille invalide ».
- Blowfish/RC2 avec une clé dans la plage autorisée mais hors des tailles usuelles (ex. Blowfish 32
  octets) → acceptée si le JAR l'accepte ; le test de recette tranche.
- Chiffré GCM tronqué (< 28 octets), nonce modifié, tag modifié, chiffré altéré d'un bit → erreur
  d'authentification, aucun texte partiel.
- `GCM` sélectionné avec `use_random_iv` absent avant l'UI (état d'une config ou d'un appel direct) →
  refus explicite.
- Mode `ECB` avec la case Random IV restée cochée → ignorée, sortie identique à Random IV décoché.
- Valeur Base64 avec espaces/retours autour ou enrobage `![...]` → traitée comme aujourd'hui.
- Passage d'un algorithme à l'autre sur un résultat déjà affiché → le résultat précédent reste affiché
  jusqu'à la prochaine action (comportement actuel conservé).
- Texte de plusieurs kilooctets → accepté ; seules les limites de l'algorithme (taille de bloc, SHA/GCM
  pour les très gros volumes) s'appliquent.
- En mode JAR, le JAR accepte des clés hors tableau pour certains algorithmes (ex. Blowfish) → le moteur
  JAR reste juge, l'indicateur n'est qu'indicatif.

## 4. Hors périmètre

- `RSA` (clé PEM, remplissage PKCS#1, UI et modèle de clé différents).
- Les algorithmes exigeant un provider JCE externe (Camellia, CAST5, CAST6, Noekeon, Rijndael, SEED,
  Serpent, Skipjack, TEA, Twofish, XTEA, RC5, RC6).
- Les modes `GCM` pour un algorithme autre qu'AES.
- Les types `file` et `file-level` du JAR (chiffrement de fichiers `.properties` / `.yaml`).
- La détection automatique des paramètres d'une valeur chiffrée (essai des combinaisons au déchiffrement).
- La mémorisation du couple algorithme/mode entre deux lancements **[Hypothèse : non retenu dans cette
  itération — `config.json` inchangé ; à décider plus tard]**.
- Toute modification du README, de la documentation utilisateur et des captures d'écran dans un autre
  but que la mise à jour factuelle des fonctionnalités (hors code de l'itération).
- Toute publication (tag, release) avant validation explicite.

## 5. Limites connues à documenter

- Les modes CFB et OFB avec remplissage PKCS#5 sont une spécificité de MuleSoft : un autre outil
  (OpenSSL, par exemple) ne produit pas les mêmes octets sans cette même combinaison.
- GCM est authentifié mais Mule n'impose pas de format de tag autre que 128 bits ; une valeur Mule
  produite avec un autre tag n'est pas supportée.
- Les algorithmes legacy (DES, RC2, Blowfish, DESede) sont cryptographiquement obsolètes : l'outil
  reproduit le comportement de Mule, il ne les recommande pas. Avertissement à afficher dans l'interface
  ou la documentation **[Hypothèse : mention dans l'aide/les infobulles, pas de blocage]**.
- En mode JAR, les messages d'erreur du JAR restent en anglais (déjà documenté).

## 6. Questions tranchées (2026-12-23) et point restant

1. **Bornes de longueur de clé** : le tableau de US-4 reste une hypothèse ; il sera figé lors de la
   génération des vecteurs de référence par le JAR officiel (recette documentée), pas avant.
2. **Persistance algo/mode** : **non** — le lancement reste sur `AES` + `CBC` ; `config.json` n'est pas
   modifié par cette itération.
3. **Ordre des listes** : celui des énumérations du JAR — AES, Blowfish, DES, DESede, RC2 ; CBC, CFB,
   ECB, OFB, GCM.
4. **Libellés et messages** : écrits directement sous forme de clés i18n, car l'itération langue est
   livrée avant (décision du 2026-12-23).
