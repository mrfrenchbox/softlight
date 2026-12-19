# Vague 2 — Grande timeline (découpage proposé)

## Objectif

Chaque matériau et chaque effet peut être réglé séparément dans le temps.
**Tout est animable, place comprise** : couleurs, intensité, effets, vitesse, et aussi la place, la taille et l'angle des surfaces et des tubes.
Elle **remplace la règle 4.9** du cahier des charges.

Les anciennes timelines et les anciens shows s'ouvrent sans changement.

## Découpage en étapes

### Étape 1 — Modèle de données : cléframe par attribut

Ajouter dans `sl-show` (ou `sl-engine`) une structure `Keyframe` (temps + valeur) et une map `AttributeId -> Vec<Keyframe>` par fixture/cellule.
- `Values` garde la valeur actuelle (0..=1) ; les keyframes la calculent à un temps donné.
- Les keyframes sont optionnelles : un ancien show sans keyframes s'ouvre et se comporte comme avant.
- Tests : ajout/suppression de keyframe, interpolation linéaire entre deux keyframes, valeur hors keyframes = valeur de repos.

Fichiers touchés : `crates/sl-show/src/render.rs` (ou nouveau module), `crates/sl-show/src/command.rs` (nouvelle commande `SetKeyframe`).

### Étape 2 — Lecture temporelle dans le moteur de rendu

`render` reçoit un `temps` (en secondes ou en frames) et calcule la valeur de chaque attribut en interpolant les keyframes autour de ce temps.
- Le moteur actuel calcule à l'instant T ; il doit pouvoir calculer à un temps quelconque demandé par la timeline.
- Pas de changement pour le rendu à l'instant présent (temps = maintenant).

Fichiers touchés : `crates/sl-show/src/render.rs`, `crates/sl-engine/src/frames.rs`.

### Étape 3 — Édition des keyframes sur le plan et dans l'inspecteur

Dans `apps/softlight/src/` :
- Ajouter un mode "timeline" dans l'inspecteur d'une surface ou d'un tube : placer/supprimer des keyframes sur ses attributs (place, taille, angle, couleur, intensité).
- Sur le plan : indication visuelle qu'un objet a des keyframes (à définir avec l'utilisateur : petit point, contour, etc.).

Fichiers touchés : `apps/softlight/src/inspector_surface.rs`, `apps/softlight/src/inspector_stage.rs`, `apps/softlight/src/canvas.rs`, `apps/softlight/src/canvas_bar.rs`.

### Étape 4 — Lecture de la timeline pendant le show

Une lecture de timeline avance le temps et applique les valeurs interpolées aux attributs des fixtures.
- La timeline peut être jouée, mise en pause, déplacée.
- En live, la timeline est désactivée (comme le plan en edit_rules.rs) : seules les commandes directes s'appliquent.

Fichiers touchés : `apps/softlight/src/timeline.rs`, `apps/softlight/src/timeline_ui.rs`, `apps/softlight/src/playback_thread.rs`.

### Étape 5 — Sauvegarde dans le fichier de show

Les keyframes sont sérialisées dans le format de show, de façon optionnelle (ancien show = pas de keyframes, ouvre normalement).
- Pas de changement du numéro de format si c'est purement additif (à confirmer avec l'utilisateur au moment de la fusion).

Fichiers touchés : `apps/softlight/src/files.rs`, `apps/softlight/src/document.rs`.

### Étape 6 — Tests et validation

- `cargo test --workspace` vert.
- `cargo clippy --workspace --all-targets` sans avertissement.
- Test d'ouverture d'un show du 12-13 décembre (format 6) sans keyframes : il s'ouvre et tourne pareil.
- `docs/softlight.md` et `docs/fiche-*.md` mis à jour.
- `docs/vagues/timeline.md` tenu à jour avec ce qui a été fait.

## Règles à respecter

- Aucun `cargo run` / aucune fenêtre softlight ouverte (garde-fou du projet).
- Un commit par étape vérifiée.
- Les anciens shows s'ouvrent sans changement.
- Tout est animable, place comprise (remplace la règle 4.9 du cahier des charges).

## Questions à valider avant de coder

1. **Numéro de format du show** : l'ajout de keyframes doit-il faire monter le numéro de format du fichier de show, ou peut-il rester additif (ancien show ouvre sans changement) ?
2. **Indicateur visuel sur le plan** : comment l'utilisateur veut-il voir qu'un objet a des keyframes (petit point, contour coloré, autre) ?
3. **Unité de temps** : secondes, frames, ou temps musical (temps) ?

Dès que tu valides ce découpage (et ces réponses), je crée la branche `vague2/timeline` et je code étape par étape.
