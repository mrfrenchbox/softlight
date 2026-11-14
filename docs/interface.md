# Interface — principes et maquette

Maquette : `spikes/ui-design`, version 3 (14 novembre 2026), sur le modèle MadMapper du cahier des charges v0.3. Elle n'est reliée à aucun matériel : un kit de démonstration (3 surfaces vidéo, une surface de contenu LED, un masque, 3 sorties, 8 lyres, 6 wash, 12 barres LED, 5 scènes, 4 cues) tourne en mémoire. Le style est volontairement sobre ; les thèmes viendront plus tard.

![Écran de régie](images/maquette-regie.png)

## Organisation

- **Haut** : mode Édition / Live, vues, tempo, master, noir.
- **Gauche** : onglets compacts à la MadMapper, en icônes, l'onglet actif affichant son nom : Surfaces · Lyres · Wash · Barres LED · Sorties · Médias. Chaque onglet ne montre que ses éléments et ce qu'ils font en ce moment.
- **Centre** : le plan. Surfaces avec leur média, cadres bleus des sorties, projecteurs qui montrent leur sortie réelle.
- **Droite** : l'inspecteur de ce qui est sélectionné ; chaque réglage porte une puce qui dit d'où vient sa valeur (Scène, Modifié, Timeline, Cue).
- **Bas** : un menu choisit le panneau, comme dans MadMapper : Scènes · Cues · Timelines, Liste de contrôle, Moniteur DMX, Notes ; Bibliothèque, Éditeur de matériaux et Éditeur de fixtures viendront ensuite.

Mode d'emploi : [creer-des-effets.md](creer-des-effets.md).

## Règles d'ergonomie appliquées

| Règle | Application dans softlight |
|---|---|
| Une couleur = un sens | Ambre pour « sélectionné / actif », bleu pointillé pour les sorties, rouge pour le noir et les erreurs, vert pour « tout va bien ». |
| Peu d'éblouissement en salle noire | Thème sombre en gris, jamais de grandes surfaces blanches. |
| Compacité | Onglets en icônes et panneau du bas à menu, pour laisser la place au plan. |
| Taille des cibles selon l'usage | Grandes cartes de scènes et de cues, gros bouton Go et Noir ; petits boutons pour les réglages. |
| Reconnaître plutôt que mémoriser | Info-bulle avec raccourci sur chaque contrôle, palette de commandes (Ctrl+K), aide (F1). |
| Visibilité de l'état | Puce d'origine sur chaque réglage, point orange sur une scène modifiée, cue allumée quand elle joue, tête de lecture dans la timeline. |
| Prévention des erreurs | Mode Live qui verrouille le plan ; formes verrouillables ; « Revenir à la scène ». |
| Cohérence | Un même composant de réglage partout ; clic droit = actions sur l'objet, partout. |

## Limites de la maquette

- Aucune sortie DMX ni vidéo réelle ; le moniteur DMX montre ce qui serait envoyé.
- Rendu calculé par le processeur en basse résolution (192 × 108) ; le vrai logiciel le fera sur la carte graphique.
- Vidéos décodées par le programme `ffmpeg` ; flux live simulés.
- Déformation des quads par interpolation simple, pas encore une vraie perspective.
- Les positions de lyres (Public, Centre…) ne changent pas encore le rendu.

Lancer la maquette :

```bash
cargo run --release -p spike-ui-design
```
