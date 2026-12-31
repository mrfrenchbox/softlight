# Lot 1 : l'essai automatique du show complet

31 décembre 2026, branche `suite/essai-automatique`, partie de `suite/donner-mon-avis`. Écrit pour être relu.

## Ce qui est fait et branché

- **Un show joué tout entier, sans fenêtre** (`apps/softlight/src/show_trial/`). Chaque scène, chaque cue et chaque grande timeline, avec le code de l'application : même calcul du DMX, mêmes images. À chaque instant : valeurs dans leurs bornes, rien d'envoyé sur un canal sans projecteur, le noir coupe tout sans faire bouger les lyres. À chaque scène : la sortie montre quelque chose, puis devient toute noire au noir. Pour finir : enregistré et rouvert, le show est le même à la lettre.
- **Deux tailles.** Un petit show fabriqué, essayé avec les autres tests (quelques secondes, sans carte graphique). Un vrai fichier, à la demande :

      cargo test --release -p softlight -- --ignored --nocapture the_whole_show

  Show démo public par défaut. `SOFTLIGHT_SHOW=<fichier>` pour un autre, `SOFTLIGHT_MATERIALS=<dossier>` pour ses matériaux, `SOFTLIGHT_IMAGES=<dossier>` pour garder une image de chaque scène. Le fichier est copié d'abord, jamais modifié. Aucun appareil n'est ouvert : les caméras sont remplacées par une image unie.
- **La mesure de fluidité** : `cargo test --release -p softlight -- --ignored --nocapture a_frame_with_heavy_masks`.

## Défauts trouvés et corrigés

1. **Une source UV, lime ou autre sans canal d'intensité restait allumée au noir**, et ne suivait pas le général. Corrigé dans `Attribute::is_intensity` (`sl-show`). Conséquence : un tel projecteur baisse maintenant avec le général, comme ses autres couleurs.
2. **Glisser à la souris une surface très découpée saccadait** : la découpe est recalculée à chaque image. Elle se fait maintenant par bandes (`fine_mesh.rs`), même dessin, trois fois plus vite.

## Les chiffres

Six murs découpés de 2 600 points chacun, le plan et deux sorties en full HD, version rapide, sur le PC de l'utilisateur (RTX 3090) :

| | Avant | Après |
|---|---|---|
| Au repos | non mesuré à part | 4,1 ms par image (pire : 6,0) |
| Un mur choisi | non mesuré à part | 4,2 ms (pire : 6,2) |
| Un mur glissé à la main | 23,7 ms, soit 42 images par seconde | 10,9 ms, soit 92 images par seconde (pire : 13,8) |

Les 22 images par seconde vues pendant une soirée ne sont pas reproduites ici : autre ordinateur, sans doute. Pas mesuré sur un portable. La mesure échoue au-dessus de 20 ms.

## Résultats

- **Show démo public** : 24 scènes, 102 cues, 3 grandes timelines, 4 sorties, 789 images attendues et vues. 0 défaut.
- **Copies de huit vrais shows de l'utilisateur**, sur son PC, rien n'en est gardé dans le dépôt : six se jouent en entier avec 0 défaut (jusqu'à 49 scènes et 260 cues) ; un septième ne signale que ses médias, déplacés depuis ; le huitième est vide.
- **« Donner mon avis »** : vue en images hors écran, trois cas (une idée, un problème, un essai de matériel). Lisible, rien à corriger.
- Tests : 2 273 réussis, 0 raté, 8 à la demande (2 262 avant le lot). `clippy` sans avertissement, la version Windows compile.

## Choix faits sans l'utilisateur, à valider

- Le grand essai se lance à la demande, avant chaque version ; le petit tourne avec les tests ordinaires.
- Fluidité : 60 images par seconde visées ; sous 50, c'est un défaut.
- Les petites gênes sont corrigées tout de suite, les autres notées.
- La liste pour l'utilisateur tient en dix lignes : `docs/essai-a-cocher.md`. Elle remplace les deux longues listes pour l'essai de l'écran. Le matériel : `docs/essais-materiel.md`.

## Ce que l'essai ne dit pas

- Rien n'a été vu dans la fenêtre ni sur du vrai matériel. La souris et les menus ne sont pas essayés.
- Les images sont vérifiées « pas noires », pas « belles ».
- Le son, le tempo suivi à l'oreille, les contrôleurs et le téléphone sont débranchés.
- Une image sur quatre est calculée pendant qu'une scène joue, pour aller plus vite ; le DMX est vérifié à chaque fois.

## Idée notée, codée depuis

Un show déplacé avec son dossier demande toujours où sont ses médias. Depuis, le bouton « Les chercher pour moi » cherche dans le dossier du show.
