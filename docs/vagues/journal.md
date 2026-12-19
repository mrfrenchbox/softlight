### Samedi 19 decembre 2026, 22:30 — vague3/cue-tenue — d3031be
- Fait : la cue porte un champ `trigger` (`Bascule` par défaut, `Tenue` possible) ; `Show::start_cue` / `Show::stop_cue` lancent et arretent une cue ; la manette lance a l'appui et arrete au relache, et relache ses cues tenues quand elle est debranchee ; les tests model et pads passent.
- Fichiers : apps/softlight/src/model.rs, apps/softlight/src/model/playback.rs, apps/softlight/src/pads.rs, apps/softlight/src/pads/tests.rs, apps/softlight/src/model/tests.rs, docs/vagues/cue-tenue.md, docs/vagues/journal.md
- Tests : model::tests 24 passes, 0 echec ; pads::tests 36 passes, 0 echec
- Hypotheses : clavier et palette lancent mais n'arretent pas une cue tenue (pas d'evenement relache clavier aujourd'hui) ; souris sur la carte lance au clic-enfonce et arrete au relache ; gachettes L2/R2 lancent au depassement mais n'arretent pas ; le pont IA garde le basculement.
- Reste a faire dans cette branche : MIDI (arret au relache d'une cible Cue en Tenue), UI (carte de la cue appui/relache, inspecteur Bascule/Tenue), docs/softlight.md, verifications clippy et Windows, journal final.
