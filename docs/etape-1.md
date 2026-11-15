# Étape 1 — Allumer et piloter de vrais projecteurs

Démarrée le 14 novembre 2026. Objectif du cahier des charges (section 5) : à la fin de l'étape, softlight allume et règle de vrais projecteurs, en Art-Net, sACN ou par un boîtier USB, depuis un patch et un inspecteur, avec master, noir d'urgence et annulation. La maquette (`spikes/ui-design`) reste la référence d'ergonomie ; le vrai logiciel est écrit à part, proprement, avec ses tests.

## Ce que l'étape contient

| Partie | Contenu | Où dans le code |
|---|---|---|
| Protocoles | Art-Net 4 (déjà fait), sACN E1.31, découverte des nodes Art-Net (ArtPoll) | `crates/sl-dmx` |
| Moteur de sortie | Un fil d'exécution à cadence fixe (44 images/s par défaut), en priorité haute, qui envoie les univers sans jamais attendre l'interface ni allouer de mémoire | `crates/sl-engine` |
| Modèle du show | Types de projecteurs (modes, canaux, 8/16 bits, valeurs par défaut), patch (univers, adresse, position), contrôles de cohérence (adresses qui se chevauchent, hors univers), commandes et annulation | `crates/sl-show` |
| Bibliothèque de projecteurs | Lecteur GDTF tolérant (fichiers 1.0 à 1.2 des fabricants), éditeur simple pour les projecteurs sans fichier | `crates/sl-gdtf` |
| Fichier de show | SQLite avec schéma versionné, sauvegarde automatique | `crates/sl-store` |
| Boîtiers USB | ENTTEC DMX USB Pro, puis Open DMX | `crates/sl-dmx` (un module par famille) |
| Interface | Le logiciel lui-même : patch, plan, inspecteur, sorties, moniteur DMX, master et noir, reprenant l'ergonomie validée sur la maquette | `apps/softlight` |
| Outil de test | Petit programme en ligne de commande pour la soirée de test : trouver les nodes, allumer un canal, faire un chenillard, sans attendre l'interface | `apps/sl-test` |

## Avancement

| Partie | État |
|---|---|
| sACN, découverte Art-Net | Fait, testé sans matériel (`sl-dmx`, 31 tests) |
| Moteur de sortie | Fait (`sl-engine`) : 44 images/s mesurées, aucune trame en retard, noir d'urgence qui garde les positions des lyres |
| Outil de test | Fait (`apps/sl-test`) : voir [outil-de-test.md](outil-de-test.md) |
| Modèle du show | Premier jet fait (`sl-show`, 18 tests) : types de projecteurs (8/16 bits, valeurs de repos), projecteurs intégrés (gradateur, RGB, RGBW, lyre basique), patch contrôlé (hors univers, chevauchement, première adresse libre), calcul des trames DMX avec master sur les intensités, commandes toutes annulables (un glissé de curseur = une seule étape) |
| Lecteur GDTF | Fait (`sl-gdtf`, 16 tests) : lit les 13 vrais fichiers de fabricants rassemblés pendant les essais, GDTF 1.0 compris (que la bibliothèque existante refusait) ; canaux 8/16 bits, valeurs de repos, avertissements au lieu de refus. Pas encore : pixels d'une barre séparés, canaux sur une deuxième adresse (DMXBreak), roues de gobos et couleurs détaillées |
| Fichier de show | Fait (`sl-store`, 8 tests) : un fichier SQLite marqué softlight avec numéro de format ; enregistré dans un fichier à côté puis échangé, donc jamais à moitié écrit (même si un antivirus tient l'ancien ouvert un instant) ; un show d'une version plus récente, d'un autre programme ou modifié à la main de façon incohérente est refusé avec la raison. Pas encore : sauvegarde automatique (viendra avec l'interface) |
| Interface | Premier jet fait (`apps/softlight`) : voir [softlight.md](softlight.md). Cadre de la maquette, avec seulement ce qui marche : liste des projecteurs, ajout (types intégrés ou fichier GDTF) adressé à la suite, plan (sélection, cadre, déplacement, zoom), inspecteur par famille d'attributs sur toute la sélection, onglet Sorties (carte réseau, destinations par univers, nodes trouvés en continu), moniteur DMX, master, noir d'urgence en bascule, annuler/refaire, Ctrl+S et copie de secours chaque minute, dernier show rouvert avec la sortie arrêtée. Pas encore essayé avec le node |
| Boîtiers USB | Après la soirée de test (le premier test se fait avec un node Art-Net) |

## La maquette devient le logiciel (décidé le 15 novembre 2026)

La soirée avec de vrais projecteurs attend. Cette semaine, le logiciel est testé sur des écrans et vidéoprojecteurs, un node Art-Net/sACN, un boîtier DMX USB et un Mac Apple Silicon. La maquette devient donc le vrai logiciel (`apps/softlight`), branchée sur les briques réelles. La maquette d'origine (`spikes/ui-design`) reste telle quelle comme référence.

| Étape | Contenu | État |
|---|---|---|
| 1. Fusion | L'interface complète de la maquette dans `apps/softlight` ; démarrage sur un show vide (le dernier show quand l'enregistrement sera branché), « Ouvrir le show de démo » au menu ☰ | Fait |
| 2. Sorties vidéo + surfaces | Écrans et vidéoprojecteurs détectés (nom, résolution, fréquence), relistés toutes les 3 s : une sortie suit son écran par son nom quand on branche ou débranche. Tout le canevas est enregistré (surfaces, découpes, déformations, médias, sorties, scènes, cues, timelines, groupes, tempo, MIDI) : Ctrl+S, copie de secours chaque minute, dernier show rouvert au lancement, écran retrouvé par son nom à la réouverture (aperçu et avertissement s'il manque). Enregistrer une scène passe à Ctrl+Alt+S | Fait || 3. Interfaces | Vue « Interfaces » (barre du haut) : écrans (résolution, fréquence, sortie qui les utilise ou qui les attend), cartes réseau (VPN signalés, adresse automatique 169.254 signalée), nodes Art-Net trouvés en continu (univers, état, vu il y a…), boîtiers DMX USB reconnus par modèle (ENTTEC Pro/Mk2/Open DMX/DMXIS, DMXking ultraDMX, Eurolite, uDMX, Sunlite/Daslight) ou adaptateurs FTDI « à confirmer ». Barre d'état : nombre de nodes et de boîtiers. Les récepteurs sACN ne s'annoncent pas (normal) | Fait |
| 4. Patch réel | « Ajouter des projecteurs » dans les onglets Lyres, Wash, Barres LED et dans la vue Patch (type intégré ou fichier GDTF, mode, nombre, numéros, adresses à la suite) : le projecteur est dans le patch et sur le canevas. Ce que le canevas lui donne (intensité, couleur RGB/RGBW, pan/tilt, roue, gobos, prisme, iris, frost, zoom, net) part en DMX, master et noir compris. Bouton DMX dans la barre du haut (arrêté au lancement), destinations par univers dans la vue Interfaces, moniteur DMX réel en bas. Patch enregistré avec le show, annulable dans la vue Patch. Pas encore : strobe (le sens du canal dépend du projecteur), pixels des barres LED (une couleur par barre), attributs propres à chaque GDTF dans l'inspecteur | Fait |
| 5. Boîtier USB | Selon le modèle que tu auras (ENTTEC, DMXking, Eurolite…) | À faire |
| 6. Tout enregistré | Groupes, scènes, cues, timelines, effets dans le fichier de show | En partie : tout le canevas l'est déjà (étape 2) ; reste le patch réel avec l'étape 4 |
| 7. Mac | Vérifier la compilation et le lancement sur Apple Silicon | À faire |

## Ordre de travail

1. sACN et découverte Art-Net, testés sans matériel (paquets construits et relus).
2. Moteur de sortie et outil de test : dès ce point, on peut allumer une vraie lyre.
3. Modèle du show : types de projecteurs, patch, commandes, annulation.
4. Lecteur GDTF et bibliothèque.
5. Fichier de show et sauvegarde automatique.
6. Interface : patch, plan, inspecteur, sorties, moniteur DMX.
7. Soirée de test, avec un node Art-Net.
8. Boîtiers USB ENTTEC.

## Règles appliquées

Celles de la section 8 du cahier des charges : pas de `unsafe`, aucune erreur ignorée, toute donnée extérieure validée, le fil DMX n'alloue pas et ne se bloque jamais, petits fichiers, tests écrits avant le code pour le moteur, les protocoles et les fichiers, relecture de chaque changement.

## Soirée de test (fin de l'étape)

À préparer de ton côté :

- un node Art-Net ou sACN, ou un boîtier USB ENTTEC, avec son adresse IP et ses univers ;
- au moins un projecteur (une lyre et une barre LED, idéalement), avec son mode DMX et son adresse ;
- le câble réseau ou USB, et ton ordinateur sur le même réseau que le node.

À vérifier ensemble :

1. softlight trouve le node sur le réseau.
2. Un canal s'allume, puis un chenillard tourne sans saccade.
3. Le projecteur patché répond à l'inspecteur : intensité, couleur, pan/tilt, gobo, zoom.
4. Master et noir d'urgence coupent bien tout, instantanément.
5. Annuler / refaire, puis fermer et rouvrir le show : tout est retrouvé.
6. 10 minutes de sortie continue sans trame perdue (moniteur DMX).
