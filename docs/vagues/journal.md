### Samedi 19 decembre 2026, 22:30 — vague3/cue-tenue — d3031be
- Fait : la cue porte un champ `trigger` (`Bascule` par défaut, `Tenue` possible) ; `Show::start_cue` / `Show::stop_cue` lancent et arretent une cue ; la manette lance a l'appui et arrete au relache, et relache ses cues tenues quand elle est debranchee ; les tests model et pads passent.
- Fichiers : apps/softlight/src/model.rs, apps/softlight/src/model/playback.rs, apps/softlight/src/pads.rs, apps/softlight/src/pads/tests.rs, apps/softlight/src/model/tests.rs, docs/vagues/cue-tenue.md, docs/vagues/journal.md
- Tests : model::tests 24 passes, 0 echec ; pads::tests 36 passes, 0 echec
- Hypotheses : clavier et palette lancent mais n'arretent pas une cue tenue (pas d'evenement relache clavier aujourd'hui) ; souris sur la carte lance au clic-enfonce et arrete au relache ; gachettes L2/R2 lancent au depassement mais n'arretent pas ; le pont IA garde le basculement.
- Reste a faire dans cette branche : MIDI (arret au relache d'une cible Cue en Tenue), UI (carte de la cue appui/relache, inspecteur Bascule/Tenue), docs/softlight.md, verifications clippy et Windows, journal final.

### Samedi 19 decembre 2026, 23:15 — vague3/cue-tenue — 2e73c82
- Fait : `Drives::fire` lance une cue tenue (start_cue) au lieu de basculer ; `act` dans midi/input.rs arrete une cue tenue au relache du bouton MIDI (note off / 0) ; les pads enregistrent les cues tenues par bouton pour les arreter au relache. Tests MIDI boutons ajoutes (tenue et bascule).
- Fichiers : apps/softlight/src/midi/targets.rs, apps/softlight/src/midi/input.rs, apps/softlight/src/pads.rs, apps/softlight/src/midi/tests/buttons.rs, docs/vagues/journal.md
- Tests : midi::tests 69 passes, 0 echec (dont 2 nouveaux pour la tenue MIDI)
- Hypotheses : inchangees par rapport au commit precedent.
- Reste a faire dans cette branche : UI (carte de la cue appui/relache, inspecteur Bascule/Tenue), docs/softlight.md, verifications clippy et Windows, journal final.

### Samedi 19 decembre 2026, 23:45 — vague3/cue-tenue — UI
- Fait : carte de la cue lance au clic-enfoncé et arrete au relache quand la cue est en Tenue (detail affiche « tenue ») ; inspecteur de la cue propose Bascule / Tenue ; Show possede un champ mouse_pressed_cues (etat UI, pas sauvegarde). Tous les tests du workspace passent.
- Fichiers : apps/softlight/src/model.rs (champ mouse_pressed_cues), apps/softlight/src/scenes_ui.rs, apps/softlight/src/inspector.rs, docs/vagues/journal.md
- Tests : cargo test --workspace OK (nombre exact a verifier dans le commit suivant)
- Hypotheses : inchangées.
- Reste a faire dans cette branche : cargo clippy sans avertissement, cargo check Windows, docs/vagues/cue-tenue.md complet, docs/softlight.md, journal final, puis branche suivante.
