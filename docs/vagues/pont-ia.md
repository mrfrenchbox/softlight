# Vague 1 — pont IA (réparé et complété)

## Ce qui a été fait

**Remplacement du pont MCP existant** (commits `3fac92a`, `1997732` sur `main`) par une porte locale multiplateforme, utilisable par un client IA (Claude Code, Claude Desktop, ou tout client MCP).

### Fichiers touchés

- `crates/sl-mcp/src/door.rs` — porte locale (socket Unix sur Linux/Mac, pipe nommé sur Windows), ouverte uniquement à l'utilisateur de la session.
- `crates/sl-mcp/src/link.rs` — ligne vers softlight, ouverte au premier appel, rouverte si softlight ferme et rouvre.
- `crates/sl-mcp/src/mcp.rs` — serveur MCP (outils, requêtes, réponses).
- `crates/sl-mcp/src/protocol.rs` — protocole entre le serveur MCP et softlight (enveloppes, requêtes, réponses, `EffectChoice`).
- `crates/sl-mcp/src/main.rs` — point d'entrée du serveur MCP (stdio JSON-RPC 2.0).
- `crates/sl-mcp/src/lib.rs` — exports publics.
- `crates/sl-mcp/Cargo.toml` — dépendance `interprocess` (remplace `std::os::unix`).
- `apps/softlight/src/ai_bridge/door.rs` — côté softlight de la porte (écoute, connexions, threads).
- `apps/softlight/src/ai_bridge/names.rs` — résolution des noms cibles (groupes, projecteurs, scènes, cues, surfaces, médias).
- `apps/softlight/src/ai_bridge/orders.rs` — exécution des requêtes IA sur le show.
- `apps/softlight/src/ai_bridge/reading.rs` — lecture de l'état du show pour l'IA.
- `apps/softlight/src/ai_bridge/tests.rs` — tests du pont IA.
- `apps/softlight/src/main.rs` — menu « Autoriser l'IA » (ouvre/ferme la porte).
- `apps/softlight/src/shell.rs` — démarrage/arrêt de la porte IA.
- `apps/softlight/src/history.rs` et `apps/softlight/src/history/gesture.rs` — étapes d'annulation pour les changements IA.
- `apps/softlight/src/bars.rs`, `apps/softlight/src/tiles.rs` — actions par le panneau Palettes (réutilisées par l'IA).
- `apps/softlight/src/mcp_listener.rs` — supprimé (remplacé par `ai_bridge/`).
- `docs/softlight.md` — documentation du pont IA (voir ci-dessous).

### Défauts corrigés

1. **Windows ne compile plus** : `std::os::unix` remplacé par `interprocess` (socket Unix / pipe nommé), qui compile sur Windows, Mac et Linux. Vérifié avec `cargo check --target x86_64-pc-windows-gnu`.
2. **Socket dans `/tmp` ouvert à tous** : la porte est maintenant dans le dossier de l'utilisateur (`$XDG_RUNTIME_DIR/softlight` ou équivalent), droits 0700 sur le dossier et 0600 sur la socket (Linux), accès propriétaire seul sur le pipe (Windows). Une autre softlight sur la même session est informée que la porte est prise.
3. **Noir d'urgence** : l'IA peut le **déclencher** (`Blackout` met `blackout = true`), jamais le **lever**. Seul un humain le relève (clavier, manette, écran).
4. **Annulation** : chaque changement fait par l'IA devient une étape de l'historique (`Kind::Setting`), annulable avec Ctrl+Z. Le lancer (scène, cue, master, tempo…) n'est pas une étape, comme à la main.
5. **Accès** : la porte n'est ouverte que lorsque « Autoriser l'IA » est coché dans le menu ☰ de softlight. Le fichier est dans le dossier de l'utilisateur, fermé aux autres.
6. **Pouvoirs** (« tout le jeu, pas le patch ») : couleurs, intensité, attributs, looks (palettes), mouvements, palettes, médias et effets sur les surfaces, opacité, scènes, cues, Go, maître, tempo, noir, vidéo. **Pas** le patch ni le plan.
7. **Verrou partagé** : la lecture et l'écriture par l'IA passent par le fil de la fenêtre, commandes courtes, jamais de blocage du fil de lecture de la lumière. Une commande non prise à temps reçoit « occupé ».

### Tests et vérification

- `cargo test --workspace` : **979 passés, 0 échoué, 2 ignorés**.
- `cargo clippy --workspace --all-targets` : **aucun avertissement**.
- `cargo check --target x86_64-pc-windows-gnu` : **compilé sans erreur**.

### Ce qu'il faudra essayer avec le matériel

- Brancher le boîtier Sunlite SIUDI-DMX OUT et vérifier que l'IA peut lancer une scène et envoyer du DMX.
- Vérifier que le noir déclenché par l'IA ne peut pas être levé par l'IA (uniquement par un humain).
- Tester Ctrl+Z après une commande IA pour confirmer l'annulation.
- Essayer de connecter Claude Code ou Claude Desktop sur `sl-mcp` (voir `docs/softlight.md`, section « Contrôle par IA »).

### Vers la suite

Cette branche est prête pour la fusion dans `main` (tests verts, clippy propre, documentation écrite). Les branches suivantes de la vague 1 (materiaux, tubes, bpm-auto, osc, installateurs) s'appuieront sur ce pont.
