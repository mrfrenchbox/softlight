# Essai de la nuit du 25 décembre 2026, pas à pas

Tout ce qui a été écrit dans la nuit (`nuit-2026-12-25.md`) est vérifié par les tests et par des images dessinées hors écran, jamais dans la fenêtre ni avec du matériel. Cette page sert à l'essayer ensemble, une partie après l'autre. Chaque partie se fait seule : on s'arrête où on veut.

Pour chaque point : **fais**, puis regarde si tu vois ce qui est écrit. Dis à Claude « OK » ou ce que tu as vu à la place ; Claude le note ici, dans la colonne de droite des tableaux, puis corrige.

## 0. Avant de commencer

- **Lancer** (ou demander à Claude de le faire) : `cd ~/softlight && ~/softlight-wt/nuit/target/release/softlight`. Le programme prend tes matériaux dans `~/softlight/materiaux` par le lien `materiaux` posé à côté de lui (`reprise.md`).
- **Essaie sur une copie de ton show** (Ctrl+Maj+S, un autre nom). Un softlight plus ancien (celui du Mac ou d'un autre PC) ouvre un show de cette version, mais oublie en l'enregistrant ce qu'il ne connaît pas, les grandes timelines par exemple.
- Chaque changement s'annule avec Ctrl+Z. Le noir d'urgence (Ctrl+B) marche partout.
- À avoir sous la main, selon les parties : un casque ou des enceintes et un fichier son (mp3…), un téléphone sur le même Wi-Fi, une webcam, le boîtier DMX et les lumières, la manette, un contrôleur MIDI, le laser et sa clé.

## 1. À l'écran, sans matériel

| Fais | Tu dois voir | Vu |
|---|---|---|
| Plan, en Édition : double-clic sur le bord d'une surface | un petit rond montre d'avance où va le point, puis un point s'ajoute | |
| Clic droit sur un point | il s'enlève (tant qu'il en reste assez pour une forme) ; pareil dans une découpe | |
| Glisse un point | une loupe à côté montre le détail sous le point | |
| Une surface sans média, posée sur une autre | elle ne cache plus rien ; seule une surface « Masque » cache | |
| Importe un SVG avec un trou (un « O », par exemple) | le trou devient une découpe ; la page du fichier est posée sur le plan | |
| Clic droit sur le plan, « Viser ici » | les lyres choisies (ou toutes) visent ce point du sol | |
| Rétrécis la fenêtre peu à peu, puis élargis-la | les mots de la barre du haut se raccourcissent, puis elle passe sur deux lignes (Noir en haut à droite) ; jamais de boutons les uns sur les autres ; elle revient sur une ligne en élargissant | |
| « Ajouter des projecteurs », vue Patch, destinations DMX | les flèches s'affichent (« 1 → 11 »), plus de carré vide | |
| Ouvre un deuxième softlight | il est signalé, pas refusé | |
| Ouvre un show, ne touche à rien pendant deux minutes, puis ferme | pas de question « enregistrer ? », pas de copie `.secours` à côté du show | |
| Deux surfaces l'une sur l'autre, une sortie vidéo ouverte ; celle du dessus en « Produit », puis en « Écran » (inspecteur, Fusion) | Produit : son blanc laisse voir dessous, son noir cache ; Écran : son noir laisse voir dessous, son blanc éclaircit ; pareil sur la sortie que sur le plan | |
| La même chose avec une barre LED en pixel mapping sous les deux surfaces, puis le master à moitié, puis Noir | la barre prend la couleur mélangée qu'on voit ; tout baisse avec le master ; Noir éteint tout | |

**Grandes timelines** (panneau du bas, onglet « Grandes timelines ») :

| Fais | Tu dois voir | Vu |
|---|---|---|
| « + », horloge « Suit le tempo » | une ligne de temps en mesures | |
| Clic droit sur une piste : une scène, puis une cue | des blocs qui se glissent, s'étirent et s'accrochent à la grille | |
| Lecture, pause, arrêt | elle part au premier temps de la mesure ; en pause tout reste ; arrêtée, tout revient à la scène en une seconde | |
| « Animer un réglage » sur une surface : « Gauche-droite » ou « Angle » | la surface bouge sur les sorties ; arrêtée, elle revient à sa place | |
| Bouton rouge (en Édition), joue quelques scènes, rebouton rouge | des blocs apparaissent ; un seul Ctrl+Z enlève tout | |
| Passe en Live (touche E) | on peut jouer la timeline, rien modifier | |

**Colonne de droite** (des lyres sélectionnées, la colonne à sa largeur de départ) :

| Fais | Tu dois voir | Vu |
|---|---|---|
| Regarde la colonne | en haut « Épinglés » avec l'intensité ; en dessous des sections repliées (Position, Couleur…) ; rien n'est coupé au bord droit | |
| Un clic sur le titre « Couleur », puis un autre | elle s'ouvre, puis se replie | |
| Clic droit sur le nom « Zoom » (dans « Valeurs manuelles » ou « Faisceau »), « Épingler en haut » | le zoom passe dans les épinglés, et n'est plus en double plus bas | |
| Clic droit sur le titre « Couleur », « Épingler en haut » | les pastilles restent ouvertes en haut ; « Ne plus épingler » au même endroit les remet en bas, repliées | |
| Un clic droit en bougeant un peu la souris pendant l'appui | le menu s'ouvre quand même, pour le réglage où l'appui a commencé | |
| Clic droit sur un réglage, « Effet au tempo » | un métronome devant son nom, les réglages de l'effet dessous et « Arrêter l'effet », qui l'arrête | |
| Ferme softlight, rouvre-le, ou ouvre un autre show | les épinglés sont toujours là (ce sont ceux de cet ordinateur), le show n'est pas marqué modifié | |

**Fait avant la nuit, jamais confirmé** :

| Fais | Tu dois voir | Vu |
|---|---|---|
| Grille des médias : taille des images, étoile des favoris, souris sur une vidéo | elle bouge sous la souris ; les favoris restent | |
| Une sortie vidéo ouverte, « Essayer » (en haut à droite de la grille), un média | il ne se voit que sur le plan, entouré de tirets orange ; le public garde ce qui jouait ; « Envoyer » le joue pour de bon | |
| Banques : deux cues d'une même colonne, glisser une case, changer de banque pendant que ça joue | rien ne s'arrête en changeant de banque | |
| En Live, Ctrl+N | refusé, rien ne se coupe | |
| Deux univers vers la même sortie réseau | le deuxième remplace le premier, sans clignotement | |
| Une grande photo jamais affichée, lancée pendant un mouvement de lyres | le mouvement reste fluide | |
| Vue Patch : change une adresse, puis Ctrl+Z | l'ancienne adresse revient | |

## 2. Le son

| Fais | Tu dois voir ou entendre | Vu |
|---|---|---|
| Haut-parleur à côté de « Vidéo » : coche « Son des vidéos », une vidéo avec du son sur une surface, « Vidéo » envoyée | le son sort ; le menu dit sur quelle sortie et quelles vidéos s'entendent | |
| Baisse l'opacité de la surface | le son baisse avec elle | |
| Noir d'urgence | l'image et la lumière s'éteignent, **le son continue** (voulu, à rediscuter si tu veux) | |
| Vitesse de la vidéo à 50 %, ou aller-retour | muet | |
| « Volume du son » dans la « Lecture » de la surface | seule cette surface change | |
| Glisse un fichier mp3 sur la fenêtre | une grande timeline à son nom, avec la forme d'onde | |
| Lecture | le morceau s'entend, même avec « Son des vidéos » décoché ; les blocs tombent en même temps que la musique | |
| Le son d'une vidéo projetée par un vidéoprojecteur lent | dis-nous s'il y a un décalage entre l'image et le son (pas de réglage de retard pour l'instant) | |

## 3. Le téléphone

1. Ouvre le port du pare-feu une fois : `sudo ufw allow 8765/tcp` (Claude peut le faire si tu lui dis oui).
2. Menu ☰ > **Télécommande sur téléphone…**, coche **Télécommande allumée**, vise le carré avec le téléphone, tape le code.

| Fais | Tu dois voir | Vu |
|---|---|---|
| Touche le tempo, GO, une scène | l'ordinateur suit tout de suite | |
| Une cue tenue (bord en pointillés), doigt posé puis levé | elle joue tant que le doigt est dessus | |
| « Lumières », le grand carré | les lyres suivent le doigt et s'arrêtent avec lui ; « Revenir à la scène » rend la main | |
| Noir sur le téléphone | tout s'éteint | |
| Coche « Invité » pour ce téléphone | plus de noir, de master ni d'auto ; l'auto reprend après le délai | |
| Éteins l'écran du téléphone pendant une cue tenue | elle s'arrête en 4 secondes au plus ; rallumé, il se reconnecte seul | |

## 3 bis. Le lien OSC (MadMapper ou un autre PC)

Écrit après la nuit, le 25 décembre (branche `suite/finitions`).

1. MadMapper ou l'autre softlight sur un autre ordinateur : ouvre le port une fois, `sudo ufw allow 8011/udp` (Claude peut le faire si tu lui dis oui).
2. Menu ☰ > **Lien OSC : MadMapper, autres PC…**, coche **Lien OSC allumé**. « Envoie à » : 127.0.0.1, port 8010 pour MadMapper sur ce PC ; sinon l'adresse de l'autre ordinateur.

| Fais | Tu dois voir | Vu |
|---|---|---|
| Dans MadMapper, relie `/softlight/scene` au choix de la scène (apprentissage), puis lance une scène dans softlight | MadMapper change de scène ; la fenêtre compte un message envoyé | |
| Tape le tempo dans softlight, avec `/softlight/tempo` relié au BPM de MadMapper | le BPM de MadMapper suit | |
| Clique une couleur dans les palettes, avec `/softlight/color` relié à une couleur de MadMapper | elle suit | |
| « Qui mène » : l'autre. Dans MadMapper, renvoi coché, change de scène | softlight lance la même scène ; « Dernier suivi » le dit | |
| « Qui mène » : les deux. Lance une scène dans softlight | elle ne se relance pas toute seule (l'écho de MadMapper est laissé de côté) | |
| Deux PC avec softlight : sur l'un « softlight » mène, sur l'autre « l'autre » ; lance une scène sur le premier | elle part aussi sur le second, avec le tempo | |
| Deux softlight sur le même PC, avec le même port | le second dit en rouge que le port est déjà pris | |

## 4. La caméra

| Fais | Tu dois voir | Vu |
|---|---|---|
| Médias, « Flux live », « Ajouter une caméra », puis sur une surface | l'image en direct, avec sa taille et ses images par seconde dans ses réglages | |
| Débranche la webcam | sa dernière image reste (ou rien, selon le réglage) ; la ligne du bas l'annonce | |
| Rebranche-la | elle revient seule en quelques secondes | |
| Une caméra déjà prise par un autre logiciel | refusée, avec un message clair | |
| Plus tard : la même chose sous Windows et sur le Mac (autorisation de la caméra demandée une fois) | | |

## 5. Le timecode (si une machine en envoie)

Horloge « Timecode » d'une grande timeline, puis MIDI, réseau (Art-Net) ou entrée son (LTC).

| Fais | Tu dois voir | Vu |
|---|---|---|
| Lance le timecode, « Commencer au timecode reçu maintenant », Lecture | le menu affiche ce qui est reçu, en vert ; la timeline suit | |
| Arrête le timecode | tout reste en place, rien ne s'éteint | |
| Saute plus loin, puis reviens en arrière | la timeline suit dans les deux sens | |

## 6. Les lumières, la manette, le MIDI

| Fais | Tu dois voir | Vu |
|---|---|---|
| Tubes tournés et placés comme dans la déco | les effets vidéo suivent leur place ; dis-nous de quel côté est le pixel 1 | |
| « Viser ici » avec les vraies lyres | les faisceaux tombent au bon endroit | |
| Manette en mode invité : joue, lâche | le show reprend seul après le délai | |
| Cue tenue à la manette | elle joue tant que le bouton est appuyé | |
| Un contrôleur MIDI : assigner, jouer, débrancher pendant une cue tenue | la cue s'arrête au débranchement | |
| Clic droit sur un réglage de la colonne de droite, « Assigner au MIDI », puis bouge un fader | un piano devant son nom ; son survol dit quel contrôle ; le clic droit propose de retirer l'assignation | |
| Si tu as un projecteur RGBA ou RGBWA : pastille Blanc, puis Ambre, puis une palette « Jaune » | le blanc reste sur le rouge, le vert et le bleu ; l'ambre s'allume pour les couleurs chaudes ; dis-nous si la teinte ressemble au plan | |
| Si tu as une lyre CMY (ou CMY + roue) : une pastille, puis le pixel mapping sur une vidéo | les drapeaux prennent la couleur, la roue reste ouverte, le gradateur suit la luminosité ; un drapeau réglé dans « Valeurs manuelles » garde sa valeur | |
| Deux sorties côte à côte sur la même vidéo, « Retard » à 200 ms sur l'une (section Calage) | l'une suit l'autre avec un temps de retard, sans saccade ; Ctrl+B les coupe toutes les deux au même instant ; avec un processeur LED, cherche la valeur qui les remet ensemble | |
| Une scène suivante avec une vidéo H.264 (ou H.265, ProRes…) qui n'est pas encore sur sa surface, puis Go | la vidéo apparaît avec sa première image tout de suite, sans garder un instant l'image d'avant ; pareil pour une vidéo qui arrive à mi-chemin d'un fondu | |

## 7. Le laser

**Sécurité d'abord** : faisceau vers un mur ou le plafond, personne devant, clé ou arrêt d'urgence du laser à la main. softlight n'est pas un dispositif de sécurité.

| Fais | Tu dois voir | Vu |
|---|---|---|
| Ajoute-le (type intégré « Laser DMX générique », compare le tableau des canaux avec sa notice) | il arrive dans Fixes ; l'interrupteur « Laser » apparaît en haut, coupé | |
| Interrupteur coupé, une scène qui allume le laser | **rien ne sort** ; sur le plan, des pointillés gris | |
| Allume l'interrupteur (un clic, puis « Allumer les lasers ») | il sort ; le bouton est orange | |
| Noir d'urgence, puis relève-le | il s'éteint aussitôt et **reste éteint** ; l'interrupteur est coupé, il faut le rallumer | |
| Master à 0, puis remonte-le | il s'éteint, puis revient avec le master | |
| Un clic sur l'interrupteur | coupé tout de suite | |
| Clic droit sur « Laser », « Assigner au MIDI », puis une touche du contrôleur (ou un bouton de la manette) ; allume les lasers, puis appuie sur la touche, deux fois | la touche est allumée tant que les lasers peuvent sortir ; le premier appui les coupe, le second ne les rallume pas ; le reste de la lumière ne bouge pas | |
| Lasers allumés, regarde le téléphone ; touche « Couper les lasers » | un bandeau orange « Lasers allumés » ; il les coupe et disparaît ; rien sur un téléphone invité | |
| Ferme et rouvre le show | l'interrupteur est coupé | |

## 8. L'IA

Coche **« Autoriser l'IA »** dans le menu ☰ (personne d'autre ne peut le faire). Claude parle alors à softlight par `sl-mcp` (`~/softlight-wt/nuit/target/release/sl-mcp`), sans captures d'écran. Demande-lui, en français :

| Demande | Tu dois voir | Vu |
|---|---|---|
| « Où sont les surfaces et les projecteurs ? » | une liste avec les places en mètres et la taille du plateau | |
| « Déplace telle surface d'un mètre vers la droite », en Édition | elle bouge ; Ctrl+Z la remet | |
| La même chose en Live | refusé, rien ne bouge | |
| « Tourne les tubes à 45° » | les tubes tournent, pas les lyres | |
| « Mets telle surface en Produit », « mets le volume de sa vidéo à 50 % » | c'est fait (les quatre fusions sont acceptées) | |
| « Lance telle grande timeline », « pause », « retire-la » | elle part, s'arrête, s'en va | |
| « Lance l'enchaînement auto » | il part (sans la question du menu : la demande en tient lieu) | |
| « Prends le tempo au son du PC », « allume le son des vidéos » | c'est fait ; ce ne sont pas des étapes de Ctrl+Z | |
| « Enregistre le show » | enregistré dans son fichier, sans fenêtre ; refusé pour un show jamais enregistré | |
| « Allume le lien OSC vers 127.0.0.1 », fenêtre « Lien OSC » ouverte ; puis « envoie-le à 8.8.8.8 » | allumé, la fenêtre montre l'adresse tout de suite ; la seconde est refusée (pas le réseau local), rien ne change | |
| « Coupe les lasers », puis « rallume-les » | coupés ; rallumer est refusé : seul toi, à l'écran | |

## 9. À la fin

Relire ensemble les choix faits sans toi (`nuit-2026-12-25.md`, section 5) et les propositions (`propositions-2026-12-25.md`). Puis décider quelles branches fusionner dans `main` (le numéro de format du canevas monte à la fusion) et quand publier une version : rien n'est envoyé en ligne sans ton accord.
