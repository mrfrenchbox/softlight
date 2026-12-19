# Proposition : vague3/cue-tenue — une cue se tient tant qu'on appuie

## Ce que je vais faire

Chaque cue reçoit un réglage « Déclenchement » : **Bascule** (défaut, comme aujourd'hui : un appui lance/arrête) ou **Tenue** (la cue démarre à l'appui et s'arrête au relâché).

- `Cue` reçoit un champ `trigger: TriggerMode` (`Bascule` | `Tenue`), `#[serde(default)]` = `Bascule` : les anciens shows s'ouvrent inchangés, le numéro de format du canevas ne bouge pas.
- `Show::start_cue(index)` / `Show::stop_cue(index)` remplacent le basculement direct dans `toggle_cue` ; `toggle_cue` reste le comportement bascule.
- **Manette** : bouton appuyé lance, bouton relâché arrête (`pads.rs` ; les cues tenues d'un bouton sont rappelées avec `let_go` quand la manette est débranchée, comme le Flash).
- **MIDI** : appui lance, note off ou valeur 0 arrête — seulement pour une cible `Drives::Cue` dont la cue est en Tenue (`midi/input.rs`). Les autres commandes (scènes, Go, Toggle) ne changent pas.
- **Clavier / palette** : l'appui lance une cue tenue ; softlight ne lit pas le relâché clavier aujourd'hui, elle s'arrête depuis sa carte, une manette ou le MIDI (hypothèse, voir plus bas).
- **Souris sur la carte de la cue** : bouton enfoncé lance, bouton relâché arrête (état de pression mémorisé par carte via les données d'egui entre les frames). Clic rapide = flash.
- **Inspecteur de la cue** : boutons « Bascule / Tenue (tant qu'on appuie) ». Carte : la mention « tenue » s'ajoute au détail quand la cue est en Tenue.
- En mode invité, les cues tenues sont permises (aucun changement : les règles de l'invité s'appliquent déjà aux boutons lancements de cues).
- Priorité inchangée : une cue tenue reste une cue (niveau 3, après la main et le noir/master).
- Docs : `docs/softlight.md` (sections Cues et Manettes), ce fichier complété à la fin.

## Fichiers touchés

- `apps/softlight/src/model.rs` : `Cue.trigger`, énumération `TriggerMode`
- `apps/softlight/src/model/playback.rs` : `start_cue`, `stop_cue`, `toggle_cue` bâti dessus
- `apps/softlight/src/pads.rs` : cues tenues par bouton, rappel au relâché et au débranchement
- `apps/softlight/src/midi/input.rs` : arrêt au relâché (note off / 0) d'une cible cue en Tenue
- `apps/softlight/src/scenes_ui.rs` : carte de la cue (appui / relâché, détail « tenue »)
- `apps/softlight/src/inspector.rs` : choix du déclenchement dans le panneau de la cue
- `apps/softlight/src/main.rs` : `Action::ToggleCue` lance au lieu de basculer quand la cue est en Tenue
- `apps/softlight/src/model/tests.rs`, `apps/softlight/src/pads/tests.rs`, `apps/softlight/src/midi/targets.rs` : tests

## Choix pris sans François (hypothèses)

1. **Clavier** : les raccourcis clavier ne lisent que l'appui (`keys.rs`, `pressed_once`/`key_pressed`), il n'y a pas de relâché à exploiter aujourd'hui. Une cue tenue lancée au clavier ou depuis la palette se lance à l'appui et s'arrête depuis un autre déclencheur (carte, manette, MIDI). À confirmer avec François.
2. **Souris** : appui sur la carte lance, relâché arrête même si la souris a quitté la carte entre-temps ; un clic rapide produit un flash (lancement puis arrêt immédiats).
3. **Gâchette L2/R2** : une cue tenue sur une gâchette se lance quand elle passe au-delà de la moitié, mais ne s'arrête pas à son relâché (le dépassement est le seul événement, comme le basculement d'aujourd'hui). Marginal : une gâchette pilote plutôt une intensité.
4. **Pont IA (`ai_bridge`)** : `ToggleCue` garde le comportement bascule (start si Tenue et arrêtée, stop si lancée) — la télécommande véritable (4.3) gérera posé/levé.

## Reste à faire dans cette branche (étapes)

- [ ] model + playback : champ `trigger`, `start_cue`/`stop_cue`, tests modèle et ancien show
- [ ] pads : appui/relâché manette, débranchement, tests pads
- [ ] midi : arrêt au relâché d'une cible cue en Tenue, tests cibles MIDI
- [ ] UI : carte de la cue (appui/relâché) et inspecteur (Bascule/Tenue)
- [ ] docs : `docs/vagues/cue-tenue.md` complétée, `docs/softlight.md` (Cues, Manettes)
- Vérifications : `cargo test --workspace`, `cargo clippy --workspace --all-targets` sans avertissement, `cargo check --target x86_64-pc-windows-gnu -p softlight`
