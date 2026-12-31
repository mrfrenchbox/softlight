# Tous les canaux GDTF — fiche à valider

**État au 26 novembre 2026 : les quatre questions sont tranchées. Fait : le lot 2 (roues en images, pastilles de couleur, rotation) et l'essentiel du lot 1 (fonctions, plages nommées, unités, shutter ouvert tout seul, strobe en Hz, section Contrôle, huit autres canaux par type, fichier de show au format 4 avec les images des gobos), plus les palettes (Couleur, Gobo, Position, Faisceau). Pas encore fait du lot 1 : le fondu qui saute entre deux fonctions, « Mettre à jour le type… » (fait le 31 décembre 2026 : « Mettre dans le show » de l'éditeur de projecteurs), le fichier GDTF gardé tel quel (seuls ses fonctions, roues et images le sont) ; les lots 3 à 5 restent à faire. Détail dans « Ce qui est fait » plus bas.** Cette fiche dit ce que tu verras, dans quel ordre, et ce qui change dans le fichier de show. Tes réponses sont dans « Ce qui est décidé » ; le reste est ma proposition, à corriger si tu veux. Le [cahier des charges](cahier-des-charges.md) reste la référence (section 4.5) ; la fiche précédente est [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md).

Quatre mots de vocabulaire :

- un **canal** est une adresse DMX du projecteur (ou deux, en 16 bits) ;
- une **fonction** est ce que fait un canal sur une partie de sa course. Un canal de shutter a souvent trois fonctions : fermé/ouvert, strobe, ouvert ;
- une **plage nommée** est un morceau de fonction qui porte un nom dans le fichier : « Ouvert », « Gobo 3 », « Reset » ;
- une **roue** est une liste d'emplacements (gobos ou couleurs), chacun avec son nom, et parfois son image ou sa couleur.

## Où on en est

softlight pilote 15 réglages de lyre, plus la couleur vers le rouge, le vert, le bleu et le blanc. Du fichier GDTF, il ne lit que la place de chaque canal, son nom, 8 ou 16 bits, et sa valeur de repos. Il ne lit ni les fonctions, ni les plages nommées, ni les roues, ni les unités (degrés, flashs par seconde). Tout le reste du projecteur est listé dans « Autres canaux », sans réglage.

## Ce que j'ai trouvé dans tes 13 fichiers d'essai

J'ai relu les 13 fichiers GDTF du projet (`spikes/gdtf-import`). Quatre constats, dont deux gênants dès aujourd'hui.

1. **Les 5 fichiers exportés de Capture ne décrivent rien.** Robe Robin MMX Spot, Robin MMX WashBeam, Clay Paky Alpha Spot QWO 800, A.leda Wash K20 et ADB ALC4 appellent tous leurs canaux « Dimmer1 », « Dimmer2 »… jusqu'à « Dimmer168 ». Ni pan, ni gobo, ni plage, ni roue. softlight sait donc combien de canaux prend chaque mode, pas ce que fait chacun. Aucun lecteur ne peut faire mieux avec ces fichiers : il faut le fichier du fabricant (voir « À toi »).
2. **Le shutter reste fermé.** Dans les 7 fichiers BlenderDMX qui ont un shutter, sa valeur de repos est « Fermé ». softlight envoie la valeur de repos et ne règle jamais le shutter : ces projecteurs resteraient noirs, intensité à 100 % ou pas. Je ne l'ai pas vu sur un vrai projecteur, mais le calcul DMX ne laisse pas de doute.
3. **Un canal peut changer de sens selon un autre.** Sur le BeskydBeam, le canal « rotation du gobo » fait de l'indexation (de −180° à +180°) quand la roue de gobos est dans sa première moitié, et de la rotation continue dans la seconde. softlight envoie aujourd'hui « Rotation G1 » sans savoir lequel des deux il règle.
4. **Il manque de vrais fichiers riches.** Un seul fichier a des gobos avec leurs images (BeskydBeam). Aucun n'a de CMY, de couteaux, de roue d'animation ni de deuxième roue de couleurs : justement ce que cette fiche doit rendre réglable.

Le constat 1 corrige une phrase de la fiche précédente : des gradateurs numérotés ne doivent **pas** compter d'office comme de la lumière. Dans ces fichiers, « Dimmer5 » peut être le pan : baisser le master ferait tourner la lyre.

## Ce qui est décidé

Tes réponses du 17 novembre 2026 :

| Sujet | Décision |
|---|---|
| Strobe | Une ligne en flashs par seconde, la même sur tous les modèles ; les autres modes du projecteur dans un menu sur la ligne. |
| Lyre à roue de couleurs seule | Elle prend la couleur de sa roue la plus proche de la couleur choisie. |
| Ordre | Tout réglable d'abord (lot 1), les finitions ensuite : roues en images, couleur traduite, degrés communs. |
| Priorité | Les lyres complètes passent avant les barres LED pixel par pixel. |

## Ce que je propose

| Sujet | Proposition |
|---|---|
| Principe | Chaque canal du mode devient une ligne de l'inspecteur, rangée dans la famille que donne le fichier. Ce que la ligne montre est ce qui part en DMX. « Autres canaux » disparaît. |
| Familles | Dimmer, Position, Couleur, Gobo, Faisceau, Couteaux, Focus, Contrôle. Une famille vide ne s'affiche pas. |
| Unités | Quand le fichier les donne : degrés (pan, tilt, zoom, couteaux), flashs par seconde (strobe), kelvins (CTO), tours par minute (rotations). Sinon des pour cent, comme aujourd'hui. |
| Shutter | softlight tient le shutter ouvert tout seul. Tu ne t'en occupes que pour strober. |
| Strobe | Une ligne « Strobe » en flashs par seconde, la même sur tous les modèles ; à 0, pas de strobe. Les autres modes du projecteur (pulse, aléatoire…) sont dans un petit menu sur la ligne. Décidé. |
| Roues | Les gobos en vignettes avec leur image, les couleurs de roue en pastilles, chacun avec son nom. Un clic choisit l'emplacement. |
| Couleur | Une couleur choisie une fois part vers chaque projecteur dans son système : RGB, RGBW, ambre, CMY. Une lyre qui n'a qu'une roue prend la couleur la plus proche de sa roue. Décidé. |
| Contrôle | Reset, lampe, ventilation : des boutons, dans une section repliée. Jamais enregistrés dans une scène ni une cue, jamais animés. Un clic demande confirmation, envoie la commande 5 secondes, puis revient au repos. |
| Noir et master | Un projecteur sans gradateur mais avec un shutter est enfin coupé par le noir d'urgence : softlight ferme son shutter. Le master ne peut pas l'atténuer ; la vue Patch le dit. |
| Scènes, cues, effets, MIDI | Chaque nouvelle ligne se comporte comme les 15 d'aujourd'hui : mémorisée dans les scènes, animable, pilotable par un effet au tempo, assignable en MIDI. Seule la section Contrôle fait exception. |
| Sélection mixte | Rien ne change : tout ce qu'a la sélection, avec le compte « 16/40 ». |

## L'ordre de travail proposé

| Lot | Ce que tu y gagnes | Fichier de show | Taille |
|---|---|---|---|
| 1. Tout lire, tout régler | Chaque canal d'un vrai fichier GDTF a sa ligne, avec ses fonctions, ses plages nommées et ses unités. Le shutter s'ouvre tout seul, le strobe part en DMX, la section Contrôle arrive. | Change : mets à jour le PC et le Mac ensemble. | Gros |
| 2. Les roues en images | Vignettes de gobos, pastilles de couleurs, rotation et tremblement de la roue. | Inchangé | Moyen |
| 3. La couleur traduite | CMY, ambre et roue reçoivent la couleur choisie, pixel mapping compris. | Inchangé | Moyen |
| 4. Les mêmes degrés pour tous | Sur une sélection mixte, « Zoom 25° » ouvre pareil sur deux modèles. Le plan dessine le vrai angle. | Inchangé | Petit à moyen |
| 5. Les projecteurs sans description | Pour un fichier vide comme ceux de Capture, ou un projecteur sans fichier : tu nommes toi-même les canaux (« canal 5 = Pan », « canal 1 = Intensité »). | Inchangé | Moyen |

Chaque lot s'utilise seul. Le lot 1 est le plus gros, parce qu'il porte tout le reste : je le ferai en trois temps (lecture du fichier, enregistrement dans le show, inspecteur et DMX), chacun avec ses tests.

**Hors de cette fiche :** les barres LED pixel par pixel et les projecteurs à plusieurs cellules. Leurs modes ne sont pas proposés aujourd'hui, et softlight n'envoie qu'une couleur pour toute la barre. C'est un chantier à part, avec le pixel mapping ; tu as choisi de faire passer les lyres complètes avant.

## 1. Tout lire, tout régler (lot 1)

### Une ligne par canal

- **Une seule fonction** (zoom, iris, focus) : un curseur, dans l'unité du fichier. Exemple lu dans le BeskydBeam : « Zoom » de 7° à 45°.
- **Des plages nommées** : des pastilles sous le curseur. Un clic va au milieu de la plage.
- **Plusieurs fonctions sur un canal** : un menu sur la ligne choisit la fonction, et le curseur se règle dans cette fonction seulement. Tu ne peux plus tomber par erreur dans la fonction voisine en poussant un curseur.
- **Une fonction qui dépend d'un autre canal** (constat 3) : la ligne dit de quoi elle dépend, par exemple « Rotation : active quand Gobo 1 est sur un gobo tournant ». softlight ne change pas l'autre canal à ta place.
- Un canal que le fichier ne range nulle part va dans une famille « Autres », avec son nom GDTF. Rien n'est caché.
- Un fondu entre deux valeurs d'une même fonction est progressif. Entre deux fonctions différentes, la valeur saute au milieu du fondu : traverser toute la course ferait défiler des gobos ou des strobes.

### Shutter et strobe

- softlight cherche dans le fichier la plage « ouvert » du shutter et s'y tient, quelle que soit la valeur de repos du fichier (constat 2).
- La ligne « Strobe » est en flashs par seconde. Exemple lu dans le BeskydBeam : de 0,3 à 20 par seconde. Sur une sélection mixte, chaque modèle prend la vitesse demandée, ramenée à ce qu'il sait faire.
- Sur le plan, le projecteur clignote à la vraie vitesse. Le curseur Strobe revient donc pour les projecteurs du patch.
- Si softlight ne trouve aucune plage « ouvert » dans le fichier, il garde la valeur de repos comme aujourd'hui, et la vue Patch le signale.

### Contrôle

- Les plages nommées deviennent des boutons : « Reset », « Lampe allumée », « Lampe éteinte »…
- Un clic demande confirmation (« Envoyer Reset à 16 projecteurs ? »), envoie la valeur 5 secondes, puis revient au repos. La plupart des projecteurs demandent quelques secondes de maintien.
- Ces canaux ne sont jamais enregistrés dans une scène, une cue ou une timeline : un reset mémorisé repartirait à chaque lancement.
- Ils marchent en Édition comme en Live : rallumer une lampe pendant un spectacle doit rester possible.

### Les shows et les types déjà là

- Les projecteurs intégrés (Gradateur, LED RGB, LED RGBW, Lyre basique) ne changent pas.
- Un type déjà dans un show a été lu par l'ancien lecteur, et softlight n'a pas gardé le fichier. Il marche exactement comme aujourd'hui, avec ses 15 réglages. Dans la vue Patch, **Mettre à jour le type…** te redemande le fichier GDTF : softlight vérifie que les canaux sont aux mêmes places, puis garde les adresses, les scènes et les valeurs.
- À partir du lot 1, softlight garde le fichier GDTF lui-même dans le show (de 7 à 300 ko pour tes fichiers d'essai). Les lots suivants le relisent sans rien te redemander, et le show reste complet sur une autre machine.

## 2. Les roues en images (lot 2)

- Une roue de gobos s'affiche en vignettes : l'image du fichier quand il en a une, sinon le nom de l'emplacement.
- Une roue de couleurs s'affiche en pastilles de la vraie couleur de chaque filtre.
- Les autres fonctions de la roue (rotation continue, tremblement, demi-couleurs) sont dans le menu de la ligne.
- Sur le plan, le faisceau prend la couleur de l'emplacement choisi.
- Roue d'animation, prisme 2, frost 2 : des lignes comme les autres dès le lot 1 ; le lot 2 n'ajoute que les images.

## 3. La couleur traduite (lot 3)

Fait le 25 décembre 2026 (branche `suite/finitions`) : l'ambre et le CMY, pixel mapping compris. Le blanc d'un RGBA reste sur le rouge, le vert et le bleu ; l'ambre prend ce qui est plus chaud que ce blanc (un orange l'allume seul). Le CMY prend la teinte, le gradateur la luminosité ; un drapeau réglé à la main passe devant la couleur. Reste : la roue seule, le CTO en kelvins.

- **RGB, RGBW** : comme aujourd'hui.
- **Ambre** : il prend la part chaude de la couleur, au lieu de rester à sa valeur de repos.
- **CMY** : cyan, magenta et jaune sont calculés depuis la couleur choisie. Une lyre « CMY + roue » mélange en CMY et laisse sa roue ouverte.
- **Roue seule** : l'emplacement le plus proche de la couleur choisie. Dans un fondu de couleur, la roue saute d'un emplacement à l'autre, sans s'arrêter entre deux filtres.
- **Les autres émetteurs** (lime, UV, cyan…) gardent leur propre ligne, réglée à la main.
- **CTO** : en kelvins quand le fichier les donne.
- Le pixel mapping suit la même traduction : une lyre CMY peut enfin prendre la couleur de l'image sous elle.
- Les notes de la ligne Couleur (« ne peut pas suivre les pastilles ») disparaissent au fur et à mesure.

## 4. Les mêmes degrés pour tous (lot 4)

- Sur une sélection mixte, tu règles en degrés et chaque modèle reçoit la valeur qui lui donne ces degrés. Un modèle qui ne peut pas l'atteindre va à sa limite.
- Les scènes déjà enregistrées ne changent pas : chaque projecteur garde sa propre valeur.
- Le plan dessine l'angle réel du zoom.
- Limite connue : l'amplitude d'un effet au tempo reste en pour cent de la course de chaque modèle. Un même effet de zoom n'ouvre donc pas pareil sur deux modèles.

## 5. Les projecteurs sans description (lot 5)

- À l'import, softlight reconnaît un fichier où tous les canaux s'appellent « DimmerN » et le dit clairement : « Ce fichier ne décrit pas ses canaux (export de Capture). Prends le fichier du fabricant, ou nomme les canaux toi-même. »
- Dans la vue Patch, tu donnes à chaque canal un rôle choisi dans une liste (Intensité, Pan, Tilt, Rouge…) et, si tu veux, ses plages nommées. C'est l'« éditeur simple » du cahier des charges (4.3).
- Tant qu'aucun canal n'est marqué « Intensité », le noir et le master ne coupent pas ce projecteur : la vue Patch le dit déjà.

## Mes choix par défaut

Je pars sur ces choix, sauf avis contraire :

- softlight tient le shutter ouvert tout seul ;
- le noir d'urgence ferme le shutter d'un projecteur sans gradateur ;
- les canaux de contrôle marchent aussi en Live, avec une confirmation ;
- une fonction qui dépend d'un autre canal est expliquée, pas réglée à ta place ;
- des gradateurs numérotés ne comptent jamais d'office comme de la lumière ;
- le fichier GDTF est gardé dans le show ;
- les valeurs enregistrées restent propres à chaque projecteur : aucune scène existante ne change.

## À toi

Pour tester sur du vrai, il me faut les fichiers GDTF des projecteurs que tu utilises le plus : au moins une lyre spot avec CMY et couteaux, une wash LED, une barre LED.

- Ils se trouvent sur gdtf-share.com (compte gratuit) ou sur le site du fabricant. Les exports de Capture ne servent pas (constat 1).
- Pose-les dans un dossier `gdtf-a-tester` à la racine du projet.
- Je ne crée pas de compte et je ne télécharge rien sans ton accord.

Dis-moi aussi quels modèles tu croises le plus souvent : ils passeront en premier dans les tests.

## Le fichier de show et tes deux ordinateurs

Le lot 1 change le fichier une seule fois, pour tous les lots de cette fiche :

- le patch passe au format 3 : fonctions, plages, roues, images et fichier GDTF de chaque type ;
- le canevas passe au format 4 : une valeur possible pour n'importe quel canal, et plus seulement pour 15 réglages ;
- les anciens shows et leurs copies de secours s'ouvrent, sans rien perdre ;
- un softlight plus ancien refuse un show enregistré par le nouveau, avec son message « mets softlight à jour ». Il ne relit pas non plus sa copie de secours, et l'efface dès que tu enregistres ou fermes ce show.

Mets donc à jour le PC et le Mac ensemble avant d'échanger des shows.

## Où dans le code

Le plan de travail tel que je le propose ; il sera précisé lot par lot.

| Partie | Contenu | Où dans le code |
|---|---|---|
| Lecture | Fonctions, plages nommées, unités, roues et images, familles, fonctions qui dépendent d'un autre canal. Toujours tolérant : une bizarrerie devient un avertissement, pas un refus. | `crates/sl-gdtf` (`description.rs`, nouveaux modules pour les roues et les fonctions) |
| Modèle | Un canal porte ses fonctions ; un type porte ses roues. La plage « ouvert » du shutter et les canaux de contrôle sont reconnus ici. | `crates/sl-show` (`fixture_type.rs`, `render.rs`) |
| Fichier | Format 3 : nouvelles tables, fichier GDTF et images gardés ; lecture des formats 1 et 2. | `crates/sl-store` |
| Valeurs | Les réglages par nom de canal remplacent la liste fixe de 16. Les 15 réglages d'aujourd'hui gardent leurs valeurs enregistrées. | `fixtures.rs`, `state.rs`, `model.rs`, `document.rs` |
| Reflet du patch | Lignes, familles, unités et roues de chaque type, calculés une fois par type. | `real_types.rs`, `real_types/channels.rs` |
| DMX | Une seule table pour l'inspecteur et l'envoi, comme aujourd'hui ; shutter tenu ouvert ; canaux de contrôle envoyés puis relâchés. | `patch_bridge.rs` |
| Inspecteur | Lignes génériques, menu des fonctions, pastilles, vignettes, section Contrôle. | `inspector_fixtures.rs` et nouveaux fichiers |
| Patch | Avertissement « fichier sans description », « Mettre à jour le type… », éditeur des rôles de canaux. | `patch_view.rs`, `add_fixtures.rs` |

## Tests prévus

- Chaque fichier d'essai se lit sans refus ; les 5 exports de Capture sont reconnus comme « sans description ».
- BeskydBeam : le shutter part ouvert sans rien toucher ; « Strobe 10 par seconde » tombe dans la fonction strobe ; le noir d'urgence coupe la lumière.
- Un projecteur avec un shutter et sans gradateur est fermé par le noir d'urgence.
- Ce que l'inspecteur propose pour un projecteur du patch est exactement ce qui change sa trame DMX, canal par canal.
- Un canal de contrôle n'entre jamais dans une scène, une cue ou une timeline, et revient au repos après 5 secondes.
- Un show au format d'aujourd'hui s'ouvre et envoie exactement les mêmes trames DMX qu'avant.
- « Mettre à jour le type… » refuse un fichier dont les canaux ne sont pas aux mêmes places, et garde adresses et valeurs sinon.
- Un fichier GDTF de 20 000 canaux ou aux images énormes est lu vite ou refusé avec la raison, sans bloquer la fenêtre.
- Une couleur choisie sur une sélection RGB + CMY + roue donne la bonne trame sur chacun (lot 3).

## À vérifier ensemble

- Avec tes vrais fichiers : chaque ligne de l'inspecteur fait ce qu'elle dit sur le vrai projecteur, notice en main.
- Le shutter s'ouvre tout seul, et le strobe a la même vitesse sur deux modèles.
- Reset et lampe : le projecteur réagit, et rien ne repart au lancement d'une scène.
- Le noir d'urgence coupe tout, y compris un projecteur à lampe sans gradateur.
- Un ancien show s'ouvre comme avant sur le PC et sur le Mac.

## Ce qui est fait (26 novembre 2026)

Demandé après l'essai sur la Varytec Hero Spot 90 : choisir les gobos en images, des palettes de couleur, des boutons plutôt que des pour cent.

| Point | Fait | Ce qui diffère de la fiche |
|---|---|---|
| Lecture | Fonctions, plages nommées, unités, roues avec couleurs et images, fonctions qui dépendent d'un autre canal. | Le fichier GDTF lui-même n'est pas gardé dans le show : ses fonctions, roues et images le sont (le show reste complet sur une autre machine). |
| Fichier | Patch au format 4 (le « format 3 » prévu ici : le 3 a servi aux pixels), canevas au format 5 (palettes). Les anciens shows s'ouvrent et envoient le même DMX. | — |
| Lignes | Un menu des fonctions, les plages nommées en boutons, un curseur dans la fonction, dans son unité. | Les familles restent celles de softlight, plus « Autres » pour les canaux sans attribut connu, huit par type au plus. Le fondu entre deux fonctions ne saute pas encore au milieu. |
| Shutter et strobe | Tenu ouvert tout seul ; Fermé, Ouvert, Strobe en flashs par seconde, autres modes dans un menu ; le plan clignote à la vraie vitesse. | Sans plage « ouvert » dans le fichier, la valeur de repos reste, sans signal dans la vue Patch. |
| Contrôle | Boutons, confirmation, jamais dans une scène ; marche en Live. | La commande est tenue 12 s et non 5 : la Hero Spot 90 veut environ 10 s pour son reset. |
| Roues (lot 2) | Vignettes des gobos, pastilles de la vraie couleur (demi-couleurs en deux), rotation gauche, arrêt, droite et vitesse. | Le faisceau du plan ne prend pas encore la couleur du filtre (sauf par une palette). |
| Palettes | Couleur, Gobo, Position, Faisceau, dans l'inspecteur. Une roue seule prend le filtre le plus proche. | Pas liées : une scène garde ses valeurs quand la palette change. |
| Noir et master | Un projecteur dont la seule lumière est son shutter est fermé par le noir d'urgence et le master à 0, quand le fichier dit où il est fermé ; sinon il n'est jamais forcé ouvert. | La vue Patch ne le dit pas encore. |
| Pas encore | « Mettre à jour le type… », avertissement « fichier sans description », lots 3 à 5. | — |
