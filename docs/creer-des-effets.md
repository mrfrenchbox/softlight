# Créer des effets et des shows dans softlight

Guide pratique, sur le modèle de MadMapper. Tout ce qui suit s'essaie dans le logiciel (`cargo run -p softlight --release`), sauf ce qui est marqué « à venir ». Écrit d'abord pour la maquette (`spikes/ui-design`), qui garde ses anciens onglets (Wash, Barres LED) : les onglets Lyres et Fixes, la taille du plateau et l'inspecteur du vrai type n'existent que dans le logiciel. Mode d'emploi complet : [softlight.md](softlight.md).

## Les briques

| Brique | Ce que c'est | Où |
|---|---|---|
| **Média** | Une image qui se joue : image fixe, vidéo, matériau (générateur), flux live | Onglet Médias |
| **Effet** | Un traitement posé sur le média d'une surface : miroir, kaléidoscope, strobe… | Onglet Médias, catégorie Effets |
| **Surface** | Une forme sur le plan qui joue un média : quad, triangle, cercle, forme libre, masque | Onglet Surfaces |
| **Sortie** | Un écran LED ou un vidéoprojecteur : il diffuse la zone du plan encadrée en bleu | Onglet Sorties |
| **Projecteurs** | Lyres (spot, beam, wash, hybride) et projecteurs fixes (barres LED, PAR, gradateurs, blinders, strobes) : couleur, intensité, mouvement, pixel mapping | Onglets Lyres, Fixes |
| **Scène** | Tous les réglages mémorisés, avec éventuellement une timeline qui tourne dedans | Panneau du bas |
| **Cue** | Quelques réglages ou une animation, lancés par-dessus la scène | Panneau du bas |

Le chemin d'une image : **média → surface → sortie**. On ne met jamais un média « sur l'écran » : on le joue sur une surface, et la sortie diffuse la zone où se trouve cette surface.

## 1. Poser ses surfaces et ses sorties (une fois par salle)

D'abord, **le plateau à la taille du lieu** : clique dans le plan vide, l'inspecteur montre « Plateau ». Tape la largeur et la profondeur, garde le point fixe « axe + nez de scène », puis « Appliquer ». « Tout voir » (touche Origine) cadre le plateau et tout ce qui est posé à côté.

1. Onglet **Sorties** : chaque vidéoprojecteur ou écran LED a un cadre bleu pointillé. Glisse le cadre et ses coins pour couvrir ce que cet appareil doit montrer. Dans l'inspecteur, choisis l'écran du projecteur sous « Diffusion » : la sortie s'ouvre en plein écran dessus (en mode Édition, Échap la retire ; en Live, Échap ne fait rien). Mets la mire « Grille » pour caler le projecteur, puis « Adapter au format ». Un vidéoprojecteur accroché à l'envers demande « Rotation » 180°, pas « Miroir vertical » ; 90° ou 270° pour un vidéoprojecteur posé sur le côté. Les infobulles le rappellent.
2. Active le **curseur sur les sorties** (bouton croix du plan, ou touche C). La croix de ta souris, la surface sélectionnée et ce que tu dessines apparaissent sur le décor lui-même.
3. Onglet **Surfaces**, pour poser les surfaces :
   - Ajoute un quad (touche Q) et glisse ses quatre poignées sur le mur, l'écran ou l'objet réel.
   - Ou dessine-le **point par point** : touche Maj+Q, puis clique ses 4 coins directement sur ce que tu vois projeté.
   - Pour une forme précise, utilise le **stylo** (touche P) : clique chaque point, puis reclique le premier pour fermer. Les points s'aimantent aux coins des autres surfaces, pour que les formes se touchent sans trou. Maj donne un bord bien droit, Retour arrière enlève le dernier point.
   - Tu peux aussi importer un SVG.
   - **Placer les coins facilement** : en mode Édition, les coins de *toutes* les surfaces s'attrapent directement, sans sélectionner d'abord (un rond s'allume sous la souris). En glissant, le coin s'aimante aux coins des autres surfaces et des sorties, et s'aligne avec eux (traits verts) ; **Alt** coupe l'aimant, **Ctrl** donne un déplacement fin. Le coin choisi se déplace aussi aux **flèches du clavier** (Maj : ×10), et ses coordonnées exactes se tapent dans l'inspecteur (« Coins »).
   - **Clic droit sur une surface** (comme dans MadMapper) : l'image s'y place **Étirée**, **Remplie** (elle garde ses proportions, ce qui dépasse est coupé) ou **Entière** (le reste laisse voir ce qui est dessous, noir s'il n'y a rien) ; la surface prend **le format du média**, **remplit une sortie** ou se **remet droite** ; dans un groupe, une seule image s'**étale** sur toutes ses surfaces ; « Zoomer sur la surface » cadre la vue dessus. Les mêmes boutons sont dans l'inspecteur, section « Ajuster ».
4. **Découper** une partie à ne pas éclairer (une porte, une fenêtre, un musicien) : sélectionne la surface, puis « Découpes » dans l'inspecteur. « Rectangle » pose une découpe à 4 coins carrés orange à glisser ; « Point par point » la dessine au stylo. La découpe suit la surface quand tu la déformes. Exemple dans la démo : la porte du mur gauche.
5. **Support courbe ou inégal** (colonne, toile qui ondule) : dans l'inspecteur de la surface, section Calage, choisis une « Grille fine ». Des losanges violets apparaissent ; glisse-les là où l'image doit épouser le support. « Bords adoucis » fond l'image vers le noir près des bords et des découpes, pour cacher un calage imparfait. « Image dans la surface » zoome, décale ou tourne l'image sans toucher à la forme.
6. Si deux projecteurs se recouvrent, règle le **fondu de bord** de chacun (gauche ou droite, avec le gamma) jusqu'à ce que la bande de recouvrement disparaisse.
7. Ces formes, découpes, cadres et réglages de sortie sont **communs à tout le show** : une correction faite sur place vaut pour toutes les scènes.

## 2. Jouer des médias sur les surfaces

1. Glisse un média de l'onglet Médias sur une surface du plan. Ou sélectionne la surface et choisis son média dans l'inspecteur.
2. Pour un matériau (Plasma, Vagues, Tunnel…), clique-le dans l'onglet Médias : l'inspecteur montre un aperçu, une explication et **ses propres réglages** (Plasma : vitesse, taille des formes, teinte, variété des couleurs, contraste ; Stroboscope : flashs par mesure, durée, couleur…). Les vitesses suivent le tempo.
3. Pour ajouter un effet, glisse-le sur la surface, ou « Ajouter un effet » dans l'inspecteur de la surface. Les effets s'appliquent de haut en bas ; chacun a son curseur.
4. **Même média, réglages différents selon l'endroit** : clique la surface. Sous « Réglages de … ici », change la vitesse ou la taille pour cette surface seulement. Les réglages du média lui-même (clic sur le média) valent pour toutes les surfaces qui n'ont pas les leurs. Pour une vraie variante, « Dupliquer (variante) » dans l'inspecteur du média.
5. Chaque réglage a deux boutons à droite. Le **piano** l'assigne à un bouton MIDI. Le **métronome** le fait bouger au tempo : choisis la forme (sinus, rampe, créneau, aléatoire), la durée en mesures et l'amplitude. Tout cela est mémorisé dans la scène.
6. **Groupes** (onglet Groupes) : un groupe peut réunir des surfaces et des projecteurs. On peut y mettre le même média sur toutes les surfaces, ou cocher « Étaler une seule image sur tout le groupe » pour que les surfaces forment un seul grand écran.

## 3. Faire suivre l'image aux projecteurs (pixel mapping)

- Sélectionne des barres LED ou des wash, coche « Pixel mapping » : chaque projecteur prend la couleur de l'image qui passe sous lui, sur le plan et en DMX. Une barre LED pixel par pixel prend la couleur sous chacun de ses pixels. Une lyre CMY suit aussi : la couleur sur ses drapeaux, la luminosité de l'image sur son gradateur. Une lyre à roue seule ne suit pas encore.
- Une surface peut servir uniquement à ça : dans la démo, « Contenu LED (pixel mapping) » n'est dans aucune sortie ; seules les barres LED et les wash la lisent.

## Régler les lyres comme sur une console

- Toutes les lyres sont dans l'onglet **Lyres**, spots et wash ensemble, rangées par modèle ; les pastilles du haut filtrent la liste sans toucher à la sélection. Dans la démo, les wash sont le groupe « Lyres contre », les spots « Lyres face ».
- Sélectionne des lyres (clic, Maj+clic, « Sélectionner le groupe », ou « Sélectionner les N » sous un modèle). L'inspecteur range leurs attributs par familles repliables : Dimmer, Position, Couleur, Gobo, Faisceau, Focus. Chaque lyre ne montre que ce que son vrai type a : une lyre sans gobo n'a pas de ligne Gobo.
- Avec des modèles différents, l'inspecteur montre tout ce qu'a la sélection. Un compte discret après la valeur (« 16/40 ») dit que la ligne ne touche que les lyres qui ont ce réglage. Les pastilles de l'en-tête (« MegaPointe × 16 · MAC Aura XB × 24 ») gardent un seul modèle d'un clic, ou le retirent avec Maj + clic.
- Les positions (Public, Centre, Ciel…) placent pan et tilt et arrêtent les mouvements ; elles ne visent que les lyres qui ont pan et tilt.
- Le métronome d'un attribut lance un effet sur les lyres de la sélection qui ont ce réglage, dans l'ordre du groupe : « Ensemble » (tous pareil), « Demi-vague » ou « Vague » (décalés l'un après l'autre). Sur une sélection mixte, un effet sur Gobo 1 se répartit sur les seuls spots. Exemple : métronome sur Pan et Tilt pour un ballet, sur Zoom ou Iris pour un effet de faisceau, sur Strobe pour un flash (le curseur Strobe n'existe que pour les projecteurs hors patch, comme ceux de la démo, en attendant la lecture complète des fichiers GDTF).

## 4. Enregistrer des scènes

1. Règle tout en direct : médias, effets, couleurs, intensités, mouvements.
2. « Enregistrer » (Ctrl+Alt+S ; Ctrl+S enregistre le fichier du show) : tout ce qui joue devient une nouvelle scène.
3. Si tu modifies ensuite quelque chose, une puce « Modifié » apparaît à côté du réglage et un point orange sur la scène ; « Mettre à jour » (Ctrl+U) réécrit la scène, « Revenir à la scène » annule.
4. Clic sur une scène pour la lancer (fondu réglable), Go (G) pour passer à la suivante, touches 1 à 9.

## 5. Faire vivre une scène avec sa timeline

1. Double-clique une scène : sa timeline s'affiche à droite du panneau du bas.
2. Sélectionne ce que tu veux animer (une surface, des projecteurs, un média), puis « Animer un réglage ». Pour des projecteurs, il propose les vrais réglages de chacun, pour les 8 premiers de la sélection seulement : le menu le dit. Une piste pour tout un groupe viendra plus tard.
3. Double-clic dans un couloir pour ajouter une clé ; glisse les clés dans le temps et en hauteur ; clic droit pour en supprimer une.
4. « En boucle » : la scène tourne seule, calée sur le tempo (1, 2, 4 ou 8 mesures). Exemple : la scène « Couplet » fait respirer le mur gauche et change la couleur du premier wash.

## 6. Lancer des cues par-dessus

- Sélectionne des projecteurs ou une surface, règle-les, puis « Nouvelle cue avec ces réglages » (inspecteur, clic droit ou panneau du bas). La cue ne garde aucun réglage qu'un projecteur ne peut pas utiliser.
- Clic sur une cue pour la lancer ou l'arrêter. Elle passe par-dessus la scène sans l'effacer ; si deux cues touchent le même réglage, la plus récente gagne. La puce du réglage indique « Cue … ».
- Une cue peut avoir sa propre animation qui se joue une fois : la démo « Flash écran » fait un flash blanc qui s'éteint en deux temps.

## 7. Jouer au contrôleur

- Clic sur le piano à droite d'un réglage, puis bouge un bouton de ton contrôleur (dans la maquette, touche M pour simuler).
- Panneau du bas, menu « Liste de contrôle » : tout ce qui est assigné.
- Tout réglage animable par une timeline peut aussi être tenu à la main par un contrôleur.

## À venir

- **Éditeur de matériaux intégré** (panneau du bas) : le code et l'aperçu côte à côte. En attendant, on écrit déjà ses matériaux ISF dans un éditeur de texte : voir [materiaux-isf.md](materiaux-isf.md).
- **Effets réactifs à la caméra** : silhouette, mouvement, position d'une personne, comme sources prêtes à l'emploi, utilisables comme masque ou pour piloter n'importe quel réglage.
- **Grande timeline du show** avec l'audio et le timecode, qui enchaîne scènes et cues.
- **Mode simple** avec grille de lancement, pour un opérateur occasionnel.
- **Mapping sur objets 3D**, avec le visualiseur 3D.
- **Sortie NDI** de chaque sortie, pour l'afficher sur un projecteur via le réseau, sans câble HDMI depuis l'ordinateur.
- **Laser** avec les mêmes outils : stylo, découpes (zones interdites) et curseur dans le faisceau.
- **Réglages propres à chaque type de sortie** : aujourd'hui « Vidéoprojecteur » et « Écran LED » ont le même calage. Le vidéoprojecteur gardera le fondu de bord et gagnera, par exemple, le trapèze (keystone) ; l'écran LED, la grille de dalles et le pas de pixel (pixel pitch). Détail : [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md), section 3.
- **Vitesse et modes de lecture des vidéos** (une fois, aller-retour, points d'entrée et de sortie), avec le lecteur vidéo définitif (HAP, H.264). Aujourd'hui une vidéo tourne en boucle à son propre rythme.
- **Tous les canaux GDTF** dans l'inspecteur (CMY, couteaux, roue d'animation, vrai shutter et strobe), dans une fiche à part.
