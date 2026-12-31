# Roadmap de softlight

Écrite le 27 décembre 2026, à la demande de l'utilisateur. **Ce fichier fait foi pour l'ordre du travail.** L'ordre des étapes 2 à 6 est une proposition, à valider par lui. Ce qui a été décidé et fait avant : `vagues/roadmap-2026-12-24.md`. Croquis et pièges dans le code : `vagues/suite-2026-12-26.md`.

**Changé le 31 décembre 2026 par l'utilisateur** : tout se code maintenant, sans attendre ses essais ; ceux-ci restent les siens (`essai-a-cocher.md`, `essais-materiel.md`). Une session code, une autre relit. **Dans `main` depuis le 31 décembre au soir**, et dans la bêta `beta-2026-12-31`. L'ordre, une branche par lot, empilées :

| Lot | Quoi | Étape ci-dessous | État |
|---|---|---|---|
| 1 | Essai automatique du show complet | 1 | Codé : `vagues/essai-automatique.md` |
| 2 | Laser comme sortie de projection | 3 | Codé, sauf ShowNET (attend le SDK de Laserworld) : `vagues/laser.md` |
| 3 | Éditeur de projecteurs et packs à partager | nouveau | Codé, jamais essayé sur un vrai projecteur : `vagues/projecteurs.md` |
| 4 | Téléphone et contrôleur, sans matériel | 4 | Essayé sans matériel, trois défauts corrigés : `vagues/telephone-et-controleur.md` |
| 5 | NDI, puis Spout et Syphon | 5 | Les trois codés, dans les deux sens. NDI essayé avec le vrai sur un ordinateur, Spout sur un Windows 11 virtuel, Syphon sur un Mac virtuel (image juste, vitesse à mesurer sur un vrai Mac) : `vagues/ndi.md`, `vagues/spout-et-syphon.md` |
| 6 | Voir le show en 3D | 6 | Vue 3D en direct dans softlight : `vagues/vue-3d.md`. Export MVR codé, jamais ouvert dans BlenderDMX : `vagues/voir-en-3d.md` |

**Le constat du 27 décembre** : presque tout est codé, presque rien n'est essayé. Au 27 décembre : 2 252 tests réussis, mais aucun compte rendu à l'écran, aucun retour de testeur, et plusieurs fonctions jamais essayées sur du vrai matériel. La suite commence donc par essayer et écouter, pas par ajouter.

## Le cap

**Dit par l'utilisateur le 27 décembre** : ne plus avoir besoin de MadMapper, mais pouvoir utiliser les deux ensemble pour ceux qui le veulent.

- **S'en passer** : une soirée entière, préparée et jouée avec softlight seul. À faire : essayer ce qui est codé (étape 1), puis le laser (étape 3).
- **Jouer ensemble** : le tempo, les scènes et la couleur passent déjà par le lien OSC, jamais essayé avec un vrai MadMapper. Les matériaux ISF sont au même format. Il manque l'image (étape 5).

Une fonction qui sert au premier point passe avant une fonction qui sert au second.

## En un coup d'œil

| Étape | But | Fini quand | Attend l'utilisateur |
|---|---|---|---|
| **1. Essayer et corriger** | Ce qui est codé marche en vrai | Le guide d'essai est coché, les problèmes bloquants sont corrigés | Une séance devant l'écran |
| **2. Ouvrir aux testeurs** | Donner son avis en une minute | Trois personnes ont essayé et répondu | Des photos de soirée |
| **3. Laser** | Le laser comme une sortie de projection, à la MadMapper | Un dessin calé sur la déco, coupé net par le noir | Le modèle du boîtier ILDA, son avis sur un croquis |
| **4. Téléphone et contrôleur** | Jouer sans la souris | Un show joué au téléphone et au contrôleur MIDI | Une clé de signature, le modèle du contrôleur |
| **5. Images partagées** | L'image passe entre softlight et MadMapper, dans les deux sens | Une image reçue joue sur une surface, une sortie est vue dans MadMapper | Un essai avec un collègue |
| **6. Voir le show en 3D** | Préparer sans les projecteurs | Le plan s'ouvre dans BlenderDMX | À quoi elle servira d'abord |

**Confirmé le 27 décembre** : la bêta est ouverte à tous, sans choisir les testeurs. softlight reste gratuit et n'est pas à vendre.

Une étape à la fois pour le code. Le croquis d'une étape peut se préparer pendant la précédente.

## 1. Essayer et corriger

1. Le show démo et son guide à cocher, avec l'utilisateur.
2. Les vraies lumières : PAR, lyre, tubes, puis le boîtier Sunlite rebranché plusieurs fois sous Linux.
3. La bêta lancée sur un vrai PC Windows et un vrai Mac : jamais fait.
4. Corriger dans cet ordre : plantage ou noir, show abîmé, fonction qui ne marche pas, gêne.
5. Publier une bêta corrigée, avec son accord.

~~Rien de nouveau ne se code pendant cette étape.~~ Règle levée par l'utilisateur le 31 décembre.

## 2. Ouvrir aux testeurs

**Avant** : il fallait trouver le dépôt, avoir un compte GitHub et savoir quoi écrire. Résultat : aucun ticket.

### 2.1 Trois formulaires sur GitHub (écrits)

| Formulaire | Obligatoire | Facultatif |
|---|---|---|
| **Une idée** | l'idée, en une phrase | à quoi elle servirait |
| **Un problème** | ce qui s'est passé, Windows, Mac ou Linux | version, comment le refaire, journal d'erreurs |
| **J'ai essayé avec mon matériel** | le matériel, si ça marche | des détails |

En français et en anglais, dans `.github/ISSUE_TEMPLATE/`. Ils n'apparaissent qu'une fois dans `main`, sur GitHub.

### 2.2 « Donner mon avis », dans softlight (codé le 27 décembre, à essayer)

Dans le menu ☰ :

```
+--------------------------------------------------+
| Donner mon avis                              [x] |
|  (o) Une idée   ( ) Un problème   ( ) Un essai   |
|  +--------------------------------------------+  |
|  | J'aimerais pouvoir…                        |  |
|  +--------------------------------------------+  |
|  Joint : softlight 0.1.0, Linux                  |
|                                                  |
|  [ Copier le texte ]     [ Ouvrir sur GitHub ]   |
+--------------------------------------------------+
```

- **Copier le texte** : pour ceux sans compte. Choisi par l'utilisateur le 27 décembre. Le testeur le colle dans le message qu'il envoie d'habitude.
- **Ouvrir sur GitHub** : le bon formulaire, déjà rempli (les champs ont des noms fixes pour ça).
- Pour un problème : la carte graphique et les dernières erreurs sont proposées en plus, montrées avant de partir, à décocher si on veut. Jamais le show.
- softlight n'envoie rien tout seul. En Live, « Ouvrir sur GitHub » est grisé : le navigateur viendrait par-dessus le show.
- Dans le code : `feedback.rs`. Les testeurs l'auront avec la prochaine bêta.

### 2.3 Ce que devient une demande

1. **Reçue** : un ticket. Un avis reçu par message est recopié en ticket, sans le nom de la personne.
2. **Triée** à chaque séance de travail : Claude regroupe les doublons et résume ; l'utilisateur répond oui, plus tard ou non.
3. **Répondue** : le testeur sait toujours laquelle des trois, et pourquoi si c'est non.
4. **Livrée** : la page de la bêta dit ce qui vient des testeurs, et le ticket se ferme.

Un plantage ou un noir passe devant tout le reste. Une idée demandée par plusieurs personnes passe devant une idée seule.

### 2.4 Le reste de l'accueil

- Une image à jour de l'interface et des photos ou vidéos de soirée sur la page d'accueil.
- Un petit show livré avec softlight, pour voir quelque chose bouger sans projecteur, en deux minutes.
- L'interface en anglais : gros travail, seulement si des testeurs le demandent.

Ensuite, avec de vrais utilisateurs : la candidature à Claude for Open Source.

## 3. Laser

**Décidé le 27 décembre** : le laser passe avant les images partagées (étape 5). C'est une sortie de projection comme un autre écran, à travers laquelle on crée, pas un projecteur DMX de plus. Une session y est consacrée, qui commence par un croquis.

1. Réfléchir ensemble : quoi projeter d'abord, ce que devient une image une fois tracée en lignes.
2. La sortie et la sécurité : interrupteur coupé au départ, coupure au noir et à toute erreur, jamais de point immobile à pleine puissance, zones interdites au-dessus du public.
3. Les surfaces laser sur le plan, avec leur calage.
4. Les fichiers ILDA, les textes, les effets au tempo.

Point de départ : `vagues/propositions-2026-12-25.md`, section 2. Le laser DMX déjà codé reste à essayer ; le garder ou non se décide là.

## 4. Téléphone et contrôleur

- **Appli Android** : codée, jamais lancée sur un téléphone. L'essayer, puis la signer.
- **Contrôleur MIDI** : codé, jamais essayé avec un vrai contrôleur.
- **Lien OSC avec MadMapper** : codé, jamais essayé avec MadMapper. À essayer avec un collègue, sans attendre cette étape : rien à coder.

## 5. Images partagées avec les autres logiciels

Spout (Windows), Syphon (Mac), NDI (réseau), dans les deux sens :

- **Recevoir** : l'image de MadMapper, Resolume ou TouchDesigner joue sur une surface de softlight ; une caméra réseau aussi.
- **Envoyer** : une sortie de softlight devient une source dans l'autre logiciel. Pas prévu avant pour Spout et Syphon ; le cahier des charges le prévoit pour NDI (4.8).

**Le vrai besoin** (27 décembre) : l'utilisateur travaille avec des collègues qui ont MadMapper, sur Mac ou sur Windows selon les jours. Deux ordinateurs, donc **NDI d'abord** : il passe par le réseau et marche sur les deux. Spout et Syphon ne partagent l'image que sur un même ordinateur : ensuite, si besoin. NDI n'est pas libre : softlight ne le livre pas et ne s'en sert que s'il est déjà installé (accord de l'utilisateur, 27 décembre). En attendant, une caméra virtuelle (OBS par exemple) fait déjà entrer une image. Détail : `vagues/propositions-2026-12-25.md`, section 5.

## 6. Voir le show en 3D

Envoyer le plan à BlenderDMX, choisi le 25 décembre. Gros : softlight devra garder les fichiers GDTF d'origine et connaître la hauteur de chaque projecteur (`vagues/suite-2026-12-26.md`, C2).

## Quand dire « version 1.0 »

Proposition, à valider :

- une soirée entière sans avoir besoin de MadMapper ;
- trois soirées entières sans plantage ni noir, dont une sur un autre ordinateur que ceux de l'utilisateur ;
- lancé pour de vrai sous Windows, Mac et Linux ;
- un show enregistré s'ouvre dans toutes les versions suivantes ;
- la page d'accueil dit clairement quel matériel a été essayé.

## Plus tard, ou si des testeurs le demandent

- Petites idées en attente d'un oui : retard du son, alerte de batterie, schéma de la manette, limite de flashs, test canal par canal (`vagues/propositions-2026-12-25.md`, section 7).
- Import de plans MVR. (L'éditeur de projecteurs et les imports d'Open Fixture Library et de QLC+ sont devenus le lot 3.)
- Éditeur de matériaux, commandes au clavier, blocs qui réagissent à la caméra, lyres qui suivent une personne, contrôleur sur mesure, éditeur de nœuds.
- App Mac signée : demande un compte développeur Apple payant.
