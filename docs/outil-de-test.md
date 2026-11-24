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

L'outil passe par les mêmes pilotes et le même fil d'envoi que softlight, et dit en direct où il en est : ouverture, envoi, ou en attente avec la raison. Si la liste dit « ne dit pas ce qu'il est » (adaptateur FTDI générique), essaie `--protocole open-dmx`, puis `--protocole pro` (Eurolite USB-DMX512 PRO MK2). À la fin, la lumière est coupée avant de lâcher le boîtier, et l'outil attend que le boîtier ait vraiment reçu la lumière coupée (même s'il a raté une écriture juste avant).

Note pour moi : le modèle exact, ce qu'affiche `sl-test usb` et ce qui s'allume.

## Ce qu'affiche la fin

`Terminé : 1320 images, 1320 paquets, 0 erreurs d'envoi, 0 images en retard, 0 sautées.`

- **erreurs d'envoi** : le réseau a refusé des paquets (câble, carte réseau, adresse) ;
- **en retard** / **sautées** : la machine n'a pas tenu la cadence (rare : le moteur tourne en priorité haute).
