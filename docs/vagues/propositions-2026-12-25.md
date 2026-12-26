# Propositions de la nuit du 25 décembre 2026

**Suite et ordre proposé, depuis le 26 décembre** : `suite-2026-12-26.md`, avec ce qui a été vérifié depuis (licences, pièges dans le code).

Rien de ce qui suit n'est codé, sauf la colonne de droite (section 4), choisie et codée le 25 décembre, et la coupure des lasers d'une touche ou du téléphone (section 7). Pour chaque sujet : ce que ça apporterait, comment je m'y prendrais, ce que ça coûte, puis les questions pour l'utilisateur. Ses réponses se notent ici ; le plan (`plan-vague3.md`) et la feuille de route (`roadmap.md`) suivent ensuite.

## 1. Appli Android de la télécommande (étape 4.8)

**Aujourd'hui** : la télécommande est une page web servie par softlight. Le téléphone l'ouvre en scannant le QR code de la fenêtre « Télécommande », tape le code à 6 chiffres une fois, et son navigateur garde l'appairage. Rien à installer.

**Ce qu'une appli ajouterait** : trouver softlight toute seule sur le Wi-Fi, même quand l'adresse du PC change (plus de QR code à rescanner) ; une icône sur l'écran d'accueil ; le plein écran ; l'écran du téléphone qui ne s'éteint pas pendant le show ; l'appairage gardé même si le navigateur efface ses données.

**Trois chemins** :

- **A. Un raccourci, sans appli.** « Ajouter à l'écran d'accueil » dans Chrome, déjà possible aujourd'hui. Limites : la page n'est pas chiffrée, donc Android en fait un simple raccourci vers le navigateur ; l'écran qui reste allumé n'est pas permis à une page non chiffrée ; il faut rescanner le QR code quand l'adresse du PC change.
- **B. Une petite appli Android (ma recommandation).** Une fenêtre qui affiche la même page (une seule télécommande à tenir à jour), plus ce que la page ne peut pas faire : chercher softlight sur le réseau, garder l'écran allumé, plein écran. Pour qu'elle le trouve, softlight s'annoncerait sur le Wi-Fi comme le fait une imprimante (« mDNS », avec la bibliothèque Rust libre `mdns-sd`). Cette annonce est petite, peut se faire avant l'appli, et servira à d'autres appareils.
  - *Fabrication* : soit Java et les outils Android installés sur ce PC (3 à 5 Go), soit GitHub Actions, qui fabrique l'appli à chaque version sans rien installer ici. L'appli doit être signée par une clé que l'utilisateur crée lui-même et range dans les secrets du dépôt ; elle n'est jamais collée dans une conversation.
  - *Diffusion* : un fichier à installer à la main sur ses téléphones ; ou le Play Store (compte développeur payant une fois ; un compte personnel récent doit faire essayer l'appli par 12 testeurs pendant 14 jours avant de la publier) ; ou F-Droid, le magasin d'applis libres. Attention : Google impose maintenant que les applis installées à la main viennent de développeurs vérifiés, depuis le 30 septembre 2026 dans quatre pays, partout en 2027. Un compte gratuit « diffusion limitée », sans pièce d'identité, permettrait jusqu'à 20 appareils. À revérifier au moment de publier : ces règles changent.
- **C. softlight complet sur Android** : prévu plus tard, pas dans cette étape.

**Questions** :
1. Le raccourci (A) suffit-il pour commencer, ou faut-il l'appli (B) ?
2. Si B : seulement pour tes téléphones, ou pour d'autres utilisateurs (Play Store, F-Droid) ?
3. Fabrication : outils Android sur ce PC, ou GitHub Actions ?
4. Un iPhone un jour ? Si oui, mieux vaut le savoir avant de choisir comment fabriquer l'appli.

## 2. Laser de dessin, ILDA (étape 4.9)

**Ce que c'est** : un laser piloté point par point par un boîtier (une « interface ILDA ») : il dessine des formes, des textes, des logos, calés sur la déco. Le laser DMX de l'étape 4.7 choisit seulement parmi ses motifs intégrés.

**Les boîtiers** : Ether Dream (réseau, protocole ouvert), IDN (la norme réseau de l'ILDA), LaserCube (Wi-Fi ou USB), Helios (USB, logiciel libre). Une bibliothèque Rust récente, `laser-dac`, parle à tous ceux-là et a un faux boîtier IDN pour essayer sans laser (licence MIT, vérifiée le 26 décembre : d'accord avec la GPL de softlight).

**Proposition en quatre étapes** :
1. **Sortie et sécurité d'abord** : trouver le boîtier, envoyer une mire, un interrupteur séparé comme pour le laser DMX (coupé au lancement, allumé après une question), coupure immédiate au noir, à la moindre erreur et si softlight cesse d'envoyer. Jamais de point immobile ni de forme minuscule à pleine puissance : softlight limiterait la vitesse et la taille. Zones interdites (au-dessus du public) dessinées sur le plan.
2. **Surfaces laser sur le plan**, comme les surfaces vidéo : une forme, ses découpes qui la suivent, le curseur visible sur le mur pour caler.
3. **Fichiers ILDA** (`.ild`) : jouer des animations toutes faites dans les scènes et les cues.
4. **Dessin point par point**, textes, effets au tempo.

Comme pour le laser DMX : softlight n'est pas un dispositif de sécurité, l'arrêt d'urgence du laser reste obligatoire, et les règles du lieu et du pays s'appliquent (le balayage du public en particulier).

**Questions** :
1. Quel laser et quel boîtier as-tu (marque, modèle, prise ILDA à 25 broches) ?
2. Pour quoi faire d'abord : logos et textes, formes calées sur la déco, effets au son ?
3. Le public : zones interdites obligatoires dans softlight, ou laissées au choix de l'utilisateur ?
4. Faut-il lire les animations d'autres logiciels (fichiers ILDA de Pangolin ou LaserOS, par exemple) ?

## 3. Visualiseur 3D (étape 4.10)

**Ce que c'est** : voir le show en 3D (faisceaux, gobos, fumée, écrans) pour le préparer sans les projecteurs, ou le montrer à un client.

**Deux chemins** :

- **A. Un visualiseur qui existe déjà (ma recommandation pour commencer).** softlight enverrait son plan au format MVR, la norme ouverte qui va avec les fichiers GDTF, et il envoie déjà l'Art-Net. BlenderDMX, une extension gratuite et libre (GPL, comme softlight) du logiciel 3D Blender, lit MVR, GDTF, Art-Net et sACN. Travail : l'export MVR, et dans softlight la hauteur et l'orientation de chaque projecteur (le plan est vu de dessus, sans hauteur). Moyen ; plutôt gros, vu le 26 décembre : softlight ne garde pas les fichiers GDTF que le MVR doit contenir (`suite-2026-12-26.md`, C2).
- **B. Notre propre visualiseur**, un programme à part comme le prévoit le cahier des charges : il recevrait l'état du show par le réseau, dessinerait faisceaux, fumée et surfaces vidéo en 3D. Très gros : plusieurs semaines.

**Questions** :
1. À quoi servirait-il d'abord : préparer chez toi, montrer à un client, caler les lyres sur place ?
2. Commencer par A (export MVR, essayé avec BlenderDMX) te convient-il ?
3. Faut-il voir les vidéos des surfaces en 3D, sur la déco ?
4. Sur quel ordinateur tournerait-il ?

## 4. Panneau de réglages, la colonne de droite (feuille de route 2.3)

La règle de la feuille de route : l'utilisateur dit d'abord ce qui le gêne, puis vient le croquis. Voici ce que je vois dans le code et les images, et deux croquis pour lancer la discussion.

**Ce que je vois** :
- Une seule longue colonne à faire défiler. Pour une lyre : intensité, couleur, palettes, position, faisceau, puis « Valeurs manuelles », repliées.
- Jusqu'à six choses par ligne (nom, curseur, valeur, origine « Scène », MIDI, tempo) dans 380 points : les noms longs débordent (« Rotation axe X » dans l'image du laser).
- Chaque sorte de chose (surface, sortie, projecteur, groupe, média) a sa propre façon de ranger ses réglages.

**Croquis A, des onglets** :

```
+------------------------------------------+
| Lyres face (4)                 [Suppr]   |
| Lyre basique · 11 canaux                 |
| [ Jeu ] [ Faisceau ] [ Mouvement ] [ Fiche ]
+------------------------------------------+
| Intensité  [==========      ]  80 %      |
| Couleur    (o) (o) (o) (o) (o) (o)       |
| Palettes   [Face] [Contre] [+]           |
+------------------------------------------+
```

**Croquis B, une colonne avec des épingles** : les réglages qu'on touche le plus restent en haut, le reste est replié.

```
+------------------------------------------+
| Lyres face (4)                           |
| Épinglés : [Int. 80 %] [Zoom] [Gobo]     |
+------------------------------------------+
| > Intensité et couleur                   |
| v Position                               |
|     [ joystick ]                         |
| > Faisceau                               |
| > Fiche (patch, nom, mode)               |
+------------------------------------------+
```

Possible avec l'un ou l'autre : une colonne qu'on élargit à la souris ; MIDI et tempo rangés dans le clic droit de la ligne, pour laisser la place au curseur ; la même organisation pour toutes les sortes de choses.

**Questions** :
1. Qu'est-ce qui te gêne le plus dans la colonne de droite pendant un show ? Et pendant la préparation ?
2. Croquis A, B, ou autre chose ?
3. Les petites icônes MIDI et tempo de chaque ligne : à garder en vue, ou dans le clic droit ?

**Réponse du 25 décembre** : croquis B, MIDI et tempo dans le clic droit. Dans `main` depuis le 26 décembre (étape 9 de `suite-2026-12-25.md`), à essayer ; la « Fiche » attend l'écran « Lumières et patch » (section 6).

## 5. Suite des entrées vidéo : NDI, Spout, Syphon, caméras réseau, son des cartes de capture (étape 4.6)

**En attendant** : un logiciel qui transforme ces sources en caméra virtuelle les met déjà dans la liste de softlight (OBS, « NDI Webcam Input » des outils NDI gratuits, SpoutCam).

- **NDI** (caméra réseau, appli de téléphone, autre PC). Le kit NDI n'est pas libre : ses conditions permettent de le livrer avec un logiciel si la licence de ce logiciel reprend les siennes, ce qui ne semble pas compatible avec la GPL de softlight (à confirmer). Proposition : softlight ne le livre pas, il s'en sert seulement s'il est déjà installé sur l'ordinateur (installateur gratuit de NDI). Travail : moyen. Questions : ce choix te va-t-il ? Quelles sources NDI as-tu ?
- **Spout** (Windows) et **Syphon** (Mac) : partager l'image avec Resolume, TouchDesigner ou MadMapper sur le même ordinateur. Libres. Travail délicat : brancher la carte graphique de softlight sur celle de l'autre logiciel, et rien ici pour essayer (Syphon seulement sur le Mac). Question : en as-tu besoin, et avec quel logiciel ?
- **Caméras réseau** (adresse « rtsp:// ») : ffmpeg sait déjà les lire. Règle proposée : l'adresse de la caméra, et son mot de passe s'il y en a un, restent dans les réglages de l'ordinateur, écrits par l'utilisateur, jamais dans le show ; le show garde seulement le nom de la caméra. Ainsi un show reçu de quelqu'un ne fait jamais ouvrir une adresse. Travail : petit à moyen. Question : as-tu une caméra réseau ?
- **Son des cartes de capture** : ffmpeg peut lire l'entrée son de la carte ; il faudrait le mêler au son des vidéos, calé sur l'image. Travail : moyen. Question : utile pour toi (un musicien filmé, la sortie d'une console) ?

## 6. Écran « Lumières et patch » (feuille de route 2.3)

Croquis seulement, comme convenu le 25 décembre : rien n'est codé. Même règle que pour la colonne de droite : tu dis d'abord ce qui te gêne, puis on choisit.

**Ce que je vois dans le code** (25 décembre) :
- **Ajouter** : une fenêtre à part (type intégré ou fichier GDTF, mode, nombre, nom, univers et adresse, onglet, groupe), ouverte depuis Lyres, Fixes ou la vue Patch. Bien rodée.
- **Adresser** : la vue Patch, un tableau (N°, nom, type, mode, univers, adresse, canaux, DIP). Le nom et le mode ne s'y changent pas : pour un autre mode, il faut supprimer le projecteur et le rajouter, alors que la vue elle-même conseille « Choisis un autre mode » quand softlight ne peut pas régler la lumière d'un mode.
- **Deux sélections** : la vue Patch a la sienne, le plan et la colonne de droite la leur. Cliquer une ligne du patch ne montre pas le projecteur sur le plan, et inversement ; « Localiser » n'est que dans le clic droit du plan et des listes.
- **Où est quoi** : rien ne montre un univers en entier, ses trous et ses chevauchements ; on le devine en lisant les adresses ligne par ligne.
- **Régler et faire bouger** : la colonne de droite (épinglés, joystick, presets, effets), le panneau Palettes en bas (positions et mouvements du groupe), « Viser ici » au clic droit du plan, la manette. Éparpillé, mais chaque morceau marche.
- **Envoyer** : les destinations de chaque univers sont dans la vue Interfaces, loin du patch.

**Croquis A, une vue « Lumières » à la place de la vue Patch** : le tableau à gauche, la carte de l'univers à droite, une seule sélection avec le plan.

```
+-----------------------------------------------------------------------+
| Lumières  [+ Ajouter] [Adresser à la suite…] [Localiser]  [Recherche] |
+--------------------------------------------+--------------------------+
| N°  Nom      Type · mode        U.Adr   Ch | Univers [1] 2  3   → Art-Net 2.0.0.10
|  1  Spot 1   MegaPointe · 39ch  1.001   39 | ##########====....       |
|  2  Spot 2   MegaPointe · 39ch  1.040   39 | ......................   |
|  3  Wash 1   Aura XB · 14ch     1.079   14 | ......!!.............    |
|  …                                         | (512 cases, une par canal ;
|                                            |  ! orange : chevauchement)
+--------------------------------------------+--------------------------+
```

- Un clic sur une ligne sélectionne aussi le projecteur sur le plan et dans la colonne de droite ; un clic sur un bloc de la carte aussi. Glisser un bloc le réadresse (même refus qu'aujourd'hui pour un chevauchement).
- La destination de l'univers (boîtier USB, node Art-Net, sACN) est rappelée au-dessus de sa carte, avec un lien vers la vue Interfaces.

**Croquis B, une « Fiche » dans la colonne de droite** : la vue Patch garde son tableau (avec la même sélection que le plan), et chaque projecteur a sa fiche, repliée comme les autres sections, qu'on peut épingler.

```
+------------------------------------------+
| v FICHE                                  |
|   Nom      [Spot 3                 ]     |
|   Type     Martin MAC Aura XB            |
|   Mode     [14 canaux           v]       |
|   Adresse  U [1] . [033]   33 → 46       |
|            DIP : lever 1, 6              |
|   [Localiser]                            |
+------------------------------------------+
```

- Plusieurs projecteurs sélectionnés : « Adresser à la suite à partir de U.Adr » au lieu de l'adresse, et le mode pour tous ceux du même type.
- Changer de mode garde le projecteur à sa place sur le plan, dans ses groupes, ses scènes et ses cues ; les réglages que le nouveau mode n'a pas sont oubliés, et Ctrl+Z les rend.

Possible avec l'un ou l'autre : renommer et changer de mode sans supprimer ; une seule sélection pour le plan et le patch ; « Localiser » à côté de chaque projecteur.

**Questions** :
1. Qu'est-ce qui te gêne le plus quand tu prépares les lumières d'une soirée : ajouter, adresser, retrouver qui est qui, régler, faire bouger ?
2. Une seule sélection pour le plan et le patch : oui ?
3. Changer le mode ou le nom d'un projecteur sans le supprimer : utile ? (C'est le plus gros des deux travaux : le patch et le canevas doivent suivre ensemble, annulation comprise.)
4. Croquis A (une vue Lumières à part), B (la fiche dans la colonne de droite), les deux, ou autre chose ?
5. La carte des univers, où l'on glisse un bloc pour le réadresser : utile, ou gadget ?

## 7. Petites idées qui attendent ton avis (25 décembre, suite)

Faite sans attendre, parce qu'elle ne fait que renforcer une sécurité : couper les lasers d'une touche MIDI, d'un bouton de la manette ou du téléphone (`suite-2026-12-25.md`, étape 11). Les autres changent ce que tu vois ou demandent un choix, donc j'attends ta réponse :

- **Retard du son pour un projecteur lent** : le son des vidéos arrive avant l'image d'un vidéoprojecteur qui traite l'image. Un réglage « Retard du son » (en millisecondes) dans le menu du son, gardé par l'ordinateur, est simple à brancher. Deux limites : le moteur du son relance une piste en avance de plus d'un quart de seconde, donc le retard serait plafonné à 200 ms environ ; et les lumières, elles, ne sont pas retardées. Questions : faut-il retarder aussi le morceau de la grande timeline (il se décalerait des lumières), ou seulement le son des vidéos ? 200 ms suffisent-ils pour tes projecteurs ?
- **Alerte de batterie** : sur un portable, « Sur batterie · 23 % » en orange dans la barre d'état dès que le chargeur est débranché, en rouge sous 10 %. Utile surtout sur le Mac. Il faudrait une petite bibliothèque de plus (`starship-battery`, celle du terminal Starship) ou lancer des programmes du système, et je ne peux l'essayer ni sur Mac ni sur un portable ici. Question : utile pour toi ?
- **Schéma de la manette** : dans la vue Interfaces, la manette dessinée avec ce que fait chaque bouton, au lieu de la seule liste repliée. Question : utile, ou la liste suffit ?
- **Limite de flashs par seconde** (sécurité du public, épilepsie) : brider les stroboscopes et les effets qui clignotent à 3 flashs par seconde. Il faut décider ce qui compte comme flash (le stroboscope d'une lyre, une intensité qui clignote au tempo, une vidéo) et si c'est allumé au départ. Question : en veux-tu une, et pour quoi ?
- **Test canal par canal** d'un projecteur sans notice : il irait avec l'écran « Lumières et patch » (section 6). Question : l'ajouter au croquis ?
- **Laser** : un filtre « Lasers » dans la liste Fixes ; une valeur de coupure par canal, pour un laser qui ne s'éteint pas à 0. Question : ton laser en a-t-il besoin ? (Sa notice le dit.)

## Sources

- Play Store, essai par 12 testeurs pendant 14 jours : [aide de la Play Console](https://support.google.com/googleplay/android-developer/answer/14151465).
- Vérification des développeurs Android : [page de Google](https://developer.android.com/developer-verification), [annonce de mars 2026](https://android-developers.googleblog.com/2026/03/android-developer-verification-rolling-out-to-all-developers.html).
- NDI, livraison avec un logiciel et chargement à la demande : [distribution](https://docs.ndi.video/docs/sdk/software-distribution), [chargement dynamique](https://docs.ndi.video/docs/sdk/dynamic-loading-of-ndi-libraries).
- BlenderDMX : [page de l'extension](https://extensions.blender.org/add-ons/open-stage-blender-dmx), [dépôt](https://github.com/open-stage/blender-dmx).
- Boîtiers laser : [bibliothèque `laser-dac`](https://github.com/ModulaserApp/laser-dac-rs), [Helios](https://github.com/Grix/helios_dac).
