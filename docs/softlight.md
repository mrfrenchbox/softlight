# softlight — mode d'emploi (étape 1)

Installé avec « Installer softlight » : le raccourci « softlight » du bureau ou du menu Démarrer (Windows), Spotlight ou `~/Applications` (Mac). Sans installer, sur Windows : un double-clic sur `softlight.exe`. Depuis le dossier du projet :

```
cargo run -p softlight --release
```

Au lancement, softlight rouvre le dernier show. **Rien ne part tant que tu ne le demandes pas** : la sortie DMX et la vidéo sont arrêtées. Les boutons « DMX » et « Vidéo » de la barre du haut les lancent et les arrêtent.

## L'écran

- **Barre du haut** : menu ☰ (annuler, refaire, nouveau, ouvrir, enregistrer, show de démo), Édition / Live, les vues (Canevas, Patch, Interfaces), le tempo, puis à droite **Vidéo**, **Laser** (seulement si le show a un laser), **DMX**, le master (il n'agit que sur les intensités) et le **Noir** d'urgence. Quand la fenêtre est trop étroite pour tout écrire, les boutons se raccourcissent (« Vidéo », « Laser », « DMX », sans le mot « Master » ni le nom du logiciel) : l'icône et la couleur disent toujours l'état, le texte complet reste au survol. Quand même les boutons raccourcis ne tiennent pas (la fenêtre d'un portable, surtout avec un laser), la barre passe sur deux lignes : en haut le menu, les vues et tout ce qui sort, le **Noir** toujours en haut à droite ; en dessous le tempo, « Auto » et la recherche. Elle revient sur une ligne dès que la fenêtre s'élargit.
- **À gauche**, un onglet par sorte de chose : Surfaces, Lyres, Fixes, Groupes, Sorties, Médias. Lyres réunit toutes les lyres (spot, beam, wash, hybride). Fixes réunit les projecteurs fixes : barres LED, PAR, gradateurs, blinders, strobes. Un nom trop long finit par « … » : la souris posée dessus le dit en entier, avec ce que la surface joue, l'écran de la sortie ou le contenu du groupe.
- **Au centre**, le canevas : le plateau vu de dessus (public en bas), les surfaces de projection, les cadres bleus des sorties vidéo, les projecteurs. On peut aussi poser des choses à côté du plateau (un pont de face, un écran latéral).
- **À droite**, l'inspecteur de ce qui est sélectionné.
- **En bas**, les banques de scènes et de cues avec leurs timelines (voir « Banques de scènes et de cues »), la liste de contrôle (les assignations MIDI), ou le moniteur DMX (ce qui part réellement, canal par canal).

## Lyres et Fixes

- L'onglet **Lyres** liste toutes les lyres, rangées par modèle. Sous « Ajouter des projecteurs », une rangée de pastilles filtre la liste : « Tout 48 » · « MegaPointe 16 » · « MAC Aura XB 24 »… Elle n'apparaît que s'il y a au moins deux pastilles. Le fabricant et le mode sont dans l'infobulle.
- Un même modèle patché dans deux modes a une pastille par mode, car ses réglages diffèrent. Si deux fabricants ont un modèle du même nom, le fabricant s'ajoute au nom.
- Une pastille ne change que l'affichage, jamais la sélection : tu peux filtrer pendant qu'un look tourne. La recherche par nom s'ajoute au filtre.
- Sous « Tout », chaque modèle a son titre avec **Sélectionner les N**, qui sélectionne exactement ce qui est listé. Ranger la liste ne change pas l'ordre des projecteurs dans le show, qui compte pour les groupes et les vagues d'effets.
- Un projecteur **hors patch** est sur le plan sans être dans le patch (tout le show de démo, ou un projecteur laissé sur le plan par une ancienne version ; la vue Patch les liste sous son tableau). Il est rangé d'après son profil type : « Spot (hors patch) », « Wash (hors patch) », ou « Barre (hors patch) » dans Fixes.
- **Nouveau groupe avec la sélection** prend le nom du modèle quand la sélection n'en contient qu'un (« MAC Aura XB 2 » si le groupe « MAC Aura XB » existe déjà). Sinon « Lyres N » ou « Fixes N ».
- L'onglet **Fixes** marche pareil (infobulle de l'onglet : barres LED, PAR, gradateurs, blinders, strobes).
- Sur le plan, dans l'onglet Lyres, les spots et les wash se déplacent ensemble. Une lyre a le dessin spot (petit corps) si son vrai type a un gobo, un prisme ou un iris ; sinon le dessin wash (corps plus large, avec un halo).
- **Clic droit sur un projecteur**, sur le plan ou dans la liste Lyres ou Fixes : le même menu aux deux endroits. « Sélectionner tout le groupe », « Sélectionner les MAC Aura XB (24) », « Localiser (faire clignoter) », « Revenir à la scène », « Nouvelle cue avec ces réglages », et en dernier, en rouge, **Supprimer (N)**. Le clic droit choisit le projecteur dès que le bouton descend, et le menu s'ouvre quand tu le relâches, même si la souris a un peu glissé ou si tu as gardé le bouton enfoncé. Si le projecteur faisait partie de la sélection, le menu agit sur toute la sélection ; sinon il le sélectionne seul. La palette (Ctrl+K) propose les mêmes « Sélectionner les… ».
- Dans le show de démo, les spots sont dans le groupe « Lyres face » et les wash dans « Lyres contre ».

## Supprimer des projecteurs

« Supprimer » retire les projecteurs **du plan et du patch** d'un seul coup, d'où que tu le fasses : supprimer sur le plan les enlève du patch, supprimer dans la vue Patch les enlève du plan. Seul **Dépatcher** (vue Patch) garde le projecteur, sans adresse.

1. Sélectionne-les (clic, Maj + clic, lasso, ou « Sélectionner les N »), sur le plan, dans les listes ou dans la vue Patch : c'est la même sélection partout.
2. Au choix : **Suppr** ou **⌫**, sur le plan ou dans la vue Patch ; clic droit sur l'un d'eux, sur le plan ou dans la liste, **Supprimer (N)** ; le bouton **Supprimer** en haut de l'inspecteur ou de la vue Patch ; « Supprimer les projecteurs sélectionnés » dans la palette (Ctrl+K).
3. softlight demande « Supprimer 3 projecteurs ? » : **Supprimer** (Entrée) ou **Annuler** (Échap). Tant que la question est là, rien d'autre ne réagit (ni raccourci, ni palette), et une touche Entrée ou Suppr gardée enfoncée ne supprime rien : il faut une nouvelle pression. Entrée sur la case ou sur « Annuler » (après Tab) ne supprime pas. La case **Ne plus demander** supprime ensuite sans question, sur cet ordinateur ; pour remettre la question, menu ☰, case « Demander avant de supprimer des projecteurs ». Si le show change pendant la question, rien n'est supprimé.
4. La barre d'état dit « 3 projecteurs supprimés (Ctrl+Z pour annuler) ».

- **Ctrl+Z** les remet en une seule fois, à leur place dans les listes, avec leur adresse dans le patch, leurs groupes, leurs valeurs dans chaque scène et chaque cue, leurs pistes de timeline et leurs assignations MIDI.
- Les autres projecteurs gardent tout ce qu'ils avaient : réglages, groupes, scènes, cues, timeline, MIDI, réglé à la main. Leur numéro interne change, rien d'autre.
- Un projecteur qu'une scène ou une cue fait jouer n'est simplement plus envoyé. Un groupe vidé reste, vide : supprime-le si tu n'en veux plus. Une assignation MIDI qui ne pilotait que des projecteurs supprimés s'en va avec eux.
- Refusé, avec une ligne dans la barre d'état : en **Live** (repasse en Édition, touche E), et pour un projecteur **verrouillé** (son cadenas ou celui de son groupe). Rien n'est alors supprimé, même parmi les autres de la sélection.

## Ajouter des projecteurs

1. Dans l'onglet Lyres ou Fixes : **Ajouter des projecteurs** (ou vue Patch → Ajouter).
2. Le type : tape la marque ou le modèle dans la recherche. La liste montre d'abord ceux de ton show, puis ta bibliothèque, les packs, et à la fin les projecteurs simples de softlight (gradateur, LED RGB, RGBW, lyre basique, barres LED de 8, 16 ou 32 pixels, laser : voir « Lasers »). Ou **Fichier…** : le fichier GDTF du fabricant (sur gdtf-share.com), une fiche d'Open Fixture Library (`.json`) ou de QLC+ (`.qxf`). Ton projecteur n'est nulle part : voir « L'éditeur de projecteurs ».
3. Mode, onglet du canevas, nombre, premier numéro, nom, puis l'adresse : **Patcher** (décoché, ils arrivent sans adresse), **Univers** et **Adresse de départ** (de 1 à 512), avec à côté les canaux pris (« 1 → 11, 11 canaux chacun ») ; « Première libre » trouve la place. Ils sont adressés à la suite et passent à l'univers suivant quand l'un est plein.
4. **Onglet du canevas** (« Lyres » ou « Fixes ») suit le type choisi : un type avec pan ou tilt va dans Lyres ; sans pan ni tilt (PAR LED, gradateur, blinder, strobe), dans Fixes. Un clic sur l'autre bouton le fixe. Depuis la vue Patch aussi.
5. **Groupe** : par défaut un nouveau groupe portant le nom des projecteurs. Si l'onglet a déjà un groupe de ce nom, ils le rejoignent. Tu peux aussi choisir un autre groupe de l'onglet, ou « Aucun groupe ». La ligne sous le formulaire dit où ils iront avant que tu cliques.
6. Sur le plan, ils se rangent en rangées sur 80 % de la largeur du plateau : les lyres aux quatre cinquièmes de la profondeur, les fixes aux trois cinquièmes, les rangées suivantes vers le public. Les barres ne se touchent pas (une tous les 1,25 m). Un nouveau lot se range à la suite des projecteurs déjà posés, dans le patch ou non. Un très gros lot peut dépasser le bord du plateau.

## L'éditeur de projecteurs

Pour un projecteur qui n'est dans aucune liste, ou dont la fiche a une erreur. Menu du panneau du bas, **Éditeur de projecteurs**. *Pas encore essayé avec un vrai projecteur.*

### Faire une fiche

1. **Nouveau projecteur**, ou **Ouvrir un fichier…** (GDTF, Open Fixture Library, QLC+), ou **Copier** un projecteur du show. Partir d'une copie va plus vite.
2. Marque, modèle, et le nom du mode (« 16 canaux »). Un projecteur a souvent plusieurs modes : le + en ajoute un.
3. Les canaux, dans l'ordre de la notice : leur fonction, leur valeur au repos, et un **octet fin** s'il y en a un (« Pan fin »). Les flèches les déplacent.
4. Un canal qui fait plusieurs choses (« 0-9 fermé, 10-199 strobe, 200-255 ouvert ») : clique sur son numéro, puis **Décrire des plages**. Une roue de gobos ou de couleurs : **Crans égaux**, puis le nom de chaque cran.
5. Une barre LED : **Pixels**, avec les canaux d'un seul pixel, et **Répéter**.
6. **Enregistrer** la met dans ta bibliothèque, proposée ensuite dans tous tes shows. **Mettre dans le show** corrige les projecteurs du show qui ont la même marque et le même modèle, sans perdre leurs réglages ; sinon le type s'ajoute au show.

Une ligne orange dit ce qui manque avant d'enregistrer. **Attention : une fiche pas enregistrée est perdue si tu fermes softlight.**

### Essayer les canaux

**Essayer les canaux** montre un curseur par canal, envoyé directement au vrai projecteur. Pousse-les un par un et compare avec la notice : c'est le seul moyen de savoir si une fiche est juste.

- Donne l'univers et l'adresse du projecteur. Tout part des valeurs de repos ; **Tout au repos** y revient.
- Le noir et le master à 0 éteignent aussi un essai. En Live, rien de l'essai ne sort.
- **Un laser** : coche « C'est un laser ». Il reste coupé tant que « Laser » n'est pas allumé en haut. Faisceau vers un mur.
- Les autres projecteurs gardent ce que joue le show.

### Ma bibliothèque et les packs

Un **pack** est un fichier `.zip` avec une ou plusieurs fiches, et une carte : qui l'a fait, sous quelle licence, et si c'est **essayé sur le vrai matériel**.

- **Importer…** : un pack reçu, ou une fiche seule. **Un dossier…** pour un pack qui n'est pas dans un `.zip`.
- **Préparer un pack** : coche les fiches, donne un nom, enregistre. À donner à un ami, ou à proposer à tout le monde avec le formulaire « Proposer un projecteur » sur GitHub.
- N'y mets pas le fichier d'un fabricant sans son accord.
- Retirer une fiche ne l'efface pas : son fichier reste à côté, sous un autre nom. Une fiche corrigée garde aussi sa toute première version.

Ta bibliothèque est le dossier `projecteurs`, à côté du programme (sur Mac, `~/Library/Application Support/softlight/projecteurs`). Le bouton dossier l'ouvre.

## La vue Patch

Un projecteur du patch par ligne, sous des titres de colonnes : **N°**, **Nom**, **Type**, **Mode**, **Univers**, **Adresse**, **Canaux**, puis Patcher / Dépatcher, **Canevas** (l'onglet où il est sur le plan) et, s'il y a un souci, une alerte. Sur un petit écran, le tableau se fait glisser de côté (Maj + molette, ou deux doigts).

**Une seule sélection** pour le plan, les listes et le patch : clique sur le numéro ou le nom d'un projecteur, et il est sélectionné partout. La colonne de droite montre alors sa **fiche**, où se changent son nom et son mode (« La fiche : nom, mode et adresse »).

**La carte**, au-dessus du tableau, montre les 512 canaux d'un univers : un bloc par projecteur avec son nom (son numéro quand le nom ne tient pas), et les canaux libres autour. Un clic sur son titre, « Univers 1 : 96 canaux pris sur 512 », la replie.

- Laisse la souris sur un canal : « Canal 33 : Spot 3 », ou « Canal 97 : libre (97 → 128, 32 canaux) » pour trouver de la place.
- Un clic sur un bloc sélectionne son projecteur partout, comme un clic sur sa ligne (Ctrl ou Maj pour en ajouter ou en retirer).
- **En rouge**, avec un triangle : plusieurs projecteurs sur les mêmes canaux (un show écrit ailleurs ; softlight refuse une telle adresse). Un clic les sélectionne tous : « Adresser à la suite », dans leur fiche, les met l'un après l'autre.
- Les autres couleurs : vert pour l'onglet Lyres, violet pour l'onglet Fixes, ambre pour la sélection, gris pour un projecteur sur aucun plan.
- Avec plusieurs univers, un bouton pour chacun (U1, U2…). La carte va d'elle-même à l'univers de ce que tu viens de sélectionner.
- La carte se regarde, elle ne change rien : une adresse se règle dans le tableau ou dans la fiche.

Le tableau :

- **Univers** et **Adresse** (de 1 à 512) se règlent séparément, en glissant ou en tapant le nombre. La nouvelle adresse s'applique quand tu lâches le nombre ou quitte le champ. **Canaux** dit ce que le projecteur prend à partir de là : « 17 → 64, 48 canaux ».
- Une adresse qui chevaucherait un autre projecteur, ou qui dépasserait le canal 512, n'est pas appliquée : la ligne le dit en orange (« Chevauche le n° 12 « Spot 3 » (univers 1, 33 → 71, 39 canaux) », « Dépasse l'univers : finirait au canal 515 (512 au plus) ») et le champ revient à l'adresse d'avant. Canaux est en orange tant que l'adresse ne tient pas, aussi pendant que tu glisses ; laisse la souris dessus pour lire pourquoi.
- Ctrl ou Maj + clic sur un numéro ou un nom : ajoute le projecteur à la sélection, ou l'en retire.
- La **cible**, dans la colonne Canevas : **Localiser**, le plan s'affiche et le projecteur y clignote. Marche aussi en Live.
- **Supprimer (N)** (ou la touche Suppr) : enlève la sélection **du patch et du plan**, avec la même question, les mêmes refus (Live, cadenas) et la même annulation (Ctrl+Z) que sur le plan. Voir « Supprimer des projecteurs ».
- **Dépatcher** : enlève seulement l'adresse. Le projecteur reste dans le patch et sur le plan, mais ne reçoit plus de DMX. **Patcher** lui redonne la première place libre, dans l'univers suivant si le premier est plein.
- **DIP** : les interrupteurs à lever sur l'appareil pour son adresse (« Adresse 33 : lever 1, 6 »). Un clic sur un interrupteur le note en panne : softlight propose alors l'adresse libre la plus proche qui s'en passe. Cette note est oubliée à la fermeture.
- Un projecteur **en gris** est dans le patch sans être sur le plan (un ancien show) : rien ne le pilote, il ne se sélectionne pas. Son bouton **Supprimer** l'enlève du patch.
- Sous le tableau, **Sur le plan, hors patch (N)** (replié) liste les projecteurs du plan qui ne sont pas dans le patch : ceux du show de démo, ou ceux qu'une ancienne version laissait sur le plan après « Retirer ». Ils se sélectionnent et se localisent comme les autres. Chacun a son bouton **Supprimer**, et « Supprimer les N » les enlève tous du plan, avec la même question.
- Le résumé « U1.017 » reste utilisé ailleurs (liste des projecteurs, ligne sous la fenêtre d'ajout) : univers 1, adresse 17.

En Live, le patch est verrouillé comme le plan : ni ajout, ni retrait, ni changement d'adresse, ni Patcher / Dépatcher, ni annuler / refaire ce qui change le patch. La fenêtre « Ajouter des projecteurs » est grisée. Repasse en Édition (touche E) pour changer le patch. Les destinations DMX de la vue Interfaces restent réglables. En Live, softlight n'ouvre pas non plus de fenêtre de fichier (ouvrir, enregistrer sous, GDTF, SVG) : voir « Enregistrer ».

## Le plan

- **Tout voir** cadre le plateau et tout ce qui est posé, même à côté. Il est la première icône de la barre du plan, dans le clic droit sur le plan vide, dans la palette (Ctrl+K) et dans l'aide (F1). Sa touche est **Origine** (fn + ← sur un MacBook) ; elle marche aussi pendant un dessin point par point.
- Un show s'ouvre ainsi cadré. La vue se recadre tant que la fenêtre prend sa taille, jusqu'à ton premier zoom ou déplacement.
- Le zoom : **100 % = le plateau remplit la vue**. La molette dézoome jusqu'à ce que tout le plan ne fasse plus qu'un quart de la vue, en largeur comme en hauteur. Elle zoome aussi près que « Zoomer sur la surface ». Pas de saut après « Tout voir ».
- La grille s'adapte au zoom, de 10 cm à 100 m et plus. Son pas est écrit dans la barre du plan, à côté du pourcentage (« 100 % · grille 1 m »), et dans la légende sous le plan : « Plateau 20 × 12 m · grille 1 m · public en bas · cadres bleus pointillés : zones diffusées par les sorties ». Quand des éléments dépassent du plateau, la légende ajoute « · 3 éléments hors plateau ».
- Une barre LED pixel par pixel est dessinée avec ses pixels, chacun de sa couleur. De plus loin, ils se touchent ; de très loin, la barre devient un trait d'une seule couleur, et chaque projecteur reste un point visible et cliquable. Autour d'un projecteur, la zone qui le prend fait toujours au moins 16 points de côté : une barre vue de loin, même fine comme un trait, se clique et se clique-droit facilement.
- **Tubes et barres comme dans la vraie déco** (onglet Fixes, en Édition) : sélectionne **un seul** projecteur fixe (barre LED, tube, PAR). Quatre petits carrés apparaissent à ses coins et un rond au-dessus de lui.
  - Glisser le tube le **déplace**, comme avant.
  - Glisser un **coin** l'**étire** : longueur et épaisseur, le coin opposé reste en place. Pendant le geste, sa taille s'affiche (« 2.00 × 0.22 m »). Un PAR peut ainsi devenir petit et carré.
  - Glisser le **rond** le **fait tourner**, de 15° en 15° ; avec **Alt**, librement. L'angle s'affiche pendant le geste.
  - Un petit **« 1 »** orange montre le bout où est le pixel 1. Par défaut, c'est le bout gauche du tube avant de le tourner.
  - Dans l'inspecteur, la section **Sur le plan** donne l'**angle** (en degrés, dans le sens des aiguilles d'une montre) et la **longueur** en chiffres, et la case **Inverser le sens des pixels** (le pixel 1 passe à l'autre bout).
  - Le pixel mapping suit : chaque pixel prend l'image là où il est vraiment, tube tourné ou retourné. Ce que montre le plan est toujours ce qui part en DMX.
  - Plusieurs projecteurs sélectionnés se déplacent ensemble, sans poignées. En **Live**, avec un cadenas, ou depuis un autre onglet que Fixes, ni poignées ni réglages : le plan ne bouge pas pendant le show. Chaque geste s'annule avec Ctrl+Z (« Tourner le projecteur », « Étirer le projecteur », « Inverser le sens des pixels »).
  - Un show enregistré avant s'ouvre avec ses barres comme avant : horizontales, 1,10 m, pixel 1 à gauche. Un angle ou une taille impossibles dans un fichier abîmé sont remis d'aplomb à l'ouverture, avec un message.
- Laisse le pointeur immobile une demi-seconde sur un projecteur : une petite étiquette dit son nom, son groupe, son adresse et sa sortie. Elle se pose à côté du pointeur, jamais dessous, disparaît dès qu'un bouton est enfoncé ou qu'un menu est ouvert, et ne prend jamais le clic : tu peux toujours cliquer ou faire un clic droit sur le projecteur.
- **Clic droit** sur le plan : sur un projecteur (voir « Lyres et Fixes »), sur une surface (ajustements, zoom, actions de la surface), sur le cadre d'une sortie (dupliquer, changer de type, supprimer), sur le vide (ajouter une surface, Tout voir, taille du plateau, tout sélectionner). Ce qui est sous le pointeur quand le bouton descend décide du menu ; il s'ouvre au relâcher. La molette enfoncée et Espace + glisser déplacent toujours la vue.
- **Retoucher une forme** (onglet Surfaces, en Édition, surface sélectionnée et sans cadenas) :
  - **Double-clic sur un bord** : un point s'ajoute à cet endroit. Un petit rond montre d'avance où il va se poser. **Clic droit sur un point** : il s'enlève, tant qu'il en reste assez pour faire une forme. Pareil pour les bords et les points d'une découpe. Chaque geste s'annule avec Ctrl+Z.
  - Un quad qui a un point de plus ou de moins devient une forme libre. S'il était en perspective, son image ne suit plus cette perspective : la barre d'état le dit, et Ctrl+Z la rend.
  - **Tourner** : un rond au-dessus de la surface sélectionnée, relié à elle par un trait. Fais-le glisser : elle tourne autour de son milieu, de 15° en 15° ; avec Alt, librement. L'angle est écrit à côté. L'image, les découpes et la grille fine tournent avec la forme (un masque tourne donc avec ses trous). Le rond tourne avec la surface ; s'il devait sortir de l'écran ou passer sous la barre d'outils, il se rapproche du milieu. Dans l'inspecteur, « Ajuster » → **Tourner la surface** : l'angle exact, un quart de tour ou 15° d'un clic, et « Droit » pour revenir à 0°. « Rotation », plus haut dans « Calage », ne tourne que l'image à l'intérieur.
  - Sur une surface tournée, « Au format du média » garde son angle ; « Remplir » une sortie et « Remettre droite » la ramènent à 0°.
  - **Loupe** : pendant qu'un point bouge, un carré à côté montre l'endroit agrandi 5 fois. Avec les flèches du clavier, elle reste 1,5 seconde après le dernier appui.
  - **Au mur** : avec **Curseur sur les sorties** (touche C), la vraie projection montre le contour de la surface sélectionnée et une grande croix sur le point que tu places, même quand l'aimant ou le mode fin l'écarte de la souris. Le reste du temps, la croix suit la souris. Jamais en Live.
- **Sur Windows** : la molette zoome (souris comme pavé tactile) ; Espace + glisser ou la molette enfoncée déplacent la vue.
- **Sur Mac** : deux doigts sur le trackpad déplacent le plan, pincer zoome. Une molette de souris zoome, Espace + glisser déplace. Une Magic Mouse, et certains pilotes de souris à défilement doux, déplacent le plan au lieu de zoomer. Ctrl (ou ⌘) + molette zoome toujours.

### La taille du plateau

1. Clique dans le plan vide : l'inspecteur montre **Plateau**. Le clic droit sur le plan vide propose aussi « Taille du plateau… ».
2. « Largeur » et « Profondeur », en mètres, de 1 à 1000 m. Un nouveau show démarre à 20 × 12 m.
3. **Point fixe** : ce qui reste en place, choisi sur une grille 3 × 3. « Axe + nez de scène » est choisi d'avance.
4. Le nouveau contour s'affiche en pointillés. **Appliquer** change la taille ; **Annuler** oublie les valeurs tapées. Les champs sont grisés en Live.

Tout ce qui est posé suit le point fixe, même verrouillé : projecteurs, surfaces, cadres des sorties, tracé en cours au stylo. C'est la seule exception au cadenas : les sorties montrent ainsi exactement la même image. Les coordonnées en mètres de l'inspecteur changent toutes. La vue suit : le point fixe reste au même endroit de l'écran.

Ctrl+Z remet l'ancienne taille et tout ce qui avait bougé (voir « Annuler et refaire »). Réduire le plateau ne coupe rien : ce qui dépasse reste où il est, compté dans la légende et compris dans « Tout voir ».

### Les nouveaux éléments

- Une nouvelle surface, une nouvelle sortie ou un SVG importé arrive au milieu de ce que tu regardes.
- **Import SVG** : c'est la **page** du fichier qui est posée sur le plan, pas seulement le dessin. Des fichiers dessinés sur la même page arrivent donc à la même échelle et bien placés entre eux (importe-les sans déplacer la vue). Une page qui a les proportions du plateau **est** le plateau : chaque forme arrive à sa vraie place ; c'est le cas de ce que softlight exporte. Toute autre page est ramenée à 8 m de large au plus, et à 80 % du plateau au plus, au milieu de la vue.
- Un trou dans un tracé (un cadre, la lettre O, un mur et sa porte) devient une **découpe** de la surface, pas une surface de plus. Un import crée au plus 64 surfaces de 64 découpes, et chaque contour est simplifié à 2000 points au plus ; la barre d'état dit ce qui a été ignoré ou simplifié. L'export SVG prend le plateau comme page : ce qui dépasse du plateau sort de la page. La réussite ou l'échec d'un import, d'un export, ou d'un changement de taille du plateau refusé, s'affiche dans la barre d'état.

## L'inspecteur des projecteurs

### Épinglés en haut, le reste replié

- En haut, **Épinglés** : les réglages que tu touches le plus. Au départ, l'intensité.
- Clic droit sur un réglage (son nom ou son curseur), **Épingler en haut** : il passe dans les épinglés, dans l'ordre où tu les épingles. Clic droit sur le titre d'une section (Fiche, Dimmer, Position, Couleur, Gobo, Faisceau, Laser), **Épingler en haut** : la section entière reste ouverte en haut, par exemple les pastilles de couleur ou le joystick. **Ne plus épingler** au même endroit.
- Ce sont des réglages de cet ordinateur, gardés d'un lancement à l'autre et pour tous les shows ; un épinglé que la sélection n'a pas ne s'affiche pas. Les autres canaux d'un fichier GDTF (shows automatiques, programmes…) ne s'épinglent pas : ils changent d'un modèle à l'autre.
- Les autres sections sont repliées au départ. Un clic sur leur titre les ouvre ou les replie ; softlight s'en souvient jusqu'à ce que tu le fermes.
- Le clic droit d'un réglage propose aussi **Assigner au MIDI** (ou à la manette) et **Effet au tempo** (**Arrêter l'effet au tempo** quand il tourne). Il s'ouvre au relâché du bouton, même si la souris a un peu bougé.
- Devant le nom d'un réglage, un piano dit qu'un contrôle le pilote (son survol dit lequel, et la touche de la manette) ; un métronome, qu'un effet au tempo le fait bouger. Sous un effet en cours, **Arrêter l'effet** l'arrête d'un clic.

### La fiche : nom, mode et adresse

**Fiche**, la première section, dit ce qu'est un projecteur et où il est en DMX. Tout s'y change sur place, sans rien supprimer, et s'annule avec Ctrl+Z. Elle est repliée au départ comme les autres, sauf dans la vue Patch, où elle est ouverte.

- **Nom** : il change à chaque lettre, sur le plan, dans les listes et dans le patch. 64 caractères au plus. Un champ vidé remet le nom d'avant.
- **Mode** : les modes du projecteur, avec leur nombre de canaux. En changer **garde le projecteur** à sa place sur le plan, dans ses groupes, ses scènes, ses cues, ses timelines et ses assignations MIDI. Un réglage reste quand son canal fait la même chose dans les deux modes ; un « autre canal » est retrouvé par son nom. Ce que le nouveau mode n'a pas est oublié, et Ctrl+Z le rend.
- **Adresse** : l'univers et l'adresse de départ, comme dans la vue Patch. **Canaux** dit ce qu'il prend et les petits interrupteurs (DIP) à lever sur l'appareil : « 52 → 99 · leviers 3, 5, 6 ». Sans adresse, **Patcher** lui donne la première place libre.
- **Quand ça ne tient pas** (le mode prend plus de canaux, ou la place est prise), rien ne change : la fiche dit ce qui gêne (« Étendu » prend 21 canaux et chevauche « Spot 4 ») et propose la première place libre. **Le mettre en 1.052** fait les deux d'un coup, **Ne rien changer** laisse tout comme avant.
- **Localiser** : fait clignoter la sélection sur le plan. Marche aussi en Live, où le reste de la fiche se lit mais ne se change pas.

Avec plusieurs projecteurs :

- Chaque type est sur sa ligne avec leur nombre (« 3 × Générique · LED RGBW ») et son mode : en choisir un le donne à tous ceux de ce type.
- **Départ**, puis **Adresser à la suite à partir de 1.001** : l'un après l'autre, dans l'ordre de leurs numéros, et dans l'univers suivant quand un est plein. Leurs anciennes places comptent comme libres.

### Ses réglages

Avec un seul projecteur :

- Un projecteur du patch : l'en-tête donne son vrai type, « fabricant · modèle · mode · N canaux », par exemple « Générique · Lyre basique · Standard · 11 canaux ». Hors patch : « Profil type Spot hybride · hors patch ».
- Les réglages sont ceux que son mode a vraiment : Intensité, Shutter, Pan, Tilt, Vitesse P/T, Roue couleur, CTO, Gobo 1 et sa rotation, Gobo 2, Prisme et sa rotation, Iris, Frost, Zoom, Focus, et jusqu'à huit autres canaux du fichier GDTF (shows automatiques, programmes, couteaux…), rangés dans la famille « Autres » sous leur nom. Une « Lyre basique » ne montre ni CTO, ni Gobo 2, ni prisme, ni iris, ni frost.
- Quand son fichier GDTF décrit ses canaux, chaque ligne montre des boutons nommés plutôt qu'un pourcentage : voir « Piloter une lyre avec des boutons ».
- Hors patch, le curseur **Strobe** fait clignoter le plan, sans DMX. Pour un projecteur du patch, il devient la ligne **Shutter**, qui part en DMX.

Avec des projecteurs de modèles différents :

- L'en-tête montre une pastille par modèle : « MegaPointe × 16 · MAC Aura XB × 24 ». Un clic sur une pastille ne garde que ce modèle dans la sélection ; Maj + clic le retire.
- L'inspecteur montre tout ce qu'a la sélection. Un compte discret après la valeur, par exemple « 16/40 », dit que la ligne ne touche que ces projecteurs. C'est vrai pour sa valeur, son effet au tempo, les presets de position et son assignation MIDI.
- La valeur affichée est celle du premier projecteur de la sélection qui a ce réglage.
- Un même pourcentage de zoom n'ouvre pas pareil sur deux modèles : softlight ne lit pas encore les degrés.

Pour tous :

- Les familles (Dimmer, Position, Couleur, Gobo, Faisceau) sont repliées au départ, sauf celles que tu épingles. Elles gardent l'intensité (quand elle n'est pas épinglée), le shutter, les couleurs, les presets de position et la ligne Palettes.
- **Valeurs manuelles**, replié au départ : tous les autres canaux qui ne sont pas épinglés, valeur par valeur, rangés par famille (Position, Couleur, Gobo, Faisceau, Focus, Autres), avec leurs boutons nommés, et leur MIDI et leur effet au tempo par le clic droit. C'est pour tester un canal ; pour jouer, le panneau **Palettes** en bas.
- La ligne **Couleur** nomme le vrai système : RGB, RGBW, RGBA, RGBWA, CMY, CMY + roue, Roue de couleurs, Blanc, Pas de couleur. Les pastilles de couleur partent en DMX vers le rouge, le vert, le bleu, le blanc, l'ambre et les drapeaux CMY. Le blanc que les trois couleurs partagent va à la LED blanche ; avec un ambre, le blanc reste sinon sur le rouge, le vert et le bleu, et l'ambre prend la part chaude de la couleur (un orange l'allume seul, un jaune avec la moitié du vert). Sur une lyre CMY, la couleur règle les drapeaux (le blanc les ouvre tous) et sa luminosité passe par le gradateur, avec l'intensité ; une lyre « CMY + roue » laisse sa roue ouverte. Un drapeau réglé à la main dans « Valeurs manuelles » passe devant la couleur. Une note le dit quand un projecteur ne peut pas suivre les pastilles (roue seule, pas de couleur) et quand un ambre reste à sa valeur de repos (sans rouge, vert et bleu à côté).
- **Autres canaux**, replié au départ, liste par leur nom GDTF les canaux que softlight ne sait pas encore régler (un ambre sans rouge, vert et bleu, un rouge sans vert ni bleu, un neuvième canal « autre » et les suivants…).
- Un réglage jamais touché part de la valeur de repos du projecteur : le zoom d'une « Lyre basique » affiche 50 %, sa vitesse P/T 0 %. L'intensité repose toujours à 0. Un réglage que plus aucune scène ni cue ne pilote revient à sa valeur de repos.
- Sur le plan, un projecteur du patch clignote à la vraie vitesse de son strobe quand son fichier la donne, s'éteint quand son shutter est fermé, et ne montre ni prisme, ni frost, ni iris, ni gobo qu'il n'a pas. Les valeurs réglées avant restent dans le fichier. Un iris que rien ne règle est dessiné ouvert.
- Dans une timeline, **Animer un réglage** propose les vrais réglages de chaque projecteur, pour les 8 premiers de la sélection seulement : le menu le dit. Une nouvelle cue ne garde aucun réglage qu'un projecteur ne peut pas utiliser.

## Piloter une lyre avec des boutons

Avec le fichier GDTF de la lyre (celui du fabricant, ou celui de la Varytec Hero Spot 90 écrit d'après sa notice, dans le dossier `gdtf-a-tester` du projet), l'inspecteur ne te demande plus de pousser un curseur sans savoir ce que fait chaque pour cent. Chaque ligne dit ce que fait le canal en ce moment (« Gobo 3 », « Strobe 10 Hz », « Rotation horaire ») et la valeur DMX envoyée (« DMX 60 »), à comparer avec la notice. Ce que la ligne montre est exactement ce qui part en DMX.

- **Roue de couleurs** : une pastille par filtre, de la vraie couleur, avec son nom au survol ; les demi-couleurs (« Rouge + orange ») sont des pastilles coupées en deux. Un clic met la roue sur ce filtre.
- **Roues de gobos** : une vignette par gobo, avec l'image du fichier GDTF quand il en a une ; sinon un bouton à son nom (« Ouvert », « Gobo 3 »). Un clic choisit le gobo.
- **Plusieurs fonctions sur un canal** (gobo fixe puis défilement de la roue, prisme puis prisme tournant…) : un menu sur la ligne choisit la fonction, puis les boutons ou le curseur règlent dans cette fonction seulement. Tu ne tombes plus par erreur dans la fonction voisine.
- **Rotation du gobo et du prisme** : « ⟲ Gauche », « Arrêt », « Droite ⟳ », puis un curseur de vitesse (de lent à rapide, quel que soit le sens de la notice).
- **Shutter** : « Fermé », « Ouvert », « Strobe ». En strobe, un curseur en flashs par seconde (de 0 à 20 Hz sur la Hero Spot 90). Les autres modes du projecteur (pulse, aléatoire…) sont dans un petit menu. Sans rien toucher, softlight tient le shutter ouvert quand le fichier dit où il l'est. Un projecteur dont la seule lumière réglable est son shutter (pas de gradateur ni de couleur) est fermé par le **Noir** et par le master à 0 quand le fichier dit où il est fermé ; sinon softlight ne le force jamais ouvert.
- **Pan, tilt, zoom** : le curseur est dans l'unité du fichier (degrés), quand il la donne.
- **Intensité, focus** : comme avant.
- **Autres** : les canaux sans attribut connu (shows automatiques, programmes pan/tilt, couteaux…), jusqu'à huit par type, avec leurs plages nommées (« Show auto 3 », « Programme PT 5 »). Ils se mémorisent dans les scènes comme les autres. Sur une sélection de plusieurs modèles, chaque canal différent a sa propre ligne (le programme d'un modèle et les couteaux d'un autre ne partagent jamais un curseur). Si un projecteur change de type ou de mode, les valeurs de ses autres canaux sont oubliées partout (scènes, cues, timelines, MIDI) : elles commanderaient un autre canal.
- **Contrôle** (section repliée) : « Reset », « Lampe allumée »… Un clic demande confirmation (« Envoyer « Reset » à 3 projecteurs ? »), puis la commande est tenue 12 secondes et relâchée (la Hero Spot 90 veut environ 10 secondes pour un reset). Un bouton « Arrêter » la relâche tout de suite. Jamais enregistré dans une scène, une cue ou une timeline ; marche aussi en Live. Tout canal de commande (reset général, contrôle de la lampe, calibration…) passe par là, jamais par une ligne ni un effet au tempo, et une commande ne touche que son propre canal. Une commande en cours est relâchée si le projecteur quitte le patch ou change de type.
- **Sélection de plusieurs modèles** : un clic sur « Gobo 3 » donne à chaque projecteur son propre « Gobo 3 » ; « Strobe 10 Hz » donne à chacun ses 10 Hz, ramenés à ce qu'il sait faire. Un projecteur qui n'a pas ce bouton n'est pas touché. Un curseur fait aussi bouger la fonction d'un autre modèle qui fait la même chose sous un autre nom (« Tilt » et « Tilt 1 »), au même angle. Le compte « 16/40 » dit combien de projecteurs suivent vraiment la ligne.
- Un type ajouté avant cette version, ou sans description dans son fichier, garde ses curseurs en pour cent. Pour avoir les boutons, ajoute le type à nouveau avec **Fichier…**.

### Les palettes

En haut des sections Couleur, Gobo, Position et Faisceau, une ligne **Palettes** :

- **+** enregistre les valeurs de la sélection pour cette famille : la couleur (pastille ou filtre de roue), les gobos et leur rotation, le pan et le tilt, ou prisme, iris, frost, zoom et focus. La palette prend un nom (« Couleur 1 »), que tu peux taper tout de suite.
- Un clic sur une palette l'applique aux projecteurs sélectionnés qui ont ces réglages. Un projecteur du même modèle reprend exactement la valeur ; un autre modèle, ou un autre mode du même modèle, prend sa propre plage du même nom (« Gobo 3 », « Rouge »), sinon la même valeur physique (le même angle de tilt, la même température de couleur), sinon, pour un canal sans plage nommée (focus, iris…), la même valeur ; une lyre qui n'a qu'une roue de couleurs prend le filtre le plus proche de la couleur de la palette. Une palette de couleur ne coupe pas le pixel mapping.
- Clic droit sur une palette : **Mettre à jour avec la sélection**, **Renommer…**, **Avancer**, **Reculer**, **Supprimer**.
- Les palettes sont enregistrées avec le show, et Ctrl+Z défait leur création, leur changement ou leur suppression.
- Une scène qui a utilisé une palette garde ses valeurs : changer la palette ensuite ne change pas la scène.

### Effets de mouvement à la vitesse de la lyre

Une lyre ne tourne pas plus vite que son moteur. Un effet au tempo sur le pan ou le tilt trop rapide pour elle la faisait décrocher, alors que le plan suivait sans broncher. Maintenant :

- **Le plan montre la vraie lyre** : le faisceau suit la valeur envoyée à la vitesse maximale du moteur. Un saut d'un bout à l'autre prend sur le plan le temps qu'il prend sur scène, et un effet trop rapide y paraît plus petit, comme en vrai. Le DMX, lui, envoie la valeur demandée tout de suite : c'est le moteur de la lyre qui fait le chemin.
- **Le cycle en temps** : sous un effet de pan ou de tilt, « Cycle » propose 1/4, 1/2, 1, 2, 4, 8, 16 et 32 temps, avec **÷2** (deux fois plus rapide) et **×2** (deux fois plus lent). L'amplitude affiche aussi les **degrés** parcourus d'un bout à l'autre (par exemple « 270° » pour la moitié du pan d'une Hero Spot 90).
- **Adapter à la lyre** (coché par défaut) : quand le cycle choisi demande au moteur d'aller plus vite qu'il ne peut, softlight l'allonge au nombre de temps suivant (2, 4, 8, 16…), pour rester sur le tempo. Une note orange le dit : « Trop rapide pour cette lyre : cycle passé à 8 temps ». Ton choix reste enregistré : si tu réduis l'amplitude ou ralentis le tempo, l'effet revient de lui-même à ton cycle. Ce qui part en DMX est l'effet adapté.
- **Jamais de saut** : quand le cycle change (tempo, amplitude, vitesses du moteur, case cochée ou décochée, une cue avec un autre effet), la lyre continue depuis là où elle est dans son mouvement : seule sa vitesse change. Le cycle s'allonge tout de suite quand il le faut, mais ne raccourcit que quand la marge est nette (le besoin sous 90 % du cycle plus court) : un tempo qui hésite autour d'une limite (horloge MIDI, tap) ne fait pas changer l'effet sans arrêt. Après un tel changement, les cycles ne commencent plus forcément sur le premier temps de la mesure ; arrête et relance l'effet pour les recaler.
- Décoche **Adapter à la lyre** pour envoyer l'effet tel quel ; la note prévient alors « Trop rapide pour cette lyre : elle ne suivra pas (adaptation coupée) ».
- **Plusieurs lyres** : chacune s'adapte à son propre moteur ; la vague et la demi-vague gardent leur décalage. La note dit combien sont ralenties (« Trop rapide pour 3 des 8 lyres : cycle passé à 8 à 16 temps selon la lyre »). Le pan et le tilt d'une même lyre, réglés sur le même cycle, gardent le même cycle adapté : un cercle reste un cercle.
- **Vitesse P/T** : pendant un effet de pan ou de tilt, ce canal est tenu à sa vitesse la plus rapide (0 sur presque toutes les lyres, la Hero Spot 90 comprise ; voir « Vitesse des moteurs » pour une lyre rapide à 100 %), pour que la lyre suive l'effet. Quand l'effet s'arrête, il reste rapide le temps que la tête arrive à sa nouvelle place (d'après le moteur simulé du plan), puis revient à sa valeur de repos : la tête ne ralentit jamais en chemin. Si une scène, une cue ou ta main le règle, ta valeur est gardée.
- Quand est-ce trop rapide ? Une sinusoïde demande au moteur 3,14 fois l'amplitude par cycle. Un créneau ou une rampe saute de toute l'amplitude : le saut doit tenir dans un quart du cycle. L'aléatoire change de position à chaque cycle : le moteur doit arriver en un demi-cycle.

**Vitesse des moteurs** (en bas de la section Position, replié au départ) : pour chaque modèle de la sélection, la course et la vitesse maximale du pan et du tilt, en degrés et en degrés par seconde, avec le temps d'une course complète à comparer à la notice. Tu peux les taper ; elles sont enregistrées avec le show, pour tous les projecteurs de ce modèle, et Ctrl+Z les défait. Une ligne **Vitesse P/T** dit quel bout de ce canal est le plus rapide : **Rapide à 0** (presque toutes les lyres) ou **Rapide à 100 %** ; c'est là que les effets le tiennent. Une ligne dit d'où les valeurs viennent :

- **d'après le fichier GDTF** : la course vient des valeurs physiques du pan et du tilt du fichier (celles de la fonction qui couvre la plus grande part du canal, étendues au canal entier) ; la vitesse aussi quand le fichier la donne (temps de course « RealFade » de la même fonction, ou canal de vitesse en degrés par seconde). Sinon, la vitesse prudente ci-dessous. softlight retient ce que dit le fichier quand tu ajoutes des projecteurs de ce type, pas quand tu ne fais que l'ouvrir dans la fenêtre d'ajout.
- **course d'après le fichier, vitesse prudente par défaut** : un type lu avant cette version garde la course de son fichier. Pour que softlight relise ce que le fichier dit des vitesses, ajoute le type à nouveau avec **Fichier…**.
- **valeurs prudentes par défaut** : pan 540° en 2,5 s (216 °/s), tilt 270° en 1,5 s (180 °/s). C'est plus lent que la plupart des lyres : un effet qui tient dans ces vitesses ne fait décrocher aucune lyre. Si ta lyre est plus rapide (la notice donne souvent le temps d'un pan complet), tape sa vitesse pour retrouver des effets plus vifs.
- **réglé à la main** : **Revenir aux valeurs d'origine** reprend celles du fichier, ou les valeurs prudentes. Relire le fichier GDTF ne change pas ce que tu as tapé.

**Les shows d'avant** : leurs effets gardent leur cycle, sauf quand il est trop rapide pour la lyre : « Adapter à la lyre » est coché aussi pour eux, donc un effet qui faisait décrocher la lyre est maintenant ralenti (sur le plan comme en DMX). Décoche-le sur l'effet pour retrouver l'ancien comportement.

### Le joystick

En haut de la section **Position** de l'inspecteur, un cadre sert de joystick pour les lyres sélectionnées : de gauche à droite le pan, de haut en bas le tilt (le haut du cadre est le tilt à 0, comme la position « Ciel »).

- Chaque lyre est un point orange (là où est son moteur en ce moment, comme sur le plan) avec un petit cercle (là où elle va). Le grand cercle blanc est le milieu des lyres.
- **Relatif** (par défaut) : glisser n'importe où dans le cadre déplace toutes les lyres du même angle, à partir de là où chacune est : leur écart est gardé. Quand une lyre arrive au bout de sa course, toutes s'arrêtent dans ce sens, pour que l'écart ne change jamais tout seul.
- **Absolu** : toutes les lyres vont sous le pointeur.
- **Maj** en glissant : 10 fois plus fin (toujours relatif).
- **Centrer** : pan et tilt au milieu de leur course. Les effets au tempo en cours continuent autour.
- Le cadre est en degrés, d'après la course de chaque modèle (section « Vitesse des moteurs » : fichier GDTF, patch ou valeurs prudentes) ; deux modèles différents tournent donc du même angle. Sous le cadre : « Pan ±270° · tilt ±135° ».
- Ce que tu règles ainsi compte comme réglé à la main (il passe devant les cues), et un glisser se défait en une seule fois avec Ctrl+Z. Le plan suit les moteurs simulés : une lyre lente arrive en retard, comme sur scène.

## Le panneau Palettes : jouer en cliquant des tuiles

Dans le panneau du bas, menu en haut à gauche, choisis **Palettes**. Tout ce que savent faire les projecteurs du show y est, prêt à jouer, **sans rien enregistrer avant** : softlight lit le fichier de chaque projecteur. Tu cliques une tuile, comme tu lancerais une scène ; tu ne cherches jamais un pourcentage. Le panneau marche en Édition comme en Live.

**Sur qui joue un clic** : sur les projecteurs sélectionnés (sur le plan, dans les listes, ou un groupe entier par double-clic) ; avec **rien de sélectionné, sur tous les projecteurs** qui savent le faire : la ligne du haut le dit alors en rouge, « Tous les projecteurs (N) ». Dans ce cas, **Public**, une intensité au-dessus de 50 % et les **strobes** demandent d'abord « … sur tous les projecteurs ? » : un clic sur **Oui, tous** les joue, **Annuler** ou Échap les laisse (Entrée ne répond pas, pour qu'une touche tenue ne déclenche jamais un strobe sur toute la salle). Chaque projecteur le fait à sa façon, et un projecteur qui ne sait pas le faire n'est pas touché (sa tuile est grisée quand aucun ne sait).

**Les familles** (les boutons en haut ne montrent qu'une famille, **Tout** les montre toutes) :

- **Couleur** : douze couleurs (rouge, orange, ambre, jaune, vert, cyan, bleu, lavande, magenta, rose, blanc chaud, blanc), puis une ligne par roue de couleurs, un filtre par tuile, de sa vraie couleur (« Couleurs · Hero Spot 90 »). Une barre LED ou un wash RGB ou RGBW mélange la couleur (le blanc commun part dans la LED blanche) ; une lyre qui n'a qu'une roue prend **le filtre le plus proche**. Un filtre de roue cliqué donne aux projecteurs LED sa couleur ; le trou « Ouvert » est du blanc sur le plan. Un projecteur qui n'a qu'une LED blanche prend la luminosité de la couleur (un jaune donne un blanc assez fort, un bleu un blanc faible), jamais le noir.
- **Une plage du même nom sur un autre modèle** : un gobo ou un programme d'un modèle donne aux autres modèles leur plage du même nom, seulement quand ce nom n'existe qu'une fois dans leur fonction.
- **Gobo** : chaque gobo de chaque roue, avec son image quand le fichier GDTF en a une ; puis la rotation des gobos : arrêtée, gauche ou droite, lente ou rapide.
- **Faisceau** : sans prisme, prisme, prisme tournant ; frost ou pas ; zoom serré, moyen, large (d'après les angles du fichier ; sans angles, le bas du canal est pris pour serré) ; shutter ouvert, strobe lent (3 flashs par seconde), strobe rapide (10), ramenés à ce que sait faire chaque projecteur.
- **Position** : les positions du groupe (voir plus bas).
- **Mouvements** : les mouvements du groupe (voir plus bas), puis les **programmes internes** de chaque modèle (« Show auto 1 », « Programme PT 3 »… de la Hero Spot 90 ; « Aucun » les arrête). Seuls les canaux dont le nom GDTF dit programme, effet, macro, show ou son en sont ; un « AutoFocus » n'en est pas. Jamais de tuile pour une plage nommée reset, lampe, off, blackout, calibration, init ou home.
- **Intensité** : éteint, 25 %, 50 %, 75 %, plein feu.

**Tes palettes** (celles enregistrées avec **+** dans l'inspecteur) viennent ensuite dans leur famille, sur la ligne « Mes palettes ».

**La pastille** : une tuile cochée (cadre orange et petite coche) est déjà en place sur la sélection, ou sur tous quand rien n'est sélectionné.

**Comme à la main** : ce qu'une tuile règle passe devant les cues, comme un geste dans l'inspecteur, jusqu'à la prochaine scène lancée, **Revenir à la scène** (avec rien de sélectionné : tous les projecteurs) ou **Tout relâcher**, en haut du panneau : tous les projecteurs reviennent à la scène et les cues repassent devant ; un mouvement relâché s'arrête en douceur. Ctrl+Z défait un clic. **Mémoriser** (nouvelle scène, « Mettre à jour ») et **Nouvelle cue avec ces réglages** gardent ce que les tuiles ont réglé, mouvements compris, comme n'importe quel réglage.

### Positions du groupe

**Public, Centre scène, Plafond, Sol devant, Croisé, Éventail large, Éventail serré, Parallèle.** softlight vise depuis la place de chaque lyre sur le plan, avec sa vraie course en degrés (celle de « Vitesse des moteurs ») :

- **Public** : chaque faisceau droit vers le public devant lui, à hauteur des yeux.
- **Centre scène** : tous les faisceaux se croisent au milieu du plateau, au sol.
- **Un point de ton choix** : clic droit sur le plan (dans le vide ou sur une surface), **Viser ici**. Les lyres sélectionnées, ou toutes si aucune ne l'est, pointent cet endroit du sol, chacune depuis sa place. Un mouvement en cours continue autour de ce point : « Vague pan » avec « Ensemble » puis « Viser ici » donne des faisceaux qui se croisent toujours.
- **Plafond** : le plus haut que la lyre peut, en penchant vers le lointain (jamais vers le public).
- **Sol devant** : le sol au nez de scène, devant chaque lyre.
- **Croisé** : les deux moitiés du groupe en miroir : la première lyre vise devant la dernière, et ainsi de suite.
- **Éventail large / serré** : les faisceaux s'ouvrent dans l'ordre du groupe, sur 100° ou 40°.
- **Parallèle** : tous les faisceaux dans le même sens, penchés vers le public.

Chaque groupe s'ouvre pour lui-même, dans son ordre (onglet Groupes) ; les projecteurs sans groupe en forment un. Une position ne coupe pas un mouvement : le mouvement continue autour de la nouvelle position.

softlight suppose que le milieu de la course du pan regarde le public, et le milieu du tilt pointe droit vers le bas (lyres **Accrochées**, à 6 m) ou droit vers le haut (**Au sol**) : à choisir à côté du titre Position, enregistré avec le show. Si les lyres partent du mauvais côté pour « Centre scène », coche **Pan inversé** ; si elles penchent vers le lointain pour « Public », coche **Tilt inversé**. Pour aller à une position, chaque lyre prend **le plus court chemin** depuis là où elle est (un pan déjà tourné de 200° ne revient pas en arrière s'il peut finir le tour). Pour que « Public » regarde le public, accroche la lyre base tournée comme la notice l'indique pour son pan au milieu.

### Mouvements du groupe

**Cercle, Huit, Vague pan, Vague tilt, Ballyhoo** (grands balayages en huit debout), **Aléatoire doux** (la tête glisse d'un endroit au hasard à l'autre). Un clic lance le mouvement sur le groupe, au tempo, autour de là où sont les lyres ; **un second clic**, ou **Stop mouvement**, l'arrête. Le mouvement démarre et s'arrête **en douceur** (une seconde et demie), sans à-coup ; arrêté pendant qu'il démarre, il repart de là où il en était, et Ctrl+Z sur un départ ou un arrêt fait pareil. **Stop mouvement** arrête un mouvement d'où qu'il vienne : la main, une cue en cours, la timeline de la scène. Lancer un mouvement qu'une cue joue déjà ne le fait pas retomber à zéro.

À côté du titre Mouvements :

- **Taille** : l'ampleur, de 5° à 360°, la même pour toutes les lyres (chacune la prend sur sa propre course).
- **Cycle** : la durée d'un tour, en temps, avec **÷2** (plus vite) et **×2** (plus lent).
- **Ensemble** (toutes pareilles), **Décalé** (chaque lyre un peu plus tard que la précédente, dans l'ordre du groupe), **Symétrique** (la seconde moitié du groupe en miroir, l'aléatoire doux compris).

Changer de mouvement, la taille, le cycle (÷2, ×2) ou la répartition change le mouvement en cours **sans saut** : il passe de l'ancien au nouveau en une seconde, là où il en était de son tour. Ce sont les effets de pan et de tilt de l'inspecteur, avec **Adapter à la lyre** : un mouvement trop rapide pour un moteur est ralenti au cycle suivant (voir plus haut), jamais au-delà de ce que la lyre suit. On les retrouve dans **Valeurs manuelles** de l'inspecteur, réglables un par un.

## Pixel mapping et barres LED

Avec la case **Pixel mapping** de l'inspecteur (section Couleur), un projecteur prend la couleur de l'image sous lui. **Ce que le plan montre est ce qui part en DMX** : les deux lisent la même couleur, au même endroit.

- Son intensité reste un master pour lui : couleur de l'image × intensité. Là où aucune surface ne joue, il est éteint.
- Le master et l'intensité ne comptent qu'une fois : sur une barre qui a un gradateur pour toute la barre, c'est lui qui baisse, pas les couleurs en plus (master à 50 % = moitié de la lumière, pas un quart).
- Les pixels d'une barre se suivent le long de la barre, depuis le bout de son pixel 1, quels que soient son angle et sa longueur sur le plan (voir « Le plan », tubes et barres).
- Chaque pixel prend la moyenne de la petite zone d'image qu'il couvre : le grain fin d'une vidéo ou une étoile ne fait pas scintiller les pixels.
- Ce que prend chaque type :

| Projecteur | En pixel mapping |
|---|---|
| RGB, RGBW, RGBA, RGBWA (une lyre RGB comprise) | La couleur de l'image |
| Lyre CMY, ou CMY + roue | La couleur de l'image sur ses drapeaux, sa luminosité sur le gradateur ; la roue reste ouverte |
| Gradateur seul, blanc seul | La luminosité de l'image |
| Lyre à roue de couleurs seule | Rien pour l'instant : elle garde sa couleur. Seul le plan montre l'image, et l'inspecteur le dit |

- **Barres LED intégrées** : 8, 16 ou 32 pixels, en RGB ou RGBW. Quatre modes : « Pixels », « Gradateur + pixels » (un canal de gradateur pour toute la barre, en premier), « Une couleur », « Gradateur + une couleur ». Choisis celui qui est réglé sur ta barre.
- **Barres en GDTF** : les modes « pixels » du fichier sont proposés, avec leur vrai nombre de canaux. Une lyre à plusieurs têtes est lue de la même façon. L'inspecteur écrit le nombre de pixels après le nombre de canaux. Un pixel qui dépasserait le canal 512 n'est pas pris, et une note le dit à l'ajout. Un mode dont un canal de tout le projecteur dépasse le canal 512, ou dont les cellules sont imbriquées avec des canaux à chaque niveau, est refusé, avec sa raison. Le pixel 1 d'une barre est celui de sa première adresse, quel que soit l'ordre du fichier.
- Sur le plan, une barre ajoutée est couchée de gauche à droite, longue de 1,10 m, le pixel 1 à gauche. Elle se tourne et s'étire ensuite comme dans la vraie déco (voir « Le plan », tubes et barres).
- Sans pixel mapping, tous les pixels prennent la couleur du projecteur.
- Quand la fenêtre de softlight est **réduite**, la carte graphique ne dessine plus : les couleurs lues dans l'image restent celles de la dernière image. La lumière continue, avec ces couleurs. Les fondus d'intensité, eux, continuent.
- Là où des surfaces se superposent, le pixel mapping les mélange comme les sorties vidéo : opacité et fusion (Normal, Addition, Produit, Écran). Il ne tient pas encore compte des bords adoucis d'une surface.

## Lasers

Deux façons de piloter un laser : **en DMX**, comme un projecteur (ci-dessous) ; ou **comme une sortie de projection**, à travers un boîtier laser (« Projeter au laser », plus bas). Le bouton « Laser » du haut commande les deux.

Un laser de soirée piloté en DMX (motifs, couleurs, taille, rotation, position) s'ajoute comme un projecteur et se règle dans les scènes, les cues et les timelines comme les autres. **softlight n'est pas un dispositif de sécurité** : garde la clé ou l'arrêt d'urgence du laser à portée de main, suis sa notice et les règles du lieu, et ne vise jamais le public ni les yeux.

- **L'ajouter** : Ajouter des projecteurs, puis le type intégré « Laser DMX générique » ou **Fichier…**. Le type intégré a 4 modes : compare le tableau des canaux affiché sous le formulaire avec la notice du laser (même ordre, mêmes valeurs) ; sinon, choisis un autre mode. « C'est un laser » se coche tout seul quand le nom du type contient « laser » ou que le fichier GDTF décrit un laser ; sinon, coche-le toi-même. Un laser arrive dans Fixes, dans une petite boîte sur le plan.
- **Laser Laserworld, tarm ou RTI avec ShowNET** : prends le type intégré « Laser ShowNET », en « DJ » (19 canaux, le réglage d'usine) ou « Professionnel » (34 canaux), le même que dans le ShowNET Admin Tool. Les canaux viennent des tableaux de Laserworld (firmware 2021010602).
  - Interrupteur 10 du laser sur ON, son adresse DMX sur les autres. En Art-Net : dans l'Admin Tool, « Data source for internal DMX effects » sur « ArtNet input », « Store Data », puis éteins et rallume le laser.
  - Le motif 1 est le fichier `001.ild` de la carte SD du laser, le 2 `002.ild`, etc. Un numéro sans fichier ne montre rien.
  - La taille va **de grand (0) à petit (255)** : un motif tout petit met toute la lumière au même endroit, à éviter.
  - En mode professionnel, le laser prend la couleur du projecteur, comme un PAR ; règle « Couleur » sur « Couleurs du motif » pour garder celles du fichier.
  - Laissés à 0, jamais touchés : les modes où le laser joue seul ou au son, sa vitesse de balayage, sa zone de sécurité, sa balance des blancs et ses réglages internes. Ils se règlent dans le laser, avec l'Admin Tool.
- **Le marquer après coup** : clic droit sur le projecteur, « C'est un laser » (en Édition). Ctrl+Z l'enlève. La marque est enregistrée avec le show.
- **L'interrupteur « Laser »**, en haut à côté de « DMX », n'apparaît que si le show a un laser. Il est **coupé au lancement, à l'ouverture de chaque show**, et dès que le dernier laser est enlevé ; il n'est jamais enregistré. Coupé, rien ne sort des lasers, quoi que demandent les scènes : leur obturateur reste fermé et leurs autres canaux à 0, sauf la position (pan, tilt et leur vitesse), qui ne fait pas de lumière. Pour l'allumer : un clic, puis « Allumer les lasers » dans la question (la touche Entrée n'y répond pas). Allumé, le bouton est orange ; un clic le coupe aussitôt. « Couper les lasers » est aussi dans la recherche d'actions (Ctrl+K).
- **Couper les lasers d'une touche** : clic droit sur le bouton « Laser », **Assigner au MIDI**, puis appuie sur une touche d'un contrôleur MIDI ou un bouton de la manette. Cette touche coupe les lasers à chaque appui, sans toucher au reste de la lumière, et ne les rallume jamais : seule la question à l'écran le fait. Sa lumière, sur le contrôleur, est allumée tant que les lasers peuvent sortir.
- **Depuis le téléphone** : tant que les lasers sont allumés, un bandeau orange « Lasers allumés » propose **Couper les lasers**. Le téléphone ne peut pas les rallumer ; un téléphone invité n'a pas ce bandeau.
- **Le noir d'urgence coupe les lasers pour de bon** : il coupe aussi l'interrupteur. Une fois le noir levé, les lasers restent éteints tant que tu ne les rallumes pas (un clic, puis la question) ; pendant le noir, la question ne permet pas de les allumer. Quel que soit celui qui déclenche le noir : clavier, bouton, manette, MIDI, téléphone ou IA.
- **Le master à 0 les retient** comme le reste de la lumière : l'interrupteur reste allumé, ils reviennent quand tu remontes le master.
- **L'inspecteur** d'un laser dit s'il est coupé ou allumé. L'intensité ouvre ou ferme son obturateur (à 0 : fermé). La partie « Laser » réunit motif, rotation, taille, couleur et position ; repliée au départ comme les autres, elle reste ouverte une fois épinglée (clic droit sur son titre). Pas de stroboscope.
- **Sur le plan**, un laser qui sort dessine ses faisceaux ; une scène qui le demande alors qu'il est coupé le montre en pointillés gris.
- Dans la vue Patch, son mode se lit « … · laser ». Un laser du patch qui n'est sur aucun plan est coupé lui aussi, si le nom de son type contient « laser ».
- L'IA voit si les lasers sont allumés et règle un laser comme les autres projecteurs, mais elle ne peut jamais allumer l'interrupteur.

**Le premier essai** : laser posé, faisceau vers un mur ou le plafond, personne devant, clé à portée de main. Vérifie que rien ne sort tant que l'interrupteur est coupé, puis que le laser s'éteint au noir et au master à 0, et qu'il reste éteint une fois le noir levé. Après un plantage de softlight ou de l'ordinateur, un boîtier réseau peut garder la dernière trame : c'est la clé du laser qui l'éteint à coup sûr.

### Projeter au laser

> Écrit et vérifié par des tests et des images le 31 décembre 2026. **Jamais essayé sur un vrai laser.**

Le laser devient une sortie, à côté des vidéoprojecteurs : il trace en lignes les dessins posés sur les surfaces de sa zone.

1. Onglet **Sorties**, bouton **Laser**. Un cadre carré arrive sur le plan : c'est ce que le laser peut atteindre. Place-le sur la déco.
2. Onglet **Médias** : les dessins laser sont là (Contour de la surface, Cercle, Carré et polygones, Étoile, Ligne, Vague), avec **Texte laser** et **Ajouter** pour un fichier `.ild`. Pose-les sur une surface, comme une vidéo.
3. L'inspecteur règle le dessin : couleur ou arc-en-ciel, défilé, apparition (il se dessine, ou une traînée), pulse, taille, angle, rotation. Tout suit le tempo, et se garde dans les scènes, les cues et les timelines.
4. Dans l'inspecteur de la sortie, **Chercher** trouve les boîtiers branchés : Helios et LaserCube en USB, Ether Dream, LaserCube et les boîtiers IDN sur le réseau. Sans boîtier, l'aperçu montre exactement ce qui serait tracé.
5. Cale les coins dans l'aperçu, comme le trapèze d'un vidéoprojecteur ; la mire « Grille » aide.
6. Le bouton **Laser**, en haut, l'allume, après la même question que pour un laser DMX.

- **Le faisceau est coupé** au lancement, à l'ouverture d'un show, au noir, au master à 0, si softlight se fige, et dès qu'un boîtier ne répond plus : dans ce dernier cas, tous les lasers sont coupés et il faut les rallumer à la main. Un boîtier branché pendant que le laser est allumé reste éteint : coupe puis rallume.
- **Une sortie neuve est à 20 % de puissance** (« Puissance »). Un faisceau immobile n'est jamais envoyé, et un dessin faiblit à mesure qu'il se réduit à un point, jusqu'à s'éteindre.
- **Zones interdites** : le faisceau n'y va jamais. Le bouton propose le tiers du bas du champ. Elles restent en place quand tu bouges les coins. Aucune n'est posée d'office. En enlever, déplacer ou réduire une pendant que le laser est allumé, ou annuler (Ctrl+Z) un réglage d'une sortie laser, coupe tous les lasers : vérifie, puis rallume.
- **Si softlight est arrêté de force** (plantage, coupure de courant du PC), il ne peut plus rien couper. Un Helios s'éteint seul ; pour Ether Dream, LaserCube et IDN, cela dépend du boîtier. Garde l'arrêt d'urgence sous la main.
- **Vitesse** : le nombre de points par seconde que les miroirs savent suivre, d'après la notice du laser (« 30K » : 30 000).
- **Scintillement** : plus il y a de traits, moins le dessin est retracé souvent. L'inspecteur dit combien de fois par seconde, et prévient avant que l'œil le voie. Un texte court vaut mieux qu'une phrase.
- Un trait n'est pas une image : les effets, le cadrage, la fusion, les bords adoucis et les couleurs de l'image n'y changent rien. L'opacité, les découpes, les masques et la déformation de la surface, oui. Un vidéoprojecteur ne montre pas les dessins laser.
- **Laser avec ShowNET** : pas encore. Le programme de Laserworld pour s'y brancher n'est pas libre, il faut le lui demander. Un tel laser se pilote en DMX, ou par son entrée ILDA avec un des boîtiers ci-dessus.
- **Linux** : un boîtier USB demande une autorisation, que l'installateur propose (`70-softlight.rules`).

**softlight n'est pas un dispositif de sécurité.** Les zones interdites et les coupures sont des aides ; la clé, l'arrêt d'urgence et les réglages du laser restent la vraie protection.

## Envoyer le DMX

1. Vue **Interfaces** (barre du haut), section **Sortie DMX** : pour chaque univers, **+ Destination**.
   - un **boîtier USB** reconnu (en haut du menu) ;
   - un **node Art-Net** trouvé sur le réseau (un clic) ;
   - Art-Net en diffusion, une IP tapée à la main, ou sACN.
   Une sortie de node ou de boîtier ne porte qu'**un seul univers** : en choisir un autre pour elle remplace le premier. Un show enregistré avant le 12 décembre 2026 peut encore avoir deux univers sur la même sortie réseau (la lumière clignote) : retire celui en trop avec sa croix.
2. Le réseau : choisir la carte reliée au node (« Par »). **Sur Mac, c'est indispensable pour la diffusion Art-Net** : sans carte choisie, macOS peut l'envoyer par le Wi-Fi.
3. Barre du haut : **DMX arrêté** → **DMX envoyé**.

Le bouton DMX est un **interrupteur** : un clic allume, un clic éteint, toujours. Si une partie tombe en panne (la carte réseau a disparu, par exemple), il devient rouge « DMX EN PANNE » mais le reste continue d'envoyer, et un clic éteint quand même tout. Dans la vue Interfaces, **Relancer le réseau** rouvre la partie réseau sans toucher aux boîtiers USB. La partie réseau ne s'ouvre que si le show a au moins une destination réseau.

Arrêter la sortie, retirer une destination ou quitter coupe d'abord la lumière en gardant les lyres en place. Ainsi un node ou un boîtier ne reste jamais bloqué sur le dernier état allumé. C'est vrai aussi pour une seule sortie d'un boîtier à deux sorties.

### Boîtiers USB

La section **Boîtiers DMX USB** de la vue Interfaces liste ce qui est branché, avec son état : prêt, envoi en cours, ou ce qu'il faut faire d'abord. Un boîtier débranché puis rebranché repart tout seul.

| Boîtier | Ce qu'il faut |
|---|---|
| ENTTEC DMX USB Pro et Pro Mk2 (1er univers), DMXIS, DMXking ultraDMX, Eurolite USB-DMX512 PRO et PRO MK2 | Rien en général. Si Windows ne leur donne pas de port COM, softlight dit comment l'activer (« Charger VCP »). |
| ENTTEC Open DMX USB et câbles DMX génériques à puce FTDI | Rien. Un adaptateur FTDI ne dit pas ce qu'il est : choisis « comme câble Open DMX » ou « comme Eurolite PRO MK2 » en lui donnant un univers. |
| uDMX (et copies), AVLdiy D512, DMXCreator, ShowJockey | Sur Windows, une fois : le pilote WinUSB avec l'outil Zadig. Rien sur Mac. |
| Velleman K8062 / VM116, Nodle U1 / R4S, FX5, Digital Enlightenment | Rien. |
| DMX4ALL NanoDMX, STAGE-PROFI | Rien en général. |
| Anciens Sunlite : USBDMX2, SIUDI-DMX OUT (numéros USB 0962) | Sur Windows, une fois : WinUSB avec Zadig. Le SIUDI-DMX OUT marche avec les paquets de l'USBDMX2 : essayé le 26 novembre 2026 sur un vrai boîtier, avec un Varytec Hero Spot 90 et deux tubes pixels Eurolite ; un USBDMX2 qui attend son micrologiciel est listé, pas piloté. |
| Sunlite, Daslight, ADJ myDMX récents (Nicolaudie) | Non pris en charge : leur logiciel les déverrouille par une licence, que softlight ne contourne jamais. |

Changer le protocole d'un boîtier (par exemple d'Open DMX à PRO MK2) coupe d'abord sa lumière, puis le rouvre avec le nouveau protocole dès que l'ancien l'a lâché, en une seconde environ. Un boîtier qui attend (débranché, pilote manquant) est réessayé chaque seconde, puis moins souvent au bout de dix essais ; la raison reste affichée pendant ce temps.

Ces pilotes sont écrits d'après le code libre d'OLA et de QLC+ et les documents des fabricants. **Seul le Sunlite SIUDI-DMX OUT a été essayé sur un vrai boîtier** (le 26 novembre 2026) : pour les autres, note ce que fait le tien.

## Vidéo

1. Onglet **Sorties** : une sortie diffuse la zone du canevas encadrée en bleu. Son écran se choisit dans son inspecteur, section Diffusion.
2. Barre du haut : **Vidéo arrêtée** → **Vidéo envoyée** : chaque sortie s'affiche en plein écran sur son écran. Le bouton passe à l'orange si aucune sortie n'a d'écran.
3. En mode Édition, Échap sur une sortie la retire de son écran. **En Live, Échap ne fait rien sur une sortie**, pour qu'une touche ratée ne coupe pas une projection pendant le show : on l'arrête depuis son inspecteur ou avec le bouton Vidéo, qui les retire toutes.
4. Une sortie qui s'ouvre ne prend pas le clavier : les raccourcis de la fenêtre principale continuent de marcher.
5. Une surface qui ne joue rien (pas de média, ou un fichier introuvable) est transparente : ce qui est dessous se voit, sur le plan, sur les sorties et pour les projecteurs en pixel mapping. Pour cacher ce qui est dessous, coche « Masque » sur la surface.
6. Dans le calage d'une sortie, « Miroir vertical » retourne l'image de haut en bas. Un vidéoprojecteur accroché à l'envers demande « Rotation » 180°, pas un miroir ; 90° et 270° servent pour un vidéoprojecteur posé sur le côté. Les infobulles le rappellent.
7. Une sortie est un **« Vidéoprojecteur »** ou un **« Écran LED »**. Le type se change en haut de son inspecteur, sans perdre ni la zone ni les réglages. Supprimer ou ajouter une sortie ne ferme pas les fenêtres des autres.
8. **Dupliquer**, **supprimer** et changer de type : clic droit sur la sortie dans la liste ou sur son cadre, en bas de son inspecteur, ou dans la palette (Ctrl+K) quand elle est ouverte dans l'inspecteur. La copie reste en aperçu : un écran ne montre qu'une sortie. Une sortie verrouillée ne se supprime pas, et rien ne change en Live.

### Vidéoprojecteur

- **Trapèze** : dans l'aperçu, glisse un coin (rouge en haut à gauche, vert en haut à droite, bleu en bas à droite, jaune en bas à gauche : les mêmes couleurs que les coins de la mire « Grille »). L'image se déforme en vraie perspective. Les valeurs en pixels sont à côté, à taper aussi ; « Remettre à plat » les efface. Avec **Curseur sur les sorties** (touche C), les coins et leurs valeurs se voient sur la vraie projection.
- **Fondu de bord** : un fondu par côté (gauche, droite, haut, bas), avec sa largeur en part de l'image et sa courbe (1 : rampe droite ; 2 : douce aux deux bouts, conseillée). Le **Gamma** est celui du vidéoprojecteur, commun aux quatre côtés : règle-le pour que la bande de recouvrement ne se voie plus. Les côtés sont ceux de l'image envoyée, donc de l'aperçu : un vidéoprojecteur accroché à l'envers a son « gauche » à droite sur le mur.
- **Calculer depuis le recouvrement** : place les cadres des vidéoprojecteurs sur le plan avec leur recouvrement, puis clique. Chaque côté qui recouvre un autre vidéoprojecteur prend la largeur du recouvrement ; les autres côtés n'ont plus de fondu. Ne comptent pas : les écrans LED, et les vidéoprojecteurs coupés ou en aperçu seulement (la barre d'état les nomme). Un vidéoprojecteur dont l'écran est seulement débranché compte.
- **Niveau de noir** : sur une image sombre, le recouvrement de deux vidéoprojecteurs est plus clair que le reste. « Niveau de noir » relève le noir partout sauf dans les fondus. Le blanc ne change pas. À régler à l'œil, sur une image noire.

### Écran LED

- **Dalles** : colonnes × rangées, et pixels par dalle. Elles donnent la taille du mur en pixels.
- **Pas de pixel** (en millimètres) : donne la taille réelle de la zone sur le plan. Avec un pas, le cadre se déplace mais ne se redimensionne pas. 0 : pas donné, le cadre se règle sur le plan. Un cadre verrouillé garde sa taille quand le type change : l'inspecteur le dit, et « Donner au cadre sa taille réelle » le corrige une fois déverrouillé.
- **Entrée du processeur** : la taille de l'image que le processeur reçoit. Choisir l'écran du processeur comme destination ne change **plus** la taille du mur : l'écran devient l'entrée.
- **Pixel pour pixel** : le mur est posé à la position x, y de l'entrée, sans mise à l'échelle, avec du noir autour. Un mur trop grand est coupé, et l'inspecteur le dit. Les murs des shows d'avant le 24 novembre 2026 restent mis à l'échelle (la même image qu'avant) tant que tu n'as pas coché la case ou choisi un écran.
- Mire **« Dalles »** : chaque dalle numérotée, rangée par rangée depuis le haut à gauche, pour vérifier le câblage.
- Un mur qui était un vidéoprojecteur garde son trapèze, son fondu et son niveau de noir : ils restent appliqués, et un bouton « Les retirer » les enlève.

### Retard d'une sortie

- **Retard** (section Calage, pour les deux types) : la sortie montre son image plus tard, jusqu'à 500 ms, pour la caler sur une sortie plus lente (un processeur LED, un vidéoprojecteur qui met plus de temps à afficher). Règle-le à l'œil, avec la même vidéo sur les deux sorties. L'image retardée est exactement celle de la sortie sans retard. L'aperçu de l'inspecteur et le plan ne sont pas retardés.
- Le **noir d'urgence n'est jamais retardé** : il coupe la sortie retardée en même temps que les autres. Quand il est levé, l'image revient avec le retard, comme sur la sortie lente.
- Juste après avoir réglé le retard, ou quand la fenêtre change de taille, la sortie garde sa première image le temps du retard, puis repart.
- Les images gardées sont sur la carte graphique, 256 Mo au plus par sortie, et seulement ce que le retard demande. Une très grande sortie avec un long retard (par exemple 3840 × 2160 à 500 ms) en garde moins : son image retardée change moins souvent, et l'inspecteur dit combien de fois par seconde.
- Le son n'est pas retardé.

Pas encore : gamma, contraste et température de couleur par sortie.

Sur Mac, un écran « inaccessible » (en recopie, ou derrière certains docks) reste dans la liste mais ne reçoit jamais de sortie : passe-le en écran étendu.

## Médias

**Ajouter tes images et tes vidéos** : le bouton **« Ajouter »**, en haut de l'onglet Médias et de la grille des médias. « Des fichiers… » en prend un ou plusieurs ; « Un dossier… » prend un dossier entier avec ses sous-dossiers (png, jpg ; mp4, mov, avi, mkv, webm, m4v ; 2 000 médias au plus à la fois).

- Une ligne dit ce qui a été ajouté (« Dossier « Boucles », 3 sous-dossiers : 9 médias ajoutés, 2 déjà là »). **« Annuler l'ajout »**, à côté, enlève tout d'un coup, comme Ctrl+Z. La ligne s'en va dès que tu fais autre chose.
- Un fichier déjà dans le show n'est pas ajouté deux fois. Les nouveaux portent la marque « Nouveau », et la liste va jusqu'à eux.
- softlight ne copie rien : les fichiers restent où ils sont sur le disque.
- En Live, le bouton est gris, comme tout ce qui ouvre une fenêtre de fichier.
- Tu peux aussi glisser des fichiers ou un dossier dans la fenêtre (en Live, des fichiers seulement). Sous Linux avec Wayland, ce glisser n'existe pas encore : utilise le bouton.

Onglet **Médias** : un clic sur un média l'ouvre dans l'inspecteur (réglages par défaut des matériaux, variante, surfaces qui le jouent). Glisser un média sur une surface du canevas le joue dessus. Pour choisir ce que joue une surface, le plus simple est la **grille des médias** (ci-dessous). Une image ou une vidéo se règle sur la surface qui la joue (cadrage, couleur, fusion, effets).

**Fusion** (inspecteur de la surface) : comment une surface se mélange à celles qui sont dessous.

- **Normal** la pose par-dessus ; son opacité laisse voir ce qui est dessous.
- **Addition** ajoute ses couleurs : son noir laisse voir dessous.
- **Produit** multiplie : son blanc laisse voir dessous, son noir le cache. Pour assombrir, ou découper une forme dans une vidéo avec une image noir et blanc.
- **Écran** fait l'inverse : son noir laisse voir dessous, son blanc éclaircit. Pour ajouter de la lumière sans tout brûler.

Les sorties vidéo, le plan et le pixel mapping mélangent de la même façon, et le master comme le noir d'urgence ne comptent qu'une fois. Une surface en Produit au-dessus du vide est noire sur les sorties (rien à multiplier) ; sur le plan, elle se mélange au fond gris du plan.

Tes propres matériaux et effets (fichiers `.fs` du dossier `materiaux`) sont retrouvés par leur nom de fichier. Un show passe ainsi du PC au Mac, ou survit au déplacement du dossier du projet, tant que ce dossier contient les mêmes fichiers. Quand tu enregistres un fichier `.fs`, softlight le recharge, variantes comprises (« Dupliquer (variante) »). Si le dossier ne répond plus (clé USB débranchée, réseau coupé), les matériaux déjà chargés continuent de jouer.

**Grille des médias** : clique sur l'image de la surface dans l'inspecteur, ou clic droit sur la surface, « Choisir un média… » (pour un groupe : le bouton dans « Surfaces du groupe »). Une grande grille d'images s'ouvre par-dessus le plan.

- **Un clic joue le média tout de suite**, aussi sur les sorties vidéo ; la grille reste ouverte pour en essayer un autre. Un double-clic le joue et ferme la grille. Échap ou « Fermer » la ferme.
- **Aperçu animé** : laisse la souris un instant sur une vidéo, elle se met à jouer dans la grille, sans rien changer à ce qui est projeté (les matériaux bougent déjà). Une seule à la fois, sur un seul cœur du processeur ; si softlight est déjà ralenti, l'image reste fixe.
- **Essayer avant d'envoyer** : active « Essayer » en haut à droite de la grille. Un clic montre alors le média sur le plan seulement (surface entourée de tirets orange) et ferme la grille ; le public continue de voir ce qui jouait. La ligne « ESSAI » en bas du plan propose « Envoyer » (jouer pour de bon), « Autre média » (rouvrir la grille) et « Annuler ». On peut préparer plusieurs surfaces et tout envoyer d'un coup. L'essai se voit sur le plan même pendant le noir ; les projecteurs en pixel mapping gardent la couleur de ce qui joue vraiment.
- **Rechercher** par nom, filtrer par sorte (vidéos, images, matériaux, flux live) et par **dossier** : ce sont les dossiers de ton disque où sont tes fichiers.
- **Favoris** : passe la souris sur une image et clique sur l'étoile dans son coin. L'onglet « Favoris » les réunit. Ils sont gardés sur cet ordinateur et se retrouvent dans tous tes shows (un matériau est reconnu à son nom de fichier, une image ou une vidéo à son emplacement).
- **Récents** : les 24 derniers médias posés à la main sur une surface, le plus récent d'abord, gardés aussi sur cet ordinateur.
- **Plusieurs surfaces à la fois** : clique sur le nom à côté de « Média pour » et coche celles qui doivent recevoir le même média.
- « Aucun », en premier, vide la surface. Les effets s'ajoutent toujours dans l'inspecteur.
- Les images des fichiers arrivent peu à peu, d'abord celles qui sont à l'écran : softlight n'en prépare que 4 à la fois, pour ne pas ralentir le show. Une icône tient leur place en attendant.

**Le show emporte une copie de tes matériaux.** À chaque enregistrement (et dans la copie de secours), le fichier `.softlight` garde le texte de chaque matériau `.fs` de la bibliothèque. Sur un autre PC, un matériau dont le fichier manque dans le dossier `materiaux` joue d'après cette copie, sans rien te demander et sans rien écrire dans le dossier. Dès que le fichier est là, c'est lui qui joue (la copie ne sert que s'il manque), et la copie est refaite au prochain enregistrement. Un matériau supprimé du dossier pendant que tu travailles reste signalé comme disparu, comme avant. Un fichier de plus de 1 Mo n'est pas copié. Les images et vidéos ne sont jamais copiées dans le show.

**Si quelque chose manque quand même** (un show enregistré avant cette version, un fichier abîmé), une fenêtre au milieu de l'écran liste les matériaux, images et vidéos introuvables. « Les chercher pour moi » cherche dans le dossier du show et ses sous-dossiers ; « Choisir le dossier… » ouvre le choix d'un dossier (par exemple la clé USB) : softlight le fouille (jusqu'à quatre niveaux), recopie les matériaux trouvés dans ton dossier `materiaux` sans jamais écraser un fichier qui y est, et reprend les images et vidéos là où il les trouve, sans les copier. Si plusieurs fichiers ont le même nom, il prend celui dont les dossiers ressemblent le plus à ceux du show, et la barre d'état dit lequel. La barre d'état dit ce qui a été retrouvé ; ce qui manque encore reste dans la fenêtre. « Continuer sans » garde les éléments à leur place, vides, en attendant leur fichier. En mode Live le choix d'un dossier est refusé, comme tout dialogue de fichier.

### Les vidéos

**Quel format ?** Le **HAP** (HAP, HAP Alpha, HAP Q), celui de MadMapper et Resolume : softlight le lit lui-même, sans ffmpeg, et la carte graphique décompresse les images. Chaque image coûte pareil où qu'elle soit dans le fichier : vitesse, sauts, boucles courtes et aller-retour sont fluides, même en 4K. HAP Q pour les dégradés et le texte fin, HAP Alpha pour une vidéo avec transparence. Les fichiers HAP sont gros (un disque SSD est conseillé en 4K).

Tous les autres formats (H.264, H.265, ProRes, VP9…) passent par le programme **ffmpeg**, avec les mêmes réglages. Ils jouent bien en boucle et à vitesse normale ; un saut (point d'entrée qui bouge, scène qui relance) prend un ou deux dixièmes de seconde, pendant lesquels l'image précédente reste. Les vidéos de la scène suivante (celle que lance Go) sont préparées d'avance, quatre au plus : leur première image arrive tout de suite. Une scène lancée avec un fondu prépare aussi, pendant la première moitié du fondu, les vidéos qui n'apparaissent qu'à mi-chemin. Le petit délai reste pour ce qu'une autre scène, lancée d'un clic, montre dès son départ, pour une cue, et pour une vidéo qui repart du début là où elle joue déjà. Une boucle courte ou un aller-retour court sont gardés en mémoire et deviennent fluides ; un aller-retour long en 4K demande trop de mémoire pour le retour : la vidéo tourne alors en boucle, et l'inspecteur le dit. Mesuré sur ce PC (Ryzen 7 9800X3D) : une vidéo H.264 4K à 60 images/s passe sans à-coup (945 images sur 960 en 16 s, les 15 manquantes pendant le premier quart de seconde ; jamais plus de deux rafraîchissements sans nouvelle image), et la carte GTX 1060 reçoit et convertit une image 4K en 2 ms.

**Vidéos plus grandes que le Full HD** (4K, 1440p, verticales comprises) : ffmpeg demande à la carte graphique de les décoder. Mesuré avec une RTX 3090 sur 10 s de 4K à 60 images/s : 3,9 s de travail du processeur au lieu de 11,8 en H.264, 3,8 au lieu de 11 en H.265. Si la carte ne connaît pas le format ou si son pilote échoue, softlight repasse tout seul par le processeur, pour cette vidéo, sans message. Une vidéo transparente et les aperçus de la grille des médias restent au processeur. La case **« La carte graphique décode les vidéos 4K »** de la fenêtre Performances coupe tout cela, à décocher si une vidéo 4K s'affiche mal ; l'ordinateur s'en souvient.

**Couleurs et mémoire.** Les couleurs suivent ce que le fichier dit (BT.601, BT.709 ou BT.2020, plage TV ou PC, place des échantillons de couleur). Une vidéo qui ne dit rien de ses couleurs est lue en BT.709 à partir de 1280 pixels de large ou de 720 lignes (la HD), en BT.601 en dessous. Une vidéo **HDR** (PQ ou HLG) n'est pas ramenée à l'écran (pas de « tone mapping ») : elle paraît terne et délavée ; convertis-la d'abord en SDR. Côté mémoire, une vidéo HAP ne garde que quelques images. Une vidéo lue par ffmpeg garde au pire, par tête de lecture : 192 Mo pour une partie courte gardée entière, deux morceaux de 128 Mo pour le retour d'un aller-retour long, 96 Mo d'images prêtes d'avance par processus ffmpeg et 96 Mo d'images à resservir, soit environ **450 Mo** pour un aller-retour 4K, et autour de 300 Mo pour une boucle 4K ; bien moins en HD (une image 4K pèse 12 Mo, une image HD 3 Mo).

**Convertir en HAP** : clic droit sur une vidéo dans l'onglet Médias, « Convertir en HAP » (mode Édition, ffmpeg nécessaire). softlight écrit une copie `nom.hap.mov` à côté de la vidéo, sans jamais remplacer un fichier existant ; la barre d'état montre l'avancement, puis la copie rejoint la bibliothèque. Le son n'est pas gardé (softlight ne joue pas le son). Les côtés sont arrondis à un multiple de 4 pixels, comme HAP le demande. Une vidéo déjà en conversion n'est pas convertie une deuxième fois en même temps (ni une autre vidéo qui donnerait la même copie, comme `nom.mp4` et `nom.mov`) : la barre d'état le dit.

ffmpeg, version 4.3 ou plus récente (celui de Homebrew sur Mac convient), est cherché une fois : d'abord celui qu'impose la variable `SOFTLIGHT_FFMPEG`, puis un `ffmpeg.exe` (`ffmpeg` sur Mac) posé à côté du programme softlight (pratique pour une copie portable), puis le PATH, puis sur Mac les dossiers de Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`) et de MacPorts (`/opt/local/bin`). S'il manque, l'inspecteur d'une vidéo non HAP le dit ; les vidéos HAP jouent quand même.

**Les réglages de lecture**, dans l'inspecteur de la vidéo (pour toutes les surfaces qui la jouent) et dans celui d'une surface (« Lecture ici », pour elle seule), comme les réglages des matériaux : chacun a sa pastille d'origine et s'assigne au MIDI par son clic droit ; celui de la vitesse et des points propose aussi « Effet au tempo ». Ils sont mémorisés dans la scène (« Mettre à jour ») et s'animent dans les timelines (« Animer un réglage »).

- **Lecture** : Boucle, Une fois, ou Aller-retour.
- **Vitesse** : de 0 à 400 %, avec des boutons 0, 50, 100 et 200 %. Changer la vitesse ne fait jamais sauter l'image : la vidéo repart de là où elle est.
- **Caler sur le tempo** : la partie jouée (de l'entrée à la sortie) dure un nombre de **temps** (1 à 64) au tempo du show ; la vitesse suit le tempo, et un changement de tempo ne fait pas sauter l'image, ni un tap qui replace le début de la mesure. En aller-retour, c'est le tour entier, l'aller et le retour ensemble, qui dure ce nombre de temps.
- **Entrée** et **Sortie** : la partie jouée, en temps de la vidéo quand sa durée est connue. « Entrée ici », « Sortie ici » les posent à l'instant que la vidéo montre. Une sortie avant l'entrée : les deux sont échangées. Dans une timeline, un point qui glisse d'une clé à l'autre fait défiler la vidéo (en HAP surtout).
- **À la fin** (en « Une fois ») : garder la dernière image, ou noir.
- **Au lancement** : « Repartir du point d'entrée » (choix par défaut) ou « Reprendre où elle en était ».
- « Réglages du média » remet une surface sur ceux de la vidéo ; « Relancer » la fait repartir de son point d'entrée.

**Qui joue quoi, et quand** :

- Une scène ou une cue lancée fait repartir de son point d'entrée chaque vidéo qu'elle met sur une surface, même si cette vidéo y jouait déjà (relancer une scène relance donc ses vidéos). Avec « Reprendre où elle en était », la vidéo continue, ou reprend là où elle s'était arrêtée (une vidéo « Une fois » terminée repart du début). Avec un fondu, une nouvelle vidéo démarre quand elle apparaît, à la moitié du fondu ; la même vidéo, elle, repart tout de suite.
- Quand une cue qui avait remplacé une vidéo s'arrête, la vidéo de la scène reprend là où elle était.
- Deux surfaces qui jouent la même vidéo avec les mêmes réglages restent sur le même instant (une vidéo posée à la main sur une surface rejoint celles qui la jouent déjà). Une surface avec une autre vitesse, un autre mode ou d'autres points a sa propre lecture. « À la fin » et « Au lancement » ne séparent pas deux surfaces.
- Les vidéos avancent avec le show, même fenêtre réduite et même sur une surface cachée : la lumière et les vidéos restent ensemble. Rien de la lecture n'est enregistré : à l'ouverture d'un show, chaque vidéo part de son point d'entrée. Un show d'avant ce lecteur joue comme avant : en boucle, à 100 %, du début à la fin.

**Ce que tu vois** :

- Chaque vidéo est décodée à sa forme, jusqu'à la qualité de l'image choisie dans l'inspecteur d'une sortie (Légère, Nette, Full HD ou **4K**), jamais plus grande que le fichier. Une vidéo 4:3, verticale, anamorphique ou filmée au téléphone garde ses proportions avec « Remplir », « Entière » et « Au format du média ».
- Une vidéo qui démarre laisse sur sa surface l'image d'avant jusqu'à sa première image : pas d'éclair noir.
- La transparence (HAP Alpha, ProRes 4444…, et les images png) est respectée sur le plan et les sorties : un logo au fond transparent laisse voir ce qui est dessous.
- Une vidéo à l'arrêt, ou terminée, n'est pas recalculée à chaque image par la carte graphique, comme une image fixe.
- L'inspecteur de la vidéo dit son format, sa taille, sa durée, son nombre d'images, son lecteur (« HAP » : softlight ; ou « ffmpeg »), et « Vidéo incomplète : N images manquantes » pour un fichier HAP coupé (copie interrompue : il joue jusqu'à la coupure).
- L'aperçu de l'inspecteur joue la vidéo avec ses réglages, et les vignettes de l'onglet Médias en montrent une image fixe (la première), à sa forme, avec des bandes noires. La vignette reste cette image tant que le show est ouvert, même si le fichier est remplacé sur le disque.
- Une **image** est lue en arrière-plan : une grande photo ne fige plus ni la fenêtre ni la lumière, et la surface garde ce qu'elle montrait jusqu'à ce que l'image soit prête. Si le fichier manque (disque pas encore branché), softlight réessaie toutes les 5 secondes tant qu'on la demande.
- Une vidéo que softlight ne peut pas lire : l'inspecteur affiche « Vidéo illisible » et la raison (fichier introuvable, fichier incomplet ou abîmé, fichier abîmé ou format inconnu, pas d'image dans ce fichier, accès refusé, ou le message de ffmpeg). Sa vignette reste une icône. softlight la réessaie toutes les 5 secondes tant que sa vignette est à l'écran, ou qu'une surface ou l'aperçu la joue, sans rien lancer de plus entre deux essais : une vidéo sur une clé USB branchée en retard démarre toute seule. Seuls les fichiers de l'ordinateur sont lus : une adresse (http://…) donne « pas un fichier de cet ordinateur ».
- Une vidéo que personne ne montre depuis 2 secondes (ni surface visible dans la fenêtre, ni aperçu) arrête de décoder ; sa lecture, elle, continue avec le show : quand elle réapparaît, elle reprend à l'instant où elle en est.

### Le son des vidéos

Le bouton haut-parleur, à côté de « Vidéo », ouvre le menu du son : l'interrupteur **Son des vidéos**, le **volume général** et la **sortie** (celle du système, ou une autre). Ces trois choix restent sur cet ordinateur, ils ne sont pas dans le show. Le son est **éteint tant que tu ne l'as pas allumé une fois** : un show d'avant joue comme avant.

- Le son s'entend quand « Vidéo » est envoyée, et suit l'image : boucle, point d'entrée, pause, vidéo relancée par une scène.
- **Volume du son**, dans la « Lecture » d'une vidéo (pour toutes ses surfaces) ou d'une surface (pour elle seule). Il glisse avec le fondu d'une scène et se prête aux effets au tempo et à la timeline, comme l'opacité.
- Une surface cachée ou transparente ne s'entend pas : son opacité baisse aussi son son. Une même vidéo sur plusieurs surfaces ne s'entend qu'une fois, là où elle est la plus forte.
- **Muet** : une vidéo en accéléré, au ralenti ou calée sur le tempo, un aller-retour, l'aperçu de l'inspecteur. 16 sons à la fois au plus.
- **Le noir coupe la lumière et l'image, pas le son.**
- Le menu dit sur quelle sortie ça joue, quelles vidéos s'entendent, et lesquelles n'ont pas de son. Une sortie débranchée est réessayée toutes les 5 secondes.
- Il faut `ffmpeg`, même pour les vidéos HAP.
- Avec « Suivre le son » sur « Son du PC », softlight entend aussi le son de ses propres vidéos.

Les couleurs des images, vidéos et matériaux sont maintenant affichées telles que les shaders les calculent : elles étaient trop sombres jusqu'ici.

### Caméras et cartes de capture

Une webcam, une carte de capture (HDMI, SDI), ou la caméra virtuelle d'un téléphone ou d'un autre logiciel (OBS…) se joue comme une vidéo : sur une surface, dans une scène ou une cue, avec les effets, le cadrage et le pixel mapping.

- **L'ajouter** : onglet Médias, partie « Flux live », bouton « Ajouter une caméra ». Le même bouton est dans la grille des médias quand « Flux live » est choisi ; la caméra se joue alors tout de suite sur la surface choisie. La liste est refaite chaque fois que tu l'ouvres.
- **Ses réglages** (clique sur la caméra dans l'onglet Médias) : l'appareil, la taille (« Automatique » demande 1280 × 720 ; au plus 1920 × 1080), et ce qui se voit **si elle se coupe** : sa dernière image, ou rien (ce qui est dessous). La première ligne dit si elle est en direct, avec sa taille et ses images par seconde, ou pourquoi elle n'a pas d'image.
- **Une caméra débranchée revient toute seule** : softlight la cherche toutes les 2 secondes. La ligne du bas annonce la coupure et le retour.
- La même caméra sur plusieurs surfaces n'est lue qu'une fois. Pour deux réglages différents, « Dupliquer (variante) ».
- **Quand s'allume-t-elle ?** Dès qu'elle se voit (sur une surface, ou dans l'inspecteur), et tant que « Vidéo » est envoyée pour les 4 premières caméras du show, pour qu'une scène l'affiche sans attendre. Elle s'éteint 10 secondes après. Ouvrir l'onglet Médias n'allume rien : sa vignette est sa dernière image, ou une icône.
- Le show garde le **nom** de la caméra : sur un autre ordinateur, choisis « Appareil » si le nom n'est pas le même. Un softlight d'avant cette version ouvre quand même le show et dit que ce média manque.
- Il faut `ffmpeg`. Le son de la caméra n'est pas repris. Une caméra déjà prise par un autre logiciel est refusée, avec le message.
- Sur Mac, le système demande une fois l'autorisation d'utiliser la caméra.
- « Caméra USB », « NDI · Caméra scène », « Spout · TouchDesigner » et « Silhouette caméra », marqués « simulée », sont des dessins qui imitent une caméra, pour préparer un show sans elle. Les caméras réseau par adresse ne sont pas lues ; un logiciel qui en fait une caméra virtuelle (OBS par exemple) les met dans la liste.

### Voir le show en 3D

- **En direct** : « Vue 3D », dans le menu ☰, la vue Patch ou l'inspecteur. Les projecteurs jouent dans l'espace, avec leurs faisceaux. Glisse pour tourner, molette pour approcher, clic droit pour te déplacer. C'est un repère : les surfaces, les écrans et les gobos n'y sont pas.
- **Exporter** : vue Patch, « Exporter en 3D ». Le fichier MVR contient les projecteurs patchés, leur place et leur adresse. BlenderDMX, gratuit, l'ouvre et l'éclaire avec ce que softlight envoie. Pas à pas : `docs/fiche-3d.md`.
- **Hauteur** : le plan est vu de dessus. Dans l'inspecteur, section « En 3D », règle la hauteur, « Accroché » ou « Posé », et l'angle. Sans réglage : accroché à 4 m. Cela ne change ni la lumière, ni le plan.
- **Vraie forme** : elle vient du fichier GDTF du fabricant, gardé dans la bibliothèque quand tu l'ajoutes à un show. Sans lui, la forme est simple, et softlight le dit.

### Partager des images avec d'autres logiciels

Trois façons, au choix, et plusieurs à la fois si tu veux :

- **Spout** (Windows) et **Syphon** (Mac) : entre deux logiciels du **même** ordinateur, sans perte. Rien à installer.
- **NDI** : entre **deux ordinateurs**, par le réseau, sous Windows, Mac et Linux. À installer.

**Envoyer** : dans l'inspecteur d'une sortie, « Envoyer aussi à d'autres logiciels ». **Recevoir** : « Ajouter une caméra ». Essayé : Spout sur un Windows virtuel. Syphon sur un Mac virtuel : l'image est juste, mais lente (19 images par seconde), à essayer sur un vrai Mac.

### NDI : des images par le réseau

NDI fait passer une image d'un logiciel à un autre, sur un autre ordinateur du réseau ou sur le même : MadMapper, Resolume, OBS, une caméra NDI, une appli de téléphone. **softlight ne contient pas NDI** : installe-le depuis ndi.video sur chaque ordinateur. Sans lui, tout le reste marche, et softlight dit qu'il manque. Installé pendant que softlight tourne, il est trouvé sans relancer. Essayé avec le vrai NDI sur un seul ordinateur.

- **Recevoir** : bouton « Ajouter une caméra », partie « Sur le réseau (NDI) ». La source se joue ensuite comme une caméra, transparence comprise. Elle est cherchée par son nom ; coupée, elle revient toute seule.
- **Envoyer** : dans l'inspecteur d'une sortie, coche « NDI », puis allume « Vidéo ». L'autre logiciel la voit sous le nom « ordinateur (softlight - nom de la sortie) ». C'est l'image de l'écran, avec son calage, sans le retard. Pas besoin de choisir un écran.
- La ligne sous la case dit combien de logiciels la lisent. Tant que personne ne la lit, elle ne coûte rien.
- Le noir d'urgence part tout de suite. « Vidéo » éteinte, ou softlight fermé : une image noire part en dernier.
- **Garde une fenêtre de softlight visible.** Toutes réduites ou cachées, ou pendant un dialogue de fichier, softlight ne dessine plus et l'image envoyée se fige. La lumière continue, et le noir d'urgence comme « Vidéo » éteinte partent quand même (au contrôleur MIDI, au téléphone, à la manette). Après un tel noir, l'image revient avec la fenêtre.
- Tout le réseau voit ce qui est envoyé, sans mot de passe. Un câble plutôt que le Wi-Fi : une image en Full HD prend autour de 100 à 150 Mbit/s.
- Au-delà de 4096 pixels de côté, l'image est envoyée plus petite. Le son ne passe pas.

## Contrôleurs MIDI

Rien n'a encore été essayé sur un vrai contrôleur : les messages viennent des documents des fabricants. Note ce que fait le tien.

### Brancher

- Branche le contrôleur : il apparaît en une demi-seconde sous Windows, deux secondes sur Mac, dans la vue **Interfaces**, section **Contrôleurs MIDI**, avec un voyant qui s'allume à chaque message. Débranché puis rebranché, sur le même port USB ou un autre, il reprend tout seul : softlight le reconnaît par son nom. Plusieurs contrôleurs marchent en même temps.
- **Utilisé** : décoché, softlight lâche le contrôleur. Sous Windows, un contrôleur ouvert par softlight n'est plus visible de MadMapper ou d'un autre logiciel, et inversement (« entrée non ouverte, peut-être prise par un autre logiciel »).
- **Profil** : softlight en propose un d'après le nom du contrôleur ; tu peux en choisir un autre. Un profil sait parler aux LED, aux anneaux, aux faders motorisés et aux écrans des tranches. Profils livrés : Mackie Control (X-Touch, Icon Platform, FaderPort 8 et 16, tout contrôleur en mode « MC ») et son extension, Akai APC40 mkII, Akai APC mini mk2, Novation Launchpad Mini mk3, X et Pro mk3, Behringer X-Touch Mini et X-Touch Compact (mode standard), Korg nanoKONTROL2, MIDI Fighter Twister. Tout le reste marche en **Générique** : le retour renvoie la valeur sur le même message.
- Korg nanoKONTROL2 : ses LED ne suivent softlight que si elles sont réglées sur « External » dans Korg Kontrol Editor. Un Launchpad a deux ports : éteins celui qui ne répond pas.

### Assigner

- Clic droit sur un réglage de l'inspecteur (son nom ou son curseur), **Assigner au MIDI**, puis bouge un fader, tourne un encodeur ou appuie sur un pad. Échap annule. Pareil, clic droit, pour le master, le noir, Go, le Tap, la vidéo, le bouton Laser (une touche qui ne fait que couper les lasers), chaque scène, chaque cue, le temps de fondu d'une scène (dans son inspecteur). Le menu s'ouvre au relâché du bouton, même si la souris a un peu bougé. Devant le nom d'un réglage assigné, un piano : son survol dit sur quel contrôle il est.
- Un fader qui tremble sur place n'est pas pris pour un geste. Un bouton qui envoie un « control change » s'apprend quand tu le relâches.
- Un même contrôle peut piloter plusieurs réglages ; un réglage n'a qu'un contrôle. Réassigner un réglage le déplace, et la barre d'état dit d'où vers où, et ce que le contrôle pilote aussi.
- **Liste de contrôle** (panneau du bas) : chaque assignation, son contrôleur, son message, son effet (modifiable) et une corbeille. « Importer les assignations d'un autre show… » reprend celles d'un fichier de show (pas en Live) ; ce que ce show n'a pas est laissé de côté et compté. Une scène ou une cue est retrouvée par son nom, jamais par son numéro : s'il n'y en a aucune de ce nom ici (ou plusieurs), son assignation n'est pas reprise et la barre d'état dit laquelle.
- Les assignations, le profil et l'interrupteur de chaque contrôleur sont enregistrés dans le show. Les anciennes assignations (« CC 20 ») deviennent ce contrôle sur n'importe quel contrôleur, canal 1. Sauf le master et le noir : sur « tout contrôleur », le CC 7 de n'importe quel clavier les bougerait. L'ancien master par défaut (« CC 7 ») n'est donc pas repris, et un avertissement le dit à l'ouverture : réassigne-le à ton contrôleur.
- Une assignation ou un réglage de contrôleur illisible dans un fichier abîmé est laissé de côté, avec un avertissement ; le reste est repris.

### Ce que fait chaque contrôle

| Contrôle | Par défaut | Autres choix |
|---|---|---|
| Fader ou bouton rotatif | **Prise au passage** : il n'agit qu'une fois passé par la valeur actuelle | Direct |
| Fader motorisé, bouton à anneau | **Direct** : softlight le met en place lui-même | — |
| Encodeur sans fin | **Relatif**, plus vite quand tu tournes vite ; le codage est deviné | Les trois codages |
| Pad ou bouton sur un réglage | **Bascule** | Flash : allumé tant que tu appuies |
| Pad ou bouton sur une scène, une cue, Go, Tap | **Déclenche** | — |
| Noir, vidéo | **Bascule** | Flash |

- Un réglage piloté au contrôleur compte comme réglé à la main : il passe devant les cues et la scène (pastille « À la main » dans l'inspecteur), jusqu'à ce que tu lances une scène, ou « Revenir à la scène ». Comme ce que tu règles dans l'inspecteur (voir « Réglé à la main »).
- **Flash** : relâché, tout redevient exactement comme avant l'appui : la valeur de la cue ou de la scène revient, ou celle que tenait un fader ; jamais un 0 posé par-dessus. Un noir en flash rend le noir tel qu'il était.
- **Bascule** : le deuxième appui rend ce qu'il y avait avant le premier quand c'est du côté demandé (80 % éteint puis rallumé : 80 %, pas 100 %). Sinon il tient le côté demandé : « éteint » reste éteint même si une cue allumée a démarré dessous entre-temps.
- Rien n'est rendu si autre chose a changé le réglage entre-temps (une scène lancée, un autre contrôle, la souris) : le plus récent gagne.
- Un bouton tenu est relâché tout seul si son contrôleur est débranché, décoché, change de profil ou tombe en panne, si tu choisis « Assigner au MIDI » pour assigner, ou si son assignation est supprimée : un flash ne reste jamais allumé.
- Le MIDI agit aussi quand la fenêtre est cachée ou derrière un autre programme.

### Le retour

- Chaque contrôle montre la valeur qui sort : changement de scène, timeline, cue, souris. Un fader motorisé que tu touches, ou que tu as bougé depuis moins de 300 ms, n'est pas contrarié. Les écrans des tranches Mackie affichent le nom de ce que pilote chaque fader.
- Un fader ou un anneau reçoit la valeur sans les effets au tempo : un fader motorisé ne suit pas une sinusoïde.
- Un fader motorisé sans détection du toucher, envoyé à une nouvelle valeur, dit où il passe en chemin : pendant 0,6 s ces positions ne sont pas prises pour ta main. Une main qui le tire dans l'autre sens, ou après, reprend la main tout de suite.
- Pads de scène et de cue : éteint s'il n'y a rien, une couleur « disponible », une autre « en cours », qui clignote pendant un fondu. Sur une LED d'une seule couleur, « disponible » reste éteint.
- Au branchement, à l'ouverture d'un show et au passage Édition / Live, tout le contrôleur est remis à jour. Ce qui ne pilote rien est éteint (et un fader motorisé redescend). Un contrôleur qu'il faut d'abord passer dans un mode (Launchpad, APC40, X-Touch Mini) reçoit ce message, puis le reste 0,2 s plus tard, le temps qu'il change de mode ; si le message n'a pas pu partir, il est renvoyé.

## Manettes

Une manette de jeu pilote les lyres : PlayStation 5 (DualSense) et PlayStation 4 (DualShock 4), en USB ou en Bluetooth, manettes Xbox et manettes génériques, plusieurs à la fois, sous Windows et sur Mac.

### Brancher

- Branche la manette en USB, ou associe-la en Bluetooth (DualSense : maintenir **Create** et **PS** jusqu'à ce que la barre clignote, puis l'associer dans les réglages Bluetooth). Elle apparaît en une seconde dans la vue **Interfaces**, section **Manettes**, avec son nom, un voyant qui s'allume quand elle bouge, et l'image de ses sticks, gâchettes et boutons en direct : c'est là que tu vérifies qu'elle répond.
- « lue par le système » : la manette passe par Windows ou macOS (manettes Xbox et génériques). « lue en direct (HID) » : une manette Sony est lue par softlight lui-même, bouton par bouton, ce qui marche même quand le système la montre mal.
- Débranchée, éteinte ou hors de portée, la barre d'état le dit (« Manette débranchée ») et tout ce que ses boutons tenaient est relâché (un flash s'éteint). Rebranchée, elle reprend toute seule.
- **Utilisée** : décochée, la manette ne fait plus rien dans ce show.
- DS4Windows, DSX ou Steam peuvent cacher la manette Sony (HidHide) et montrer à sa place une manette Xbox virtuelle : softlight voit alors cette manette Xbox, et tout marche pareil (les boutons portent les noms Xbox : A = croix, B = rond, X = carré, Y = triangle). Si la manette n'apparaît pas du tout, ferme ces logiciels.
- Les manettes agissent aussi quand la fenêtre est cachée ou derrière un autre programme.

### Ce que fait chaque partie (préréglage « Lyres »)

| Sur la manette | Ce que ça fait |
|---|---|
| Stick gauche | Pan et tilt des lyres sélectionnées. Plus tu pousses, plus elles vont vite ; lâché, elles restent où elles sont. Vers le haut : le faisceau monte (tilt vers 0) |
| Stick droit | Pareil, 10 fois plus fin, pour viser |
| L2 / R2 (LT / RT) | Intensité de la sélection − / +, plus vite quand la gâchette est enfoncée à fond |
| Create (Share, View) tenu + L2 / R2 | Zoom − / + |
| Flèches gauche / droite | Couleur précédente / suivante |
| Flèches haut / bas | Gobo précédent / suivant |
| Croix (A) | Go : scène suivante |
| Rond (B) | Flash : la sélection à fond tant que tu appuies ; relâché, tout revient comme avant |
| Carré (X) | Scène précédente |
| Triangle (Y) | Tap tempo |
| L1 / R1 (LB / RB) | Groupe précédent / suivant (la barre d'état dit lequel) |
| Create tenu + L1 / R1 | Projecteur précédent / suivant dans le groupe |
| Options (Menu) | Revenir à la scène, pour la sélection |
| PS (Xbox) | Noir, marche / arrêt. Attention : Steam ou la Game Bar de Windows peuvent aussi réagir à ce bouton ; les fermer pendant un show |
| L3, R3, pavé tactile, micro | Rien (à toi de les donner) |

- **Vitesse des sticks** : stick gauche à fond, la moitié de la vitesse du moteur le plus lent de la sélection (section « Vitesse des moteurs ») ; la course du stick est progressive (à mi-course, le quart de la vitesse). Les lyres ne vont donc jamais plus vite que leur moteur, et gardent leur écart comme avec le joystick. Les petits mouvements du stick au repos (zone morte) sont ignorés.
- **Couleurs** : une lyre à roue de couleurs passe d'un filtre à l'autre, avec les noms de son fichier GDTF (« Rouge », « Vert »…, dits dans la barre d'état) ; une roue sans noms avance par huitièmes. Une lyre à LED (rouge, vert, bleu, blanc) passe d'une pastille de l'inspecteur à la suivante. Après la dernière, la première revient.
- **Gobos** : les gobos nommés de la roue (« Ouvert », « Gobo 1 »…), dans la fonction où elle est (les gobos fixes, ou les gobos qui tremblent si elle y est).
- **Mode invité** (menu du tempo, section Préférences) : à cocher avant de prêter la manette. L'invité joue librement, mais ne peut ni mettre ni lever le noir (bouton PS, ou un bouton assigné au noir). Après chaque appui, l'enchaînement auto attend le délai choisi (30 s par défaut), puis reprend seul. Le mode invité est mémorisé : il reste d'un lancement à l'autre, et quand on ouvre un autre show. Le délai de reprise est lui aussi conservé.
- Tout ce que fait la manette compte comme réglé à la main : il passe devant les cues, jusqu'à la prochaine scène ou « Revenir à la scène ». Comme un contrôleur MIDI, ce n'est pas une étape de Ctrl+Z.

### Changer les assignations

- Vue Interfaces > Manettes > **Assignations des manettes** : chaque bouton, stick et gâchette, avec un menu de ce qu'il peut faire. Le titre dit « Lyres (modifié) » dès que tu changes quelque chose ; **Revenir au préréglage « Lyres »** remet tout comme à l'origine. Les assignations sont les mêmes pour toutes les manettes, et sont enregistrées dans le show (seulement si elles diffèrent du préréglage). Ctrl+Z défait un changement.
- **Assigner un réglage** : clic droit sur un réglage de l'inspecteur, **Assigner au MIDI** (comme pour le MIDI), puis appuie sur un bouton ou enfonce une gâchette : le premier contrôle touché, MIDI ou manette, prend le réglage, et la barre d'état dit ce qu'il remplace. Un bouton sur un réglage bascule (comme un bouton MIDI), sur une scène, une cue, Go ou le Tap il déclenche ; une gâchette sur un réglage le suit (à moitié enfoncée : 50 %). Les sticks ne s'assignent pas : ils tournent les lyres. Le survol du nom du réglage, ou son clic droit, dit sur quel bouton de la manette il est.
- Pas de vibration ni de couleur de la barre lumineuse pour l'instant.

## Télécommande sur téléphone

Un téléphone ou une tablette du même Wi-Fi joue le show depuis son navigateur (Android, iPhone, iPad). Rien à installer, pas besoin d'Internet : la page est dans softlight.

### Brancher un téléphone

1. Menu ☰ > **Télécommande sur téléphone…**, coche **Télécommande allumée**. Elle est éteinte tant que tu ne l'as pas cochée ; ton choix est gardé d'un lancement à l'autre.
2. Sur le téléphone, vise le carré (QR code) avec l'appareil photo, ou tape l'adresse affichée. S'il y a plusieurs réseaux sur l'ordinateur et que la page ne s'ouvre pas, choisis-en un autre dans la liste.
3. Tape le code à 6 chiffres. Il ne sert qu'une fois : le suivant est différent. Après 5 codes faux, il faut attendre 30 secondes.
4. C'est fini : ce téléphone est reconnu les fois suivantes, sans code. **Retirer** dans la même fenêtre l'oublie.

Si la page ne s'ouvre pas du tout, le pare-feu de l'ordinateur bloque sans doute le port (8765). Sous CachyOS : `sudo ufw allow 8765/tcp`. Sous Windows, réponds « Autoriser » à la question du pare-feu, pour les réseaux privés.

### Ce que fait la page

- **Toujours visibles** : le tempo (toucher = Tap), l'enchaînement auto (avec la même question qu'à l'écran avant de le lancer), le **Noir**, le master, la scène précédente et **GO** (avec le nom de la scène qui vient). Tant que les lasers sont allumés, un bandeau orange propose **Couper les lasers** (jamais de les rallumer).
- **Jouer** : les scènes et les cues de chaque banque, avec leurs couleurs. Ce qui joue est allumé. Une cue tenue (bord en pointillés) joue tant que le doigt est dessus.
- **Lumières** : choisis « Tout » ou un groupe, puis l'intensité, une couleur, une palette du show. Le grand carré tourne les lyres comme un pavé tactile : elles suivent le doigt et s'arrêtent avec lui (« Mouvement fin » : dix fois plus doux). **Revenir à la scène** rend la main. Ce choix de projecteurs est celui du téléphone : la sélection à l'écran de l'ordinateur ne bouge pas.
- Comme la manette : tout ce que règle le téléphone compte comme réglé à la main (devant les cues, derrière le noir et le master), et ce n'est pas une étape de Ctrl+Z.
- Un téléphone qui part (écran éteint, Wi-Fi perdu) lâche ses cues tenues en 4 secondes au plus. Il se reconnecte tout seul.
- **Invité** : coche-la pour un téléphone prêté. Il joue les scènes, les cues et les lumières, mais n'a ni le noir, ni le master, ni l'enchaînement auto, ni la coupure des lasers ; l'auto reprend après le délai du mode invité.

Tant que la télécommande est allumée, softlight annonce le nom de l'ordinateur sur le réseau local (jamais le code), pour que l'appli Android le trouve toute seule. Rien ne change pour le navigateur.

### L'appli Android (facultative, pas encore essayée sur un téléphone)

Elle affiche la même page, avec en plus : softlight trouvé tout seul sur le Wi-Fi, le code gardé même quand l'adresse de l'ordinateur change, le plein écran, et le téléphone qui ne s'éteint pas. Android 8 ou plus récent. Elle rouvre le dernier ordinateur utilisé ; « Retour » montre la liste. Si rien n'apparaît (certains Wi-Fi bloquent la recherche), tape l'adresse affichée par softlight.

La liaison n'est pas chiffrée et softlight ne répond qu'aux adresses d'un réseau local. Sur un Wi-Fi ouvert au public, éteins la télécommande ou utilise un réseau à toi (le partage de connexion d'un téléphone suffit).

## Lien OSC : MadMapper et autres ordinateurs

softlight partage par le réseau (OSC) le tempo, le premier temps de la mesure, les scènes lancées et la couleur donnée à la main, avec MadMapper ou un autre ordinateur qui a softlight, dans les deux sens.

### Brancher

1. Menu ☰ > **Lien OSC : MadMapper, autres PC…**, coche **Lien OSC allumé**. Il est éteint tant que tu ne l'as pas coché ; tes choix sont gardés d'un lancement à l'autre. Ce sont des réglages de cet ordinateur, pas du show.
2. **Écoute sur le port** : 8011 au départ, là où MadMapper renvoie ce qui change. Pour le changer, éteins d'abord le lien. S'il est déjà pris (un autre programme, ou un second softlight), la fenêtre le dit en rouge.
3. **Envoie à** : l'adresse de l'autre ordinateur, puis son port.
   - MadMapper sur le même ordinateur : 127.0.0.1, port 8010.
   - Un autre softlight : son adresse (192.168.1.20 par exemple) et le port qu'il écoute (8011).
   - Une adresse qui finit par .255 (192.168.1.255) envoie à tous les ordinateurs du réseau.
4. **Qui mène** :
   - **softlight** (au départ) : il envoie ce qui se passe ici ; ce qui arrive ne change rien.
   - **l'autre** : softlight suit ce qui arrive et n'envoie rien.
   - **les deux** : chacun envoie et suit l'autre. Rien de ce qui arrive n'est renvoyé. Ce qui revient moins d'une seconde après avoir été envoyé (l'écho de MadMapper) est laissé de côté : les deux ne se relancent pas en boucle.
5. **Partagés** : coche ce qui passe (Tempo, Premier temps, Scènes, Couleur).

La fenêtre compte ce qui arrive et ce qui part, montre le dernier message suivi, et dit pourquoi un message a été laissé de côté (« Scène 12 reçue : le show en a 9 »).

L'IA peut aussi régler le lien, si tu l'as autorisée (section « Contrôle par IA ») : elle n'envoie qu'à une adresse du réseau local et ne change jamais le port écouté.

Si rien n'arrive, le pare-feu bloque sans doute le port (UDP) :
- Sous CachyOS : `sudo ufw allow 8011/udp`.
- Sous Windows : réponds « Autoriser » à la question du pare-feu, pour les réseaux privés.

### Ce qui passe

| Message | Envoyé quand | Reçu, ce que fait softlight |
|---|---|---|
| `/softlight/tempo` 120.0 | le tempo change (Tap, BPM tapé, son, horloge MIDI), 10 fois par seconde au plus. Quand softlight mène seul, il le redit toutes les 2 secondes, pour un programme lancé après lui | le tempo est réglé. Il est laissé de côté tant que le tempo suit le son de cet ordinateur ou une horloge MIDI |
| `/softlight/downbeat` | un Tap place le premier temps de la mesure | le premier temps est placé au moment où le message arrive ; le tempo ne bouge pas |
| `/softlight/scene` 3 | une scène est lancée, quelle que soit la façon (clic, Go, enchaînement auto, timeline, MIDI, téléphone, manette, IA) | la scène 3 est lancée (la troisième de la liste des scènes). `/softlight/scene/3` marche aussi, pour un bouton : 0, envoyé au relâché, ne relance rien |
| `/softlight/color` 1.0 0.5 0.0 | une couleur est donnée à la main (palettes, inspecteur, téléphone, manette, MIDI) | tous les projecteurs qui prennent une couleur la prennent, réglée à la main jusqu'à la scène suivante, comme « Tout » sur le téléphone |

- Le tempo va de 20 à 300, les scènes se comptent à partir de 1, la couleur est faite de trois nombres de 0 à 1 (ou de 0 à 255).
- Tout autre message, ou une valeur hors de ces bornes, est ignoré : un paquet égaré ne change jamais le show.
- Rien de ce qui arrive n'est une étape de Ctrl+Z, et le noir d'urgence reste tel qu'il est.
- La liaison n'est pas protégée : n'importe quel ordinateur du réseau peut envoyer. Sur un réseau ouvert au public, éteins le lien.

### Avec MadMapper

Tout est sur une page à donner à un collègue : [fiche-madmapper.md](fiche-madmapper.md). MadMapper écoute sur le port 8010 ou 8000 selon les versions et renvoie sur le port 8011 : regarde dans ses préférences, « OSC / MIDI ». Pas encore essayé avec un vrai MadMapper.

- **MadMapper suit softlight** : dans MadMapper, crée un contrôle OSC pour chaque message de softlight et relie-le au réglage voulu. Par exemple `/softlight/tempo` au BPM, `/softlight/color` à la couleur d'un matériau, `/softlight/scene` au choix de la scène. Le plus simple est l'apprentissage de MadMapper, pendant que softlight envoie (lance une scène, tape le tempo).
- **softlight suit MadMapper** : coche le renvoi (« Handle Feedback ») sur ces contrôles. MadMapper envoie alors leurs changements à son port de renvoi (8011), là où softlight écoute. Seuls les contrôles créés à la main renvoient.
- **Plages** : softlight envoie le tempo en BPM (20 à 300) et chaque couleur de 0 à 1 ; règle les plages des contrôles de MadMapper pareil.

## Banques de scènes et de cues

Le panneau du bas : un seul tableau, 10 colonnes et autant de lignes que tu veux, où **scènes et cues se mélangent** comme tu veux. Une scène a un trait orange à gauche et un petit clap.

- **Un clic lance.** Une scène à la fois, où qu'elle soit ; une scène et une cue ne s'arrêtent jamais l'une l'autre, même dans la même colonne. Pour les cues : une seule par colonne, celle que tu lances remplace celle qui jouait dans la même colonne ; des colonnes différentes jouent ensemble. Un second clic sur une cue l'arrête. C'est pareil au contrôleur MIDI, à la manette, dans la palette (Ctrl+K) et pour l'IA. La cue remplacée ne revient pas toute seule.
- Une case qui joue est entourée de blanc. Petits signes : une onde (elle a une timeline), une main (cue tenue), une avance (hors de l'enchaînement auto), un point orange (scène modifiée depuis son enregistrement).
- **Ranger** : glisse une case sur une autre place (les deux s'échangent si elle est prise). Des cases vides peuvent rester entre deux. Pas en Live : un clic qui glisse ne déplace rien.
- **Clic droit** : la case s'ouvre dans l'inspecteur (nom, **couleur**, banque, réglages), avec « Voir sa timeline » et l'assignation MIDI. Sans couleur choisie, une cue prend celle de sa colonne. Clic droit sur une case vide : « Nouvelle scène ici » ou « Nouvelle cue ici ».
- **Banques | Timeline** : la timeline prend la place du tableau. Un double-clic sur une case y va directement (attention : il la lance aussi).
- **Banque** (en haut à gauche) : changer de banque, la renommer, la supprimer quand elle est vide ; **+** en ajoute une. Changer de banque ne lance et ne coupe rien : le menu marque d'un ▶ celles où quelque chose joue. Deux cues de banques différentes jouent ensemble, même si elles sont dans la même colonne.
- **Go** (G) et l'**enchaînement auto** restent dans la banque de la scène qui joue. L'ordre est celui de la lecture : ligne par ligne, de gauche à droite. Les touches 1 à 9 lancent les scènes de la banque affichée, dans le même ordre.
- **Nouvelle scène** se met sous la dernière scène de la banque affichée ; **Nouvelle cue** dans la première case libre, ligne par ligne.
- **Un ancien show** s'ouvre avec tout dans une première banque : les scènes dans la première colonne, chaque cue dans sa propre colonne (il peut y en avoir plus de 10) : il joue comme avant. Mets deux cues dans la même colonne si tu veux que l'une remplace l'autre.
- Ranger, colorer, ajouter ou supprimer une banque se défait avec Ctrl+Z.

## Cues tenues

- Une cue peut se déclencher de deux façons : **Bascule** (par défaut : un appui lance ou arrête) ou **Tenue** (joue tant qu'on appuie, s'arrête au relâché).
- Dans l'inspecteur de la cue, choisis le déclenchement. Une petite main sur sa case le montre.
- Une cue tenue se lance au clic-enfoncé sur sa case, au bouton de manette, ou au bouton MIDI (appui = 127). Elle s'arrête au relâché du clic, au relâché du bouton, ou à la note MIDI 0.
- Au clavier et depuis la palette, une cue tenue se comporte comme une bascule : un appui la lance, l'appui suivant l'arrête (softlight ne lit pas le relâché d'une touche).
- Si la manette ou le contrôleur MIDI est débranché pendant qu'on tient une cue, elle s'arrête. À la souris, elle s'arrête au relâché du clic, même si la souris a quitté la case.
- En mode invité, les cues tenues sont permises comme n'importe quel autre lancement de cue.
- Une cue tenue reste une cue au niveau de priorité 3 : elle passe après ce que tu règles à la main et après le noir d'urgence.

## Grandes timelines

Une grande timeline par morceau : la ligne de temps de toute la chanson, sur laquelle tu poses des scènes, des cues et des vidéos, et où tu dessines des courbes. À ne pas confondre avec la petite timeline **dans** une scène ou une cue. Onglet **Grandes timelines** du panneau du bas.

**Créer et régler**

- **+** ajoute une timeline ; le menu à son nom sert à choisir, renommer, dupliquer, supprimer. Il y en a autant que tu veux dans le show.
- **Son horloge** : « Suit le tempo » (la ligne est en mesures, et suit le BPM quand il change), « Secondes », ou « Timecode ». Changer d'horloge garde chaque chose à son moment.
- **Avec un morceau** : en « Secondes », « Choisir un morceau… » (mp3, wav, flac, ogg, m4a…). La timeline prend sa durée, dessine sa forme d'onde, et le joue quand elle joue. Plus rapide encore : **glisse un ou plusieurs fichiers son sur la fenêtre**, chacun devient une timeline à son nom. Le fichier reste où il est : si tu changes d'ordinateur, prends-le avec toi (softlight dit à l'ouverture quels fichiers manquent, et la timeline joue sans son).
- **Sa durée** : glisse le nombre ou double-clique pour le taper (en mesures, ou « 3:25 »).
- **À la fin** : s'arrêter (elle reste sur son dernier état jusqu'à ce que tu l'arrêtes ou que tu lances une scène), « Go » (lancer la scène suivante, voir plus bas), passer à la timeline suivante de la liste, ou recommencer.

**Enchaîner un concert avec Go**

- Le bouton « Lancée à la main » choisit la **scène qui lance la timeline** : « Lancée par « Intro » ». Lancer cette scène (clic, Go, MIDI, manette, téléphone, enchaînement auto) fait partir la timeline avec elle. « Nouvelle scène à son nom » en crée une, avec la lumière de maintenant.
- L'inverse se règle aussi depuis la scène : « Grande timeline » dans l'inspecteur. Sa case porte un petit signe de courbe.
- Une scène par morceau, dans l'ordre de la banque : **Go** passe au morceau suivant, et la timeline d'avant s'en va avec le fondu de la scène.
- Avec « À la fin : Go », les morceaux s'enchaînent seuls. Après la dernière scène de la banque, rien ne recommence tout seul.
- Les scènes que la timeline joue elle-même ne changent pas l'ordre : Go part toujours de la scène qui l'a lancée.
- Une timeline lancée à la main (bouton Lecture) reste en place quand tu lances des scènes par-dessus.

**Enregistrer ce que tu joues**

- Le **bouton rouge**, en Édition. La timeline part de la tête de lecture, avec son morceau si elle en a un, et tu joues : scènes, cues, médias posés sur une surface, réglages bougés à la main (souris, MIDI, manette, téléphone).
- Un deuxième clic sur le bouton rouge finit : les scènes, les cues et les vidéos deviennent des blocs, les réglages des courbes. **Ctrl+Z enlève tout d'un coup.**
- Rien n'est effacé : les nouveaux blocs vont sur une piste libre. Une courbe rejouée ne remplace que la partie rejouée. Tu peux donc enregistrer en plusieurs passes : les scènes d'abord, les couleurs ensuite.
- Les réglages enregistrés sont relâchés à la fin, pour que tu voies leur courbe jouer.
- L'enregistrement finit aussi tout seul à la fin de la timeline, quand elle s'arrête, ou quand la tête de lecture saute.

**Suivre le timecode d'une autre machine** (table de mixage, lecteur, autre console)

- Horloge « Timecode », puis le bouton à côté : **MIDI** (MTC), **réseau** (Art-Net) ou **entrée son** (LTC, le timecode en son, sur l'entrée de ton choix). Le menu affiche ce qui est reçu, en vert quand ça tourne.
- **La timeline commence à** : le timecode de son début, tapé (« 1:00:00 ») ou pris au vol avec « Commencer au timecode reçu maintenant ».
- Appuie sur Lecture : elle attend le timecode, puis va partout où il va, en avant comme en arrière. S'il s'arrête, elle reste où elle est, rien ne s'éteint. S'il avance de travers, elle rattrape doucement, ou saute au-delà d'un cinquième de seconde.
- « À la fin : timeline suivante » fonctionne : chaque morceau garde son propre début.

**Poser des choses**

- **Clic droit sur une piste** (ou « Ajouter à… », à l'endroit de la tête de lecture) : une scène, une cue, une vidéo ou une image sur une surface, un marqueur. Un média se glisse aussi depuis la médiathèque : il va sur la surface sélectionnée.
- Un bloc se glisse le long du temps et d'une piste à l'autre, s'étire par ses bords, et s'accroche à la grille et aux autres blocs (l'aimant du haut coupe l'accroche).
- **Une scène** se lance au début de son bloc, avec son fondu, et continue après lui jusqu'à la suivante (le trait fin). **Une cue** est tenue du début à la fin de son bloc. **Une vidéo** joue sur sa surface du début à la fin de son bloc, puis la surface revient à ce que dit la scène.
- **Animer un réglage** ajoute une courbe pour ce qui est choisi (surface, projecteurs, média) : double-clic pour une clé, glisse-la. Clic droit sur une clé : **taper sa valeur**, ou l'effacer. Clic droit sur la courbe : ses options.
- **Déplacer une surface ou un tube** : « Gauche-droite », « Haut-bas », « Taille » et « Angle », en haut du même menu. Les valeurs partent de sa place sur le plan (le trait gris au milieu de la courbe) : 0 m, 100 %, 0°. 360° font un tour, 720° deux tours. La sortie vidéo et les pixels des tubes suivent. Sa place sur le plan ne change pas : timeline arrêtée, tout y revient, et une correction de calage vaut toujours pour tout le show. En Édition, les poignées restent à la place du plan.
- **Marqueurs** : « Refrain », « Drop »… Un clic dessus y va ; clic droit pour le renommer ou l'enlever.
- Ctrl + molette pour zoomer, molette pour se déplacer, clic ou glissé sur la règle pour déplacer la tête de lecture. Ctrl+Z annule.

**Jouer**

- Lecture, pause, retour au début, arrêt. **En Live on peut jouer, rien modifier.** Clic droit sur Lecture ou Arrêter : l'assigner à une touche MIDI. Dans la palette (Ctrl+K) : « Lancer la grande timeline… », pause / reprendre, arrêter.
- **Le morceau** s'entend même si « Son des vidéos » est décoché et même au noir. Son volume est dans le menu à son nom ; le volume général et la sortie sont dans le menu du haut-parleur, en haut. Il faut `ffmpeg`.
- Sur le tempo, elle attend le premier temps de la mesure pour partir, et suit le Tap.
- **Qui gagne** : le noir et le master, puis ta main, puis les cues, puis la grande timeline, puis la scène. Tu peux donc lancer une cue ou bouger un curseur par-dessus sans l'arrêter.
- Une scène lancée à la main pendant qu'elle joue reste jusqu'au prochain bloc de scène.
- En **pause**, tout reste en place et ses vidéos s'arrêtent sur l'image. **Arrêtée**, ses courbes et ses vidéos s'effacent en une seconde vers la scène, et ses cues s'arrêtent.
- L'**enchaînement auto** attend tant qu'une timeline est là, puis reprend.

## Tempo

- **Tap** (bouton du haut, touche **T**, ou un pad MIDI) : le tempo est la moyenne de tes 8 derniers appuis. Une pause de plus de 2 s recommence ; un appui très décalé est ignoré ; s'il était juste un temps manqué, l'appui suivant reprend au même tempo sans perdre la moyenne ; deux appuis décalés qui s'accordent sur un autre tempo en font un nouveau. Le dernier appui cale le premier temps de la mesure : les effets suivent, les timelines en cours ne sautent pas.
- Le BPM se tape dans son champ (clic), ou se règle en glissant : de 20 à 300.
- **÷2 et ×2** (à côté du BPM) : le tempo deux fois plus lent ou plus rapide, sans déplacer le début de la mesure ni faire sauter les timelines.
- **Suivre le son** (menu à côté du BPM : « Son du PC » ou « Entrée son ») : une fois calé, softlight ne passe jamais seul au double ni à la moitié du tempo. S'il s'est calé sur le mauvais des deux, clique ÷2 ou ×2 : il garde ton choix, et continue de suivre si le DJ change un peu la vitesse. Un morceau à un tout autre tempo est suivi comme avant.
- **Suivre l'horloge MIDI** (vue Interfaces, section MIDI) : le tempo suit une table de mixage ou un séquenceur. Le Tap ne cale alors que le premier temps ; il reprend le tempo dès que l'horloge s'arrête.
- **Suivre un autre programme** (menu ☰ > Lien OSC, « Qui mène » : l'autre, ou les deux) : le tempo et le premier temps reçus de MadMapper ou d'un autre softlight sont pris, sauf tant que le tempo suit le son de cet ordinateur ou une horloge MIDI (section « Lien OSC »).

## Réglé à la main

La règle de priorité du cahier des charges (4.9) : ce que tu règles à la main passe devant les cues et la timeline de la scène, jusqu'à ce que tu le relâches.

- À la main, c'est un contrôleur MIDI, ou un geste dans l'inspecteur : un curseur, une pastille de couleur, le pixel mapping, une liste, un interrupteur, un effet au tempo, la lecture d'une vidéo (vitesse, mode, entrée, sortie…), l'opacité ou l'image étalée du panneau d'un groupe. La pastille de la ligne dit « À la main ». Ce que joue une surface (son média et ses effets, choisis, glissés ou donnés à un groupe) n'est pas tenu : une cue qui amène une autre vidéo ou un logo passe toujours par-dessus.
- Relâcher : lancer une scène (ou Go), ou **Revenir à la scène** : dans l'en-tête des projecteurs, sous les réglages d'une surface, d'un média et d'un groupe, dans le clic droit d'un projecteur, ou dans la palette (avec les projecteurs affichés et rien de sélectionné, tous les projecteurs) ; ou **Tout relâcher** dans le panneau Palettes. Le réglage reprend la valeur de la scène, et les cues repassent devant.
- **Animer un réglage** dans une timeline relâche ce réglage : l'animation se voit tout de suite.
- Lancer une cue dont des réglages sont tenus à la main : la barre d'état le dit (« Cue « Flash » : 2 réglage(s) tenu(s) à la main passent devant elle »).
- « Mettre à jour la scène » et « Nouvelle cue avec ces réglages » enregistrent les valeurs, sans relâcher.

## Annuler et refaire

- **Ctrl+Z** annule, **Ctrl+Y** ou **Ctrl+Maj+Z** refait (⌘ sur Mac). Aussi dans le menu ☰, qui dit ce qui sera annulé : « Annuler : Déplacer la surface », « Refaire : Intensité »… La barre d'état dit ce qui a été fait.
- Une seule liste pour tout le show : le plan, les surfaces et leurs découpes, les médias et leurs réglages (lecture des vidéos comprise), les effets, les scènes, les cues, les timelines, les groupes, les sorties et leur calage, l'écran de chaque sortie, le patch, les assignations MIDI faites ou retirées dans la liste de contrôle, les notes, la taille du plateau, et les réglages de l'inspecteur. La vue Patch n'a plus de boutons à elle.
- Un geste est une seule étape : un glisser de coin, un glisser de curseur, un nom tapé (validé quand tu quittes le champ, ou dès que tu appuies ailleurs), un ajout de projecteurs, un appui long sur une flèche. Garder Ctrl+Z enfoncé n'annule qu'une étape.
- Ne sont pas des étapes : ce que fait un contrôleur (un Flash relâché, un Toggle, un fader, un temps de fondu), une assignation MIDI apprise en bougeant un contrôle, une copie « Convertir en HAP » qui arrive dans la bibliothèque. Ils ne vident pas non plus ce qui peut être refait.
- 200 étapes au plus. La liste repart à zéro quand tu ouvres un autre show (ouvrir n'est pas une étape).
- **Ce qui se joue ne s'annule pas** et ne bouge pas quand tu annules : lancer une scène, une cue, Go, le master, le noir, le tempo, les fondus en cours, ce que tient un contrôleur, l'instant où en est chaque vidéo. Si tu lances une scène, ce que tu avais changé dans les réglages avant ne revient plus par Ctrl+Z (ce serait un saut de lumière) ; le reste (une surface déplacée, une scène enregistrée…) s'annule toujours. Un réglage qu'un contrôleur a bougé depuis reste où le contrôleur l'a mis.
- Ctrl+Z ne coupe jamais ce qui joue : annuler la création d'une cue qui joue, d'une scène qui joue son animation, ou d'un média qui passe sur une surface, est refusé, avec une ligne dans la barre d'état. Arrête-la d'abord.
- Annuler « Enregistrer la scène » rend la main à la scène qui jouait avant (Go repart d'elle), quand elle n'a pas d'animation.
- En Live, Ctrl+Z ne touche jamais à ce qui sort pendant le show. Il refuse, avec une ligne dans la barre d'état qui dit de repasser en Édition (touche E) :
  - ce qui touche au plan ou au patch : formes, positions, calage, taille du plateau, sorties ou projecteurs ajoutés ou supprimés ;
  - l'écran d'une sortie (fenêtre, aperçu, écran) et « Sortie active » : Ctrl+Z n'ouvre ni ne ferme jamais la fenêtre d'un vidéoprojecteur pendant le show ;
  - les destinations DMX (vue Interfaces) : le DMX n'est jamais réorienté pendant le show ;
  - les réglages ou l'animation de la scène qui joue, ou d'une cue qui joue : la lumière changerait d'un coup. Arrête la cue, ou lance une autre scène, et c'est permis.
  Les noms, les cadenas, les groupes, les notes, les autres scènes et cues s'annulent en Live. En Édition, tout s'annule.
- Dans un champ de texte, Ctrl+Z est celui du champ. Pendant un dessin point par point, Ctrl+Z enlève le dernier point.
- Une sortie revient sur son écran, retrouvé par son nom ; s'il n'est pas branché, ou si une autre sortie l'a pris entre-temps, elle l'attend en aperçu, et la barre d'état le dit. Les autres sorties ne bougent jamais.
- Un média ajouté (glissé dans la fenêtre, variante) s'enlève ; si d'autres médias sont arrivés après lui entre-temps (un nouveau fichier dans `materiaux`), il reste, et la barre d'état le dit. Un matériau créé par « Nouveau matériau » est un fichier : il ne s'annule pas.

## Noir d'urgence

**Noir** (ou Ctrl+B, ⌘B sur Mac) coupe toutes les intensités immédiatement, lyres en place, et les lasers (voir « Lasers ») ; un deuxième appui rallume. Le raccourci marche pendant la saisie d'un nom, quand une question est ouverte, et depuis une fenêtre de sortie. Une seule exception : tant qu'une fenêtre de fichier du système est ouverte (« Ouvrir… », « Enregistrer sous… », fichier GDTF, import ou export SVG), softlight ne lit plus le clavier. C'est pourquoi ces fenêtres ne s'ouvrent pas en Live (voir « Enregistrer »).

## Clavier

- Les touches 1 à 9 lancent les scènes de la banque affichée, ligne par ligne, d'après la **place** de la touche : elles marchent aussi sur un clavier AZERTY, sans Maj.
- Suppr (et ⌫ sur Mac) supprime la surface choisie ; quand ce sont des projecteurs qui sont sélectionnés, sur le plan ou dans la vue Patch, il les supprime (plan et patch, après la question si elle est active : voir « Supprimer des projecteurs »). Dans la vue Patch, jamais une surface. Une touche gardée enfoncée ne compte qu'une fois. Jamais pendant la saisie d'un nom.
- Origine (fn + ← sur un MacBook) : « Tout voir », aussi pendant un dessin point par point.
- Ctrl+Z annule, Ctrl+Y (ou Ctrl+Maj+Z) refait : voir « Annuler et refaire ».
- T : Tap tempo. La touche M de l'essai (« simuler » une assignation MIDI) a disparu.

## Enregistrer

- Ctrl+S enregistre, Ctrl+Maj+S « enregistrer sous », Ctrl+O ouvre, Ctrl+N nouveau show. Un fichier `.softlight` déposé sur la fenêtre s'ouvre.
- **En Live, on ne peut pas changer de show** (depuis le 12 décembre 2026) : « Nouveau show » (Ctrl+N, juste à côté de Ctrl+B), « Ouvrir le show de démo » et un fichier `.softlight` déposé sur la fenêtre sont refusés, car ils coupent la lumière et la vidéo. Repasse en Édition (touche E) d'abord.
- **En Live, aucune fenêtre de fichier ne s'ouvre** (depuis le 16 novembre 2026). Tant qu'une telle fenêtre est ouverte, les sorties vidéo restent figées sur leur dernière image et Ctrl+B (noir) ne répond pas ; la lumière, elle, continue. softlight refuse donc en Live : « Ouvrir… », « Enregistrer sous… », « Enregistrer » pour un show qui n'a pas encore de fichier, le fichier GDTF, l'import et l'export SVG, l'import des assignations MIDI. La barre d'état dit : « Mode Live : repasse en Édition (touche E) pour changer de show, enregistrer sous, importer ou exporter un fichier. » Dans le menu ☰, les entrées de fichier sont grisées, sauf « Enregistrer ». **Ctrl+S sur un show déjà enregistré marche en Live**, et la copie de secours continue. Enregistre donc ton show une première fois avant de passer en Live.
- Les fenêtres de fichier s'ouvrent maintenant au-dessus de la fenêtre de softlight et lui restent attachées (pas encore vérifié à l'écran).
- Toutes les minutes, s'il y a des changements, une **copie de secours** est écrite à côté du show (`concert.softlight.secours`). Si softlight se ferme sans enregistrer, il la propose au lancement suivant.
- Fermer, ouvrir un autre show ou en commencer un nouveau avec des changements non enregistrés pose la question avant.
- Quitter sans passer par la question (⌘Q sur Mac, fermeture de session, arrêt de l'ordinateur) écrit tout de suite la copie de secours : rien n'est perdu, elle est proposée au lancement suivant.
- Fenêtre réduite ou cachée, le show continue : fondus, effets, DMX et copie de secours.
- **La lumière ne dépend plus de la vitesse de l'écran.** Les fondus, les effets et le DMX sont calculés par un fil à part, toutes les 20 ms, quand la fenêtre ne le fait pas elle-même : fenêtre lente (carte graphique faible), réduite ou cachée, ou retenue par un dialogue de fichier (« Ouvrir… », « Enregistrer sous… », fichier GDTF, import et export SVG). Pendant qu'un tel dialogue est ouvert (en Édition seulement : en Live il ne s'ouvre pas), la fenêtre et les sorties vidéo restent figées comme avant, mais la lumière continue de jouer. La fenêtre « Performances » le montre (ligne « Lecture »).
- softlight ne laisse plus de copie de secours inutile derrière un show que tu viens d'enregistrer (elle pouvait être écrite juste après l'enregistrement, et donner une question « récupérer ? » pour rien au lancement suivant).
- Enregistrer n'arrête plus la lumière pendant que le disque écrit (ni la copie de secours de chaque minute).
- Tout est dans le fichier : canevas, taille du plateau, scènes, cues, groupes, **notes** (panneau du bas), assignations MIDI, patch, destinations réseau et USB.
- Depuis le 15 novembre 2026, le canevas est au **format 3** (un seul onglet Lyres, taille du plateau). Un softlight plus ancien refuse un show enregistré par cette version, avec le message « canevas d'une version plus récente de softlight (format 3) : mets softlight à jour ». Il ne relit pas non plus sa copie de secours, et l'efface dès que tu enregistres ou fermes ce show. **Mets donc à jour le PC et le Mac ensemble.**
- Depuis le 25 novembre 2026, le patch est aussi au **format 3** (les pixels des barres LED). Tes anciens shows s'ouvrent et envoient exactement le même DMX qu'avant. Un softlight plus ancien refuse un show enregistré par cette version (« ce show vient d'une version plus récente de softlight (format 3) »).
- Depuis le 26 novembre 2026, le patch est au **format 4** (les fonctions, plages nommées et roues des fichiers GDTF, avec les images des gobos : le show reste complet sur une autre machine, sans le fichier GDTF) et le canevas au **format 5** (les palettes). Les anciens shows s'ouvrent et envoient le même DMX ; leurs types gardent leurs curseurs en pour cent. Un softlight plus ancien refuse un show enregistré par cette version : **mets à jour le PC et le Mac ensemble.**
- Depuis le 26 décembre 2026, le canevas est au **format 7** : tubes tournés et étirés, banques, enchaînement auto, cues tenues, boutons de la manette, lasers, caméras, volume du son des vidéos et grandes timelines. Un softlight plus ancien (dont les versions d'essai Windows du 20 décembre et Mac du 25 décembre) refuse un show enregistré par cette version, au lieu d'en effacer une partie sans rien dire : **mets à jour le PC et le Mac ensemble.** Les shows enregistrés avant s'ouvrent avec tout ce qu'ils contiennent.
- Depuis le 27 décembre 2026, le canevas est au **format 8** (les surfaces tournées à la main). La bêta du 26 décembre refuse un show enregistré par cette version : **mets tous tes ordinateurs à jour ensemble.** Les shows d'avant s'ouvrent ici avec tout ce qu'ils contiennent.
- Depuis le 31 décembre 2026, le canevas est au **format 9** (sorties et dessins laser). Les bêtas de décembre refusent un show enregistré par cette version : **mets tous tes ordinateurs à jour ensemble.** Les shows d'avant s'ouvrent ici avec tout ce qu'ils contiennent.
- Les shows plus anciens s'ouvrent normalement : spots et wash arrivent dans Lyres, avec leur profil, et le plateau fait 20 × 12 m.
- Un show abîmé ou modifié à la main est remis d'aplomb à l'ouverture (timeline trop longue, clé de timeline impossible, groupe absent, taille de plateau impossible, projecteur à une position impossible ramené à 0, profil inconnu lu comme spot hybride), et un message dit ce qui a été corrigé.

## Performances

Un clic sur le compteur **« N img/s »** de la barre d'état (ou « Performances » dans la palette, Ctrl+K) ouvre la fenêtre **Performances** :

- la **carte graphique** utilisée : son nom, son type (« dédiée », « intégrée », « virtuelle » ou « logicielle »), son langage (DirectX 12, Vulkan, Metal ou OpenGL) et son pilote, puis la liste des cartes trouvées. softlight prend toujours une vraie carte s'il y en a une : la plus rapide, et DirectX 12 (Metal sur Mac) avant Vulkan, puis OpenGL ;
- en **rouge**, « logicielle (le processeur dessine : très lent) » : aucune carte n'est utilisée, le processeur dessine tout et softlight tombe à quelques images par seconde, même avec un show vide. Il faut installer le pilote graphique du fabricant (Intel, AMD ou NVIDIA, depuis son site), redémarrer, puis relancer softlight. En **orange**, OpenGL : le pilote DirectX 12 ou Vulkan manque ou est trop ancien, le mettre à jour peut aider ;
- la taille de la fenêtre en pixels, le plafond d'images/s et la synchro verticale (sans déchirure) ;
- **« Premier plan : non »** quand une autre application a le clavier, et en orange un conseil si softlight a été ralenti à ce moment-là (voir « Garder softlight au premier plan » ci-dessous) ;
- le temps de chaque partie d'une image sur la dernière seconde (moyenne et maximum) : préparation, images des surfaces, panneaux, fichiers et DMX, fenêtres de sortie, total du programme, « dont verrou tenu » (le temps pendant lequel le fil de lecture doit attendre la fenêtre : quelques millisecondes), et **l'intervalle réel entre deux images**. Si le programme ne prend que quelques millisecondes et que l'intervalle est bien plus long, c'est la carte graphique qui ne suit pas, ou softlight qui n'est pas au premier plan ;
- la ligne **« Lecture »** : combien de fois par seconde la lumière a été calculée par la fenêtre et combien par le fil de lecture, et le **plus long écart** entre deux calculs. C'est là qu'on vérifie que la lumière reste fluide : un écart proche de 20 ms, même quand la fenêtre n'affiche que quelques images par seconde. Avec une fenêtre à 60 img/s, c'est elle qui calcule tout et le fil ne fait rien (« 0 par le fil de lecture ») : c'est normal. La ligne passe en orange à partir de 60 ms d'écart ;
- la ligne **« DMX »** : le nombre réel de calculs du DMX par seconde (fenêtre et fil ensemble), et l'état de la sortie (arrêtée, active, images par seconde envoyées sur le réseau) ;
- la ligne **« Surfaces : N dessinée(s), M gardée(s) »** : à la dernière image, combien de surfaces ont été recalculées par la carte graphique et combien ont gardé leur image. Une surface qui ne bouge pas (une image fixe, un matériau ou un effet sans mouvement comme « Couleur unie » ou « Inverser ») n'est calculée qu'une fois ; elle est recalculée dès que tu changes un de ses réglages. Une vidéo ou un matériau qui suit le tempo est dessiné à chaque image ;
- ce que le show contient : surfaces, projecteurs, sorties affichées, lecteurs vidéo.

**« Copier le rapport »** met tout cela en texte dans le presse-papiers, à coller dans un message.

### Plusieurs sorties : 60 img/s pour toutes

La fenêtre principale et les sorties vidéo tournent ensemble au plafond (60 img/s), avec 1, 2, 3 sorties ou plus, en synchro verticale : jamais d'image déchirée, et chaque image est montrée une fois. Mesuré sur un PC à carte NVIDIA RTX 3070 : 60 img/s avec 1, 2 et 3 sorties en fenêtres de test (0,4, 0,7 et 1,1 ms pour les afficher), et avec deux sorties en plein écran sur deux écrans 60 Hz. Les écrans n'ajoutent pas leurs attentes : softlight suit l'écran le plus lent. Avec un projecteur à 50 Hz dans l'installation, mets le plafond sur 50.

La lumière ne dépend plus des sorties vidéo : pendant qu'une sortie attend son écran, le fil de lecture continue de calculer le DMX. Même quand l'image se fige (carte graphique débordée, softlight en arrière-plan), la ligne « Lecture » garde un écart d'environ 20 ms.

### Garder softlight au premier plan

Certains pilotes graphiques ralentissent les programmes qui ne sont pas au premier plan, **toutes leurs fenêtres ensemble**. Avec une carte NVIDIA réglée sur 60 images par seconde en arrière-plan, dès que tu cliques dans une autre application, softlight tombe à 30 img/s avec 1 sortie, 20 avec 2, 15 avec 3 : sur les projecteurs, l'image saccade. C'est le pilote qui retient les images, softlight ne peut pas l'en empêcher. Il te le dit : le compteur d'images/s de la barre d'état passe en **orange**, avec « arrière-plan », et la fenêtre Performances garde l'explication.

Deux remèdes :

- pendant un spectacle, garde softlight au premier plan : un clic dans sa fenêtre suffit, tout repart à 60 img/s ;
- ou coupe cette limite, une fois pour toutes : Panneau de configuration NVIDIA > Gérer les paramètres 3D > « Fréquence d'images max. en arrière-plan » (Background Application Max Frame Rate) sur **Désactivé**. On peut le faire pour softlight seulement, dans l'onglet « Paramètres de programme ».

La lumière n'est pas touchée : elle garde son rythme, premier plan ou non.

Avant le 16 novembre 2026, la version release ouvrait une fenêtre de terminal pour chaque vidéo jouée (le lecteur `ffmpeg`). Ce terminal passait devant softlight, qui se retrouvait en arrière-plan sans que tu aies rien fait : c'est ce qui donnait 30, 20 et 15 img/s avec 1, 2 et 3 sorties. Ces terminaux ne s'ouvrent plus.

### Sans carte graphique

Quand le processeur dessine seul (carte « logicielle »), softlight démarre allégé : qualité d'image « Légère » pour chaque show (inspecteur d'une sortie, « Qualité de l'image ») et plafond à 30 img/s. La barre d'état affiche en orange **« Carte graphique logicielle : affichage allégé. Installe le pilote de ta carte. »** ; un clic dessus ouvre la fenêtre Performances. Tu peux remettre une autre qualité ou un autre plafond : c'est seulement le réglage de départ.

Le plafond d'images/s (« Max : 60 img/s ») suit maintenant un horaire fixe : sur un écran à 60 Hz, 60 img/s restent 60 img/s, et 60 sur un écran à 144 Hz donne bien 60.

Pour comparer sur un ordinateur lent : `SOFTLIGHT_GPU=dx12`, `vulkan`, `gl`, `cpu` (le processeur dessine) ou un morceau du nom de la carte (`intel`, `radeon`…) force le choix ; s'il ne correspond à rien, le choix normal est gardé, et la fenêtre « Performances » le dit : « SOFTLIGHT_GPU = … : sans effet, aucune carte ne correspond ». `SOFTLIGHT_PERF_LOG=rapport.txt` lance softlight sur le show de démo (ou un show vide avec `SOFTLIGHT_APERCU_VUE=vide`), écrit le rapport dans le fichier au bout de 6 secondes et se ferme tout seul ; si le fichier ne peut pas être écrit, softlight réessaie deux fois puis se ferme, et note l'erreur. `SOFTLIGHT_TEST_SORTIE=2` (avec l'une des deux variables précédentes) ouvre les 2 premières sorties du show de démo dans des fenêtres de test, pour mesurer ce que coûtent les sorties. Regarde la ligne « Premier plan » du rapport : si softlight n'était pas au premier plan pendant la mesure, les images/s peuvent être celles que le pilote laisse à un programme en arrière-plan, pas celles de softlight. Si toutes les fenêtres de softlight sont réduites pendant une telle mesure, rien n'est dessiné : softlight se ferme quand même au bout de 20 secondes, sans rapport.

## Donner ton avis

Menu ☰, **« Donner mon avis… »** (ou Ctrl+K, « avis ») : une idée, un problème, ou un essai de matériel. Une phrase suffit.

- **Copier le texte** : à coller dans un message. Pas besoin de compte.
- **Ouvrir sur GitHub** : ouvre le formulaire déjà rempli dans le navigateur. Il faut un compte GitHub, et le ticket est public. Un texte trop long est copié : colle-le dans le formulaire.

softlight n'envoie rien tout seul. La version et le système vont avec ton texte ; pour un problème, la carte graphique et les dernières erreurs notées aussi, affichées dans la fenêtre et à décocher si tu préfères. Ton dossier personnel y est écrit « ~ ». Relis quand même : un nom de fichier peut y rester.

En Live, « Ouvrir sur GitHub » est grisé : le navigateur viendrait par-dessus le show.

## Si softlight ne démarre pas

Quand softlight ne peut pas démarrer (aucune carte graphique trouvée, fenêtre refusée par le système), une boîte de message le dit, avec la raison. La même chose est écrite dans le fichier **`softlight-erreur.txt`** du dossier temporaire (sur Windows : taper `%TEMP%` dans la barre d'adresse de l'Explorateur) ; la boîte donne son chemin. Ce fichier reçoit aussi les erreurs que personne ne peut voir à l'écran : une erreur de la carte graphique pendant le show, la copie de secours impossible à écrire à la fermeture, un arrêt inattendu. À joindre quand tu signales un problème.

## Où sont tes matériaux

Le dossier `materiaux` (tes fichiers `.fs`), le dossier `projecteurs` (ta bibliothèque), le dossier `demo` (médias du show de démo) et le dossier `packs` (projecteurs livrés) sont cherchés **à côté du programme**. Si softlight est posé dans un dossier où il n'a pas le droit d'écrire et qu'il n'y a pas de dossier `materiaux` à côté de lui, tes matériaux vont dans ton dossier personnel de softlight (sur Windows `%APPDATA%\softlight\data\materiaux`, sur Mac `~/Library/Application Support/softlight/materiaux`) ; le bouton « Dossier » de l'onglet Médias l'ouvre. Installé sur Windows, le programme et ses matériaux sont dans `%LOCALAPPDATA%\Programs\softlight` ; une mise à jour n'y remplace et n'y efface aucun matériau, ni aucun projecteur de ta bibliothèque. Sans dossier `demo` à côté du programme, le show de démo s'ouvre sans ses images et vidéos. Un softlight lancé depuis le projet (`cargo run`, avec ou sans `--release`) utilise les dossiers du projet : il les trouve autour de lui, dans le dossier où il a été compilé. Le programme ne garde plus en mémoire le chemin de l'ordinateur où il a été compilé.

## Revoir l'écran sans personne devant

`SOFTLIGHT_APERCU=apercu.png` (et `SOFTLIGHT_APERCU_VUE=vide`, `surface`, `look`, `output`, `interfaces`, `patch`, `lyres`, `plateau`, `inspecteur`, `performances`…) : softlight joue un petit scénario sur le show de démo, enregistre une image de la fenêtre et se ferme tout seul, sans question et sans rien enregistrer d'autre.

## Contrôle par IA (serveur MCP)

softlight peut être piloté par une intelligence artificielle (Claude Code, Claude Desktop, ou tout client compatible MCP) via le programme `sl-mcp`, un serveur Model Context Protocol qui tourne en local sur ton ordinateur.

### Brancher une IA

1. Lance softlight.
2. Dans le menu ☰, coche **« Autoriser l'IA »**. Cela ouvre la porte locale : un fichier socket dans ton dossier utilisateur (`$XDG_RUNTIME_DIR/softlight` sur Linux, équivalent sur Mac), ou un pipe nommé sur Windows. La porte est fermée aux autres utilisateurs et aux autres ordinateurs du réseau.
3. Connecte ton client IA sur `sl-mcp` :
   - **ligne de commande** : `cargo run -p sl-mcp` (ou le binaire `target/release/sl-mcp`) ;
   - **Claude Code / Claude Desktop** : ajoute `sl-mcp` comme serveur MCP local, commande `sl-mcp`, transport stdio.
   - **Mac (app téléchargée)** : `sl-mcp` est dans l'app, commande `/Applications/softlight.app/Contents/MacOS/sl-mcp`. Claude Code : `claude mcp add --scope user softlight -- /Applications/softlight.app/Contents/MacOS/sl-mcp`.
   - **Windows (zip téléchargé et installé)** : `sl-mcp.exe` est à côté de `softlight.exe`, dans `%LOCALAPPDATA%\Programs\softlight`. Claude Code : `claude mcp add --scope user softlight -- "%LOCALAPPDATA%\Programs\softlight\sl-mcp.exe"`.

Quand « Autoriser l'IA » est décoché, ou que softlight se ferme, la porte se referme et l'IA ne peut plus rien faire.

### Ce que l'IA peut faire (et ce qu'elle ne peut pas)

L'IA lit l'état du show et envoie des ordres, exactement comme le ferait une main à l'écran. Elle joue par les mêmes règles que toi.

**Elle peut :**
- Lire l'état du show (scènes, cues, projecteurs, surfaces, groupes, médias, grandes timelines, tempo et sa source, enchaînement auto, master, noir, vidéo et son, lasers, taille du plateau, fichier enregistré ou non).
- Créer, mettre à jour et lancer des scènes.
- Créer, lancer et arrêter des cues.
- Régler la couleur, l'intensité et les attributs des projecteurs (pan, tilt, couleur, gobo, prisme, etc.).
- Jouer un look du panneau Palettes sur des projecteurs ou des groupes.
- Arrêter les mouvements en cours, relâcher tout (les projecteurs reviennent à la scène).
- Changer le média et les effets d'une surface, son opacité, sa fusion (Normal, Addition, Produit ou Écran) et le volume de sa vidéo. Une caméra se met sur une surface comme un autre média, si tu l'as déjà ajoutée à la bibliothèque : l'IA n'en ajoute pas.
- Sur le plan, en mode Édition seulement et jamais ce qui est verrouillé (lui ou son groupe) : déplacer une surface ou un projecteur, tourner les barres et les tubes. Les places sont en mètres depuis le coin du plateau en haut à gauche (lointain jardin).
- Lancer une grande timeline depuis son début, la mettre en pause, la retirer.
- Lancer ou arrêter l'enchaînement auto.
- Lancer le Go, passer à la scène suivante, arrêter toutes les cues.
- Régler le master, le tempo (20 à 300 BPM), activer/désactiver la vidéo.
- Sur cet ordinateur : choisir la source du tempo (Manuel, Son du PC, Entrée son, avec l'appareil par défaut), allumer ou couper le son des vidéos, régler le volume général. Le son écouté pour le tempo sert seulement à trouver le tempo : il n'est ni enregistré ni envoyé.
- Sur cet ordinateur aussi : allumer ou éteindre le lien OSC, choisir où il envoie (une adresse du réseau local seulement : cet ordinateur, 192.168…, 10…, Tailscale), qui mène et ce qui est partagé. La fenêtre « Lien OSC » montre aussitôt ce qu'elle a choisi.
- Enregistrer le show dans son fichier, comme Ctrl+S, s'il a déjà été enregistré une fois.
- Déclencher le noir d'urgence (qui coupe aussi les lasers), couper les lasers.
- Annuler ou refaire (Ctrl+Z / Ctrl+Y), depuis l'historique.

**Elle ne peut pas :**
- Toucher au patch (adresses, univers, ajout ou retrait de projecteurs).
- Toucher au plan en Live, ni déplacer ce qui est verrouillé, ni déformer une surface (coins, découpes, calage).
- Lever le noir d'urgence : seul un humain le relève.
- Allumer les lasers : seul un humain allume l'interrupteur « Laser », depuis l'écran.
- Ouvrir une fenêtre de fichier, choisir où enregistrer un show neuf, changer de show, ou quitter softlight.
- Envoyer le lien OSC hors du réseau local, ni changer le port qu'il écoute : seulement toi, à l'écran, fenêtre « Lien OSC ».

### Sécurité

- Chaque changement de l'IA devient une étape de l'historique, annulable avec Ctrl+Z. Ce qu'elle joue (scènes, cues, grandes timelines, auto, master, tempo, noir, lasers) et les réglages de l'ordinateur (source du tempo, son, lien OSC) n'en sont pas, comme à la main.
- Une commande non prise à temps (boîte de dialogue ouverte, geste à l'écran) reçoit une réponse « occupé » : rien n'est fait en retard.
- Le fil de lecture de la lumière n'attend jamais l'IA : la lumière continue, même si la fenêtre est occupée.
- Toutes les valeurs sont vérifiées avant d'être appliquées (niveau 0 à 1, tempo 20 à 300, noms qui existent).
