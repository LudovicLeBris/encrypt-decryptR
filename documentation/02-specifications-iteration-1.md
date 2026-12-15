# 02 — Spécification de l'itération 1

> **Suite :** l'itération 2 ajoute un second moteur de calcul (JAR officiel MuleSoft, voir
> [`04-moteur-jar.md`](04-moteur-jar.md)) et l'itération 3 retravaille l'interface (thème, zoom,
> raccourcis, mémoire de fenêtre, voir [`05-interface.md`](05-interface.md)). Le contenu ci-dessous décrit
> l'itération 1 telle que livrée ; les règles de calcul qu'elle spécifie sont inchangées.

> Spécification **rétro-documentée** : elle décrit ce qui a été effectivement implémenté et livré dans
> `src/main.rs` (interface) et `src/crypto.rs` (crypto). Elle sert de référence de comportement pour la
> suite, pas d'intention initiale.

## 1. Vue d'ensemble

Application de bureau native, une seule fenêtre, sans état persistant :

- titre de fenêtre : `MuleSoft Secure Properties` ;
- taille initiale 520 × 440, taille minimale 420 × 380 ;
- aucune entrée/sortie fichier, aucun accès réseau, aucun stockage : tout se passe en mémoire,
  le temps de l'opération.

Pile technique : Rust (édition 2021), `eframe`/`egui` 0.29 pour l'interface, `aes` 0.8 + `cbc` 0.1
pour la cryptographie, `base64` 0.22, `rand` 0.8.

## 2. Récits utilisateur et critères d'acceptation

### US-1 — Chiffrer une valeur

*En tant qu'intégrateur MuleSoft, je veux chiffrer une valeur en clair avec une clé, afin de la coller
dans un fichier de configuration Mule.*

- **CA-1.1** Étant donné une clé de 16, 24 ou 32 octets et un texte en clair non vide, quand je clique
  sur « Chiffrer », alors le champ « Résultat » contient la valeur chiffrée en Base64 standard.
- **CA-1.2** Étant donné la case « Format Mule ![...] » cochée (état par défaut), quand le chiffrement
  réussit, alors le résultat est encadré : `![<base64>]`.
- **CA-1.3** Étant donné la case décochée, alors le résultat est le Base64 seul.
- **CA-1.4** Le résultat est celui de l'algorithme attendu par l'outil officiel MuleSoft pour la même clé,
  le même texte et les mêmes options — vérifié contre OpenSSL, voir §4.

### US-2 — Déchiffrer une valeur

*En tant qu'intégrateur, je veux déchiffrer une valeur rencontrée dans un fichier de configuration,
afin de la relire en clair.*

- **CA-2.1** Étant donné une valeur Base64 chiffrée et la bonne clé, quand je clique sur « Déchiffrer »,
  alors le champ « Résultat » contient le texte en clair.
- **CA-2.2** Étant donné une valeur collée **avec** son enrobage, par exemple
  `![gmhxU9Ir4kk8AGO/NHD3cQ==]`, alors le déchiffrement réussit sans manipulation préalable
  (l'enrobage est retiré automatiquement).
- **CA-2.3** L'enrobage est retiré après `trim()` : les espaces et retours à la ligne autour de la valeur
  sont ignorés.
- **CA-2.4** Un texte déchiffré contenant des caractères accentués (UTF-8 multi-octets) est restitué
  correctement.
- **CA-2.5** Si la valeur n'est pas de l'UTF-8 valide après déchiffrement, l'erreur
  « Le résultat déchiffré n'est pas du texte UTF-8 valide. » est affichée.

### US-3 — Choisir l'IV

*En tant qu'intégrateur, je veux choisir entre l'IV dérivé de la clé et un IV aléatoire, afin de
produire des valeurs compatibles avec la configuration Mule du projet.*

- **CA-3.1** Étant donné la case « Random IV (--use-random-iv) » décochée (état par défaut), quand je
  chiffre, alors l'IV est constitué des 16 premiers octets de la clé et n'est pas inclus dans la sortie.
  C'est le comportement par défaut de Mule : la même clé et le même texte donnent toujours la même sortie.
- **CA-3.2** Étant donné la case cochée, quand je chiffre, alors un IV de 16 octets est tiré aléatoirement
  et **préfixé** au texte chiffré avant l'encodage Base64 (`base64(IV || CHIFFRÉ)`).
- **CA-3.3** Deux chiffrements successifs du même texte avec la case cochée donnent deux sorties
  différentes ; les deux se déchiffrent correctement.
- **CA-3.4** Au déchiffrement, l'utilisateur doit cocher la case pour les valeurs produites avec IV
  aléatoire (voir limite L-1).

### US-4 — Saisir et relire la clé

- **CA-4.1** Le champ clé est masqué par défaut ; une case « Afficher » permet de le révéler.
- **CA-4.2** Un compteur « Clé (N octets) » affiche la taille réelle en octets (pas en caractères) :
  une clé accentuée est comptée en UTF-8, ce qui peut différer du nombre de caractères visibles.
- **CA-4.3** L'indication « 16, 24 ou 32 caractères pour AES » est affichée dans le champ vide.

### US-5 — Copier le résultat

- **CA-5.1** Le bouton « Copier » n'apparaît que si le résultat est non vide et copie le résultat brut
  (enrobage `![...]` inclus, s'il est présent) dans le presse-papier système.

### US-6 — Obtenir une erreur explicite

*En tant qu'utilisateur, je veux comprendre pourquoi une opération échoue, sans que l'application plante.*

- **CA-6.1** L'application ne panique sur aucune entrée : tous les chemins d'erreur de `crypto::process`
  retournent `Err(String)` et sont affichés en rouge sous le bouton d'action.
- **CA-6.2** En cas d'erreur, le champ « Résultat » est vidé (pas de résultat périmé laissé à l'écran).
- **CA-6.3** Messages attendus :

| Situation | Message |
|---|---|
| Clé vide | `La clé de chiffrement ne peut pas être vide.` |
| Entrée vide | `Le texte d'entrée ne peut pas être vide.` |
| Clé < 16 octets (hors IV aléatoire) | `La clé AES doit faire 16, 24 ou 32 octets.` |
| Clé de 17–23, 25–31 ou > 32 octets | `Longueur de clé invalide pour AES (N octets). Attendu : 16, 24 ou 32.` |
| Base64 invalide | `Entrée Base64 invalide.` |
| Données < 16 octets avec IV aléatoire | `Données chiffrées trop courtes pour contenir un IV aléatoire.` |
| Mauvaise clé / mauvais mode / données tronquées | `Échec du déchiffrement (vérifiez la clé, le texte ou l'option Random IV).` |
| Résultat non UTF-8 | `Le résultat déchiffré n'est pas du texte UTF-8 valide.` |

## 3. Spécification de l'algorithme

```
AES-128 | AES-192 | AES-256, mode CBC, remplissage PKCS#7
clé         = octets UTF-8 de la chaîne saisie, utilisée telle quelle (aucune dérivation, aucun KDF)
longueur    = 16, 24 ou 32 octets — toute autre valeur est refusée
IV (défaut) = clé[0..16]
IV (aléa.)  = 16 octets issus de rand::thread_rng(), préfixés au chiffré
sortie      = Base64 standard (avec padding '='), éventuellement encadrée de ![ ]
```

Points d'implémentation notables :

- La clé n'est **pas** un mot de passe : aucun étirement (PBKDF2, Argon2…). C'est la clé qui doit
  faire exactement 16, 24 ou 32 octets UTF-8 — même contrat que l'outil MuleSoft.
- Le mode aléatoire n'est pas auto-détecté au déchiffrement : c'est une case à cocher, donc un état
  partagé entre chiffrement et déchiffrement (L-1).
- `Algorithm` et `CipherMode` sont des `enum` à une seule variante, avec des commentaires prévoyant
  l'ajout de Blowfish / ECB / CFB / OFB : les deux menus déroulants sont présents mais n'offrent qu'une
  option. Structure prête à l'extension, pas encore étendue.
- Le champ « Résultat » est un `TextEdit` multiligne éditable : l'utilisateur peut y modifier le texte
  avant de le copier.

## 4. Vecteurs de référence (compatibilité vérifiée)

Chiffrement avec IV dérivé de la clé (`use_random_iv = false`). Sorties identiques à la fois au
programme et à `openssl enc -aes-<n>-cbc -K <clé hex> -iv <clé hex tronquée à 32 car.> -base64 -A` :

| Clé (UTF-8) | Texte en clair | Base64 produit |
|---|---|---|
| `1234567890123456` | `secret` | `gmhxU9Ir4kk8AGO/NHD3cQ==` |
| `123456789012345678901234` | `mule secure properties` | `Lz2HW7Xxxioes6WJRbcY6Sa6m5Q5qUDpsA3iQwn48aY=` |
| `12345678901234567890123456789012` | `mule secure properties` | `ZPt8wxFAJAjc/Mu+IIpwGBfG27DdqbPTyopCq7Chcls=` |

Ces trois lignes constituent le jeu de régression minimal à conserver dans les futurs tests.
En mode IV aléatoire, aucune sortie fixe n'est attendue : le critère est le round-trip
(`déchiffrer(chiffrer(x)) == x`) et la longueur (`16 + multiple de 16` octets avant Base64).

## 5. Limites connues de l'itération 1

| Réf. | Limite | Conséquence |
|---|---|---|
| L-1 | L'IV aléatoire n'est pas détecté au déchiffrement | Oublier de cocher la case produit « Échec du déchiffrement », sans indiquer la cause probable. Pourrait être détecté heuristiquement (longueur ≡ 0 mod 16 après retrait de 16 octets, ou essai des deux IV). |
| L-2 | Aucun test automatisé dans le dépôt | Les vecteurs du §4 ont été vérifiés manuellement contre OpenSSL, hors dépôt. Toute modification de `crypto.rs` n'est couverte par aucun filet. |
| L-3 | Une seule valeur à la fois | Pas de traitement d'un bloc de configuration, pas de fichier en entrée/sortie. |
| L-4 | La clé reste en mémoire tant que l'application tourne | Pas d'effacement (`zeroize`), pas de délai d'expiration. Acceptable pour un outil local mono-utilisateur, à revoir si l'outil est distribué. |
| L-5 | Interface partiellement bilingue | Titre et libellés de cases en anglais (« Random IV », « Format Mule ![...] »), reste en français. |
| L-6 | Pas de build macOS | Windows et Linux produits ; macOS non réalisé faute de machine (voir itération 2). |
| L-7 | Pas de signature ni d'icône | Binaires bruts, non signés ; avertissement SmartScreen probable sous Windows. |

## 6. Vérifications effectuées (2026-12-12)

- `cargo build` : succès.
- `cargo clippy -- -D warnings` : aucune alerte.
- `cargo test` : 0 test (aucun test dans le dépôt).
- Round-trip vérifié pour les trois tailles de clé, avec et sans IV aléatoire, avec et sans enrobage
  `![...]`, texte ASCII et texte accentué — via un test temporaire supprimé après exécution.
- Compatibilité OpenSSL confirmée sur les trois vecteurs du §4.

## 7. Pistes pour l'itération 2

1. Tests automatisés (`cargo test`) couvrant les vecteurs du §4, le round-trip avec IV aléatoire et
   les chemins d'erreur.
2. Détection automatique de l'IV aléatoire au déchiffrement (L-1).
3. Build macOS — piste : compilation croisée (`cargo-zigbuild`, `cross`) ou CI GitHub Actions avec
   runner `macos-latest`, si une distribution macOS est réellement nécessaire.
4. Traitement d'un fichier `.properties` / `.yaml` complet (chiffrer/déchiffrer en lot).
5. Modes et algorithmes supplémentaires (ECB, CFB, OFB, Blowfish) — la structure `enum` est déjà en place.
