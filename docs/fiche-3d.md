# Voir son show en 3D avec BlenderDMX

Pour un repère rapide, sans rien installer : « Vue 3D », dans le menu ☰ de softlight. Cette fiche sert à préparer un show chez soi, avec un rendu plus fidèle.

BlenderDMX est un module gratuit de Blender. Il montre les projecteurs en 3D et les éclaire avec ce que softlight envoie. **Pas encore essayé** : cette fiche vient de la lecture de son code, dis-nous ce qui ne va pas.

## Une fois : installer

1. Blender, depuis blender.org.
2. BlenderDMX, depuis blenderdmx.eu.

## Dans softlight

1. Sélectionne des projecteurs sur le plan. Dans l'inspecteur, ouvre « En 3D » : règle la hauteur, puis « Accroché » ou « Posé ».
2. Vue Patch : « Exporter en 3D ». Choisis où mettre le fichier.
3. Le message du bas dit quels projecteurs ont une forme simple. Pour la vraie, importe le fichier GDTF du fabricant (gdtf-share.com) dans la bibliothèque, puis exporte à nouveau.

## Dans BlenderDMX

1. Importe le fichier MVR.
2. Allume la réception **sACN**.

## Envoyer la lumière

Dans softlight, vue Interfaces, ajoute pour chaque univers une destination sACN avec le même numéro, puis allume « DMX ».

- **Pourquoi sACN** : les numéros sont les mêmes des deux côtés.
- **En Art-Net**, il y a un décalage : softlight envoie d'habitude son univers 1 sur l'Art-Net 0, et BlenderDMX le cherche sur l'Art-Net 1.

Attention : si les vrais projecteurs sont branchés, ils s'allument aussi.

## Si ça ne va pas

| Ce que tu vois | À faire |
|---|---|
| Une lyre regarde du mauvais côté | « En 3D », « Tournée de » : essaie 180° |
| Un PAR éclaire le sol | « En 3D », « Inclinaison » : 90° l'envoie à l'horizontale |
| Rien ne s'allume | Vérifie la destination sACN, « DMX » allumé, et la réception dans BlenderDMX |
| Le plan a changé | Exporte et importe à nouveau : BlenderDMX retrouve chaque projecteur par son numéro |
