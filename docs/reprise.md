# Reprendre le projet

État au 25 décembre 2026, fin de matinée. À lire au début d'une nouvelle discussion, après `CLAUDE.md`. À mettre à jour (ou à effacer) quand ce n'est plus vrai.

## Suite du 25 décembre 2026 : finie, à essayer

**Lire d'abord `docs/vagues/suite-2026-12-25.md`** (décisions de l'utilisateur, onze étapes, choix faits sans lui à relire). Branche `suite/finitions`, empilée après `nuit/ia-suite` et envoyée sur GitHub, pas dans `main`. Dernier contrôle complet : 2 116 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.

- Fait : finitions (noir et laser, show qui se croyait modifié, barre du haut sur deux lignes, fusions Produit et Écran, quatre gros fichiers découpés, CMY et ambre, retard d'une sortie, vidéos prêtes d'avance), lien OSC avec MadMapper et entre PC et sa commande pour l'IA, colonne de droite en croquis B (épinglés, MIDI et tempo au clic droit), coupure des lasers d'une touche MIDI, de la manette ou du téléphone.
- Programmes compilés depuis cette branche le 25 décembre à 11 h 15 : `~/softlight-wt/nuit/target/release/` (`softlight`, `sl-mcp`, `sl-test`), avec le lien `materiaux` décrit plus bas.
- Attend l'utilisateur : l'essai (`docs/vagues/essai-nuit-2026-12-25.md`, dont les parties « Colonne de droite » et laser) ; ses réponses au croquis « Lumières et patch » et aux petites idées (`docs/vagues/propositions-2026-12-25.md`, sections 6 et 7). Rien de nouveau ne se code avant (`CLAUDE.md`).

## Nuit du 25 décembre 2026 : finie, à essayer

**Lire d'abord `docs/vagues/nuit-2026-12-25.md`.** La feuille de route est codée d'une traite dans `~/softlight-wt/nuit`, sur des branches `nuit/…` empilées, pas fusionnées dans `main` ; envoyées sur GitHub le 25 décembre (décision de l'utilisateur), comme `suite/finitions` qui les contient. Toutes sont finies ; la dernière, `nuit/ia-suite`, contient les autres. Dernier contrôle complet : 2 045 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.

- Programmes compilés depuis cette branche : `~/softlight-wt/nuit/target/release/` (`softlight`, `sl-mcp`, `sl-test`). Un lien `materiaux` posé à côté d'eux le 25 décembre mène aux matériaux de l'utilisateur (`~/softlight/materiaux`). Sans lui, softlight prend le dossier `materiaux` de la copie de travail, vide, et joue les copies rangées dans le show, parfois anciennes. Le lien n'est pas dans Git : le refaire si le dossier `target` est effacé.
- Suite : la procédure d'essai avec l'utilisateur, `docs/vagues/essai-nuit-2026-12-25.md`.
- Avant de fusionner dans `main` : monter le numéro de format du canevas (`plan-vague3.md`, règle 4). Un softlight plus ancien ouvre un show de ces branches, mais oublie en l'enregistrant ce qu'il ne connaît pas, les grandes timelines par exemple.
- L'OSC est branché dans l'application depuis le 25 décembre, sur la branche `suite/finitions` (fenêtre « Lien OSC » du menu ☰) : lien avec MadMapper et entre PC (point 6 plus bas), à essayer. Il n'est pas dans `main`.

Ce qui suit date d'avant cette nuit.

## Où on en est (24 décembre 2026)

- Vague 1 (pont IA, tubes, matériaux, BPM au son et enchaînement auto, OSC, installateurs) et mode invité de la vague 2 : dans `main`. Relus par Claude le 19 décembre, deux défauts du mode invité corrigés.
- Vague 3 : `invite-memo` (mode invité mémorisé) et `cue-tenue` (cue tenue tant qu'on appuie) fusionnées. Les autres branches passent après l'ergonomie. Version Mac fabriquée sur GitHub (`.github/workflows/mac.yml`, `packaging/macos/fabriquer-app.sh`), utilisée à la soirée du 20 décembre sur un MacBook (macOS la bloque au premier lancement : « Ouvrir quand même »).
- **Prochain travail : `docs/roadmap.md`**, qui fait foi pour l'ordre et les priorités : fluidité (découpes, tempo), puis choix des médias, puis les autres écrans. Codé par Claude. `docs/plan-vague3.md` garde les règles de code et le détail des nouveautés.
- **Suite du 24 décembre** :
  - Dans `main` : découpes gardées en mémoire, tempo stable avec ÷2 et ×2.
  - Branche `ergonomie/medias` fusionnée dans `main` le 24 décembre : la grande grille d'images est complète (recherche, dossiers, plusieurs surfaces, favoris, récents, aperçu animé, Essayer / Envoyer). Vérifiée par les tests et par des images dessinées hors écran, à essayer par l'utilisateur avant de fusionner.
  - Branche `ergonomie/banques` fusionnée dans `main` le 24 décembre : banques de scènes et de cues en tableau de cases (`docs/roadmap.md`, 2.2 ; mode d'emploi dans `docs/softlight.md`). Vérifiée par les tests (clics et glissers simulés) et par des images dessinées hors écran, à essayer par l'utilisateur.
  - À essayer, grille et banques ensemble : `cd ~/softlight && ~/softlight-wt/target-banques/release/softlight`. Taille des images, étoile des favoris, vidéo qui bouge sous la souris, « Essayer » puis « Envoyer » avec une sortie vidéo ouverte, ÷2 et ×2 avec « Son du PC », la fluidité avec un masque très détaillé ; dans les banques : lancer deux cues d'une même colonne, glisser une case, changer de banque pendant que ça joue, taille des cases, couleurs.
  - Prochain écran, choisi par l'utilisateur : **dessin et calage** (`docs/roadmap.md`, 2.3).
  - Branche `ergonomie/calage` : dessin et calage codés, à essayer par l'utilisateur avant de fusionner. Partie avant la publication : la mettre à jour avec `main`.
- **Publié le 25 décembre** sous GPLv3, annoncé comme bêta (`README.md`, `LICENSE`, `THIRD_PARTY.md`). Le dépôt est public : ne plus écrire d'information personnelle dans les fichiers ni dans les messages de commit.
- **À faire ensuite, dans l'ordre** :
  1. ~~Corriger la capture automatique~~ (`SOFTLIGHT_APERCU` remettait la « Source du tempo » sur Manuel) : fait sur `nuit/corrections`, pas encore dans `main`. D'ici la fusion, lancer les captures de `main` avec `XDG_CONFIG_HOME` et `XDG_DATA_HOME` vers un dossier temporaire.
  2. Proposer une version bêta Windows et Mac dans les Releases GitHub (accord de l'utilisateur à demander).
  3. Ajouter à la page d'accueil les photos et vidéos de soirée que l'utilisateur fournira.
  4. Faire essayer softlight et recueillir les retours dans les Issues.
- `commun` n'a pas reçu `main` depuis le 19 décembre (partition non montée le 25) : `git push commun main` quand elle l'est.
- Dépôt en ligne public : `github` (https://github.com/mrfrenchbox/softlight). Copie Windows : `commun` (dépôt local partagé entre Windows et Linux).
- Dernier contrôle complet (24 décembre, branche `ergonomie/banques`) : 1 755 tests réussis, 0 échec, `clippy` sans avertissement, version Windows qui compile (`cargo check --target x86_64-pc-windows-gnu -p softlight`).
- Soirée du 20 décembre : softlight a projeté de 2 h 34 à 8 h 08 (Mac, puis PC Windows). Le suivi du tempo au son et le pont IA ont servi. Pas de retour écrit sur les tubes, le mode invité, la cue tenue et OSC.
- Programme compilé : `cargo build --release -p softlight -p sl-test`.

## Demandes du 14 décembre 2026 (historique)

> Remplacé par `docs/roadmap.md` pour l'ordre. Les points 1 à 5 et 7 sont codés depuis (le point 5 complété la nuit du 25 décembre). Point 6 : branché le 25 décembre sur `suite/finitions` (fenêtre « Lien OSC »), à essayer avec MadMapper. Gardé pour le détail de ce que l'utilisateur voulait.

Première vraie soirée avec softlight le 12-13 décembre : 2 lyres Hero Spot 90, 3 tubes LED, 2 PAR, 9 scènes, boîtier Sunlite. Bilan de l'utilisateur : très content, les scènes automatiques et la manette surtout. Show et script : `Documents/softlight-show-2026-12-13/`. Le script `bpm-carte-son.ps1` faisait de l'extérieur ce que softlight ne sait pas faire : s'en servir comme référence de comportement.

Écrit avant la vague 1 : rien n'était codé. Chaque point se discute avant (`CLAUDE.md`, façon de travailler). **On commence par les tubes** : choix de l'utilisateur. Le reste de l'ordre est proposé, pas validé.

| Ordre | Sujet | Ce que l'utilisateur veut | Ce qu'on sait déjà |
|---|---|---|---|
| 1 | **Tubes et barres sur le plan** | Les tourner et les placer comme dans la vraie déco, pour que les effets vidéo suivent leur place | Une barre est toujours horizontale et longue de 1,10 m (`canvas_draw.rs` `BAR_LENGTH`, `patch_bridge/rows.rs` `BAR_BODY`, `pixel_map.rs`). Il faut l'angle et la longueur par projecteur, dans le dessin, la lecture des pixels, l'historique et le fichier de show (anciens shows inchangés). Décidé : à la souris sur le plan, on déplace le tube, on l'étire par ses coins (longueur et proportions), et une petite poignée à côté le fait tourner. La taille d'origine suffit le plus souvent. À vérifier avec lui : le sens du pixel 1 |
| 2 | Show complet avec ses matériaux | (proposé) Ne plus rouvrir un show sans ses matériaux | Le 14 décembre, 25 matériaux manquaient et l'utilisateur a seulement vu « des trucs manquer » : l'alerte n'est qu'une ligne de la barre d'état (`files.rs`) |
| 3 | BPM automatique et scènes qui s'enchaînent | Le show tourne seul quand il n'est pas devant | Le script : BPM depuis une entrée son, scène changée sur un temps tous les 16 temps |
| 4 | Manette pour les invités | Ils jouent, ils lâchent, le show reprend tout seul. Scènes, effets, lyres, couleurs : tout doit être configurable, sans limite imposée | Reprise après 30 s dans le script. Manquent : « scène précédente », une cue tenue tant qu'on appuie (aujourd'hui elle se lance et s'arrête seulement), la reprise automatique |
| 5 | IA branchée sur softlight | Claude fait tout en direct, comme à la soirée, mais sans captures d'écran ni clics, trop chers en tokens | Piste : une porte locale où l'IA lit le show en texte et envoie des ordres (créer une scène, régler, lancer), par exemple un serveur MCP. Pas d'IA dans le logiciel. Le noir d'urgence reste au-dessus ; les changements doivent pouvoir s'annuler |
| 6 | Lien avec MadMapper et entre PC | BPM, scènes et couleurs partagés dans les deux sens | OSC, déjà prévu au cahier des charges (4.10), pas commencé |
| 7 | Grande timeline | Chaque matériau et chaque effet réglé séparément dans le temps, placement et rotation compris | Cahier des charges, section 6, point 1. Aujourd'hui la géométrie n'est pas animable, par choix (4.9) : à rediscuter |

Aussi demandé, sans ordre :

- **Jouer en direct au contrôleur MIDI**, et laisser les scènes tourner quand il s'absente. Il n'en avait pas à la soirée : le MIDI n'est toujours pas essayé.
- **Balayages de lyres qui se suivent** : à régler ensemble, lyres branchées. Essayer d'abord Vague pan et Vague tilt avec « Décalé » (panneau Palettes).
- ~~**Lyre à roue qui suit l'image**~~ : **annulé le 19 décembre** par l'utilisateur : changer de filtre au rythme de l'image userait les moteurs. D'autres façons de relier lumière et image seront discutées plus tard.
- **Laser** : voulu. Il n'en avait pas à la soirée.
- **Calage par webcam** : à la soirée, Claude regardait la déco par une webcam et recalait MadMapper dessus. À refaire avec softlight, une fois les points 1 et 5 faits.
- **Windows, Mac, Linux, Android.** Android : une télécommande d'abord (le PC fait le show), puis le logiciel complet plus tard. Linux : jamais essayé.
- **Mac** : installation abandonnée à la soirée, des dépendances manquaient et la connexion était lente. Il faut un paquet complet, sans rien à télécharger ; voir la branche `claude/zip-installers-windows-mac-d59532`. Windows : softlight a bien tourné sur un autre PC portable.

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

Le programme a été lancé sur son écran le 12 décembre et répondait bien, puis a servi toute une soirée. Ces quatre points précis n'ont pas été confirmés. Lui demander :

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
