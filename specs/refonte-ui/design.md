# Itération 3 — Design technique

> Décisions techniques de la refonte UI, alignées sur `requirements.md` (US-1 à US-9 validées le
> 2026-12-15). Aucun code avant validation de ce document.

## 1. Contraintes de départ

- `egui`/`eframe` **0.29.1**, déjà épinglés dans `Cargo.toml` avec les features par défaut.
- `eframe` **sans la feature `persistence`** : l'état applicatif (moteur, chemin du JAR) vit dans
  `~/.config/encrypt-decryptR/config.json` via `src/config.rs`, avec écriture atomique et lecture tolérante.
  La refonte conserve ce mécanisme plutôt que d'activer une seconde persistance (`app.ron`) qui ferait deux
  sources de vérité et une nouvelle dépendance (`ron`).
- Aucun serveur d'affichage sur la machine de développement : la compilation et les tests sont vérifiables,
  le rendu ne l'est pas. La recette visuelle est utilisateur.

## 2. « Responsive » en egui : ce qui est possible, ce qui ne l'est pas

egui est en mode immédiat : chaque widget est dessiné avec la largeur qu'on lui donne (`available_width`),
donc le redimensionnement est **fluide par construction**. Ce qui n'existe pas, c'est le breakpoint CSS
(`@media`) : pas de bascule automatique d'une colonne à deux, pas de marges en pourcentage. Décision :

- **fluidité** : tous les champs et zones multilignes prennent `f32::INFINITY` de largeur, la zone résultat
  prend `available_height()` (moins une marge), les libellés passent par une `egui::Grid` à deux colonnes
  dont la première est dimensionnée par le texte le plus long ;
- **pas de breakpoints** : la colonne unique validée couvre les tailles de fenêtre utiles ;
- **compensation** : le zoom (US-9) est la réponse au problème réel (« c'est trop petit / trop grand »), et
  il est déjà implémenté dans egui — on l'expose, on ne le réinvente pas.

## 3. Découpage du code

| Fichier | Rôle actuel | Impact |
|---|---|---|
| `src/main.rs` (491 l.) | état, jobs, `update()`, rendu inline | réduit : garde l'état, les jobs et `update()` ; délègue le rendu |
| `src/ui.rs` **(nouveau)** | thème, barre supérieure, blocs, helpers purs | +200 l. environ, avec `#[cfg(test)] mod tests` |
| `src/config.rs` (208 l.) | moteur + chemin JAR | étendu : thème, zoom, géométrie, migration v1 → v2 |
| `src/crypto.rs`, `src/jar.rs`, `src/engine.rs` | calcul | **inchangés** |

`ui.rs` ne contient aucune règle métier : uniquement de la présentation et des fonctions pures testables
(classification d'une clé, formatage d'un pourcentage de zoom, assainissement d'une géométrie).

## 4. Configuration v2

```json
{
  "version": 2,
  "engine": "jar",
  "jar_path": "/outils/secure-properties-tool.jar",
  "theme": "dark",
  "zoom": 1.0,
  "window": { "width": 720.0, "height": 680.0, "x": 120.0, "y": 80.0 }
}
```

- `theme: String` sérialisé `"dark"`/`"light"` (énumération locale `AppTheme`, pas de dépendance à
  `egui::Theme` dans le module de configuration : `config.rs` reste testable sans contexte graphique).
- `zoom: f32` avec `serde(default = "default_zoom")` ; assaini à la lecture dans `[0.2, 5.0]`, arrondi au
  dixième.
- `window: Option<WindowGeometry>` ; `WindowGeometry { width, height, x, y }` est conservée telle quelle,
  mais **assainie** : largeur 560–4000, hauteur 480–4000, coordonnées finies et comprises dans ±32000,
  sinon `None` (retour à la taille par défaut). Une fenêtre hors écran est ramenée par le gestionnaire de
  fenêtres du système ; on ne tente pas de deviner la topologie des moniteurs.
- Lecture : `version` 1 ou 2 acceptée (les champs absents prennent les valeurs par défaut, donc un fichier
  v1 est lu sans perte) ; toute autre version → défauts + avertissement, comme aujourd'hui. Écriture
  toujours en `version: 2`.
- Le fichier ne contient **jamais** clé, texte saisi ni résultat : test existant à étendre explicitement à
  `zoom`/`theme`/`window` (vérifier que le mot `cle` reste absent).

## 5. Thème

- `AppTheme { Dark, Light }`, `Default = Dark`.
- Application au démarrage et à chaque bascule :
  1. `ctx.set_theme(ThemePreference::Dark | Light)` — jamais `System` (US-8.6) ;
  2. `ctx.set_visuals_of(egui::Theme::Dark, visuals_dark())` et
     `ctx.set_visuals_of(egui::Theme::Light, visuals_light())`, appliqués **une fois** au démarrage, pour
     que les deux thèmes partagent la même géométrie (arrondis 6 px, rembourrage 6×10, `item_spacing` 8×8)
     et seules les couleurs diffèrent.
- Les couleurs propres à l'outil (pastille verte/rouge/orange, erreur, texte secondaire) sont calculées en
  fonction du thème actif, pour que `CA-8.5` tienne : un vert `(60,160,90)` lisible sur fond sombre ne l'est
  pas sur fond clair, on utilise donc deux jeux de teintes.
- Le bouton de bascule est unique, dans la barre supérieure, avec libellé court (« Sombre » / « Clair »
  accompagné de l'infobulle « Passer en thème clair ») ; il reste actif pendant un calcul.
- Bascule → mise à jour de `self.theme` puis `persist()` (écriture atomique immédiate, `CA-8.3`).

## 6. Zoom

egui fournit déjà tout le nécessaire ; on **n'implémente aucune formule** :

- `egui::gui_zoom::zoom_in(ctx)` / `zoom_out(ctx)` : pas de 10 points de pourcentage, bornes 20 %–500 %,
  mêmes fonctions que les raccourcis `Ctrl/Cmd +`, `-`, `0` (activés par défaut via
  `Options::zoom_with_keyboard = true`), ce qui satisfait `CA-9.5` par construction ;
- retour à 100 % : `ctx.set_zoom_factor(1.0)` ;
- affichage : `(ctx.zoom_factor() * 100.0).round() as i32`, suivi de `%` ; le bouton qui l'affiche est
  cliquable et porte l'infobulle « Revenir à 100 % » ;
- persistance : à chaque frame, comparaison entre `ctx.zoom_factor()` et la dernière valeur mémorisée ;
  si elles diffèrent, `self.zoom = facteur` et `persist()`. Le coût est nul quand rien ne change, et un
  ajustement clavier est donc mémorisé comme un clic de bouton (une seule source de vérité) ;
- restauration : `cc.egui_ctx.set_zoom_factor(config.zoom)` dans la closure de `run_native`, **avant** la
  première frame.

## 7. Géométrie de fenêtre

- Valeurs par défaut : 720 × 680, minimum 560 × 520 (l'écran actuel de 560 × 640 est trop étroit pour le
  bloc JAR replié et les boutons d'action de champ).
- Restauration : `ViewportBuilder::with_inner_size` / `with_position` depuis `config.window` assaini.
- Sauvegarde : dans `update()`, si `ctx.input(|i| i.viewport().close_requested())`, on relève
  `inner_rect.size()` et `outer_rect.min` de la frame courante et on écrit la config. Pas d'écriture à
  chaque frame (coût disque et usure inutile) ; un arrêt brutal perd au pire la dernière géométrie, ce qui
  est acceptable et conforme à `CA-6.2`.

## 8. Mise en page

```
┌ TopBottomPanel "barre" ─────────────────────────────────────────────┐
│ MuleSoft Secure Properties            [− 100 % +]  [Thème : clair] │
├ CentralPanel + ScrollArea(vertical) ────────────────────────────────┤
│ MOTEUR          (•) Interne  ( ) JAR MuleSoft    ● JAR vérifié     │
│                 ▸ Détails du JAR (replié, ouvert si non vérifié)    │
│ CHIFFREMENT     Opération  [Encrypt][Decrypt]                      │
│                 Algorithme [AES ▾]   Mode [CBC ▾]                  │
│                 Options    [ ] Random IV  [x] Format Mule ![...]   │
│                 Clé        [••••••••••] [œil]   16 octets — OK     │
│ ENTRÉE                                    [Coller] [Effacer]       │
│                 [ zone multiligne, 4 lignes ]                      │
│                  [ Chiffrer  (Ctrl+Entrée) ]                       │
│ RÉSULTAT                                  [Copier] [Effacer]       │
│                 [ zone multiligne, hauteur restante ]              │
└────────────────────────────────────────────────────────────────────┘
```

- `bloc(ui, titre, contenu)`: titre en `RichText::strong()` 14 px, couleur d'accent secondaire, suivi d'un
  `Frame::group()` avec rembourrage 10 px et arrondi 8 px. L'espacement avant un bloc (14 px) est
  strictement supérieur à l'espacement interne (8 px) : c'est ce qui donne la hiérarchie de `CA-1.1`.
- `egui::Grid::new(id).num_columns(2).spacing([12.0, 8.0])` pour les couples libellé/contrôle ; la colonne
  des libellés est unique par bloc, donc alignée (`CA-1.2`).
- Le bloc JAR n'est dessiné **que** si le moteur est `Jar` : en Interne, l'écran tient dans 560 × 520 sans
  défilement (`CA-2.1`). Le `CollapsingHeader` porte dans son en-tête le chemin court et la pastille d'état ;
  le bouton « Vérifier » vit dans la ligne d'en-tête détachée du repli, donc accessible replié (`CA-2.3`).
- Zone résultat : `desired_rows(3)` **et** une hauteur calculée `(available_height() - 12.0).max(60.0)`
  passée à `TextEdit::multiline` via une `ui.allocate_ui_with_layout` — le champ s'étire, la fenêtre ne
  laisse plus de vide (`CA-6.3`).
- Erreur : `Frame::group()` avec `stroke` rouge et `wrap_mode` activé, dans le flux, jamais en fenêtre
  modale (`CA-2.4` et cas limites).

## 9. Actions et retours

- `Coller` : egui 0.29 n'expose pas de lecture directe du presse-papier (seule l'écriture, `ctx.copy_text`,
  existe). On donne le focus au champ Entrée puis on envoie `ViewportCommand::RequestPaste` ; `egui-winit`
  lit alors le presse-papier système et livre un événement `Paste` inséré à la position du curseur. Un
  presse-papier vide ou non textuel ne produit aucun événement : le champ reste inchangé (`CA-4.2`).
- `Effacer` : vide le champ concerné, remet `error`/`output` à vide quand c'est la sortie.
- `Copier` : `ctx.copy_text(output.clone())` puis `self.copied_at = Some(Instant::now())` ; le libellé du
  bouton affiche « Copié » pendant 1,5 s (`ctx.request_repaint_after`), ce qui satisfait `CA-4.3` sans
  notification système.
- Indicateur de clé : fonction pure `key_status(key: &str) -> KeyStatus { Empty, Valid(usize),
  Invalid(usize) }` — `Valid` pour 16, 24 ou 32 octets UTF-8, libellé « 16 octets — OK » /
  « 18 octets — taille invalide ». Jamais utilisé pour désactiver le bouton d'action (`CA-3.3`).
- Raccourcis : au tout début de `update()`, `ctx.input_mut(|i| i.consume_shortcut(&Ctrl+Enter))` puis
  `consume_shortcut(&Ctrl+Shift+C)`. Consommer **avant** de dessiner les `TextEdit` garantit que la
  combinaison n'insère pas de saut de ligne dans la zone Entrée (`CA-5.4`).
- Infobulles : `Button::new(...).on_hover_text(...)` avec le raccourci formaté par
  `ctx.format_shortcut(...)`, pour un rendu `Cmd` sur macOS et `Ctrl` ailleurs.

## 10. Tests

Fonctions pures (unitaires, `src/ui.rs` et `src/config.rs`) :

1. `key_status` : vide, 15/16/17/24/32/33 octets, clé accentuée comptée en octets UTF-8.
2. `zoom_label(0.2) == "20 %"`, `zoom_label(1.0) == "100 %"`, `zoom_label(4.999) == "500 %"`.
3. `sanitize_geometry` : dimensions négatives/nulles → `None` ; 300 × 200 → `None` ; 720 × 680 → conservée ;
   coordonnées `NaN`/`INFINITY` → `None`.
4. `sanitize_zoom` : `0.05 → 0.2`, `NaN → 1.0`, `12.0 → 5.0`, `1.04 → 1.0`.
5. config : aller-retour v2 complet (thème clair, zoom 1.3, géométrie) ; lecture d'un fichier v1 →
   défauts pour les nouveaux champs sans avertissement ; version 3 → défauts + avertissement ; fichier v2
   sans aucune donnée sensible (grep `cle`, la valeur de la clé de test).

Non testable ici : rendu visuel, comportement du thème système, position réelle de la fenêtre. À recetter
par Ludovic, avec capture jointe à `documentation/captures/`.

Régression : `cargo test --locked` (30 tests existants inchangés), `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`.

## 11. Risques et parades

| Risque | Parade |
|---|---|
| `cargo fmt` réécrit des fins de ligne et gonfle le diff | `git diff --stat` après fmt ; `git checkout` des fichiers non concernés |
| Emoji ☀/🌙 absents de la police par défaut d'egui | libellés texte (« Clair »/« Sombre »), pas d'icône exotique |
| `Ctrl+Entrée` inséré comme saut de ligne dans le champ | raccourci consommé avant le dessin des `TextEdit` |
| Zoom persistant réécrit la config à chaque frame | écriture seulement quand `ctx.zoom_factor()` change |
| Géométrie enregistrée pendant une frame sans `outer_rect` | sauvegarde uniquement si `inner_rect` et `outer_rect` sont `Some`, sinon on garde l'ancienne |
| `set_visuals_of` écrasé par `set_theme` dans le désordre | appliquer les `Visuals` des deux thèmes une fois au démarrage, avant toute bascule |

## 12. Livrables et suite

- Branche `feat/refonte-ui` (déjà créée), commits conventionnels : `docs(ui)` pour spec/design,
  `feat(ui)` pour le code, `docs(ui)` pour la documentation utilisateur.
- Documentation : nouveau `documentation/05-interface.md` (thèmes, zoom, raccourcis, mémoire de fenêtre),
  mise à jour du README (section usage) et encart de renvoi dans `02-specifications-iteration-1.md`.
- Pas de version, pas de tag, pas de release, pas de PR ouverte sans ton feu vert. La recette visuelle sur
  ton poste précède la PR, comme pour l'itération 2.
