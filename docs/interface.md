# Interface — principes et maquette

Maquette : `spikes/ui-design`, version 4 (14 novembre 2026), sur le modèle MadMapper du cahier des charges v0.5. Elle n'est reliée à aucun matériel DMX : un kit de démonstration tourne en mémoire. Il comprend 3 surfaces vidéo (dont un mur avec une porte découpée), une surface de contenu LED, un masque, 3 sorties, 8 lyres spot, 6 wash motorisés, 12 barres LED, 5 groupes, 5 scènes et 4 cues. Les sorties vidéo, elles, peuvent maintenant s'afficher en vrai sur un écran ou un projecteur. Le style est volontairement sobre ; les thèmes viendront plus tard.

**Note du 15 novembre 2026.** Ce document décrit la maquette figée, gardée telle quelle comme référence. Le vrai logiciel (`apps/softlight`) en diffère maintenant : un seul onglet Lyres pour toutes les lyres (spot, beam, wash, hybride), filtré par modèle ; l'onglet « Barres LED » devenu « Fixes » ; un plateau à la taille du lieu et « Tout voir » ; un inspecteur qui montre les réglages du vrai type de chaque projecteur, et tout ce qu'a une sélection mixte, avec un compte. En Live, Échap ne fait rien sur une sortie. Ce que fait le logiciel : [softlight.md](softlight.md).

![Écran de régie](images/maquette-regie.png)

## Organisation

- **Haut** : mode Édition / Live, vues, tempo, master, noir.
- **Gauche** : des onglets compacts à la MadMapper, en icônes ; l'onglet actif affiche son nom. Les onglets sont Surfaces · Lyres · Wash · Barres LED · Groupes · Sorties · Médias. Chaque onglet ne montre que ses éléments et ce qu'ils font en ce moment.
- **Centre** : le plan, avec les surfaces et leur média, les cadres bleus des sorties et les projecteurs qui montrent leur sortie réelle. La barre d'outils du plan propose :
  - l'ajout de formes ;
  - le **quad point par point** (Maj+Q) et la **forme libre au stylo** (P) ;
  - le **curseur sur les sorties** (C).
- **Droite** : l'inspecteur de ce qui est sélectionné. Chaque réglage porte une puce qui dit d'où vient sa valeur (Scène, Modifié, Timeline, Tempo, Cue), puis deux boutons :
  - un piano, pour l'assigner à un contrôle MIDI ;
  - un métronome, pour le faire bouger au tempo (forme d'onde, durée en mesures, amplitude).
- **Bas** : un menu choisit le panneau, comme dans MadMapper : Scènes · Cues · Timelines, Liste de contrôle, Moniteur DMX, Notes. La Bibliothèque, l'Éditeur de matériaux et l'Éditeur de fixtures viendront ensuite.

Modes d'emploi : [creer-des-effets.md](creer-des-effets.md) et [materiaux-isf.md](materiaux-isf.md) pour écrire ses propres matériaux.

## Ce que montre l'inspecteur

- **Lyres et wash** : les attributs sont rangés par familles, comme sur une console (Dimmer, Position, Couleur, Gobo, Faisceau, Focus). Seuls les attributs que tous les projecteurs sélectionnés possèdent apparaissent : un wash ne montre ni gobo ni prisme. Un effet au tempo se répartit sur la sélection : Ensemble, Demi-vague ou Vague.
- **Médias** : les réglages propres à chaque matériau, lus dans son fichier ISF (un nombre dans son unité, une couleur, une case, une liste), avec MIDI et tempo. Sous la bibliothèque : « Nouveau matériau » et « Dossier » pour écrire les siens ; un crayon marque tes fichiers, un triangle rouge un fichier en erreur. Le bouton « Dupliquer (variante) » crée une copie à régler autrement. La liste « Joué sur » mène aux surfaces qui le jouent.
- **Surfaces** : les réglages du média pour cette surface seulement (le même média peut tourner plus vite ailleurs), l'opacité, la correction de couleur, la fusion (Normal ou Addition) et les découpes. Le **Calage** regroupe :
  - la grille fine (3 × 3, 4 × 4 ou 6 × 6 points, en losanges violets à glisser) ;
  - les bords adoucis ;
  - l'image dans la surface : zoom, décalage, rotation ;
  - les coordonnées exactes des coins.
  
  La section **Ajuster** (aussi au clic droit sur la surface) place l'image Étirée, Remplie ou Entière, met la surface au format du média, lui fait remplir une sortie ou la remet droite, et étale une image sur un groupe.
- **Groupes** : ils mélangent surfaces et projecteurs, dans un ordre réglable. On peut mettre un même média sur toutes les surfaces, ou étaler une seule image sur tout le groupe, et régler l'opacité ou les effets de toutes à la fois.
- **Sorties** : l'écran de diffusion (plein écran sur le projecteur, ou fenêtre de test) et la résolution. Le calage comprend la mire (grille, blanc, couleurs), la rotation, les miroirs, la luminosité, le fondu de bord gauche / droite avec son gamma, et le retard.

## Tester sur un vrai projecteur

1. Branche le projecteur et mets Windows en mode « Étendre ».
2. Dans l'onglet Sorties, choisis une sortie. Dans « Diffusion », choisis l'écran du projecteur. Si le projecteur a été branché après le lancement, clique d'abord la flèche pour relire la liste des écrans.
3. La sortie s'ouvre en plein écran sur le projecteur. **Échap** dans la sortie la referme.
4. Mire « Grille » pour caler le projecteur, puis « Adapter au format » pour que le cadre bleu ait la forme de l'image.
5. Active le curseur sur les sorties (C), puis dessine tes surfaces ou tes découpes au stylo en regardant le décor.

## Règles d'ergonomie appliquées

| Règle | Application dans softlight |
|---|---|
| Une couleur = un sens | Ambre pour « sélectionné / actif », bleu pointillé pour les sorties, orange pointillé pour les découpes, vert pour le tempo, rouge pour le noir et les erreurs. |
| Peu d'éblouissement en salle noire | Thème sombre en gris, jamais de grandes surfaces blanches. |
| Compacité | Onglets en icônes et panneau du bas à menu, pour laisser la place au plan. |
| Taille des cibles selon l'usage | Grandes cartes de scènes et de cues, gros bouton Go et Noir ; petits boutons pour les réglages. |
| Reconnaître plutôt que mémoriser | Info-bulle avec raccourci sur chaque contrôle, palette de commandes (Ctrl+K), aide (F1), consignes affichées pendant le dessin au stylo. |
| Visibilité de l'état | Puce d'origine sur chaque réglage, point orange sur une scène modifiée, cue allumée quand elle joue, tête de lecture dans la timeline. |
| Prévention des erreurs | Mode Live qui verrouille le plan ; formes verrouillables ; « Revenir à la scène » ; Échap ferme toujours une sortie plein écran ; avertissement si la sortie est envoyée sur l'écran principal. |
| Cohérence | Un même composant de réglage partout (curseur, puce, MIDI, tempo) ; clic droit = actions sur l'objet, partout. |

## Limites de la maquette

- Aucune sortie DMX réelle ; le moniteur DMX montre ce qui serait envoyé.
- Les images sont calculées par la carte graphique ; leur taille se choisit dans l'inspecteur d'une sortie : Légère 640 × 360, Nette 1280 × 720 (par défaut), Full HD 1920 × 1080.
- Le pixel mapping lit l'image de la surface du dessus seulement : il ne tient pas encore compte des bords adoucis, de la fusion Addition ni du mélange d'opacité avec la surface du dessous. Le moniteur DMX montre ce qui part : la couleur prise à l'image, pixel par pixel pour une barre LED.
- Le retard de sortie se règle mais n'est pas encore appliqué ; les fusions Produit et Écran ne sont pas encore appliquées (Normal et Addition marchent).
- Dans les timelines, raccourcir la durée laisse les clés au-delà de la fin, et glisser une clé par-dessus une autre peut les intervertir.
- Vidéos décodées par le programme `ffmpeg` ; flux live simulés ; pas encore de sortie NDI.
- L'export SVG écrit les découpes comme des trous ; à la réimportation, chaque trou revient comme une surface séparée.

Lancer la maquette :

```bash
cargo run --release -p spike-ui-design
```
