# Ce qui reste à essayer sur le vrai matériel

Tenue à jour à chaque lot. Le code et ses tests n'attendent pas ces essais ; eux seuls disent si ça marche en vrai. Noter la date et ce qui a été vu dans la dernière colonne.

| Matériel | Essai | Vu |
|---|---|---|
| Boîtier Sunlite, sous Linux | débranché puis rebranché trois fois pendant que la lumière tourne : elle revient seule | |
| PAR LED | les couleurs, l'intensité, le strobe ; le noir l'éteint, UV compris s'il en a | |
| Lyre | pan et tilt dans le bon sens, gobos et couleurs bien nommés ; le noir éteint sans la faire bouger | |
| N'importe quel projecteur, avec sa notice | éditeur de projecteurs : faire sa fiche, puis « Essayer les canaux » : chaque curseur fait ce que dit la fiche ; le noir l'éteint ; « Mettre dans le show » et le jouer | |
| Lyre dont les octets fins sont à part (pan, tilt, pan fin, tilt fin) | un mouvement lent est doux, sans à-coups | |
| PAR qui fait gradateur et strobe sur le même canal | à 100 %, il éclaire sans clignoter | |
| Tubes LED | le premier pixel est du bon côté, l'image suit leur place | |
| Laser, en DMX ou Art-Net | type « Laser ShowNET » : comparer chaque canal à la notice, **faisceau vers un mur** ; interrupteur laser, puis le noir | |
| Laser, comme sortie de projection (boîtier Helios, Ether Dream, LaserCube ou IDN) | **d'abord sans laser au bout, ou la clé sur arrêt** : « Chercher » trouve le boîtier. Puis faisceau vers un mur, à 20 % : un cercle est rond et stable ; le noir, puis le câble débranché, l'éteignent net et il ne se rallume pas seul ; rien ne passe dans une zone interdite ; un texte court se lit | |
| Téléphone | la page de la télécommande par le QR code ; l'appli Android | |
| Contrôleur MIDI | un bouton lance une scène, un curseur règle une intensité, les voyants suivent ; débranché puis rebranché sur une autre prise USB, il marche encore | |
| MadMapper, avec un collègue | `docs/fiche-madmapper.md`, son tableau « Vérifier » | |
| NDI, installé sur deux ordinateurs | « Envoyer aussi en NDI » : l'image arrive dans MadMapper ou OBS, à la bonne taille, sans saccade ; Ctrl+B : noir tout de suite ; l'autre sens par « Ajouter une caméra » ; source coupée puis relancée : elle revient | 31 décembre 2026, un seul ordinateur, essai automatique (NDI 6.4) : 60 images par seconde en Full HD, noir reçu en 2 ms, bleu vif un peu baissé par NDI. Reste : avec un autre logiciel, et deux ordinateurs |
| Spout, sur un PC Windows avec une vraie carte graphique | cocher « Spout » sur une sortie : elle arrive dans Resolume, MadMapper ou OBS, à l'endroit ; Ctrl+B : noir tout de suite ; l'autre sens par « Ajouter une caméra » | 31 décembre 2026, Windows 11 virtuel sans carte graphique : 60 images par seconde en Full HD, noir en 10 ms, bon avec les programmes d'exemple de Spout |
| Syphon, sur un Mac | la même chose avec « Syphon » ; **vérifier d'abord que l'image n'est pas à l'envers** | 31 décembre 2026, Mac virtuel, softlight vers softlight : image juste, vitesse à mesurer sur un vrai Mac ; pas encore avec un autre logiciel |
| Vue 3D, devant de vraies lyres | la lyre de la vue regarde du même côté que la vraie, en pan et en tilt | |
| BlenderDMX, sur un ordinateur avec Blender | `docs/fiche-3d.md` : chaque projecteur est à sa place et à sa hauteur ; couleurs, pan et tilt suivent softlight dans le bon sens ; le noir éteint tout | |
| PC Windows et Mac | la bêta s'installe, se lance, ouvre le show démo | |
| Vidéoprojecteur | une sortie en plein écran, le trapèze, deux heures sans arrêt | |
