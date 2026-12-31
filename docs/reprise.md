# Reprendre le projet

État au 31 décembre 2026. À lire au début d'une nouvelle discussion, après `CLAUDE.md`. À mettre à jour (ou à effacer) quand ce n'est plus vrai.

## Où on en est

**31 décembre 2026 : tout se code, sans attendre les essais** (décision de l'utilisateur). Ordre et état des lots : le tableau en haut de `docs/roadmap.md`. Une branche par lot, empilées.

**Tout est dans `main` depuis le 31 décembre au soir**, à la demande de l'utilisateur, en une seule fusion (`e2fa867`). `main` d'avant : `ec4cca8`. Relu deux fois par une autre session, plus rien de bloquant. Contrôle avant la fusion : 2 503 tests réussis, 0 échec, 14 à la demande, `clippy` sans avertissement, la version Windows compile et s'ouvre sur un Windows virtuel.

**Bêta du 31 décembre en ligne** : étiquette `beta-2026-12-31` sur `b4d7f09`, Windows, Mac et Linux, fabriquées par GitHub depuis `main`. Pas encore lancée sur un vrai PC Windows ni un vrai Mac.

**À faire** :
- faire dépendre une version par étiquette `v*` de `verifications.yml` ;
- rendre `a_big_ping_pong_is_played_backwards_by_runs` (`crates/sl-video/tests/ffmpeg_play.rs`) moins sensible à une machine lente : il a échoué une fois sur GitHub, puis réussi sans changement.

- **Lot 1**, `suite/essai-automatique` (copie `~/softlight-wt/essai-automatique`) : fait, voir `docs/vagues/essai-automatique.md`.
- **Lot 2**, `suite/laser` (copie `~/softlight-wt/laser`), partie du lot 1 : codé, jamais essayé sur un laser, voir `docs/vagues/laser.md`. Canevas au **format 9**. ShowNET pas écrit : attend le SDK de Laserworld.
- **Lot 3**, `suite/projecteurs` (copie `~/softlight-wt/projecteurs`), partie du lot 2 : codé, voir `docs/vagues/projecteurs.md`. Fichier de show au **format 5** (patch) : mettre le PC et le Mac à jour ensemble.
- **Lot 4**, `suite/telephone-et-controleur` (copie `~/softlight-wt/telephone`), partie du lot 3 : voir `docs/vagues/telephone-et-controleur.md`. Fiche pour un collègue : `docs/fiche-madmapper.md`.
- **Lot 5**, `suite/ndi-spout-syphon` (copie `~/softlight-wt/ndi`), partie du lot 4 : NDI dans les deux sens. Voir `docs/vagues/ndi.md`.
- **Lot 6**, `suite/voir-en-3d` (copie `~/softlight-wt/trois-d`), partie du lot 5 : le plan part en fichier MVR pour BlenderDMX. Voir `docs/vagues/voir-en-3d.md` et `docs/fiche-3d.md`.
- **Suite des lots 5 et 6**, `suite/spout-et-syphon` (copie `~/softlight-wt/partage`), partie du lot 6, **contient tout** : Spout et Syphon à côté de NDI (`docs/vagues/spout-et-syphon.md`), vue 3D en direct (`docs/vagues/vue-3d.md`).
- **Attend l'utilisateur** : `docs/essai-a-cocher.md` (un quart d'heure à l'écran) et `docs/essais-materiel.md`.

La suite de cette page date du 27 décembre.

**Tout est dans `main` depuis le 26 décembre 2026**, à la demande de l'utilisateur (« mets tout à jour ») : la nuit et la suite du 25 décembre (`nuit/…`, `suite/finitions`), fusionnées en une fois pour pouvoir revenir en arrière d'un seul coup. `main` d'avant : `001a130`. Contrôle complet avant la fusion : 2 117 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.

- **Vérifié surtout par les tests** : l'utilisateur a lancé cette version trois fois le 25 décembre (une fois avec le show du 20 décembre et un vidéoprojecteur), sans compte rendu point par point. L'essai pas à pas reste à faire : `docs/vagues/essai-nuit-2026-12-25.md`.
- **Ce qui a été fait** : `docs/vagues/nuit-2026-12-25.md` et `docs/vagues/suite-2026-12-25.md` (décisions, choix faits sans l'utilisateur à relire avec lui).
- **Canevas au format 7** : un show enregistré par cette version ne s'ouvre pas dans une plus ancienne, dont les versions d'essai en ligne (Windows du 20 décembre, Mac du 25). Mettre tous les ordinateurs à jour ensemble. Les sept shows de l'utilisateur (12-13 et 20 décembre) s'ouvrent avec tout, vérifié sur des copies.
- **Bêta en ligne depuis le 26 décembre**, avec son accord : [beta-2026-12-26](https://github.com/mrfrenchbox/softlight/releases/tag/beta-2026-12-26), Windows et Mac, fabriquée par GitHub depuis `main` (`ef0b059`). Pas encore lancée sur un vrai PC ni un vrai Mac. Pour la prochaine : `docs/vagues/suite-2026-12-26.md`, lot E.
- **Programme** : `cd ~/softlight && cargo build --release -p softlight -p sl-mcp -p sl-test`, puis `target/release/softlight` lancé depuis `~/softlight`. Il y trouve tout seul les matériaux de l'utilisateur (`~/softlight/materiaux`), sans le lien posé dans la copie `nuit`.

**Codé le 26 décembre, dans `main` depuis le 27** : la branche `suite/lumieres-et-patch`, partie de `main`, qui contient aussi `suite/ajouter-et-tourner`. L'utilisateur a validé les croquis le même jour. Rien n'a été vu dans la fenêtre, seulement en images dessinées hors écran.

- Lot A : « Ajouter » des médias (fichiers, dossier), le rond pour tourner une surface, les listes lisibles.
- Lot B : la fiche d'un projecteur, une seule sélection pour le plan et le patch, la carte d'un univers.
- Corrigé en chemin : 34 de ses vidéos refusées avec ffmpeg 9 ; les images transparentes cachaient ce qui est dessous ; « Reset » et « Lampe » ne partaient jamais, et une palette ne se renommait pas (la bêta en ligne a ces défauts).
- Contrôle complet : 2 234 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.
- Canevas au format 8 (angle des surfaces, `suite-2026-12-26.md`, A2) : la bêta du 26 décembre n'ouvre pas ces shows.

**Codé le 26 décembre au soir, avec son accord** : la branche locale `suite/shownet-dmx`, partie de `suite/lumieres-et-patch`. Le type intégré « Laser ShowNET » (DJ, 19 canaux ; professionnel, 34), d'après les tableaux de Laserworld. Son laser : Laserworld DS-1000RGB MK5, ShowNET intégré. Jamais essayé sur le laser : comparer d'abord les canaux, faisceau vers un mur. Contrôle complet : 2 240 tests réussis, 0 échec, `clippy` sans avertissement.

**Corrigé le 27 décembre, avec son accord** : la branche locale `suite/quatre-defauts`, partie de `suite/shownet-dmx`. Jamais vu dans la fenêtre.

- Les réglages d'un matériau faits sur une surface ne passent plus au matériau suivant (à la main, par une cue, une timeline ou un fondu). Reste un cas : un réglage tenu par un contrôleur MIDI pendant qu'une cue change le média.
- « Entière » laisse voir ce qui est dessous autour de l'image, au lieu de bandes noires (les vignettes gardent les leurs). Un show qui s'en servait pour cacher le dessous change d'aspect.
- Dans un fondu, une image monte de 0 sur une surface vide et descend à 0 si la scène suivante n'en a pas ; ce qui ne se fond pas change à mi-fondu (`model/fades.rs`).
- Le bouton « Auto » du haut demande avant de démarrer.
- Contrôle complet : 2 248 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.

**Commencé le 27 décembre, à sa demande** : l'appli Android (lot C1), sur la branche locale `suite/annonce-reseau`, partie de `suite/quatre-defauts` (copie `~/softlight-wt/android`). Fait : softlight s'annonce sur le réseau local quand la télécommande est allumée (`crates/sl-remote/src/announce.rs`). L'appli est écrite aussi (`android/`, voir la carte du code) et se fabrique ; jamais lancée sur un téléphone. Reste : la fabriquer par GitHub (`android.yml`, à l'envoi de la branche), l'essayer, puis sa clé de signature (secrets `ANDROID_CLE_B64` et `ANDROID_CLE_MDP`). Sans la clé, chaque version demande de désinstaller la précédente.

**Tout est dans `main` depuis le 27 décembre 2026**, à la demande de l'utilisateur (« que le GitHub soit la dernière version »), avant son essai : les branches `suite/lumieres-et-patch`, `suite/shownet-dmx`, `suite/quatre-defauts` et `suite/annonce-reseau`, en une seule fusion. `main` d'avant : `e312e62`. Canevas au **format 8**. Contrôle complet : 2 252 tests réussis, 0 échec, `clippy` sans avertissement, la version Windows compile.

**Bêta du 27 décembre** : étiquette `beta-2026-12-27`, Windows, Mac et Linux (`packaging/linux/`, `.github/workflows/linux.yml`), fabriquées par GitHub depuis `main`.

**Prochain travail** : étape 1 de `docs/roadmap.md` (réécrite le 27 décembre), l'essai avec lui puis les corrections. Étape 2 : les trois formulaires sont en ligne ; la fenêtre « Donner mon avis » (`feedback.rs`) est codée sur la branche `suite/donner-mon-avis`, vérifiée par les tests et en images, à essayer avec lui avant la fusion. Ensuite le laser, qui attend le modèle de son boîtier ILDA et ce qu'il veut projeter d'abord, puis NDI. Rien de nouveau ne se code sans l'accord de l'utilisateur (`CLAUDE.md`).

**Attend l'utilisateur** :

1. L'essai pas à pas, celui de la suite et celui de la nuit du 25 décembre.
2. Son matériel, avant tout croquis : quel boîtier laser ILDA en USB, quel contrôleur MIDI, quelle caméra réseau ou quel programme qui envoie du NDI ou du Spout.
3. ~~Retirer de la page des versions les deux essais de décembre (Windows du 20, Mac du 25).~~ Fait le 27 décembre, avec son accord ; leurs étiquettes git restent.
4. Des photos et vidéos de soirée pour la page d'accueil ; l'image actuelle montre la colonne de droite d'avant le 25 décembre.
5. Faire essayer softlight et recueillir les retours dans les Issues.

**Dépôts** : `github` (https://github.com/mrfrenchbox/softlight, public depuis le 25 décembre sous GPLv3, annoncé comme bêta : aucune information personnelle dans les fichiers ni dans les messages de commit) et `commun` (copie locale partagée entre Windows et Linux, sur la partition Commun).

**Soirée du 20 décembre** : softlight a projeté de 2 h 34 à 8 h 08 (Mac, puis PC Windows). Le suivi du tempo au son et le pont IA ont servi. Pas de retour écrit sur les tubes, le mode invité, la cue tenue et OSC.

## Demandes du 14 décembre 2026 (historique)

> Remplacé par `docs/roadmap.md` pour l'ordre. Les points 1 à 5 et 7 sont codés depuis (le point 5 complété la nuit du 25 décembre). Point 6 : branché le 25 décembre (fenêtre « Lien OSC »), à essayer avec MadMapper. Gardé pour le détail de ce que l'utilisateur voulait.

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

## Branches

Tout ce qui est sur GitHub est contenu dans `main`, sauf `vague2/timeline` (cléframes du 19 décembre, abandonnées). Les anciennes branches peuvent être effacées sans rien perdre, avec l'accord de l'utilisateur.

Dans `commun`, à ne pas fusionner ni effacer sans lui demander :

- `claude/zip-installers-windows-mac-d59532` (12 décembre, autre discussion) : installateur Windows, matériaux de l'utilisateur dans le zip, installateur Mac revu. Part du `main` du 12 décembre, sans conflit connu. L'installateur Mac n'a jamais été confirmé sur un vrai Mac.
- `chore/rustfmt` (4 décembre) : met en forme tout le code (371 fichiers). Trop vieille, en conflit avec `main` : la refaire plutôt que la fusionner, et à un moment où aucune autre branche n'est en cours.

## Bon à savoir

- Format du canevas : 8 (`document::FORMAT` dit ce que chaque numéro a changé).
- Un ancien show peut encore avoir deux univers sur la même sortie réseau : softlight ne le corrige pas, il faut retirer celui en trop.
- Une vidéo non HAP placée à l'arrêt puis lancée a 0,07 à 0,13 s de retard (démarrage de ffmpeg). Pour un départ sur un top : HAP.
- Le test `a_big_ping_pong_is_played_backwards_by_runs` peut échouer si le PC est très chargé (6 séries de tests à la fois) : le relancer seul avant de chercher un défaut.
- Pas de `python` sur ce PC : `uv run --no-project python`.
- Les fichiers du projet sont parfois en CRLF : un script de remplacement doit garder les fins de ligne.
- Les matériaux de l'utilisateur (`materiaux/*.fs`) ne sont pas dans Git, seulement dans le dossier principal. Lancer softlight depuis là, pas depuis un worktree. Sur un worktree, un lien `materiaux` à côté du programme compilé les retrouve.
