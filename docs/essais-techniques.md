# Essais techniques — résultats

Section 9 du cahier des charges. Premiers essais faits le 14 novembre 2026, sur Windows uniquement.

Machine : AMD Ryzen 7 9800X3D (8 cœurs, 16 fils), NVIDIA GeForce RTX 3070, 32 Go, Windows 11, écran 2560x1440 à 359 Hz. Rust 1.100.0.

## Synthèse

| Essai | Windows | Mac | Reste à faire |
|---|---|---|---|
| 1. Sortie DMX régulière | Réussi (priorité haute) | À faire | Test sur un vrai node Art-Net |
| 2. Interface egui | Mesures réussies | À faire | Ton avis : ergonomie, panneaux, tactile |
| 3. Vidéo et pixels LED sur GPU | Réussi | À faire | Fenêtre de sortie sur un vrai second écran ou vidéoprojecteur |
| 4. Import GDTF | **Échec sur les fichiers de fabricants** | À faire | Écrire notre propre lecteur GDTF |
| 5. MIDI avec retour | Bibliothèque fonctionnelle | À faire | Un contrôleur MIDI branché |

La base technique (Rust, wgpu, egui) tient sur Windows. Aucun essai n'a montré de raison d'en changer. Seule la bibliothèque GDTF existante est écartée (essai 4).

## Essai 1 — Sortie DMX régulière

Programme : `spikes/dmx-timing`. Il envoie des trames Art-Net complètes (512 canaux) à 44 Hz, les reçoit en boucle locale, et mesure le retard de chaque trame par rapport à l'heure prévue. Cible : une trame toutes les 22 727 µs. Après un retard, l'émetteur saute les trames manquées au lieu de les envoyer en rafale, comme le fera le vrai logiciel.

Mesures sur 20 s (880 trames), après correction de la méthode suite à la relecture du code :

| Situation | Univers | Retard moyen | 99 % des trames sous | Pire retard | Trames en retard | Paquets perdus |
|---|---|---|---|---|---|---|
| Machine au repos | 64 | 0,28 ms | 0,53 ms | 0,58 ms | 0 | 0 |
| 16 fils saturant tout le processeur | 64 | 8,8 ms | 27,4 ms | 30,4 ms | 277 (31 %) | 0 |
| **Saturation, fil de sortie en priorité haute** | 64 | 0,27 ms | 0,51 ms | 0,54 ms | 0 | 0 |
| **Saturation, priorité haute** | 256 | 0,27 ms | 0,52 ms | 0,57 ms | 0 | 0 |

Conclusions :

- Au repos, la sortie est très régulière (retard de moins d'une milliseconde).
- Quand le processeur est saturé, un tiers des trames part en retard, jusqu'à 30 ms. L'attente active n'y change rien (essayée lors de la première série).
- **Décision : le fil de sortie DMX tourne en priorité haute.** Avec ce réglage, même saturée, la machine tient la cadence sur 256 univers sans une seule trame en retard.
- Envoyer 256 univers prend environ 1,6 ms par trame, soit 7 % de la période : il reste beaucoup de marge.
- Limite : ce sont des mesures en boucle locale. Le comportement d'une vraie carte réseau et d'un switch reste à vérifier avec un node.

## Essai 2 — Interface egui

Programme : `spikes/ui-gpu`. Fenêtre de régie avec panneaux ancrables (liste de 200 éléments, canevas, inspecteur, grille de 6 pistes × 8 scènes, mesures) et une fenêtre de sortie séparée.

Mesures (15 s, avec vidéo 1080p) :

- 60 images/s stables quand la synchronisation verticale bride à 60 Hz ; jusqu'à 360 images/s sans bride. Pire image : 17,2 ms.
- Temps processeur pour préparer le rendu GPU d'une image : 0,1 à 0,7 ms.

Ce qui reste à juger par toi : la sensation des panneaux (déplacer, ancrer, redimensionner), la lisibilité, et le tactile si tu as un écran tactile.

Limite connue d'egui_dock : un panneau peut flotter dans la fenêtre principale, mais pas devenir une fenêtre séparée sur un autre écran. La fenêtre de sortie, elle, est bien une fenêtre séparée.

## Essai 3 — Vidéo et pixels LED sur GPU

Même programme. Chaîne testée : contenu généré par shader + vidéo 1080p → canevas 1920x1080 sur la carte graphique → échantillonnage de 2 040 pixels LED (12 barres de 170 pixels, 12 univers) → Art-Net.

- Vidéo 1080p 30 i/s : 448 images décodées et 448 envoyées au GPU en 15 s, sans perte.
- Les pixels LED sont relus avec **une image de retard** (environ 17 ms à 60 Hz), sans jamais bloquer l'interface.
- 1 724 pixels sur 2 040 allumés sur le motif de test : l'échantillonnage lit bien le contenu.
- Découverte : envoyé depuis le fil de l'interface, le DMX ne part qu'à 30 Hz (une image sur deux). **Confirmation que le DMX doit avoir son propre fil**, comme prévu par l'architecture.

Le décodage vidéo passe ici par le programme `ffmpeg`, juste pour tester la chaîne. **Le choix du décodeur définitif reste ouvert** (HAP en natif, H.264 par les API du système ou par les bibliothèques FFmpeg).

À vérifier avec toi : la fenêtre de sortie sur un second écran ou un vidéoprojecteur, en plein écran (touche F).

## Essai 4 — Import GDTF

Programme : `spikes/gdtf-import`, avec la bibliothèque `gdtf` (licence MIT, proche de la norme).

Fichiers testés (publics, téléchargés depuis des projets libres sur GitHub, non enregistrés dans Git) :

- 8 fichiers simples : un PAR RGBW générique et 7 profils du projet BlenderDMX (PAR, wash, beam avec 2 roues, tube pixel, etc.).
- 5 vraies lyres de fabricants, extraites d'une scène de démonstration Capture : Clay Paky Alpha Spot QWO 800 et A.leda Wash K20, Robe Robin MMX Spot et MMX WashBeam, ADB ALC4.

Résultats :

- Les 8 fichiers simples sont lus en moins d'une milliseconde chacun : modes, canaux, attributs, roues, géométries.
- **Les 5 fichiers de fabricants échouent.** Ils sont au format GDTF 1.0, où certains attributs (comme `Highlight`) étaient facultatifs ; la bibliothèque ne lit que le format 1.2 et refuse tout le fichier dès qu'un attribut manque. Beaucoup de fichiers en circulation sont encore en 1.0 ou 1.1.

**Décision : softlight aura son propre lecteur GDTF**, tolérant aux versions 1.0 à 1.2 : un attribut absent prend sa valeur par défaut de la norme, et un fichier imparfait est lu avec des avertissements plutôt que refusé. Il ne lira que ce dont softlight a besoin (modes, canaux, fonctions, roues, géométries, émetteurs), et ces 13 fichiers serviront de tests.

Reste à tester : des fichiers récents en 1.2 avec de vraies roues de gobos (les fichiers extraits de Capture n'en contiennent pas).

## Essai 5 — MIDI avec retour

Programme : `spikes/midi-io`, avec la bibliothèque `midir`.

- La bibliothèque fonctionne sous Windows : elle liste les ports (aucun contrôleur branché, seul le synthé interne de Windows apparaît).
- Le décodage des messages et le retour vers le contrôleur (LED des pads, faders motorisés) sont testés par des tests automatiques, pas encore sur un vrai contrôleur.

## Décisions prises pendant les essais

- **Fil de sortie DMX en priorité haute** (essai 1).
- **Après un retard, la sortie DMX saute les trames manquées** au lieu de les envoyer en rafale (relecture du code).
- **Lecteur GDTF écrit pour softlight**, tolérant aux versions 1.0 à 1.2 (essai 4).
- **Réception Art-Net tolérante** : les paquets de longueur impaire envoyés par certains appareils sont acceptés ; l'envoi reste strict (relecture du code).
- **Le DMX ne part jamais du fil de l'interface** (essai 3).
- **Rust 1.100.0 figé** dans `rust-toolchain.toml`, pour que Windows et Mac compilent avec exactement la même version.
- **egui 0.36 et egui_dock 0.21** : versions alignées entre elles ; on passera à la suivante quand egui_dock suivra.

## Comment relancer les essais

```bash
cargo run --release --manifest-path spikes/Cargo.toml -p spike-dmx-timing -- universes=64 seconds=20 priority=high load=16
cargo run --release --manifest-path spikes/Cargo.toml -p spike-gdtf -- chemin/vers/dossier-ou-fichier.gdtf
cargo run --release --manifest-path spikes/Cargo.toml -p spike-midi
cargo run --release --manifest-path spikes/Cargo.toml -p spike-midi -- in=nom-du-controleur out=nom-du-controleur
cargo run --release --manifest-path spikes/Cargo.toml -p spike-ui -- spikes/ui-gpu/samples/test-1080p30.mp4
```

Pour un node Art-Net réel : `cargo run --release --manifest-path spikes/Cargo.toml -p spike-dmx-timing -- target=<adresse IP du node> priority=high`.
