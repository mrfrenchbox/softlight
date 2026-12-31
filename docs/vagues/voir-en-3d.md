# Lot 6 : voir le show en 3D

31 décembre 2026, branche `suite/voir-en-3d`, partie de `suite/ndi-spout-syphon`. Écrit pour être relu. **Jamais ouvert dans BlenderDMX** : Blender n'est pas sur ce PC, et rien n'y a été installé.

## Ce qui est fait et branché

- **Exporter en 3D** : bouton dans la vue Patch, dans l'inspecteur et dans la palette (Ctrl+K). softlight écrit un fichier MVR : chaque projecteur à sa place, avec son nom, son numéro, son mode, son adresse et son fichier GDTF.
- **Hauteur et accroche** : section « En 3D » de l'inspecteur, pour un ou plusieurs projecteurs. Hauteur, accroché ou posé, inclinaison (projecteurs fixes), sens (lyres). Ctrl+Z marche.
- **Fichiers d'origine gardés** : un GDTF choisi dans « Ajouter des projecteurs » est copié tel quel dans la bibliothèque. L'export prend ce fichier, donc la vraie forme.
- **Types intégrés, ou créés dans l'éditeur** : ils partent aussi, avec une forme simple. softlight dit lesquels.
- **Hors patch** : laissés de côté, et comptés dans le message.

Mode d'emploi : `docs/fiche-3d.md`.

## Pas fait

- Les surfaces, les écrans et les structures ne sont pas dans le fichier.
- Pas de vue 3D dans softlight dans ce lot. Faite ensuite, à la demande de l'utilisateur : `vue-3d.md`.
- softlight ne lit pas les fichiers MVR.

## Choix faits sans l'utilisateur, à valider

- Par défaut, tout est accroché à 4 m. Les anciens shows s'ouvrent ainsi.
- Les GDTF d'origine sont dans la bibliothèque de l'ordinateur, pas dans le show : un fichier fait souvent plusieurs mégaoctets, et la copie de secours est réécrite toutes les minutes. Sur un autre ordinateur sans ce fichier, la forme est simple.
- Le fichier d'origine ne sert que si les modes utilisés ont exactement les mêmes canaux que dans le show.
- Le point zéro de la 3D est au milieu du nez de scène, au sol.
- Le format du show reste le 9, celui du lot 2, pas encore publié.

## À relire en premier

- `crates/sl-gdtf/src/mvr.rs` : le calcul des angles (`axes`).
- `apps/softlight/src/export_3d.rs` : le choix du fichier de chaque type (`is_served_by`).

## Raccourci assumé

`Plan::export` relit toute la bibliothèque à chaque export (`// shortcut:`). La fenêtre attend pendant ce temps ; la lumière continue, et l'export est refusé en Live.

## Vérifié, vu, à essayer

- **Par des tests** : 2 464 réussis, 0 raté, 14 à la demande (2 446 après le lot 5). `clippy` sans avertissement, la version Windows compile.
- **Relu par un autre programme** : `pymvr` et `pygdtf`, les lecteurs de BlenderDMX, retrouvent les 16 projecteurs d'un plan d'essai (tous les types intégrés et la Hero Spot 90), avec le bon mode et la bonne adresse. Un défaut trouvé et corrigé ainsi : un nom de fichier avec un accent n'était pas retrouvé.
- **Refaire ce contrôle** : `SOFTLIGHT_MVR=<dossier> cargo test -p softlight export_3d` y écrit `plan.mvr`.
- **Show démo public** joué en entier : 0 défaut.
- **Vu en images hors écran** : la section « En 3D », la vue Patch.
- **Attend BlenderDMX** : les formes, le sens du pan et du tilt, la lumière en direct. Voir `docs/essais-materiel.md`.
