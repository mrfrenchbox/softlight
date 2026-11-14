# Interface — principes et maquette

Maquette : `spikes/ui-design` (14 novembre 2026). Elle n'est reliée à aucun matériel : un kit de démonstration (écran LED, 8 lyres face, 6 lyres contre, 12 barres LED) tourne en mémoire pour montrer l'organisation de l'écran et les interactions. Le style est volontairement sobre ; les thèmes viendront plus tard.

![Écran de régie](images/maquette-regie.png)

## Règles d'ergonomie appliquées

| Règle | Application dans softlight |
|---|---|
| Une couleur = un sens | Une seule couleur d'accent (ambre) pour « sélectionné / actif ». Rouge uniquement pour le noir et les erreurs, vert pour « tout va bien ». |
| Peu d'éblouissement en salle noire | Thème sombre en gris (jamais de noir pur ni de blanc pur en grandes surfaces), contraste suffisant pour lire le texte. |
| Hiérarchie visuelle | Titres de section discrets en petites capitales, valeurs en clair, libellés en gris. Le canevas reste la zone la plus visible. |
| Grille d'espacement | Tous les écarts sont des multiples de 8 points ; les valeurs des paramètres sont alignées en colonne. |
| Taille des cibles selon l'usage (loi de Fitts) | Cases de la grille et bouton Noir grands, car utilisés en live sans viser. Petits boutons à icône pour les réglages. |
| Reconnaître plutôt que mémoriser | Info-bulle sur chaque contrôle avec son raccourci, palette de commandes (Ctrl+K) qui liste toutes les actions, aide (F1). |
| Retour immédiat | Survol, sélection, look actif encadré, barre de fondu en cours, point de tempo qui bat, barre d'état des sorties. |
| Visibilité de l'état | La puce de source (Look, Manuel, Vidéo, Effet) dit d'où vient chaque valeur ; la puce MIDI dit si un paramètre est assigné. |
| Prévention des erreurs | Mode Live qui verrouille le plan ; verrou par groupe ; Échap annule dans l'ordre (apprentissage MIDI, puis valeurs manuelles, puis sélection). |
| Cohérence | Un même composant de ligne de paramètre partout ; clic droit = actions sur l'objet, partout. |
| États vides utiles | Un panneau vide explique quoi faire (« Clique un projecteur sur le plan… »). |

## Ce que la maquette permet d'essayer

- **Sélection** : clic, Maj + clic, lasso en glissant dans le vide, double-clic pour tout le groupe, ou clic sur un groupe dans la liste.
- **Déplacement** des projecteurs sur le plan en mode Édition (bloqué en Live ou si le groupe est verrouillé).
- **Navigation** : molette pour zoomer, Espace + glisser pour déplacer la vue, Origine pour recadrer.
- **Réglage à la main** dans l'inspecteur : couleur, intensité, mouvement. La puce « Réglé à la main » apparaît ; « Relâcher » rend la main à la grille (la règle de priorité du cahier des charges).
- **Grille de scènes** : clic sur une case pour lancer un look sur sa piste, clic à nouveau pour l'arrêter, clic sur l'en-tête pour lancer toute la scène, touches 1 à 9, G pour la scène suivante.
- **Glisser-déposer** un média de la liste vers une case vide de la grille pour créer un look.
- **Apprentissage MIDI** : clic droit sur un paramètre, « Apprendre MIDI » ; sans contrôleur, la touche M simule un contrôle.
- **Clic droit sur le plan** : localiser (faire clignoter), sélectionner le groupe, relâcher, recadrer.
- **Noir général** : bouton rouge ou Ctrl+B.

## Médias, effets et surfaces

Depuis la deuxième version de la maquette :

- **Bibliothèque triée** (images, vidéos, matériaux, flux live, effets) avec vignettes animées, filtres par catégorie et une explication sur chaque entrée.
- **Moteur de rendu** : changer de média change vraiment ce que montrent l'écran, les barres LED, les lyres qui suivent l'écran et les surfaces.
- **Looks éditables** (double-clic ou clic droit sur une case) : choix de l'image et pile d'effets ordonnée.
- **Surfaces** façon MadMapper : quads déformables, triangles, cercles, formes libres, masques, ordre des calques, image par surface.
- **SVG** : import par bouton ou glisser-déposer, export des surfaces.
- **Import de fichiers** images et vidéos par glisser-déposer.

Mode d'emploi détaillé : [creer-des-effets.md](creer-des-effets.md).

![Un look et sa pile d'effets](images/maquette-look.png)

## Limites de la maquette

- Aucune sortie DMX ni vidéo réelle ; les couleurs et mouvements sont simulés.
- Le rendu est calculé par le processeur en basse résolution (192 × 108) ; le vrai logiciel le fera sur la carte graphique, en pleine résolution.
- Les vidéos sont décodées par le programme `ffmpeg`, qui doit être installé ; les flux live sont simulés.
- La déformation des quads est une interpolation simple, pas encore une vraie perspective.
- Les vues Patch et Sorties sont vides.
- Les positions, la vitesse et la taille de mouvement ne changent pas encore le rendu.
- Panneaux fixes (redimensionnables), sans ancrage libre : c'est volontaire pour la lisibilité, à rediscuter.

Lancer la maquette :

```bash
cargo run --release -p spike-ui-design
```
