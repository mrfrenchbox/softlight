# Roadmap de softlight

Décidée avec l'utilisateur le 24 décembre 2026, après la soirée du 20 décembre. **Ce fichier fait foi pour l'ordre du travail et les priorités.** Le détail des nouveautés déjà discutées (télécommande, son, timeline, entrées vidéo, laser, 3D) reste dans `plan-vague3.md`, section 4.

**Qui fait quoi** : Claude code tout, une branche par sujet. L'utilisateur décide de l'usage, valide les croquis et essaie à l'écran. (Avant le 24 décembre : Némotron codait, Claude relisait.)

## L'ordre

| # | Travail | Bloc | État |
|---|---|---|---|
| 1 | Découpes gardées en mémoire | Fluidité | dans `main` le 24 décembre, à essayer à l'écran |
| 2 | Tempo qui ne saute plus au double ni à la moitié | Fluidité | dans `main` le 24 décembre, à essayer avec de la musique |
| 3 | Choix des médias : grande grille d'images | Ergonomie | dans `main` le 24 décembre, à essayer à l'écran |
| 4 | Scènes et cues : banques à la MadMapper | Ergonomie | dans `main` le 24 décembre, essayé et validé par l'utilisateur |
| 5 | Dessin et calage, panneau de réglages, lumières et patch | Ergonomie | dessin et calage, et panneau de réglages (croquis B) dans `main` le 26 décembre, à essayer ; lumières et patch codé le 26 décembre, dans `main` le 27, à essayer (`vagues/suite-2026-12-26.md`, lot B) |
| 6 | Entrées vidéo (caméra, NDI), laser, visualiseur 3D | Nouveautés | caméras et laser DMX dans `main` le 26 décembre, à essayer ; **NDI, laser de dessin et 3D : pas commencés** (`plan-vague3.md` 4.6 à 4.10) |
| 7 | Télécommande téléphone, son des vidéos, grande timeline | Nouveautés | dans `main` le 26 décembre, à essayer ; **appli Android : pas commencée** (`plan-vague3.md` 4.8) |

Tout ce qui a été écrit le 25 décembre est dans `main` depuis le 26 : `vagues/nuit-2026-12-25.md` et `vagues/suite-2026-12-25.md`. Essai pas à pas avec l'utilisateur, encore à faire : `vagues/essai-nuit-2026-12-25.md`.

**La suite** : section 5, « Ce qui manque ».

## 1. Fluidité

### 1.1 Découpes gardées en mémoire

- **Vu à la soirée** : 22 images par seconde avec des masques d'environ 2 600 points ; 60 après simplification des contours à la main.
- **Cause, lue dans le code** : `fine_mesh::build` refait le maillage de chaque surface découpée, déformée ou aux bords adoucis à chaque image et pour chaque vue (plan, aperçu, chaque sortie).
- **Fait** : `mesh_cache.rs` garde le maillage tant que la surface n'a pas changé, pour les surfaces découpées, déformées ou aux bords adoucis, et aussi pour les formes libres sans découpe, retriangulées elles aussi à chaque image.
- **Mesuré** (PC Linux, release, par surface et par vue, contour de 2 600 points ; `mesh_cache::tests::a_detailed_mask_measured`) : découpe 15,7 ms avant, 0,003 ms après ; forme libre 0,23 ms avant, 0,003 ms après. 282 maillages comparés à l'ancien calcul : identiques.
- **Limite** : pendant qu'on déplace ou qu'on modifie une telle surface, elle est encore recalculée à chaque changement.

### 1.2 Tempo stable

- **Vu à la soirée** : le tempo est passé de 92,7 à 185,4 BPM, puis est revenu.
- **Cause probable** : `sl-beat` cherche entre 85 et 205 BPM (`ears.rs`), une plage de plus d'une octave : un tempo et son double y tiennent tous les deux.
- **Décidé par l'utilisateur et fait** : le tempo tenu ne passe jamais seul à son double ni à sa moitié ; boutons ÷2 et ×2 à côté du BPM pour corriger à la main (`ears.rs`, `Ears::as_held` et `hold` ; `Listen::scale_tempo`).
- **Règle** : un tempo entendu au double ou à la moitié, à 4 % près, est ramené au tempo tenu. Au-delà, c'est un autre morceau : il est suivi. Un vrai passage au double (par exemple 87 puis 174) demande donc un clic sur ×2.

## 2. Ergonomie

Pour chaque écran : l'utilisateur dit ce qui le gêne, Claude propose un croquis, l'utilisateur valide, puis on code.

### 2.1 Choix des médias (croquis choisi)

**Avant** : dans l'inspecteur d'une surface, un menu déroulant de noms, sans image ni recherche (`inspector.rs`, `media_picker`). L'onglet Médias a de petites vignettes, en une seule liste (`sidebar.rs`, `library`).

**Décidé** : un clic sur l'image du quad ouvre une grande grille de vignettes par-dessus le plan.

```
+--------------------------------------------+
| Média pour : Étoile        [ rechercher ]  |
| Tout  Favoris  Récents  Vidéos  Matériaux  |
+----------+---------------------------------+
| Dossiers | [img]   [img]   [img]   [img]   |
|  Tribal  | Totem   Lave    Tunnel  Onde    |
|  Néon    |                                 |
|  SSD     | [img]   [img]   [img]   [img]   |
|          | Feu     Étoile  Glitch  Briques |
+----------+---------------------------------+
| Clic : jouer     Échap : fermer            |
+--------------------------------------------+
```

- **Un clic joue le média tout de suite.**
- **Bouton « Essayer »** : une fois activé, le média choisi ne se voit que sur le plan. Il part au public avec « Envoyer ».
- **Aperçu animé** au passage de la souris.
- **Recherche, dossiers, favoris, récents.**
- **Plusieurs quads à la fois** : la sélection reçoit le même média.

**Fait le 24 décembre** (`media_grid.rs`) : la grille, la recherche, les sortes de médias, les dossiers du disque, plusieurs surfaces à la fois. Au passage : ouvrir les médias lançait un ffmpeg par vidéo, tous ensemble ; pas plus de 4 maintenant.

**Fait ensuite** : favoris et récents (`media_marks.rs`), aperçu animé des vidéos (`layers/hovered.rs`), Essayer et Envoyer (`media_trial.rs`).

**Décidé par l'utilisateur** : les dossiers sont ceux du disque ; les favoris sont gardés sur l'ordinateur.

**Choisi en codant, à confirmer à l'écran** : en mode « Essayer », un clic ferme la grille pour laisser voir le plan. L'aperçu animé ne décode qu'une vidéo à la fois, sur un seul cœur, et reste fixe si softlight est déjà ralenti.

### 2.2 Scènes et cues

Premier écran après les médias.

**Fait** : dans `main` depuis le 24 décembre, essayé à l'écran par l'utilisateur (« c'est mieux, je préfère »).

**Avant** : une colonne de 330 points de large, une carte par ligne, scènes puis cues dans la même liste à faire défiler (`scenes_ui.rs`). Aucune notion de banque dans le code.

**Demandé par l'utilisateur (24 décembre)** : de vraies banques toujours disponibles, à la MadMapper, au lieu d'une liste à faire défiler.

**Décidé par l'utilisateur le 24 décembre** (photo de MadMapper, puis maquette cliquable ; remplace le croquis de 16 cases) :

- Un seul grand tableau de cases de couleur, 10 colonnes et autant de lignes que voulu, où **scènes et cues se mélangent** (choisi après le premier essai à l'écran, à la place d'une colonne de scènes à part). Une seule scène joue à la fois, où qu'elle soit.
- **Dans une colonne, une seule cue joue** : celle qu'on lance remplace celle qui jouait. Des colonnes différentes jouent ensemble.
- Pas de bouton qui lance toute une ligne : case par case.
- Une case montre son nom et sa couleur, pas d'image.
- Un bouton passe du tableau à la **timeline** : l'un ou l'autre.

```
+----------------------------------------------------------------+
| Banque [ Intro v ] [+]   [ Banques | Timeline ]           [GO] |
| 1          2          3          4         ...      10         |
| [S Intro ] [Lyres A ] [S Drop  ] [Flash   ]                    |
| [Strobe  ] [S Final ] [Lyres B ] [        ]                    |
| [S Tribal] [Vidéo A ] [        ] [Blinder ]                    |
+----------------------------------------------------------------+
```

Règles : GO et l'enchaînement auto restent dans la banque de la scène qui joue, ligne par ligne ; changer de banque ne lance et ne coupe rien ; un clic sur une case lance ; les cases se rangent à la souris, avec des trous si on veut. Un ancien show s'ouvre avec tout dans une première banque, les scènes dans la première colonne, chaque cue dans sa propre colonne (quitte à dépasser 10 colonnes) : il joue comme avant.

### 2.3 Les autres écrans

Tous retenus par l'utilisateur. **Dessin et calage d'abord** (choisi le 24 décembre), l'ordre des deux autres reste à fixer :

- **Dessin et calage** : placer, déformer et découper les surfaces, caler sur la déco. Choisi par l'utilisateur sur maquette (24 décembre), dans `main` depuis le 26 décembre, à essayer :
  - double-clic sur un bord : ajouter un point ; clic droit sur un point : l'enlever (découpes comprises) ;
  - loupe à côté du point pendant qu'il bouge ;
  - sur le vrai mur, avec « Curseur sur les sorties » (C) : la croix sur le point et le contour de la forme.
- **Panneau de réglages** : la colonne de droite. Croquis B choisi le 25 décembre (les réglages épinglés en haut, le reste replié, MIDI et tempo dans le clic droit) ; dans `main` depuis le 26 décembre, à essayer (`vagues/suite-2026-12-25.md`, étape 9).
- **Lumières et patch** : ajouter, adresser et régler les projecteurs, faire bouger les lyres. Croquis validé le 26 décembre, puis codé sur une branche, à essayer : la fiche dans la colonne de droite, une seule sélection, la carte de l'univers (`vagues/suite-2026-12-26.md`, lot B).

## 3. Autres corrections venues de la soirée du 20 décembre

| Sujet | Ce qu'on sait | À décider ou vérifier |
|---|---|---|
| ~~Surface sans média~~ | Vue noire en fusion Normal : elle cachait ce qui est dessous | **Fait le 25 décembre** : transparente partout (plan, sorties, pixel mapping) ; seul un masque cache |
| ~~Vidéos 4K~~ | Une 4K occupait 1,5 à 3,4 cœurs, une copie 720p 0,2 à 0,4 | **Fait le 25 décembre** : la carte graphique décode ce qui dépasse le Full HD (travail du processeur divisé par trois environ), avec retour automatique au processeur. À vérifier pendant un vrai show, sur chaque ordinateur |
| Ouvrir un projet coupe la vidéo | Voulu : rien ne sort à l'ouverture d'un show | Garder la règle, ou une exception demandée à l'écran ? |
| « Autoriser l'IA » se décoche | Voulu : décoché à chaque lancement (`ai_bridge.rs`) | Le retenir ou non |
| ~~Pont IA limité~~ | Ne pouvait ni déplacer une forme, ni enregistrer, ni régler la fusion | **Fait le 25 décembre** : déplacer surfaces et projecteurs, tourner les tubes (en Édition, jamais ce qui est verrouillé), enregistrer dans le fichier du show, fusion, volume, grandes timelines, enchaînement auto, source du tempo, son, couper les lasers, régler le lien OSC |
| App Mac bloquée | Pas signée : « Ouvrir quand même » sur chaque nouveau Mac | Compte développeur Apple payant, ou rester ainsi |
| ~~Import SVG~~ | Un trou devenait une surface pleine ; chaque fichier était recadré à 8 m de large | **Fait le 25 décembre** : trous en découpes ; la page du fichier est posée, plus le dessin seul |

## 4. À essayer à l'écran

Aucun compte rendu ne parle de : tubes et barres tournés sur le plan, mode invité, cue tenue, contrôleur MIDI, et les quatre points de `reprise.md`. Tous sont dans `vagues/essai-nuit-2026-12-25.md`, avec ce qui a été écrit le 25 décembre, dont le lien OSC avec MadMapper.

## 5. Ce qui manque

Préparé le 26 décembre 2026, à la demande de l'utilisateur. **Rien n'est codé avant son oui** : le même jour, il a validé les croquis des lots 1, 2 et 4. Croquis, détail et pièges trouvés dans le code : `vagues/suite-2026-12-26.md`.

| Ordre | Lot | Pourquoi | Taille | Attend |
|---|---|---|---|---|
| 1 | **A1. Ajouter des médias par un bouton** (fichiers, dossier entier) | Sur son PC Linux, aucun moyen d'ajouter une vidéo soi-même ; 471 boucles à y mettre | petit | codé, à essayer avec lui |
| 2 | **A2. Tourner une surface à la main** ; A3, la liste des surfaces lisible | Demandé le 25 décembre pour le masque du vidéoprojecteur | petit à moyen | codés, à essayer avec lui |
| 3 | **Essai pas à pas** avec lui, puis corrections | Rien de ce qui a été écrit les 25 et 26 décembre n'a de compte rendu (`vagues/essai-nuit-2026-12-25.md`, `vagues/essai-suite-2026-12-26.md`) | selon ce qu'on trouve | un moment ensemble |
| 4 | **B. Lumières et patch** : une seule sélection, nom et mode changés sans supprimer, carte de l'univers | Dernier écran de l'ergonomie (2.3) | moyen | codé, à essayer avec lui |
| 5 | **C1. Appli Android** pour ses téléphones | Choisie le 25 décembre | moyen | commencée le 27 décembre : l'annonce de softlight et l'appli sont codées (branche `suite/annonce-reseau`), jamais essayées sur un téléphone ; sa clé de signature |
| 6 | **C2. Voir le show en 3D** avec BlenderDMX | Choisi le 25 décembre | gros | à quoi il servira d'abord |
| 7 | **C3, C4. NDI et autres sources, laser de dessin** | Il a un laser ILDA en USB, une caméra réseau ou NDI, Spout | moyen à gros | lesquels exactement, puis un croquis |
| 8 | **D. Petites idées** | Section 7 des propositions | petit | son choix |

À part : **E. la bêta** Windows et Mac, [publiée le 26 décembre](https://github.com/mrfrenchbox/softlight/releases/tag/beta-2026-12-26). Et plus tard, ce que le cahier des charges prévoit encore (lot F).

## 6. Sources

- Comptes rendus de la soirée du 20 décembre, gardés hors du dépôt.
- Vérifié dans le code le 24 décembre : découpes, plage de tempo, menu des médias, case de l'IA. Le reste vient des comptes rendus.
- Vérifié dans le code le 26 décembre : la section 5 (glisser de fichiers sous Wayland, forme des surfaces, commandes du patch, lecture des GDTF).
