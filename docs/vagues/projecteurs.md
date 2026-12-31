# Lot 3 : l'éditeur de projecteurs et les packs

31 décembre 2026, branche `suite/projecteurs`, partie de `suite/laser`. Écrit pour être relu. **Aucun vrai projecteur n'a été essayé.**

## Ce qui est fait et branché

- **Le panneau « Éditeur de projecteurs »** (panneau du bas) : partir de zéro, d'une copie ou d'un fichier ; marque, modèle, modes, canaux, octets fins, valeurs de repos, plages nommées, roues, pixels d'une barre.
- **L'essai canal par canal** : un curseur par canal, envoyé au vrai projecteur.
- **« Mettre dans le show »** : corrige le type sous ses projecteurs, sans perdre leurs réglages, en une étape d'annulation.
- **La bibliothèque** : le dossier `projecteurs`, un fichier GDTF par type, proposée à l'ajout dans tous les shows, avec une recherche.
- **Les packs** : importer et exporter un `.zip` ou un dossier de fiches avec sa carte (auteur, licence, « essayé sur le vrai matériel »). Un premier pack est livré (`packs/softlight`, la Hero Spot 90).
- **Lire les fiches d'Open Fixture Library et de QLC+.** Rien de leurs bibliothèques n'est livré ; crédits dans `THIRD_PARTY.md`.
- **Pour proposer un projecteur** : `packs/LISEZ-MOI.md` et le formulaire `.github/ISSUE_TEMPLATE/4-projecteur.yml`.

Corrigé en chemin, dans le calcul des lumières :

- pan et tilt dont l'octet fin n'est pas juste après (« pan, tilt, pan fin, tilt fin ») : vrais 16 bits, au lieu de deux canaux sans lien ;
- un canal qui est gradateur puis strobe : à 100 %, il reste au bout du gradateur, il ne clignote plus.

## La sécurité

Un essai de canal ne passe jamais par-dessus le noir, le master à 0, le Live, ni l'interrupteur « Laser », et ne touche pas aux canaux des autres projecteurs. Il part de ses valeurs de repos et s'arrête quand on quitte le panneau. **À relire en premier** : `channel_test.rs`, puis `Command::ReplaceType` (`sl-show`) et `Channel::dimming`.

Un pack vient d'inconnus : tailles et nombres bornés, aucun chemin de l'archive n'est suivi, un fichier illisible est laissé de côté et dit.

## Pas fait

- Dessiner ou choisir l'image d'un gobo : celles d'un fichier GDTF sont gardées, on ne peut pas en ajouter.
- Changer des plages qui dépendent d'un autre canal : gardées telles quelles, et l'éditeur le dit.
- La forme en 3D du projecteur : le fichier écrit a une forme simple. Le lot 6 dira s'il faut mieux.

## Choix faits sans l'utilisateur, à valider

- Le format des fiches est **GDTF**, déjà ouvert et lu ailleurs, plutôt qu'un format à nous. Un pack est un zip de ces fichiers avec une carte lisible.
- **Fichier de show : patch au format 5.** Les anciens shows s'ouvrent (testé) ; un softlight plus ancien refuse un show enregistré par celui-ci. PC et Mac à mettre à jour ensemble.
- Corriger un type garde les valeurs des canaux restés à la même place.
- Les projecteurs intégrés à softlight se copient, ils ne se corrigent pas.
- Une fiche retirée laisse son fichier à côté. Une fiche corrigée laisse à côté sa toute première version ; les versions entre les deux ne sont pas gardées.
- Un obturateur repose sur « ouvert » dès que ses plages disent où : sinon le projecteur resterait noir.
- Licence proposée pour un pack : CC0. Notre pack garde celle de softlight (GPLv3).
- La Hero Spot 90 n'est pas marquée « essayée » : son mode 16 canaux a servi en soirée en décembre, son mode 6 canaux jamais. La description du pack le dit.
- « Essayer les canaux » s'arrête pour de bon dès que son panneau n'est plus là, en Live, ou à l'ouverture d'un show : il faut le relancer.

## Vérifié, vu, à essayer

- **Par des tests** : 2 420 réussis, 0 raté, 11 à la demande (2 338 après le lot 2). `clippy` sans avertissement, la version Windows compile.
- **Sur de vraies fiches**, lues sur ce PC et pas recopiées ici : 673 d'Open Fixture Library et 1 784 de QLC+, aucune refusée. Lues sans erreur ne veut pas dire justes : une fiche peut décrire un autre modèle.
- **Nos fichiers GDTF ouverts par un autre lecteur** (`pygdtf`, celui de BlenderDMX) : 13 sur 13.
- **Vu en images hors écran** : bibliothèque, pack, plages, essai, barre, liste à l'ajout. Pas vu dans la fenêtre.
- **Show démo public** joué en entier par l'essai du lot 1 : 0 défaut.
- **Pas vérifié** : les scripts d'installation modifiés (Windows, Mac) n'ont pas été lancés.
- **Attend le vrai matériel** : voir `docs/essais-materiel.md`.

## Raccourcis assumés

- Une fiche pas enregistrée est perdue si on ferme softlight, sans question (`fixture_editor.rs`).
- Une plage qui dépend d'un autre canal garde le nom de ce canal, pas la valeur qu'il doit avoir (`write.rs`) : le fichier du fabricant reste meilleur.
