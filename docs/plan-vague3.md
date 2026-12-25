# Plan de travail : vague 3 (codée par Némotron, relue par Claude)

> **24 décembre 2026** : l'ordre du travail et « qui code » sont maintenant dans `docs/roadmap.md`, qui fait foi. Claude code tout ; les prompts pour Némotron ne servent plus. Restent valables ici : les règles de code (sections 1.1 à 1.3) et le détail de chaque nouveauté (section 4).

Décidé avec l'utilisateur le 19 décembre 2026. Ce fichier fait foi pour la vague 3. Il remplace la partie « vague 2 » de `docs/plan-vagues.md` pour la timeline, qui n'est plus valable.

**Qui fait quoi**

- **Némotron** code, une branche à la fois, dans son propre dossier. Il ne touche jamais à `main`.
- **Claude** relit chaque branche finie, corrige ou renvoie, puis la fusionne dans `main`.
- **L'utilisateur** décide de l'usage, répond aux questions, et essaie à l'écran et avec le matériel.

Chaque discussion de Némotron lit : `CLAUDE.md`, la **section 1** (règles), la **section 2** (procédé) et **la section de sa branche**. Rien d'autre dans `docs/` sauf si c'est nécessaire.

---

## 1. Règles (toutes obligatoires)

### 1.1 Sécurité du show : ne jamais casser

softlight tourne pendant de vrais spectacles. Un plantage ou un noir non voulu sur scène est la pire panne.

1. **Noir d'urgence et master passent avant tout**, toujours, quelle que soit la nouveauté (timeline, télécommande, laser, IA).
2. **Règle de priorité** (cahier des charges 4.9) : noir et master, puis la main (inspecteur, MIDI, manette, télécommande), puis les cues (la plus récente gagne), puis la scène avec sa timeline, puis la valeur de repos. Une nouveauté qui pilote des réglages doit dire **où elle se place** dans cette liste, et cette place doit être validée par l'utilisateur.
3. **Rien ne sort au lancement** : DMX, vidéo (et demain son, laser) sont coupés à l'ouverture d'un show, jusqu'à ce que l'utilisateur les allume.
4. **Anciens shows** : un show enregistré avant ta branche s'ouvre et joue exactement pareil. Toute donnée nouvelle du fichier est **optionnelle**, avec `#[serde(default)]` et une valeur par défaut qui ne change rien. **Ne pas monter le numéro de format** : Claude le fait à la fusion.
5. **Pas de `unwrap`, `expect`, `panic!`, `unreachable!`, ni d'index qui peut déborder** hors des tests. Chaque erreur est traitée ou remontée avec un message en français.
6. **Tout ce qui vient de l'extérieur est vérifié** : fichiers, réseau, MIDI, OSC, téléphone, fichiers son et vidéo. Valeurs bornées, messages inconnus ignorés, jamais de plantage sur une donnée abîmée.
7. **Le fil de la lumière ne doit jamais attendre** : pas d'accès disque, réseau ou son sous le verrou du show. Pas de verrou tenu longtemps. Le travail lent (décoder, écouter, servir le réseau) va dans son propre fil et passe ses ordres par un canal, comme `ai_bridge` et `listen.rs`.
8. **Ne jamais simplifier sans demande** : noir d'urgence, priorités, confirmations avant une action risquée, limites des moteurs, lecture des anciens fichiers, copie de secours.

### 1.2 Façon de coder

1. **Chercher l'existant avant d'écrire.** `graphify update .` au début, puis `graphify def X`, `graphify outline <fichier>`, `graphify callers X --depth 2` avant de modifier une fonction. `docs/carte-du-code.md`, section 5, dit où regarder. Ne jamais recréer à côté ce qui existe déjà (erreur constatée le 19 décembre : une deuxième timeline écrite à côté de `timeline.rs`, puis retirée).
2. **Lire les fonctions qu'on appelle.** Avant de poser un état, vérifier ce que font les fonctions appelées ensuite (exemple réel : `launch_scene` appelle `auto_taken_over`, qui écrasait le délai du mode invité posé juste avant).
3. **Brancher jusqu'au bout.** Une fonction n'est « faite » que si l'utilisateur peut s'en servir dans softlight : réglage visible, lu au lancement, enregistré si besoin, documenté. Des champs écrits mais lus nulle part, ce n'est pas fait (exemple réel : préférences du mode invité jamais chargées).
4. **Pas de copie de code.** Si deux fonctions se ressemblent, l'une appelle l'autre.
5. **Petits fichiers** (200 à 400 lignes, 800 au plus), fonctions de moins de 50 lignes, pas plus de 4 niveaux d'imbrication, constantes nommées.
6. **En-tête `//!`** dans chaque nouveau module : son rôle, qui l'appelle, sur quel fil. Garder les commentaires « pourquoi ».
7. **Le moteur ne dépend jamais de l'interface** : `crates/sl-*` n'importent rien de `apps/softlight`.
8. **Nouvelle bibliothèque** : seulement si elle est mûre, maintenue, marche sous Windows, Mac et Linux, et que sa licence permet de partager softlight gratuitement. Écrire son nom, sa licence et pourquoi dans le compte rendu. Pour une licence propriétaire ou un SDK à télécharger (NDI par exemple) : **demander à l'utilisateur avant**.
9. **Windows, Mac et Linux** : tout code propre à un système est derrière `#[cfg(target_os = ...)]`, et les trois compilent.

### 1.3 Tests

1. **Tests d'abord** pour le moteur, les protocoles et les fichiers : écrire le test, le voir échouer, puis coder.
2. Une branche est prête quand :
   - `cargo test --workspace` passe ;
   - `cargo clippy --workspace --all-targets` ne donne **aucun** avertissement (pas « presque ») ;
   - `cargo check --target x86_64-pc-windows-gnu -p softlight` passe (Windows compile).
3. Tester sans matériel : fichiers son générés, manette simulée (`Pads::without_devices`), sockets locales, faux périphériques.
4. **Compter les tests pour de vrai** et recopier le chiffre exact, jamais de mémoire :

       cargo test --workspace 2>&1 | grep -E '^test result' | awk '{p+=$4; f+=$6} END {print p" passés, "f" échoués"}'

### 1.4 Interdits

- **Jamais de fenêtre softlight** : pas de `cargo run`, pas de capture. Elle s'ouvrirait sur l'écran de l'utilisateur.
- **Jamais de `git push`, jamais de merge dans `main`.**
- **Ne pas écrire dans le coffre Obsidian** (`~/coffre`). Claude le met à jour à la fusion.
- **Ne pas modifier** `docs/reprise.md`, `docs/carte-du-code.md`, `docs/plan-vague3.md` (sauf la case « Fait » de ta branche, section 4), ni `spikes/`.
- Pas de `graphify install` ni de `graphify label`.
- Pas de mot de passe, clé ou jeton dans le code ou les docs.

### 1.5 Questions

Si un choix d'usage n'est pas tranché dans ta section, **arrête-toi et demande à l'utilisateur** : ce qu'il veut voir et faire, pas la technique. Ne pas deviner. Les questions marquées « à confirmer » dans ta section doivent recevoir une réponse avant de coder la partie concernée.

---

## 2. Procédé d'une branche

1. **Dossier séparé** (remplacer `<nom>` par le nom de la branche, par exemple `cue-tenue`) :

       git -C ~/softlight worktree add ~/softlight-wt/<nom> -b vague3/<nom> main
       cd ~/softlight-wt/<nom>

   Le dossier est **toujours** `~/softlight-wt/<nom>` (disque Linux), jamais sur la partition Windows (NTFS), lente et partagée.

   Préfixer **chaque** commande cargo par :

       CARGO_TARGET_DIR=~/softlight-wt/target-<nom> CARGO_BUILD_JOBS=4

2. **Lire** `CLAUDE.md`, les sections 1 et 2 de ce fichier, puis la section de ta branche. `graphify update .`
3. **Proposer avant de coder** : en 5 à 10 lignes, ce que tu vas faire, les fichiers que tu vas toucher, et les questions qui restent. Attendre l'accord de l'utilisateur.
4. **Coder par petites étapes** : test, code, `cargo test` et `cargo clippy`, puis **un commit par étape vérifiée** (`feat:`, `fix:`, `test:`, `docs:`). Un commit = un seul sujet.
5. **Documenter** :
   - `docs/softlight.md` (mode d'emploi, en français simple) pour tout ce que l'utilisateur voit ou fait ;
   - `docs/vagues/<nom>.md` : ce qui a été fait, les fichiers touchés, les données ajoutées au show, les bibliothèques ajoutées (avec leur licence), ce qu'il faut essayer à l'écran et avec le matériel, les lignes à ajouter à la carte du code.
6. **Vérifier** (section 1.3, point 2) et compter les tests.
7. **Compte rendu final**, dans ton dernier message :
   - ce qui marche, ce qui n'est pas fait, ce qui reste à décider ;
   - le chiffre exact des tests et le résultat de clippy et de la vérification Windows ;
   - la liste des essais à faire par l'utilisateur ;
   - la phrase : « Branche vague3/<nom> prête pour la relecture de Claude. »
8. **Relecture** : Claude relit la branche et la fusionne, ou liste ce qu'il faut corriger. Corriger sur la même branche, puis refaire les points 6 et 7.

### Leçons des relectures précédentes

- `invite-memo` (19 décembre) : `docs/vagues/<nom>.md` manquait ; le dossier de travail était sur la partition Windows ; et un bug de lancement : le show vide du démarrage écrasait la préférence avant que le dernier show soit ouvert. **Penser au démarrage de softlight** (show vide, premier affichage, question de la copie de secours) et pas seulement à l'ouverture d'un show.

- `cue-tenue` (20 décembre) : un changement de fonction partagée a touché toutes les cues (vidéos) ; un état d'interface (souris) pouvait rester bloqué quand le panneau n'est plus affiché ; le débranchement du MIDI oublié alors que le plan le demandait ; compte rendu inexact (fichier dit modifié qui ne l'était pas) ; « proposition seulement » annoncé pour trois branches sans aucun fichier écrit ; arrêt après la première branche en mode « tout d'une traite », sans raison écrite. **Quand une branche est finie, enchaîner la suivante** ; écrire vraiment les propositions annoncées.

### Ce que Claude vérifiera à la relecture

- Les règles de la section 1, une par une.
- Que tout est branché jusqu'au bout (réglage visible, chargé, enregistré, documenté).
- Que les chiffres du compte rendu sont vrais (Claude relance les tests).
- Que les anciens shows s'ouvrent pareil (show du 12-13 décembre : `~/softlight-show-2026-12-13/`).
- Qu'aucun bout de code n'est en double et qu'il n'y a pas de code mort.
- Que les commits sont propres (un sujet chacun) et que les docs sont à jour.

---

## 3. Décisions générales (19 décembre 2026)

- **Annulé : la lyre à roue de couleurs qui suit l'image.** Changer de filtre au rythme de l'image userait les moteurs. On trouvera d'autres façons de relier lumière et image, à discuter plus tard. Ne pas le coder.
- **À faire** : mémoire du mode invité, cue tenue, télécommande (page web puis appli Android), son des vidéos, grande timeline, entrées vidéo en direct (caméra, NDI…), laser (DMX puis ILDA), visualiseur 3D.
- **En attente** (de la vague 2) : `ia-suite`, donner au pont IA les commandes des nouveautés. À faire après les autres si l'utilisateur le demande.
- La version Mac à télécharger (fabriquée sur GitHub) est faite par Claude, pas dans cette vague.

---

## 4. Les branches, dans l'ordre

Faire une branche à la fois, dans cet ordre, sauf si l'utilisateur en décide autrement. Les premières sont petites, pour prendre ses marques.

| # | Branche | Taille | Fait |
|---|---|---|---|
| 4.1 | `vague3/invite-memo` | petite | ☑ fusionnée le 19 décembre (`4437a0d`) |
| 4.2 | `vague3/cue-tenue` | petite | ☑ fusionnée le 20 décembre (`1c47126`) |
| 4.3 | `nuit/telecommande` | moyenne | ☑ écrite dans la nuit du 25 décembre, à essayer sur un téléphone |
| 4.4 | `nuit/son` | moyenne | ☑ écrit dans la nuit du 25 décembre, à écouter |
| 4.5 | `nuit/timeline` (étapes T1 à T7) | très grosse | ☑ écrite dans la nuit du 25 décembre, à essayer à l'écran, à écouter, et avec un vrai timecode |
| 4.6 | `vague3/entrees-video` (branche `nuit/entrees-video`) | grosse | ☑ caméras et cartes de capture ; NDI, Spout, Syphon, RTSP proposés |
| 4.7 | `vague3/laser-dmx` (branche `nuit/laser-dmx`) | moyenne | ☑ écrit dans la nuit du 25 décembre, jamais essayé avec un vrai laser ; onglet ou filtre « Laser » à décider |
| 4.8 | `vague3/telecommande-android` | moyenne | ☐ proposition écrite (`vagues/propositions-2026-12-25.md`, section 1), questions à l'utilisateur |
| 4.9 | `vague3/laser-ilda` | très grosse | ☐ proposition écrite (même fichier, section 2), questions à l'utilisateur |
| 4.10 | `vague3/visualiseur-3d` | très grosse | ☐ proposition écrite (même fichier, section 3), questions à l'utilisateur |

### 4.1 `vague3/invite-memo` : se souvenir du mode invité

État actuel : le mode invité (`Show::guest_mode`, `Show::guest_auto_resume_seconds`) se coche dans le menu du tempo (`tempo_menu.rs`, `preferences_section`). Les champs `Preferences::guest_mode` et `guest_auto_resume_seconds` (`preferences.rs`) sont lus et écrits dans le fichier des préférences, mais **rien ne les relie au show**.

À faire :
- Le mode invité et son délai sont des **réglages de l'ordinateur**, pas du show : ils restent d'un lancement à l'autre **et quand on ouvre un autre show**. Rien dans le fichier de show.
- Au lancement et à chaque ouverture de show, recopier les préférences dans le show. Quand l'utilisateur change la case ou le délai, l'enregistrer tout de suite, sur le modèle de `Files::remember_tempo_source` (`files.rs`).
- Délai borné de 5 à 600 s à la lecture du fichier (un fichier abîmé donne 30 s).
- **Indicateur visible** dans la barre du haut quand le mode invité est actif (par exemple « Mode invité » en couleur d'alerte, cliquable pour ouvrir le menu du tempo). Il doit se voir dès le lancement, puisque le mode est maintenant mémorisé.
- Mettre à jour `docs/softlight.md` : la phrase « Le mode invité n'est pas gardé » devient fausse.
- Tests : lu au lancement, gardé après ouverture d'un autre show, enregistré au changement, fichier abîmé.

### 4.2 `vague3/cue-tenue` : cue tenue tant qu'on appuie

Décidé : **un réglage par cue**, « Bascule » (comme aujourd'hui) ou « Tenue ».

- `Cue` reçoit un champ `trigger` : `Toggle` (par défaut, avec `#[serde(default)]`, donc les anciens shows sont inchangés) ou `Held`.
- **Bascule** : comme aujourd'hui (`Show::toggle_cue`).
- **Tenue** : la cue démarre à l'appui et s'arrête au relâché. Ça vaut pour tout ce qui lance une cue : manette (`pads.rs`, relâché = `Edge::Released`), MIDI (note off ou valeur 0), clavier si une touche lance des cues (`Action::ToggleCue` dans `main.rs` : voir s'il y a un relâché), clic sur la carte de cue (bouton souris enfoncé ou relâché), et plus tard la télécommande (doigt posé ou levé).
- Si la manette ou le contrôleur se débranche pendant l'appui, la cue tenue s'arrête (comme le Flash, voir `Pads::let_go`).
- Le choix se fait sur la carte de la cue et dans l'inspecteur de la cue. Libellé clair : « Bascule » ou « Tenue (tant qu'on appuie) ».
- En mode invité, les cues tenues sont permises.
- Docs : `docs/softlight.md`, sections Cues et Manettes.
- Tests : appui et relâché par manette, MIDI et souris ; débranchement ; ancien show.

### 4.3 `vague3/telecommande-web` : la télécommande sur téléphone

Décidé : **d'abord une page web servie par softlight** (rien à installer, marche sur Android, iPhone et tablette), **puis une appli Android** (branche 4.8) qui reprendra la même chose.

Ce qu'elle fait (tout est demandé) :
- **Jouer le show** : Go, scène précédente, liste des scènes et des cues à toucher (cues tenues : doigt posé ou levé), master, tap tempo, lancer et arrêter l'enchaînement auto (avec la même confirmation qu'à l'écran).
- **Noir d'urgence** : mettre et lever le noir.
- **Régler les projecteurs** : sélection par groupe, intensité, couleurs, palettes, joystick des lyres (pan et tilt).
- **Mode invité sur le téléphone** : depuis softlight, un téléphone appairé peut être marqué « invité ». Il a alors les mêmes limites que la manette en mode invité : pas de noir, pas de changement de show, pas de patch, et l'enchaînement auto reprend après le délai.

Règles :
- **Coupée par défaut.** Un interrupteur « Télécommande » dans les préférences de l'ordinateur, avec le port (8765 par défaut) et l'adresse à taper sur le téléphone affichée en grand (et un QR code si une petite bibliothèque le permet).
- **Appairage** : un téléphone doit taper un code à 6 chiffres affiché par softlight. Ensuite il est reconnu (jeton gardé dans le téléphone). Liste des téléphones appairés dans softlight, avec « Retirer ». Sans appairage, la page ne fait rien.
- **Réseau local seulement.** Ne pas l'exposer sur Internet. Limiter le nombre de messages par seconde.
- **Tout est vérifié** à l'arrivée (règle 1.1.6). Un téléphone qui se déconnecte relâche ce qu'il tenait (cue tenue, réglage tenu), comme une manette débranchée.
- **Place dans la priorité** : la télécommande compte comme « la main » (niveau 2), comme la manette.
- **Fonctionne sans Internet** (salle sans réseau extérieur) : page et scripts embarqués dans softlight (`include_str!`), aucun lien vers un site extérieur.
- **Fil séparé** pour le serveur ; les ordres passent par un canal et sont appliqués au tic, comme le pont IA. Réutiliser les ordres du pont IA (`ai_bridge/orders.rs`) quand c'est le même geste, plutôt que d'en écrire d'autres.
- Page simple, gros boutons, utilisable dans le noir (fond sombre), en français.
- Docs : `docs/softlight.md`, nouvelle section « Télécommande ».

À confirmer avec l'utilisateur avant de coder : la disposition des écrans de la page (proposer un croquis en texte).

### 4.4 `vague3/son-video` : le son des vidéos

Décidé : **chaque vidéo garde son son, avec un volume par surface**.

- Aujourd'hui `sl-video` ne lit pas le son (`crates/sl-video/src/lib.rs`, en-tête). Le décoder (ffmpeg, déjà utilisé pour l'image) et le jouer en suivant la tête de lecture de la vidéo (`video_play.rs`).
- Une crate séparée pour le son, par exemple `crates/sl-audio` : choix de la sortie son, mélange de plusieurs flux, volume, sans rien qui dépende de l'interface. La grande timeline s'en servira aussi (étape T3) : la concevoir pour jouer aussi un simple fichier son.
- **Volume par surface** : un nouveau réglage, animable dans les scènes, les cues et les timelines, comme les autres réglages vidéo (`video_settings.rs`, `state.rs`).
- **Sortie son** choisie dans les préférences de l'ordinateur. **Volume général** dans la barre du haut ou les préférences.
- **Coupé tant que le bouton Vidéo est éteint**, et coupé à l'ouverture d'un show (règle 1.1.3).
- Vitesse différente de 100 %, lecture à l'envers ou aller-retour : son coupé pour cette vidéo (le dire dans le mode d'emploi).
- Une même vidéo sur plusieurs surfaces : un seul son (pas d'écho).
- Le son ne doit jamais ralentir la lumière ni l'image. Un fichier sans son, ou une sortie son qui disparaît : pas de plantage, un message.
- Tests : synchronisation avec la tête de lecture, volume, coupure par le bouton Vidéo, fichier sans son, fichier abîmé.

### 4.5 `vague3/timeline` : la grande timeline

**Ce qui existe déjà, à réutiliser** : `timeline.rs` (timelines internes des scènes et des cues : couloirs de clés sur des `Setting`, en temps musicaux, 32 temps au plus), `timeline_ui.rs` (éditeur), `model/playback.rs::update` (priorités). La grande timeline **s'appuie sur ces types** (`Setting`, `Value`, `Key`, `Lane`, `Value::blend`). Elle ne doit pas recréer un système à part. Aucun code n'existe encore pour elle : l'essai d'Hermès a été retiré le 19 décembre (commit `a9c5261`), ne pas le reprendre.

Décidé par l'utilisateur :
- **Ce qu'on pose dessus** : des scènes, des cues et des clips vidéo comme des blocs sur la ligne de temps, **et** des courbes de réglages dessinées directement dessus (comme le « Conductor » de MadMapper 6).
- **Calage dans le temps : tout.** Chaque grande timeline choisit son horloge :
  - un **morceau audio** (fichier mp3 ou wav joué par softlight, forme d'onde affichée, temps en secondes) ;
  - le **tempo** (mesures, suit le BPM du show : tap, son, OSC) ;
  - un **timecode externe** (LTC par l'entrée son, MTC par le MIDI, timecode Art-Net).
- **Une grande timeline par morceau** : une liste dans le show, qu'on lance une par une ou depuis le conducteur.
- **Tout est animable, place comprise** (décision du 19 décembre) : couleurs, intensité, effets, vitesse, et aussi la place, la taille et l'angle des surfaces et des tubes. Ça remplace la règle 4.9 du cahier des charges (« la géométrie n'est pas dans les scènes »), à mettre à jour dans l'étape T6. Hors timeline, la géométrie reste commune à tout le show.
- Unité affichée : secondes décimales (horloge audio ou timecode), mesures et temps (horloge tempo).

**Étapes** : une sous-branche par étape (`vague3/timeline-t1`, `-t2`…), chacune relue et fusionnée par Claude avant la suivante.

| Étape | Contenu |
|---|---|
| T1 | **Données et lecture, sans interface.** Type `ShowTimeline` (nom, horloge, durée, pistes de blocs scène, cue, clip, couloirs de courbes, marqueurs). Lecture : à un instant donné, quelles scènes et cues sont lancées, quelles valeurs donnent les courbes. Branchement dans `Show::update` à la place décidée (voir les questions). Enregistrement optionnel dans le canevas (`#[serde(default)]`). Tests seulement. |
| T2 | **Éditeur.** Nouveau panneau « Grande timeline » dans le panneau du bas (`panels.rs`) : règle, pistes, blocs à glisser et étirer, courbes, marqueurs, tête de lecture, zoom, aimantation aux temps. Lecture, pause, retour au début, aller à un marqueur. Édition bloquée en Live (`edit_rules.rs`), lecture permise en Live. Annulation par `history.rs`. |
| T3 | **Horloge audio.** Charger un fichier son (avec `sl-audio` de la branche 4.4), le jouer en suivant la timeline, forme d'onde calculée dans un fil à part. Le fichier son suit les règles des matériaux (copie ou alerte s'il manque, voir `material_copies.rs` et `missing_files.rs` : à décider avec l'utilisateur pour des fichiers lourds). |
| T4 | **Horloge tempo** : la timeline avance avec le BPM et la barre de mesure du show (`model/tempo.rs`, `beat_clock`). |
| T5 | **Timecode externe** : MTC (`sl-midi`), timecode Art-Net (`sl-dmx`), LTC (entrée son, avec `sl-beat` ou `sl-audio`). Décalage réglable, comportement si le timecode s'arrête (garder la dernière position, ne rien couper). |
| T6 | **Géométrie animée** : place, taille et angle des surfaces et des tubes dans les courbes. Le dessin, le pixel mapping (`pixel_map.rs`) et les sorties suivent. Mettre à jour la règle 4.9 du cahier des charges. |
| T7 | **Conducteur et enregistrement en direct** : lancer une grande timeline depuis le conducteur (Go) ; enregistrer dans une grande timeline ce qui est joué à la main (scènes, cues, réglages). |

À confirmer avec l'utilisateur avant T1 (proposer ces réponses, attendre son oui) :
1. **Place des courbes de la grande timeline dans la priorité.** Proposition : au-dessus de la scène et de sa timeline, en dessous des cues lancées à la main et de la main. Donc : noir et master, main, cues, **grande timeline**, scène, repos.
2. **Pendant qu'une grande timeline joue**, l'enchaînement auto est coupé et le mode invité ne relance pas l'auto. Proposition : oui, la timeline mène.
3. **À la fin d'une timeline** : elle s'arrête sur son dernier état, ou enchaîne la suivante de la liste, ou repart en boucle. Proposition : un choix par timeline, « s'arrêter » par défaut.
4. **Un bloc de scène** sur la ligne lance la scène à son début (avec son fondu). Un bloc de cue la tient de son début à sa fin. Un bloc de clip vidéo joue une vidéo sur une surface de son début à sa fin. À valider.

### 4.6 `vague3/entrees-video` : caméra, NDI et autres flux en direct

**Fait (nuit du 25 décembre)** : le point 1, par `ffmpeg`, sans bibliothèque nouvelle ; jamais essayé avec une vraie caméra. Les flux simulés par des shaders restent, marqués « simulée ». Les points 2 à 4 attendent une réponse de l'utilisateur (`docs/vagues/nuit-2026-12-25.md`).

Ordre proposé (à confirmer avec l'utilisateur) :
1. **Webcam et carte de capture USB** (Windows, Mac, Linux).
2. **NDI** (caméra réseau, téléphone, autre PC). Le SDK NDI a une licence propriétaire : **demander à l'utilisateur avant**, et ne charger la bibliothèque NDI que si elle est installée sur l'ordinateur (pas embarquée).
3. **Spout** (Windows) et **Syphon** (Mac) : partage d'image avec MadMapper ou Resolume sur le même ordinateur.
4. Caméras IP (RTSP), plus tard.

Fait : webcams et cartes de capture. Pour le reste, **proposition écrite** le 25 décembre : `docs/vagues/propositions-2026-12-25.md`, section 5.

Règles : chaque source dans son propre fil ; une source débranchée garde sa dernière image ou passe au noir (au choix de l'utilisateur) avec un message, sans plantage ; une source qui revient reprend seule. Un flux s'utilise partout où un média s'utilise (surface, effet, pixel mapping). Les blocs réactifs à la caméra viendront plus tard.

### 4.7 `vague3/laser-dmx` : laser de soirée en DMX

Décidé : **laser DMX d'abord**, ILDA ensuite (4.9).

- Un laser DMX (motifs intégrés, couleurs, taille, rotation, position, vitesse) s'ajoute **comme un projecteur**, avec son fichier GDTF ou un type intégré « Laser DMX générique ».
- **Interrupteur « Laser » séparé**, coupé au lancement et à l'ouverture d'un show : tant qu'il est coupé, le canal d'allumage du laser reste à 0, quoi que disent les scènes.
- **Le noir d'urgence coupe le laser immédiatement.**
- Il se règle dans les scènes, les cues et les timelines comme les autres projecteurs.
- Onglet ou filtre « Laser » dans la liste des projecteurs, à confirmer avec l'utilisateur.

Fait dans la nuit du 25 décembre (détail : `docs/softlight.md`, section « Lasers ») : type intégré « Laser DMX générique » (4 modes) ; un laser est reconnu à son nom, à son fichier GDTF ou à la coche « C'est un laser » (dialogue d'ajout, clic droit) ; interrupteur « Laser » en haut, coupé au lancement et à chaque show ouvert, allumé seulement après une question, jamais enregistré ; coupé, noir ou master à 0 : tous les canaux d'un laser à 0 sauf pan, tilt et leur vitesse, obturateur fermé ; le noir coupe aussi dans la sortie elle-même ; l'IA ne peut pas l'allumer. Pas fait : l'onglet ou le filtre « Laser » (les lasers vont dans Fixes, en attendant l'avis de l'utilisateur).

### 4.8 `vague3/telecommande-android` : l'appli Android

Après la page web (4.3). Une appli Android qui :
- trouve softlight sur le réseau tout seule (annonce locale, par exemple mDNS), sans taper d'adresse ;
- affiche la télécommande de la page web (vue web dans l'appli) ;
- garde l'appairage.

Le logiciel complet sur Android viendra plus tard : pas dans cette branche. Outils de fabrication de l'appli et signature : proposer à l'utilisateur avant de commencer. **Proposition écrite** (25 décembre) : `docs/vagues/propositions-2026-12-25.md`, section 1, avec les questions.

### 4.9 `vague3/laser-ilda` : laser de dessin (ILDA)

À détailler avec l'utilisateur avant de commencer (**proposition écrite** le 25 décembre : `docs/vagues/propositions-2026-12-25.md`, section 2). Base : cahier des charges, section 6, point 5. Interfaces Ether Dream, Helios, LaserCube, IDN ; fichiers ILDA ; onglet Laser, surfaces laser, dessin point par point, **zones interdites** (au-dessus du public) qui suivent la surface, curseur visible pour caler les formes. Sécurité : armement séparé, coupure immédiate au noir et à toute erreur, jamais de point fixe à pleine puissance.

### 4.10 `vague3/visualiseur-3d` : le visualiseur 3D

À détailler avec l'utilisateur avant de commencer (**proposition écrite** le 25 décembre : `docs/vagues/propositions-2026-12-25.md`, section 3). Base : cahier des charges, section 6, point 3. Un **programme séparé** qui reçoit l'état du show (faisceaux, gobos, couleurs, brouillard), pour préparer un show sans les projecteurs. Calibrage des lyres dans l'espace et positions « point du plateau » ensuite.

---

## 5. Prompt à donner à Némotron (un par branche)

Remplacer `<nom>` (par exemple `cue-tenue`) et `<section>` (par exemple `4.2`).

```text
Projet softlight (~/softlight), logiciel de lumière qui tourne pendant de vrais spectacles.
Tu travailles sur UNE seule branche : vague3/<nom>.

1. Crée ton dossier : git -C ~/softlight worktree add ~/softlight-wt/<nom> -b vague3/<nom> main
   Travaille uniquement dans ~/softlight-wt/<nom>.
   Préfixe CHAQUE commande cargo par : CARGO_TARGET_DIR=~/softlight-wt/target-<nom> CARGO_BUILD_JOBS=4
2. Lis CLAUDE.md, puis dans docs/plan-vague3.md les sections 1, 2 et <section>. Rien d'autre sauf si c'est nécessaire.
3. Lance graphify update . puis cherche le code existant avec graphify def / outline / callers avant d'écrire.
4. Avant de coder : résume en 5 à 10 lignes ce que tu vas faire et les fichiers touchés, pose les questions qui restent. Attends mon accord.
5. Tests d'abord, un commit par étape vérifiée. Jamais de fenêtre softlight (pas de cargo run), jamais de push, jamais de merge dans main, jamais d'écriture dans ~/coffre.
6. Fini quand : cargo test --workspace passe, cargo clippy --workspace --all-targets ne donne aucun avertissement, cargo check --target x86_64-pc-windows-gnu -p softlight passe, docs/softlight.md et docs/vagues/<nom>.md sont écrits.
7. Dernier message : ce qui marche, ce qui manque, les chiffres exacts des tests (compte-les avec la commande de la section 1.3), les essais que je dois faire, et « Branche vague3/<nom> prête pour la relecture de Claude ».
```

Pour la timeline, une discussion par étape : `<nom>` = `timeline-t1`, `timeline-t2`…, `<section>` = `4.5`, en ajoutant « Tu fais seulement l'étape T1 » (ou T2…).

## 6. Prompt de relecture (pour Claude)

```text
Projet softlight (~/softlight). Relis la branche vague3/<nom> codée par Némotron, selon docs/plan-vague3.md (sections 1, 2 et <section>).
Relance tests, clippy et la vérification Windows et compare aux chiffres annoncés. Vérifie chaque règle de la section 1 et que tout est branché jusqu'au bout.
Corrige les petits défauts toi-même (un commit chacun) ; pour les gros, liste-les pour Némotron. Si tout est bon : fusionne dans main (git merge --no-ff), relance les tests,
coche la branche dans la section 4, mets à jour docs/reprise.md, docs/carte-du-code.md et la fiche du coffre, puis dis-moi ce que je dois essayer.
```

## 7. Mode « tout d'une traite » (décidé le 19 décembre 2026)

L'utilisateur peut demander à Némotron d'enchaîner toutes les branches sans attendre entre elles. Dans ce mode :

- **Une seule copie de travail** : `~/softlight-wt/vague3`, un seul dossier de compilation `~/softlight-wt/target-vague3`.
- **Branches empilées** : chaque branche part de la précédente (pas de `main`), pour que les suivantes s'appuient sur les premières (la timeline sur le son des vidéos, la télécommande sur la cue tenue). Claude les relit et les fusionne dans l'ordre.
- **Pas d'attente de l'accord de l'utilisateur** : la proposition est écrite dans `docs/vagues/<nom>.md` avant de coder. Quand le plan donne une « Proposition », elle est appliquée. Chaque choix fait sans l'utilisateur est noté comme **hypothèse** dans le journal.
- **Journal** : `docs/vagues/journal.md`, complété après **chaque** commit (voir le prompt). C'est lui qui permet de reprendre après une coupure.
- **Arrêt** : une branche suivante ne commence que si la précédente est verte (tests, clippy, Windows). Bloqué sur la même erreur après 3 essais : écrire le blocage dans le journal et **s'arrêter**.
- **Ce qui n'est pas codé dans ce mode** : NDI (licence à valider par l'utilisateur), appli Android si les outils Android ne sont pas déjà installés sur le PC, laser ILDA et visualiseur 3D (à discuter d'abord). Pour ceux-là : seulement une proposition écrite avec les questions pour l'utilisateur.

### Prompt

```text
Projet softlight (~/softlight) : logiciel de lumière qui tourne pendant de vrais spectacles. Un plantage ou un noir non voulu sur scène est la pire panne.
Tu codes TOUTE la vague 3 d'une traite, branche après branche, sans attendre mon accord entre les branches.

PRÉPARATION
1. Lis CLAUDE.md, puis docs/plan-vague3.md EN ENTIER (sections 1 à 7). La section 1 (règles) est obligatoire à chaque ligne de code.
2. Si docs/vagues/journal.md existe déjà dans ~/softlight-wt/vague3 : tu reprends après une coupure. Lis le journal, va dans ce dossier, et continue là où il s'arrête.
3. Sinon, crée ta copie de travail, à partir de main :
   git -C ~/softlight worktree add ~/softlight-wt/vague3 -b vague3/cue-tenue main
   Travaille uniquement dans ~/softlight-wt/vague3 (jamais sur la partition Windows).
   Préfixe CHAQUE commande cargo par : CARGO_TARGET_DIR=~/softlight-wt/target-vague3 CARGO_BUILD_JOBS=8
4. graphify update . (à refaire au début de chaque branche).

ORDRE DES BRANCHES (chacune part de la précédente : git switch -c vague3/<suivante>)
  cue-tenue (4.2) → telecommande-web (4.3) → son-video (4.4)
  → timeline-t1 → timeline-t2 → timeline-t3 → timeline-t4 → timeline-t5 → timeline-t6 → timeline-t7 (4.5)
  → entrees-video (4.6, webcam seulement : pas de NDI) → laser-dmx (4.7)
  → telecommande-android (4.8) : seulement si les outils Android sont déjà installés sur le PC, sinon proposition écrite seulement
  → laser-ilda (4.9) et visualiseur-3d (4.10) : AUCUN code, seulement une proposition écrite avec les questions pour l'utilisateur.

POUR CHAQUE BRANCHE
a. Écris d'abord docs/vagues/<nom>.md : ce que tu vas faire, les fichiers touchés, les choix d'usage que tu prends toi-même (en appliquant les « Propositions » du plan quand il y en a).
b. Code par petites étapes : test d'abord, puis le code, puis cargo test et cargo clippy. Un commit par étape vérifiée, un seul sujet par commit.
c. APRÈS CHAQUE COMMIT, ajoute une entrée à docs/vagues/journal.md et inclus-la dans le commit suivant (ou fais un commit « docs: journal ») :
     ### <date et heure> — vague3/<nom> — <commit court>
     - Fait : ce que tu viens de faire, en français simple
     - Fichiers : la liste
     - Tests : le chiffre exact (commande de la section 1.3), clippy : nombre d'avertissements
     - Hypothèses : chaque choix fait sans l'utilisateur
     - Reste à faire dans cette branche
d. Fin de branche : cargo test --workspace passe, cargo clippy --workspace --all-targets sans AUCUN avertissement, cargo check --target x86_64-pc-windows-gnu -p softlight passe.
   Complète docs/vagues/<nom>.md (fait, données ajoutées au show, bibliothèques et licences, essais à faire par l'utilisateur, lignes pour la carte du code) et docs/softlight.md (mode d'emploi).
   Ajoute au journal : « Branche vague3/<nom> terminée, prête pour la relecture de Claude », puis passe à la suivante.
e. Si une erreur résiste après 3 essais, ou si une règle de la section 1 t'empêcherait d'avancer : écris le blocage dans le journal et ARRÊTE-TOI. Ne commence jamais une branche sur une branche cassée.

INTERDITS
Jamais de fenêtre softlight (pas de cargo run). Jamais de git push, jamais de merge dans main, jamais de modification de main. Jamais d'écriture dans ~/coffre.
Ne modifie pas docs/reprise.md, docs/carte-du-code.md, docs/plan-vague3.md. Pas de nouvelle bibliothèque à licence propriétaire. Pas de numéro de format de show modifié.
N'écris jamais qu'une chose est faite si elle n'est pas branchée jusqu'au bout (réglage visible, chargé, enregistré, documenté). Pense au démarrage de softlight, pas seulement à l'ouverture d'un show.

FIN
Ton dernier message, et la fin du journal : un tableau des branches (terminée / partielle / pas commencée / proposition seulement), le chiffre exact des tests sur la dernière branche, toutes les hypothèses prises sans l'utilisateur, et la liste des essais que l'utilisateur devra faire à l'écran et avec le matériel.
```
