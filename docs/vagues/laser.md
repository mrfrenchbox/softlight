# Lot 2 : le laser comme sortie de projection

31 décembre 2026, branche `suite/laser`, partie de `suite/essai-automatique`. Écrit pour être relu. **Aucun boîtier ni laser réel n'a été essayé.**

## Ce qui est fait et branché

- **Le moteur** (`crates/sl-laser`) : lignes en points, trajets éteints, arrêts dans les coins, nombre de tracés par seconde et avis de scintillement ; formes, alphabet en traits, fichiers `.ild` ; garde-fous ; un fil par boîtier.
- **Une sortie de type « Laser »** (onglet Sorties), avec sa zone carrée sur le plan, ses coins, ses miroirs, sa mire, sa puissance, sa vitesse et ses zones interdites. L'aperçu montre exactement les points envoyés, trajets éteints compris : c'est aussi le simulateur, sans boîtier.
- **Des dessins laser dans les Médias** : contour de la surface (et de ses découpes), cercle, polygones, étoile, ligne, vague, texte, fichier `.ild`. Ils se posent sur une surface ordinaire ; scènes, cues, timelines, groupes, masques, déformation et annulation marchent comme pour une image.
- **Les boîtiers ouverts** par `laser-dac` 0.14 (MIT) : Helios et LaserCube en USB ; Ether Dream, LaserCube et IDN en réseau. « Chercher » les trouve, sur un fil à part.
- **L'essai automatique du lot 1** joue aussi un laser : rien ne sort coupé, au noir ou au master à 0.
- **Linux** : la règle d'accès USB et l'installateur connaissent Helios et LaserCube.

## La sécurité

Le faisceau est coupé : au lancement, à l'ouverture d'un show, au noir, au master à 0, quand le show ne donne plus de nouvelles (softlight figé), à toute erreur d'un boîtier, à la fermeture. Un boîtier perdu pendant qu'il trace coupe **tous** les lasers, et seul un humain rallume. Un boîtier arrivé après coup reste éteint. Dernière vérification point par point, juste avant l'envoi : rien dans une zone interdite ni hors du champ, pas de faisceau immobile à pleine puissance.

Les tests le vérifient avec un faux boîtier. **À relire en premier** : `guard.rs`, `link.rs` et `laser_output.rs`.

## Écrit mais pas branché, ou pas écrit

- **ShowNET** : rien d'écrit, comme convenu, tant que l'utilisateur n'a pas le SDK de Laserworld. Sa place est prête : le trait `Connection` (`link.rs`).
- Les zones interdites se règlent en pour cent, pas à la souris.
- Pas de dessin à main levée, ni d'image transformée en traits.

## Choix faits sans l'utilisateur, à valider

- Pas de « surface laser » à part : un dessin laser est un média, posé sur les surfaces qui existent. Pas d'onglet Laser non plus.
- Un seul bouton « Laser » pour les lasers en DMX et ceux-ci.
- Une sortie neuve part à 20 % de puissance, 30 000 points par seconde, sans zone interdite posée d'office (le bouton propose le tiers du bas).
- Les formes simples n'arrivent dans les Médias qu'avec la première sortie « Laser ».
- Les effets, le cadrage, la fusion, les bords adoucis et la correction de couleur d'une surface ne touchent pas un dessin laser. L'inspecteur le dit.
- **Format du canevas : 9.** Les anciens shows s'ouvrent (testé) ; les bêtas de décembre refusent un show enregistré par cette version.

## Vérifié, vu, à essayer

- **Par des tests** : 2 338 réussis, 0 raté, 9 à la demande (2 273 après le lot 1). `clippy` sans avertissement, la version Windows compile.
- **Vu en images hors écran** : la sortie et son aperçu, le plan, la surface, le texte, les listes (`images_of_a_laser_output`). Pas vu dans la fenêtre.
- **Show démo public** joué en entier par l'essai du lot 1 : 0 défaut.
- **Mesuré** : calculer un dessin de 1 000 points prend 0,14 ms (version rapide, PC de l'utilisateur).
- **Attend le vrai matériel** : tout le reste, voir `docs/essais-materiel.md`. La douceur des coins (`trace.rs`) est réglée d'après la documentation, pas à l'œil.

## Raccourcis assumés

- Changer la vitesse d'un dessin qui tourne ou défile le fait sauter, comme dans tous les matériaux (`laser_media.rs`).
- Défaut de `laser-dac` contourné : après une image vide, il ne montre plus rien sur les boîtiers réseau. Une coupure envoie donc un point éteint (`boxes.rs`). À signaler à ses auteurs, avec l'accord de l'utilisateur.
