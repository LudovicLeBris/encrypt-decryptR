# Itération 3 — Tâches

> Chaque tâche est terminée quand les critères d'acceptation qu'elle couvre passent, vérifiés par les tests
> automatiques quand la logique est testable, par recette visuelle sinon.

| # | Tâche | Récits couverts | Fin quand |
|---|---|---|---|
| T1 | `config.rs` : schéma v2 (`theme`, `zoom`, `window`), assainissement, migration v1, tests | US-6, US-8, US-9 | aller-retour v2, lecture v1, version inconnue, absence de donnée sensible : tests verts |
| T2 | `ui.rs` : helpers purs (`key_status`, `zoom_label`, `sanitize_*` déplacés côté config), tests | US-3, US-9 | 5 groupes de tests unitaires verts |
| T3 | `ui.rs` : `install_visuals` (deux thèmes, géométrie commune, accents lisibles) et bascule | US-1, US-8 | bascule en un clic, champs intacts, choix écrit sur disque |
| T4 | Barre supérieure : titre, zoom `− / % / +`, bouton thème, infobulles et raccourcis affichés | US-8, US-9 | contrôles pilotent le zoom egui, bornes inactives, clic % → 100 % |
| T5 | Restauration et sauvegarde de la géométrie de fenêtre | US-6 | taille/position reprises au lancement, valeurs aberrantes ignorées |
| T6 | Mise en page : blocs titrés, `Grid` d'alignement, bloc Moteur avec pastille et JAR replié | US-1, US-2 | en Interne, aucun élément JAR visible ; bouton d'action visible en 560 × 520 |
| T7 | Champs Entrée / Résultat : actions Coller / Effacer / Copier, hauteur du résultat, encart d'erreur | US-3, US-4 | actions inactives quand sans objet, « Copié » affiché 1,5 s |
| T8 | Indicateur de validité de la clé et bouton œil | US-3 | trois états distincts, bouton d'action jamais désactivé par l'indicateur |
| T9 | Raccourcis `Ctrl+Entrée` / `Ctrl+Maj+C` consommés avant les `TextEdit` | US-5 | la combinaison ne produit ni saut de ligne ni copie parasite |
| T10 | Qualité : `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test --locked` | US-7 | 30 tests existants + nouveaux verts, aucune assertion modifiée |
| T11 | Documentation : `documentation/05-interface.md`, README, renvoi dans `02`, journal Obsidian | — | docs relues, recette visuelle restant à faire par Ludovic |

## Ordre d'exécution

T1 → T2 → T3 → T4 → T5 → T6 → T8 → T7 → T9 → T10 → T11. T8 est avancée avant T7 parce que l'indicateur de
clé vit dans la même ligne de grille que le champ, et qu'il vaut mieux poser la ligne complète d'un coup.

## Points de vigilance

- `crypto.rs`, `jar.rs`, `engine.rs` : aucune modification, aucune signature changée.
- `main.rs` garde l'état et les jobs ; seul le rendu est déplacé dans `ui.rs`.
- Toute écriture de config reste atomique et sans donnée sensible.
- Aucune version, aucun tag, aucune PR, aucun push sans feu vert.
