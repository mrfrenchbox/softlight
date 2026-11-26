# Outil de test DMX (`sl-test`)

Un petit programme pour vérifier du vrai matériel avant que l'interface de softlight existe. Il passe par le **vrai moteur de sortie** de softlight : même cadence (44 images par seconde), mêmes paquets Art-Net et sACN, même compteur d'erreurs.

Toutes les commandes se lancent depuis le dossier du projet.

## 1. Trouver les nodes Art-Net

```bash
cargo run --release -p sl-test -- decouvrir
```

Affiche chaque node qui répond : son adresse IP, son nom, ses univers de sortie et son état. `--interface <ip de ta carte>` cherche sur une carte précise. Si rien ne répond :
- vérifie que l'ordinateur est sur le même réseau que le node (souvent une adresse en 2.x.x.x ou 10.x.x.x, ou celle de ta box) ;
- ferme les autres logiciels lumière (ils prennent le port 6454) ;
- autorise le programme dans le pare-feu Windows si une fenêtre le demande.

## 2. Allumer un canal

```bash
cargo run --release -p sl-test -- canal --vers 2.0.0.10 --canal 1 --valeur 255
```

- `--vers` : l'adresse IP du node, ou `diffusion` pour tout le réseau. Avec `--interface`, la diffusion part vers l'adresse de diffusion de cette carte (par exemple 2.255.255.255) : sur Mac c'est le seul moyen d'être sûr qu'elle ne part pas par le Wi-Fi.
- `--univers` : le numéro d'univers Art-Net (Port-Address, 0 par défaut).
- `--secondes` : durée (10 par défaut). **Ctrl+C** arrête avant. À la fin, même sur une erreur ou un Ctrl+C, tout revient à zéro.
- `--interface` : l'adresse IP de la carte réseau reliée au node. À donner si l'ordinateur a aussi le Wi-Fi, un VPN ou des cartes virtuelles : sinon Windows peut envoyer par la mauvaise carte. Elle s'affiche avec `ipconfig` (ligne « Adresse IPv4 » de la carte Ethernet).
- Les canaux hors de 1 à 512 sont refusés avant tout envoi.

## 3. Faire tourner un chenillard

```bash
cargo run --release -p sl-test -- chenillard --vers 2.0.0.10 --debut 1 --nombre 8
```

Allume les canaux 1 à 8 l'un après l'autre, quatre fois par seconde, pendant 30 secondes. Une saccade visible ou un compteur « en retard » ou « sautées » non nul à la fin signale un problème de réseau ou de machine.

## Vérifier le fichier GDTF de ton projecteur

Télécharge le fichier de ton projecteur sur gdtf-share.com (compte gratuit), puis :

```bash
cargo run --release -p sl-test -- lire-gdtf "Chemin\vers\Fabricant@Projecteur.gdtf"
```

Affiche chaque mode avec ses canaux dans l'ordre (numéro, attribut, 8 ou 16 bits, valeur de repos) et les avertissements éventuels. Compare avec le manuel du projecteur : c'est ce que softlight enverra.

## En sACN

Ajouter `--sacn` (et `--univers` à partir de 1) :

```bash
cargo run --release -p sl-test -- canal --sacn --univers 1 --canal 1 --valeur 255
```

Les paquets partent en multicast sur le groupe de l'univers (239.255.0.1 pour l'univers 1) : le node doit être réglé en sACN sur le même univers.

## Un boîtier DMX USB

Lister les boîtiers branchés, numérotés, avec ce qu'il faut faire pour chacun (pilote, réglage) :

```bash
cargo run --release -p sl-test -- usb
```

Puis un chenillard sur la première sortie du boîtier n° 1 (canaux 1 à 8) :

```bash
cargo run --release -p sl-test -- usb-chenillard --boitier 1 --debut 1 --nombre 8
```

L'outil passe par les mêmes pilotes et le même fil d'envoi que softlight, et dit en direct où il en est : ouverture, envoi, ou en attente avec la raison. Si la liste dit « ne dit pas ce qu'il est » (adaptateur FTDI générique), essaie `--protocole open-dmx`, puis `--protocole pro` (Eurolite USB-DMX512 PRO MK2). `--protocole` accepte aussi `udmx`, `velleman`, `nodle`, `dmxcreator`, `showjockey`, `dmx4all` et `sunlite` (le message d'erreur les redonne). À la fin, la lumière est coupée avant de lâcher le boîtier, et l'outil attend que le boîtier ait vraiment reçu la lumière coupée (même s'il a raté une écriture juste avant).

Note pour moi : le modèle exact, ce qu'affiche `sl-test usb` et ce qui s'allume.

## Décrire un appareil USB sans rien lui envoyer (sonde)

```bash
cargo run --release -p sl-test -- usb-sonde --boitier 1 --fichier sonde.txt
cargo run --release -p sl-test -- usb-sonde --vid 0962 --pid 1000 --fichier sonde.txt
```

L'appareil se choisit par son numéro dans `sl-test usb`, ou par ses numéros USB en hexadécimal (`--vid`, `--pid`), même si softlight ne le reconnaît pas. La sonde affiche :

- ce que le système en dit : nom, numéro de série (souvent aucun), position (bus et prise), vitesse, pilote Windows ;
- ce que l'appareil dit de lui-même : version USB, numéros, version de l'appareil (bcdDevice), configurations, interfaces, et chaque point d'accès (adresse, sens, type, taille des paquets, intervalle) ;
- ses chaînes de texte (fabricant, produit…) ;
- si softlight peut l'ouvrir, et sinon pourquoi (sur Windows : le pilote WinUSB à installer avec Zadig).

Elle **n'envoie aucun octet DMX et n'écrit rien dans l'appareil** : on peut la lancer lumières branchées. Ferme softlight et le logiciel Sunlite avant (un seul logiciel à la fois peut ouvrir le boîtier). `--fichier` écrit le même texte dans un fichier, à garder ou à envoyer.

`--ezusb` ajoute une question : la puce est-elle un Cypress EZ-USB ? Une seule demande de lecture d'un octet (requête 0xA0) à deux adresses, 0x7F92 (AN21xx et FX) puis 0xE600 (FX2) ; jamais d'écriture. Un appareil qui n'est pas un EZ-USB refuse simplement la demande.

## Le boîtier Sunlite SIUDI-DMX OUT

Ancien boîtier Sunlite / Digital Art System, sortie seulement, numéros USB 0962:1000, sans numéro de série. Son protocole n'est pas publié : softlight lui envoie les paquets de l'USBDMX2 (0962:2001), le modèle de la même famille que le logiciel libre OLA sait piloter. C'est un essai : `sl-test usb` le montre comme « Sunlite SIUDI-DMX OUT (essai) ».

**Essayé le 26 novembre 2026 : ça marche.** Le boîtier de l'utilisateur a piloté un Varytec Hero Spot 90 (adresse 1, 16 canaux) et deux tubes Eurolite LED DMX Pixel Tube 16 RGB (adresses 17 et 65), avec les paquets de l'USBDMX2, sans micrologiciel à charger. Il accepte environ 38 univers par seconde (26 ms par envoi). Les étapes ci-dessous restent utiles pour un autre boîtier de la même famille.

### 1. Installer WinUSB avec Zadig (Windows, une fois)

1. Télécharge Zadig sur zadig.akeo.ie et lance-le.
2. Menu **Options > List All Devices**.
3. Dans la liste, choisis **« SIUDI-DMX OUT »**, et vérifie la ligne **USB ID : 0962 1000**. Rien d'autre : un mauvais choix enlève le pilote d'un clavier, d'une souris ou d'une carte son.
4. À droite de la flèche verte, choisis **WinUSB**, puis **Install Driver** (ou Replace Driver).
5. Débranche le boîtier et rebranche-le. `sl-test usb` doit le dire « prêt ».

Pour revenir en arrière (rendre le boîtier au logiciel Sunlite) : Gestionnaire de périphériques > le boîtier (sous « Périphériques Universal Serial Bus » ou « Périphériques USB ») > clic droit > **Désinstaller l'appareil**, coche **« Tenter de supprimer le pilote de ce périphérique »** (« supprimer le pilote »), valide, puis débranche et rebranche. Windows reprend alors le pilote du logiciel Sunlite s'il est installé ; sinon le boîtier revient « en erreur » (code 28), comme avant.

### 2. Dans l'ordre

1. `sl-test usb` : noter le numéro du boîtier et ce qui est écrit dessous.
2. `sl-test usb-sonde --boitier 1 --fichier sonde-siudi.txt` (sans danger, rien n'est envoyé). Attendu : point d'accès 0x01 OUT bulk de 32 octets, interface 0 ouverte.
3. `sl-test usb-sonde --boitier 1 --ezusb --fichier sonde-siudi-ezusb.txt` : la question EZ-USB.
4. Pour le premier envoi, ne brancher qu'un projecteur simple (gradateur ou PAR à l'adresse 1), **pas de lyre, de laser ni de machine à fumée** : un protocole deviné peut envoyer des valeurs inattendues. Puis `sl-test usb-chenillard --boitier 1 --debut 1 --nombre 8`. Ctrl+C arrête et coupe la lumière.

### 3. Ce que disent les résultats

| Ce qu'on voit | Ce que ça veut dire |
|---|---|
| Le chenillard allume les canaux 1 à 8 l'un après l'autre | Le protocole deviné est le bon : à noter, le boîtier passe de « essai » à « essayé ». |
| « envoi en cours » mais rien ne s'allume, ou d'autres canaux s'allument, ou ça clignote | Le boîtier prend les paquets mais les range autrement : noter quels canaux s'allument, ça aide à retrouver la bonne disposition. |
| « en attente : ne répond plus à temps » | Le boîtier n'accepte pas les paquets : il attend sans doute autre chose d'abord. Prochaine étape : une capture USB du logiciel Sunlite (Wireshark avec USBPcap) sur un ordinateur où il marche. |
| « en attente : ne répond plus : … » (refus) | Le boîtier refuse ces paquets : mauvaise forme. Même prochaine étape. |
| « accès refusé : installe une fois le pilote WinUSB… » | WinUSB n'est pas installé pour ce boîtier, ou un autre logiciel le tient (le logiciel Sunlite) : refaire l'étape 1, fermer les autres logiciels. |
| Sonde, question EZ-USB : réponse à 0x7F92 ou 0xE600 | La puce est un Cypress EZ-USB, avec son micrologiciel en mémoire (il se présente sous son propre nom) : comme l'USBDMX2, ce qui rend l'essai plus crédible. |
| Sonde, question EZ-USB : refusé aux deux adresses | Pas un EZ-USB, ou un EZ-USB dont le micrologiciel refuse cette question : on ne peut pas conclure, sans conséquence pour l'essai. |

L'USBDMX2 lui-même (0962:2001) se pilote de la même façon. Un USBDMX2 qui se présente en 0962:2000 attend son micrologiciel, que seul son logiciel d'origine sait lui envoyer : softlight le liste avec cette explication, sans le piloter.

## Ce qu'affiche la fin

`Terminé : 1320 images, 1320 paquets, 0 erreurs d'envoi, 0 images en retard, 0 sautées.`

- **erreurs d'envoi** : le réseau a refusé des paquets (câble, carte réseau, adresse) ;
- **en retard** / **sautées** : la machine n'a pas tenu la cadence (rare : le moteur tourne en priorité haute).
