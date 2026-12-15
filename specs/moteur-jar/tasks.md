# Itération 2 — Tâches

> Découpage de `specs/moteur-jar/design.md`. Une tâche est **finie** quand les critères d'acceptation des
> US qu'elle couvre passent, vérifiés par un test automatisé ou un essai réel documenté. Les US sont celles
> de `requirements.md`.

## T1 — Réglage persistant — US-2

- `Cargo.toml` : ajout de `dirs`, `serde` (feature `derive`), `serde_json`.
- `src/config.rs` : `Config { version, engine, jar_path }`, `load()`, `save()` atomique (tmp + rename),
  lecture tolérante (absent / corrompu / champs inconnus → défauts).
- Tests : aller-retour, JSON corrompu, fichier absent, absence de champ sensible.

**Fini quand** CA-2.2 à CA-2.5 sont couverts, dont la relecture après écriture sur disque.

## T2 — Appel du JAR — US-3, US-4, US-6

- `src/jar.rs` : `JarCall`, `build_args` (pure), `normalize_stdout` (pure), `strip_wrapping` (pure),
  `JarError` avec variantes et messages français, `run()` avec timeout 15 s (`try_wait` + `kill`),
  `CREATE_NO_WINDOW` sous Windows, résolution de `java` (`PATH` puis `JAVA_HOME`).
- Tests : ordre des arguments, `--use-random-iv` conditionnel, entrées hostiles (espaces, accents, `!`,
  `$`, guillemets), sortie bruitée, sortie vide, enrobage.

**Fini quand** CA-3.1 à CA-3.4, CA-4.1 à CA-4.3 et CA-6.1 à CA-6.3 sont couverts par des tests unitaires,
la vérification réelle étant faite en T7.

## T3 — Façade moteur — US-1, US-3, US-4

- `src/engine.rs` : `EngineKind`, `Engine`, `Request`, `process()` qui aiguille vers `crypto::process` ou
  `jar::run`. `crypto.rs` non modifié.
- Tests : mode Interne identique aux vecteurs de référence (non-régression) ; enrobage appliqué une seule
  fois, jamais en double.

**Fini quand** CA-1.2 à CA-1.4 et CA-3.4 sont verts.

## T4 — Prérequis et vérification — US-5

- Détection de `java` (présence + version lue sur stderr), vérification du JAR par un appel sans argument
  (`Usage:` + code 1 = valide ; `ClassNotFoundException` = invalide ; échec de lancement = Java inutilisable).
- État `verified` remis à faux à chaque changement de moteur ou de JAR.

**Fini quand** CA-5.2 et CA-5.3 sont couverts, y compris les trois issues distinctes.

## T5 — Interface — US-1, US-2, US-5

- Sélecteur Interne / JAR, bloc JAR (chemin en lecture seule, « Choisir le JAR… », « Vérifier », badge
  d'état), encart de prérequis repliable.
- Sélecteur de fichier : `egui-file-dialog` (repli documenté : champ de saisie si incompatible avec egui 0.29).
- Le reste de l'écran est inchangé (CA-1.3).

**Fini quand** l'application se lance, mémorise le chemin, et refuse l'opération sans vérification.

## T6 — Exécution non bloquante — US-6

- Appel dans un fil, résultat par `mpsc`, `ctx.request_repaint()`, bouton désactivé et libellé
  « en cours… » pendant le calcul.

**Fini quand** CA-6.3 est vérifié à la main avec un JAR volontairement bloquant (équivalent `sleep`).

## T7 — Recette croisée — US-7

- Tests d'intégration activés par `MULESOFT_JAR` + `java` présents, sinon `SKIP` propre.
- Trois vecteurs, déchiffrement, round-trip avec et sans IV aléatoire, équivalence stricte des deux moteurs,
  cas d'erreur.

**Fini quand** CA-7.1 à CA-7.4 passent sur le JAR réel fourni par Ludovic.

## T8 — Documentation — transverse

- `documentation/04-moteur-jar.md`, section « Mode JAR » du `README.md`, encart de renvoi dans
  `documentation/02-specifications-iteration-1.md`, journal Obsidian.

**Fini quand** un lecteur qui n'a pas suivi l'itération sait installer Java, choisir le JAR, vérifier et
comprendre les erreurs.

## T9 — Clôture — transverse

- `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` complet.
- Commit conventionnel sur `feat/moteur-jar`. **Aucune release, aucun tag, aucun push de release** avant
  validation en `main`.

## Couverture

| US | Tâches |
|---|---|
| US-1 | T3, T5 |
| US-2 | T1, T5 |
| US-3 | T2, T3, T7 |
| US-4 | T2, T3, T7 |
| US-5 | T4, T5, T8 |
| US-6 | T2, T6 |
| US-7 | T7 |
