# softlight — cahier des charges

Version 0.7 — 15 novembre 2026. Document de travail. La maquette est devenue le vrai logiciel (`apps/softlight`) ; l'étape 1 de la section 5 est faite en grande partie. Avancement : [etape-1.md](etape-1.md).

- Version 0.2 : relecture de cohérence (vocabulaire, règle de priorité, ordre de construction).
- Version 0.3 : modèle MadMapper complet. Les médias se jouent sur des surfaces, les sorties diffusent une zone du canevas, les scènes et cues remplacent la grille façon Resolume, les timelines internes entrent dans les bases, la colonne de gauche passe en onglets par type.
- Version 0.4 : tous les attributs de toutes les lyres du marché (familles GDTF), effets sur n'importe quel attribut, groupes mixtes (surfaces et projecteurs), réglages de média propres à chaque surface, réglages avancés des sorties et des surfaces.
- Version 0.5 : surfaces dessinées point par point (stylo), découpes à l'intérieur d'une surface qui suivent sa déformation, curseur et tracé visibles sur la vraie projection, sortie plein écran réelle sur un écran ou un projecteur, sortie de chaque zone en flux NDI (après les bases).
- Version 0.6 : matériaux, flux live et effets au format ISF (celui de MadMapper), calculés par la carte graphique ; chacun montre ses propres réglages ; chacun peut écrire les siens dans un dossier, rechargés dès l'enregistrement. Résolution réelle de l'écran pour les sorties, limite d'images par seconde. Mode Live qui verrouille tout le plan.
- Version 0.7 : un seul onglet Lyres pour toutes les lyres (spot, beam, wash, hybride), filtré par modèle, et un onglet Fixes pour les projecteurs fixes ; l'inspecteur montre les réglages pilotés du vrai type de chaque projecteur, et une sélection mixte montre tout, avec un compte ; un plateau à la taille du lieu, réglé pour chaque show, et « Tout voir » ; un réglage que personne ne pilote revient à sa valeur de repos. Plus tard : les réglages propres à chaque type de sortie, la vitesse et les modes de lecture des vidéos. Détail : [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md).

## Vocabulaire

Ces mots ont un seul sens dans tout le document.

| Mot | Sens |
|---|---|
| Canevas | Le plan 2D où tout est posé : surfaces, projecteurs, barres LED, zones de sortie |
| Plateau | La surface de jeu dessinée sur le canevas : largeur × profondeur en mètres, réglée pour chaque show. Seule l'expression du métier « nez de scène » garde le mot scène |
| Média | Une image qui se joue : image fixe, vidéo, matériau (générateur), flux live |
| Effet | Un traitement posé sur le média d'une surface (miroir, kaléidoscope…) |
| Surface | Une forme posée sur le canevas qui joue un média : quad, triangle, cercle, forme libre, masque |
| Sortie | Un appareil physique (écran LED, vidéoprojecteur) et la zone du canevas qu'il diffuse |
| Scène | Un état mémorisé de tous les réglages (médias, effets, couleurs, intensités, mouvements), avec éventuellement une timeline interne |
| Cue | Un changement précis : quelques réglages ou une animation, lancé par-dessus la scène en cours |
| Timeline | Des courbes de réglages dans le temps, à l'intérieur d'une scène ou d'une cue, qui peuvent tourner en boucle |
| Conducteur | La liste ordonnée des scènes et cues du show, déroulée au bouton Go ou au timecode |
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
- **Gauche :** un onglet par sorte d'objet, pour voir d'un coup d'œil ce qui est utilisé : Surfaces · Lyres · Fixes · Groupes · Sorties · Médias. Lyres réunit toutes les lyres (spot, beam, wash, hybride), avec un filtre par modèle (MegaPointe, MAC Aura…) : la famille spot, wash ou beam n'est pas fiable dans les fichiers GDTF. Fixes réunit les projecteurs fixes (barres LED, PAR, gradateurs, blinders, strobes). Chaque onglet ne montre que ses éléments. Les lasers auront leur onglet après les bases.
- **Centre :** le canevas unique : on y pose les surfaces, les projecteurs et les zones de sortie, sur le plateau ou à côté. Il sert aussi de canevas de pixel mapping. Plusieurs canevas possibles : plus tard.
- **Droite :** inspecteur de ce qui est sélectionné.
- **Bas :** scènes et cues (listes à gauche) et timeline de la scène ou de la cue sélectionnée (à droite).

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

### 4.4 Canevas et groupes
- Placement des projecteurs, barres LED, surfaces et zones de sortie.
- **Plateau** : la surface de jeu, largeur × profondeur en mètres (de 1 à 1000 m, 20 × 12 m pour un nouveau show), réglée pour chaque show. La taille change autour d'un point fixe choisi sur une grille 3 × 3 (« axe + nez de scène » d'avance), avec un aperçu avant de l'appliquer. Ce qui dépasse d'un plateau réduit reste en place.
- **Tout voir** cadre le plateau et tout ce qui est posé, même à côté ; un show s'ouvre ainsi cadré.
- Sélection à la souris, au lasso ou par groupe ; l'ordre de sélection compte pour les effets.
- **Rien ne bouge par accident** : sur le plan, on ne peut déplacer ou déformer que ce dont parle l'onglet ouvert (surfaces dans Surfaces, lyres dans Lyres, projecteurs fixes dans Fixes, sorties dans Sorties, membres du groupe choisi dans Groupes…). On peut toujours sélectionner et régler partout. Chaque élément et chaque groupe a un **cadenas** qui le fixe en place, quel que soit l'onglet ; le mode Live verrouille tout le plan. Une seule exception au cadenas : changer la taille du plateau déplace tout ce qui est posé ensemble, verrouillé compris, pour que les sorties montrent la même image.
- **Groupes mixtes** : un groupe peut contenir n'importe quels objets (surfaces, lyres, projecteurs fixes), dans un ordre choisi. On y applique d'un coup :
  - un média aux surfaces du groupe, soit le même sur chacune, soit **une seule image étalée sur tout le groupe** (comme un écran fait de plusieurs quads) ;
  - des effets vidéo aux surfaces du groupe ;
  - des réglages et des effets d'attributs aux projecteurs du groupe, décalés le long de l'ordre du groupe.
- Les groupes sont liés : ajouter un objet à un groupe l'ajoute à tout ce qui utilise ce groupe.

### 4.5 Contrôle des projecteurs
- **Tout appareil du marché** : l'inspecteur montre exactement les attributs que la fiche GDTF de l'appareil déclare, rangés par familles comme sur une console :
  - Dimmer : intensité, shutter, strobe (vitesse, type) ;
  - Position : pan, tilt, vitesse pan/tilt, rotation continue si l'appareil l'a ;
  - Couleur : RGB, RGBW, RGBA, CMY, CTO/CTB, roues de couleurs, macros couleur ;
  - Gobo : roues de gobos fixes et rotatifs, rotation et indexation, animation ;
  - Faisceau : iris, prismes et leur rotation, frost, couteaux (framing), effets d'animation ;
  - Focus : zoom, focus ;
  - Contrôle : reset, lampe, ventilation, modes.
- Les wash, beams, spots, hybrides, blinders, strobes, barres et matrices LED sont traités pareil : chacun expose ce qu'il sait faire.
- **Dans les bases**, l'inspecteur montre, parmi les réglages que softlight pilote, ceux que le vrai type du projecteur a (fichier GDTF ou type intégré du patch). Son en-tête donne le fabricant, le modèle, le mode et le nombre de canaux. Les autres canaux du mode sont listés à part, par leur nom GDTF, sans réglage. Les familles complètes ci-dessus viennent avec la lecture complète des fichiers GDTF (roues, plages des canaux).
- Le strobe et le shutter reviennent avec cette lecture complète : le sens de leur canal dépend du projecteur. Un projecteur hors patch (sur le plan sans être dans le patch) garde un profil type (spot, wash, barre).
- **Sélection mixte** : l'inspecteur montre tout ce qu'a la sélection. Chaque réglage ne touche que les projecteurs qui l'ont, avec un compte (« 16/40 ») ; un effet au tempo, un preset de position ou une assignation MIDI aussi.
- Une couleur choisie une fois est traduite pour chaque type d'appareil (RGB, CMY, roue). Dans les bases, elle part vers les émetteurs rouge, vert, bleu et blanc ; la roue et le CMY la recevront avec la lecture complète des fichiers GDTF.
- Presets liés (positions, couleurs, etc.) : corriger un preset corrige tout le show.
- Dans les bases, un preset de position mémorise des valeurs pan/tilt. Le preset « point du plateau en 3D » vient avec la vue 3D, parce qu'il demande de calibrer les lyres dans l'espace.

### 4.6 Mouvements et effets
- Un effet s'applique à **n'importe quel attribut** de n'importe quel appareil : dimmer, pan/tilt, couleur, zoom, focus, iris, rotation de gobo, prisme, strobe…
- Éditeur par formes : sinus, rampe, créneau, aléatoire, cercle (pan + tilt), sur n'importe quel paramètre.
- Synchronisation au tempo, décalage le long du groupe, sens, nombre de boucles.
- Répartition par blocs, groupes et symétries le long de la sélection.
- Les formes génèrent des étapes modifiables pour les cas complexes.

### 4.7 Médias et pixel mapping
- Bibliothèque triée comme MadMapper : Images, Vidéos, Matériaux, Flux live (caméra USB, NDI, Spout/Syphon — les flux réels arrivent après les bases), Effets.
- Matériaux et effets au format **ISF** (GLSL avec un en-tête de réglages), le format de MadMapper, Resolume et VDMX : les matériaux livrés sont eux-mêmes des fichiers ISF, et chacun peut ajouter les siens dans le dossier des matériaux (rechargés dès l'enregistrement, erreurs affichées sans rien casser). Chaque matériau montre exactement ses réglages, déclarés dans son en-tête (nombre dans son unité, couleur, interrupteur, liste), tous assignables au MIDI, animables au tempo et mémorisés dans les scènes. softlight ajoute BEAT et BPM pour caler un matériau sur la musique. Mode d'emploi : docs/materiaux-isf.md.
- Tout le calcul des images (matériaux, effets, correction de couleur) se fait sur la carte graphique ; une petite copie relue sans attendre sert au pixel mapping. Une limite d'images par seconde (60 par défaut) ménage la machine.
- Une quinzaine de matériaux et une douzaine d'effets fournis, chacun avec une explication et ses réglages ; vitesses calées sur le tempo.
- Import par glisser-déposer de fichiers images et vidéos.
- Les médias se jouent sur les surfaces (4.8), jamais directement sur une sortie.
- **Réglages par surface** : un même média joué sur plusieurs surfaces a des réglages propres à chacune (vitesse, taille, couleurs…), mémorisés dans les scènes et animables par les timelines. On peut aussi dupliquer un média en variante nommée (« Plasma lent », « Plasma rapide »), comme dans MadMapper.
- Les barres LED et la couleur des projecteurs peuvent échantillonner ce qui passe sous elles sur le canevas (pixel mapping). C'est un réglage de chaque projecteur, mémorisé dans les scènes.
- La vitesse et les modes de lecture des vidéos (boucle, une fois, aller-retour (ping-pong), points d'entrée et de sortie) arrivent avec le lecteur vidéo définitif (4.8), pas par-dessus ffmpeg. En attendant, une vidéo tourne en boucle à son propre rythme, et la vitesse par surface ne vaut pas pour elle.

### 4.8 Mapping vidéo
- Surfaces : quads déformables par leurs coins, triangles, cercles, formes libres, masques.
- Chaque surface joue un média, avec ses effets éventuels, son opacité, et une place dans l'ordre des calques (une surface plus haut passe devant).
- Réglages avancés de surface : correction colorimétrique (luminosité, contraste, saturation, teinte, gamma), mode de fusion (normal, addition, écran, multiplication), bords adoucis (aussi autour des découpes), recadrage, zoom et rotation de l'image dans la surface, grille de déformation fine (au-delà des 4 coins), masques internes (découpes).
- Placement précis, comme dans MadMapper : coins de toutes les surfaces attrapables directement, aimant vers les coins des autres surfaces et des sorties avec repères d'alignement (Alt pour le couper), déplacement fin (Ctrl), flèches du clavier, coordonnées exactes dans l'inspecteur. Clic droit « Ajuster » : image étirée, remplie (proportions gardées, bords coupés) ou entière (bandes noires) ; surface au format du média, remplissant une sortie ou remise droite ; image étalée sur un groupe.
- Un quad pose l'image en vraie perspective, comme un mur plat vu en biais par un projecteur : les lignes droites restent droites. La grille fine s'ajoute par-dessus, pour les supports courbes ou inégaux ; ses réglages restent valables quand on déplace les coins. Le calage d'une surface (forme, grille fine, bords adoucis, cadrage de l'image) est commun à toutes les scènes.
- **Dessin point par point (stylo)** : on clique les points un par un ; on ferme en recliquant le premier point (ou Entrée, double-clic, clic droit). Quatre clics donnent un quad déformable, trois un triangle, davantage une forme libre. Les points s'aimantent au premier point et aux coins des autres surfaces et découpes, pour que les formes se rejoignent proprement ; Maj garde le bord horizontal ou vertical ; Retour arrière enlève le dernier point.
- **Découpes** : chaque surface peut avoir des découpes, des zones qui ne reçoivent rien (une porte, une fenêtre, un musicien). Elles se créent comme un quad (4 coins) ou point par point, et sont posées dans les coordonnées de la surface : quand on déforme ou déplace la surface, elles suivent. Le pixel mapping les respecte aussi. Les masques globaux (une surface noire au-dessus de tout) restent possibles.
- **Curseur sur les sorties** : un bouton (touche C) affiche sur la vraie projection le pointeur de la souris en croix, la surface sélectionnée avec ses poignées et ses découpes, et le tracé en cours, pour voir directement sur le décor ce que l'on détoure.
- Import de formes SVG (tracés, courbes, rectangles, cercles) et export des surfaces en SVG.
- **Sorties** : chaque écran LED ou vidéoprojecteur est une sortie qui diffuse une zone du canevas, posée et redimensionnée sur le plan ; on choisit sa résolution et l'écran physique, en plein écran sans bordure. En mode Édition, Échap retire la sortie de son écran, pour ne jamais rester bloqué si elle s'ouvre sur le mauvais écran ; en Live, Échap ne fait rien sur une sortie, pour qu'une touche ratée ne coupe pas une projection. Une fenêtre de test permet d'essayer sans second écran. Une sortie ne choisit pas de média : elle montre les surfaces qui sont dans sa zone. Les réglages de sortie (calage) sont communs à toutes les scènes, comme la géométrie.
- Après les bases : chaque sortie peut aussi être envoyée en flux NDI sur le réseau, pour qu'un récepteur NDI (petit boîtier ou mini-PC branché au projecteur) l'affiche sans câble HDMI depuis l'ordinateur. Le kit NDI a sa propre licence (gratuite, avec mention obligatoire) : à respecter.
- Deux types de sortie : « Vidéoprojecteur » et « Écran LED ». Aujourd'hui ils ne diffèrent que par le nom et l'icône, et toutes les sorties ont le même calage. Chacun aura ses réglages propres plus tard, à valider le moment venu (détail : [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md), section 3).
- Réglages avancés de sortie : luminosité, contraste, gamma, température de couleur ; recouvrement (edge blending) entre vidéoprojecteurs, largeur et courbe par bord ; rotation et miroir ; mire de test et grille d'alignement ; compensation de latence ; niveau de noir ; masque de sortie ; pour les écrans LED, découpage par processeur et carte d'émission.
- Après les bases : mapping sur objets 3D (modèle 3D calé sur l'objet réel par points de repère), avec le visualiseur 3D.
- Lecture vidéo adaptée au live (HAP, H.264) : le lecteur définitif, qui apporte la vitesse et les modes de lecture (4.7). En attendant, les vidéos passent par le programme ffmpeg.

### 4.9 Scènes, cues, timelines et conducteur

Modèle MadMapper, avec deux améliorations : la géométrie partagée et des timelines dans les scènes dès les bases.

**Les scènes.**
- Une scène mémorise l'état de tous les réglages : média et effets de chaque surface, opacités, couleurs, intensités, mouvements, pixel mapping des projecteurs, réglages des matériaux.
- On règle tout en direct, puis « Enregistrer la scène » ; « Mettre à jour » réécrit la scène en cours.
- Lancer une scène fond vers son état, avec un temps de fondu réglable.
- **La géométrie n'est pas dans les scènes** : positions et formes des surfaces, zones de sortie, patch et presets restent communs à tout le show. Une correction faite sur site vaut pour toutes les scènes (défaut connu de MadMapper, corrigé ici).
- **Seule exception, les grandes timelines** (décision du 19 décembre 2026) : leurs courbes peuvent déplacer, agrandir et tourner une surface ou un tube pendant qu'elles jouent. Elles disent un écart depuis la place sur le plan, qui reste la même pour tout le show ; la timeline arrêtée, tout revient à sa place.

**Les cues.**
- Une cue ne contient que quelques réglages choisis (par exemple : la couleur des wash, ou un flash sur une surface), ou une animation.
- Elle se lance par-dessus la scène en cours, sans l'effacer ; on peut en lancer plusieurs.
- Créée depuis la sélection : « Nouvelle cue avec les réglages sélectionnés ».

**Les timelines internes.**
- Une scène ou une cue peut contenir une timeline : des courbes de réglages dans le temps (images clés), en secondes ou en mesures calées sur le tempo.
- Elle peut tourner en boucle, pour qu'une scène vive seule ; ou une seule fois, pour une animation précise.
- Tout réglage animable peut aussi être piloté en direct par un contrôleur MIDI, et plus tard par la caméra (blocs réactifs) : une scène peut donc tourner seule, être automatisée, ou être jouée à la main.

**Le conducteur.**
- La liste ordonnée des scènes et cues du show, déroulée au bouton Go, avec enchaînements automatiques.
- Les lyres éteintes se prépositionnent pour l'étape suivante.
- Une scène du conducteur peut lancer la grande timeline d'un morceau (25 décembre 2026) : Go passe d'un morceau à l'autre, et une timeline peut lancer elle-même la scène suivante à sa fin.

**La règle de priorité**, quand un réglage est piloté par plusieurs sources :
1. Le noir d'urgence et le master général passent avant tout.
2. Ce qui est réglé à la main dans l'inspecteur ou au contrôleur passe ensuite, jusqu'à ce qu'on le relâche.
3. Puis les cues en cours : si deux cues touchent le même réglage, la plus récente gagne.
4. Puis la grande timeline en cours, avec ses courbes et ses vidéos.
5. Puis la scène en cours, avec sa timeline.
6. Un réglage que personne ne pilote revient à sa valeur de repos (celle du projecteur, du média ou de la surface) : une scène redonne toujours ce qui a été enregistré, dans n'importe quel ordre. L'intensité retombe à zéro.

La vidéo ne prend la couleur d'un projecteur que si son réglage « pixel mapping » est activé dans la scène ou la cue.

**Mode simple, après les bases :** la grille de lancement façon Resolume (pistes × colonnes de looks) pourra revenir comme « version easy » pour un opérateur occasionnel. Elle ne fait plus partie des bases.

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
2. **Faire un petit show lumière.** Groupes et presets (4.5), effets avec tempo au tap (4.6), scènes, cues, timelines internes, règle de priorité et conducteur (4.9), vue « d'où vient cette valeur » (4.10).
3. **Le jouer au contrôleur.** MIDI avec retour, OSC, clavier, profils de mapping, détection du BPM sur l'audio (4.10).
4. **Retrouver le terrain de MadMapper.** Médias, matériaux et pixel mapping (4.7), surfaces, effets et sorties vidéo (4.8), dans les mêmes scènes et cues.

Les boîtiers USB de marque (annexe A) s'ajoutent un par un à partir de l'étape 2.

La grande timeline (morceau, tempo ou timecode) est arrivée le 25 décembre 2026.

## 6. Après les bases

> L'ordre ci-dessous est celui d'origine. L'ordre décidé le 24 décembre 2026 est dans `roadmap.md`.

Dans cet ordre :

1. Grande timeline du show (le « Conductor » de MadMapper 6) : forme d'onde audio et marqueurs ; les scènes, cues et clips vidéo se posent sur la même ligne de temps ; timecode externe (LTC, MTC, Art-Net) ou horloge interne ; enregistrement en direct de ce qui est joué. Saisie de commandes au clavier. Mode simple avec grille de lancement.
2. Entrées vidéo en direct (NDI, Spout sur Windows, Syphon sur Mac, webcams, cartes de capture, caméras IP) et blocs réactifs à la caméra prêts à l'emploi.
3. Visualiseur 3D (faisceaux, gobos, brouillard), dans un programme séparé ; calibrage des lyres dans l'espace et presets de position « point du plateau ».
4. Suivi de personne par les lyres à partir de la caméra (s'appuie sur les points 2 et 3).
5. Laser (codé le 31 décembre 2026, jamais essayé sur un laser ; sans onglet à part : une sortie « Laser » et des dessins laser posés sur les surfaces ordinaires, voir `vagues/laser.md`) : Laser (Ether Dream, Helios, IDN, LaserCube ; fichiers ILDA), avec son onglet, ses surfaces laser, et piloté par les mêmes scènes et cues. Mêmes outils que pour la vidéo : dessin point par point, découpes (zones interdites, par exemple au-dessus du public) qui suivent la surface laser, et curseur visible dans le faisceau pour caler les formes sur le décor.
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

- Règle de priorité de la section 4.9 : validée le 14 novembre 2026, dernier point corrigé le 15 novembre 2026 (retour à la valeur de repos), grande timeline ajoutée le 25 décembre 2026 (à confirmer), à ajuster si besoin après les soirées de test.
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
- Le laser impose des règles de sécurité matérielles et réglementaires qui restent à étudier avant ce bloc. Le laser DMX (décembre 2026, `plan-vague3.md` 4.7) pose la règle de base : un interrupteur « Laser » coupé au lancement et à chaque show ouvert, allumé seulement par un humain après une question ; coupé, au noir ou au master à 0, tous les canaux d'un laser passent à 0 sauf sa position. softlight n'est pas un dispositif de sécurité : la clé ou l'arrêt d'urgence du laser reste la vraie coupure.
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
| Sunlite USBDMX2 et SIUDI-DMX OUT (anciens modèles, numéros 0962) | Écrit ; SIUDI-DMX OUT essayé sur un vrai boîtier le 26 novembre 2026 : il marche | USBDMX2 (0962:2001) : paquets d'OLA ; s'il se présente en 0962:2000, il attend un micrologiciel que softlight ne sait pas encore charger. SIUDI-DMX OUT (0962:1000) : mêmes paquets que l'USBDMX2, confirmés sur le boîtier réel |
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

Recherche élargie du 14 novembre 2026. Propositions à valider, non encore intégrées aux bases, sauf deux déjà reprises : le laser piloté par les mêmes scènes et cues que le reste (section 6), et les timelines dans les scènes (section 4.9).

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
