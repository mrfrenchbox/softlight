# Étape 1 — Allumer et piloter de vrais projecteurs

Démarrée le 14 novembre 2026. Objectif du cahier des charges (section 5) : à la fin de l'étape, softlight allume et règle de vrais projecteurs, en Art-Net, sACN ou par un boîtier USB, depuis un patch et un inspecteur, avec master, noir d'urgence et annulation. La maquette (`spikes/ui-design`) reste la référence d'ergonomie ; le vrai logiciel est écrit à part, proprement, avec ses tests.

## Ce que l'étape contient

| Partie | Contenu | Où dans le code |
|---|---|---|
| Protocoles | Art-Net 4 (déjà fait), sACN E1.31, découverte des nodes Art-Net (ArtPoll) | `crates/sl-dmx` |
| Moteur de sortie | Un fil d'exécution à cadence fixe (44 images/s par défaut), en priorité haute, qui envoie les univers sans jamais attendre l'interface ni allouer de mémoire | `crates/sl-engine` |
| Modèle du show | Types de projecteurs (modes, canaux, 8/16 bits, valeurs par défaut), patch (univers, adresse, position), contrôles de cohérence (adresses qui se chevauchent, hors univers), commandes et annulation | `crates/sl-show` |
| Bibliothèque de projecteurs | Lecteur GDTF tolérant (fichiers 1.0 à 1.2 des fabricants), éditeur simple pour les projecteurs sans fichier | `crates/sl-gdtf` |
| Fichier de show | SQLite avec schéma versionné, sauvegarde automatique | `crates/sl-store` |
| Boîtiers USB | Toutes les familles « faisables » de l'annexe A du cahier des charges | `crates/sl-usbdmx` (un module par famille), envoi par `crates/sl-engine` |
| Interface | Le logiciel lui-même : patch, plan, inspecteur, sorties, moniteur DMX, master et noir, reprenant l'ergonomie validée sur la maquette | `apps/softlight` |
| Outil de test | Petit programme en ligne de commande pour la soirée de test : trouver les nodes, allumer un canal, faire un chenillard, sans attendre l'interface | `apps/sl-test` |

## Avancement

| Partie | État |
|---|---|
| sACN, découverte Art-Net | Fait, testé sans matériel (`sl-dmx`, 31 tests) |
| Moteur de sortie | Fait (`sl-engine`) : 44 images/s mesurées, aucune trame en retard, noir d'urgence qui garde les positions des lyres |
| Outil de test | Fait (`apps/sl-test`) : voir [outil-de-test.md](outil-de-test.md) |
| Modèle du show | Premier jet fait (`sl-show`, 18 tests) : types de projecteurs (8/16 bits, valeurs de repos), projecteurs intégrés (gradateur, RGB, RGBW, lyre basique), patch contrôlé (hors univers, chevauchement, première adresse libre), calcul des trames DMX avec master sur les intensités, commandes toutes annulables (un glissé de curseur = une seule étape) |
| Lecteur GDTF | Fait (`sl-gdtf`, 16 tests) : lit les 13 vrais fichiers de fabricants rassemblés pendant les essais, GDTF 1.0 compris (que la bibliothèque existante refusait) ; canaux 8/16 bits, valeurs de repos, avertissements au lieu de refus. Pas encore : pixels d'une barre séparés, canaux sur une deuxième adresse (DMXBreak), roues de gobos et couleurs détaillées |
| Fichier de show | Fait (`sl-store`, 8 tests) : un fichier SQLite marqué softlight avec numéro de format ; enregistré dans un fichier à côté puis échangé, donc jamais à moitié écrit (même si un antivirus tient l'ancien ouvert un instant) ; un show d'une version plus récente, d'un autre programme ou modifié à la main de façon incohérente est refusé avec la raison. Pas encore : sauvegarde automatique (viendra avec l'interface) |
| Interface | Fait (`apps/softlight`), la maquette devenue le logiciel : voir le tableau suivant et [softlight.md](softlight.md). Pas encore essayé avec un vrai node ni un vrai boîtier |
| Boîtiers USB | Écrits (`sl-usbdmx`, voir l'étape 5 ci-dessous), pas encore essayés sur un vrai boîtier |

## La maquette devient le logiciel (décidé le 15 novembre 2026)

La soirée avec de vrais projecteurs attend. Cette semaine, le logiciel est testé sur des écrans et vidéoprojecteurs, un node Art-Net/sACN, un boîtier DMX USB et un Mac Apple Silicon. La maquette devient donc le vrai logiciel (`apps/softlight`), branchée sur les briques réelles. La maquette d'origine (`spikes/ui-design`) reste telle quelle comme référence.

| Étape | Contenu | État |
|---|---|---|
| 1. Fusion | L'interface complète de la maquette dans `apps/softlight` ; démarrage sur un show vide (le dernier show quand l'enregistrement sera branché), « Ouvrir le show de démo » au menu ☰ | Fait |
| 2. Sorties vidéo + surfaces | Écrans et vidéoprojecteurs détectés (nom, résolution, fréquence), relistés toutes les 3 s : une sortie suit son écran par son nom quand on branche ou débranche. Tout le canevas est enregistré (surfaces, découpes, déformations, médias, sorties, scènes, cues, timelines, groupes, tempo, MIDI) : Ctrl+S, copie de secours chaque minute, dernier show rouvert au lancement, écran retrouvé par son nom à la réouverture (aperçu et avertissement s'il manque). Enregistrer une scène passe à Ctrl+Alt+S | Fait |
| 3. Interfaces | Vue « Interfaces » (barre du haut) : écrans (résolution, fréquence, sortie qui les utilise ou qui les attend), cartes réseau (VPN signalés, adresse automatique 169.254 signalée), nodes Art-Net trouvés en continu (univers, état, vu il y a…), boîtiers DMX USB reconnus par modèle (ENTTEC Pro/Mk2/Open DMX/DMXIS, DMXking ultraDMX, Eurolite, uDMX, Sunlite/Daslight) ou adaptateurs FTDI « à confirmer ». Barre d'état : nombre de nodes et de boîtiers. Les récepteurs sACN ne s'annoncent pas (normal) | Fait |
| 4. Patch réel | « Ajouter des projecteurs » dans les onglets Lyres, Wash, Barres LED et dans la vue Patch (type intégré ou fichier GDTF, mode, nombre, numéros, adresses à la suite) : le projecteur est dans le patch et sur le canevas. Ce que le canevas lui donne (intensité, couleur RGB/RGBW, pan/tilt, roue, gobos, prisme, iris, frost, zoom, net) part en DMX, master et noir compris. Bouton DMX dans la barre du haut (arrêté au lancement), destinations par univers dans la vue Interfaces, moniteur DMX réel en bas. Patch enregistré avec le show, annulable dans la vue Patch. Pas encore : strobe (le sens du canal dépend du projecteur), pixels des barres LED (une couleur par barre), attributs propres à chaque GDTF dans l'inspecteur (en partie fait à l'étape 8 : les réglages pilotés du vrai type) | Fait |
| 5. Boîtiers USB | Un module par famille (`crates/sl-usbdmx`), d'après le code d'OLA et QLC+ et les documents des fabricants, vérifiés par une seconde lecture des sources : protocole ENTTEC Pro (ENTTEC Pro et Mk2 1er univers, DMXIS, DMXking ultraDMX (l'ultraDMX Pro offre sa sortie 2 après sa première ouverture ; le MAX, les sorties qu'il déclare), Eurolite USB-DMX512 PRO et PRO MK2), Open DMX et câbles FTDI génériques, uDMX et copies, AVLdiy, Velleman K8062, Nodle/FX5/Digital Enlightenment, DMXCreator, ShowJockey, DMX4ALL. Un fil par boîtier (`sl-engine/usb_output.rs`) qui le rouvre tout seul s'il est débranché puis rebranché ; lumière coupée avant de lâcher un boîtier. Destinations USB par univers dans la vue Interfaces, enregistrées dans le show (format 2). Nicolaudie (Sunlite, Daslight) listé mais jamais piloté (licence) | Fait, pas encore essayé sur un vrai boîtier |
| 6. Tout enregistré | Groupes, scènes, cues, timelines, effets dans le fichier de show | Fait : canevas (étape 2), patch et destinations réseau (étape 4), destinations USB (étape 5) |
| 7. Mac | Vérifier la compilation et le lancement sur Apple Silicon | Corrections du code faites d'après une revue pour macOS ; reste la liste de vérification à suivre sur le Mac : [verification-mac.md](verification-mac.md) |
| 8. Lyres et plateau | Un seul onglet Lyres (spot, beam, wash, hybride) avec un filtre par modèle, et l'inspecteur qui suit le vrai type ; l'onglet « Barres LED » renommé « Fixes » ; un plateau à la taille du lieu, « Tout voir » et un zoom arrière plus large. Détail, ordre de travail en trois lots et choix faits : [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md) | Fiche écrite et validée le 15 novembre 2026. Fait (15 novembre 2026), voir la liste ci-dessous |

Étape 8, ce qui est fait le 15 novembre 2026 (mode d'emploi : [softlight.md](softlight.md)) :

- **Lot 1, voir tout le plan** : « Tout voir » (barre du plan, clic droit, palette, aide, touche Origine, aussi pendant un dessin) cadre le plateau et tout ce qui est posé, et un show s'ouvre ainsi cadré ; zoom arrière plus large, 100 % = le plateau remplit la vue ; grille qui s'adapte, son pas écrit dans la barre du plan et la légende ; projecteurs lisibles de loin ; trackpad du Mac (deux doigts déplacent, pincer zoome).
- **Lot 2, un seul onglet Lyres et le plateau à la taille du lieu** : onglets Surfaces · Lyres · Fixes · Groupes · Sorties · Médias ; liste par modèle avec pastilles et « Sélectionner les N » ; l'ajout de projecteurs suit le type ; taille du plateau dans l'inspecteur (« Plateau », point fixe 3 × 3) ; nouveaux éléments au milieu de la vue, projecteurs ajoutés en rangées. Fichier au format 3 : PC et Mac à mettre à jour ensemble.
- **Lot 3, l'inspecteur montre le vrai projecteur** : en-tête du vrai type, réglages que le mode a vraiment, sélection mixte avec un compte (« 16/40 »), ligne Couleur du vrai système, « Autres canaux », valeurs de repos du projecteur ; le plan et « Animer un réglage » suivent la même règle.
- **Vidéo** (constats 1, 2 et 4 de la fiche) : chaque vidéo garde sa forme, dans 1280 × 720 au plus (ffmpeg 4.3 ou plus) ; « Vidéo illisible » et la raison dans l'inspecteur ; infobulles de « Miroir vertical » et « Rotation » corrigées. Reste ouvert : les vignettes décodent chaque vidéo tant que l'onglet Médias est ouvert.

Retours du 15 novembre 2026, faits dans la foulée : à l'ajout de projecteurs, le groupe se choisit (nouveau groupe au nom des projecteurs par défaut, au lieu du premier groupe de l'onglet) ; un clic sur un média de la bibliothèque le sélectionne (avant, seul le glisser marchait) ; bouton « Vidéo » à côté de « DMX » (arrêté au lancement, comme le DMX).

### Audit et revues du 15 novembre 2026

Tout le code a été relu (audit par domaine, revue des changements du jour, revue pour macOS), chaque constat vérifié une seconde fois avant correction. Corrigé :

- **Sûreté de la lumière** : le bouton DMX est un vrai interrupteur, même quand une partie est en panne ; « Relancer le réseau » à part. Les paquets sACN de fin respectent le noir. Les numéros de séquence ne repartent plus de 1 quand une destination change (un récepteur strict figeait l'univers). Un boîtier qui a raté une écriture n'est plus compté « dans le noir » avant d'avoir vraiment reçu la lumière coupée. Une sortie d'un boîtier à deux sorties qui perd son univers reçoit d'abord la lumière coupée. Un fil de boîtier qui plante est rouvert ou signalé. Ctrl+B marche toujours, pendant une saisie, une question, ou depuis une sortie.
- **Plantages évités** : shader refusé par la carte graphique (Windows comme Mac), numéro de série contenant un caractère nul, écran inaccessible sur Mac.
- **Pertes de données évitées** : un mode GDTF qui rendait le show impossible à rouvrir est écarté à l'import ; notes du panneau du bas enregistrées ; ⌘Q écrit la copie de secours ; matériaux retrouvés par leur nom d'un ordinateur à l'autre ; show abîmé réparé à l'ouverture.
- **Fenêtre réduite** : le show, le DMX et la copie de secours continuent.
- **Vidéo** : couleurs justes (elles étaient trop sombres), mémoire de la carte graphique libérée à chaque changement de show, vidéos non montrées arrêtées, vignettes calculées seulement dans l'onglet Médias, surfaces vides noires sur les sorties, fenêtres de sortie qui ne prennent plus le clavier.
- **Mac** : diffusion Art-Net par la carte choisie, veille des écrans empêchée pendant que softlight tourne, tailles en pixels sur écran Retina, fenêtre à la taille de l'écran, ffmpeg de Homebrew trouvé, écriture disque sûre.
- **Clavier** : touches de scènes 1 à 9 sur clavier AZERTY.
- **Lecture** : changer le tempo ne fait plus sauter les effets ni les timelines (horloge des temps continue) ; un effet qui apparaît ou disparaît avec une scène suit le fondu au lieu de démarrer ou s'arrêter d'un coup.
- **Verrous** : une forme verrouillée (sa surface ou son groupe) n'est plus changée par les boutons « Ajuster » ni par l'inspecteur ; le cadre verrouillé d'une sortie garde sa forme.

Limite connue : le pixel mapping (barres et wash qui prennent l'image des surfaces) ne se voit pour l'instant que sur le plan ; en DMX, chaque projecteur reçoit une seule couleur.

Reste à décider avec toi (changements de comportement) : la règle de priorité entre réglage à la main, cues et timeline ; le glisser d'une clé de timeline par-dessus une autre ; le double-clic sur une scène ou une cue, qui la lance d'abord ; le déplacement des membres d'un groupe dans l'onglet Groupes ; le vrai tap tempo ; à plus long terme, des fenêtres de sortie indépendantes (voir ci-dessous) et des boîtes de dialogue de fichier qui ne figent plus les sorties vidéo.

### La lecture et le DMX sur leur propre fil (16 novembre 2026)

Décidé avec toi : les fondus et le DMX ne doivent plus suivre la vitesse de la fenêtre. Fait :

- **Un fil de lecture** (« softlight lecture ») joue le show et calcule le DMX toutes les 20 ms quand la fenêtre ne le fait pas elle-même : fenêtre lente, réduite ou cachée, ou retenue par un dialogue de fichier. Quand la fenêtre tourne à 60 images/s, il ne fait que vérifier.
- **Les dialogues de fichier** (ouvrir, enregistrer sous, fichier GDTF, import et export SVG) et **l'écriture sur disque** d'un enregistrement ou de la copie de secours ne retiennent plus la lumière. Pour toi rien ne change : le dialogue s'ouvre au clic, la fenêtre attend ta réponse.
- **Fenêtre « Performances »** : lignes « Lecture » (calculs par la fenêtre, par le fil, plus long écart) et « DMX » (calculs réels par seconde, état de la sortie).
- Mesuré sur ce PC, version release, show de démo, carte logicielle forcée (`SOFTLIGHT_GPU=cpu`, la fenêtre à 1 ou 2 images/s) : **avant**, la lumière était calculée 1 à 2 fois par seconde, avec 831 ms entre deux calculs ; **après**, 51 fois par seconde (49 par le fil, 2 par la fenêtre), plus long écart 20 ms.
- Avec la vraie carte graphique et des sorties affichées en fenêtres de test (1, 2, 3 sorties) : la fenêtre tombe à 30, 20, 15 images/s, parce que chaque fenêtre de sortie attend son écran à tour de rôle (15, 31, 48 ms). Avant, la lumière tombait avec elle (30, 20, 16 calculs par seconde, écarts de 33, 50, 67 ms). Maintenant la fenêtre recalcule la lumière avant chaque fenêtre de sortie : 61 calculs par seconde, écart de 19 à 20 ms.

**Reste, à décider avec toi :**

- Les fenêtres de sortie et leurs 30, 20, 15 images/s : traité le soir même, voir la section suivante.
- Pendant qu'un dialogue de fichier est ouvert, la fenêtre et les sorties vidéo restent figées (la lumière, non). Décidé depuis : aucun dialogue de fichier en Live (voir « Corrections de la revue du 16 novembre 2026 »).

### Plusieurs sorties vidéo à 60 images/s (16 novembre 2026, soir)

Le point de départ était faux, et la mesure l'a montré. Les sorties ne s'attendaient pas l'une l'autre : softlight était **en arrière-plan**, et le pilote NVIDIA de ce PC limite les programmes en arrière-plan à 60 images par seconde, toutes leurs fenêtres ensemble (réglage « Fréquence d'images max. en arrière-plan »). D'où 60 images/s sans sortie, 30 avec une, 20 avec deux, 15 avec trois, quel que soit le mode d'affichage essayé (synchro verticale, Mailbox, sans synchro ; DirectX 12 et Vulkan). Et softlight se mettait lui-même en arrière-plan : en version release, chaque vidéo jouée ouvrait une fenêtre de terminal (le lecteur `ffmpeg`), qui passait devant.

Fait :

- **Plus de terminal** à l'ouverture d'une vidéo : softlight reste au premier plan.
- **La synchro verticale est gardée** (jamais de déchirure, chaque image montrée une fois), sur Windows comme sur Mac. Mesuré au premier plan : 60 images/s avec 1, 2 et 3 sorties en fenêtres de test ; sans plafond, 3 fenêtres à 323 images/s sur l'écran à 360 Hz, et deux sorties plein écran sur deux écrans 60 Hz à 61 images/s pour l'ensemble : les attentes ne s'additionnent pas. Le mode Mailbox n'apporte rien ici et ferait dériver le plafond par rapport à l'écran (une image sautée ou doublée de temps en temps) ; le Mac ne l'a pas.
- **La lumière ne dépend plus des sorties** : la fenêtre ne garde plus l'état du programme pendant qu'une sortie est affichée. Mesuré dans le pire cas rencontré (softlight derrière un jeu qui occupait toute la carte graphique, 2 à 5 images/s, jusqu'à 850 ms pour afficher les sorties) : 48 à 50 calculs de la lumière par seconde, plus long écart 21 à 22 ms. Avant ce changement, le même soir, dans des situations voisines : 90 ms, 203 ms, et une fois plus de 5 secondes sans calcul. La fenêtre ne refait donc plus de calcul avant chaque sortie.
- **softlight dit quand il est ralenti en arrière-plan** : compteur d'images/s orange (« arrière-plan ») dans la barre d'état, explication et remède dans la fenêtre Performances et dans le rapport, qui dit aussi « Premier plan : oui / non ».
- **Une couche de moins par sortie** : une fenêtre de sortie est effacée en noir par la carte, softlight ne peint plus son fond.
- **Carte logicielle** : démarrage en qualité « Légère » et plafond 30, avec un avertissement dans la barre d'état, qui ouvre Performances.
- La fenêtre Performances affiche le temps pendant lequel la fenêtre retient le fil de lecture (« dont verrou tenu »).

**À faire de ton côté** : dans le Panneau de configuration NVIDIA, « Gérer les paramètres 3D », mettre « Fréquence d'images max. en arrière-plan » sur Désactivé (ou seulement pour softlight). Sinon, pendant un spectacle, garder softlight au premier plan.

**Reste** : softlight en arrière-plan sur une carte graphique très occupée peut encore voir ses images se figer (la lumière, non) ; et fenêtre principale réduite, les sorties ne sont redessinées qu'environ 10 fois par seconde. Lever ces limites demande de présenter chaque sortie depuis son propre fil : un chantier à part, à décider avec toi.

### Une image qui ne bouge pas n'est calculée qu'une fois (16 novembre 2026)

Pour les cartes graphiques faibles (intégrée, ou le processeur seul). Fait :

- **Surfaces fixes** : une surface qui joue une image, ou un matériau sans mouvement (« Couleur unie »), avec seulement des effets sans mouvement (« Luminosité », « Inverser », « Miroir », « Pixeliser », « Postériser », « Vignette », « Coloriser »), est calculée une fois, puis gardée tant que rien ne change : réglage, effet, cadrage, couleur, qualité de l'image. Avant, tout était recalculé à chaque image. Une vidéo, un matériau qui suit le tempo ou le temps, un effet comme « Teinte » ou « Kaléidoscope » sont dessinés à chaque image, comme avant. L'image affichée est exactement la même.
- **Vignettes et aperçu** de l'onglet Médias : pareil pour une image ou un matériau sans mouvement.
- **Vignette d'une vidéo** (décidé avec toi) : une image fixe. softlight lit la vidéo le temps d'en prendre une image, puis l'arrête ; plus aucune vidéo n'est décodée en continu pour sa vignette. Le grand aperçu et les surfaces jouent les vidéos comme avant.
- **Fenêtre « Performances »** : ligne « Surfaces : N dessinée(s), M gardée(s) ».
- Décidé avec toi : la fenêtre garde toujours son rythme, softlight ne la ralentit pas quand rien ne bouge.

Vérifié par des tests, dont six sur la vraie carte graphique de ce PC, sans ouvrir de fenêtre. **Pas encore mesuré** : le gain en images par seconde sur une carte faible (il faut lancer softlight).

### Corrections de la revue du 16 novembre 2026

- **Démarrage impossible** (aucune carte graphique trouvée, fenêtre refusée) : une boîte de message le dit, avec la raison ; avant, le programme se fermait sans rien montrer. La même chose est écrite dans `softlight-erreur.txt` (dossier temporaire), avec les erreurs que personne ne peut voir à l'écran (carte graphique pendant le show, copie de secours impossible à la fermeture, arrêt inattendu).
- **`SOFTLIGHT_GPU` qui ne correspond à aucune carte** : la fenêtre « Performances » dit « sans effet, aucune carte ne correspond » au lieu de « choix forcé ».
- **Dossiers `demo` et `materiaux`** : le programme ne contient plus le chemin de l'ordinateur où il a été compilé. Il les cherche à côté de lui, puis dans le projet s'il est lancé depuis le projet, puis (pour `materiaux`) dans ton dossier personnel de softlight s'il ne peut pas écrire à côté de lui.
- **Rapport de performances** (`SOFTLIGHT_PERF_LOG`) : une écriture ratée n'est plus prise pour un rapport écrit ; elle est notée et réessayée.
- **Plafond d'images/s** : jamais moins de 15, aucun réglage ne peut figer la fenêtre.
- **Horloge du show** : elle ne recule jamais, même de quelques millisecondes entre la fenêtre et le fil de lecture.
- Erreurs du dossier des matériaux (nouveau matériau, ouvrir le dossier ou l'éditeur) : dites dans la barre d'état au lieu de la console.

Après les deux relectures du même jour (aucun défaut grave trouvé), corrigé :

- **Aucune fenêtre de fichier en Live** (décidé avec toi). Tant qu'une fenêtre de fichier du système est ouverte, les sorties vidéo restent figées sur leur dernière image et Ctrl+B (noir) ne répond plus, même si la lumière continue. En Live, softlight refuse donc « Ouvrir… », « Enregistrer sous… », « Enregistrer » pour un show sans fichier (aussi quand c'est la question « enregistrer avant de… » qui le demande), le fichier GDTF, l'import et l'export SVG. La barre d'état dit : « Mode Live : repasse en Édition (touche E) pour ouvrir, enregistrer sous, importer ou exporter un fichier. » Les entrées du menu ☰ et le bouton d'export de l'inspecteur sont grisés, avec la même phrase au survol. Ctrl+S sur un show déjà enregistré et la copie de secours continuent en Live.
- **Les fenêtres de fichier sont rattachées à la fenêtre de softlight** : elles s'ouvrent au-dessus d'elle. Fait sans code dangereux, mais **pas encore vu à l'écran**, ni sur Windows ni sur Mac.
- **Liste des écrans** (toutes les 3 s) et **dossier des matériaux** (chaque seconde) : softlight les lisait en retenant le fil de lecture. Brancher un projecteur, ou un dossier sur un disque lent, pouvait donc faire hésiter la lumière. Ils sont maintenant lus sans le retenir. Rien ne change pour toi : un matériau enregistré est repris en une seconde, un écran branché est vu en 3 secondes.
- **Copie de secours inutile** : quand tu enregistrais un show au moment où sa copie de secours devait s'écrire (par exemple « Enregistrer » avant un nouveau show), la copie pouvait être écrite juste après et rester sur le disque, d'où une question « récupérer ? » pour rien au lancement suivant. Une telle copie est maintenant supprimée.
- **Horloge du show au démarrage** : elle faisait un saut en avant, une fois, à la première image (de la durée du démarrage). Elle démarre maintenant à la première image, sans saut.
- **Vignettes des vidéos** : softlight ne lit plus la date du fichier vidéo chaque seconde (un disque qui cale pouvait figer les projections). La vignette d'une vidéo reste donc la même tant que le show est ouvert, même si tu remplaces le fichier, comme pour une image.
- **Vidéo illisible dans l'onglet Médias** : elle n'est plus redemandée sans arrêt. softlight la laisse, puis la réessaie toutes les 10 secondes ; une vidéo encore en cours de copie finit par avoir sa vignette.
- **Ordinateur très lent** (plus de 2 secondes par image) : une vidéo jouée était arrêtée et relancée à chaque image et ne montrait jamais rien. Elle n'est plus arrêtée que si personne ne la demande pendant 3 images.
- **Flux live rangé parmi les effets d'une surface** : la surface est bien redessinée à chaque image (elle pouvait rester figée).
- **Tests** : le réglage d'un matériau ou d'un effet animé par une timeline ou un effet au tempo fait bien redessiner la surface (vérifié aussi sur la carte graphique). `SOFTLIGHT_REQUIRE_GPU=1` fait échouer les tests de carte graphique qui ne peuvent pas tourner, au lieu de les laisser passer sans rien vérifier : lancés ainsi sur ce PC, les huit tests de carte ont tourné.
- Les commentaires et la carte du code disent maintenant ce qui est vrai : un calcul de la lumière peut attendre 120 ms quand tu changes de carte réseau pendant que le DMX est envoyé ; et si le fil de lecture s'arrête sur une erreur, la fenêtre prend le relais, mais une deuxième erreur du même genre ferme softlight.

**Reste, à savoir :** une fenêtre de fichier ouverte en Édition fige toujours les sorties vidéo et Ctrl+B ; passe en Live pendant le spectacle.

## Ordre de travail

1. sACN et découverte Art-Net, testés sans matériel (paquets construits et relus).
2. Moteur de sortie et outil de test : dès ce point, on peut allumer une vraie lyre.
3. Modèle du show : types de projecteurs, patch, commandes, annulation.
4. Lecteur GDTF et bibliothèque.
5. Fichier de show et sauvegarde automatique.
6. Interface : patch, plan, inspecteur, sorties, moniteur DMX.
7. Soirée de test, avec un node Art-Net.
8. Boîtiers USB ENTTEC.

## Règles appliquées

Celles de la section 8 du cahier des charges : pas de `unsafe`, aucune erreur ignorée, toute donnée extérieure validée, le fil DMX n'alloue pas et ne se bloque jamais, petits fichiers, tests écrits avant le code pour le moteur, les protocoles et les fichiers, relecture de chaque changement.

## Soirée de test (fin de l'étape)

À préparer de ton côté :

- un node Art-Net ou sACN, ou un boîtier USB ENTTEC, avec son adresse IP et ses univers ;
- au moins un projecteur (une lyre et une barre LED, idéalement), avec son mode DMX et son adresse ;
- le câble réseau ou USB, et ton ordinateur sur le même réseau que le node.

À vérifier ensemble :

1. softlight trouve le node sur le réseau.
2. Un canal s'allume, puis un chenillard tourne sans saccade.
3. Le projecteur patché répond à l'inspecteur : intensité, couleur, pan/tilt, gobo, zoom.
4. Master et noir d'urgence coupent bien tout, instantanément.
5. Annuler / refaire, puis fermer et rouvrir le show : tout est retrouvé.
6. 10 minutes de sortie continue sans trame perdue (moniteur DMX).
