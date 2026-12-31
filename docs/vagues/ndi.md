# Lot 5 : des images par le réseau, avec NDI

31 décembre 2026, branche `suite/ndi-spout-syphon`, partie de `suite/telephone-et-controleur`. Écrit pour être relu. **Essayé avec le vrai NDI 6.4 le 31 décembre**, avec l'accord de l'utilisateur, aller et retour sur ce PC. Pas encore avec un autre logiciel ni un autre ordinateur.

## Ce qui est fait et branché

- **Recevoir** : les sources du réseau sont dans « Ajouter une caméra », et se jouent comme une caméra.
- **Envoyer** : « Envoyer aussi en NDI » dans l'inspecteur d'une sortie. L'image est celle de l'écran, avec son calage.
- **NDI absent** : softlight le dit en une ligne, et rien d'autre ne change. Il n'est ni livré ni téléchargé.
- **Noir d'urgence** : il part tout de suite, sans attendre la carte graphique. Une image noire part aussi en dernier.

## Pas fait : Spout et Syphon

Ils partagent une image entre deux logiciels du **même** ordinateur, ce que NDI fait aussi.

- **Spout** (Windows) passe par la carte graphique, avec du code qui peut planter tout softlight. Essayé avec Wine sur ce PC : pas de carte graphique sans écran, donc aucun essai possible. Je n'ai pas écrit ce code à l'aveugle.
- **Syphon** (Mac) : même raison, et il faudrait le fabriquer et le livrer dans l'application.

À reprendre sur un PC Windows et sur le Mac, si NDI ne suffit pas.

## À relire en premier

`crates/sl-ndi/src/raw.rs` : le premier code `unsafe` de softlight, obligatoire pour appeler une bibliothèque en C. Il est seul dans son fichier, et chaque endroit dit pourquoi il est sûr. Partout ailleurs, `unsafe` reste interdit.

Ensuite `ndi_output.rs` : le noir d'urgence et la fin.

## Choix faits sans l'utilisateur, à valider

- NDI s'ajoute à l'écran de la sortie, il ne le remplace pas. Il suit le bouton « Vidéo ».
- Une image n'est fabriquée que si un logiciel la lit : 76 par seconde au plus.
- Le « Retard » d'une sortie ne s'applique pas à NDI.
- Dupliquer une sortie ne copie pas l'envoi NDI.
- Une source reçue est prise en pleine qualité, sans réglage de taille.
- Le nom suit celui de la sortie : « softlight - VP face ». Le changer coupe la source, une seconde après la dernière lettre.

## Limites connues

- Toutes les fenêtres de softlight cachées ou réduites, l'image envoyée se fige. C'est déjà le cas des fenêtres des sorties. Gênant avec MadMapper en plein écran sur le même ordinateur : à voir à l'essai.
- Pas de son, pas de contrôle de caméra motorisée.
- Un show avec une source NDI, ouvert dans un softlight plus ancien, y cherche une caméra de ce nom et ne la trouve pas. Le show s'ouvre.

## Vérifié, vu, à essayer

- **Par des tests** : 2 446 réussis, 0 raté, 13 à la demande (2 428 après le lot 4). `clippy` sans avertissement, la version Windows compile ; `sl-ndi` compile aussi pour Mac.
- **Avec un faux NDI**, fait d'après les en-têtes publics du vrai et chargé de la même façon : aller et retour sur la vraie carte graphique, noir compris.
- **Mesuré** : une sortie Full HD coûte 0,11 ms par image à la fenêtre ; 300 images reçues sur 300. Le travail de compression du vrai NDI n'est pas compté.
- **Show démo public** joué en entier : 0 défaut.
- **Vu en images hors écran** : le menu, les réglages, la case de la sortie.
- **Avec le vrai NDI 6.4** (`crates/sl-ndi/tests/real.rs`, à la demande) : source trouvée en 1,5 s, 60 images par seconde en Full HD, noir d'urgence reçu en 2 ms. La compression de NDI baisse un peu les couleurs vives : un bleu de 255 revient à 240.
- **Attend un autre logiciel et un autre ordinateur** : voir `docs/essais-materiel.md`.
