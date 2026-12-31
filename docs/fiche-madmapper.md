# Relier softlight et MadMapper

Une page, à donner au collègue qui a MadMapper. Écrite le 31 décembre 2026 d'après la documentation de MadMapper 6, vérifiée avec un faux MadMapper. **Jamais essayée avec le vrai** : dis-nous ce qui ne va pas.

## Avant

- Les deux ordinateurs sur le même réseau, un câble de préférence. Pas le Wi-Fi du public : la liaison n'est pas protégée.
- Note leurs adresses, du genre `192.168.1.20`. Un seul ordinateur pour les deux : `127.0.0.1`.

## Dans MadMapper

1. **Préférences, onglet OSC / MIDI** : note le port d'entrée (8010 ou 8000 selon les versions) et le port de renvoi (« feedback », souvent 8011). Le renvoi doit aller vers l'adresse de l'ordinateur de softlight.
2. **Tools > Control List, onglet OSC** : ajoute un contrôle par ligne du tableau, et relie-le au réglage voulu.
3. Coche **Handle Feedback** sur chacun, si softlight doit suivre MadMapper.

| Adresse | Valeur | À relier à |
|---|---|---|
| `/softlight/tempo` | un nombre, de 20 à 300 | le BPM du master |
| `/softlight/scene` | 1, 2, 3… | le choix de la scène ou de la colonne |
| `/softlight/color` | trois nombres, de 0 à 1 | la couleur d'un matériau, ou celle du master |
| `/softlight/downbeat` | rien | le « Resync » du BPM |

Règle les plages d'entrée et de sortie pareil des deux côtés : un tempo de 20 à 300, pas de 0 à 1.

Plus rapide que de taper les adresses : le bouton **Learn**, pendant que softlight envoie (lance une scène, tape le tempo).

## Dans softlight

Menu ☰, **Lien OSC : MadMapper, autres PC…**

1. **Écoute sur le port** : le port de renvoi de MadMapper.
2. **Envoie à** : l'adresse de l'ordinateur de MadMapper, et son port d'entrée.
3. **Qui mène** : commence par « softlight ». Puis « l'autre ». « Les deux » seulement quand chaque sens marche.
4. Coche **Lien OSC allumé**.

## Vérifier

| Fais ça | Tu dois voir |
|---|---|
| lance une scène dans softlight | « envoyé(s) » augmente ; MadMapper change |
| tape le tempo dans softlight | le BPM de MadMapper suit |
| « Qui mène : l'autre », puis change de scène dans MadMapper | softlight lance la scène du même numéro ; « Dernier suivi » le dit |
| « les deux », puis lance une scène d'un côté | elle ne part qu'une fois de chaque côté |

## L'image aussi, avec NDI

NDI installé sur les deux ordinateurs (ndi.video) :

- **softlight vers MadMapper** : inspecteur d'une sortie, « Envoyer aussi en NDI », puis « Vidéo ». Dans MadMapper, la source est « ordinateur (softlight - nom de la sortie) ».
- Garde softlight visible à l'écran : réduit, son image se fige. Le noir d'urgence passe quand même, et l'image revient quand tu rouvres la fenêtre.
- **MadMapper vers softlight** : une sortie NDI dans MadMapper, puis dans softlight « Ajouter une caméra », « Sur le réseau (NDI) ».

## Si rien n'arrive

- **« reçu(s) » reste à 0** : le pare-feu, le plus souvent. CachyOS : `sudo ufw allow 8011/udp`. Windows : « Autoriser » pour les réseaux privés.
- **« envoyé(s) » augmente mais MadMapper ne bouge pas** : mauvaise adresse, ou mauvais port d'entrée.
- **« sans rien pour softlight » augmente** : MadMapper envoie autre chose que les adresses du tableau. C'est sans danger.
- **« laissé(s) de côté »** : softlight mène, ou le tempo suit déjà le son.
