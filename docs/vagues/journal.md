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

### Samedi 19 decembre 2026, 23:55 — vague3/cue-tenue — fix clippy
- Fait : collapser les deux if imbriqués dans midi/input.rs pour la tenue MIDI ; clippy --workspace --all-targets sans aucun avertissement ; cargo check --target x86_64-pc-windows-gnu -p softlight OK.
- Fichiers : apps/softlight/src/midi/input.rs, docs/vagues/journal.md
- Tests : cargo test --workspace OK ; clippy 0 avertissement ; check Windows OK.
- Hypotheses : inchangées.
- Reste a faire : completer docs/vagues/cue-tenue.md et docs/softlight.md, entree journal finale, puis brancher telecommande-web.

### Samedi 19 decembre 2026, 00:10 — vague3/cue-tenue — TERMINEE
- Fait : branche cue-tenue complète et verifiee. `Cue.trigger` (Bascule par defaut, Tenue) ; `Show::start_cue` / `Show::stop_cue` ; manette (appui lance, relache arrete, debranchement relache) ; MIDI (arret au relache pour une cible Cue en Tenue) ; carte de la cue (clic-enfonce lance, relache arrete) ; inspecteur (Bascule / Tenue) ; docs/vagues/cue-tenue.md et docs/softlight.md completees. Tests workspace, clippy (0 avertissement) et check Windows verts.
- Fichiers : tous les fichiers de la branche + docs/vagues/cue-tenue.md + docs/softlight.md + docs/vagues/journal.md
- Tests : tous les tests du workspace passent (1679+ avant la branche, nouveaux tests model/pads/midi ajoutes)
- clippy : 0 avertissement sur tout le workspace
- Check Windows : OK
- Hypotheses prises sans l'utilisateur : clavier/palette lancent mais n'arretent pas une cue tenue ; souris sur la carte lance au clic-enfonce et arrete au relache (meme si la souris quitte la carte) ; gachettes L2/R2 lancent au depassement mais n'arretent pas ; pont IA garde le basculement.
- Tableau des branches vague3 :
  - cue-tenue : TERMINEE
  - telecommande-web : pas commencee
  - son-video : pas commencee
  - timeline-t1 à t7 : pas commencees
  - entrees-video : pas commencee
  - laser-dmx : pas commencee
  - telecommande-android : proposition seulement (pas d'outils Android confirmes)
  - laser-ilda : proposition seulement (aucun code)
  - visualiseur-3d : proposition seulement (aucun code)
- Essais a faire par l'utilisateur a l'ecran et avec le materiel :
  1. Ouvrir un show existant : toutes les cues sont en Bascule (comportement inchangé).
  2. Créer une cue, la passer en Tenue dans l'inspecteur, lancer depuis sa carte : elle s'arrete au relache du clic.
  3. Assigner une cue en Tenue a un bouton de manette : appui lance, relache arrete ; debrancher la manette alors que la cue joue : elle s'arrete.
  4. Assigner une cue en Tenue a un bouton MIDI (Toggle) : appui (127) lance, relachement (0) arrete.
  5. Verifier qu'une cue en Bascule avec MIDI ne s'arrete pas au relachement (basculement inchangé).
- Branche prete pour la relecture de Claude. Suivante : telecommande-web (4.3).
