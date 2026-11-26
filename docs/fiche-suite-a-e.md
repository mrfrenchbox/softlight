# Suite du programme, lots A à E — fiche

**État au 26 novembre 2026 : fait.** Les cinq lots sont codés, relus chacun par un agent relecteur, corrigés et fusionnés dans `main` (1331 tests, analyse stricte sans avertissement). Ce qui diffère de la fiche ou la précise :

- **Priorité à la main (A)** : les réglages faits dans l'inspecteur passent devant les cues, comme au contrôleur, jusqu'à une scène lancée ou « Revenir à la scène ». Exception : le média et les effets d'une surface restent sous les cues, sinon une cue ne pourrait plus amener une autre vidéo.
- **Annuler en Live (A)** : refusé quand l'étape toucherait le plan, le patch, les routes DMX, l'écran d'une sortie, ou ce que joue une cue ou la scène en cours. Ctrl+Z n'ouvre ni ne ferme jamais une fenêtre de sortie pendant un show.
- **Flash et Bascule MIDI (B)** : relâcher un Flash rend exactement ce qu'il y avait avant l'appui. L'ancienne assignation d'essai « master sur CC 7 » des vieux shows est supprimée, avec un avertissement.
- **Vidéo calée sur le tempo en aller-retour (D)** : l'aller et le retour tiennent ensemble en N temps.
- **Vidéo en échec (D)** : réessayée toutes les 5 s (une clé USB branchée en retard démarre toute seule).
- **Boîtier Sunlite SIUDI-DMX OUT** : ajouté en route et essayé sur le vrai boîtier (un spot et deux tubes pixels).

Ce qui reste à voir avec toi : chaque écran (jamais vu pour de vrai), les contrôleurs MIDI réels, deux vidéoprojecteurs en recouvrement, un mur LED, et le Mac.

**Au départ (24 novembre 2026).** Tu as demandé de faire toute la liste d'un coup, prête pour tout type de contrôleur, motorisé compris, et d'enregistrer chaque étape dans git. Cette fiche fixe les choix que j'ai faits à ta place : ce sont des choix par défaut, à corriger quand tu veux. La fiche [tous les canaux GDTF](fiche-canaux-gdtf.md) attend ton inventaire et n'est pas dans cette série.

| Lot | Ce que tu y gagnes |
|---|---|
| A. Annuler partout | Ctrl+Z et Ctrl+Y sur tout ce qui est enregistré dans le show |
| B. Le jouer au contrôleur | Vrai MIDI, entrée et retour, pour tout type de contrôleur ; vrai Tap tempo ; horloge MIDI |
| C. Le pixel mapping pour de vrai | La couleur de l'image part en DMX ; barres LED pixel par pixel |
| D. La vidéo pour le live | Pleine résolution, vitesse, modes de lecture, points d'entrée et de sortie, lecture HAP intégrée |
| E. Le calage des sorties | Trapèze par les coins, fondu de bord sur les quatre côtés, niveau de noir, murs LED pixel pour pixel |

## Comment c'est construit

- Deux vagues. D'abord B, C, E et le décodeur HAP, en parallèle, chacun dans sa copie du projet. Puis le lecteur vidéo et l'annulation, qui touchent tout.
- Chaque morceau : tests écrits d'abord, puis le code, analyse stricte sans avertissement, relecture par un agent relecteur, puis un commit git.
- Le fichier de show ne change de format qu'une fois, à la fin de la série : patch au format 3, canevas au format 4. Mets le PC et le Mac à jour ensemble.
- Aucune fenêtre ne s'ouvre sur ton écran pendant le travail. Tout ce qui demande un écran, un contrôleur ou un projecteur est listé à la fin, pour ton retour.

## A. Annuler partout

- **Ctrl+Z** annule, **Ctrl+Y** (ou Ctrl+Maj+Z) refait, en Édition comme en Live. Aussi dans le menu ☰, avec ce qui sera annulé quand c'est connu.
- Une seule liste d'annulation pour tout le show : plan, surfaces, découpes, médias et leurs réglages, effets, scènes, cues, timelines, groupes, sorties et leur calage, patch, assignations MIDI, notes.
- Ce qui ne s'annule pas : ce qui se joue. Lancer une scène, une cue, Go, le master, le noir, le tempo, les fondus en cours. Ctrl+Z ne coupe jamais une scène en plein show.
- Un geste est une seule étape : un glisser de coin, un glisser de curseur, un nom tapé (validé quand tu quittes le champ), un ajout de projecteurs.
- 200 étapes au plus. La liste repart à zéro quand tu ouvres un autre show.
- La vue Patch perd son annulation à part : tout passe par la même liste.

## B. Le jouer au contrôleur

### Brancher

- La vue Interfaces gagne une section **MIDI** : chaque contrôleur branché, son entrée et sa sortie, un interrupteur, l'activité en direct (un voyant qui clignote à chaque message).
- Un contrôleur débranché puis rebranché reprend tout seul, sur le même port USB ou un autre : softlight le reconnaît par son nom.
- Plusieurs contrôleurs en même temps.
- Pour chaque contrôleur, un **profil** : « Générique », ou un modèle connu. Un profil connu sait parler à ses LED, ses anneaux et ses faders motorisés. Profils livrés :

| Profil | Modèles |
|---|---|
| Mackie Control | Behringer X-Touch et X-Touch Extender, Icon Platform, PreSonus FaderPort 8 et 16, et tout contrôleur réglé en mode « MC » : faders motorisés avec détection du toucher, encodeurs, boutons, écrans des tranches |
| Akai APC | APC40 mkII, APC mini mk2 : couleurs des pads, LED des boutons |
| Novation Launchpad | Launchpad Mini mk3, X, Pro mk3 : passage en mode programmeur au branchement, couleurs RGB |
| Behringer X-Touch Mini / Compact | Mode standard : anneaux de LED, boutons, faders motorisés du Compact |
| Korg nanoKONTROL2 | LED des boutons |
| MIDI Fighter Twister | Anneaux et couleurs des encodeurs |
| Générique | Tout le reste : notes, CC 7 et 14 bits, pitch bend, NRPN, encodeurs relatifs ; le retour renvoie la valeur sur le même message |

Un modèle absent de la liste marche en « Générique ». Ajouter un profil plus tard est un fichier de données, pas du code.

### Assigner

- Comme aujourd'hui : le bouton MIDI d'une ligne, puis tu bouges un fader, tournes un encodeur ou appuies sur un pad. La touche M de l'essai disparaît.
- Tout ce qui a un bouton MIDI s'assigne, plus le master, le noir, Go, le Tap tempo, la vidéo allumée, chaque scène, chaque cue, le temps de fondu (clic droit « Assigner au MIDI »).
- Un même fader peut piloter plusieurs réglages ; un réglage n'a qu'un fader. Réassigner un fader déjà pris le déplace, et la barre d'état le dit.
- La **Liste de contrôle** (panneau du bas) montre chaque assignation, avec son contrôleur, son message, son mode, et le bouton pour l'effacer.
- Les assignations sont enregistrées dans le show. « Importer les assignations d'un autre show » reprend celles d'un show existant.

### Ce que fait chaque contrôle

softlight devine à l'apprentissage, et tu peux corriger dans la Liste de contrôle :

| Contrôle | Comportement par défaut | Autres choix |
|---|---|---|
| Fader ou bouton rotatif | Prise au passage : un fader non motorisé n'agit qu'une fois passé par la valeur actuelle, pour qu'il ne fasse pas sauter un réglage après un changement de scène | Direct |
| Fader motorisé | Direct : softlight le met à la bonne place lui-même | — |
| Encodeur sans fin | Relatif, avec la vitesse du geste | Les trois codages relatifs courants, choisis tout seuls d'après les premiers messages |
| Pad ou bouton sur un réglage | Bascule : un appui allume, le suivant éteint | Flash : allumé tant que tu appuies |
| Pad ou bouton sur une scène, une cue, Go, Tap | Déclenche | — |
| Noir | Bascule | Flash |

- Un réglage piloté au contrôleur compte comme réglé à la main : il passe devant les cues et la scène, jusqu'à ce que tu le relâches (règle de priorité du cahier des charges).
- Le MIDI agit même quand la fenêtre de softlight est cachée ou derrière un autre programme.

### Le retour

- Chaque assignation renvoie sa valeur au contrôleur quand elle change autrement que par lui : changement de scène, timeline, cue, souris.
- Les faders motorisés suivent, sauf celui que tu touches : la détection du toucher (Mackie) ou une pause de 300 ms après ton dernier geste évite qu'ils luttent contre ta main.
- Les pads de scène et de cue : éteint s'il n'y a rien, une couleur pour « disponible », une autre pour « en cours », qui clignote pendant un fondu.
- Les écrans des tranches Mackie affichent le nom de ce que pilote chaque fader.
- Au branchement, à l'ouverture d'un show et au passage Édition / Live, tout le contrôleur est remis à jour d'un coup.
- Pas plus de 30 messages par seconde et par contrôle, pour ne pas saturer les vieux contrôleurs.

### Tempo

- **Tap** calcule le BPM sur tes 8 derniers appuis. Une pause de plus de 2 s recommence le compte, et un appui très décalé est ignoré. Le dernier appui cale le premier temps de la mesure.
- Touche **T**, bouton Tap, ou un pad MIDI.
- Le BPM se tape aussi au clavier, de 20 à 300.
- **Suivre l'horloge MIDI** (case dans la section MIDI) : le tempo suit une table de mixage ou un séquenceur qui envoie l'horloge MIDI. Le tap reprend la main dès que l'horloge s'arrête.

## C. Le pixel mapping pour de vrai

- Avec « pixel mapping » allumé, un projecteur envoie en DMX la couleur de l'image sous lui, la même que le plan montre.
- Son curseur d'intensité reste un master pour lui : couleur de l'image × intensité.
- Un gradateur seul prend la luminosité de l'image.
- Une lyre à roue ou CMY ne suit pas encore : ça viendra avec la fiche GDTF, lot 3.
- **Barres LED pixel par pixel** :
  - nouveaux types intégrés « Barre LED » de 8, 16 ou 32 pixels, en RGB ou RGBW ;
  - les modes « pixels » des fichiers GDTF, refusés aujourd'hui, sont proposés ;
  - sur le plan, la barre est dessinée en pixels, chacun prend la couleur de l'image sous lui, et le DMX suit pixel par pixel ;
  - sans pixel mapping, tous les pixels prennent la couleur du projecteur, comme aujourd'hui.
- La lecture de l'image est assez fine pour qu'une barre de 32 pixels montre un vrai dégradé.
- Quand la fenêtre de softlight est réduite, les couleurs lues dans l'image restent figées sur la dernière image : la carte graphique ne dessine plus. La lumière continue, avec ces couleurs.

## D. La vidéo pour le live

- **Pleine résolution** : jusqu'à la taille de calcul choisie (Légère, Nette, Full HD, 4K), au lieu de 1280 × 720.
- **Réglages de lecture** :
  - vitesse de 0 à 400 % ;
  - mode Boucle, Une fois, Aller-retour ;
  - points d'entrée et de sortie ;
  - « Caler sur le tempo » : la boucle dure N temps.
- Ces réglages ont une valeur par défaut sur le média, et une autre possible sur chaque surface, comme les réglages des matériaux. Ils sont mémorisés dans les scènes, animables et assignables au MIDI.
- **Mes choix pour les quatre questions restées ouvertes** :
  1. Une scène ou une cue qui amène une vidéo la fait repartir de son point d'entrée. Option par média : « Reprendre où elle en était ».
  2. Deux surfaces qui jouent la même vidéo avec les mêmes réglages restent calées sur le même instant. Une surface à une autre vitesse a sa propre tête de lecture.
  3. À la fin d'une lecture « Une fois », la dernière image reste. Option : noir.
  4. « Caler sur le tempo » existe, en nombre de temps.
- **HAP lu par softlight lui-même**, sans ffmpeg : c'est le format des logiciels de live (MadMapper, Resolume), décodé par la carte graphique, sans à-coup même en 4K. HAP, HAP Alpha et HAP Q.
- **Les autres formats** (H.264, ProRes…) passent toujours par ffmpeg, avec les mêmes réglages de lecture. Un saut dans la vidéo y prend un peu plus de temps qu'en HAP.
- **Convertir en HAP** : un clic droit sur une vidéo en fait une copie HAP à côté, quand ffmpeg est là.
- Choix technique : je garde ffmpeg pour les formats autres que HAP, au lieu du décodeur du système (Media Foundation, AVFoundation). Ce décodeur s'écrirait deux fois, dont une sur Mac, que je ne peux pas essayer d'ici. Il reste possible plus tard derrière le même lecteur.
- Une vidéo qui démarre garde l'image précédente de sa surface jusqu'à sa première image, au lieu d'un éclair noir.

## E. Le calage des sorties

### Pour toutes les sorties

- Supprimer, dupliquer une sortie, et changer son type.
- Choisir l'écran d'un processeur LED ne change plus la taille en pixels du mur.

### Vidéoprojecteur

- **Trapèze par les quatre coins** : chaque coin de l'image se déplace, en vraie perspective. Les poignées sont dans l'aperçu de l'inspecteur, avec les valeurs en pixels, et se voient sur la vraie projection avec le curseur (touche C).
- **Fondu de bord** sur les quatre côtés : largeur et courbe propres à chaque côté. « Calculer depuis le recouvrement » prend la largeur dans le recouvrement des deux cadres sur le plan.
- **Niveau de noir** : relève le noir hors des zones de fondu, pour que le recouvrement ne se voie pas sur une image sombre.

### Écran LED

- **Dalles** : colonnes × rangées et pixels par dalle donnent la taille du mur.
- **Pas de pixel** en millimètres : la taille réelle de la zone sur le plan.
- **Pixel pour pixel** : un mur plus petit que l'entrée du processeur est posé à une position x, y, sans mise à l'échelle et avec du noir autour.
- **Mire de dalles** : chaque dalle numérotée, pour vérifier le câblage.

### Pas dans cette série

Gamma, contraste et température de couleur par sortie, et le retard appliqué : ils demandent une image calculée pour chaque sortie, qui n'existe pas encore.

## Ce que tu devras essayer au retour

| Lot | À essayer |
|---|---|
| A | Une soirée d'édition normale avec Ctrl+Z : rien d'inattendu ne s'annule |
| B | Chacun de tes contrôleurs : assigner, piloter, LED et faders motorisés qui suivent un changement de scène ; débrancher et rebrancher pendant que ça joue ; l'horloge MIDI d'une table de mixage |
| C | Une barre LED pixel par pixel sur une vidéo : le dégradé sur la vraie barre |
| D | Une vidéo HAP 4K et une H.264 : vitesse, modes, entrée et sortie, retour de scène |
| E | Deux vidéoprojecteurs en recouvrement : trapèze, fondu, niveau de noir ; un mur LED derrière son processeur |
| Tous | Le Mac : MIDI, HAP, sorties |
