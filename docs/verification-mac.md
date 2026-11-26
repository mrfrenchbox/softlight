# Vérification sur le Mac (étape 7)

À suivre dans l'ordre, sur le Mac Apple Silicon. À chaque étape, note ce qui ne se passe pas comme écrit. À la fin, renvoie les textes copiés du Terminal, des captures (⌘⇧4) de la vue Interfaces et ta liste de remarques.

Le code a déjà été relu pour macOS et corrigé là où c'était possible sans Mac (voir [etape-1.md](etape-1.md)). Ce qui reste ne peut se vérifier que sur la machine.

## 1. Préparer le Mac

- [ ] **Copier le projet** : tout le dossier `softlight` **sauf le dossier `target`** (31 Go, inutile sur Mac), par disque, clé USB ou AirDrop (un zip suffit). Le ranger dans un dossier local, par exemple `~/softlight` : pas sur la clé, pas dans iCloud Drive, ni dans un Bureau ou des Documents synchronisés.
- [ ] **Outils d'Apple** : ouvrir l'app Terminal, taper `xcode-select --install` et valider la fenêtre. Vérifier avec `clang --version`. Si Xcode complet est installé : `sudo xcodebuild -license accept`. Sans ces outils rien ne compile (softlight compile du code C pour SQLite et pour les boîtiers HID).
- [ ] **Rust** : l'installer avec rustup, **pas** avec `brew install rust` : `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, installation par défaut. Fermer et rouvrir Terminal, puis `cd ~/softlight` et `rustup show` : la version 1.100.0 demandée par le projet s'installe toute seule. `rustc --version` doit afficher 1.100.0.
- [ ] **ffmpeg** (pour les vidéos) : si `brew --version` ne répond pas, installer Homebrew depuis brew.sh et exécuter les deux commandes « Next steps » affichées à la fin. Puis `brew install ffmpeg`. Il faut ffmpeg 4.3 ou plus récent : vérifier avec `ffmpeg -version` (celui de Homebrew convient). softlight le trouve dans `/opt/homebrew/bin` même si le PATH ne le contient pas ; s'il manque, l'inspecteur d'une vidéo le dit.
- [ ] **Réglages macOS** :
  - Réglages Système > Bureau et Dock > Mission Control > « Les écrans disposent de Spaces distincts » **activé**. Sinon, une sortie plein écran noircit tous les autres écrans. Le changer demande de fermer la session.
  - Réglages Système > Écrans : chaque projecteur en **écran étendu**, jamais en recopie.
  - Brancher le secteur, couper le mode Économie d'énergie, activer « Ne pas déranger » pendant les essais vidéo.
- [ ] **Réseau lumière** : brancher l'adaptateur Ethernet et répondre « Autoriser » à « Autoriser l'accessoire à se connecter ? » (pareil plus tard pour le boîtier DMX USB). Réglages Système > Réseau > l'adaptateur > Détails > TCP/IP : Manuellement, une adresse dans le réseau du node (par exemple 2.0.0.50, masque 255.0.0.0), sans routeur. Noter si le Wi-Fi reste connecté pendant les essais.

## 2. Compiler et lancer

- [ ] Depuis **l'app Terminal** (pas le terminal intégré d'un éditeur, sinon macOS peut bloquer le réseau local pour cet éditeur) : `cd ~/softlight` puis `cargo run -p softlight --release`. Le premier build demande Internet et dure 5 à 15 minutes ; seules les lignes « error » bloquent (copier alors les 30 dernières lignes).
- [ ] Premier lancement : accepter les questions de macOS (accès de Terminal aux dossiers, « Surveillance de l'entrée » si elle apparaît, et « Autoriser » softlight à recevoir des connexions si le coupe-feu est actif ; cette question revient après chaque recompilation).
- [ ] La fenêtre doit tenir dans l'écran du Mac (barre d'état du bas visible).
- [ ] softlight empêche lui-même la veille des écrans tant qu'il tourne : laisser le Mac 15 minutes sans y toucher, écran et projecteurs doivent rester allumés.

## 3. Fichiers et clavier

- [ ] ⌘S enregistrer, ⌘O ouvrir, ⌘N nouveau, ⌘K palette. Enregistrer un show dans un dossier local (`~/softlight-shows`), le rouvrir.
- [ ] Modifier le show puis fermer avec le **bouton rouge** : la question « enregistrer ? » doit apparaître.
- [ ] Modifier le show puis quitter avec **⌘Q** : pas de question (macOS), mais au lancement suivant softlight doit proposer la **copie de secours** avec la modification.
- [ ] Un show fait sur Windows : les matériaux du dossier `materiaux` doivent être retrouvés ; les vidéos et images, pas encore (attendu, à noter). Le PC et le Mac doivent avoir la même version de softlight : depuis le 15 novembre 2026, le canevas est au format 3, et un softlight plus ancien refuse le show (« mets softlight à jour »).
- [ ] Touches **1 à 9** (scènes) sur le clavier AZERTY du Mac, sans Maj : toutes doivent lancer leur scène, 4 et 8 comprises. Puis ⌘B (noir), ⌘A, G, L, E, Échap. ⌫ doit supprimer la surface choisie. L'aide demande fn+F1.
- [ ] **Annuler** : déplacer une surface, régler une intensité, enregistrer une scène, puis **⌘Z** trois fois : tout revient, dans l'ordre ; **⌘Y** et **⌘⇧Z** refont. Le menu ☰ doit dire « Annuler : … » avec le nom de l'étape. Pendant la saisie d'un nom, ⌘Z doit défaire seulement ce qui est tapé dans le champ. Sur le clavier AZERTY du Mac, ⌘Z est la touche Z (à côté de A), pas W.
- [ ] **Clic droit et suppression** : sur le trackpad, clic à deux doigts (et Ctrl + clic, s'il donne un clic droit dans d'autres programmes) sur un projecteur du plan et sur une ligne de l'onglet Lyres : le menu doit s'ouvrir, même en glissant un peu pendant le clic. L'étiquette du plan apparaît après une demi-seconde immobile, à côté du pointeur, et n'empêche jamais de cliquer. Sélectionner deux projecteurs, **⌫** : la question « Supprimer 2 projecteurs ? » ; Entrée supprime, ⌘Z les remet avec leur adresse. Cocher « Ne plus demander » puis la décocher dans le menu ☰ : elle doit revenir après un redémarrage de softlight. Dans la vue Patch : sélectionner une ligne, **⌫** (sans fn) : la même question, et le projecteur quitte aussi le plan ; ⌫ gardé enfoncé ne pose la question qu'une fois.
- [ ] Trackpad : deux doigts doivent déplacer le plan, le pincement zoomer ; une molette de souris zoome, Espace + glisser déplace le plan, Ctrl (ou ⌘) + molette zoome. Noter ce qui gêne. Attendu : une Magic Mouse (et certains pilotes de souris à défilement doux) déplace le plan au lieu de zoomer. L'aide (fn+F1) liste ces gestes.
- [ ] « Tout voir » : la touche Origine, **fn + ←** sur un MacBook, doit cadrer le plateau et tout ce qui est posé, aussi pendant un dessin point par point (P).
- [ ] Cadrage à l'ouverture : ouvrir le show de démo puis un show enregistré, sur l'écran du MacBook. Le plateau doit être cadré en entier, sans morceau caché sous la barre du plan, pendant que la fenêtre prend sa taille.

## 4. Écrans et sorties vidéo

- [ ] Vue Interfaces > « Écrans et vidéoprojecteurs » : l'écran du Mac est l'écran 1 (principal), le projecteur apparaît avec son nom. Les tailles sont maintenant en **pixels** (par exemple 3024 × 1964 pour un MacBook Pro 14 pouces). Un écran marqué « inaccessible » ne doit jamais recevoir de sortie.
- [ ] Dans l'inspecteur d'une sortie, choisir l'écran du projecteur, puis le bouton **Vidéo** : la sortie passe en plein écran sur le projecteur (animation d'environ 1 s) et l'écran du Mac reste utilisable, raccourcis compris.
- [ ] En mode Édition, Échap sur la sortie la retire. En mode Live, Échap ne doit rien faire.
- [ ] Mire « Grille » nette, cercle rond, coins rouge, vert, bleu, jaune aux bons coins. Souris tout en haut de l'écran du projecteur : noter si une barre de titre ou de menu passe sur l'image.
- [ ] Compteur d'images par seconde de la barre d'état avec une, deux puis trois sorties (fenêtres de test ou projecteurs), softlight au premier plan : il doit rester au plafond (60). S'il tombe à 30 puis 20, noter le nombre de sorties et copier le rapport de la fenêtre Performances : sur Mac les fenêtres additionneraient alors leurs attentes de l'écran, ce qui n'arrive pas sur Windows.
- [ ] **Déchirure** : sur chaque projecteur, faire défiler vite une image de gauche à droite (une vidéo avec un travelling, ou une surface déplacée à la souris). L'image ne doit jamais être coupée en deux par une ligne horizontale. Le Mac affiche en synchro verticale (« Fifo »), le seul mode sans déchirure qu'il propose.
- [ ] **Fond des sorties** : une sortie dont la zone n'a pas la forme de l'écran doit avoir des bandes **noires** autour de l'image (pas grises, pas transparentes, pas d'image fantôme). softlight ne peint plus ce fond : il compte sur l'effacement de la fenêtre.
- [ ] **Arrière-plan** : sorties affichées, cliquer dans une autre application, puis mettre une autre application en plein écran sur l'écran du Mac. Noter les images par seconde (le compteur passe en orange avec « arrière-plan » si softlight est ralenti) et si l'image des projecteurs saccade. La lumière doit garder son rythme (fenêtre Performances, ligne « Lecture » : écart proche de 20 ms).
- [ ] Fenêtre Performances, ligne « dont verrou tenu » avec trois sorties : quelques millisecondes.
- [ ] Débrancher le projecteur pendant la diffusion (la sortie ne doit pas rester plus de 3 s sur l'écran du Mac), puis le rebrancher (elle doit revenir seule). Avec deux projecteurs, débrancher l'un et regarder si l'autre refait l'animation plein écran.
- [ ] **Supprimer une sortie en direct** : deux projecteurs en plein écran, mode Édition, supprimer la première sortie de la liste (clic droit). L'autre projecteur ne doit montrer ni éclair noir ni animation plein écran.
- [ ] **Trapèze** : mire « Grille », glisser un coin dans l'aperçu, curseur sur les sorties (C). Le coin de même couleur bouge sur la projection, les lignes restent droites, et l'image ne montre ni trait noir ni point qui scintille entre ses morceaux. Regarder aussi la bande passante : compteur d'images par seconde avec un trapèze et une vidéo plein cadre.
- [ ] **Fondu de bord et niveau de noir** (deux vidéoprojecteurs, ou un seul) : mire « Blanc », fondu de 20 % à droite : la rampe est lisse, sans marche visible. Image noire, niveau de noir monté : le noir s'éclaircit hors du fondu, pas dedans. Mire « Blanc » avec le niveau de noir : le blanc ne baisse pas. Sur Mac, vérifier surtout que les couleurs ne changent pas au passage (la fenêtre doit être dans un format sans conversion de couleur).
- [ ] **Écran LED** (processeur branché en HDMI, écran étendu) : mire « Dalles », pixel pour pixel. Une dalle de 128 × 128 px doit faire 128 pixels de la sortie, sans flou, même si l'écran du processeur n'est pas à 100 % dans les réglages d'affichage. Le noir autour du mur est bien noir.

## 5. Vidéos et matériaux

- [ ] Menu ☰ > show de démonstration : les vidéos doivent bouger, sans « Vidéo illisible » dans l'inspecteur d'une vidéo. Si ce message apparaît, copier sa raison et le résultat de `ffmpeg -version`.
- [ ] Cliquer chaque matériau de la bibliothèque : ni image noire ni « erreur dans le code » ; copier les lignes « shader … » ou « carte graphique : … » du Terminal s'il y en a. Comparer les couleurs avec le PC.
- [ ] « Nouveau matériau » ouvre TextEdit : avant d'écrire, désactiver Édition > Substitutions > Guillemets intelligents et Correction automatique, sinon l'en-tête du matériau casse.
- [ ] Lecture des vidéos HAP, le décodeur seul : dans Terminal, `cargo test -p sl-hap` doit finir sans échec. Puis `cargo test --release -p sl-hap --test bench -- --ignored --nocapture` et copier les lignes affichées : c'est le temps que le Mac met à lire une image HAP.
- [ ] Le lecteur vidéo, sans fenêtre : `SOFTLIGHT_REQUIRE_GPU=1 SOFTLIGHT_REQUIRE_FFMPEG=1 cargo test -p sl-video -p softlight` doit finir sans échec. Copier la ligne « écarts HAP carte / processeur » de `cargo test -p softlight video_tests -- --nocapture` : elle dit si la puce Apple décompresse les images HAP elle-même (textures BC). Si un test dit « carte sans textures compressées BC », les vidéos HAP passent par le processeur : le noter. Puis la mesure 4K : `cargo test --release -p sl-video --test ffmpeg_play -- --ignored --nocapture` (ligne « 4K60 H.264 ») et `cargo test -p softlight cost_of_a_4k -- --ignored --nocapture`.
- [ ] Une vidéo **HAP** (en faire une avec un clic droit « Convertir en HAP » sur une vidéo de la démo, mode Édition : la barre d'état montre l'avancement, puis la copie `….hap.mov` apparaît dans la bibliothèque) : elle joue, même sans ffmpeg ; ses couleurs sont celles de la vidéo d'origine.
- [ ] Réglages de lecture, sur une surface : vitesse 50 % puis 200 %, « Une fois » (dernière image, puis « Noir »), « Aller-retour », points d'entrée et de sortie (« Entrée ici »), « Caler sur le tempo » à 4 temps puis Tap : l'image ne saute jamais quand la vitesse ou le tempo changent. Une scène qui amène la vidéo la relance ; avec « Reprendre où elle en était », elle continue.
- [ ] Une vidéo H.264 4K (ou la plus grande que tu as), qualité « 4K » dans l'inspecteur d'une sortie : noter si elle saccade, et les images par seconde de la barre d'état ; puis la même en HAP.
- [ ] Une vidéo transparente (HAP Alpha ou ProRes 4444) au-dessus d'une autre surface : les bords sont propres, sans halo clair.
- [ ] Un show dont une surface joue une vidéo d'une clé USB, ouvert clé débranchée : « Vidéo illisible », fichier introuvable. Brancher la clé : la vidéo doit démarrer d'elle-même en 5 secondes environ.

## 6. Réseau et DMX

- [ ] Vue Interfaces > Cartes réseau : la carte Ethernet apparaît sous un nom du type `en5` (normal sur Mac) avec son adresse 2.x ou 10.x.
- [ ] « Nodes Art-Net trouvés » : le node doit apparaître en moins de 5 s. Sinon : Réglages Système > Confidentialité et sécurité > Réseau local (Terminal) et Réseau > Coupe-feu. Si MadMapper est ouvert en même temps, noter si « port 6454 pris » s'affiche.
- [ ] Sortie DMX : choisir **la carte Ethernet** dans « Par », destination = le node trouvé, puis Démarrer : la lumière suit, « 0 erreur(s) d'envoi », « 0 en retard ».
- [ ] Puis « Art-Net en diffusion », puis « sACN (multicast) », avec le Wi-Fi connecté puis coupé : noter quand le node ne reçoit plus.
- [ ] Bouton DMX : un clic éteint (lumière coupée, lyres en place), un clic rallume.

### Pixel mapping et barres LED

- [ ] Dans Terminal : `SOFTLIGHT_REQUIRE_GPU=1 cargo test -q -p softlight sample_tests -- --nocapture --test-threads=1`. Les 7 tests passent ; copier les lignes « relecture … » (sur le PC : 3 à 5 µs pour 256 × 144) et « réduction … » (sur le PC, GTX 1060 : copie 21 à 25 µs, moyenne 78 µs). Ces tests n'ouvrent aucune fenêtre.
- [ ] Une surface qui joue « Dégradé », vitesse à 0. Ajouter une « Barre LED RGB 32 pixels », la poser au milieu de la surface, cocher **Pixel mapping**, intensité à 100 % : la barre montre le dégradé sur le plan, dans le même sens que la surface (pas retourné, pas à l'envers), et le moniteur DMX montre le même sens, canaux 1, 4, 7…
- [ ] Même chose avec une vidéo, sur une vraie barre : les pixels suivent l'image, sans à-coup, et ne scintillent pas sur le grain fin de la vidéo.
- [ ] « Barre LED RGB 32 pixels » en mode « Gradateur + pixels », couleur blanche, intensité 100 %, master à 50 % : le moniteur DMX montre le gradateur à 128 et les couleurs à 255 (le master compte une fois).
- [ ] Réduire softlight dans le Dock : la barre garde les couleurs de la dernière image, et un fondu d'intensité continue. Le rouvrir : la barre suit de nouveau.
- [ ] Avec 6 à 8 surfaces qui bougent et quelques barres : le compteur d'images/s ne descend pas.

### Lyre pilotée par boutons (fichiers GDTF, palettes)

- [ ] Un show enregistré sur le PC avec la Hero Spot 90 (ajoutée par **Fichier GDTF…** depuis `gdtf-a-tester`) et des palettes s'ouvre sur le Mac sans le fichier GDTF : les pastilles de couleur, les boutons de gobos et les palettes sont là. Le Mac doit être à jour (patch au format 4, canevas au format 5).
- [ ] Ajouter le BeskydBeam (`spikes/gdtf-import/samples/blenderdmx`, s'il est copié) : les vignettes des gobos s'affichent dans la ligne Gobo 1, nettes, sans ralentir l'inspecteur au premier affichage.
- [ ] Sur la Hero Spot 90 : « Gobo 3 » met le canal 10 à 60 dans le moniteur DMX ; « Strobe » puis 10 Hz met le canal 7 vers 128 et le plan clignote ; « Fermé » éteint le faisceau sur le plan ; « Reset » demande confirmation puis tient le canal 16 à 252 pendant 12 s.
- [ ] Une palette de couleur faite sur une LED RGB rouge, appliquée à la Hero Spot 90 : sa roue va sur « Rouge » (canal 8 à 18).
- [ ] ⌘Z défait une palette enregistrée, renommée ou supprimée.
- [ ] Un projecteur sans gradateur dont le shutter est décrit : **Noir** (⌘B) le ferme, le rallumer le rouvre.

### Effets de mouvement à la vitesse de la lyre

- [ ] Hero Spot 90 relue par **Fichier GDTF…** : Position › « Vitesse des moteurs » dit « d'après le fichier GDTF », pan 540°, tilt 270°.
- [ ] Effet sinus sur le pan, cycle 1 temps, amplitude au maximum, à 120 BPM : la note orange dit « cycle passé à 16 temps » ; le faisceau du plan balaie lentement, et la lyre réelle suit sans décrocher. Décocher « Adapter à la lyre » : la note prévient, le plan montre un petit mouvement, la lyre réelle s'agite.
- [ ] Un saut de pan d'un bout à l'autre (curseur) : le faisceau du plan met environ 2,5 s à arriver, comme la lyre.
- [ ] Le canal 5 (Vitesse P/T) reste à 0 pendant l'effet dans le moniteur DMX, sauf si tu le règles ; l'effet arrêté, il y reste jusqu'à ce que le faisceau du plan soit revenu.
- [ ] Tempo suivi par une horloge MIDI qui hésite autour de la limite (ou tap répété) : l'effet ne change pas de cycle sans arrêt, ni sur le plan ni sur la lyre, et ne saute jamais.
- [ ] Taper une vitesse dans « Vitesse des moteurs », puis ⌘Z : la valeur d'avant revient.
- [ ] Un show enregistré sur le PC avec une vitesse tapée à la main la retrouve sur le Mac.

### Panneau Palettes et déplacement par groupe

- [ ] Panneau du bas, menu, **Palettes** : les tuiles apparaissent sans rien enregistrer (couleurs, filtres de la roue de la Hero Spot 90, gobos, rotations, prisme, shutter, positions, mouvements, programmes, intensités). Les images des gobos (BeskydBeam des échantillons) s'affichent, nettes, sur fond noir. Noter si le panneau saccade quand il est grand ouvert (les pastilles sont recalculées à chaque image).
- [ ] Rien de sélectionné : « Rouge » colore tout le monde (LED mélangées, roue de la Hero sur son rouge). Sélectionner une lyre : seule elle change. La tuile cliquée porte la coche orange.
- [ ] Lyres « Accrochées » (ou « Au sol » selon le montage), groupe des deux Hero : **Centre scène** doit croiser les faisceaux au milieu du plateau ; sinon cocher **Pan inversé** et noter. **Éventail large** s'ouvre dans l'ordre du groupe ; **Croisé** croise.
- [ ] **Cercle** : le mouvement démarre sans à-coup, tourne au tempo ; un second clic l'arrête en douceur, la tête revient à sa position. Changer la **Taille** et le **Cycle** pendant qu'il tourne. Sur la vraie lyre : elle ne décroche jamais (le cycle est adapté au moteur).
- [ ] « Nouvelle cue avec ces réglages » après un cercle : relancer la cue après « Revenir à la scène », le cercle revient. Ctrl+Z défait un clic de tuile.
- [ ] Inspecteur : **Valeurs manuelles** est replié ; ouvert, chaque canal est là, avec ses boutons nommés.
- [ ] Rien de sélectionné : l'en-tête dit « Tous les projecteurs » en rouge ; « Strobe rapide », « Plein feu » et « Public » posent la question « … sur tous les projecteurs ? » ; Échap annule, Entrée ne fait rien, « Oui, tous » joue. Pendant la question, les raccourcis (espace, chiffres) ne font rien.
- [ ] **Tout relâcher** : tout revient à la scène, un mouvement lancé s'arrête en douceur.
- [ ] Un cercle qui tourne : passer à « Huit », ÷2, ×2, changer la taille et la répartition : la lyre ne saute jamais. Ctrl+Z juste après « Stop mouvement » : le mouvement repart en douceur.
- [ ] Une lyre déjà tournée loin (pan à fond) : « Centre scène » la fait aller par le plus court chemin. « Tilt inversé » si « Public » vise le lointain.

## 7. Boîtier DMX USB

- [ ] Fermer tout autre logiciel DMX (QLC+, logiciels Enttec…). Boîtier branché, taper `ls /dev/cu.*` dans Terminal et noter le résultat (`cu.usbserial-…` pour ENTTEC et câbles FTDI, `cu.usbmodem…` pour les boîtiers série USB).
- [ ] Vue Interfaces > Boîtiers DMX USB : il doit être « prêt ». S'il dit autre chose alors qu'un `/dev/cu.…` existe, le noter avec le résultat de `ls`.
- [ ] Lui donner un univers (« + Destination »), démarrer le DMX : « envoi en cours · N img/s », environ 40 pour un ENTTEC Pro, environ 33 pour un câble Open DMX. 3 ou 4 img/s sur un Open DMX : macOS tient la coupure trop longtemps, à signaler.
- [ ] Débrancher puis rebrancher le boîtier : l'envoi doit reprendre seul en 1 à 2 s.
- [ ] Boîtier HID (Velleman, Nodle) : accepter « Surveillance de l'entrée » pour Terminal si macOS la demande.
- [ ] Si le Sunlite SIUDI-DMX OUT est du voyage : `cargo run --release -p sl-test -- usb-sonde --vid 0962 --pid 1000` doit lire ses descripteurs sans pilote. « aucune configuration active » est possible (macOS laisse ces boîtiers ainsi, softlight les configure en les ouvrant) ; le chenillard (`usb-chenillard`) doit alors quand même ouvrir le boîtier.

## 7 bis. Contrôleurs MIDI

- [ ] Vue Interfaces > Contrôleurs MIDI : brancher un contrôleur **pendant que softlight tourne**. Il doit apparaître en deux secondes environ. S'il n'apparaît qu'après une relance, le noter : c'est la liste des ports de macOS qui ne se met pas à jour, à corriger.
- [ ] Le débrancher pendant que ça joue, puis le rebrancher sur **un autre port USB** : il doit reprendre seul, LED et faders remis à jour.
- [ ] Chaque contrôleur : noter le **nom exact** de son entrée et de sa sortie (Réglages audio et MIDI > Studio MIDI) et le profil proposé. Attendu : le nanoKONTROL2 s'appelle « SLIDER/KNOB » en entrée et « CTRL » en sortie ; softlight doit quand même dire « entrée et retour ».
- [ ] Assigner un fader, un encodeur, un pad de scène et le Tap ; piloter ; lancer une scène à la souris : le fader motorisé, l'anneau et le pad doivent suivre.
- [ ] Toucher un fader motorisé pendant un changement de scène : il ne doit pas lutter contre la main.
- [ ] Fader motorisé **sans** détection du toucher (ou X-Touch Compact en mode standard) : lancer une scène qui le fait monter loin ; il doit arriver à la valeur de la scène sans s'arrêter en chemin ni changer la lumière pendant sa course. Le tirer dans l'autre sens pendant la course : la main doit gagner.
- [ ] X-Touch Mini ou Compact (mode standard), APC40 mkII : les LED des boutons doivent suivre (Bascule allumée, pad de scène en cours). Sinon, noter le canal global réglé dans X-Touch Editor, ou la couleur vue sur l'APC40 (chaque profil liste ce qui n'a pas été vérifié).
- [ ] Un pad en Flash sur un projecteur allumé par une cue : appuyer, relâcher : la valeur de la cue doit revenir. Tenir le flash et débrancher le contrôleur : le flash doit s'éteindre.
- [ ] Contrôleur ouvert en même temps dans MadMapper : sur Mac, les deux doivent le recevoir (sous Windows, un seul à la fois).
- [ ] softlight réduit dans le Dock : le contrôleur doit toujours agir sur la lumière.
- [ ] « Suivre l'horloge MIDI » avec une table de mixage : le BPM affiché doit être celui de la table, sans trembler ; couper l'horloge : le Tap reprend la main.
- [ ] Laisser tourner une heure sans contrôleur branché : mémoire et processeur de softlight stables dans le Moniteur d'activité (softlight relit la liste des ports toutes les 2 s).

## 7 ter. Joystick et manettes

- [ ] Sans rien lancer d'autre : `cargo run -p sl-gamepad --example list_pads` (pas de fenêtre), manette DualSense branchée en USB. Noter ce qu'il affiche : la manette doit apparaître sous « gilrs » ou sous « hidapi (Sony 054c) » (ou les deux), puis dans « 3 s avec le hub » comme `Connected`. Si macOS demande « Surveillance de l'entrée » pour Terminal, accepter et relancer.
- [ ] Même chose en Bluetooth (associer : Create + PS), puis avec une manette Xbox si disponible.
- [ ] softlight : vue Interfaces > Manettes : la DualSense apparaît en une seconde, « lue en direct (HID) » ou « lue par le système » ; bouger les sticks, enfoncer L2 et R2, appuyer sur chaque bouton : la vue en direct suit, les bons noms s'allument (croix = « ✕ A », flèches…). Noter un bouton qui allume le mauvais nom.
- [ ] Débrancher la manette en tenant Rond (flash) : la lumière revient, la barre d'état dit « Manette débranchée ». Rebrancher : elle reprend seule.
- [ ] Sélectionner les lyres, pousser le stick gauche : elles tournent, de plus en plus vite quand on pousse plus ; lâché, elles s'arrêtent. Haut = le faisceau monte. Le stick droit vise finement. Sur les vraies lyres : elles ne décrochent jamais.
- [ ] L2 / R2 : intensité ; Create tenu + R2 : zoom. Flèches : couleurs et gobos (noms de la Hero Spot 90 dans la barre d'état). L1 / R1 : groupes ; Create + R1 : une lyre à la fois. Croix : Go ; carré : noir ; triangle : tap ; Options : revenir à la scène.
- [ ] Piano d'un réglage de l'inspecteur, puis appuyer sur PS : la barre d'état dit l'assignation ; PS bascule ce réglage.
- [ ] softlight réduit dans le Dock : la manette agit toujours sur la lumière.
- [ ] Inspecteur, section Position : glisser dans le cadre du joystick (Relatif, Absolu, Maj, Centrer) ; un Cmd+Z défait un glisser entier.

## 8. Arrière-plan et fin

- [ ] Lancer une scène animée ou une timeline **sans** sortie vidéo affichée, puis réduire softlight dans le Dock ou mettre une autre app en plein écran : la lumière doit continuer de bouger. Noter si le compteur « en retard » augmente.
- [ ] Facultatif : relancer avec `MTL_DEBUG_LAYER=1 cargo run -p softlight --release`, ouvrir la démo et une sortie ; si le programme s'arrête, copier le message du Terminal.
- [ ] Fermer avec le bouton rouge : la lumière se coupe, lyres en place.
