# 01 — Objectif du projet

## Contexte

Dans une intégration MuleSoft, les valeurs sensibles (mots de passe de base de données, clés d'API,
identifiants SFTP…) ne sont pas stockées en clair dans les fichiers de configuration. Elles y figurent
sous forme chiffrée, produite par la fonctionnalité **Secure Properties** de Mule :

```yaml
db.password: "![gmhxU9Ir4kk8AGO/NHD3cQ==]"
```

Le chiffrement et le déchiffrement de ces valeurs se font avec l'outil officiel MuleSoft,
`secure-properties-tool-j17.jar`, distribué sous forme d'archive Java. Il s'utilise en ligne de commande,
exige une JVM 17 installée sur le poste et demande de retenir une syntaxe d'options :

```bash
java -jar secure-properties-tool.jar string encrypt AES CBC "clé" "valeur"
```

Résultat : l'opération est ponctuelle mais coûteuse en friction — retrouver la commande, la bonne
combinaison algorithme/mode, l'option `--use-random-iv`, puis extraire la valeur utile de la sortie.

## Problème

- Dépendance à une JVM et à un JAR externe, sur chaque poste de développement.
- Interface uniquement en ligne de commande : rien de copiable d'un clic, aucune trace de l'opération.
- Risque d'erreur silencieuse : une option oubliée (`--use-random-iv`) produit une valeur qui ne se
  déchiffre pas côté Mule, sans message explicite.

## Objectif

Fournir un **outil graphique autonome**, léger et hors-ligne, qui couvre le même besoin métier
(chiffrer/déchiffrer des secure properties MuleSoft) sans JVM, et dont le comportement cryptographique
est **compatible octet pour octet** avec celui de Mule : une valeur produite par l'outil doit être
déchiffrable par Mule, et inversement.

Objectifs secondaires :

- rendre les options visibles (pas de commutateur caché dans une ligne de commande) ;
- rendre les erreurs explicites et en français ;
- rester un binaire natif unique, sans installation ni runtime.

## Public

Développeur ou intégrateur MuleSoft travaillant sur des fichiers de configuration, sur poste Windows,
Linux ou macOS.

## Périmètre

### Dans le périmètre (itération 1)

- Chiffrer une chaîne de caractères avec AES en mode CBC.
- Déchiffrer une valeur chiffrée, avec ou sans la syntaxe `![...]` de Mule.
- Support des tailles de clé AES 128, 192 et 256 bits.
- IV dérivé de la clé (comportement par défaut de Mule) ou IV aléatoire.
- Enrobe du résultat dans `![...]` au chiffrement, au choix.
- Interface graphique : masquage de la clé, compteur de taille, copie du résultat.
- Messages d'erreur explicites (clé absente, taille invalide, Base64 invalide, échec du déchiffrement).

### Hors périmètre (itération 1)

| Élément | Raison |
|---|---|
| Blowfish, DES / 3DES | Usage marginal dans les projets visés |
| Modes ECB, CFB, OFB | CBC est le mode employé par défaut côté Mule |
| Traitement d'un fichier YAML/.properties entier | L'itération 1 traite une valeur à la fois |
| Version ligne de commande | L'objectif est justement de sortir du terminal |
| Historique des opérations, presse-papier automatique | Confort, reporté |
| Build macOS | Aucune machine macOS disponible à ce jour |
| Tests automatisés | Aucun test dans le dépôt à ce stade (voir itération 1, « vérifications ») |
| Signature / notarisation des binaires | Distribution personnelle pour l'instant |

## Contraintes

- Compatibilité cryptographique stricte avec Mule : mêmes algorithmes, même dérivation d'IV, même
  encodage (Base64 standard). Une divergence rend l'outil inutile.
- Binaire natif unique, sans dépendance à une JVM.
- Fonctionnement hors-ligne ; aucune donnée sensible ne doit quitter le poste (pas de télémétrie,
  pas d'appel réseau).
