# 05 — Interface : thème, zoom, raccourcis, mémoire de fenêtre

> Décrit l'interface livrée par l'itération 3 (`specs/refonte-ui/`). Les règles de calcul, les messages
> métier et les deux moteurs sont inchangés : voir `02-specifications-iteration-1.md` et `04-moteur-jar.md`.

## 1. Organisation de l'écran

Une seule colonne, quatre blocs titrés, de haut en bas :

| Bloc | Contenu |
|---|---|
| **Barre supérieure** | logo, nom de l'application, contrôles de zoom, bascule de thème |
| **MOTEUR** | choix Interne / JAR MuleSoft, pastille d'état, détails du JAR repliés |
| **CHIFFREMENT** | opération, algorithme, mode, options, clé avec indicateur de validité |
| **ENTRÉE** | zone de saisie, boutons Coller / Effacer, bouton d'action |
| **Résultat** (panneau bas) | zone de résultat extensible, boutons Copier / Effacer, compteur de caractères |

![Mode JAR déplié](captures/interface-jar.png)

Les titres de blocs sont en majuscules, couleur d'accent — y compris celui du panneau « RÉSULTAT », qui
suit le même format que les autres. Le panneau « Résultat » est redimensionnable en tirant sa bordure
supérieure. La zone de saisie et les
paramètres défilent si la fenêtre est trop petite pour tout afficher.

## 2. Thème

- **Sombre par défaut.** Le bouton `Thème : sombre` de la barre supérieure annonce la bascule et passe en
  thème clair ; il redevient `Thème : clair` ensuite.
- Le choix est écrit immédiatement dans le fichier de configuration et restauré au lancement suivant.
- Il n'y a **pas** de suivi automatique du thème du système : le thème ne change que sur action manuelle.
- Le basculement ne touche ni aux champs, ni au résultat, ni au moteur, ni au zoom.
- Les cases **Format Mule `![...]`** et **Random IV** sont, elles aussi, mémorisées (cochée / décochée par
  défaut) et écrites dès qu'elles changent. La clé, le texte saisi et le résultat ne sont jamais enregistrés.

## 3. Zoom

Trois contrôles dans la barre supérieure : `−`, le pourcentage courant (`100 %`), `+`.

- Clic sur le pourcentage : retour à 100 %.
- Pas de 10 points de pourcentage, bornes 20 % et 500 % (boutons inactifs aux bornes).
- Raccourcis natifs, actifs en même temps que les boutons : `Ctrl +` / `Ctrl -` / `Ctrl 0`
  (`Cmd` sur macOS). Boutons et raccourcis modifient le même facteur, qui est mémorisé.
- Le zoom agrandit toute l'interface, pas seulement les polices. La fenêtre ne s'agrandit pas d'elle-même :
  à fort facteur, le contenu défile.

## 4. Raccourcis clavier

| Raccourci | Effet |
|---|---|
| `Ctrl+Entrée` (`Cmd+Entrée`) | lance l'opération courante si elle est possible |
| `Ctrl+Maj+C` (`Cmd+Maj+C`) | copie le résultat non vide |
| `Ctrl +` / `Ctrl -` / `Ctrl 0` | zoom avant / arrière / 100 % |
| `Tab` / `Maj+Tab` | élément interactif suivant / précédent, dans l'ordre de l'écran |

`Ctrl+Entrée` est intercepté avant les champs de saisie : il ne produit jamais de saut de ligne dans la
zone d'entrée.

## 5. Indicateur de clé

À droite du champ, une pastille indique la longueur réelle :

- `clé vide` (gris) ;
- `16 octets — OK` (vert), idem 24 et 32 ;
- `18 octets — taille invalide` (orange).

Le compteur est en **octets UTF-8**, pas en caractères : une clé accentuée peut afficher 16 octets pour 8
caractères visibles. L'indicateur est **informatif** : il ne désactive jamais le bouton d'action, le moteur
(ou le JAR en mode JAR) restant seul juge de la validité de la clé.

## 6. Mémoire de fenêtre

- Taille et position sont relevées en continu et écrites sur disque au plus une fois toutes les trois
  secondes, puis à la demande de fermeture. Une session qui se termine sans fermer la fenêtre ne perd donc
  pas la dernière taille.
- Valeurs par défaut : 780 × 900, minimum 600 × 560 — de quoi afficher les blocs MOTEUR, CHIFFREMENT et
  ENTRÉE sans défilement, même avec le mode JAR.
- La taille mémorisée est en points logiques, indépendants du facteur de zoom : régler le zoom à 130 % ne
  fait pas rétrécir la fenêtre au lancement suivant.
- Une géométrie aberrante (taille nulle, négative, hors bornes) est ignorée et la taille par défaut
  s'applique.
- La position est **facultative** : sous Wayland, le compositeur ne la communique pas (et l'ignore à la
  restauration). La taille, elle, est toujours mémorisée ; la fenêtre est alors placée par le système.

## 7. Fichier de configuration

`~/.config/encrypt-decryptR/config.json` (Linux), `%APPDATA%\encrypt-decryptR\config.json` (Windows),
`~/Library/Application Support/encrypt-decryptR/config.json` (macOS).

```json
{
  "version": 2,
  "engine": "jar",
  "jar_path": "/outils/secure-properties-tool.jar",
  "theme": "dark",
  "zoom": 1.0,
  "window": { "width": 780.0, "height": 900.0, "x": 120.0, "y": 80.0 },
  "wrap_mule_syntax": true,
  "use_random_iv": false
}
```

- Écriture **atomique** (fichier temporaire puis renommage) : un arrêt brutal ne laisse jamais de JSON
  tronqué.
- Aucune clé, aucun texte saisi, aucun résultat n'y figure.
- Un fichier de version 1 (moteur + chemin du JAR) est lu sans perte : thème sombre, zoom 100 % et taille
  par défaut s'appliquent, le reste est conservé.
- Fichier illisible, JSON invalide ou version inconnue : réglages par défaut et avertissement non bloquant
  en haut de la fenêtre.

## 8. Identité et icône

- Le titre de la fenêtre, le bandeau de l'application et le sélecteur de tâches portent tous le nom
  `encrypt-decryptR`, accompagné du logo dans la barre supérieure.
- La fenêtre déclare l'identité `encrypt-decryptR` (`WM_CLASS` sous X11, `app_id` sous Wayland) : le
  sélecteur de tâches affiche ce nom, et non plus « inconnu ».
- L'icône (`assets/icon.png`, 512 × 512) est **embarquée dans le binaire** : elle est disponible depuis les
  archives publiées, sans fichier à installer. Un échec de décodage est sans conséquence — l'icône par
  défaut du système s'applique.
- Pour une installation sur le bureau Linux, `packaging/encrypt-decryptR.desktop` fournit l'entrée de
  menu (`StartupWMClass` aligné sur l'identité) et attend l'icône installée sous le nom
  `encrypt-decryptR` :

  ```bash
  install -Dm644 assets/icon.png ~/.local/share/icons/hicolor/512x512/apps/encrypt-decryptR.png
  install -Dm644 packaging/encrypt-decryptR.desktop ~/.local/share/applications/encrypt-decryptR.desktop
  gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true
  ```

  Le binaire doit se trouver dans le `PATH` (ou adapter la ligne `Exec=`), puisque le nom seul est utilisé.
- Non couvert à ce stade : icône du bundle macOS (`.icns` / `CFBundleIconFile`) et ressource d'exécutable
  Windows, qui demandent une fabrication d'icônes dans la chaîne de build.

## 9. Limites assumées

- **Pas de « responsive » au sens web** : egui ne connaît pas de points de rupture CSS. La mise en page
  suit la largeur disponible, mais l'écran reste en une colonne quel que soit le redimensionnement.
- Le sélecteur de fichier JAR reste celui dessiné par egui, non natif sous Linux (limite L-13).
- Le bouton « Coller » passe par la demande de collage du système : le texte est inséré à la position du
  curseur dans le champ, pas substitué à son contenu. Pour un remplacement complet, sélectionner tout
  (`Ctrl+A`) avant.
- Le rendu diffère légèrement entre macOS, Windows et Linux (polices et épaisseurs de trait du système).
