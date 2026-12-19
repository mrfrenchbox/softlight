# Branche `vague1/tubes` : tubes et barres sur le plan

19 décembre 2026. Plan : `docs/plan-vagues.md`, section 2.2. Choix de l'utilisateur le 19 décembre : poignées sur un seul tube sélectionné (plusieurs se déplacent seulement, ensemble), rotation de 15° en 15° (Alt : librement), case « Inverser le sens des pixels » avec angle et longueur en chiffres dans l'inspecteur, petit « 1 » sur le plan, les PAR ont les mêmes poignées.

## Ce qui est fait

- Chaque projecteur fixe (`Kind::LedBar` : barre, tube, PAR) a un angle, une longueur, une épaisseur et un sens des pixels (`model::Bar`). Par défaut : horizontal, 1,10 × 0,22 m, pixel 1 à gauche.
- Le plan le dessine tourné et étiré, ses pixels à partir du bout du pixel 1. Le clic et le lasso le prennent le long du tube, pas dans les coins vides autour.
- Un seul fixe sélectionné, en Édition, dans son onglet, sans cadenas : quatre carrés aux coins l'étirent (le coin opposé reste en place), un rond au-dessus le fait tourner. Pendant le geste, la taille ou l'angle s'affiche.
- Inspecteur, section « Sur le plan » : angle, longueur, « Inverser le sens des pixels ». Grisée en Live et sous cadenas.
- Le pixel mapping lit les pixels là où ils sont (`pixel_map::cell_point` le long de `Element::pixel_line`) : le plan et le DMX lisent toujours les mêmes points.
- Historique : chaque geste est une étape (« Tourner le projecteur », « Étirer le projecteur », « Inverser le sens des pixels ») ; en Live, l'annulation est refusée comme pour tout le plan.

## Données ajoutées au show

- Un champ facultatif `bar` par projecteur du canevas : `{"angle": degrés, "length": m, "width": m, "reversed": bool}`. Chaque partie est facultative (absente : celle par défaut). Le champ n'est **pas écrit** tant que le tube est celui par défaut : un show dont aucun tube n'a bougé garde exactement le même fichier.
- **Numéro de format inchangé (6)**, comme le veut la règle commune. **La fusion doit passer au format 7** : un softlight plus ancien ouvrirait un show récent sans rien dire, puis effacerait les angles et les tailles à son enregistrement.
- **Valeurs absurdes réparées à l'ouverture** (`model::repair_bars`, appelé par `document::from_text`), avec un seul message : angle qui n'est pas un nombre → 0°, angle ramené entre -180° et 180°, côté qui n'est pas un nombre → 1,10 m ou 0,22 m, côtés gardés entre 5 cm et 100 m.

## Fichiers touchés

- Nouveaux : `apps/softlight/src/model/bar.rs` (+ `bar/tests.rs`), `apps/softlight/src/canvas_bar.rs`, `apps/softlight/src/canvas/bar_handles.rs`, `apps/softlight/src/inspector_fixtures/plan_shape.rs`.
- Modifiés : `model.rs` (champ `Element::bar`), `document.rs` (réparation à l'ouverture), `canvas_draw.rs` (`OnScreen`, `element_box`, `fixture_box` remplace `fixture_rect` ; dessin des barres sorti dans `canvas_bar.rs`), `canvas.rs` (poignées dans le test du pointeur et les glissés, clic et lasso le long du tube), `canvas/menus.rs`, `canvas/hover_tip.rs`, `pixel_map.rs` (`cell_point` prend une ligne), `patch_bridge/light.rs`, `patch_bridge/rows.rs` (`BAR_BODY` = tube par défaut), `history/labels.rs`, `inspector_fixtures.rs`, et les tests qui créent un `Element`.
- Pas touché : `mcp_listener.rs` (l'angle pour l'IA viendra dans `vague2/ia-suite`).

## À essayer à l'écran (après la fusion)

- Onglet Fixes, un tube sélectionné : les quatre carrés et le rond apparaissent ; deux tubes sélectionnés : plus rien, ils se déplacent ensemble.
- Tourner : pas de 15°, Alt libre, l'angle affiché ; étirer par chaque coin, le coin opposé immobile ; un PAR rendu petit et carré.
- Cliquer sur le tube lui-même le déplace sans l'étirer (les carrés sont un peu en dehors des coins). À vérifier de loin (zoom faible), où les poignées sont proches.
- Le « 1 » orange au bon bout, qui change avec « Inverser le sens des pixels ».
- Ctrl+Z / Ctrl+Y sur chaque geste ; en Live, ni poignées, ni section modifiable, ni annulation d'un geste de plan.
- Un ancien show (celui du 13 décembre) s'ouvre identique ; enregistré sans rien toucher, son fichier ne change pas.

## À essayer avec les vrais tubes

- Pixel mapping sur un tube tourné à 90° puis à 45° : l'image sur les vrais tubes suit leur place dans la déco.
- Un tube monté à l'envers : « Inverser le sens des pixels » remet le dégradé dans le bon sens.
- La longueur réglée à la vraie longueur du tube : un dégradé couvre bien ses pixels, du premier au dernier.

## Lignes à ajouter à la carte du code

- `model/bar.rs` : comment un projecteur fixe est posé sur le plan (angle, taille, sens des pixels), ses coins, ses bouts, l'étirement par un coin, la réparation à l'ouverture. Lu par le dessin, le pixel mapping (`Element::pixel_line`), les poignées et l'inspecteur.
- `canvas_bar.rs` : dessin d'une barre tournée, pixels depuis le pixel 1, repère « 1 ». Appelé par `canvas_draw::draw_element`.
- `canvas/bar_handles.rs` : poignées du seul fixe sélectionné (coins : étirer ; rond : tourner, pas de 15°, Alt libre). Appelé par `canvas::canvas` (test du pointeur, glissé, dessin).
- `inspector_fixtures/plan_shape.rs` : section « Sur le plan » (angle, longueur, inverser le sens).
- `canvas_draw.rs` : `OnScreen` (corps d'un projecteur à l'écran, tourné pour une barre) sert au dessin, au clic et au lasso ; `element_body` donne le rectangle droit autour d'une barre tournée (cadrage, hors plateau, rangées).
- « Où regarder pour… » : une barre mal placée ou des pixels dans le mauvais ordre → `model/bar.rs`, puis `pixel_map::cell_point`.
