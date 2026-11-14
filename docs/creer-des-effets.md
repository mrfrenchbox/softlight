# Créer des effets dans softlight

Guide pratique, du plus simple au plus avancé. Tout ce qui suit s'essaie déjà dans la maquette (`cargo run --release -p spike-ui-design`), sauf les niveaux 4 et 5.

## Les briques

| Brique | Ce que c'est | Exemple |
|---|---|---|
| **Média** | Une image qui se joue : image fixe, vidéo, matériau, flux live | Une vidéo de fumée, le matériau « Plasma », la caméra NDI |
| **Effet** | Un traitement posé par-dessus un média | Miroir, Kaléidoscope, Strobe au tempo |
| **Look** | Un média + une pile d'effets, ou pour des projecteurs une couleur et un mouvement | « Plasma + Kaléidoscope » |
| **Piste** | Une ligne de la grille : elle joue un look à la fois | Piste Écran, piste Barres LED |
| **Surface** | Une forme posée sur le plan qui affiche une image | Le mur gauche, une pyramide, un ballon |

La bibliothèque (à gauche) range les médias comme MadMapper :

- **Images** : PNG, JPEG. Pour un logo, un fond, un décor.
- **Vidéos** : fichiers lus en boucle (MP4, MOV, AVI, MKV, WebM).
- **Matériaux** : de petits programmes qui dessinent l'image en direct. Rien n'est enregistré, tout se recalcule à chaque image : chaque curseur change le résultat immédiatement, et tout peut suivre le tempo.
- **Flux live** : caméra USB, caméra réseau NDI, autre logiciel par Spout (Windows) ou Syphon (Mac). Simulés dans la maquette.
- **Effets** : à empiler sur un look.

Pour importer tes propres fichiers, glisse-les dans la fenêtre : les images et vidéos rejoignent la bibliothèque, les SVG deviennent des surfaces.

## Niveau 1 — Choisir et régler un matériau

1. Clique un matériau dans la bibliothèque (par exemple « Vagues »).
2. L'inspecteur à droite montre un aperçu en direct, une explication et ses réglages : vitesse, taille, couleurs. Les vitesses suivent le tempo affiché en haut.
3. Clique « Jouer maintenant sur Écran » : il passe à l'écran, sur le plan et sur les surfaces qui affichent la piste Écran.

C'est l'équivalent des Materials de MadMapper.

## Niveau 2 — Empiler des effets

1. Glisse un effet (par exemple « Miroir ») sur une case de la grille : il s'ajoute à la pile de ce look.
2. Double-clique la case : l'inspecteur montre l'image du look, puis ses effets de haut en bas, chacun avec son curseur.
3. L'ordre compte : un miroir puis un kaléidoscope ne donne pas la même chose qu'un kaléidoscope puis un miroir. La flèche fait passer un effet avant le précédent ; la poubelle le retire.

Exemples à essayer :

- Vidéo « Cellules » + Miroir + Coloriser : un motif symétrique d'une seule couleur.
- Matériau « Tunnel » + Strobe au tempo : un tunnel qui flashe en rythme.
- Image « Fractale fixe » + Défilement + Ondulation : une image fixe qui devient vivante.

## Niveau 3 — Faire suivre l'image par les projecteurs (pixel mapping)

Le plan est aussi le canevas de pixel mapping. L'image de la piste Écran est visible en transparence sous tout le plan.

- Un look de projecteurs avec « Suivre l'image de l'écran » colore chaque projecteur avec ce qui se trouve sous lui. Exemple : le look « Suit l'écran » des barres LED.
- Un look qui a sa propre image (par exemple « Arc-en-ciel » sur la piste Barres LED) colore ses projecteurs avec sa propre image, sans toucher l'écran.

## Niveau 4 — Écrire son propre matériau (à venir)

Dans le vrai logiciel, un matériau est un petit programme graphique (un « shader », en GLSL), comme dans MadMapper. Il reçoit la position du pixel, le temps et le tempo, et renvoie une couleur. Les curseurs de l'inspecteur sont générés automatiquement à partir de ses paramètres.

Prévu :

- un éditeur intégré, avec l'aperçu qui se met à jour pendant qu'on tape ;
- la compatibilité avec le format libre ISF, qui donne accès à des milliers de matériaux gratuits déjà écrits ;
- un assistant qui écrit un premier jet à partir d'une description en français.

## Niveau 5 — Effets réactifs à la caméra et nœuds (à venir)

- Des sources caméra prêtes à l'emploi : silhouette, mouvement, position d'une personne, utilisables comme masque ou comme signal sur n'importe quel paramètre.
- Plus tard, un éditeur de nœuds façon TouchDesigner pour inventer ses propres chaînes.

## Les surfaces (mapping vidéo)

- **Ajouter** : boutons quad, triangle, cercle au-dessus du plan, touche Q, ou clic droit dans le vide.
- **Ajuster** : sélectionne la surface, puis glisse ses poignées rondes pour la caler exactement sur le mur, l'écran ou l'objet réel. Glisse l'intérieur pour la déplacer.
- **Choisir l'image** : glisse un média de la bibliothèque sur la surface, ou choisis dans l'inspecteur une piste (elle suit la grille) ou un média fixe.
- **Calques** : la liste « Surfaces · calques » se lit de haut en bas ; une surface plus haut passe devant. Les flèches changent l'ordre.
- **Masques** : coche « Masque » pour qu'une forme cache en noir ce qui est dessous. Exemple : « Masque poutre » qui coupe la pyramide là où passe une poutre.
- **SVG** : importe un dessin (Illustrator, Inkscape, plan DAO) pour obtenir des formes précises ; exporte tes surfaces en SVG (en centimètres) pour les retravailler ailleurs.

Le mapping sur un objet en 3D (un modèle 3D calé sur l'objet réel en pointant quelques points de repère) arrive avec le visualiseur 3D, après les bases.
