# softlight — premier logiciel (étape 1)

Lancer depuis le dossier du projet :

```
cargo run -p softlight --release
```

Au lancement, softlight rouvre le dernier show **avec la sortie DMX arrêtée** : rien ne s'allume par surprise. Le bouton « DMX arrêté / DMX envoyé » de la barre du haut la démarre et l'arrête.

## L'écran

![Onglet Projecteurs](apercu-softlight.png)

![Onglet Sorties](apercu-sorties.png)

- **Barre du haut** : menu Fichier (☰), nom du show (un • s'il y a des changements non enregistrés), annuler/refaire, puis à droite la sortie DMX, le master (n'agit que sur les intensités) et le **NOIR** d'urgence.
- **À gauche**, deux onglets : **Projecteurs** (le patch) et **Sorties** (où partent les univers).
- **Au centre**, le plan vu de dessus, le public en bas. Chaque projecteur est un rond de la couleur et de l'intensité qu'il reçoit.
- **À droite**, l'inspecteur : ce qui est sélectionné.
- **En bas**, le moniteur DMX : les 512 canaux de l'univers choisi, tels qu'ils partent (noir compris). Survoler un canal dit à quel projecteur et quel attribut il appartient.

## Patcher

1. Onglet **Projecteurs** → **Ajouter**.
2. Choisir le type : un type intégré (gradateur, LED RGB, RGBW, lyre basique) ou **Fichier GDTF…** pour lire le fichier du fabricant (gdtf-share.com). Les avertissements de lecture s'affichent sous le formulaire.
3. Mode, nombre, premier numéro, nom, adresse de départ (« Première libre » trouve la place). Ils sont adressés à la suite, et passent à l'univers suivant quand l'un est plein.
4. **Ajouter au patch** : ils apparaissent en ligne sur le plan, déjà sélectionnés.

Pour changer l'adresse d'un projecteur : le sélectionner, puis l'inspecteur. Pour plusieurs : « Adresser à la suite depuis », dans l'ordre de sélection.

## Régler

- Sélection : clic dans la liste ou sur le plan ; Ctrl+clic ajoute ou retire ; Maj+clic ajoute ; un cadre tiré sur le plan sélectionne ce qu'il contient ; Ctrl+A tout ; Échap rien.
- Déplacer sur le plan : glisser un projecteur sélectionné (toute la sélection suit). Molette : zoom. Bouton du milieu ou droit : faire glisser la vue. Origine : recentrer.
- L'inspecteur montre tous les attributs de la sélection par famille (intensité, couleur, position, faisceau, focus…). Un curseur agit sur tous les projecteurs sélectionnés qui ont cet attribut. Le nom passe en orange quand une valeur est réglée ; ↺ la rend à sa valeur de repos ; « Tout relâcher » pour toute la sélection.
- Annuler : Ctrl+Z ; refaire : Ctrl+Maj+Z ou Ctrl+Y. Un glissé de curseur ou de projecteur s'annule en une fois.

## Envoyer vers le node

1. Onglet **Sorties** : choisir la **carte réseau** reliée au node (ou laisser le choix au système).
2. Les nodes Art-Net trouvés s'affichent tout seuls (recherche toutes les 3 s).
3. Cliquer un univers, puis dans l'inspecteur ajouter une destination : le node trouvé (un clic), Art-Net en diffusion, une IP tapée à la main, ou sACN. Le bouton « Envoyer les univers sans destination en Art-Net diffusion » fait tout d'un coup pour un premier essai (univers 1 → univers Art-Net 0).
4. Barre du haut : **DMX arrêté** → **DMX envoyé**. La barre d'état donne les images par seconde, les erreurs d'envoi et les images en retard.

Arrêter la sortie (ou quitter) coupe d'abord la lumière en gardant les lyres en place, pour que le node ne reste pas bloqué sur le dernier état.

## Noir d'urgence

**NOIR** (ou Ctrl+B) coupe toutes les intensités immédiatement, lyres en place ; un deuxième appui rallume.

## Enregistrer

- Ctrl+S enregistre, Ctrl+Maj+S « enregistrer sous », Ctrl+O ouvre, Ctrl+N nouveau show. Un fichier `.softlight` déposé sur la fenêtre s'ouvre.
- Toutes les minutes, s'il y a des changements, une **copie de secours** est écrite à côté du show (`concert.softlight.secours`). Si softlight se ferme sans enregistrer, il la propose au lancement suivant. Elle disparaît dès que le show est enregistré.
- Fermer, ouvrir un autre show ou en commencer un nouveau avec des changements non enregistrés pose la question avant.

## Revoir l'écran sans personne devant

`SOFTLIGHT_APERCU=apercu.png` (et `SOFTLIGHT_APERCU_VUE=sorties` pour l'onglet Sorties) : softlight monte un petit kit de test dans un show sans titre, enregistre une image de la fenêtre et se ferme, sans rien enregistrer d'autre.
