# Suite du lot 6 : une vue 3D dans softlight

31 décembre 2026, branche `suite/spout-et-syphon`. Écrit pour être relu. Demandé par l'utilisateur : voir en direct les projecteurs qui jouent, comme point de repère, **et** garder l'export vers BlenderDMX pour préparer à la maison.

## Ce qui est fait et branché

- **Fenêtre « Vue 3D »** : menu ☰, Ctrl+K, vue Patch, section « En 3D » de l'inspecteur. Glisser tourne, la molette approche, clic droit déplace. Boutons « Public », « De côté », « Dessus ».
- **En direct** : couleur, intensité, strobe, pan et tilt là où sont les moteurs, zoom, iris, frost, prisme, pixels des barres avec leur image.
- **Noir, général et bouton « Laser »** respectés. Un laser retenu n'est pas dessiné, et la vue le dit.
- **Mêmes places que l'export MVR** (`export_3d::place`), et degrés lus dans le fichier du projecteur quand il les donne.

## Pas fait

- Les surfaces, les écrans, les structures et les dessins des gobos.
- Une fenêtre à part, à mettre sur un deuxième écran : elle reste dans la fenêtre de softlight.
- La place de la vue n'est pas gardée d'une fois à l'autre.

## Choix faits sans l'utilisateur, à valider

- Dessinée avec les outils de l'interface, sans moteur 3D : rien de plus à livrer, et ça marche sur une petite carte.
- Sans degrés dans le fichier : 540° de pan, 270° de tilt, un faisceau de 4 à 35° (spot) ou de 10 à 60° (wash).
- Un faisceau s'arrête au sol, ou à 12 m ; celui d'une barre, à 3,5 m.

## Vérifié, vu, à essayer

- **Par des tests** : place, sens et angle des faisceaux, prisme, barre, laser, noir, général, ouverture de la fenêtre.
- **Mesuré** : 200 projecteurs allumés, 3 ms par image. Fermée, la vue ne coûte rien.
- **Vu en images hors écran** : public, côté, dessus, noir.
- **À essayer** : le sens du pan et du tilt d'une vraie lyre. S'il est faux, « Tournée de » dans « En 3D ».

## Tout le travail de cette branche

2 503 tests réussis, 0 raté, 14 à la demande (après la relecture). `clippy` sans avertissement, la version Windows compile et se lance.
