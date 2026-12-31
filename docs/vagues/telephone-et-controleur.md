# Lot 4 : le téléphone, le contrôleur et MadMapper, sans matériel

31 décembre 2026, branche `suite/telephone-et-controleur`, partie de `suite/projecteurs`. Écrit pour être relu. **Aucun vrai contrôleur, aucun vrai MadMapper, aucun vrai téléphone.**

## Défauts trouvés et corrigés

- **Contrôleur MIDI sous Linux** : son nom contenait le numéro donné par le système (« 28:0 »). Rebranché dans un autre ordre, il perdait ses réglages. Le numéro est retiré, aussi dans les anciens shows.
- **MIDI sous Linux** : softlight se voyait lui-même dans la liste des contrôleurs. Ses propres ports sont cachés.
- **OSC, bouton de MadMapper** : le relâcher (0) lançait la scène une deuxième fois, ou déplaçait le premier temps. Il est ignoré.
- **OSC, les deux mènent** : un tempo ou une couleur revenus arrondis passaient pour un nouvel ordre. L'écho est reconnu à peu près.
- **Page du téléphone, couché** : il ne restait qu'une rangée de cases, coupée en deux. Le bas tient maintenant sur une ligne.

## Les essais, à relancer quand on veut

- **MIDI** : un port MIDI virtuel, du vrai port jusqu'au show (apprendre, piloter, voyants, débrancher, rebrancher). Linux seulement, à la demande : `cargo test -p softlight --bin softlight -- --ignored virtual_controller`. Il ne parle que sur le canal 16.
- **OSC** : un faux MadMapper sur le réseau de l'ordinateur, dans les deux sens, avec les tests ordinaires (`apps/softlight/src/osc/tests/madmapper.rs`). Il suit la documentation publique de MadMapper 6, pas MadMapper lui-même.
- **Téléphone** : la page a été pilotée dans un navigateur sans fenêtre, écran tactile de 360 × 780, debout et couché. Ce script n'est pas dans le dépôt : il demande Brave. L'exemple `page` de `sl-remote` prend maintenant un port (`-- 8799`).
- **Appli Android** : ses tests passent (`PlaceTest`). **Elle n'a pas été fabriquée ici** : les outils Android ne sont pas sur ce PC. GitHub la fabriquera quand la branche sera envoyée. Pas d'émulateur non plus.

## La fiche pour un collègue

`docs/fiche-madmapper.md` : une page, avec les ports, les adresses, qui mène et quoi vérifier. Le port d'entrée de MadMapper est 8010 ou 8000 selon la source : la fiche dit de regarder dans ses préférences.

## Choix faits sans l'utilisateur, à valider

- `/softlight/scene/3` et `/softlight/downbeat` avec 0 ne font rien. `/softlight/scene` avec un numéro ne change pas.
- Écho reconnu à 0,06 BPM et 2 points de couleur sur 255 près. Un vrai changement plus petit que ça, juste après un envoi, est donc pris pour un écho.

## Limites connues

- Un contrôleur n'a pas le même nom sous Windows et sous Linux : ses réglages ne passent pas de l'un à l'autre avec le show.
- MadMapper a ses propres adresses toutes faites (`/master/Global_BPM/BPM`…). softlight ne les parle pas : il faut relier les siennes à la main, une fois.

## Vérifié, vu, à essayer

- **Par des tests** : 2 428 réussis, 0 raté, 12 à la demande (2 420 après le lot 3). `clippy` sans avertissement, la version Windows compile.
- **Show démo public** joué en entier : 0 défaut.
- **Vu en images** : la page du téléphone, debout et couchée.
- **Attend le vrai matériel** : contrôleur, MadMapper, téléphone, clé de signature. Voir `docs/essais-materiel.md`.
