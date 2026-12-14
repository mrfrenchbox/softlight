# Reprendre le projet

État au 14 décembre 2026. À lire au début d'une nouvelle discussion, après `CLAUDE.md`. À mettre à jour (ou à effacer) quand ce n'est plus vrai.

## Où on en est

- Tout est dans `main`, rien en attente. Pas de dépôt en ligne.
- Dernier contrôle complet (12 décembre) : 1 532 tests réussis, 4 ignorés, `clippy` sans avertissement.
- Programme compilé ce jour-là : `target/release/softlight.exe`. Pour le refaire : `cargo build --release -p softlight -p sl-test`.
- L'utilisateur a **plein de choses à ajouter**, pas encore dites. Commencer par les lui demander, puis en parler une par une avant de coder.

## Fait le 12 décembre 2026

Audit Ponytail de tout le projet : 9 points, tous corrigés.

| Changement | Où |
|---|---|
| En Live, « Nouveau show » (Ctrl+N), le show de démo et un `.softlight` déposé sont refusés | `files.rs` (`refused_in_live`), `edit_rules.rs` |
| Une sortie réseau porte un seul univers, le nouveau choix remplace l'ancien | `dmx_routes.rs` (`send_to`) |
| Pas de noir vers une sortie qu'un autre univers nourrit encore | `dmx_output.rs` (`fade_removed`) |
| Images lues en arrière-plan, réessayées toutes les 5 s si absentes | `assets/images.rs` |
| Les matériaux continuent si leur dossier est illisible | `media.rs` (`shader_files`) |
| Le texte des scènes inchangées est gardé entre deux contrôles | `document/scene_texts.rs` |
| L'annulation propre au patch est retirée ; seul `history.rs` annule | `crates/sl-show/src/show.rs` |
| `spikes/` a son propre workspace, n'est plus compilé avec le reste | `spikes/Cargo.toml` |
| Tests vidéo en boucle et aller-retour courts rendus stables sur un PC chargé | `crates/sl-video/tests/ffmpeg_play.rs` |

## Pas encore essayé par l'utilisateur

Le programme a été lancé sur son écran le 12 décembre et répondait bien, mais il n'a pas encore dit ce que ses essais ont donné. Lui demander :

1. En Live, Ctrl+N : rien ne se coupe.
2. Deux univers vers la même sortie réseau : le deuxième remplace le premier, sans clignotement.
3. Une grande photo jamais affichée, lancée pendant un mouvement de lyres : le mouvement reste fluide.
4. Ctrl+Z après un changement d'adresse dans la vue Patch : l'ancienne adresse revient.

Les essais plus anciens et ce qui reste à faire sont dans `carte-du-code.md`, section 6.

## Branches pas fusionnées

À ne pas fusionner ni effacer sans demander à l'utilisateur.

- `claude/zip-installers-windows-mac-d59532` (12 décembre, autre discussion) : installateur Windows, matériaux de l'utilisateur dans le zip, installateur Mac revu. Part du `main` du 12 décembre, sans conflit connu. L'installateur Mac n'a jamais été confirmé sur un vrai Mac.
- `chore/rustfmt` (4 décembre) : met en forme tout le code (371 fichiers). Trop vieille, en conflit avec `main` : la refaire plutôt que la fusionner, et à un moment où aucune autre branche n'est en cours.

## Bon à savoir

- Format du canevas : 6. Un show enregistré par ce softlight ne s'ouvre plus dans un softlight plus ancien (format 5, jusqu'au 26 novembre).
- Un ancien show peut encore avoir deux univers sur la même sortie réseau : softlight ne le corrige pas, il faut retirer celui en trop.
- Une vidéo non HAP placée à l'arrêt puis lancée a 0,07 à 0,13 s de retard (démarrage de ffmpeg). Pour un départ sur un top : HAP.
- Le test `a_big_ping_pong_is_played_backwards_by_runs` peut échouer si le PC est très chargé (6 séries de tests à la fois) : le relancer seul avant de chercher un défaut.
- Pas de `python` sur ce PC : `uv run --no-project python`.
- Les fichiers du projet sont parfois en CRLF : un script de remplacement doit garder les fins de ligne.
- Les matériaux de l'utilisateur (`materiaux/*.fs`) ne sont pas dans Git, seulement dans le dossier principal. Lancer softlight depuis là, pas depuis un worktree.
