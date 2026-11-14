# Créer des effets et des shows dans softlight

Guide pratique, sur le modèle de MadMapper. Tout ce qui suit s'essaie dans la maquette (`cargo run --release -p spike-ui-design`), sauf ce qui est marqué « à venir ».

## Les briques

| Brique | Ce que c'est | Où |
|---|---|---|
| **Média** | Une image qui se joue : image fixe, vidéo, matériau (générateur), flux live | Onglet Médias |
| **Effet** | Un traitement posé sur le média d'une surface : miroir, kaléidoscope, strobe… | Onglet Médias, catégorie Effets |
| **Surface** | Une forme sur le plan qui joue un média : quad, triangle, cercle, forme libre, masque | Onglet Surfaces |
| **Sortie** | Un écran LED ou un vidéoprojecteur : il diffuse la zone du plan encadrée en bleu | Onglet Sorties |
| **Projecteurs** | Lyres, wash, barres LED : couleur, intensité, mouvement, pixel mapping | Onglets Lyres, Wash, Barres LED |
| **Scène** | Tous les réglages mémorisés, avec éventuellement une timeline qui tourne dedans | Panneau du bas |
| **Cue** | Quelques réglages ou une animation, lancés par-dessus la scène | Panneau du bas |

Le chemin d'une image : **média → surface → sortie**. On ne met jamais un média « sur l'écran » : on le joue sur une surface, et la sortie diffuse la zone où se trouve cette surface.

## 1. Poser ses surfaces et ses sorties (une fois par salle)

1. Onglet **Surfaces** : ajoute un quad (bouton ou touche Q), glisse ses quatre poignées sur le mur, l'écran ou l'objet réel. Pour une forme précise, importe un SVG.
2. Onglet **Sorties** : chaque vidéoprojecteur ou écran LED a un cadre bleu pointillé. Glisse le cadre et ses coins pour couvrir ce que cet appareil doit montrer ; choisis son écran physique et sa résolution dans l'inspecteur, où un aperçu montre exactement ce qui sort.
3. Ces formes et ces cadres sont **communs à tout le show** : une correction faite sur place vaut pour toutes les scènes.

## 2. Jouer des médias sur les surfaces

1. Glisse un média de l'onglet Médias sur une surface du plan. Ou sélectionne la surface et choisis son média dans l'inspecteur.
2. Pour un matériau (Plasma, Vagues, Tunnel…), clique-le dans l'onglet Médias : l'inspecteur montre un aperçu, une explication et ses réglages (vitesse, taille, couleurs). Les vitesses suivent le tempo.
3. Pour ajouter un effet, glisse-le sur la surface, ou « Ajouter un effet » dans l'inspecteur de la surface. Les effets s'appliquent de haut en bas ; chacun a son curseur.

## 3. Faire suivre l'image aux projecteurs (pixel mapping)

- Sélectionne des barres LED ou des wash, coche « Pixel mapping » : chaque projecteur prend la couleur de l'image qui passe sous lui.
- Une surface peut servir uniquement à ça : dans la démo, « Contenu LED (pixel mapping) » n'est dans aucune sortie ; seules les barres LED et les wash la lisent.

## 4. Enregistrer des scènes

1. Règle tout en direct : médias, effets, couleurs, intensités, mouvements.
2. « Enregistrer » (Ctrl+S) : tout ce qui joue devient une nouvelle scène.
3. Si tu modifies ensuite quelque chose, une puce « Modifié » apparaît à côté du réglage et un point orange sur la scène ; « Mettre à jour » (Ctrl+U) réécrit la scène, « Revenir à la scène » annule.
4. Clic sur une scène pour la lancer (fondu réglable), Go (G) pour passer à la suivante, touches 1 à 9.

## 5. Faire vivre une scène avec sa timeline

1. Double-clique une scène : sa timeline s'affiche à droite du panneau du bas.
2. Sélectionne ce que tu veux animer (une surface, des projecteurs, un média), puis « Animer un réglage ».
3. Double-clic dans un couloir pour ajouter une clé ; glisse les clés dans le temps et en hauteur ; clic droit pour en supprimer une.
4. « En boucle » : la scène tourne seule, calée sur le tempo (1, 2, 4 ou 8 mesures). Exemple : la scène « Couplet » fait respirer le mur gauche et change la couleur du premier wash.

## 6. Lancer des cues par-dessus

- Sélectionne des projecteurs ou une surface, règle-les, puis « Nouvelle cue avec ces réglages » (inspecteur, clic droit ou panneau du bas).
- Clic sur une cue pour la lancer ou l'arrêter. Elle passe par-dessus la scène sans l'effacer ; si deux cues touchent le même réglage, la plus récente gagne. La puce du réglage indique « Cue … ».
- Une cue peut avoir sa propre animation qui se joue une fois : la démo « Flash écran » fait un flash blanc qui s'éteint en deux temps.

## 7. Jouer au contrôleur

- Clic droit sur un réglage, puis « Apprendre MIDI », puis bouge un bouton de ton contrôleur (dans la maquette, touche M pour simuler).
- Panneau du bas, menu « Liste de contrôle » : tout ce qui est assigné.
- Tout réglage animable par une timeline peut aussi être tenu à la main par un contrôleur.

## À venir

- **Écrire ses propres matériaux** (panneau « Éditeur de matériaux ») : GLSL compatible ISF, aperçu en direct, accès à des milliers de matériaux gratuits.
- **Effets réactifs à la caméra** : silhouette, mouvement, position d'une personne, comme sources prêtes à l'emploi, utilisables comme masque ou pour piloter n'importe quel réglage.
- **Grande timeline du show** avec l'audio et le timecode, qui enchaîne scènes et cues.
- **Mode simple** avec grille de lancement, pour un opérateur occasionnel.
- **Mapping sur objets 3D**, avec le visualiseur 3D.
