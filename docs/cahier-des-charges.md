# softlight — cahier des charges

Version 0.2 — 14 novembre 2026. Document de travail : rien n'est encore codé.

Version 0.2 : relecture de cohérence (vocabulaire, règle de priorité, ordre de construction, ce qui est dans les bases ou après).

## Vocabulaire

Ces mots ont un seul sens dans tout le document.

| Mot | Sens |
|---|---|
| Canevas | Le plan 2D où tout est posé : surfaces, projecteurs, barres LED |
| Élément | Ce qui est posé sur le canevas : une surface vidéo, un projecteur, une barre LED, un groupe |
| Piste | Une ligne de la grille de scènes. Elle pilote un ou plusieurs éléments (par exemple le groupe « lyres face ») |
| Look | Le contenu d'une case de la grille : ce que fait une piste à un moment donné |
| Scène | Une colonne de la grille : un look par piste |
| Conduite | Une liste ordonnée d'étapes, déroulée au bouton Go |
| Cue | Une étape de la conduite : elle lance une scène ou quelques looks, avec ses temps |
| Calque média | Une couche de vidéo ou de shader empilée sur le canevas, avec un mode de fusion |
| Preset | Une valeur mémorisée et liée (une position, une couleur) |

## 1. Vision

Un logiciel tout-en-un pour le spectacle, qui se manipule comme MadMapper 6 et qui a la puissance de grandMA3 dans son moteur.

- **Ce qu'on voit et manipule :** un canevas unique, des surfaces, des médias et shaders, des scènes et cues, des timelines, et tout paramètre assignable à un contrôleur par clic droit.
- **Ce qui tourne en dessous :** de vrais projecteurs avec bibliothèque, des groupes de lyres, des positions et couleurs mémorisées et liées, des mouvements synchronisés, des listes de cues solides pour les gros shows.

Aucun logiciel actuel ne réunit proprement console lumière, pixel mapping et vidéo, laser et visualiseur 3D. C'est le manque que softlight vise à combler.

## 2. Cadre

| Sujet | Décision |
|---|---|
| Utilisateur | Usage personnel uniquement, pas de distribution prévue |
| Types de shows | Live improvisé et shows timecodés, à égalité |
| Plateformes | Windows et Mac Apple Silicon, dès le départ |
| Contrôle | Contrôleurs MIDI variés selon le show ; contrôleur sur mesure plus tard |
| Référence d'usage | MadMapper 6 pour l'interface, grandMA3 pour la puissance |
| Ligne de commande | Pas l'interface principale. Le moteur fonctionne par commandes dès le départ ; la saisie de commandes au clavier vient après les bases |

## 3. Organisation de l'écran

Validée comme base ; l'ergonomie et le graphisme seront revus plus tard.

- **Haut :** vues (canevas, patch, sorties), tempo, master, noir d'urgence. La vue 3D s'ajoute après les bases.
- **Gauche :** éléments du show (surfaces, groupes de lyres, barres LED), puis médias et sources. Les lasers s'ajoutent après les bases.
- **Centre :** le canevas unique. Il sert à la fois de plan de sélection et de surface d'échantillonnage vidéo. Plusieurs canevas possibles.
- **Droite :** inspecteur de la sélection.
- **Bas :** grille de scènes à la Resolume (pistes en lignes, scènes en colonnes) et conduite. La timeline s'ajoute après les bases, au même endroit.

## 4. Les bases (première version utilisable)

### 4.1 Projet
- Un fichier de show, sauvegarde automatique, annulation.

### 4.2 Sorties DMX
- Art-Net 4 et sACN.
- Boîtiers USB de la famille ENTTEC Pro (dont DMXking) et de type Open DMX (FTDI).
- Écran de contrôle montrant en direct ce qui sort sur chaque univers.
- Boîtiers de marque : objectif de compatibilité maximale. Les boîtiers classés « faisable » dans l'annexe A sont ajoutés un par un, en parallèle des étapes 2 à 4 de la section 5 ; ils ne bloquent pas la première étape. Les « incertains » sont traités dès qu'un boîtier réel est disponible pour une capture.
- Chaque famille de boîtiers est un module séparé, pour en ajouter sans toucher au moteur.

### 4.3 Patch
- GDTF comme format natif ; import d'Open Fixture Library et des définitions QLC+.
- Éditeur de fixtures simple (canaux, modes, pixels).
- Adressage `univers.adresse`, multipatch.
- Barres LED et matrices pilotables en entier ou pixel par pixel.
- Position réelle de chaque projecteur enregistrée dès le patch : X et Y viennent du canevas, la hauteur et l'orientation se saisissent dans l'inspecteur. Ces données servent après les bases (vue 3D, suivi par caméra).
- Aucune limite de paramètres.

### 4.4 Canevas
- Placement des projecteurs, barres LED, surfaces et groupes.
- Sélection à la souris, au lasso ou par groupe ; l'ordre de sélection compte pour les effets.

### 4.5 Contrôle des projecteurs
- Intensité, couleur, position, gobo, faisceau depuis l'inspecteur.
- Une couleur choisie une fois, traduite pour chaque type de projecteur (RGB, CMY, roue).
- Groupes liés : modifier un groupe met à jour ce qui l'utilise.
- Presets liés (positions, couleurs, etc.) : corriger un preset corrige tout le show.
- Dans les bases, un preset de position mémorise des valeurs pan/tilt. Le preset « point de la scène en 3D » vient avec la vue 3D, parce qu'il demande de calibrer les lyres dans l'espace.

### 4.6 Mouvements et effets
- Éditeur par formes : cercle, vague, chenillard, rampe, aléatoire, sur n'importe quel paramètre.
- Synchronisation au tempo, décalage le long du groupe, sens, nombre de boucles.
- Répartition par blocs, groupes et symétries le long de la sélection.
- Les formes génèrent des étapes modifiables pour les cas complexes.

### 4.7 Médias et pixel mapping
- Bibliothèque triée comme MadMapper : Images, Vidéos, Matériaux (générateurs en shader), Flux live (caméra USB, NDI, Spout/Syphon — les flux réels arrivent après les bases), Effets.
- Une quinzaine de matériaux et une douzaine d'effets fournis, chacun avec une explication et ses réglages ; vitesses calées sur le tempo.
- Import par glisser-déposer de fichiers images et vidéos.
- Un look = un média + une pile d'effets ordonnée, réglable dans l'inspecteur.
- Les barres LED et la couleur des projecteurs échantillonnent ce qui passe en dessous.
- Calques média avec modes de fusion.
- L'échantillonnage n'est jamais automatique : c'est le look d'une piste qui dit si un paramètre suit la vidéo (voir 4.9).

### 4.8 Mapping vidéo
- Surfaces : quads déformables par leurs coins, triangles, cercles, formes libres, masques.
- Chaque surface affiche une piste de la grille ou un média fixe ; opacité ; ordre des calques (une surface plus haut passe devant).
- Import de formes SVG (tracés, courbes, rectangles, cercles) et export des surfaces en SVG.
- Sorties plein écran sur un ou plusieurs vidéoprojecteurs.
- Après les bases : mapping sur objets 3D (modèle 3D calé sur l'objet réel par points de repère), avec le visualiseur 3D.
- Lecture vidéo adaptée au live (HAP, H.264).

### 4.9 Grille de scènes et conduite

**La grille**, à la Resolume, pour qu'un opérateur de remplacement s'y retrouve :
- Une ligne par piste (un groupe de lyres, les barres LED, un écran).
- Une colonne par scène.
- Un clic sur une case lance ce look sur cette piste ; un clic sur l'en-tête de colonne lance toute la scène.
- Par piste : intensité, fondu, arrêt ; lancement calé sur le tempo.
- Temps de fondu par look et par scène.

**Le look.** Pour chaque paramètre de la piste, il dit d'où vient la valeur :
- une valeur fixe ou un preset ;
- un effet (4.6) ;
- la vidéo qui passe sous l'élément sur le canevas (4.7) ;
- rien : le paramètre n'est pas touché par ce look.

Pour une piste vidéo, le look est le média ou le shader joué sur la surface.

**La règle de priorité**, quand un projecteur est piloté par plusieurs sources :
1. Le noir d'urgence et le master général passent avant tout.
2. Ce qui est réglé à la main dans l'inspecteur passe avant la grille, jusqu'à ce qu'on le relâche.
3. Entre deux pistes qui pilotent le même projecteur, la piste la plus haute dans la grille gagne, paramètre par paramètre.
4. Un paramètre que personne ne pilote garde sa dernière valeur ; l'intensité, elle, retombe à zéro.

Cette règle remplace les conflits entre cues et vidéo constatés dans d'autres logiciels : la vidéo ne prend un paramètre que si un look le lui confie.

**La conduite**, pour les shows écrits :
- Une liste de cues déroulée au bouton Go, avec fondu, délai et enchaînement automatique.
- Une cue lance une scène entière ou seulement certains looks.
- Les lyres éteintes se prépositionnent pour la cue suivante.

**Dans tous les cas :**
- Une correction de géométrie ou de patch se propage à toutes les scènes, parce que les looks pointent vers les éléments et les presets au lieu de les copier.
- Le reste du logiciel garde la logique MadMapper (canevas, surfaces, inspecteur, assignation par clic droit).

### 4.10 Contrôle et sécurité
- Assignation MIDI par apprentissage, avec retour vers le contrôleur (LED, faders motorisés).
- OSC et clavier.
- Tap tempo et détection du BPM sur l'audio.
- Profils de mapping par show.
- Master général et noir d'urgence.
- Vue « d'où vient cette valeur » pour chaque paramètre d'un projecteur.

## 5. Ordre de construction des bases

Chaque étape se termine par une soirée de test avant de passer à la suivante.

1. **Allumer et piloter de vrais projecteurs.** Projet et annulation (4.1), sorties Art-Net, sACN, ENTTEC Pro et Open DMX (4.2), patch (4.3), canevas (4.4), réglage direct depuis l'inspecteur (début de 4.5), master et noir d'urgence (4.10).
2. **Faire un petit show lumière.** Groupes et presets (4.5), effets avec tempo au tap (4.6), grille de scènes, règle de priorité et conduite (4.9), vue « d'où vient cette valeur » (4.10).
3. **Le jouer au contrôleur.** MIDI avec retour, OSC, clavier, profils de mapping, détection du BPM sur l'audio (4.10).
4. **Retrouver le terrain de MadMapper.** Médias, shaders, calques média et pixel mapping (4.7), surfaces et sorties vidéo (4.8), pistes vidéo dans la grille.

Les boîtiers USB de marque (annexe A) s'ajoutent un par un à partir de l'étape 2.

Jusqu'à l'arrivée de la timeline, les shows timecodés se font avec la conduite et le bouton Go.

## 6. Après les bases

Dans cet ordre :

1. Timeline visuelle : les mêmes pistes que la grille, avec forme d'onde audio et marqueurs ; les looks, les cues et les clips vidéo se posent sur la même ligne de temps ; timecode externe (LTC, MTC, Art-Net) ou horloge interne ; enregistrement en direct de ce qui est joué. Saisie de commandes au clavier.
2. Entrées vidéo en direct (NDI, Spout sur Windows, Syphon sur Mac, webcams, cartes de capture, caméras IP) et blocs réactifs à la caméra prêts à l'emploi.
3. Visualiseur 3D (faisceaux, gobos, brouillard), dans un programme séparé ; calibrage des lyres dans l'espace et presets de position « point de la scène ».
4. Suivi de personne par les lyres à partir de la caméra (s'appuie sur les points 2 et 3).
5. Laser (Ether Dream, Helios, IDN, LaserCube ; fichiers ILDA), sous forme de pistes dans la même grille.
6. Contrôleur sur mesure, puis éditeur de nœuds façon TouchDesigner.

## 7. Base technique

Choix retenu à ce stade. Il reste à valider par des essais avant d'écrire le logiciel (section 9).

- **Langage :** Rust, pour tout le logiciel.
- **Rendu graphique :** wgpu (DirectX 12 sur Windows, Metal sur Mac) pour le canevas, la vidéo et plus tard la 3D.
- **Interface :** egui, sous réserve des essais.
- **Fichier de show :** SQLite, avec un schéma versionné.
- **Architecture :**
  - Un moteur qui calcule et envoie le DMX sur son propre fil d'exécution, à cadence fixe, sans jamais attendre l'interface.
  - L'interface dialogue avec le moteur par des commandes ; toute modification passe par ce chemin unique, ce qui donne l'annulation, les macros et le pilotage externe.
  - Le visualiseur 3D fait partie de softlight pour l'utilisateur : une vue « 3D » qu'on ouvre depuis le logiciel, dans un onglet ou une fenêtre (par exemple sur un second écran), avec le même patch, les mêmes positions et le même show, sans rien installer ni configurer à part. Techniquement, il tourne dans un processus séparé lancé automatiquement par softlight : s'il plante ou rame, la sortie DMX et la vidéo continuent.

Pourquoi Rust : le compilateur refuse la plupart des erreurs de mémoire et d'accès concurrent qui font planter un logiciel en plein show, il n'y a pas de pauses imprévisibles, et les bibliothèques nécessaires existent (Art-Net, laser, GDTF, NDI).

## 8. Règles de code

- **Sûreté**
  - Pas de code `unsafe`, sauf pour parler à une bibliothèque externe ; dans ce cas il est isolé dans un petit module, commenté et testé.
  - Aucune erreur ignorée : chaque erreur est traitée ou remontée avec un message clair. Pas de `unwrap` ni de `panic` dans le moteur.
  - Toute donnée venant de l'extérieur est validée à l'entrée : fichiers de show, fixtures importées, paquets réseau, messages MIDI et OSC.
  - Le fil d'exécution de sortie DMX n'alloue pas de mémoire et ne prend pas de verrou bloquant.
- **Lisibilité**
  - Beaucoup de petits fichiers à rôle unique (200 à 400 lignes en général, 800 au maximum).
  - Fonctions courtes (moins de 50 lignes), peu d'imbrication, noms explicites.
  - Pas de valeurs magiques : constantes nommées.
  - Données immuables par défaut ; l'état ne change que par des commandes.
  - Formatage automatique (`rustfmt`) et analyse stricte (`clippy`) sans avertissement.
- **Organisation**
  - Un module par domaine : protocoles réseau, boîtiers USB (un sous-module par famille), patch, moteur, effets, médias, interface.
  - Le moteur ne dépend jamais de l'interface.
- **Tests**
  - Tests écrits avant le code pour le moteur, les protocoles et les fichiers.
  - Couverture visée : 80 % sur le moteur et les protocoles.
  - Tests sur matériel réel lors des soirées de test.
- **Suivi**
  - Git dès le premier jour, messages de commit au format conventionnel.
  - Relecture de chaque changement avant validation.

## 9. Essais à faire avant de coder

1. Sortie DMX régulière à 44 images par seconde sur 64 univers, sur Windows et sur Mac.
2. Interface egui : panneaux ancrables, plusieurs fenêtres, écran tactile, densité d'une interface de régie.
3. Lecture vidéo et échantillonnage par des pixels LED dans wgpu, avec une sortie plein écran sur un second écran, sur Windows et sur Mac.
4. Import d'un fichier GDTF réel.
5. Entrée et sortie MIDI avec retour vers un contrôleur, sur Windows et sur Mac.

Si l'essai 2 échoue, l'interface sera refaite avec une autre technologie sans toucher au moteur.

Résultats et décisions : voir [essais-techniques.md](essais-techniques.md).

## 10. Points encore ouverts

- Règle de priorité de la section 4.9 : validée le 14 novembre 2026, à ajuster si besoin après les soirées de test.
- Matériel de test disponible : boîtiers DMX, nodes, contrôleurs MIDI, lasers, caméras, et un Mac Apple Silicon pour les essais.
- Taille typique des shows (nombre d'univers, de lyres, de pixels).
- Exemples concrets d'effets réactifs à la caméra souhaités.
- Ergonomie et identité graphique de l'interface.
- Idées reprises d'autres logiciels, à valider (annexe B).
- Modèles exacts des boîtiers USB de marque à faire fonctionner (annexe A).

## 11. Limites à connaître

- Les retours d'utilisateurs étudiés viennent surtout des forums officiels MA et garageCube ; Reddit n'a pas pu être consulté.
- Protocoles fermés, non réalisables : MA-Net, Pangolin FB4 en natif.
- Les bibliothèques de fixtures MA ne sont pas réutilisables.
- Le laser impose des règles de sécurité matérielles et réglementaires qui restent à étudier avant ce bloc.
- Les performances du futur visualiseur 3D sont une estimation, pas une mesure.
- Reddit, les groupes Facebook privés et Discord restent inaccessibles aux outils de recherche comme au navigateur.

## Annexe A — Boîtiers USB de marque

Recherche du 14 novembre 2026. Référence principale : le code libre d'Open Lighting Architecture (OLA) et de QLC+.

| Famille | État | Remarque |
|---|---|---|
| Eurolite USB-DMX512 PRO et PRO MK2 | Faisable, protocole connu | Proche du protocole ENTTEC Pro |
| Thomann, Stairville, Botex, câbles sans marque à puce FTDI | Faisable | Déjà couverts par la voie Open DMX |
| Anyma uDMX et clones | Faisable | Lent (10 à 25 images par seconde) |
| Velleman K8062 / VM116 | Faisable | Lent |
| Nodle U1 / R4S, FX5, Digital Enlightenment | Faisable | Sans pilote à installer |
| DMXCreator 512 Basic, ShowJockey, AVLdiy | Faisable | Protocoles simples |
| DMX4ALL (StageProfi MK2, NanoDMX) | Faisable | Commandes documentées |
| Sunlite USBDMX2 (ancien modèle) | Faisable | Demande l'envoi d'un micrologiciel au branchement |
| Nicolaudie SIUDI-6, dont ADJ myDMX 1.0 | Faisable si le boîtier est déjà initialisé | Travail libre en cours, non finalisé |
| Nicolaudie récents : Daslight DVC3/DVC4, Sunlite SUITE2/3, SIUDI-7 à 11, myDMX 2/3/GO/Buddy, Cameo DVC | Incertain | Aucun travail public ; dépend d'une capture USB sur le boîtier réel |
| Chauvet Xpress 512 / ShowXpress | Incertain | Capture USB nécessaire ; le modèle 512S a aussi une sortie Art-Net |
| SoundSwitch Micro DMX / DMX Interface | Inconnu | Aucune information publique ; capture USB nécessaire |
| ChamSys MagicDMX | Non réalisable | Fermé aux tiers par le fabricant |
| Dongles et wings MA, Avolites, Obsidian/Martin | Non réalisable | Liés à leur logiciel ; passer par leur sortie Art-Net ou sACN |

Règles pour les boîtiers « incertains » :

- On observe ce que le logiciel du fabricant envoie au boîtier (capture USB avec Wireshark et USBPcap), puis on reproduit ce dialogue.
- Si la capture montre un échange chiffré ou une vérification de licence, le boîtier est classé non réalisable. On ne contourne aucune protection de licence.
- Reproduire le protocole d'un matériel qu'on possède, pour un logiciel personnel non distribué, relève de l'interopérabilité prévue par le droit européen, français et suisse. Ceci n'est pas un avis juridique.
- Sur Windows, les boîtiers qui ne sont ni FTDI ni HID demandent d'installer un pilote générique (outil Zadig).

Ordre de travail proposé : Eurolite, puis la famille sans pilote (Nodle, FX5), uDMX, Velleman, DMXCreator, SIUDI-6, puis les captures sur les boîtiers réellement possédés.

## Annexe B — Idées reprises d'autres logiciels

Recherche élargie du 14 novembre 2026. Propositions à valider, non encore intégrées aux bases, sauf deux déjà reprises : le laser traité comme une piste de la grille (section 6) et les deux vues du même contenu, grille et timeline (section 6).

- **Effets dans l'espace** (Lightjams, MADRIX) : un effet est une zone posée sur le canevas ; tout ce qui se trouve dessous y réagit, pixel, lyre ou laser.
- **Laser traité comme un projecteur** (Liberation) : un seul patch pour la lumière et le laser.
- **Étiquettes en plus des groupes** (Beam for Live) : un effet vise « tout ce qui est étiqueté pont gauche », quel que soit le type de projecteur.
- **Deux vues du même contenu** (Millumin, Vista) : grille de cues et timeline montrent les mêmes éléments.
- **Enregistrer un live puis le retoucher** (Liberation) : ce qui est joué au contrôleur se pose sur la timeline.
- **Une seule liste de cues pour tous les médias** (QLab) : lumière, vidéo, son et réseau dans la même conduite.
- **Piles de modificateurs plutôt que nœuds** (Smode), avec quelques réglages principaux par scène (Synesthesia).
- **Sources caméra prêtes à l'emploi :** silhouette, vecteurs de mouvement, position d'une personne, articulation du squelette, tranche de profondeur. Chacune sert d'image ou de masque sur le canevas, et de signal sur n'importe quel paramètre.
- **Six effets réactifs en un clic :** particules émises par la silhouette, lumière qui suit une personne, silhouette remplie d'un contenu, traînées, déformation par le mouvement, masque de profondeur.

Constats de cette recherche :

- Le manque le plus fréquent est la gestion des lyres dans les logiciels vidéo et pixel (Resolume, Millumin, QLab, TouchDesigner).
- Aucun logiciel étudié ne propose de préréglage « les lyres suivent la personne filmée ».
- Rares sont les outils disponibles à la fois sur Windows et sur Mac.
- Une trentaine de logiciels n'ont pas été étudiés, dont Daslight, Sunlite Suite, Freestyler, Pixera, disguise et plusieurs visualiseurs.
