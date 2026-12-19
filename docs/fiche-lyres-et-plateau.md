# Lyres et plateau — fiche des changements choisis

**État au 15 novembre 2026 : fait.** Les lots 1, 2 et 3 sont codés, ainsi que les constats vidéo 1, 2 et 4 de « Constats en passant ». Le constat 3 reste ouvert : tant que l'onglet Médias est ouvert, chaque vidéo est décodée pour sa vignette. Le cahier des charges est passé en version 0.7. Le reste de la fiche garde les décisions telles qu'elles ont été prises ; les points que le code a précisés sont corrigés sur place. Ce que tu vois aujourd'hui : [softlight.md](softlight.md). Où est le code : [carte-du-code.md](carte-du-code.md).

Décidé avec toi le 15 novembre 2026. Cette fiche dit ce que tu verras, ce qui change dans le logiciel, dans quel ordre, et ce que le cahier des charges dit ensuite. Le [cahier des charges](cahier-des-charges.md) reste la référence.

Trois mots de vocabulaire :

- le **plateau** est la surface de jeu dessinée sur le plan (20 × 12 m aujourd'hui). Le cahier des charges réserve le mot « scène » à un état mémorisé de tous les réglages, et chaque mot n'y a qu'un sens. Seule l'expression du métier « nez de scène » garde son nom ;
- un **modèle** est un appareil précis (MegaPointe, MAC Aura XB…). Son **type**, dans le patch, est « fabricant · modèle · mode » ;
- un projecteur **hors patch** est sur le plan sans être dans le patch : tout le show de démo, ou un projecteur retiré du patch.

## Ce qui est décidé

| Sujet | Décision |
|---|---|
| Onglets | Un seul onglet « Lyres » pour toutes les lyres : spot, beam, wash, hybride. L'inspecteur montre les réglages du vrai type de chaque projecteur. La liste se filtre par modèle (MegaPointe, MAC Aura…) : la famille spot, wash ou beam n'est pas fiable dans les fichiers GDTF. |
| Sélection mixte | L'inspecteur montre tout ce qu'a la sélection. Chaque réglage ne touche que les lyres qui l'ont, avec un compte discret après sa valeur : « 16/40 » sur la ligne Gobo 1. |
| Projecteurs fixes | L'onglet « Barres LED » devient « Fixes » : barres LED, PAR LED, gradateurs, blinders, strobes. Un PAR LED seul y va ; son type proposé d'office reste « LED RGB » (3 canaux), comme aujourd'hui. |
| Réglage absent d'une scène | Il revient à sa valeur de repos, comme aujourd'hui : une scène redonne toujours ce que tu as enregistré, dans n'importe quel ordre. L'intensité retombe à zéro. Le cahier des charges (4.9, point 5) est corrigé dans ce sens. |
| Plan | Un plateau à la taille du lieu, réglé pour chaque show ; un zoom arrière plus large ; un bouton « Tout voir ». |
| Taille du plateau | Un point fixe choisi sur une grille 3 × 3, « axe + nez de scène » d'avance, avec un aperçu avant « Appliquer ». |
| Trackpad du Mac | Deux doigts déplacent le plan, pincer zoome. Une molette de souris zoome toujours. |
| Pas retenu pour l'instant | Plusieurs pages de plan, le placement en série, les groupes repliables. |
| Sorties vidéo | Les deux types restent (« Vidéoprojecteur », « Écran LED ») ; chacun aura ses réglages propres plus tard. |
| Vidéos | La vitesse et les modes de lecture arrivent avec le lecteur vidéo définitif, pas par-dessus ffmpeg. |

## L'ordre de travail proposé

| Lot | Ce que tu y gagnes | Fichier de show | Taille |
|---|---|---|---|
| 1. Voir tout le plan | « Tout voir », un zoom arrière plus large, une grille qui s'adapte, des projecteurs lisibles de loin, le trackpad du Mac. | Inchangé : tes deux ordinateurs ouvrent tout. | Petit |
| 2. Un seul onglet Lyres, et le plateau à la taille du lieu | Les lyres ensemble avec le filtre par modèle ; l'onglet « Fixes » ; l'ajout de projecteurs qui suit le type ; la taille du plateau pour chaque show ; les nouveaux éléments au milieu de la vue ; les projecteurs ajoutés en rangées sur toute la largeur. | Change : mets à jour le PC et le Mac ensemble. | Moyen |
| 3. L'inspecteur montre le vrai projecteur | Chaque lyre ne montre que les réglages qu'elle a, parmi les 15 que softlight pilote ; ses autres canaux sont listés à part. Une sélection mixte montre tout, avec un compte. | Inchangé. | Moyen à gros |
| Plus tard, dans une fiche à part | Tous les canaux GDTF : CMY, couteaux, roue d'animation, vrai shutter… | Changera encore ; sa fiche le dira. | Gros |

Chaque lot s'utilise seul. Le lot 2 regroupe les deux changements du fichier de show, pour qu'il ne change qu'une fois.

Avant le lot 1, une petite préparation sans effet visible : `main.rs` fait 792 lignes pour un maximum de 800, et il va grandir. Le scénario des images de contrôle part donc dans son propre fichier.

À la fin de chaque lot, la documentation suit : le mode d'emploi (`softlight.md`), la carte du code, `etape-1.md`, et `verification-mac.md` pour le trackpad. Au lot 2 s'ajoute le guide `creer-des-effets.md`. `interface.md` décrit la maquette figée : il reste tel quel, avec une ligne qui renvoie au logiciel.

## 1. Un seul onglet Lyres

### La liste (lot 2)

- La barre d'onglets passe de 7 à 6 : Surfaces · Lyres · Fixes · Groupes · Sorties · Médias.
- « Lyres » liste toutes les lyres. Sous « Ajouter des projecteurs », une rangée de pastilles par modèle, comme le filtre de l'onglet Médias : « Tout 48 » · « MegaPointe 16 » · « MAC Aura XB 24 » · « Lyre basique 8 ». Elle n'apparaît que s'il y a au moins deux pastilles. Le fabricant et le mode sont dans l'infobulle. Un même modèle patché dans deux modes a une pastille par mode, car ses réglages diffèrent. Si deux fabricants ont un modèle du même nom, le fabricant s'ajoute au nom de la pastille.
- Cliquer une pastille ne change que l'affichage, jamais la sélection : utile pendant qu'un look tourne. La recherche par nom s'ajoute au filtre.
- Sous « Tout », la liste est rangée par modèle. Chaque titre de modèle a un bouton « Sélectionner les 16 », qui sélectionne exactement ce qui est affiché. Ranger la liste ne change que l'affichage : l'ordre des projecteurs dans le show, qui compte pour les groupes et les vagues d'effets, ne bouge pas.
- Les projecteurs hors patch n'ont pas de modèle connu. Ils sont rangés sous « Spot (hors patch) » et « Wash (hors patch) », d'après leur profil type ; dans Fixes, sous « Barre (hors patch) ».
- « Groupes » montre ensemble les anciens groupes de lyres et de wash : dans la démo, « Lyres face » et « Lyres contre ». S'y ajoutent les groupes faits dans l'onglet Groupes avec seulement des lyres, qui n'apparaissaient dans aucun de ces onglets. Tous sont proposés à l'ajout de projecteurs ; le groupe proposé d'office peut être un ancien groupe de wash du même nom.
- « Nouveau groupe avec la sélection » prend le nom du modèle quand la sélection n'en contient qu'un : « MAC Aura XB 2 » si le groupe « MAC Aura XB » fait à l'ajout existe encore. Sinon « Lyres N », N étant le nombre de groupes de lyres plus un ; dans Fixes, « Fixes N ».

### Le plan (lot 2)

- Dans l'onglet Lyres, les spots et les wash se déplacent ensemble. Les projecteurs fixes n'y bougent pas, comme aujourd'hui.
- Les lyres gardent deux dessins, choisis d'après ce que le projecteur a : le dessin spot (petit corps) s'il a un gobo, un prisme ou un iris ; sinon le dessin wash (corps plus large, avec un halo). La démo ne change pas à l'écran.
- Clic droit sur une lyre : « Sélectionner les MAC Aura XB (24) », sous « Sélectionner tout le groupe ». La palette (Ctrl+K) propose le même texte, à côté de « Sélectionner MAC Aura XB », qui sélectionne le groupe de ce nom.

### Ajouter des projecteurs (lot 2)

- « Onglet du canevas » propose deux boutons : « Lyres » et « Fixes ».
- Il suit le type choisi. Un type avec pan ou tilt va dans Lyres. Sans pan ni tilt (PAR LED, gradateur, blinder, strobe), il va dans Fixes. Tu peux toujours cliquer l'autre bouton. Depuis la vue Patch aussi, l'onglet suit le type ; aujourd'hui il part toujours sur Lyres.
- Un strobe dans Fixes ne règle que son intensité : le flash viendra avec la fiche GDTF (voir plus bas).

### L'inspecteur (lot 3)

Avec un seul projecteur sélectionné :

- L'en-tête donne le vrai type : fabricant, modèle, mode et nombre de canaux, par exemple « Générique · Lyre basique · Standard · 11 canaux ».
- Les réglages sont ceux que ce mode a vraiment, parmi les 15 que softlight pilote aujourd'hui : Intensité, Pan, Tilt, Vitesse P/T, Roue couleur, CTO, Gobo 1 et sa rotation, Gobo 2, Prisme et sa rotation, Iris, Frost, Zoom, Focus. Une « Lyre basique » montre Intensité, Pan, Tilt, Vitesse P/T, Roue couleur, Gobo 1, Zoom et Focus. Elle ne montre plus CTO, Rotation G1, Gobo 2, Prisme, Rotation prisme, Iris et Frost, qu'elle n'a pas.
- Le plan suit la même règle : il ne dessine plus ce que le projecteur n'a pas. Un strobe, un prisme ou un frost réglés avant restent dans le fichier, mais ne font plus clignoter ni ne déforment son faisceau sur le plan.
- Ce que l'inspecteur montre est ce qui part en DMX : les deux lisent la même table. Deux exceptions déjà connues : avec le pixel mapping, le projecteur reçoit la couleur choisie et pas l'image ; et une couleur qui ne peut pas partir (ligne suivante). Dans ces deux cas, le plan montre une couleur que le vrai projecteur ne fait pas.
- La ligne Couleur nomme le vrai système : « RGB », « RGBW », « CMY + roue », « Roue de couleurs », « Pas de couleur ». Les pastilles de couleur ne partent en DMX que vers le rouge, le vert, le bleu et le blanc. Une roue seule ou le CMY, comme sur la MegaPointe, ne les reçoivent pas avant la fiche GDTF, et une note le dit. Sur un PAR RGBA ou RGBWA, l'ambre reste à sa valeur de repos et apparaît dans « Autres canaux ».
- Un réglage jamais touché part de la valeur de repos du projecteur, et non plus d'une valeur propre au canevas. Le zoom d'une « Lyre basique » affiche 50 %, sa vraie valeur de repos, au lieu de 40 % ; sa vitesse P/T repose à 0 %. L'intensité, elle, repose toujours à 0. Toucher un curseur ou finir un fondu ne fait plus sauter le projecteur. Pour l'iris, le sens (0 = ouvert ou fermé) dépend du projecteur : tant que softlight ne lit pas les plages des canaux, le plan dessine ouvert un iris jamais touché.
- Une liste repliée « Autres canaux » donne, par leur nom GDTF, les canaux que softlight ne sait pas encore régler (shutter, CMY, couteaux, roue d'animation…). Rien n'est caché, rien n'est promis.
- Le curseur Strobe disparaît pour les projecteurs du patch : aujourd'hui il n'arrive jamais en DMX. Il reviendra avec la fiche GDTF. Les projecteurs hors patch le gardent : il fait clignoter le plan.
- Hors patch, l'inspecteur garde la liste type d'aujourd'hui (Spot hybride, Wash LED, Barre LED), avec la ligne grise « Profil type Spot hybride · hors patch ».

Avec des lyres de modèles différents, le cas courant dans un seul onglet :

- L'en-tête montre les modèles présents : « MegaPointe × 16 · MAC Aura XB × 24 ». Un clic sur un modèle ne garde que lui dans la sélection ; Maj + clic le retire.
- L'inspecteur montre tout ce qu'a la sélection. Chaque réglage ne touche que les lyres qui l'ont, avec un compte discret après sa valeur, comme « 16/40 » sur la ligne Gobo 1. Une ligne affiche la valeur de la première lyre de la sélection qui a ce réglage.
- Un effet au tempo, une assignation MIDI ou un preset de position ne visent que ces lyres, et une cue ne garde plus de réglages inutiles. Une assignation MIDI faite avant le lot 3 sur une sélection mixte reste dans la liste de contrôle, mais peut ne plus apparaître sur sa ligne : il faudra la refaire.
- Tant que softlight ne lit pas les degrés des projecteurs, un même pourcentage de zoom n'ouvre pas pareil sur deux modèles.
- Les familles (Dimmer, Position, Couleur, Gobo, Faisceau, Focus) deviennent des sections repliables qui gardent leur état, comme les réglages de MadMapper.
- « Animer un réglage » (timeline) ne propose que les 8 premiers projecteurs de la sélection ; le menu le dira. Une piste pour tout un groupe viendra plus tard.

L'onglet Fixes profite du même inspecteur et du même filtre. Sur le plan, un PAR y reste dessiné comme une barre : softlight ne lit pas encore la forme des appareils dans le fichier GDTF. Depuis le 19 décembre 2026 (branche `vague1/tubes`), on peut le rendre petit et carré par ses coins (voir « Tubes et barres sur le plan »).

### Tubes et barres sur le plan (19 décembre 2026)

Décidé le 14 décembre (à la souris) et le 19 décembre (détails), codé dans la branche `vague1/tubes` :

- Un projecteur fixe (barre, tube, PAR) a un **angle**, une **longueur**, une **épaisseur** et un **sens des pixels**. Par défaut : horizontal, 1,10 × 0,22 m, pixel 1 à gauche. Les anciens shows s'ouvrent ainsi, sans changement.
- À la souris, sur **un seul** projecteur fixe sélectionné, en Édition, onglet Fixes : on le **déplace**, on l'**étire par ses coins** (le coin opposé reste en place), un **rond** au-dessus le **tourne** de 15° en 15° (Alt : librement). Plusieurs projecteurs sélectionnés se déplacent seulement, ensemble.
- Inspecteur, section **Sur le plan** : angle et longueur en chiffres, case **Inverser le sens des pixels**. Un petit « 1 » sur le plan montre le pixel 1 du projecteur sélectionné.
- Les pixels prennent l'image là où ils sont vraiment (le plan et le DMX lisent les mêmes points). L'historique annule chaque geste. En Live, rien ne bouge.
- Fichier de show : un champ facultatif `bar` par projecteur, écrit seulement s'il n'est pas celui par défaut. Le numéro de format reste 6 dans la branche ; la fusion le passe à 7 (un softlight plus ancien effacerait les angles à son enregistrement). Un angle ou une taille impossibles sont réparés à l'ouverture, avec un message.

### Ce qui ne change pas

- Dans le fichier : le patch, les adresses DMX, les scènes, les cues, les timelines et les assignations MIDI restent tels quels.
- Les shows existants s'ouvrent : leurs wash arrivent dans Lyres avec leur liste wash.
- Les onglets Surfaces, Groupes, Sorties et Médias gardent leur contenu. Seul change l'endroit où arrive un nouvel élément (voir « Où arrivent les nouveaux éléments »).

### Plus tard, dans une fiche à part : tous les canaux GDTF

softlight pilote aujourd'hui 15 réglages de lyre, plus la couleur en RGB ou RGBW. Le strobe se règle sur le plan, mais ne part pas en DMX. Le reste attend que le lecteur GDTF lise les roues et les plages de chaque canal :

- CMY, seconde roue de couleurs, roue d'animation, couteaux, prisme 2, frost 2, ambre ;
- un vrai shutter et un vrai strobe, avec leurs plages nommées (ouvert, strobe, pulse…) ;
- les canaux de contrôle (reset, lampe, ventilation), réglables à la main seulement et jamais enregistrés dans une scène : un reset mémorisé repartirait à chaque lancement ;
- une couleur traduite pour chaque type, CMY compris, comme le demande le cahier des charges ;
- les noms des emplacements de roues et les images des gobos ;
- les unités physiques (degrés de zoom et de pan), pour que deux modèles réagissent pareil.

Avant de rendre un canal brut réglable, les gradateurs numérotés (Dimmer1, Dimmer2…) et les émetteurs de couleur inconnus devront compter comme de la lumière. Sinon le noir et le master ne les couperaient pas.

## 2. Plateau à la taille du lieu

### Voir tout le plan (lot 1)

- « Tout voir » remplace « Recadrer la vue » (barre du plan, clic droit sur le plan vide) et « Recadrer la scène » (palette Ctrl+K, aide F1). Il garde l'icône et la touche Origine, qui marchera aussi pendant un dessin au stylo, ce qu'elle ne fait pas aujourd'hui.
- Il cadre le plateau et tout ce qui est posé, même à côté : des projecteurs sur un pont de face, un écran latéral, un cadre oublié loin. Un show s'ouvre ainsi cadré ; quand tout est sur le plateau, c'est la vue d'aujourd'hui.
- La molette dézoome au moins autant qu'aujourd'hui, et plus loin quand le plan est grand : jusqu'à ce que tout le plan ne fasse plus qu'un quart de la vue, en largeur comme en hauteur. Elle zoome deux fois plus près qu'aujourd'hui, autant que « Zoomer sur la surface ». « Tout voir » et « Zoomer sur la surface » restent dans ces limites : plus de saut au premier cran de molette.
- Le pourcentage de zoom devient « 100 % = le plateau remplit la vue ».
- La grille s'adapte au zoom : une ligne tous les 0,1, 0,5, 1, 5, 10, 50 ou 100 m, avec une ligne plus marquée au pas suivant. Elle ne devient jamais un aplat gris. Son pas est écrit dans la barre du plan, à côté du pourcentage, toujours visible, et dans la légende.
- De loin, une barre LED devient un trait d'une seule couleur, et chaque projecteur reste au moins un point visible et cliquable.

### Le trackpad du Mac (lot 1)

- Deux doigts déplacent le plan et pincer zoome, comme dans la plupart des applications Mac. Une molette de souris zoome toujours, et Espace + glisser déplace toujours le plan.
- Une Magic Mouse (la souris Apple sans molette), et certains pilotes de souris à défilement doux, défilent comme un trackpad : ils déplacent le plan au lieu de zoomer. Ctrl (⌘ sur Mac) + molette zoome toujours.
- L'aide F1 et la liste de vérification du Mac suivent ce changement.

### Régler la taille (lot 2)

- Clique dans le plan vide : l'inspecteur montre « Plateau », avec « Largeur » et « Profondeur » en mètres, de 1 à 1000 m. Un nouveau show démarre à 20 × 12 m. Le clic droit sur le plan vide propose « Taille du plateau… », qui mène au même endroit. Les champs sont grisés en Live.
- Un « Point fixe », choisi sur une grille 3 × 3 comme la taille de la zone de travail dans Photoshop, dit ce qui reste en place. « Axe + nez de scène » est choisi d'avance. Le nouveau contour s'affiche en pointillés ; « Appliquer » change la taille, « Annuler » oublie les valeurs tapées.
- Tout ce qui est posé bouge alors ensemble, même verrouillé : projecteurs, surfaces, cadres des sorties, et le tracé en cours au stylo. Les sorties montrent donc exactement la même image, vidéo envoyée ou non. La vue suit : le point fixe reste au même endroit de l'écran.
- Les coordonnées en mètres de l'inspecteur changent toutes. Avec l'axe fixe, un coin à 5,6 m du bord jardin passe à 25,6 m quand le plateau va de 20 à 60 m de large.
- Le plan n'a pas d'annulation : retaper l'ancienne taille avec le même point fixe remet tout en place.
- Réduire le plateau ne coupe rien. Ce qui dépasse reste où il est, compté dans la légende (« 3 éléments hors plateau ») et compris dans « Tout voir ».
- La légende sous le plan devient : « Plateau 60 × 40 m · grille 5 m · public en bas · cadres bleus pointillés : zones diffusées par les sorties ».

### Où arrivent les nouveaux éléments (lot 2)

- Une nouvelle surface, une nouvelle sortie ou un SVG importé arrive au milieu de ce que tu regardes. Aujourd'hui, ils arrivent toujours au milieu du plateau de 20 × 12 m, à 10 m du bord jardin et 6 m du lointain.
- Les projecteurs ajoutés se rangent en rangées sur 80 % de la largeur du plateau (de 10 % à 90 %). Les lyres vont aux quatre cinquièmes de la profondeur, les fixes aux trois cinquièmes, comme aujourd'hui sur 20 × 12 m. Les barres ne se touchent plus (une tous les 1,25 m), et un nouveau lot se range à la suite des projecteurs déjà posés, dans le patch ou non.
- Aujourd'hui, les barres ajoutées se chevauchent de 10 cm (1,1 m de long, une par mètre). Les nouveaux projecteurs ignorent ceux qui sont hors patch : dans la démo, ils tombent pile sur les projecteurs déjà posés. Au-delà d'une cinquantaine d'une même sorte, les rangées se chevauchent ou sortent du plateau.
- Un SVG importé est ramené à 8 m de large au plus, comme aujourd'hui, et à 80 % du plateau au plus. L'export SVG prend le plateau comme page : ce qui dépasse du plateau sort de la page.

### Ce qui ne bouge pas

- Ce que montrent les sorties : chaque sortie diffuse sa propre zone, quelle que soit la taille du plateau.
- Le calcul des images : il se fait surface par surface, sans lien avec le plateau. Agrandir le plateau ne coûte rien à la carte graphique.
- Le show de démo garde son plateau de 20 × 12 m.
- Un ancien show s'ouvre sur 20 × 12 m, et rien n'y bouge.

## 3. Sorties vidéo : deux types, des réglages propres plus tard

Aujourd'hui les deux types ne diffèrent que par le nom et l'icône. Toutes les sorties ont le même calage : mire, rotation, miroirs, luminosité, taille en pixels « Sur mesure », fondu de bord gauche et droite avec son gamma, et un retard réglable mais pas encore appliqué.

Ce que chaque type aurait, à valider le moment venu :

| | Vidéoprojecteur | Écran LED |
|---|---|---|
| Garde en propre | Le fondu de bord gauche et droite, avec son gamma | Rien : le fondu de bord est caché, mais un réglage déjà fait dans un show est gardé |
| À ajouter | Fondu sur les quatre bords, une courbe par bord ; largeur du fondu calculée depuis le recouvrement des deux cadres sur le plan ; niveau de noir ; trapèze par les quatre coins (keystone) et grille fine par vidéoprojecteur ; masque de sortie ; mire alignée sur le plateau pour caler deux vidéoprojecteurs | Grille de dalles (colonnes × rangées, pixels par dalle) ; pas de pixel, qui donne la taille réelle de la zone ; placement pixel pour pixel dans l'image du processeur ; découpage d'un mur entre plusieurs processeurs ou cartes d'émission ; mire de dalles |

Communs aux deux : la mire, la rotation, les miroirs, la luminosité et la taille « Sur mesure » existent déjà. À ajouter : un retard vraiment appliqué ; un gamma, un contraste et une température de couleur par sortie. Ces quatre réglages demandent d'abord une image calculée pour chaque sortie, qui n'existe pas encore. Le retard garde en plus les dernières images : jusqu'à 30 par sortie pour 500 ms.

Deux défauts d'aujourd'hui gênent un mur LED derrière un processeur :

- choisir l'écran du processeur comme destination remplace la taille en pixels du mur par celle de l'écran, et la zone change de forme sur le plan. En attendant, coche « Verrouiller le cadre sur le plan » avant de choisir l'écran : la taille du mur reste ;
- un mur plus petit que l'entrée du processeur est mis à l'échelle avec des bandes noires, au lieu d'être placé pixel pour pixel.

Une sortie ne peut pas non plus être supprimée, dupliquée, ni changer de type. Ces corrections sont petites : je propose de les faire à part, avant les réglages par type.

## 4. Vidéos : vitesse et modes de lecture avec le lecteur définitif

Aujourd'hui, un programme ffmpeg par fichier décode la vidéo à sa propre forme, dans 1280 × 720 au plus, en boucle, à son propre rythme. Toutes les surfaces qui jouent le même fichier montrent la même image. Les scènes et les cues n'ont aucune commande sur la lecture. Mais une vidéo qu'aucune surface visible ne joue pendant 2 s s'arrête, sauf si l'onglet Médias est ouvert. Une scène qui change le média d'une surface, ou la masque, arrête donc sa vidéo, et la scène qui la ramène la fait repartir du début. Revenue avant 2 s, elle a continué en fond.

Avec le lecteur définitif (HAP, H.264) viendront une tête de lecture par surface, la vitesse, la boucle, la lecture une fois, l'aller-retour, et les points d'entrée et de sortie. Les surfaces d'une image étalée sur un groupe partageront une seule tête de lecture. Ces réglages se régleraient comme ceux des matériaux : une valeur par défaut sur le média, une autre possible sur chaque surface, mémorisées dans les scènes, animables et assignables en MIDI (cahier des charges, section 4.7).

À trancher à ce moment-là :

- quand une scène ou une cue amène une vidéo, repart-elle de son point d'entrée ou continue-t-elle ?
- deux surfaces qui jouent la même vidéo restent-elles calées sur le même instant, sauf si tu leur donnes une autre vitesse ?
- à la fin d'une lecture « une fois », gardes-tu la dernière image ou du noir ?
- veux-tu une vitesse calée sur le tempo, par exemple une boucle de N temps ?

## Constats en passant

Trouvés en préparant cette fiche, hors de son sujet. Les constats 1, 2 et 4 sont corrigés le 15 novembre 2026 ; le 3 reste ouvert.

1. softlight croit toute vidéo en 16:9 : elle est toujours décodée à exactement 1280 × 720. Avec « Remplir », « Entière » ou « Au format du média », une vidéo 4:3 ou verticale est donc déformée ; avec « Étirer », le réglage d'office, elle prend de toute façon la forme de la surface. L'aperçu et les vignettes montrent aussi tout média en 16:9. Une correction rapide est possible tout de suite. **Corrigé** : chaque vidéo est décodée à sa forme, dans 1280 × 720 au plus ; l'aperçu et les vignettes montrent l'image ou la vidéo entière, avec des bandes noires. Il faut ffmpeg 4.3 ou plus récent.
2. Une vidéo illisible reste noire, sans message. **Corrigé** : l'inspecteur du média dit « Vidéo illisible » et la raison.
3. Tant que l'onglet Médias est ouvert, chaque vidéo de la bibliothèque est décodée pour sa vignette. **Reste ouvert.**
4. Dans le calage d'une sortie, l'infobulle de « Miroir vertical » dit « Projecteur accroché à l'envers ». Un vidéoprojecteur accroché à l'envers demande une rotation de 180°, pas un seul miroir : l'infobulle est à corriger. **Corrigé** : les infobulles de « Miroir vertical » et de « Rotation » le disent.

## Mes choix par défaut

Tes réponses sont dans « Ce qui est décidé ». Pour le reste, je pars sur ces choix, sauf avis contraire :

- deux dessins de lyres sur le plan, choisis d'après ce que le projecteur a ;
- des pastilles par modèle, une par mode quand un modèle est patché dans deux modes ;
- « Tout voir » remplace « Recadrer la vue » : un seul bouton ;
- le pourcentage de zoom : 100 % = le plateau remplit la vue ;
- les nouveaux éléments au milieu de la vue ;
- la taille du plateau réglée dans l'inspecteur quand rien n'est sélectionné ;
- l'onglet du canevas qui suit le type dans « Ajouter des projecteurs » ;
- un SVG importé ramené à 8 m de large, comme aujourd'hui ; l'import à l'échelle (en centimètres, comme l'export) viendra si tu en as besoin.

En plus, si tu veux, c'est petit : l'axe dessiné en léger sur le plan, et les coins des surfaces qui s'aimantent à l'axe, aux bords et au centre du plateau.

## Ce qui change dans le cahier des charges (0.7)

Fait le 15 novembre 2026 :

- Vocabulaire : une ligne « Plateau » (la surface de jeu, largeur × profondeur en mètres, réglée pour chaque show). « Point de la scène » devient « point du plateau » (sections 4.5 et 6).
- Section 3 : les onglets deviennent Surfaces · Lyres · Fixes · Groupes · Sorties · Médias, avec le filtre par modèle dans Lyres. « Plusieurs canevas possibles » est marqué « plus tard ».
- Section 4.4 : la taille du plateau, « Tout voir », et une exception au cadenas : changer la taille du plateau déplace tout ensemble, verrouillé compris.
- Section 4.5 : l'inspecteur montre les réglages pilotés du vrai type ; les autres canaux sont listés ; le strobe revient avec la fiche GDTF ; la règle de la sélection mixte.
- Section 4.7 : la vitesse et les modes de lecture des vidéos attendent le lecteur définitif.
- Section 4.8 : les deux types de sortie, et leurs réglages propres « plus tard ».
- Section 4.9, point 5 : un réglage que personne ne pilote revient à sa valeur de repos ; l'intensité retombe à zéro.

## Le fichier de show et tes deux ordinateurs

Le lot 2 change le fichier une seule fois, pour les deux changements (le canevas passe au format 3) :

- les anciens shows et leurs copies de secours s'ouvrent : spots et wash arrivent dans Lyres, et le plateau fait 20 × 12 m ;
- un softlight plus ancien refuse un show enregistré par le nouveau, avec le message « canevas d'une version plus récente de softlight (format 3) : mets softlight à jour ». C'est voulu : sinon il perdrait la taille du plateau en enregistrant ;
- il ne relit pas non plus une copie de secours du nouveau, et il l'efface dès que tu enregistres ou fermes ce show. Cas à éviter : du travail non enregistré laissé par le PC à jour après un plantage, puis le dossier du show ouvert sur le Mac pas encore à jour.

Mets donc à jour le PC et le Mac ensemble. Les lots 1 et 3 ne changent pas le fichier.

## Où dans le code

Le plan de travail tel qu'il a été proposé. Le code tel qu'il est fait (`real_types.rs`, `canvas/menus.rs`, `canvas/view.rs`, `model/stage.rs`…) : [carte-du-code.md](carte-du-code.md).

| Partie | Contenu | Où dans le code |
|---|---|---|
| Préparation | Le scénario des images de contrôle sort de `main.rs` (792 lignes pour 800 au plus). | `main.rs`, `capture.rs` |
| Lyres : la sorte | Spot et Wash deviennent une seule sorte, lue aussi sous ses anciens noms ; LedBar reste (« Fixes » n'est qu'un nouveau nom d'onglet). Le texte enregistré des profils types (« Spot hybride · 39 canaux (type Robe MegaPointe) »…) ne change jamais : un texte inconnu deviendrait le profil spot sans prévenir. Le nom court affiché (« Spot hybride ») est un texte à part. | `model.rs` (`Kind`, `Tab`), `document.rs` (`FORMAT`), `fixtures.rs` (`profile_by_name`) |
| Lyres : l'onglet | 6 onglets, liste rangée par modèle, pastilles, sélection par modèle, nom des nouveaux groupes. | `sidebar.rs`, `edit_rules.rs`, `palette.rs`, `canvas.rs` (menu du clic droit, à sortir dans un sous-module : `canvas.rs` fait 780 lignes) |
| Lyres : l'ajout | Deux onglets qui suivent le type ; profil type choisi d'après le vrai mode : gobo, prisme ou iris donne le profil spot ; pan ou tilt donne le profil wash ; sinon le profil barre. | `add_fixtures.rs`, `patch_bridge.rs` (`add`, `profile`), `patch_view.rs` |
| Lyres : la démo | Looks, cues et timeline visés par groupe (« Lyres face », « Lyres contre ») et non plus par sorte. Un remplacement mécanique mettrait le même look sur les 14 lyres, sans erreur du compilateur ni test qui casse. | `demo.rs`, `model.rs` (`row`) |
| Lyres : le vrai type | Un reflet du patch dans le show du canevas, jamais enregistré : identité du type, réglages présents, système de couleur, valeurs de repos, autres canaux, dessin. Il n'est refait que quand le patch ou le nombre de projecteurs change, en début d'image. Une même table sert à l'inspecteur et au DMX. | nouveau module (nom proposé `real_types.rs`), `patch_bridge.rs` (`live_values` et sa table des attributs), `main.rs` |
| Lyres : l'inspecteur | Lignes, en-tête, couleur, autres canaux, sélection mixte, écritures limitées aux lyres concernées, sections repliables. | `inspector_fixtures.rs`, `model.rs` (`attr`, `set_attr_effect`), `model/settings.rs` (`animatable_settings`), `model/playback.rs` (`effect_target`, `resting_value`) |
| Lyres : le plan | Dessin choisi d'après le type ; strobe, prisme, frost, iris et gobo dessinés seulement si le projecteur les a. | `canvas_draw.rs` |
| Plateau : la taille | Largeur et profondeur (1 à 1000 m, 20 × 12 d'office) à la place de la constante `STAGE_SIZE`, enregistrées dans le canevas et vérifiées à l'ouverture. Changement de taille autour du point fixe, en une seule fonction testée ; la vue suit. | nouveau `model/stage.rs`, `model.rs` (`Show`), `document.rs`, `inspector.rs`, `canvas.rs` |
| Plateau : la vue | « Tout voir », limites du zoom, molette et gestes du trackpad, cadrage à l'ouverture, touche Origine pendant le stylo. | nouveau `canvas/view.rs`, `canvas.rs`, `palette.rs`, `main.rs` |
| Plateau : le dessin | Plateau, grille qui s'adapte et ne dessine que les lignes visibles, pas de la grille dans la barre du plan, légende, barres en trait et taille minimale de loin. | `canvas_draw.rs`, `canvas.rs` (barre du plan) |
| Plateau : les nouveaux éléments | Centre de la vue gardé dans le show, comme la position du pointeur, et lu par les onglets Surfaces et Sorties, la palette et l'import SVG ; rangées de projecteurs sur toute la largeur. | `canvas.rs`, `surfaces.rs`, `outputs.rs`, `svg.rs`, `patch_bridge.rs` (`slot`) |
| Images de contrôle | La vue d'office (aujourd'hui l'onglet Wash) et la vue « spots » à refaire ; nouvelles vues « plateau » (60 × 40 m, « Tout voir »), « lyres » (les 14 lyres de la démo) et « inspecteur » (sélection mixte). | `capture.rs`, et le scénario sorti de `main.rs` |

`model.rs` (717 lignes) reçoit la taille du plateau et le reflet du patch : il sera surveillé, et découpé de nouveau s'il approche les 800 lignes.

## Tests prévus

- Un show au format 2 avec des spots, des wash, un groupe de wash et le profil wash s'ouvre sans avertissement : tout est dans Lyres, les wash gardent leur liste, et l'ancien groupe de wash est dans l'onglet.
- Un show au format 2 sans plateau s'ouvre sur 20 × 12 m, et rien ne bouge. Une taille impossible (0, négative, 5000 m, infinie) revient dans les limites, avec un avertissement.
- La démo garde un look par groupe. Dans « Intro », « Lyres face » est ambre à 60 % et « Lyres contre » bleu à 80 %. La cue « Wash rouges » ne touche que « Lyres contre ».
- Ce que l'inspecteur propose pour un projecteur du patch est exactement ce qui change sa trame DMX.
- Deux spots et un wash sélectionnés ensemble : Gobo 1 affiche 2/3 et Pan 3/3. Une valeur de Gobo 1 n'atteint que les spots, et un effet au tempo sur Gobo 1 se répartit sur les deux spots, pas sur les trois lyres.
- 60 barres puis 60 lyres ajoutées à la démo ne se chevauchent pas et ne recouvrent aucun projecteur déjà posé.
- Passer de 20 × 12 à 60 × 40, puis revenir avec le même point fixe, remet chaque position en place, à un millième de millimètre près. Le tracé en cours au stylo suit.
- « Tout voir » montre un projecteur posé à −30 m et une sortie à 50 m. Une position infinie est ignorée par « Tout voir », et l'ouverture du show la ramène à 0 avec un avertissement.
- La molette ne saute pas après « Tout voir » ou « Zoomer sur la surface », sur un plan large comme sur un plan profond.
- La grille garde des lignes lisibles à tous les zooms, et un plateau de 1000 m ne dessine que les lignes visibles.
- Les tests d'aller-retour de la démo (`document.rs`, `session.rs`) restent verts.

## À vérifier ensemble

- Sur le Mac : la touche Origine (fn + ← sur un MacBook) pour « Tout voir » ; deux doigts et le pincement sur le trackpad ; le cadrage à l'ouverture sur l'écran du MacBook.
- Un show de 60 × 40 m : 8 sorties, des surfaces à grille fine sous 200 barres en pixel mapping, 60 lyres, une scène qui tourne. Pendant 2 minutes, on regarde le plan bouger : aucun à-coup toutes les 2 secondes (vérification du fichier) ni chaque minute (copie de secours). Le compteur d'images de la barre d'état fait une moyenne : un à-coup s'y voit à peine.
- Un ancien show s'ouvre comme avant, et le softlight pas encore mis à jour refuse un show du nouveau avec son message.
- Les images de contrôle se ferment seules, sans la question d'enregistrement.
