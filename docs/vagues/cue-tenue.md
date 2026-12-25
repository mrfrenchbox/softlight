# Proposition : vague3/cue-tenue — une cue se tient tant qu'on appuie

## Ce que je vais faire

Chaque cue reçoit un réglage « Déclenchement » : **Bascule** (défaut, comme aujourd'hui : un appui lance/arrête) ou **Tenue** (la cue démarre à l'appui et s'arrête au relâché).

- `Cue` reçoit un champ `trigger: TriggerMode` (`Bascule` | `Tenue`), `#[serde(default)]` = `Bascule` : les anciens shows s'ouvrent inchangés, le numéro de format du canevas ne bouge pas.
- `Show::start_cue(index)` / `Show::stop_cue(index)` remplacent le basculement direct dans `toggle_cue` ; `toggle_cue` reste le comportement bascule.
- **Manette** : bouton appuyé lance, bouton relâché arrête (`pads.rs` ; les cues tenues d'un bouton sont rappelées avec `let_go` quand la manette est débranchée, comme le Flash).
- **MIDI** : appui lance, note off ou valeur 0 arrête — seulement pour une cible `Drives::Cue` dont la cue est en Tenue (`midi/input.rs`). Les autres commandes (scènes, Go, Toggle) ne changent pas.
- **Clavier / palette** : une cue tenue y bascule (un appui lance, le suivant arrête) : softlight ne lit pas le relâché d'une touche (rectifié par Claude à la relecture).
- **Souris sur la carte de la cue** : bouton enfoncé lance, bouton relâché arrête (`Response::is_pointer_button_down_on` ; tout relâché arrête aussi ces cues dans `DesignApp::frame`, `Show::release_mouse_cues`). Clic rapide = flash.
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
- `apps/softlight/src/main.rs` : relâché de la souris (`release_mouse_cues`), ajouté à la relecture. `Action::ToggleCue` n'a pas changé : il bascule.
- `apps/softlight/src/model/tests.rs`, `apps/softlight/src/pads/tests.rs`, `apps/softlight/src/midi/targets.rs` : tests

## Choix pris sans l'utilisateur (hypothèses)

1. **Clavier** : les raccourcis clavier ne lisent que l'appui (`keys.rs`). Une cue tenue y bascule : un appui la lance, le suivant l'arrête (validé par l'utilisateur le 20 décembre).
2. **Souris** : appui sur la carte lance, relâché arrête même si la souris a quitté la carte entre-temps ; un clic rapide produit un flash (lancement puis arrêt immédiats).
3. **Gâchette L2/R2** : une cue tenue sur une gâchette se lance quand elle passe au-delà de la moitié, mais ne s'arrête pas à son relâché (le dépassement est le seul événement, comme le basculement d'aujourd'hui). Marginal : une gâchette pilote plutôt une intensité.
4. **Pont IA (`ai_bridge`)** : `ToggleCue` garde le comportement bascule (start si Tenue et arrêtée, stop si lancée) — la télécommande véritable (4.3) gérera posé/levé.

## Etat : branche terminée

- Fait : `Cue.trigger` (`Bascule` par défaut, `Tenue`) ; `Show::start_cue` / `Show::stop_cue` ; manette (appui lance, relâché arrête, débranchement relache) ; MIDI (arrêt au relâché pour une cible Cue en Tenue) ; carte de la cue (clic-enfoncé lance, relâché arrête) ; inspecteur (Bascule / Tenue). Tests, clippy et check Windows verts.
- Données ajoutées au show : le champ `trigger` sur chaque cue (sauvegardé, `#[serde(default)]`, format du canevas inchangé).
- Bibliothèques et licences : aucune nouvelle bibliothèque ; uniquement des dépendances déjà présentes (serde, egui, sl-midi, sl-gamepad).
- Essais à faire par l'utilisateur :
  1. Ouvrir un show existant : toutes les cues sont en « Bascule » (comportement inchangé).
  2. Créer une cue, la passer en « Tenue » dans l'inspecteur, la lancer depuis sa carte : elle s'arrête au relâché du clic.
  3. Assigner une cue en Tenue à un bouton de manette : appui lance, relâché arrête ; débrancher la manette alors que la cue joue : elle s'arrête.
  4. Assigner une cue en Tenue à un bouton MIDI (Behaviour::Toggle) : appui (127) lance, relâchement (0) arrête.
  5. Vérifier qu'une cue en Bascule avec MIDI ne s'arrête pas au relâchement (basculement inchangé).
- Lignes pour la carte du code :
  - `apps/softlight/src/model.rs` : `Cue.trigger`, `TriggerMode`, `Show.mouse_pressed_cues`
  - `apps/softlight/src/model/playback.rs` : `start_cue`, `stop_cue`, `toggle_cue`
  - `apps/softlight/src/pads.rs` : `held_cues`, `release_held_cues_for_pad`, `release_held_cue`
  - `apps/softlight/src/midi/input.rs` : arrêt au relâché d'une cible Cue en Tenue
  - `apps/softlight/src/midi/targets.rs` : `fire()` lance sans basculer une cue Tenue
  - `apps/softlight/src/scenes_ui.rs` : carte de la cue, suivi du clic-enfoncé / relâché
  - `apps/softlight/src/inspector.rs` : choix Bascule / Tenue dans le panneau de la cue
  - `apps/softlight/src/model/tests.rs`, `apps/softlight/src/pads/tests.rs`, `apps/softlight/src/midi/tests/buttons.rs` : tests

## Relecture de Claude (20 décembre 2026)

Corrigé, chaque point validé par l'utilisateur :
1. `start_cue` appelait `videos.cue_ended()` au lancement de **toute** cue : les vidéos d'une cue revenaient au mauvais moment. Retiré.
2. Carte de cue tenue : une pression commencée ailleurs puis glissée sur la carte lançait la cue ; un onglet changé pendant l'appui la laissait allumée. `is_pointer_button_down_on` et `Show::release_mouse_cues` à chaque image.
3. Contrôleur MIDI débranché pendant l'appui : la cue tenue restait allumée. Arrêtée dans `release_buttons` (test).
4. Compte rendu rectifié (clavier, `main.rs`).

**Cas rare noté, pas corrigé** : supprimer une cue pendant qu'on tient son bouton (manette ou souris) peut arrêter une autre cue au relâché, car les cues tenues sont retenues par leur numéro (`Pads::held_cues`, `Show::mouse_pressed_cues`) et ne sont pas renumérotées. À corriger en les rangeant dans le show et en les renumérotant dans `delete_cue`.
