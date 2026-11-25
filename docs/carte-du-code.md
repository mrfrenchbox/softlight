# Carte du code de softlight

État lu le 15 novembre 2026 au matin, sans rien modifier d'autre que ce fichier. Pendant la lecture, trois choses bougeaient :

- `crates/sl-usbdmx` (les pilotes des boîtiers DMX USB) était modifié dans une copie. La section 3.2 décrit son rôle et ses modules ; les délais, les octets et les listes de modèles peuvent encore changer.
- Une passe de commentaires réécrivait les en-têtes de plusieurs fichiers (`sl-dmx`, `sl-engine`, `apps/softlight`). Les rôles décrits ici n'en dépendent pas. Cette carte ne donne pas de numéros de ligne, qui bougent.
- `docs/` changeait aussi (`softlight.md`, `etape-1.md`, `outil-de-test.md`, et `verification-mac.md` créé).

Mise à jour le 15 novembre 2026 au soir, après les lots 1 à 3 de [fiche-lyres-et-plateau.md](fiche-lyres-et-plateau.md) (un seul onglet Lyres, le plateau à la taille du lieu, l'inspecteur du vrai type) et les corrections vidéo. Les fichiers `keys.rs` et `main_window.rs`, sortis de `main.rs` plus tôt, sont aussi décrits.

Corrections de la revue du même soir, pas encore reportées dans chaque ligne ci-dessous :

- Barre d'état : toute vue y met un message par `files::notify` ; `DesignApp` passe par `Files::tell`. Plus aucun `eprintln!` (import et export SVG, plateau refusé).
- `patch_bridge::Emitters` et `RealType::emitters` : où va la lumière d'un type, calculé une fois par type. `live_values` lit le reflet du patch au lieu de chercher chaque projecteur ; `send_dmx` resynchronise le reflet d'abord. `sync_addresses` ne travaille que quand le patch ou le nombre de projecteurs change (`RealTypes::addresses_due`).
- `Show::patch_editable` et `edit_rules::PATCH_LOCKED` : en Live, le patch est verrouillé (vue Patch, « Ajouter des projecteurs », fenêtre d'ajout).
- `assets::ffmpeg_args` : `-protocol_whitelist file` et entrée `file:<chemin>` ; une adresse (`://`) est refusée avant ffmpeg. Les images vidéo réutilisent leurs tampons (`Shared::take_buffer`, `spare`). `DesignApp::hidden_work` appelle `retire_idle`.
- `Shape::contains` et `Shape::contains_local` ne font plus d'allocation (pixel mapping) ; l'ellipse est testée par sa formule.
- Import SVG : au plus 64 surfaces, contours simplifiés à 2000 points.
- `profile_by_name::known` : un profil inconnu donne un avertissement à l'ouverture.
- Version portable : `data_paths.rs` (nouveau) trouve `demo` et `materiaux` à côté du programme, sinon dans le projet (lancement depuis les sources), sinon, pour `materiaux`, dans le dossier de l'utilisateur ; il remplace les constantes `SAMPLES` et `MATERIALS` de `main.rs`. `ffmpeg` est aussi cherché à côté du programme. En version release sur Windows, aucune console ne s'ouvre (`windows_subsystem`).
- Fonctions découpées : `canvas` (`navigate`, `respond`, `draw_plan`), `toolbar` (`surface_tools`), `shortcuts` (`modifier_shortcuts`, `single_key_shortcuts`), `frame` (`prepare_frame` ; `begin_frame` dans `tick.rs`), `palette::actions` (table `GENERAL`, `show_actions`), le scénario des images de contrôle.

Mise à jour le 16 novembre 2026 : **la lecture et le DMX ont leur propre fil**, reporté dans les sections ci-dessous.

- `DesignApp` est derrière un seul verrou (`Arc<Mutex<DesignApp>>`), tenu par la coquille de la fenêtre (`shell.rs`, ce qu'eframe appelle) pendant le calcul d'une image, et par le fil « softlight lecture » (`playback_thread.rs`) pendant un tic. Un tic (`tick.rs`) = reflet du patch, `Show::update`, calcul et remise des trames DMX.
- La fenêtre fait un tic à chaque image ; le fil en fait un quand personne n'en a fait depuis environ 20 ms : fenêtre lente, cachée, ou retenue par un dialogue de fichier.
- Les dialogues de fichier (`rfd`) et les écritures sur disque d'un enregistrement ou d'une copie de secours ne se font plus sous le verrou : `deferred.rs`.
- Une erreur que personne ne peut voir (pas de console en version release) va dans `softlight-erreur.txt` (`error_report.rs`) ; un démarrage impossible ouvre une boîte de message.

Mise à jour le 16 novembre 2026 (soir) : **les fenêtres de sortie, le premier plan et la carte logicielle**, reporté dans les sections ci-dessous.

- Les fenêtres de sortie restent des viewports « immédiats », mais le verrou n'est plus tenu pendant qu'elles sont affichées : `Shell::ui` appelle `output_window::show_windows` après `frame`, qui prend le verrou pour dessiner chaque fenêtre (`DesignApp::draw_output`) et le relâche avant l'affichage. Le fil de lecture garde la lumière pendant toutes ces attentes ; la fenêtre ne refait plus de tic avant chaque sortie. Le temps de verrou d'une image est mesuré (`perf::Part::Locked`).
- La présentation reste la synchro verticale (`Fifo`) partout : `gpu_choice::present_mode` dit pourquoi, langage par langage. Plusieurs fenêtres n'additionnent pas leurs attentes. Ce qui divisait les images/s par le nombre de fenêtres, c'était softlight **en arrière-plan** avec un pilote qui limite les programmes en arrière-plan (`frame_pace::Standing`, `perf_window::BEHIND_ADVICE`).
- `ffmpeg` est lancé sans fenêtre de console (`assets.rs::without_console`) : en version release sur Windows, chaque vidéo ouvrait un terminal devant softlight, qui passait en arrière-plan.
- Carte logicielle : `gpu_choice::start_settings` (qualité « Légère », plafond 30, avertissement dans la barre d'état).
- Une fenêtre de sortie n'a plus de fond peint : eframe l'efface en noir (`output_window::cleared_black`, `output_view::draw_on_black`).

Mise à jour le 16 novembre 2026 (nuit) : **une image qui ne bouge pas n'est calculée qu'une fois**, reporté dans les sections ci-dessous.

- `layers.rs` est découpé : les passes dans `layers/passes.rs`, les empreintes et les règles « garder ou redessiner » dans `layers/still.rs`, des tests sur la vraie carte graphique, sans fenêtre, dans `layers/gpu_tests.rs`.
- Une surface dont aucune passe ne lit l'horloge (image fixe, shader qui n'écrit ni TIME, ni BEAT… : `isf::reads_clock`, décidé une fois à la lecture du shader) n'enregistre plus aucune passe tant que son empreinte ne change pas. Pareil pour la vignette et l'aperçu d'une image ou d'un matériau sans mouvement.
- La vignette d'une vidéo est une seule image de la vidéo : une fois dessinée, la vidéo n'est plus demandée, et son lecteur s'arrête. Plus aucune vidéo n'est décodée pour une vignette.
- Fenêtre Performances : ligne « Surfaces : N dessinée(s), M gardée(s) » (`Layers::work`).

Mise à jour le 16 novembre 2026 (après les deux revues du jour) : **ce qui pouvait encore retenir le verrou, et les dialogues en Live**, reporté dans les sections ci-dessous.

- La liste des écrans (toutes les 3 s) et le dossier `materiaux/` (chaque seconde) ne sont plus lus sous le verrou : `between_frames.rs` (nouveau), appelé par `Shell::ui` avant chaque image. Pour le dossier, trois étapes dans `media.rs` : `loaded_user_shaders` (sous le verrou), `scan_user_shaders` (disque et lecture des shaders, sans le verrou), `apply_user_shaders` (sous le verrou).
- En Live, aucun dialogue de fichier du système ne s'ouvre (`Show::file_dialogs_allowed`, `edit_rules::FILE_DIALOG_LOCKED`) : il figerait les fenêtres de sortie et la touche du noir. Les dialogues appartiennent maintenant à la fenêtre principale (`deferred::Native::parent`).
- Une copie de secours écrite pour un show enregistré ou remplacé entre-temps est supprimée (`Session::recovery_written_at`, `Deferred::DiscardCopy`).
- L'horloge du show démarre à la première image de la fenêtre : avant, aucun tic ne joue le show (`playback_thread::continued_clock`).
- Vignette d'une vidéo : plus aucune lecture du disque (la date du fichier n'est plus regardée) ; une vidéo illisible est laissée tranquille et réessayée toutes les 10 s (`still::asks_video`). Une vidéo jouée n'est plus arrêtée entre deux images très espacées (`assets::idle_limit`).
- `main.rs` : `DesignApp::new` découpé (`first_show`, `around`) ; les raccourcis sont dans `keys.rs`. Les tests de `layers/still.rs` sont dans `layers/still/tests.rs`. `SOFTLIGHT_REQUIRE_GPU=1` fait échouer un test de carte graphique qui ne peut pas tourner.

Mise à jour le 25 novembre 2026 (lot C) : **le pixel mapping part en DMX, barres LED pixel par pixel**, reporté dans les sections ci-dessous.

- Un canal appartient à une cellule (`Channel.cell` : 0 = tout le projecteur, 1 à N = ses pixels). `sl_show::Values` est rangé par projecteur, cellule et attribut ; au rendu, un pixel sans valeur à lui prend celle du projecteur. Types intégrés « Barre LED » ; modes pixels des GDTF (`GeometryReference`) ; fichier de show au format 3 pour le patch.
- `pixel_map.rs` (nouveau) : `color_at`, la seule fonction qui dit la couleur de l'image sous un point, lue par le plan et par le DMX ; `Sampled`, les petites copies publiées par `Layers::update`.
- `patch_bridge/light.rs` (nouveau) : où va la lumière d'un projecteur, cellule par cellule (`Layout`, dans `RealType::light` à la place de `emitters`).
- La relecture est en 256 × 144, avec interpolation (avant : 64 × 36, au plus proche).

Mise à jour le 25 novembre 2026 (lot B de [fiche-suite-a-e.md](fiche-suite-a-e.md)) : **les contrôleurs MIDI et le tempo**, reporté dans les sections ci-dessous : `crates/sl-midi` (section 3.6 ter), `midi.rs`, `midi_list.rs`, `interfaces_midi.rs`, `model/by_hand.rs`, `model/tempo.rs`.

Ordre de lecture conseillé : la section 0 (repères), la 1 (qui tourne où), la 2 (le chemin d'une image), puis la partie de la section 3 qui vous concerne. La section 4 décrit le fichier de show, la 5 donne les points d'entrée des tâches courantes, la 6 ce qui reste à faire ou à décider.

---

## 0. Repères

### 0.1 Le dépôt

| Dossier | Contenu |
|---|---|
| `crates/` | Le moteur, sans interface : `sl-dmx`, `sl-usbdmx`, `sl-engine`, `sl-show`, `sl-gdtf`, `sl-store` ; `sl-hap` (la lecture des vidéos HAP) et `sl-midi` (les contrôleurs MIDI). |
| `apps/softlight/` | Le logiciel : fenêtre egui/eframe 0.36 sur wgpu 30. `src/` (97 fichiers, dont sept fichiers de tests à part), `materials/` (34 ISF livrés, inclus dans le programme), `demo/` (vidéos et images du show de démo). |
| `apps/sl-test/` | Outil en ligne de commande pour essayer du vrai matériel (nodes Art-Net, sACN, boîtiers USB) avec le vrai moteur. |
| `materiaux/` | Les matériaux ISF de l'utilisateur, relus chaque seconde. |
| `spikes/` | Les essais faits avant le logiciel (section 3.10). Ce n'est pas le produit, mais ils font partie du workspace et compilent avec lui. |
| `docs/` | Cahier des charges, avancement, modes d'emploi, vérification sur Mac (section 3.11). |

Règles fixées par la configuration :

- Rust 1.100.0 (`rust-toolchain.toml`), édition 2024.
- Lints du `Cargo.toml` racine : `unsafe` interdit ; `unwrap`, `expect` et `panic` refusés ; avertissement pour `todo!`, `dbg!`, `print!`, les conversions numériques qui tronquent et les types sans `Debug`. `clippy.toml` autorise `unwrap`, `expect`, `panic` et `print` dans les tests.
- Largeur de ligne 100 (`rustfmt.toml`). Au moment de la lecture, beaucoup de lignes dépassaient 100 caractères : `cargo fmt --check` passe-t-il ?
- Profils : en debug, les dépendances sont optimisées (`opt-level = 2`) ; en release, une seule unité de compilation et `lto = "thin"`. `panic` reste « unwind » : le programme rattrape les paniques des listes système (`interfaces.rs`) et des fils USB (`usb_output.rs`).
- Tests : à la fin de chaque fichier, dans `#[cfg(test)] mod tests`, sauf ceux de `dmx_output.rs`, `model.rs`, `canvas/view.rs`, `real_types.rs`, `inspector_fixtures/rules.rs` et `layers/still.rs`, rangés dans un `tests.rs` à côté (`dmx_output/tests.rs`, `model/tests.rs`, `canvas/view/tests.rs`, `real_types/tests.rs`, `inspector_fixtures/rules/tests.rs`, `layers/still/tests.rs`). `layers/gpu_tests.rs` contient en plus les tests de `layers.rs` qui ont besoin d'une carte graphique (sans fenêtre ; ils passent sans rien vérifier s'il n'y en a pas, ou, pour ceux qui jouent une vidéo, sans `ffmpeg`). Avec la variable `SOFTLIGHT_REQUIRE_GPU=1`, un tel test échoue au lieu de passer : c'est la façon de s'assurer qu'ils ont vraiment tourné.

### 0.2 Qui dépend de qui

```
sl-dmx            aucune dépendance : construit et relit des paquets, sans réseau
├─ sl-usbdmx      + hidapi, nusb, serialport : reconnaît, liste, ouvre et pilote les boîtiers USB
└─ sl-engine      + arc-swap, socket2, thread-priority, sl-usbdmx : le fil réseau, un fil par boîtier
   └─ sl-show     le modèle du patch, les commandes, le calcul des trames
      ├─ sl-gdtf  + roxmltree, zip : lecture des fichiers GDTF
      └─ sl-store + rusqlite (SQLite inclus) : le fichier de show
sl-hap            + snap, bcdec_rs : lecture des vidéos HAP, sans lien avec les autres (pas encore utilisée)
apps/sl-test    → sl-dmx, sl-engine, sl-gdtf, sl-show, sl-usbdmx (+ clap, ctrlc, if-addrs)
sl-midi           + midir (ports MIDI), serde, serde_json : les contrôleurs, sans interface ni moteur
apps/softlight  → les sept crates + eframe/egui 0.36, egui-phosphor, wgpu 30, naga, pollster,
                  display-info, if-addrs, socket2, rfd, usvg, geo, earcutr, image, serde,
                  serde_json, directories
```

- Le moteur ne dépend jamais de l'interface.
- `sl-engine` réexporte `BoxId`, `Family` et `UsbError` de `sl-usbdmx` : `sl-show`, `sl-store` et l'application les prennent surtout par `sl_engine`. L'application utilise `sl_usbdmx` directement pour la liste (`list`, `Listing`, `FoundBox`, `Access`), l'ouverture (`open`) et le trait `Driver`.
- `nusb` n'est plus une dépendance directe de l'application : seul `sl-usbdmx` l'utilise.
- `hidapi` est en Rust pur sous Windows (option `windows-native`) ; sur macOS il compile du C (outils Xcode).

### 0.3 Deux modèles côte à côte dans l'application

- **Le canevas** : `model::Show` (`apps/softlight/src/model.rs`). Surfaces, médias, sorties vidéo, projecteurs placés sur le plan (`Element`), groupes, scènes, cues, timelines, tempo, master, noir, bouton Vidéo (`video_on`), notes. Les panneaux le modifient directement : pas de commandes, pas d'annulation. Il est enregistré en JSON (partie « canevas » du fichier, section 4.3).
- **Le patch réel** : `sl_show::Show` (`crates/sl-show`). Types de projecteurs, projecteurs et leur adresse DMX, carte réseau, destinations réseau (Art-Net, sACN) et destinations USB (un univers vers une sortie d'un boîtier). Il ne change que par une `Command`, et tout s'annule (les boutons d'annulation sont dans la vue Patch seulement). Il est enregistré dans les tables SQLite (section 4.2).
- **Le lien** : `Element.fixture` = numéro d'un projecteur du patch. À chaque image (et toutes les 20 ms quand la fenêtre est cachée, section 1.3), `patch_bridge.rs` traduit ce que le canevas donne à ce projecteur en valeurs DMX.
- **Le reflet du patch** : `Show.real_types` (`real_types.rs`), jamais enregistré. Pour chaque élément du plan lié au patch : son vrai type (fabricant, modèle, mode, nombre de canaux), son dessin (spot ou wash), les attributs du canevas qu'il a, leurs valeurs de repos, son système de couleur et ses autres canaux. Refait en début d'image (`real_types::sync`) seulement quand la révision du patch ou le nombre d'éléments change. La liste, l'inspecteur, le plan, la timeline, la palette et le clic droit le lisent sans toucher au patch. Un élément sans type lisible (la démo, un projecteur hors patch, un lien cassé) n'y est pas : il garde son profil type enregistré (`Element.profile`) et les valeurs du canevas.

Dans `DesignApp` (`main.rs`), le premier s'appelle `show`, le second `patch`. Le master et les valeurs du patch (`sl_show::Show.master`, `Values`) sont enregistrés mais l'application ne s'en sert pas : seuls les tests les utilisent.

### 0.4 Noms qui se ressemblent

| Nom | Dans `apps/softlight` | Dans `crates/` |
|---|---|---|
| `Show` | `model::Show` : le canevas (`DesignApp.show`) | `sl_show::Show` : le patch réel (`DesignApp.patch`) |
| `Attribute` | `fixtures::Attribute` : 16 attributs du canevas, dont `Strobe` (`Attribute::ALL` dans l'ordre de l'inspecteur) ; `fixtures::AttrSet` : les attributs qu'un projecteur a | `sl_show::Attribute` : familles GDTF, avec `Red`, `White`… et `Other(nom)`. Correspondance : `patch_bridge::ATTRIBUTES` (14 paires ; intensité et couleur sont traitées à part, le strobe n'a pas de paire), `real_attribute` (dans un sens), `offered` (ce qu'un mode peut recevoir) |
| Type d'un projecteur | `real_types::RealType` : le vrai type, reflet du patch ; `fixtures::Profile` : profil type de repli (`SPOT`, `WASH`, `BAR`), avec son nom enregistré (`name`), son nom court (`label`) et son titre hors patch (`unpatched`) | `sl_show::FixtureType` et `sl_show::Mode` |
| `Family` | `fixtures::Family` : familles d'attributs de l'inspecteur (Dimmer, Position, Couleur, Gobo, Faisceau, Focus) | `sl_usbdmx::Family` (réexporté par `sl_engine`) : le protocole d'un boîtier USB |
| `OutputSettings` | `outputs::OutputSettings` (`outputs/calibration.rs`) : calage d'une sortie vidéo | `sl_show::OutputSettings` : carte réseau, destinations réseau et USB |
| `Output` | `outputs::Output` : une sortie vidéo ; `dmx_output::DmxOutput` : la sortie DMX vue de la fenêtre | `sl_engine::Output` : le fil réseau ; `sl_engine::UsbOutput` : le fil d'un boîtier |
| État de la sortie DMX | `dmx_output::Status` (partie réseau), `bars::DmxState` (bouton du haut), `bars::DmxLink` (barre d'état), `dmx_output::UsbLine` (une ligne par boîtier) | `sl_engine::UsbState` (fil d'un boîtier) |
| `Stopped` | `Status::Stopped` : le fil réseau s'est arrêté tout seul | `UsbState::Stopped` : le fil d'un boîtier est fini, demandé ou non |
| `render` | `render.rs` : tailles de calcul des images | `sl_show::render` : calcul des trames DMX |
| `frames` | `patch_bridge::frames` : les trames du canevas, celles qui partent ; `DesignApp.frames` : les mêmes, gardées pour le moniteur | `sl_show::Show::frames()` : trames du patch seul, avec ses propres valeurs et son master (seulement dans les tests) |
| `Mode` | `model::Mode` : Édition ou Live | `sl_show::Mode` : mode DMX d'un type de projecteur |
| `Target` | `gpu_programs::Target` : une texture | `sl_engine::Target` : une destination réseau ; `sl_show::command::Target` (interne) : ce qu'un geste modifie |
| `Kind` | `model::Kind` (`MovingHead` : toutes les lyres, onglet Lyres ; `LedBar` : les projecteurs fixes, onglet Fixes). Les anciens noms `Spot` et `Wash` sont relus comme `MovingHead`. L'ancien `usb::Kind` n'existe plus | — |
| `Tab` | `model::Tab` : `Surfaces`, `MovingHeads` (« Lyres »), `Fixed` (« Fixes »), `Groups`, `Outputs`, `Media` | — |
| `Scene` | `model::Scene` (scène du show) et `canvas_draw::Scene` (contexte de dessin) | — |
| Plateau | `model::stage::Stage` (taille du plateau, `Show.stage`) et `StageEdit` (valeurs tapées, pas encore appliquées). À ne pas confondre avec `Scene` | — |
| `Origin` | `model::Origin` (puce d'origine d'un réglage), `media::Origin` (provenance d'un shader), `document::SavedOrigin` (provenance enregistrée) | — |
| `Frame(s)` | `assets::Frame` (image d'une vidéo), `layers::Frame` (contexte d'une image GPU) | `sl_dmx::DmxFrame` (512 valeurs), `sl_engine::UniverseFrame` (un univers et son masque d'intensités), `sl_engine::Frames` (tous les univers), `sl_hap::Frame` (une image d'une vidéo HAP, en textures) |
| `Around` | `main.rs::Around` (ce que les fils de fond ont trouvé, lu une fois par image) et `dmx_routes::Around` (ce que la section DMX affiche) | — |
| `OpenBox` / `Opener` | `dmx_output::OpenBox` : la fonction qui ouvre un boîtier (`sl_usbdmx::open`, ou un faux dans les tests) | `sl_engine::Opener` : la fermeture qu'un fil de boîtier appelle pour ouvrir et rouvrir son boîtier |
| `blackout` | `model::Show.blackout` : le NOIR de la barre du haut ; `DmxOutput::set_blackout` | `Output::set_blackout`, `UsbOutput::set_blackout` : intensités à 0, positions gardées. Mais `DmxFrame::blackout()` est une trame **entièrement** à 0, positions comprises |
| `port` | `UsbRoute.port` : sortie d'un boîtier, comptée de 0 (affichée +1) | `PortAddress` : Port-Address Art-Net sur 15 bits |
| univers | numéro softlight, à partir de 1 ; en Art-Net, softlight propose numéro − 1 (`dmx_routes::art_net_port`) | `PortAddress` (à partir de 0), `SacnUniverse` (1 à 63 999) |
| `closing` | `Files.closing` : la fenêtre peut se fermer ; `DmxOutput.closing` : boîtiers en train d'être lâchés | — |
| master | `model::Show.master` : celui de la barre du haut, appliqué | `sl_show::Show.master` : enregistré, plus utilisé par l'application |
| `DesignApp` | nom hérité de la maquette : c'est bien l'application réelle | — |

Pièges de recherche :

- `spikes/ui-design/src/` contient 44 fichiers aux mêmes noms que ceux de `apps/softlight/src/` (la maquette figée). Toujours lire ceux de `apps/softlight/src/`.
- `apps/sl-test/src/usb.rs` est la commande `sl-test usb`. L'ancien `apps/softlight/src/usb.rs` (et `usb::classify`) n'existe plus : la reconnaissance est dans `crates/sl-usbdmx/src/family.rs`.

---

## 1. Architecture et fils d'exécution

### 1.1 Les fils

| Fil | Lancé par | Cadence | Rôle | Échange avec l'interface |
|---|---|---|---|---|
| Principal (interface) | `main()` → `shell::run` → `eframe::run_native` ; eframe appelle `Shell` (`shell.rs`), qui prend le verrou de `DesignApp` pour chaque image | 60 images/s par défaut (`DEFAULT_FPS`) ; 30, 50, 60, 120 ou sans limite au choix dans la barre d'état (`bars.rs`, `FPS_LIMITS` ; jamais moins de 15, `frame_pace::MIN_FPS`). Fenêtre cachée : `hidden_work` toutes les 100 ms (`HIDDEN_STEP`, section 1.3) | Modèle, GPU, dessin, fichiers ; un tic (lecture + trames DMX) par image. Avant chaque image, sans le verrou : la liste des écrans et le dossier des matériaux quand c'est leur tour (`between_frames.rs`) | Le verrou (`threads::lock`) |
| « softlight lecture » | `Shell::new` → `playback_thread::start` (`threads::Worker`), au lancement ; arrêté et attendu dans `Shell::on_exit`, avant la coupure de la lumière | Se réveille 20 ms après le dernier tic (`STEP`), priorité maximale demandée ; sommeil précis (`thread::sleep`), jamais plus de 20 ms d'un coup | Prend le verrou ; si personne n'a fait de tic depuis 18 ms (`RECENT`), en fait un : `DesignApp::tick` (reflet du patch, `Show::update`, `send`). Seul, il suit un horaire (`next_slot`) : un tic en retard est suivi d'un tic d'autant plus tôt. Ne touche ni la fenêtre, ni le GPU, ni les fichiers. Avant la première image de la fenêtre, ses tics ne font rien : l'horloge du show n'est pas encore connue (section 1.3). Un tic est court et n'attend rien, sauf un cas, qu'il partage avec les tics de la fenêtre : sortie allumée, quand la carte réseau vient d'être changée, le tic qui le voit rouvre la partie réseau (`DmxOutput::sync` → `open_network`) et attend 120 ms sous le verrou (section 1.2). S'il ne peut pas démarrer, ou s'il s'arrête de lui-même (un tic a paniqué), la fenêtre joue seule (`DesignApp::playback_unavailable`). Seule cette première panique est rattrapée : si le même état fait paniquer le tic de la fenêtre à son tour, softlight s'arrête | Le même verrou ; `perf::TickLog` (qui a fait chaque tic, et quand) |
| « softlight DMX » (réseau) | `DmxOutput::open_network` (`dmx_output.rs`) → `sl_engine::Output::start` (`crates/sl-engine/src/output.rs`). Seulement sortie allumée **et** au moins une destination réseau ; rouvert si la carte change ou par « Relancer le réseau ». Une fois ouvert, il tourne jusqu'à l'arrêt de la sortie, même si la dernière destination réseau est retirée | 44 fois/s (`DEFAULT_RATE_HZ`), priorité maximale demandée | Envoie chaque univers à chacune de ses destinations, en Art-Net ou sACN. N'alloue pas, ne prend aucun verrou, ne s'arrête pas sur une erreur réseau | `ArcSwap<Frames>` (le même `Arc` que les boîtiers), `ArcSwap<Vec<Route>>`, `AtomicBool` (noir, arrêt, vivant), compteurs atomiques (`StatsSnapshot`) |
| « softlight USB … », un par boîtier qui a une destination | `DmxOutput::start_boxes` → `sl_engine::UsbOutput::start` (`crates/sl-engine/src/usb_output.rs`). Seulement sortie allumée | Au rythme que demande le pilote du boîtier (`Driver::period`), priorité maximale demandée | Ouvre le boîtier (`Opener` → `sl_usbdmx::open`), envoie l'univers de chaque sortie (`Driver::send`). Débranché, muet ou pilote qui panique : fermé, rouvert chaque seconde (toutes les 3 s après 10 échecs de suite). Boîtier non pris en charge : jamais réessayé | `ArcSwap<Frames>`, `ArcSwap<PortMap>`, `AtomicBool` (noir, arrêt, vivant), `ArcSwap<UsbState>`, compteurs `frames_sent` et `failures` |
| « softlight USB fermeture » (court) | `dmx_output.rs::close_later` | une fois | Attend la fin du fil d'un boîtier lâché, pour que la fenêtre n'attende pas | Le `UsbOutput` lui est donné |
| « softlight MIDI » | `Midi::start` (`midi.rs`) → `sl_midi::hub::Hub::start`, au lancement (pas pour une image de contrôle) | liste des ports toutes les 2 s (`RESCAN`), ou tout de suite quand un contrôleur est éteint ou rallumé | Liste les ports MIDI, ouvre ceux des contrôleurs allumés, lâche les absents ; une entrée ouverte garde son port, une sortie ouverte va au fil suivant | `Arc<Mutex<Arc<Devices>>>`, remplacé en entier ; `off` (les contrôleurs éteints) |
| « softlight MIDI sortie » | le même `Hub::start` | à chaque message à envoyer | Envoie les messages sur les sorties ouvertes ; une sortie en échec est fermée, rouverte par le fil précédent | file bornée (2048) : pleine, le message est jeté et compté |
| Rappels MIDI du système (`midir`) | une entrée ouverte | à chaque message reçu | Octets → messages (`message.rs`) → contrôles (`assemble.rs`) | file bornée (4096), lue par le tic ; ne prend jamais de verrou |
| « softlight interfaces » | `Interfaces::start` (`interfaces.rs`), au lancement | toutes les 3 s | Liste les cartes réseau (`discovery::cards`, crate `if-addrs`) et les boîtiers USB (`sl_usbdmx::list`, sous `catch_unwind`) | `Arc<Mutex<Arc<Watched>>>`, remplacé en entier : la fenêtre clone l'`Arc` à chaque image, jamais les listes |
| « softlight découverte » | `Discovery::start` (`discovery.rs`), au lancement | un ArtPoll toutes les 3 s, écoute continue (attente de 200 ms) | Trouve les nodes Art-Net sur le port 6454 ouvert en partage ; oublie un node muet depuis 12 s ; 256 nodes au plus ; si le port est pris, réessaie toutes les 5 s | `Arc<Mutex<Found>>`, dont la liste est un `Arc<Vec<Node>>` changé sur place (`Arc::make_mut`) : la fenêtre clone l'`Arc` |
| « ffmpeg-images » et « ffmpeg-erreurs », deux par vidéo jouée | `assets.rs::start_video`, au premier affichage d'une vidéo | au rythme du fichier (`ffmpeg -re`, en boucle) | Le premier lit les images d'un processus `ffmpeg` (PAM : `-f image2pipe -c:v pam`, chaque image avec sa taille) et garde la plus récente : chaque vidéo à sa forme, dans 1280×720 au plus (`force_divisible_by`, d'où ffmpeg 4.3 au moins). Le second garde les premières lignes d'erreur de `ffmpeg` (`assets/video_stream.rs`). Arrêtés quand personne ne demande la vidéo depuis 2 s (`IDLE_AFTER`), ou depuis 3 images quand les images sont plus espacées que cela (`assets::idle_limit`) | `Arc<Mutex<Shared>>` (dernière image et sa taille) et l'état du lecteur (`VideoState` : démarrage, lecture, échec avec sa raison en français) ; l'interface envoie l'image au GPU quand elle change |
| Ctrl+C (`apps/sl-test` seulement) | `ctrlc::set_handler` | — | Demande l'arrêt | `AtomicBool` |

Hors fils : sur macOS, `main()` lance `/usr/bin/caffeinate -dis -w <pid>` (`main_window.rs::stay_awake`) pour que les écrans et projecteurs ne se mettent pas en veille ; il s'arrête avec softlight.

**Un seul verrou.** `Arc<Mutex<DesignApp>>`, pris par `threads::lock` (un verrou laissé par un fil qui a paniqué est repris tel quel, jamais de `unwrap`). Le fil principal ne le prend jamais deux fois à la fois : dans `Shell::ui`, une première prise courte (`begin_frame`), puis, pour les écrans et pour le dossier des matériaux, une prise courte qui dit si c'est leur tour, la lecture sans verrou, et une prise courte pour ranger le résultat (`between_frames::look_up`), le sommeil du plafond sans verrou, la prise de l'image (`frame`), puis pour chaque fenêtre de sortie deux prises courtes (laquelle vient ensuite, puis son dessin : `output_window::show_windows`), une prise courte pour finir l'image (`end_frame`), puis le travail différé sans verrou, chaque réponse appliquée par une prise courte (`deferred::serve`). `Shell::ui` additionne le temps passé sous le verrou (`perf::Part::Locked`, ligne « dont verrou tenu » de la fenêtre Performances). Les autres fils (réseau, USB, découverte, lecteurs vidéo) ne le prennent jamais. Le fichier d'erreurs a son propre petit verrou (`error_report.rs`), toujours pris après, jamais avant.

Le verrou est libre pendant : la liste des écrans demandée au système et la lecture du dossier des matériaux (liste, dates, lecture et analyse des shaders changés), le sommeil du plafond d'images/s, **l'affichage de chaque fenêtre de sortie** (qui peut attendre son écran, ou bien plus quand le pilote retient softlight), l'attente de l'écran pour la fenêtre principale (eframe la dessine après `ui`), les dialogues de fichier, l'écriture d'un show ou d'une copie de secours, la suppression d'une copie de secours devenue inutile. Il est tenu pendant : tout `frame` (panneaux, images GPU), le dessin de chaque fenêtre de sortie (ses maillages, bien moins d'une milliseconde), l'ouverture d'un show, l'arrêt de la sortie DMX (section 1.5), la réouverture de la partie réseau quand la carte change (120 ms, section 1.2), l'import d'un SVG déposé sur la fenêtre, la création d'un matériau (« Nouveau matériau » écrit un fichier et relit le dossier), la mise en texte du canevas toutes les 2 s (`check_file_state`). Mesuré avec la démo et 3 sorties : environ 2 ms de verrou par image.

**Premier plan.** Quand softlight n'est pas le programme au premier plan, certains pilotes limitent ses images, toutes fenêtres ensemble (NVIDIA, « Fréquence d'images max. en arrière-plan » : mesuré 30, 20 et 15 images/s avec 1, 2 et 3 sorties, quel que soit le mode de présentation). softlight ne peut pas lever cette limite : il le dit (`frame_pace::Standing`, noté à chaque `begin_frame` ; compteur d'images/s orange dans la barre d'état ; conseil gardé dans la fenêtre Performances). La lumière, elle, ne dépend pas de l'écran.

Le GPU n'a pas de fil à nous : le fil principal enregistre et soumet le travail wgpu. La relecture du pixel mapping (`map_async`) est récupérée par un `device.poll` non bloquant, une image plus tard (`layers.rs`).

### 1.2 Sur le fil principal, mais pas à chaque image

- Toutes les 3 s : liste des écrans (`between_frames.rs` → `output_window::monitors`, crate `display-info`), **sans le verrou** : brancher ou débrancher un projecteur peut rendre cet appel long. Sous le verrou, seulement « est-ce le moment ? » (`screens_due`) puis le rangement de la liste (`screens_listed` → `output_window::follow_screens`). Tout de suite si l'inspecteur de sortie le demande (`output_window::relist_now`). Pas quand la fenêtre est cachée.
- Chaque seconde : le dossier `materiaux/`, en trois étapes (`between_frames.rs`, `media.rs`) : sous le verrou, ce que la bibliothèque contient déjà de ce dossier (`Show::user_materials_loaded`) ; **sans le verrou**, la liste du dossier, la date de chaque fichier, la lecture et l'analyse des fichiers nouveaux ou changés (`media::scan_user_shaders`) ; sous le verrou, le résultat rangé dans la bibliothèque (`Show::apply_user_materials`). Même comportement qu'avant : un fichier enregistré est repris en une seconde environ. Pas quand la fenêtre est cachée. `Show::reload_user_materials` fait les trois étapes d'un coup, sous le verrou, à l'ouverture d'un show et pour « Nouveau matériau ».
- Toutes les 2 s : le canevas est mis en texte JSON pour savoir s'il a changé (`files.rs::check_file_state`, `CHECK_EVERY`). Aussi quand la fenêtre est cachée.
- Chaque minute, si le show a changé : copie de secours (`session.rs`, `RECOVERY_EVERY`). Préparée sous le verrou (`Session::prepare_recovery`), écrite en SQLite sans le verrou (`deferred.rs`), puis notée (`finish_recovery`).
- Boîtes de dialogue de fichier (`rfd` : ouvrir, enregistrer sous, fichier GDTF, import et export SVG) et écriture d'un show (Ctrl+S) : synchrones pour la fenêtre, mais **sans le verrou** (`deferred.rs`, section 1.4). Le fil de lecture continue de jouer le show et de calculer le DMX. Les fenêtres de sortie, dessinées par le fil principal, ne sont pas redessinées pendant ce temps, et Ctrl+B (noir) n'est pas lu. **C'est pourquoi le mode Live n'ouvre aucun dialogue de fichier** (`Show::file_dialogs_allowed`) : « Ouvrir… », « Enregistrer sous… », « Enregistrer » pour un show sans fichier, fichier GDTF, import et export SVG y sont refusés, avec une ligne dans la barre d'état (`edit_rules::FILE_DIALOG_LOCKED`) ; les entrées du menu ☰ et le bouton d'export de l'inspecteur sont grisés. Ctrl+S sur un show qui a déjà son fichier et la copie de secours n'ouvrent rien et continuent en Live. Un dialogue appartient à la fenêtre principale (`deferred::Native::parent`, `rfd` `set_parent` avec le cadre d'eframe) : il s'ouvre au-dessus d'elle. Ouvrir un show lit encore le fichier sous le verrou (la sortie DMX est arrêtée d'abord).
- Première demande d'une image fixe : le fichier est lu et décodé sur place (`assets.rs::load_image`, crate `image`, côté ramené à 2048 au plus).
- Un shader nouveau ou modifié : compilé sur place (`gpu_programs.rs`, `Programs::prepare` : naga, puis le pipeline ; les portées d'erreur du GPU sont attendues par `pollster::block_on`).
- Ouvrir la partie réseau (première destination réseau, autre carte, « Relancer le réseau ») : `open_network` lit l'adresse de diffusion de la carte (`card_broadcast` → `discovery::cards`) et ouvre la socket. S'il remplace un fil réseau qui tourne, il lui coupe d'abord la lumière, attend 120 ms (`DARK_BEFORE_STOP`) et le lâche (le fil envoie ses paquets de fin). Tout cela **sous le verrou**, et depuis un tic quand c'est `DmxOutput::sync` qui voit le changement de carte (le tic de la fenêtre ou celui du fil de lecture) : pendant ces 120 ms et l'ouverture de la socket, aucun tic n'est fait ; les boîtiers USB continuent d'envoyer les dernières trames reçues. C'est la seule attente qu'un tic peut rencontrer.
- Éteindre la sortie DMX, changer de show, fermer : section 1.5.

### 1.3 Quand la fenêtre est cachée, lente ou retenue

Le fil « softlight lecture » fait alors les tics : reflet du patch s'il a changé (`real_types::sync`), ce que les contrôleurs MIDI ont envoyé (`Midi::input`), `Show::update` (scènes, timelines et cues continuent), trames DMX (`Ticking::send`). L'horloge du show (`DesignApp::clock`, règle pure `playback_thread::continued_clock`) est l'heure egui de la dernière image, continuée par le temps réel écoulé depuis ; elle ne recule jamais (`Show::update` garde aussi l'heure précédente si on lui en donne une plus ancienne). Elle n'existe qu'à partir de la première image de la fenêtre (`DesignApp::frame_start` vaut `None` avant) : jusque-là un tic ne fait rien et n'est pas compté (`Ticking::tick`). L'heure egui part du lancement du programme ; jouée avant la première image à partir d'une heure devinée, l'horloge du show sautait en avant du temps de démarrage à cette première image.

eframe appelle `App::logic` avant chaque `ui`, et seul quand rien n'est dessiné : fenêtre principale réduite ou entièrement couverte, aucune fenêtre de sortie à l'écran. `Shell::logic` appelle `DesignApp::hidden_work`. Après une image, le drapeau `drawn` fait qu'il ne fait rien. Seul, il fait ce que seul le fil de la fenêtre peut faire :

- arrête les lecteurs vidéo que personne ne demande (`assets.retire_idle`) ;
- suit une demande de fermeture (`follow_close_request`). Si une question apparaît, la fenêtre est ramenée (`Minimized(false)`, `Focus`) ;
- vérifie l'état du fichier toutes les 2 s (`check_file_state` : marque « modifié », copie de secours, titre) ;
- demande à être rappelé dans 100 ms (`HIDDEN_STEP`) ; puis `Shell::logic` fait le travail différé (la copie de secours d'un show joué fenêtre réduite).

Si le fil de lecture n'a pas pu démarrer (`thread_playing` faux), `hidden_work` fait lui-même le tic, toutes les 20 ms, comme avant.

Pas fait quand la fenêtre est cachée : images GPU, relecture des matériaux, liste des écrans, panneaux. À vérifier sur Mac : `docs/verification-mac.md`, section 8.

### 1.4 Messages peu visibles entre parties de l'interface

- Ouvrir le dialogue d'ajout depuis un onglet du canevas : `add_fixtures::request` (appelé par `sidebar/fixture_list.rs`) dépose une demande dans la mémoire temporaire d'egui ; `main.rs::draw_panels` la reprend (`add_fixtures::take_request`) à l'image suivante. La vue Patch ouvre le dialogue directement (`PatchViewState.add`).
- Dialogues de fichier demandés par une vue qui n'a que le contexte egui : `deferred::ask` (`Ask::ImportSvg`, `Ask::ExportSvg`, `Ask::Gdtf`), posé par `svg::import_with_dialog`, `svg::export_with_dialog` et le bouton « Fichier GDTF… » d'`add_fixtures.rs` ; repris à la fin de l'image par `DesignApp::collect_asked`, qui applique les règles (`Rules::allow` : en Live, aucun dialogue de fichier, donc ni import ni export SVG ni type GDTF, et la barre d'état le dit : `Rules::refusal`) et en fait du travail différé (`Deferred`). `files.rs` dépose le sien directement (`DesignApp::defer` : ouvrir, enregistrer, copie de secours). Après l'image, `Shell::serve_deferred` → `deferred::serve` : chaque travail tourne sans le verrou (`Deferred::run`, avec les dialogues du système `Native`), puis son résultat (`Outcome`) est appliqué sous le verrou (`DesignApp::apply_outcome`). Un résultat est confronté à l'état qu'il trouve : entre la demande et lui, un enregistrement servi juste avant a pu mettre un autre show en place ou fermer softlight. Une copie de secours écrite pour un show qui n'est plus le sien (autre session, enregistré sous un autre nom, ou enregistré dans ce même état), ou pendant la fermeture, n'est pas notée : elle est supprimée au tour suivant, sans le verrou (`files.rs::after_recovery`, `Session::recovery_written_at`, `Deferred::DiscardCopy`). Sinon elle serait proposée pour rien à un lancement suivant.
- Apprendre un contrôle MIDI : le piano d'un réglage ou le clic droit (`midi_list::assign_menu`) pose `Show::midi_learn` ; le premier contrôle bougé est pris par le tic (`Midi::input`), qui laisse une ligne à `Midi::take_messages`, lue par `side_panels` (barre d'état). « Importer les assignations… » : `Ask::ImportMidi` (refusé en Live) → `Deferred::ImportMidi` → `midi::import`. Le Tap : bouton, `Action::Tap` (touche T) ou un pad, tous par `Show::tap`.
- Relister les écrans tout de suite : `output_window::relist_now` (même mécanisme), posé par `inspector_output.rs`, lu par `between_frames.rs` (`screens_due`).
- Glisser un média sur une surface : charge utile `sidebar::MediaDrag`, reçue par `canvas.rs::drop_media`. Un clic sur un média le sélectionne.
- Fichiers déposés sur la fenêtre : lus dans `main.rs::import_dropped`.
- Boutons de la section DMX de la vue Interfaces : `dmx_routes::DmxAction` (`Toggle`, `RestartNetwork`), rendu par `interfaces_view::interfaces` jusqu'à `main.rs::draw_panels`. Bouton DMX du haut : `bars::BarAction::ToggleDmx`.
- Ctrl+B dans une fenêtre de sortie : `output_window::show_windows` lit `keys::BLACKOUT_KEY` dans chaque fenêtre et bascule `show.blackout` tout de suite ; le tic suivant (avant la fenêtre de sortie suivante, ou le dernier de l'image) coupe la lumière.
- Le plan et le reste du show, par `show.aids` (`model::EditAids`, jamais enregistré) : `view_center`, le centre de la vue en mètres, écrit par `canvas.rs` à chaque image et lu par `Show::new_item_center` (`model/stage.rs`) pour les nouvelles surfaces, sorties et SVG importés ; `view_shift`, ce qu'un changement de taille du plateau a déplacé, que la vue suit (`CanvasState::follow`) ; `stage_edit`, les valeurs tapées dans la section « Plateau » (`inspector_stage.rs`), dessinées en pointillés par `canvas.rs`.
- « Tout voir » : `Action::ShowAll` (palette, touche Origine, aussi pendant un dessin par `keys::while_drawing`) → `main.rs::run` → `CanvasState::show_all`, qui cadre à l'image suivante (`canvas/view.rs::show_all`). La barre du plan et le clic droit sur le plan vide (`canvas/menus.rs`) le demandent directement.

### 1.5 Arrêt de la sortie DMX et fermeture

`DmxOutput::stop` est appelé par le bouton DMX, par `DesignApp::replace_show` (changement de show), par `DesignApp::exit`, par `Drop`, et au début de `start`. Il tourne sous le verrou : le fil de lecture attend, ce qui ne gêne pas puisque la lumière est coupée. Dans l'ordre :

1. Noir sur le fil réseau et sur chaque boîtier ; chaque boîtier note combien de trames il avait écrites (`cut_light`).
2. Attente d'au moins 120 ms (`DARK_BEFORE_STOP`), et jusqu'à ce que chaque boîtier ait écrit une trame entière après la coupure (`UsbOutput::has_gone_dark`), au plus 1,5 s (`DARK_WAIT_LIMIT`). Un boîtier qui a seulement raté une écriture ne compte pas comme éteint : il est rouvert et reçoit d'abord la lumière coupée.
3. Arrêt demandé à tous les fils de boîtiers ensemble, attente d'au plus 250 ms (`JOIN_WAIT`). Un fil encore en train d'ouvrir son boîtier finit dans un fil « softlight USB fermeture ».
4. Le fil réseau est lâché (`Output::drop`) : il envoie 3 paquets sACN « fin d'émission » qui portent le dernier look, lumière coupée puisque le noir est mis (`send_termination`).

À la fermeture, `Shell::on_exit` arrête d'abord le fil de lecture et l'attend, sans tenir le verrou (`PlaybackThread::stop` ; le fil relit la demande d'arrêt une fois le verrou pris, donc aucun tic ne suit la coupure). Puis, sous le verrou, `DesignApp::exit` arrête la sortie DMX et appelle `keep_changes_on_exit` : si la fermeture n'a pas été confirmée (⌘Q, fin de session), les changements vont dans la copie de secours ; si elle ne peut pas être écrite, l'erreur va dans `softlight-erreur.txt`. Les fils de fond sont des `threads::Worker` : à la fermeture, on leur demande de s'arrêter (les deux ensemble, `Interfaces::drop`), puis on attend chacun au plus 1 s ; un fil coincé dans un appel système (hub USB muet) est abandonné. Un lecteur vidéo tue son processus `ffmpeg` (`VideoPlayer::drop`), et son fil s'arrête quand le tuyau se ferme.

---

## 2. Le flux d'une image

### 2.1 `Shell::ui` (`shell.rs`) et `DesignApp::frame` (`main.rs`), étape par étape

Les étapes 1, 1 bis et 2, les fenêtres de sortie (16) et le travail différé de la fin se font dans `Shell::ui` ; les étapes 2 bis à 15 dans `DesignApp::frame`, sous le verrou ; la fin d'image (16 bis) dans `DesignApp::end_frame`.

| # | Étape | Où | À savoir |
|---|---|---|---|
| 1 | Début de l'image : l'heure egui est notée avec l'heure réelle (prise courte du verrou), moyenne des images/s, premier plan ou non | `tick.rs::begin_frame` ; `frame_pace::Standing::note` | C'est de là que l'horloge du show continue entre deux images (`DesignApp::clock`). Rend `fps_limit`. softlight est « au premier plan » quand une de ses fenêtres a le clavier (`frame_pace::in_front`). C'est aussi la première image qui met l'horloge du show en route (section 1.3) |
| 1 bis | Écrans et matériaux de l'utilisateur, **sans le verrou** pendant la lecture | `between_frames.rs::look_up` (`without_lock`) → `output_window::monitors` ; `media::scan_user_shaders` | Écrans : toutes les 3 s, ou tout de suite sur demande de l'inspecteur de sortie. Dossier `materiaux/` : chaque seconde. Pour chacun : une prise courte du verrou (est-ce le moment, et que sait-on déjà), la lecture verrou libre, une prise courte pour ranger le résultat (section 1.2) |
| 2 | Plafond d'images/s, **sans le verrou** : dort jusqu'à la tranche de l'image, sur un horaire fixe (une image qui arrive à moins d'1/8 de tranche près ne dort pas : la synchro verticale et le plafond ne s'additionnent plus) ; puis le verrou est pris et le chronométrage commence | `frame_pace.rs::Pacer::wait` (règle pure : `plan` ; le `Pacer` appartient à `Shell`) ; `perf.rs::Timings::begin` | Le fil de lecture peut faire un tic pendant ce sommeil. Chaque partie suivante est chronométrée (`Timings::lap`), fin dans `Timings::end` |
| 2 bis | Heure de l'image | `main.rs::frame` → `DesignApp::clock` | Jamais avant le dernier tic, qui a pu être fait par le fil de lecture |
| 3 | Touche de sûreté Ctrl+B (noir) ; taille de la fenêtre | `keys.rs::safety_shortcuts`, puis `dmx.set_blackout` ; `main_window.rs::fit_to_screen` | Ctrl+B est lu avant tout et consommé : marche pendant une saisie, une question ou la palette, et aucun champ ne la reçoit. Le noir est donné à la sortie DMX tout de suite, avant le reste de l'image. La fenêtre est ajustée à son écran aux premières images seulement |
| 4 | Scénario de capture | `capture.rs`, `capture/scenario.rs::apply_capture_step` | Seulement avec `SOFTLIGHT_APERCU` |
| 5 | Raccourcis de fichier | `files.rs::file_shortcuts` | Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Maj+S ; aussi pendant une saisie ; pas pendant une question, ni avec Alt (Ctrl+Alt+S enregistre une scène). En Live, ce qui ouvrirait un dialogue de fichier est refusé avec une ligne dans la barre d'état (`files.rs::opens_dialog`, `dialog_allowed`) ; Ctrl+S sur un show qui a son fichier marche |
| 6 | Fichiers déposés | `main.rs::import_dropped` | Pas pendant une question. `.softlight` : ouvrir ; `.svg` : surfaces (mode Édition) ; image ou vidéo : bibliothèque |
| 7 | (Écrans : déplacé à l'étape 1 bis) | — | — |
| 7 bis | Contrôleurs MIDI : ce qu'ils ont envoyé depuis le dernier tic | `midi/input.rs::Midi::input` | Contrôle à apprendre (`Show::midi_learn`) ou réglage piloté, avant que le show soit joué : le réglage compte tout de suite. 1024 messages au plus par tic, jamais d'attente |
| 8 | Reflet du patch, puis état de l'image | `real_types::sync`, puis `model/playback.rs::Show::update` | Le reflet n'est refait que si la révision du patch ou le nombre d'éléments a changé. Puis `live` → timeline de la scène → fondu → cues (la plus récente gagne) → ce qu'un contrôleur MIDI tient (`model/by_hand.rs`) → effets au tempo. Résultat : `show.output`. Ni master ni noir ici : ils s'appliquent à la sortie (dessin, DMX) |
| 9 | (Matériaux de l'utilisateur : déplacé à l'étape 1 bis) | — | — |
| 10 | Images des surfaces sur le GPU | `layers.rs::Layers::update` | Arrête les vidéos que personne ne demande ; libère les images du show précédent ; surfaces ; vignettes (onglet Médias seulement, une image sur 3) ; aperçu du média sélectionné. Une image qui ne bouge pas et dont rien n'a changé est gardée telle quelle (section 2.3) |
| 11 | Raccourcis, palette (Ctrl+K), aide (F1) | `keys.rs` (`DesignApp::shortcuts`), `palette.rs` | Rien ne réagit tant qu'une question est à l'écran (sauf Ctrl+B, étape 3) |
| 12 | Panneaux et vue centrale | `main.rs::draw_panels` | Barre du haut, barre d'état, colonnes, panneau du bas ; vue Canevas, Patch ou Interfaces ; dialogue d'ajout ; puis ce que les boutons ont demandé (fichier, interrupteur DMX, « Relancer le réseau »). Le moniteur DMX montre les trames calculées à l'image précédente |
| 13 | Actions de l'image | `main.rs::run` | Celles des raccourcis et de la palette ; pas pendant une question ; en Live, rien de ce qui change le plan |
| 14 | Fichier, puis demandes des vues | `files.rs::follow_files` ; `deferred.rs::collect_asked` | Fermeture demandée, question à l'écran, puis toutes les 2 s : état « modifié », copie de secours (préparée), titre de la fenêtre. Les dialogues demandés pendant l'image deviennent du travail différé, sauf en Live (refusés, la barre d'état le dit) |
| 15 | DMX : le tic de l'image, puis ce que montrent les contrôleurs MIDI | `tick.rs::send_dmx`, `midi/feedback.rs::Midi::feedback` | Voir 2.2. Les messages MIDI sont mis en file (seulement ce qui change, 30 par seconde et par contrôle). Noté dans `perf::TickLog`. Fin de `frame` : le verrou est relâché |
| 16 | Fenêtres de sortie, **sans le verrou pendant l'affichage** | `Shell::ui` → `output_window.rs::show_windows` → `DesignApp::draw_output` → `output_view.rs::draw_on_black` | Seulement bouton Vidéo allumé. Une fenêtre (viewport egui « immédiat », sur le même fil) par sortie envoyée sur un écran ou en fenêtre de test. Pour chacune : une prise courte du verrou pour savoir laquelle vient (`next_window`), puis egui appelle le dessin (prise courte : maillages des surfaces, Ctrl+B donné tout de suite à la sortie DMX, Échap), puis affiche la fenêtre, verrou libre. Affichage rapide quand softlight est au premier plan (0,4, 0,7 et 1,1 ms pour 1, 2 et 3 fenêtres de test ; deux sorties plein écran sur deux écrans 60 Hz : un seul rafraîchissement pour les deux, les attentes ne s'additionnent pas). En arrière-plan avec un pilote qui limite, ou sur une carte qui ne suit pas, chaque fenêtre peut attendre un rafraîchissement ou plus : le fil de lecture fait alors les tics |
| 16 bis | Fin d'image | `main.rs::end_frame` (prise courte du verrou) | Temps des sorties, temps de verrou de l'image (mesuré par `Shell::ui`), `Timings::end`, rapport de `SOFTLIGHT_PERF_LOG` |
| 17 | Travail différé, **sans le verrou**, puis prochaine image | `Shell::serve_deferred` → `deferred::serve` ; `request_repaint_after` | Dialogues de fichier (rattachés à la fenêtre principale), écriture du show ou de la copie de secours, suppression d'une copie de secours devenue inutile, lecture d'un GDTF ou d'un SVG ; chaque résultat est appliqué par une prise courte du verrou. Prochaine image dans 1/limite s ; sans limite, tout de suite |

Fenêtre cachée : le fil de lecture fait les étapes 8 (reflet et `Show::update`) et 15 ; `hidden_work` fait l'étape 14 sans dessin, puis le travail différé (section 1.3).

### 2.2 Du canevas au DMX (réseau et boîtiers USB)

```
model::Show.output (l'état de l'image)
│
├─ patch_bridge::sync_addresses     étiquette « U1.001 » de chaque projecteur du plan,
│                                   réécrite seulement si elle change
├─ patch_bridge::live_values        pour chaque Element dont fixture = Some(n) :
│     intensité → canal Dimmer (sans Dimmer, elle multiplie la couleur)
│     couleur (fixture_color ; en pixel mapping, pixel_map::fixture_color, la même que le plan) → R, G, B ;
│     le blanc commun va au canal W s'il existe. Gradateur ou blanc seuls : la luminosité de l'image. Roue
│     ou CMY : ne suit pas. Projecteur à cellules : cellule par cellule (patch_bridge/light.rs)
│     14 attributs (pan, tilt, roue, gobos, prisme, iris, frost, zoom, focus…) seulement si le
│     canevas les règle ; sinon la valeur de repos du mode (celle du GDTF). Le strobe n'est pas envoyé.
│     Ce qu'un mode peut recevoir (ATTRIBUTES, offered) est aussi ce que l'inspecteur montre.
├─ sl_show::render::render(patch, values, master du canevas)  → sl_engine::Frames
│     8 ou 16 bits ; master sur le Dimmer (ou sur les couleurs sans Dimmer) ; masque des intensités
├─ DesignApp.frames                 gardé pour le moniteur DMX (panels.rs)
├─ DmxOutput::set_blackout          le NOIR de la barre du haut → AtomicBool du fil réseau et de
│                                   chaque fil de boîtier
└─ DmxOutput::sync                  seulement sortie allumée, avec une copie des trames
      ├─ réseau : ouvert à la première destination réseau, rouvert si la carte change ; après un
      │  échec, attend « Relancer le réseau » ou une autre carte (pas d'essai à chaque image)
      ├─ destination réseau retirée : encore 500 ms (FADE_FOR) du look lumière coupée, sous un
      │  numéro d'univers de réserve (with_fading)
      ├─ directed : Art-Net « en diffusion » (255.255.255.255) part à l'adresse de diffusion de
      │  la carte choisie (2.255.255.255 pour 2.0.0.1/8), car macOS peut sinon passer par le Wi-Fi
      ├─ Arc<Frames> : une seule copie, partagée par le fil réseau et tous les boîtiers
      ├─ fil réseau : set_shared_frames, puis set_routes seulement si les routes ont changé
      └─ sync_usb : apply_usb_routes si les destinations USB ont changé (une PortMap par
         boîtier, port_maps) ; follow_closing ; start_boxes ; set_frames sur chaque boîtier
                          │
                          ▼  fil « softlight DMX », 44 fois/s (sl_engine::output::run)
   lit trames, routes, noir ; pour chaque route (4096 au plus) :
     niveaux de l'univers ; noir d'urgence : intensités à 0, positions gardées ;
     univers sans niveaux : tout à 0
     → write_art_dmx ou write_sacn_dmx dans des tampons faits une fois
     → un numéro de séquence par protocole, avancé une fois par trame, jamais remis à 1
     → UdpSocket::send_to : node:6454, diffusion, 239.255.x.y:5568 (multicast sACN) ou unicast
     → compteurs : trames, paquets, erreurs, en retard, sautées (jamais de rafale de rattrapage)
                          │
                          ▼  un fil « softlight USB … » par boîtier (sl_engine::usb_output::run),
                             au rythme de son pilote (Driver::period)
   lit trames, PortMap, noir ; pour chaque sortie routée du boîtier :
     niveaux de l'univers ; noir : intensités à 0 ; univers sans niveaux : tout à 0
     sortie qui perd son univers alors que le boîtier en garde d'autres : 2 trames
     (DARK_WRITES) du look lumière coupée, puis plus rien
     → Driver::send(sortie, trame) : le module de la famille dans sl-usbdmx
     → erreur ou panique du pilote : boîtier fermé, Waiting(raison), rouvert 1 s plus tard
       (3 s après 10 échecs de suite) ; boîtier non pris en charge : jamais réessayé
```

Un boîtier qui perd sa dernière destination, ou change de protocole, passe dans `DmxOutput.closing` : il reçoit la lumière coupée, puis son fil s'arrête. Si le même boîtier est demandé avec un autre protocole, le nouveau fil attend dans `DmxOutput.starting` que l'ancien ait lâché le boîtier (sinon l'ouverture échouerait en accusant un autre logiciel).

### 2.3 Du média à l'écran (images)

```
Média de la bibliothèque + réglages de la surface (show.output)
│
├─ layers.rs (draw_surface)     sur le GPU, pour chaque surface visible :
│     passe média (shader ISF, ou image/vidéo de assets.rs copiée dans une texture)
│     → effets dans l'ordre (ISF avec inputImage, dosage « mix »)
│     → correction de couleur et cadrage de l'image (shader interne)
│     → texture « picture », donnée à egui par sa vue ordinaire (format Rgba8Unorm :
│       les valeurs telles que les shaders les écrivent, ce qu'egui attend)
│     → copie 256×144 relue une image plus tard, publiée dans pixel_map::Sampled : couleur sous un
│       projecteur (pixel mapping), pour le plan et pour le DMX
├─ canvas.rs + surface_draw.rs  maillage de la surface (perspective, grille fine, découpes,
│                               bords adoucis) texturé avec la picture, sur le plan
├─ output_view.rs               la zone d'une sortie : même maillage (une surface sans image y est
│                               noire), puis rotation, miroirs, fondu de bord, luminosité, ou mire
└─ output_window.rs             seulement bouton Vidéo allumé : une fenêtre plein écran sans bord
                                par sortie envoyée sur un écran, ouverte sans prendre le clavier ;
                                jamais sur un écran inaccessible (macOS) ; Échap la ramène en
                                aperçu, sauf en Live
```

- **Images gardées.** Chaque passe est une fonction pure de ses entrées et, pour certains shaders, de l'horloge. Une surface est « fixe » quand aucune de ses passes ne lit l'horloge : son média est une image (pas une vidéo) ou un shader qui n'écrit aucun des noms du temps (`TIME`, `TIMEDELTA`, `FRAMEINDEX`, `DATE`, `BEAT`, `BPM`, ni le bloc `sl` : `isf::reads_clock`, sur des mots entiers, décidé une fois dans `Shader::parse` ; dans le doute, un shader compte comme animé ; un flux live compte toujours comme animé, quel que soit son code, qu'il soit le média de la surface ou rangé parmi ses effets), et chacun de ses effets aussi. Un réglage animé par une timeline ou un effet au tempo ne rend pas la surface « animée » : il change son empreinte d'un tic à l'autre, et elle est redessinée pour cela. `still::surface_fingerprint` réduit alors tout ce dont l'image dépend à une empreinte (un hachage de 64 bits) : taille de calcul ; média (chemin, taille et version de l'image décodée, ou origine, version et date du shader) et ses réglages ; chaque effet dans l'ordre avec ses réglages et son dosage ; cadrage et correction de couleur ; les shaders internes. Si l'empreinte est celle de l'image déjà dans `chain.picture` (`SurfaceChain::kept`), `draw_surface` n'enregistre rien : `drawn` reste vrai, la texture egui et les couleurs relues (`samples`) restent. L'empreinte désigne le contenu, pas le numéro de la surface : après une suppression ou un échange, une image n'est gardée que là où la même serait dessinée.
- Une image n'est retenue (`still::kept_after_draw`) que si toutes ses passes ont eu de la place dans l'image (`Programs::ran_out`) et qu'une copie de relecture a bien été lancée (l'anneau peut être plein) : sinon elle est redessinée à l'image suivante. `after_submit` continue de récupérer les copies en route pour les surfaces gardées ; chaque copie porte le numéro de son image (`ReadBack::serial`), et une copie plus ancienne ne remplace jamais une plus récente. Une copie perdue fait redessiner la surface.
- Rien n'est gardé, et tout est redessiné au retour : surface cachée, masque, sans média, média impossible à dessiner, image pas encore décodée ; chaîne refaite par `fit_chains` (qualité changée, nouvelle surface) ; `release` après `forget_show`.
- Vignettes et aperçu : même règle (`still::whole_fingerprint`). Un effet y est montré sur l'arc-en-ciel, qui suit le tempo : il est donc toujours redessiné. La vignette d'une vidéo est à part (`still::thumbnail_fingerprint`) : une seule image de la vidéo, la première qui arrive ; son empreinte est le chemin du fichier, rien d'autre. Le disque n'est jamais lu pour une vignette : la vignette reste cette image tant que le show est ouvert, même si le fichier est remplacé (comme une image remplacée sur le disque, qui n'est pas relue non plus). Tant qu'aucune image n'est arrivée, la vignette redemande la vidéo à chaque passage, et aussi entre deux passages (`Gpu::keep_videos_coming` : sur un ordinateur lent, deux passages peuvent être plus espacés que la pause après laquelle une vidéo que personne ne demande est arrêtée ; sans cela elle serait relancée à chaque passage sans jamais donner d'image) ; ensuite elle ne la demande plus, et `Assets::retire_idle` arrête son lecteur au bout de 2 s si ni une surface ni l'aperçu ne la jouent. Une vidéo illisible (`Assets::video_failed` : `ffmpeg` absent, pas démarré, ou arrêté sur une erreur) n'est plus demandée non plus (`Thumb::failed_at`, règle pure `still::asks_video`) : son lecteur en échec est donc oublié comme les autres, aucun passage ne travaille pour elle, et elle est réessayée une fois toutes les 10 s (`still::VIDEO_RETRY_EVERY`) tant que l'onglet est ouvert ; un fichier qui a fini d'être copié finit ainsi par avoir sa vignette. L'aperçu et les surfaces jouent les vidéos comme avant. La pause avant l'arrêt d'un lecteur que personne ne demande est de 2 s, ou de 3 images quand les images sont plus espacées (`assets::idle_limit`) : avec plus de 2 s entre deux images, une vidéo jouée était arrêtée et relancée à chaque image et ne montrait jamais rien.
- Pixel mapping : `Layers::update` publie les petites copies (`Sampled::publish`, recopiées seulement quand une nouvelle est revenue). Le plan (`canvas_draw.rs`) et le DMX (`patch_bridge/light.rs`) demandent la couleur à la même fonction (`pixel_map::color_at`), aux mêmes points (`cell_point`). Le fil de lecture les lit aussi, sous le verrou : c'est de la mémoire ordinaire, jamais la carte graphique. Fenêtre non dessinée (réduite) : rien de neuf n'est publié, les couleurs restent celles de la dernière image. `forget_show` les vide tout de suite.
- Changement de show : `Layers::forget_show` cache tout de suite les images du show précédent ; à l'`update` suivant, les textures données à egui sont libérées. Les shaders compilés sont gardés. `replace_show` remet aussi `Assets` à neuf, ce qui arrête les lecteurs vidéo.
- Erreurs du GPU : un shader que le GPU refuse donne un message et une cible noire (`catch_gpu_errors` : portées OutOfMemory, Internal, Validation) ; une panique de naga devient un message (`compile_safely`) ; une erreur qu'aucune portée n'a prise est notée (terminal et `softlight-erreur.txt`, `error_report::note`) au lieu d'arrêter le programme (`report_uncaught_errors`, posé une fois dans `Gpu::new`).

### 2.4 Ce qui se refait à chaque image (repères pour l'audit de performance)

- `Show::update` copie l'état `live` entier (une `BTreeMap`) et en garde une seconde copie (`base_output`). À chaque tic : une fois par image, et toutes les 20 ms par le fil de lecture quand la fenêtre est cachée, lente ou retenue (dialogue de fichier, affichage d'une fenêtre de sortie).
- `Layers::update` : par surface visible **qui bouge ou qui vient de changer**, 3 passes + 1 par effet (média, effets, correction, réduction 256×144) et une copie vers un tampon de relecture. Relire et publier une copie (147 456 octets) : 4 à 6 µs sur le fil de la fenêtre, mesuré sans fenêtre sur une RTX 3070 (`layers/sample_tests.rs`). Une surface fixe dont rien n'a changé ne coûte que le calcul de son empreinte (ses réglages lus dans `show.output`, quelques centaines de nombres hachés, aucune allocation) : aucune passe (section 2.3). Une image sur 3, et seulement onglet Médias ouvert : 2 passes par entrée de la bibliothèque qui bouge (matériau qui suit le tempo, effet) ; rien pour une image, un matériau fixe ou une vidéo dont la vignette est faite. L'aperçu du média sélectionné : à chaque image s'il bouge (vidéo comprise), une fois sinon. Chaque passe crée son bind group (`gpu_programs.rs`, `Programs::record`). Au-delà de 512 passes dans une image (`MAX_PASSES`), la cible reste noire.
- Toute la fenêtre est redessinée à chaque image, même quand rien ne bouge. Pour la carte graphique, le coût est surtout le nombre de couches de pixels : la fenêtre est effacée dans la couleur des panneaux (`shell.rs`, `Shell::clear_color`), si bien que les panneaux n'ont pas de fond à eux (`panel_frame`) et que le canevas ne repeint pas le sien (`canvas_draw::draw_background`). Sur la carte logicielle (WARP), un show vide est passé de 244 à 125 ms par image grâce à ces deux couches en moins. Une fenêtre de sortie ne peint pas non plus son fond : eframe 0.36 efface en noir une fenêtre « immédiate » (il ne demande la couleur d'effacement que pour la fenêtre principale), `output_window::cleared_black` le dit et `output_view::draw_on_black` dessine sans fond ; l'aperçu de l'inspecteur garde son fond noir (`output_view::draw`). Sur cette carte logicielle, softlight démarre allégé (`gpu_choice::start_settings` : qualité « Légère », plafond 30).
- Le canevas, chaque fenêtre de sortie et l'aperçu de l'inspecteur de sortie refont le maillage de chaque surface visible (`surface_draw::surface_mesh`, `fine_mesh.rs`).
- Le plan : la légende compte à chaque image ce qui dépasse du plateau (`canvas/view.rs::outside_stage`, sans allouer) ; « Tout voir » et le zoom minimum parcourent projecteurs, surfaces et sorties seulement quand on cadre ou que le zoom change. La grille ne dessine que les lignes visibles (2000 au plus).
- Les onglets Lyres et Fixes retrouvent leurs modèles à chaque image (`fixture_models.rs`, un parcours des projecteurs de l'onglet). Le reflet du patch (`real_types::sync`) n'est refait que quand le patch ou le nombre d'éléments change.
- `send_dmx` : `sync_addresses` formate un texte par projecteur lié ; `live_values` cherche chaque projecteur du plan dans le patch par parcours de liste (`Patch::fixture`) ; `render` recalcule tous les univers (`Values::get_cell` copie sa clé, ce qui alloue pour un attribut `Other`). En pixel mapping, une valeur par pixel et par couleur : 200 barres de 32 pixels, cas extrême, prennent 3 ms par tic (4,6 ms sous des surfaces à grille fine), 0,5 ms sans pixel mapping (mesuré le 25 novembre 2026, optimisé). Le plan échantillonne autant de points à chaque image. Sortie allumée : les trames sont copiées une fois (`frames.clone()`), la liste des routes réseau aussi (`with_fading`), et un `Arc<Frames>` est alloué.
- `draw_panels` : les listes des fils de fond sont lues en clonant un `Arc`, sans copie des listes. `DmxOutput::usb_lines` construit une liste seulement quand la vue Interfaces est affichée. Les débits sont recalculés une fois par seconde.
- Vue Patch affichée : la liste des projecteurs est copiée à chaque image (`patch_view.rs::table`). Moniteur DMX affiché : un tableau de 512 valeurs est construit à chaque image (`panels.rs::universe_values`).
- Dans le fil réseau : pour chaque route, l'univers est cherché dans la liste (`Frames::universe`). Aucune allocation dans la boucle ; seul l'arrêt fait une liste, une fois.
- Dans chaque fil de boîtier : même recherche ; pas d'allocation pendant l'envoi d'après l'en-tête de `usb_output.rs` (trame coupée écrite dans un tampon fait une fois) ; allocation seulement quand l'état change.

---

## 3. Fichier par fichier

### 3.1 `crates/sl-dmx` : paquets DMX, sans réseau

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | Point d'entrée. Réexporte `DmxFrame`, `DMX_SLOTS`, `DMX_SLOT_COUNT`, `ChannelOutOfRange`, `TooManySlots`. Rien ne touche au réseau : on construit et on relit des paquets. Les lecteurs de paquets DMX (`parse_art_dmx`, `parse_sacn_dmx`) ne servent qu'aux tests et aux essais : softlight envoie du DMX, il n'en reçoit pas. | — |
| `universe.rs` | `DmxFrame` : 512 valeurs. `get`, `set`, `with` (copie modifiée) refusent un canal hors de 1 à 512 (`ChannelOutOfRange`) ; `from_leading_slots` (`TooManySlots`) ; `blackout()` : trame entièrement à 0 ; `slots()` : les 512 valeurs. | Partout où il y a des niveaux : `sl-engine`, pilotes de `sl-usbdmx`, `sl-show/src/render.rs`, moniteur DMX (`panels.rs`). |
| `artnet.rs` | ArtDmx : écriture stricte (`write_art_dmx`, toujours 512 canaux, version 14), lecture tolérante (`parse_art_dmx`). `PortAddress` (15 bits : Net, Sub-Net, Universe), `Sequence` (1 à 255, `FIRST`), `ARTNET_PORT` = 6454. | Fil réseau à chaque trame ; `sl-store/src/routes.rs` et `dmx_routes.rs` pour les numéros Art-Net. |
| `artpoll.rs` | Découverte : `write_art_poll`, `parse_art_poll_reply` → `NodeInfo` (IP, noms, état, univers de sortie). | `discovery.rs` (toutes les 3 s) ; `apps/sl-test/src/discover.rs`. |
| `sacn.rs` | sACN E1.31 : `write_sacn_dmx`, `parse_sacn_dmx`, `SacnUniverse` (1 à 63 999, groupe multicast 239.255.x.y), `SacnSource` (identifiant, nom, priorité jusqu'à 200), `PacketOptions` (aperçu, fin d'émission). `SACN_PORT` = 5568. | Fil réseau à chaque trame ; `dmx_output.rs` crée la source à chaque ouverture du réseau. |

### 3.2 `crates/sl-usbdmx` : les boîtiers DMX USB

Reconnaître un boîtier par son identité USB, lister ce qui est branché, l'ouvrir et lui envoyer des trames avec le protocole de sa famille. Un module par famille, si bien qu'une famille s'ajoute sans toucher au moteur. Les octets viennent du code d'OLA et de QLC+ et des documents des fabricants, cités dans chaque module. Rien n'a encore été essayé sur un vrai boîtier (`docs/etape-1.md`). Un boîtier qu'une licence verrouille (Nicolaudie : Sunlite, Daslight…) est reconnu et listé, jamais piloté.

Crate en cours de modification dans une copie au moment de la lecture : ce tableau donne les rôles, pas les détails.

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | Liste des modules. Réexporte `Driver`, `UsbError`, `Family`, `Recognised`, `recognise`, `BoxId`, `Access`, `FoundBox`, `Listing`, `list`. `open(id, family)` : trouve le boîtier branché et l'ouvre avec le module de sa famille (Nicolaudie : `Unsupported`). | `open` : le fil de chaque boîtier, à chaque ouverture et réouverture (`Opener` fait par `dmx_output.rs`) ; `sl-test usb-chenillard`. |
| `driver.rs` | Le trait `Driver` : `send(sortie, trame)` sans allocation, `period` (à quel rythme le boîtier veut ses trames), `ports` (nombre de sorties). `UsbError` : `Absent`, `NoAccess`, `Io`, `Unsupported`, avec des textes en français montrés tels quels. | Le fil du boîtier (`usb_output.rs`) ; les états affichés (`interfaces_view.rs`, `dmx_routes.rs`). |
| `identity.rs` | `BoxId` : numéros USB du fabricant et du produit, et numéro de série. C'est ce qu'un show garde, jamais le port COM ni la prise USB. `label()` : « USB 0403:6001 · n° … ». | Destinations USB (`UsbRoute`), fichier (`usb_routes`), interface, nom du fil. |
| `family.rs` | `Family`, une par protocole : `key()` (écrite dans les shows, à ne jamais changer), `from_key`, `label`, `supported`. `recognise` : la famille d'après les numéros USB, et d'après les noms quand les numéros sont partagés par d'autres appareils. Un adaptateur FTDI nu ne dit pas ce qu'il est : deux protocoles possibles (`alternatives`), l'utilisateur choisit. | `list.rs` ; `sl-store` (`from_key`) ; menus de la vue Interfaces. |
| `list.rs` | `list()` : les appareils USB branchés, boîtiers reconnus d'abord (`FoundBox`), les autres seulement comptés. `Access` : prêt, bloqué (ce qu'il faut faire : pilote, réglage, Zadig) ou non pris en charge. Ne fait que lister : n'ouvre rien, n'envoie rien. | Fil « softlight interfaces », toutes les 3 s ; `sl-test usb`. |
| `serial.rs` | Ports série des boîtiers (ports COM virtuels FTDI, ports USB CDC ; `/dev/cu.*` sur macOS) : retrouver le port d'un boîtier par son identité à chaque ouverture, l'ouvrir comme le boîtier l'attend, expliquer pourquoi un boîtier branché n'a pas de port. | Familles sur port série ; `list.rs`. |
| `hid.rs` | Boîtiers HID : le pilote du système suffit, rien à installer. | `velleman.rs`, `nodle.rs`. |
| `raw_usb.rs` | Accès USB direct (`nusb`) pour les boîtiers sans pilote du système. Sous Windows, il faut WinUSB installé une fois avec Zadig (`ZADIG_HINT`) ; sur macOS, rien. | `udmx.rs`, `dmxcreator.rs`, `showjockey.rs`, `enttec.rs` (Eurolite PRO sans port COM) ; `list.rs`, `lib.rs`. |
| `pro.rs` | Les octets du protocole ENTTEC Pro, sans entrée/sortie. | `enttec.rs`. |
| `enttec.rs` | Famille `Pro` : ENTTEC DMX USB Pro et Pro Mk2 (premier univers), DMXIS, DMXking ultraDMX, Eurolite USB-DMX512 PRO. | `lib.rs::open`. |
| `open_dmx.rs` | Famille `OpenDmx` : puce FTDI que l'ordinateur pilote trame par trame (ENTTEC Open DMX, câbles génériques). | `lib.rs::open`. |
| `udmx.rs` | Famille `Udmx` : Anyma uDMX et copies, AVLdiy D512. | `lib.rs::open`. |
| `velleman.rs` | Famille `Velleman` : K8062 / VM116. | `lib.rs::open`. |
| `nodle.rs` | Famille `Nodle` : Nodle U1 et R4S, FX5, Digital Enlightenment. | `lib.rs::open`. |
| `dmxcreator.rs` | Famille `DmxCreator` : DMXCreator 512 Basic. | `lib.rs::open`. |
| `showjockey.rs` | Famille `ShowJockey` : SJ-DMX-U1. | `lib.rs::open`. |
| `dmx4all.rs` | Famille `Dmx4All` : NanoDMX, USB-DMX STAGE-PROFI. | `lib.rs::open`. |

### 3.3 `crates/sl-engine` : les fils de sortie DMX

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | Réexporte `Frames`, `UniverseFrame`, `ChannelMask`, `Output`, `StatsSnapshot`, `DEFAULT_RATE_HZ`, `Route`, `Target`, `UsbRoute`, `UsbOutput`, `UsbStart`, `UsbState`, `Opener`, `PortMap`, `MAX_PORTS`, et de `sl-usbdmx` : `BoxId`, `Family`, `UsbError`. | — |
| `frames.rs` | Ce qui part : `Frames` (liste d'univers), `UniverseFrame` (niveaux + masque des canaux d'intensité), `blacked_out_into` (copie avec les intensités à 0, sans allocation). | Produit par `sl-show/src/render.rs` ; lu par le fil réseau, les fils de boîtiers, le moniteur DMX et `dmx_output.rs` (destinations retirées). |
| `routes.rs` | Où va un univers. Réseau : `Route { universe, target }`, `Target::ArtNet { node, port }` ou `Target::Sacn { universe, unicast }`, `socket_address()`. USB : `UsbRoute { universe, device: BoxId, family, port }`, un univers vers une sortie d'un boîtier retrouvé par son identité. | `sl-show/src/outputs.rs`, `sl-store/src/routes.rs`, `dmx_routes.rs`, `dmx_output.rs`. |
| `output.rs` | Le fil réseau. `Output::start` ouvre la socket (`open_socket` : liée à la carte choisie, port 6454 sinon un autre, diffusion autorisée, multicast TTL 8, multicast par la carte choisie s'il y en a une) et lance « softlight DMX ». `set_frames`, `set_shared_frames` (trames partagées avec les boîtiers), `set_routes` (ArcSwap), `set_blackout` (atomique), `stats`, `is_running`. `send_frame` construit et envoie une trame sans allouer (`PacketSink` permet aux tests d'enregistrer les paquets) ; `FrameState` garde un numéro de séquence par protocole, jamais remis à 1, même quand les routes changent (un récepteur sACN strict figerait l'univers). `MAX_ROUTES` = 4096. Trames en retard comptées, trames manquées sautées. À l'arrêt, `send_termination` : 3 paquets sACN « fin d'émission » qui suivent le noir. `AliveGuard` (partagé avec `usb_output.rs`) : le fil est marqué arrêté même s'il panique. | `dmx_output.rs` (ouvrir, chaque image, arrêter) ; `apps/sl-test`. |
| `usb_output.rs` | Un fil par boîtier. `UsbOutput::start(nom, Opener, UsbStart)` : `UsbStart` donne trames, sorties (`PortMap`) et noir dès la première trame, si bien que le fil n'envoie jamais une trame à 0 ni une trame allumée pendant le noir. `set_frames`, `set_ports`, `set_blackout`, `state` (`UsbState` : `Opening`, `Sending`, `Waiting(UsbError)`, `Stopped`), `is_running`, `is_waiting`, `is_finished`, `frames_sent`, `failures`, `is_unreachable`, `has_gone_dark(mark)`, `request_stop`. Ouverture et écriture sous `catch_unwind`. Réessais : `RETRY_EVERY` (1 s), trois fois moins souvent après `QUICK_RETRIES` (10) échecs de suite ; `Unsupported` jamais réessayé ; pendant les réessais, la dernière raison reste affichée. Sortie qui perd son univers : `DARK_WRITES` (2) trames lumière coupée. `MAX_PORTS` = 4 sorties par boîtier. | `dmx_output.rs` ; `apps/sl-test/src/usb.rs`. |

### 3.4 `crates/sl-show` : le modèle du patch

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | Réexports. Modèle sans interface ni entrée/sortie. | — |
| `fixture_type.rs` | `Attribute` (familles GDTF + `Other(String)`), `is_intensity` ; `Resolution` (8 ou 16 bits) ; `Channel` (décalage, résolution, `Home` = valeur de repos exacte sur 16 bits, `cell` : 0 pour tout le projecteur, 1 à N pour ses pixels, `MAX_CELLS` = 512) ; `Mode` (`footprint`, `channel`, `cells`, `check` : tient dans 512 canaux sans chevauchement, pas de pixel au-delà de 512, `ModeError`) ; `FixtureType` ; `mode()` et `pixel_mode()` pour construire un mode. | Partout : GDTF, fichier, rendu, application. |
| `builtin.rs` | 10 types intégrés : Gradateur (8 ou 16 bits), LED RGB, LED RGBW (2 modes), Lyre basique, et 6 barres LED (8, 16 ou 32 pixels, RGB ou RGBW, 4 modes chacune : `led_bar`). Constantes `DIMMER`, `RGB`, `RGBW`, `MOVING_HEAD`, `LED_BAR_RGB_8`… = index dans la liste. | `Show::new` ; `add_fixtures.rs` (propose ceux qu'un show plus ancien n'a pas) ; tests. |
| `patch.rs` | `FixtureId`, `Address` (univers à partir de 1, canal 1 à 512), `Position` (mètres), `Fixture`, `Patch { types, fixtures }`, `PatchError` (messages en français, dont `TooManyRoutes`, `BadUsbRoute`, `BrokenMode`). `check` (le projecteur tient dans l'univers, sans chevauchement), `first_free`, `fixture` (parcours de liste). | Commandes ; relecture du fichier (`sl-store/src/read.rs`) ; `add_fixtures.rs`, `patch_view.rs`, `patch_bridge.rs`. |
| `command.rs` | `Command` : toutes les modifications acceptées (ajouter, retirer, rétablir un projecteur ; adresse, nom, position, valeur, master, type, destinations ; `Batch` tout ou rien). `execute` renvoie la commande inverse, qui sert à annuler. `AddType` refuse un mode cassé ; `SetOutputs` passe par `OutputSettings::check`. | `Show::apply`, `undo`, `redo`. |
| `show.rs` | `Show` : patch, valeurs, master, destinations, historique (500 pas), geste en cours (un glissé = un pas), `revision` (compteur unique pour tout le programme). `ShowData` : ce qu'un fichier contient. `frames()` : seulement dans les tests. | Application : `DesignApp.patch` ; `session.rs` compare `revision` pour savoir si le show a changé. |
| `render.rs` | `Values` (valeurs 0..1 par projecteur, cellule et attribut ; `get` et `set` = cellule 0, tout le projecteur ; `get_cell`, `set_cell`), `unit`, `render(patch, values, master)` → `Frames` : 8 ou 16 bits, un pixel sans valeur à lui prend celle du projecteur, master sur le Dimmer (ou sur les couleurs sans Dimmer), masque des intensités. | `patch_bridge::frames`, à chaque image (fil de l'interface). |
| `outputs.rs` | `OutputSettings` DMX : carte réseau (`interface`), destinations réseau (`routes`), destinations USB (`usb`) ; `routes_of`, `usb_of` ; `check` : 4096 destinations au plus en tout, une destination USB sur un vrai univers et une sortie possible (< `MAX_PORTS`). Différent de `outputs::OutputSettings` de l'application (calage vidéo). | `dmx_routes.rs` (modifié par `Command::SetOutputs`), `dmx_output.rs`, `sl-store/src/routes.rs`. |

### 3.5 `crates/sl-gdtf` : lecture GDTF tolérante

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | `read_file`, `read_bytes` : limites de taille (fichier 256 Mo, description 16 Mo), archive zip → `description.xml`, marque BOM retirée. `GdtfError` (messages en français). Les tests lisent les fichiers de `spikes/gdtf-import/` s'ils sont là. | `add_fixtures.rs` (bouton « Fichier GDTF… ») ; `sl-test lire-gdtf`. |
| `description.rs` | Lit `description.xml` : nom, fabricant, modes, canaux (8 ou 16 bits), valeur de repos (fonction initiale). Avertissements au lieu de refus : DMXBreak pas encore géré, canal ou pixel au-delà de 512, pixel sans adresse, attributs répétés. Un mode à cellules répétées (pixels d'une barre, têtes d'une multi-têtes) donne les canaux de tout le projecteur, puis ceux de chaque cellule. Un mode sans canal DMX ou refusé par `Mode::check` n'est pas proposé, avec un avertissement : ainsi aucun type importé ne rend le show impossible à rouvrir. | `lib.rs`. |
| `geometry.rs` | L'arbre des géométries, pour ce que le DMX en demande : les `GeometryReference` d'un mode (celles sous sa géométrie racine, dans l'ordre du fichier ; 512 au plus), leurs `Break` (adresse de départ de la cellule), et la géométrie répétée à laquelle appartient un canal. `dmx_address` : « 5 » ou « 2.5 ». | `description.rs`. |
| `cells.rs` | `Cells` : rassemble les canaux d'un mode pendant sa lecture, ceux du projecteur et ceux de chaque cellule placée par sa référence (canal « Overwrite » : le dernier `Break` ; sinon celui du même `DMXBreak`). Une cellule qui dépasse le canal 512 part en entier. Compte ce qui est laissé de côté, pour les avertissements. | `description.rs`. |
| `attributes.rs` | Nom d'attribut GDTF → `sl_show::Attribute` ; nom inconnu → `Other(nom)`. | `description.rs`. |

### 3.6 `crates/sl-store` : le fichier de show

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | `ShowFile { data, parts }`, `SCHEMA_VERSION` = 3, `USB_ROUTES_SINCE` = 2, `CELLS_SINCE` = 3, `APPLICATION_ID` (« SLSH »), `StoreError`, `save`, `load`. Les tests listent les modifications à la main qui doivent être refusées, et ouvrent des shows de formats 1 et 2 (un show de format 2 envoie exactement les mêmes trames). | `apps/softlight/src/session.rs` (enregistrer, ouvrir, copie de secours). |
| `file.rs` | Enregistrement atomique : fichier temporaire à côté, `synchronous = FULL`, `fullfsync` (macOS : vide aussi le cache du disque), fermeture, renommage (10 essais espacés de 50 ms si un antivirus tient le fichier) ; le temporaire est nettoyé en cas d'échec. | `save`. |
| `write.rs` | `SCHEMA` (création des tables, `usb_routes` comprise) et écriture complète en une transaction. | `save`. |
| `read.rs` | Ouverture en lecture seule ; vérifie l'identité et la version ; relit et valide tout (numérotation sans trou, modes par `Mode::check`, règles du patch). | `load`. |
| `routes.rs` | Tables `routes` et `usb_routes` ⇄ `OutputSettings` ; la carte réseau est dans `meta`. `usb_routes` n'est lue qu'à partir du format 2. Tout est revérifié par `OutputSettings::check`. | `write.rs`, `read.rs`. |
| `names.rs` | Noms texte stables des attributs (`"dimmer"`, …, `"autre:<nom GDTF>"`), dans les deux sens. | `write.rs`, `read.rs`. |

### 3.6 bis `crates/sl-hap` : lecture des vidéos HAP

Lit une vidéo HAP (le format des logiciels de live) sans ffmpeg : le fichier `.mov` (ou `.mp4`), l'index de ses images, puis chaque image, rendue sous la forme que la carte graphique prend telle quelle (textures BC1, BC3, BC4, BC7), ou en pixels RGBA pour une carte qui ne les connaît pas. Rust pur, sans `unsafe`, sans lien avec la carte graphique. **Personne ne s'en sert encore** : le lecteur vidéo (lot D) l'appellera depuis son propre fil, jamais sous le verrou (ouvrir et lire attendent le disque). L'en-tête de `lib.rs` donne l'exemple d'emploi, les formats wgpu, le calcul que le shader doit faire pour le HAP Q et les limites.

- Formats lus : HAP (`Hap1`), HAP Alpha (`Hap5`), HAP Q (`HapY`), HAP Q Alpha (`HapM`), HAP Alpha seule (`HapA`), HAP R (`Hap7`). HAP HDR (`HapH`) est refusé par son nom (ffmpeg 9 ne le lit pas non plus, ni le HAP R). Tout autre fichier donne une erreur dont `HapError::wants_ffmpeg` est vrai : le lecteur le donne à ffmpeg. Pareil pour un fichier HAP rangé d'une façon que la crate ne suit pas et que ffmpeg peut lire : index compressé (`cmov`), MP4 en fragments (`mvex`), table de tailles compacte (`stz2`) ; l'erreur le dit.
- Un fichier coupé (copie ou enregistrement interrompu, index au début) joue jusqu'à la coupure, et `VideoInfo::missing_frames` compte les images perdues, à dire à l'utilisateur. Il est refusé seulement s'il ne reste aucune image entière.
- Une liste de montage (`elst`) qui change la vidéo (début décalé ou retardé, vitesse, plusieurs morceaux) n'est pas appliquée : toute la piste est jouée, et `VideoInfo::edit_list_ignored` le dit. Une liste qui raccourcit seulement la fin n'est ni appliquée ni remarquée.
- Une image sans durée prend la moyenne des autres (1 tic si aucune n'en a une) : chaque image est montrée à son tour. Une image abîmée, ou de taille 0 (sautée à l'enregistrement), échoue seule : le lecteur garde l'image d'avant (`Frame::is_empty`, aucune texture à envoyer).
- Le calcul du processeur, mesuré en release sur le PC avec des images fabriquées (`tests/bench.rs`), disque et envoi à la carte non compris : pour les textures, moins de 1 ms par image Full HD et 1 à 2 ms par image 4K ; pour les pixels RGBA (voie de secours), 2 à 10 ms en Full HD et 12 à 35 ms en 4K, le HAP Q étant le plus long.
- Un fichier abîmé ou piégé donne une erreur en français, jamais une panique ni une grosse réservation de mémoire : tailles et nombres sont bornés (constantes de `lib.rs` : 8192 pixels de côté, 1 048 576 images, 128 Mo par image, 64 Mo d'index… ; échelle de temps d'au plus un milliard par seconde). La rotation de la piste n'est pas suivie.

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `lib.rs` | Mode d'emploi (exemple vérifié par les tests), limites (`MAX_DIMENSION`, `MAX_FRAMES`, `MAX_FRAME_BYTES`, `MAX_INDEX_BYTES`, `MAX_ATOMS`, `MAX_CHUNKS`), réexports. | — |
| `reader.rs` | `HapReader` : `open` (ou `new` sur tout ce qui se lit et se déplace), `info` (`VideoInfo` : format, taille, nombre d'images, durée, `missing_frames`, `edit_list_ignored` ; `frame_rate` est une moyenne, pour l'afficher seulement), `index`, `read_frame`, `read_frame_into` (réutilise les tampons), `read_packet` (octets d'une image, à décoder ailleurs). Un accès = un déplacement et une lecture. | Le futur lecteur vidéo, une fois par vidéo ouverte et une fois par image montrée. |
| `atoms.rs` | Les éléments (« atoms ») d'un fichier QuickTime : parcours du fichier sans lire les images jusqu'à l'index (`moov`), lu en entier ; parcours en mémoire, chaque taille vérifiée contre celle du parent, nombre total borné. | `reader.rs`, `container.rs`, à l'ouverture. |
| `container.rs` | Trouve la première piste HAP : format, taille de l'image, échelle de temps, tables. Une autre piste (son, H.264) est seulement regardée : ses défauts ne comptent pas, sauf un index démesuré. Reconnaît les index compressés et les fichiers en fragments. | `reader.rs`, à l'ouverture. |
| `edit_list.rs` | Dit si une liste de montage changerait ce qu'on voit. | `container.rs`, à l'ouverture. |
| `index.rs` | `FrameIndex` : où est chaque image dans le fichier et quand elle commence (tables `stsz`, `stts`, `stsc`, `stco` ou `co64`). Image par numéro ou par instant (`frame_at`), sans relire le fichier ; un instant après la fin donne la dernière image (la boucle est l'affaire du lecteur). L'instant de départ d'une image retrouve toujours cette image. À partir de la première image au-delà de la fin du fichier, les images sont laissées de côté et comptées. | `reader.rs` ; le futur lecteur, à chaque image choisie. |
| `codec.rs` | `Codec` (les formats HAP : code, nom affiché, textures, transparence) et `TextureFormat` (taille d'un bloc et d'une texture). | Partout dans la crate ; le futur lecteur. |
| `section.rs` | Les sections d'une image HAP (taille courte ou longue, type). | `frame.rs`, `second_stage.rs`, à chaque image. |
| `second_stage.rs` | La deuxième compression : aucune, Snappy, ou morceaux avec leurs tables. La taille de la texture est vérifiée avant toute réservation de mémoire. | `frame.rs`, à chaque image. |
| `frame.rs` | `decode_frame`, `decode_frame_into` : octets d'une image → `Frame` et ses `Texture` (une, ou deux en HAP Q Alpha : couleur puis alpha), avec ce que demande l'envoi à la carte (`bytes_per_row`, `block_rows`, `padded_width`). Après une erreur, l'image est vide (`is_empty`) et n'a plus de texture. Fonction pure : plusieurs fils peuvent décoder des images différentes. | `reader.rs` ; le futur lecteur. |
| `rgba.rs` | `Frame::to_rgba`, `to_rgba_into` : la voie de secours sur le processeur (blocs décodés par `bcdec_rs`, YCoCg du HAP Q converti en RGB comme ffmpeg). | Le futur lecteur, si la carte ne connaît pas les textures BC. |
| `error.rs` | `HapError`, textes en français montrés tels quels ; `wants_ffmpeg`. | Partout dans la crate. |
| `tests/` | `real_files.rs` : clips faits par ffmpeg (`tests/data/`, refaits par `make-clips.ps1`), pixels comparés à ceux de ffmpeg (écart d'un ou deux pas sur 255). `built_movies.rs` : formats que ffmpeg n'écrit pas. `robustness.rs` : fichiers coupés, abîmés, au hasard. `bench.rs` : coût d'une image (à lancer en release, ignoré sinon). Aucun n'a besoin de ffmpeg. | `cargo test`. |

### 3.6 ter `crates/sl-midi` : les contrôleurs MIDI

Sans interface ni moteur. Rien n'a encore été essayé sur un vrai contrôleur : chaque profil dit ce qui n'a pas été vérifié (`uncertain`).

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `message.rs` | `Parser` : octets → `Message` (running status, plusieurs messages par tampon, horloge au milieu d'un message, système exclusif borné à `SYSEX_LIMIT` = 256). | Rappel d'une entrée (`hub.rs`), fil MIDI du système. |
| `assemble.rs` | `Assembler` : messages → `Input` (contrôle et sa valeur brute, horloge, système exclusif). Contrôles 14 bits (huit paires de suite dans le même instant ; jamais sur un contrôleur au profil connu, jamais d'après 0 ou 127), NRPN en 7 ou 14 bits, RPN ignorés. | Le même rappel. |
| `control.rs` | `ControlKey` (canal 1 à 16, sorte, numéro ; `same_control` : le même en 7 et 14 bits), `Raw`, `encode` : renvoyer une valeur sur le même message. | Partout. |
| `learn.rs` | `Learner` : quel contrôle a bougé, et s'il a l'air d'un bouton, d'un fader ou d'un encodeur (un tremblement ne compte pas). | Le tic, pendant un apprentissage. |
| `behaviour.rs` | `Behaviour` et ses règles : prise au passage (`Pickup`), les trois codages relatifs (`steps`, `EncodingGuess`) et l'accélération, boutons (`Button`, `Edge`). | Le tic. |
| `feedback.rs` | `Gate` : quand un message peut partir (changement, 30 par seconde, 300 ms après la main, toucher Mackie, écho) ; `Led`. | Le tic, un par contrôle. |
| `encode.rs` | Octets du retour : valeurs, LED, écrans des tranches. | Le tic. |
| `clock.rs` | `ClockFollower` : tempo d'une horloge MIDI (droite des moindres carrés sur deux temps, affichage tenu, arrêt après 500 ms). | Le tic. |
| `profile.rs` | `Profile` : un modèle de contrôleur, lu d'un JSON et vérifié (bornes, doublons, références). | `builtin.rs`, au lancement. |
| `builtin.rs`, `profiles/*.json` | Les 12 profils livrés, inclus par `include_str!` ; tests octet par octet de chacun ; `propose` : le profil d'après le nom du port. | `Midi::start`. |
| `ports.rs` | Noms uniques (« X #2 ») et paires entrée / sortie (même nom, sinon même profil). | Fil « softlight MIDI ». |
| `backend.rs`, `midir_backend.rs` | Trait `Backend` (faux dans les tests) et les ports du système par `midir`. | Fil « softlight MIDI ». |
| `hub.rs` | `Hub` : les deux fils, les files bornées, `Devices`. Tests avec de faux ports : branchement, débranchement, même nom, sortie en échec, file pleine, contrôleur éteint ou pris. | `Midi` (`link.rs`). |

### 3.7 `apps/sl-test` : outil de la soirée de test

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `main.rs` | Sous-commandes `decouvrir`, `lire-gdtf`, `canal`, `chenillard` (options `--vers`, `--univers`, `--interface`, `--secondes`, `--sacn`), `usb`, `usb-chenillard` (`--boitier`, `--protocole`, `--debut`, `--nombre`, `--secondes`). Le réseau passe par le vrai `sl_engine::Output` à 44 Hz ; « diffusion » avec `--interface` part à l'adresse de diffusion de cette carte ; l'univers est remis à 0 en sortant, même sur Ctrl+C (`DarkOnExit`) ; les compteurs sont affichés. | À la main (`docs/outil-de-test.md`). |
| `discover.rs` | Envoie un ArtPoll (diffusion et 2.255.255.255) et liste les réponses. | `decouvrir`. |
| `usb.rs` | `list` : boîtiers branchés, numérotés, avec ce qu'il faut faire pour chacun. `chase` : chenillard sur la première sortie d'un boîtier, avec le même pilote et le même fil (`UsbOutput`) que softlight ; à la fin, noir puis attente que le boîtier l'ait envoyé (`has_gone_dark`, 1,5 s au plus). Question à vérifier : ses trames n'ont aucun canal marqué comme intensité, alors ce noir coupe-t-il quelque chose ? | `usb`, `usb-chenillard`. |

### 3.8 `apps/softlight` : le logiciel

#### A. Démarrage et boucle

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `main.rs` | `DesignApp` : tout l'état du programme, derrière le verrou de `shell.rs` (canevas `show`, vue du plan `canvas` (`CanvasState`), patch `patch`, sortie `dmx`, trames `frames`, `files`, `interfaces`, `layers`, `assets`, écrans `monitors`, journal des tics `ticks`, travail différé `deferred`, drapeaux `drawn`, `fitted` et `thread_playing`, réglages de départ selon la carte `start`, premier plan `standing`…). `frame()` = une image de la fenêtre principale, `end_frame()` = sa fin, une fois les fenêtres de sortie affichées (section 2.1) ; `hidden_work()` = le travail sans dessin quand la fenêtre est cachée (section 1.3 ; il ferme aussi une image de contrôle que personne ne peut voir) ; `exit()`. Démarrage en trois morceaux : `new` (thème, carte graphique, puis dernier show ou image de contrôle), `first_show` (show vide ou démo, variable `SOFTLIGHT_TEST_SORTIE`), `around` (l'état autour de ce show : écrans listés, fils de fond lancés). Actions (`run`, dont `Action::ShowAll` → `CanvasState::show_all` ; un import ou un export SVG demandé en Live est refusé par `deferred.rs`, qui le dit) ; fichiers déposés ; `draw_panels` (`top_panel`, `side_panels`, `central_view`, `links`) ; `replace_show` (arrête la sortie DMX, oublie les images GPU et les lecteurs vidéo). Les raccourcis sont dans `keys.rs`, le suivi des écrans et des matériaux dans `between_frames.rs`. `main()` : `error_report::watch_panics`, `shell::run`, et `error_report::fatal` si le démarrage échoue. Constantes : tailles des panneaux, `DEFAULT_FPS`, `HIDDEN_STEP` (100 ms). Variable `SOFTLIGHT_TEST_SORTIE` : première sortie en fenêtre de test (ou les N premières : `SOFTLIGHT_TEST_SORTIE=3`), vidéo allumée. | `shell.rs`, à chaque image (`frame`) et fenêtre cachée (`hidden_work`). |
| `shell.rs` | `Shell` : ce qu'eframe appelle (`eframe::App`). Possède `Arc<Mutex<DesignApp>>`, le `Pacer` du plafond d'images/s et le fil de lecture. `ui` : `begin_frame`, écrans et matériaux lus sans verrou (`between_frames::look_up`), sommeil du plafond sans verrou, `frame` sous verrou, fenêtres de sortie (`output_window::show_windows` : verrou pris pour dessiner, libre pendant l'affichage), `end_frame` avec le temps de verrou mesuré, travail différé sans verrou (`serve_deferred`, qui donne aux dialogues la fenêtre principale pour parent). `logic` : `check_playback` (si le fil de lecture s'est arrêté de lui-même après une panique, la fenêtre joue seule et le dit ; rien ne rattrape une panique du tic de la fenêtre elle-même), `hidden_work`, puis travail différé. `on_exit` : fil de lecture arrêté, puis `DesignApp::exit`. `run` : options de la fenêtre et `eframe::run_native`. | `main()` ; eframe. |
| `between_frames.rs` | Ce que le fil de la fenêtre va chercher autour de l'ordinateur entre deux images, verrou libre : `without_lock` (boucle générique : demander sous le verrou si c'est le moment, travailler sans verrou, ranger sous le verrou), `look_up` (les écrans, puis le dossier des matériaux). Règles pures : `listing_due` (3 s, ou tout de suite sur demande), `screens_changed` (une liste vide garde la précédente), `reload_due` (1 s). Méthodes de `DesignApp` : `screens_due`, `screens_listed`, `materials_due`. Test : `the_work_runs_with_the_lock_free_and_its_result_is_applied_under_it`. | `shell.rs::ui`, avant chaque image. |
| `tick.rs` | Un tic : `Ticking` (ce qu'un tic utilise à part le show : patch, couleurs lues dans les images (`Sampled`), sortie DMX, trames, journal des tics, repère d'horloge), `Ticking::tick` (reflet du patch, `Show::update`, `send` ; rien avant la première image de la fenêtre, faute d'horloge : `clock_at`) ; un tic n'attend rien, sauf quand `send` rouvre la partie réseau après un changement de carte (120 ms sous le verrou). Méthodes de `DesignApp` : `begin_frame` (heure, images/s, premier plan), `fps`, `clock`, `tick`, `send_dmx` (le tic de fin d'image), `toggle_dmx`, `playback_unavailable` ; `impl Played for DesignApp`. | `shell.rs` (`begin_frame`) ; `main.rs::frame` (`send_dmx`) ; `playback_thread.rs` (`tick_from_thread`). |
| `playback_thread.rs` | Le fil « softlight lecture » : `start`, `PlaybackThread::stop`, la boucle `run` (priorité maximale demandée, sommeil d'au plus 20 ms, arrêt relu sous le verrou). Règles pures : `decide` (tic si personne n'en a fait depuis 18 ms, sinon attendre jusqu'à 20 ms après le dernier), `next_slot` (l'horaire du fil seul : un tic en retard est rattrapé, jamais deux tics à moins de 10 ms), `continued_clock` (l'horloge du show, qui ne recule pas, et qui n'existe pas avant la première image de la fenêtre). Trait `Played` (ce que le fil pilote ; un faux état dans les tests). Un tic qui panique arrête ce fil, et seulement lui : le verrou reste utilisable et la fenêtre joue seule ; rien de plus n'est promis. Tests : `the_thread_skips_when_the_window_just_ticked`, `ticks_go_on_while_the_window_holds_off`, `stopping_is_prompt_and_final`, `there_is_no_clock_before_the_window_s_first_frame`. | `shell.rs`. |
| `deferred.rs` | Le travail fait une fois le verrou relâché : `Ask` (ce qu'une vue demande), `Deferred` (ouvrir un show, enregistrer, copie de secours, suppression d'une copie de secours devenue inutile : `DiscardCopy`, GDTF, import et export SVG), `Outcome`, `Deferred::run` (dialogue puis disque), `Chooser` (les dialogues : `Native` = `rfd`, rattaché à la fenêtre principale par `parent` ; un faux dans les tests), `serve` (boucle générique : prendre, exécuter sans verrou, appliquer), `Rules` (règles du mode Live : aucun dialogue de fichier, `refusal` donne la ligne de la barre d'état). Méthodes de `DesignApp` : `defer`, `take_deferred`, `collect_asked`, `apply_outcome`. Tests : `a_dialog_runs_with_the_lock_free_and_its_answer_is_applied`, `no_file_dialog_opens_in_live_whatever_else_would_be_allowed`. | `shell.rs` après chaque image et chaque `logic` ; `files.rs`, `svg.rs`, `add_fixtures.rs` (demandes). |
| `error_report.rs` | Les erreurs que personne ne peut voir : `note` (terminal et `softlight-erreur.txt` du dossier temporaire ; 200 lignes au plus par lancement, une ligne répétée n'est écrite qu'une fois, fichier recommencé au-delà de 256 Ko), `fatal` (boîte de message `rfd::MessageDialog` au démarrage impossible, sauf pour une image de contrôle), `watch_panics` (un arrêt inattendu est noté). | `main()` ; `gpu_programs.rs`, `files.rs`, `perf_window.rs`, `capture.rs`, `output_window.rs`, `main_window.rs`, `tick.rs`. |
| `data_paths.rs` | Où sont `demo` et `materiaux` : à côté du programme ; sinon dans le projet (une version debug connaît son dossier de compilation, toute version le retrouve autour d'elle quand elle est dans `target/<profil>/` : `sources_root`) ; sinon, pour `materiaux`, à côté du programme si on peut y écrire (`can_be_made`), ou dans le dossier de l'utilisateur (`user_folder`). Une version release ne contient plus le chemin de la machine de compilation. Règle pure `choose`. | `main.rs` (`DesignApp::new`), `files.rs`. |
| `keys.rs` | Les touches qui marchent quoi qu'il arrive : `BLACKOUT_KEY` (Ctrl+B, ⌘B sur Mac) lue en premier et consommée (`safety_shortcuts`) ; touches de scène 1 à 9 d'après leur place sur le clavier (`pressed_in_place`, pour l'AZERTY) ; Origine pendant un dessin point par point (`while_drawing` → `Action::ShowAll`, pas pendant une saisie). Depuis le 16 novembre 2026, aussi les raccourcis ordinaires de la fenêtre principale, sortis de `main.rs` : `DesignApp::shortcuts` (`modifier_shortcuts` avec Ctrl ou Maj, `single_key_shortcuts`, `SCENE_KEYS`). Tests : `the_blackout_key_works_while_a_name_is_typed`, `origine_shows_everything_even_while_drawing_point_by_point`. | `main.rs::prepare_frame` (sûreté), `main.rs::frame` (`shortcuts`) ; `output_window::show_windows` (Ctrl+B). |
| `main_window.rs` | La fenêtre principale : taille voulue (`WINDOW_SIZE`), taille minimale (`MIN_SIZE`), taille ramenée à l'écran (`fitted_size`, `fit_to_screen`, aux premières images) ; macOS : `stay_awake` (caffeinate). | `shell::run` ; `main.rs::prepare_frame`. |
| `gpu_choice.rs` | La carte graphique et la présentation : `wgpu_options` (choix de la carte par `native_adapter_selector`, synchro verticale `Fifo`, `FRAME_LATENCY` = 2 images en attente) ; `present_mode` (règle pure : `Fifo` pour chaque langage, avec les mesures et les raisons ; Metal n'a pas de `Mailbox`) et `shared_present_mode` (le mode donné à eframe, qui le veut avant le choix de la carte et pour toutes les fenêtres) ; `start_settings` (règle pure : sur une carte logicielle, qualité « Légère », plafond `SOFTWARE_FPS` = 30 et l'avertissement `SOFTWARE_WARNING` ; sinon les réglages habituels) ; règle pure `choose`/`rank` : vraie carte toujours, dédiée > intégrée > virtuelle > inconnue > logicielle, puis DirectX 12/Metal > Vulkan > OpenGL ; `SOFTLIGHT_GPU` (`parse_wish` : `dx12`, `vulkan`, `metal`, `gl`, `cpu` ou un morceau du nom ; `wish_answered` : la carte utilisée répond-elle à la demande) ; noms français (`kind_label`, `backend_label`, `present_label`). | `shell::run`, une fois ; eframe à l'ouverture de la fenêtre ; `DesignApp::new` et `replace_show` (`start_settings`) ; `perf_window.rs`. |
| `frame_pace.rs` | Le plafond d'images/s : `Pacer` (horaire des images), règle pure `plan` (tolérance 1/8 de tranche ; une image en retard recale l'horaire ; jamais plus d'une tranche de sommeil), `MIN_FPS` et `slot_of` (jamais moins de 15 images/s : aucun plafond ne peut figer la fenêtre). `Standing` : softlight est-il au premier plan (`in_front` : une de ses fenêtres a le clavier), et ses images sont-elles retenues quand il ne l'est pas ; compté seconde par seconde, une seconde passée en arrière-plan est comparée au rythme qu'il avait au premier plan (moins de 75 % : `slowed`, gardé dans `was_slowed`) ; rien n'est dit tant qu'il n'a jamais été au premier plan, ni pour une carte lente aussi au premier plan. | `shell.rs::ui`, avant chaque image et sans le verrou ; `until_next` pour la demande de dessin ; `tick.rs::begin_frame` (`Standing::note`) ; `bars.rs`, `perf_window.rs`. |
| `perf.rs` | `Timings` : temps de chaque partie d'une image (`Part` : attente, préparation, images, panneaux, fichiers et DMX, sorties, total, dont verrou tenu (`Locked`, mesuré par `Shell::ui`), mesure d'eframe, intervalle) dans un anneau fixe de 480 images, sans allocation ; `summaries` (moyenne et maximum de toutes les parties et nombre d'images sur la dernière seconde, en un seul parcours : `Summaries`). `TickLog` : les 512 derniers tics (heure, `Ticker::Window` ou `Ticker::Thread`), `last`, `summary` (`TickSummary` : tics de la fenêtre, tics du fil, plus long écart sur la dernière seconde). | `main.rs::frame`, `prepare_frame` et `end_frame` (`begin`, `lap`, `end`) ; `tick.rs` (`TickLog::note`) ; `playback_thread.rs` par `Played::last_tick` ; `perf_window.rs`. |
| `perf_window.rs` | Fenêtre « Performances » (`PerfView`, méthode `DesignApp::performances`) : carte utilisée (nom, type, langage, pilote, alerte rouge pour une carte logicielle, orange pour OpenGL : `advice`), `SOFTLIGHT_GPU` (`Forced` : « Choix forcé par… » ou « … : sans effet, aucune carte ne correspond »), cartes trouvées, présentation, taille de la fenêtre en pixels, plafond, premier plan ou non (`standing_line`) et le conseil `BEHIND_ADVICE` dès que softlight a été ralenti en arrière-plan (lu aussi par la barre d'état), temps par partie, ligne « Lecture » (`playback_line` : tics de la fenêtre et du fil, plus long écart, en orange à partir de 60 ms) et ligne « DMX » (`dmx_line` : calculs par seconde, état de la sortie), ligne « Surfaces : N dessinée(s), M gardée(s) » (`surfaces_line`, d'après `Layers::work`), contenu (`Counts`) ; « Copier le rapport » (`report`, texte). `facts` rassemble tout une fois par image affichée. `write_perf_log` pour `SOFTLIGHT_PERF_LOG` : une écriture ratée est notée et réessayée (`Capture::perf_log_failed`), jamais prise pour un rapport écrit. | `main.rs::frame`, à chaque image (rien tant que fermée) ; ouverte par le compteur d'images/s de la barre d'état ou `Action::Performances`. |

#### B. Modèle du canevas

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `model.rs` | `Show` du canevas : groupes, projecteurs du plan (`Element`, avec son groupe `group: Option<usize>`, le lien `fixture`, et son profil type `profile`, qui ne sert plus que de repli quand le patch ne donne pas de type lisible), surfaces, sorties, bibliothèque, états `live` et `output`, scènes, cues, tempo, master, noir, `video_on`, `notes`, taille du plateau `stage`, reflet du patch `real_types` (jamais enregistré), mode, vue, onglet, focus, aides du plan `aids` (`EditAids` : pointeur, `view_center`, `view_shift`, `stage_edit`…), assignations MIDI (`midi_map`, `midi_learn`), réglages tenus par un contrôleur (`by_hand`), tempo (`tempo`). `Kind` (`MovingHead`, `LedBar`), `Tab`. `empty`, `demo`, groupes et sélection (`kind_members`), géométrie des surfaces, aides qui lisent un `Setting` (`surface_of`, `fixture_of`, `effect_setting`). Les méthodes de `Show` sont réparties dans `model/` (lignes ci-dessous) ; les tests dans `model/tests.rs`. | Presque tous les modules. |
| `model/playback.rs` | Lecture : scènes (`launch_scene`, `go`, `store_scene`, `update_scene`, `revert_selection`, `delete_scene`), cues (`new_cue_from_selection`, `toggle_cue`, `delete_cue` ; une nouvelle cue ne garde aucun réglage qu'un projecteur n'a pas), clip de l'éditeur de timeline, horloge des temps (`beat_clock`), et `update`, qui calcule l'état de l'image (fondu, cues, effets au tempo). `resting_value` : un réglage que personne ne pilote revient à sa valeur de repos (pour un attribut, celle du vrai canal : `attr_default`) ; l'intensité repose à 0. `effect_target` : un effet au tempo part de la même valeur de repos. | `main.rs` (`update` à chaque image) ; panneaux Scènes et Cues. |
| `model/settings.rs` | Ce que les panneaux montrent d'un réglage : origine (`origin`, pour les puces), `fixture_level` (noir et master), `fixture_color`, réglages d'un média ou d'une surface tels qu'ils sortent, libellés, réglages animables (`animatable_settings` : pour les projecteurs, les vrais réglages de chacun, pour les `ANIMATABLE_FIXTURES` (8) premiers de la sélection), valeur courante, assignations MIDI. | Inspecteurs, timelines, dessin du plan et des sorties. |
| `model/by_hand.rs` | Les réglages qu'un contrôleur MIDI tient (`set_by_hand`, `Show.by_hand`, jamais enregistré) : dans `live` comme un autre changement, mais appliqués par-dessus les cues et la timeline, jusqu'à une scène lancée ou « Revenir à la scène » (`Origin::ByHand`). `base_number` : la valeur avant les effets au tempo, d'où part un encodeur. L'inspecteur, lui, écrit seulement `live` (section 6). | `midi/targets.rs` (tic) ; `Show::update`. |
| `model/tempo.rs` | Tempo : `TapTempo` (8 derniers appuis, pause de 2 s, appui décalé ignoré), `Show::tap` (le BPM, sauf si une horloge MIDI le donne, et le premier temps de la mesure, sans saut des timelines), `set_bpm` (20 à 300), `fading`. | `bars.rs`, `Action::Tap`, `midi/`. |
| `midi.rs` | `Midi` : les contrôleurs dans l'application, entre les fils de `sl_midi::hub` et le show ; `rows` (vue Interfaces), `clock`, `problems`, `take_messages` ; `show_replaced`. Tests avec de faux contrôleurs dans `midi/tests.rs`. | `tick.rs`, `main.rs`. |
| `midi/link.rs` | `Link` : ce que `Midi` voit des contrôleurs (`Hub`, ou un faux dans les tests). | `midi.rs`. |
| `midi/input.rs` | `Midi::input` : apprentissage, toucher d'un fader, écho, effets (`act`), horloge suivie. | Début de chaque tic, avant `Show::update`. |
| `midi/feedback.rs` | `Midi::feedback` : ce que chaque contrôle doit montrer, sur `Show::output` ; accueil d'un contrôleur branché, tout renvoyer, éteindre ce qui ne pilote rien, écrans des tranches. | Fin de chaque tic. |
| `midi/assignments.rs` | `MidiMap` (assignations, réglages des contrôleurs, `follow_clock`), `ControlRef`, `assign` (une cible a un contrôle, un contrôle plusieurs cibles), lecture tolérante et anciens shows (`read`), `default_behaviour`, `behaviours_for`. | `document.rs`, panneaux, tic. |
| `midi/targets.rs` | `MidiTarget` (clé stable) et `Drives` (réglage, attribut de plusieurs projecteurs, master, noir, Go, Tap, vidéo, scène, cue, fondu) : lire, régler, allumer, déclencher, LED. | Tic et panneaux. |
| `midi/import.rs` | « Importer les assignations d'un autre show » : lecture hors verrou, puis fusion. | `deferred.rs`. |
| `model/stage.rs` | Le plateau : `Stage` (largeur et profondeur, 1 à 1000 m, 20 × 12 d'office ; `repaired` ramène une taille impossible dans les bornes avec un avertissement), `Anchor` (point fixe sur la grille 3 × 3, « axe + nez de scène » d'office), `StageEdit` (valeurs tapées). `Show::resize_stage` : change la taille autour du point fixe et déplace d'un même vecteur projecteurs, surfaces, cadres des sorties et tracé au stylo, verrouillés compris ; la vue suit (`view_shift`). `Show::new_item_center` : le centre de la vue, ou le milieu du plateau. Les coordonnées du plan partent du coin lointain-jardin du plateau. | `inspector_stage.rs` (« Appliquer »), `document.rs` (ouverture), `surfaces.rs`, `outputs.rs`, `svg.rs`, palette (nouveaux éléments). |
| `real_types.rs` | Le reflet du patch (section 0.3) : `RealTypes`, un `RealType` par type identique (fabricant, modèle, mode, canaux), et pour chaque élément le numéro de son type. `sync` (début d'image, seulement si le patch ou le nombre d'éléments change). Accesseurs de `Show` : `fixture_attributes`, `has_attribute`, `attr_default` (valeur de repos d'un attribut), `type_line` (« Générique · Lyre basique · Standard · 11 canaux », suivi de « · 16 pixels » pour une barre ; ou « Profil type … · hors patch »), `color_label`, `fixture_look` (dessin spot ou wash). `fallback_profile` : le profil type d'après le vrai mode (gobo, prisme ou iris → spot ; pan ou tilt → wash ; sinon barre). Tests dans `real_types/tests.rs`. | `main.rs` (`sync`) ; liste, inspecteur, plan, timeline, palette, `Show::update` (valeurs de repos), `patch_bridge::add`. |
| `real_types/channels.rs` | Ce que disent les canaux d'un mode au-delà des attributs du canevas : son système de couleur (« RGB », « RGBW », « RGBA », « RGBWA », « CMY », « CMY + roue », « Roue de couleurs », « Blanc », « Pas de couleur ») et les canaux que softlight ne sait pas encore régler (« Autres canaux » : shutter, ambre, contrôle, et tout nom GDTF gardé en `Other`). | `RealType::of`, quand le reflet est refait. |
| `fixture_models.rs` | Les modèles présents dans un onglet de projecteurs (Lyres ou Fixes) : un par vrai type (fabricant, modèle, mode), ou par profil type pour les projecteurs hors patch (« Spot (hors patch) »). Sert aux pastilles et aux titres de la liste, à « Sélectionner les N », au clic droit « Sélectionner les MAC Aura XB (24) », à la palette, au nom d'un nouveau groupe fait avec la sélection, et aux pastilles de l'en-tête de l'inspecteur (`models_of`). | `sidebar/fixture_list.rs`, `inspector_fixtures/header.rs`, `palette.rs`, `canvas/menus.rs`, à chaque image ou sur demande. |
| `model/surface_ops.rs` | Ajouter, permuter, supprimer, dupliquer une surface, lui donner un média ; chaque opération renumérote ce qui la désigne par son numéro (réglages, scènes, cues, groupes, timelines, plume). | Panneaux du canevas, sur une action. |
| `state.rs` | `Setting` (tout réglage que scènes, cues et timelines peuvent changer), `Value`, `State` (réglage → valeur, enregistré en liste de paires), `Adjust`, `ParamKey`, `EffectSlot`, `BLEND_MODES`. | `model.rs`, inspecteurs, timelines, `layers.rs`, `patch_bridge.rs`. |
| `timeline.rs` | `Timeline` (durée en temps, boucle, couloirs de clés), `position`, `evaluate` ; longueurs permises (`LENGTHS`, `MIN_LENGTH` = 0,25 temps, `MAX_LENGTH` = 32 temps, `allowed_length`). | `model/playback.rs::update` ; `timeline_ui.rs` ; `document.rs` (réparation). |
| `fixtures.rs` | Attributs du canevas (16, dont Strobe ; `Attribute::ALL`) rangés par familles (`Family`) ; `AttrSet` (les attributs qu'un projecteur a) ; profils types `SPOT`, `WASH`, `BAR`, avec nom enregistré (`name`, ne change jamais : `profile_by_name`), nom court (`label`) et titre hors patch (`unpatched`), ces deux-là jamais enregistrés. Les profils ne servent plus qu'aux projecteurs sans type lisible (démo, hors patch). Effets au tempo (`AttributeEffect`). | Inspecteur des projecteurs, `model.rs`, `real_types.rs`, `patch_bridge.rs`. |
| `surfaces.rs` | `Shape` (quad, triangle, ellipse, polygone), `Surface` (forme, masque, verrou, découpes, grille fine, bords adoucis, cadrage), conversions plan ⇄ surface ; `new_shape(sorte, centre)` : une nouvelle forme posée au milieu de la vue (`Show::new_item_center`) ; liste de l'onglet Surfaces ; surfaces de démo. | Canevas, dessin, inspecteur, `layers.rs`, `document.rs`. |
| `media.rs` | Bibliothèque : `Category`, `Media`, `Source` (shader ou fichier), `Origin`, `ShaderSource` (texte lu, version, date du fichier ; `reads_clock` : un shader illisible compte comme animé), `Params` (24 réglages) ; matériaux intégrés et `materiaux/` (`built_in_library`, `load_user_shader`) ; relecture du dossier en trois étapes, pour que le disque ne soit jamais attendu sous le verrou : `loaded_user_shaders` (`LoadedShaders` : ce que la bibliothèque contient déjà, sous le verrou), `scan_user_shaders` (`ShaderScan` : liste du dossier, dates, lecture et analyse des fichiers nouveaux ou changés, sans rien lire du show), `apply_user_shaders` (sous le verrou ; rien si le résultat est celui d'un autre dossier, jamais deux fois le même fichier) ; `reload_user_shaders` fait les trois d'un coup ; `from_file` (png, jpg, jpeg ; mp4, mov, avi, mkv, webm, m4v). | `between_frames.rs` (relecture chaque seconde), `model.rs`, `layers.rs`, inspecteurs, `document.rs`. |
| `demo.rs` | Contenu du show de démo : scènes, timelines, cues, groupes. Les looks, cues et timelines visent les groupes « Lyres face » (les spots) et « Lyres contre » (les wash), et non plus une sorte de projecteur. | `Show::demo` (menu ☰, capture). |
| `edit_rules.rs` | Ce qui peut bouger sur le plan (mode Édition, onglet ouvert, verrous) : `can_edit_on_plan`, `tab_allows`, `plan_scope`, `tab_of`. Toutes les lyres bougent ensemble dans Lyres, les projecteurs fixes dans Fixes. Seule exception aux verrous : `Show::resize_stage` (section B, `model/stage.rs`). `patch_editable` et `PATCH_LOCKED` (patch verrouillé en Live) ; `file_dialogs_allowed` et `FILE_DIALOG_LOCKED` (aucun dialogue de fichier en Live, et ce que la barre d'état et les entrées grisées en disent). | `canvas.rs`, `canvas_grab.rs` ; `files.rs`, `deferred.rs`, `bars.rs`, `inspector.rs` (dialogues). |

#### C. Images sur la carte graphique

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `layers.rs` | `Layers::update` : vidéos inutilisées arrêtées (`Assets::retire_idle`), images du show précédent libérées après `forget_show`, puis pour chaque surface : média → effets → correction → texture egui (vue ordinaire de la texture) ; copie 256×144 relue une image plus tard, publiée dans `Layers::sampled` (`pixel_map::Sampled`) ; vignettes (onglet Médias seulement, une image sur 3) ; aperçu du média sélectionné. Vignettes et aperçu sont en 16:9 : une image ou une vidéo y est entière, à sa forme, avec des bandes noires. Une image fixe dont rien n'a changé est gardée (`draw_surface` rend `Done::Kept`, `SurfaceChain::kept`, `Thumb::kept`, `Preview::kept`) ; la vignette d'une vidéo est une seule image d'elle, gardée tant que le show est ouvert (aucune lecture du disque) ; une vidéo illisible n'est redemandée qu'une fois toutes les 10 s (`Thumb::failed_at`, `draw_thumbnails`, `keep_videos_coming`). `Layers::work` : surfaces dessinées et gardées à la dernière image (`Work`). Relecture : `SurfaceChain::start_copy`, `collect`, `read_colours` (la copie la plus récente gagne). | `main.rs`, à chaque image (`forget_show` : `replace_show`) ; textures lues par le canevas, les sorties, l'inspecteur, la colonne de gauche ; `perf_window.rs` (`work`). |
| `layers/passes.rs` | Les passes d'une image : `draw_media` (shader, ou image/vidéo copiée depuis sa texture), `draw_whole` (un média entier pour sa vignette ou l'aperçu ; un effet sur l'arc-en-ciel), `correction_params` et `letterbox_params` (entrées du shader de correction), `aspect_of` ; `Internal` : les trois shaders de softlight (correction, copie, arc-en-ciel). | `layers.rs` ; `layers/still.rs` lit les mêmes pièces, pour que l'empreinte dise toujours ce qui est dessiné. |
| `layers/still.rs` | Savoir quand une image n'a pas à être recalculée, sans carte graphique : `Fingerprint` (empreinte de tout ce dont une image fixe dépend), `surface_fingerprint`, `whole_fingerprint` (vignette et aperçu), `thumbnail_fingerprint` (la vignette d'une vidéo : le chemin de son fichier, sans sa date), règles pures `keeps` (garder), `kept_after_draw` (quoi retenir après un dessin), `is_newer` (ordre des copies de relecture), `asks_video` (une vidéo vue en échec est laissée 10 s, `VIDEO_RETRY_EVERY`, puis réessayée) ; `Done`, `Work`. Un flux live rangé parmi les effets d'une surface la rend animée, comme quand il est son média. Tests dans `layers/still/tests.rs` : ce qui change l'empreinte, ce qui ne la change pas, une empreinte désigne un contenu et pas une surface, un réglage animé par une timeline ou un effet au tempo change l'empreinte d'un tic à l'autre (aussi quand c'est le réglage d'un effet sans horloge, comme « Luminosité »). | `layers.rs`, à chaque image pour chaque surface ; pour les vignettes et l'aperçu. |
| `layers/gpu_tests.rs` | Tests de `Layers::update` sur la vraie carte graphique, sans aucune fenêtre (`off_screen`) : une surface fixe est dessinée une fois puis gardée, avec sa texture et ses couleurs relues ; elle est redessinée à chaque changement, au retour d'une surface cachée, après une chaîne refaite ou un changement de show ; une vidéo donne une image à sa vignette puis s'arrête ; une vidéo illisible est laissée, oubliée, puis réessayée 10 s plus tard (ces tests demandent `ffmpeg`, et les vidéos de démo pour les deux premiers) ; un effet sans horloge dont un réglage bouge est redessiné à chaque image. Huit tests sur la carte, plus un sur la lecture de la variable. Un test qui ne peut pas tourner (pas de carte, pas de `ffmpeg`) le dit sur la sortie d'erreur et passe sans rien vérifier (`skip`) ; avec `SOFTLIGHT_REQUIRE_GPU=1`, il échoue. | `cargo test` ; `SOFTLIGHT_REQUIRE_GPU=1` pour être sûr qu'ils ont tourné. |
| `layers/sample_tests.rs` | Tests du pixel mapping sur la vraie carte graphique, sans fenêtre (le banc de `gpu_tests.rs`) : une barre de 32 pixels envoie le dégradé de l'image (celui du shader, et la couleur même que dessine le plan), garde son détail (« Bandes » au plus fin, perdu à 64×36 et à 128×72), l'image n'est pas lue à l'envers, les couleurs restent quand rien n'est dessiné ; ce que coûte la relecture à plusieurs tailles (lignes « relecture … » avec `--nocapture`). | `cargo test`. |
| `pixel_map.rs` | Pixel mapping : `SAMPLE_W` × `SAMPLE_H` (256 × 144, et pourquoi), `Sampled` (la dernière petite copie de chaque surface, publiée par `Layers::update`, avec interpolation), `color_at` (la couleur de l'image sous un point : la seule fonction, pour le plan et pour le DMX), `fixture_color`, `cell_point` (où chaque pixel d'une barre regarde), `luminance`. | `canvas_draw.rs` à chaque image ; `patch_bridge/light.rs` à chaque tic, aussi sur le fil de lecture, sous le verrou. |
| `gpu_programs.rs` | `Programs` : un pipeline wgpu par shader ISF, reconstruit quand sa version ou la date de son fichier change ; une passe = un triangle plein écran ; `Target` (texture, format `FORMAT` = Rgba8Unorm), `Clock` (TIME, BEAT, BPM…), `Pass`. Un shader en erreur donne du noir et un message : `compile_safely` (panique de naga), `catch_gpu_errors` (portées d'erreur), `report_uncaught_errors`. `Programs::ran_out` : une passe de l'image a été refusée faute de place (`has_room`) ; `layers` ne garde alors rien de ce qu'il a dessiné depuis. | `layers.rs`. |
| `isf.rs` | Lecture d'un fichier ISF (en-tête JSON, `INPUTS`), traduction en GLSL, compilation par naga. Limites : 24 réglages, 4 images. `reads_clock` (et `Shader::reads_clock`, décidé une fois dans `parse`) : le code écrit-il un nom du temps (`CLOCK_NAMES`) en mot entier ? Un `\`, un `##` ou un nom de réglage inhabituel comptent aussi : prudent exprès, un shader dit animé à tort est seulement dessiné plus souvent. | `media.rs` (lecture), `gpu_programs.rs` (compilation), inspecteurs (réglages). |
| `builtin_shaders.rs` | Les 32 matériaux, flux live (simulés) et effets livrés (`BUILTIN`), les 2 shaders internes (`COPY`, `CORRECTION`) et le modèle d'un nouveau matériau (`TEMPLATE`), inclus par `include_str!`. | `media.rs`, `layers.rs`, `document.rs` (retrouver un intégré par son nom). |
| `assets.rs` | Images (crate `image`, côté maximum 2048) et vidéos (processus `ffmpeg`) en RGBA. Chaque vidéo est décodée à sa forme, dans 1280×720 au plus (`video_filter` : pixels non carrés corrigés, `force_original_aspect_ratio`, `force_divisible_by`, qui demande ffmpeg 4.3 ou plus) ; `ffmpeg` écrit des images PAM (`-f image2pipe -c:v pam`). Une vidéo que personne ne demande depuis 2 s est arrêtée (`retire_idle`) ; quand deux images sont plus espacées que cela, la pause vaut 3 images (`idle_limit`, `IDLE_FRAMES`), sinon une vidéo jouée sur un ordinateur très lent serait arrêtée et relancée à chaque image. `video_failed` : la vidéo ne donnera pas d'image (pas de `ffmpeg`, pas démarrée, arrêtée sur une erreur), pour que sa vignette cesse de la demander. `ffmpeg` cherché une fois (`find_ffmpeg`) : `SOFTLIGHT_FFMPEG`, puis à côté du programme (copie portable), puis le PATH, puis sur macOS `/opt/homebrew/bin`, `/usr/local/bin` (Homebrew) et `/opt/local/bin` (MacPorts) ; `ffmpeg_missing` pour l'inspecteur. `video_error` : la raison d'une vidéo illisible, montrée par l'inspecteur du média (« Vidéo illisible : … ») ; une vidéo en échec est réessayée quand elle est redemandée après la pause de 2 s. `ffmpeg` est lancé sans fenêtre de console (`without_console`, `CREATE_NO_WINDOW` sur Windows) : sinon une version release, qui n'a pas de console, ouvrait un terminal par vidéo devant softlight. | `layers.rs` (`draw_media`) ; `inspector.rs`. |
| `assets/video_stream.rs` | Ce que renvoie le processus `ffmpeg` d'une vidéo, lu sans `ffmpeg` pour que les tests le simulent : les images PAM (`FrameReader`, chacune avec sa taille, bornée), les premières lignes d'erreur (`first_lines`), et l'état du lecteur (`VideoState` : démarrage, lecture, échec). `failure_reason` traduit en français : fichier introuvable, fichier incomplet ou abîmé, fichier abîmé ou format inconnu, pas d'image dans ce fichier, accès refusé ; sinon le message de `ffmpeg`, raccourci. | `assets.rs` : fils de lecture d'une vidéo ; état lu par la fenêtre. |
| `render.rs` | Taille de calcul des images (`Quality` : Légère 640×360, Nette 1280×720, Full HD) et `byte()`. Rien à voir avec `sl_show::render`. | `layers.rs`, inspecteur de sortie, `model.rs`. |
| `warp.rs` | Perspective d'un quad (homographie ; `in_front` : devant l'horizon) et grille fine (`WarpGrid`). | `surfaces.rs`, `fine_mesh.rs`, inspecteur de surface ; `output_warp.rs` et `outputs/calibration.rs` (trapèze d'une sortie). |
| `fine_mesh.rs` | Maillage détaillé d'une surface avec découpes, grille fine ou bords adoucis (`geo`, `earcutr`). | `surface_draw.rs`. |
| `picture_fit.rs` | Placement de l'image dans la surface (Étirée, Remplie, Entière, zoom, décalage, rotation) : `Fit`, `PictureFrame`. | `surfaces.rs` ; appliqué par le shader de correction (`layers.rs`). |

#### D. Canevas : dessin et gestes

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `canvas.rs` | Vue centrale « Canevas » : `CanvasState` (cadrage gardé d'une image à l'autre ; `show_all` demande « Tout voir » ; `follow` suit un changement de taille du plateau ; à l'ouverture, « Tout voir » est refait tant que la fenêtre change de taille, jusqu'au premier zoom ou déplacement), sélection, lasso, glisser (projecteurs, surfaces, coins, sorties), dépôt d'un média (`drop_media`). Écrit `aids.view_center` à chaque image ; dessine en pointillés le contour tapé dans « Plateau ». Barre du plan : « Tout voir », pourcentage de zoom et pas de la grille (« 100 % · grille 1 m »). | `main.rs::central_view` (vue Canevas). |
| `canvas/view.rs` | La vue du plan, en fonctions pures testées sans fenêtre : `show_all` (le plateau et tout ce qui est posé, même à côté ; une position infinie est ignorée), `frame` (cadrer une zone), limites du zoom (plancher : tout le plan au quart de la vue, au moins 10 points par mètre comme avant ; plafond `CEILING` = 400 points par mètre), `navigate` (molette, pincement, deux doigts, bouton du milieu, Espace + glisser), `sort_scrolls` (trackpad ou molette d'après l'unité du défilement ; Ctrl ou ⌘ + molette laissé au zoom d'egui), pas de la grille (0,1 m à 50 km, `GRID_STEPS`), légende (`caption`, `zoom_label` : 100 % = le plateau remplit la vue) et compte hors plateau (`outside_stage`). Tests dans `canvas/view/tests.rs` : cadrage, limites du zoom, navigation, trackpad, pas de la grille. | `canvas.rs`, `canvas_draw.rs` (grille), barre du plan. |
| `canvas/menus.rs` | Menus du clic droit : sur un projecteur (son groupe, « Sélectionner les <modèle> (N) », le retrouver, revenir à la scène, nouvelle cue), sur une surface (« Ajuster » d'abord, « Zoomer sur la surface »), sur le cadre d'une sortie (`outputs::ops::output_menu`), sur le plan vide (ajouter des surfaces, « Tout voir », « Taille du plateau… », tout sélectionner). `group_of` : le groupe qu'un projecteur représente (double-clic, infobulle). | `canvas::canvas`, à chaque image, menu construit seulement s'il est ouvert. |
| `canvas_draw.rs` | `Transform` (mètres ⇄ écran), `Scene` (contexte de dessin), plateau et grille (son pas suit le zoom), projecteurs et faisceaux (dessin spot ou wash d'après le vrai type, `Show::fixture_look` ; couleur lue dans l'image pour le pixel mapping, par `pixel_map::fixture_color` ; une barre est dessinée avec les pixels de son type, dix hors patch, un seul trait d'une couleur pour un type sans pixels ; un projecteur du patch ne clignote pas et ne dessine ni prisme, ni frost, ni iris, ni gobo qu'il n'a pas ; un iris que rien ne règle est ouvert), lasso. De loin, les pixels d'une barre se touchent (un maillage, sans trait sombre entre eux), puis la barre devient un trait (moins d'un point par pixel, `bar_cells`) et chaque projecteur reste au moins un point : `element_body` et la taille minimale dans `element_rect`. | Canevas, sorties, dessin des surfaces. |
| `canvas_grab.rs` | Attraper et placer les coins : grande zone, aimant et guides, mode fin, flèches du clavier. | `canvas.rs`, `surface_draw.rs`. |
| `surface_draw.rs` | Dessin des surfaces (maillage texturé, `surface_mesh`) et de leurs poignées. | `canvas.rs`, `output_view.rs`. |
| `pen.rs` | Outil stylo point par point : quad, forme libre, découpe ; aimants. | `canvas.rs`, quand `show.aids.pen` est actif. |
| `svg.rs` | Import (`usvg`) et export SVG des formes. Import au milieu de la vue, ramené à 8 m de large au plus (`IMPORT_WIDTH`) et à 80 % du plateau au plus (`IMPORT_STAGE_SHARE`). `export` prend le plateau comme page. Lecture séparée de la pose : `read_file` et `drawing` (disque et analyse, sans le show, hors verrou), `place` et `import_read` (sous le verrou) ; `import_file` fait les deux pour un fichier déposé. `import_with_dialog` et `export_with_dialog` ne font que demander le dialogue (`deferred::ask`). | Palette (`ImportSvg`, `ExportSvg`), fichiers déposés, inspecteur ; `deferred.rs`. |
| `surface_fit_ui.rs` | Actions « Ajuster » (clic droit et inspecteur). | `canvas.rs`, `inspector.rs`. |

#### E. Panneaux

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `bars.rs` | Barre du haut : menu ☰ (`FileAction` ; en Live, « Ouvrir… » et « Enregistrer sous… » sont grisés, avec la raison au survol), Édition/Live, vues Canevas/Patch/Interfaces, tempo, bouton **Vidéo** (`video_on`), bouton **DMX** (interrupteur dans tous les états : `DmxState` Off, Sending, Failed), master, NOIR. Barre d'état : l'avertissement de la carte logicielle en premier (`card_warning`, un clic ouvre Performances), DMX (`DmxLink`), nodes, boîtiers USB (reconnus, adaptateurs FTDI, boîtiers en attente : `Links`), images/s (un clic ouvre la fenêtre Performances : `status_bar` le renvoie ; en orange avec « arrière-plan » quand softlight est ralenti derrière un autre programme : `frame_rate_text`) et plafond, état du fichier. | `main.rs::draw_panels`, à chaque image. |
| `sidebar.rs` | Colonne de gauche : onglets Surfaces, Lyres, Fixes, Groupes, Sorties, Médias (`TABS`, avec l'infobulle de Lyres et de Fixes) ; `kind_icon` (une icône de lyre pour toutes les lyres). Les onglets Lyres et Fixes sont dessinés par `sidebar/fixture_list.rs`. Un clic sur un média le sélectionne, un glisser l'emporte (`MediaDrag`). Vignettes de `Layers`. | `draw_panels`. |
| `sidebar/fixture_list.rs` | Onglets Lyres et Fixes : « Ajouter des projecteurs » (`add_fixtures::request`), groupes de l'onglet, « Nouveau groupe avec la sélection » (nom du modèle, ou « Lyres N » / « Fixes N »), pastilles par modèle (« Tout 48 · MegaPointe 16 · … », au moins deux ; n'agissent que sur l'affichage), titres par modèle avec « Sélectionner les N », recherche par nom. L'ordre des projecteurs du show ne bouge pas. | `sidebar::side_bar`, à chaque image, onglet Lyres ou Fixes ouvert. |
| `inspector.rs` | Colonne de droite : aiguille selon `show.focus` ; panneaux média (avertit si `ffmpeg` manque pour une vidéo, ou « Vidéo illisible : » et la raison, `Assets::video_error`), surface, scène, cue. | `draw_panels`. |
| `inspector_fixtures.rs` | Projecteurs sélectionnés : attributs par familles (sections repliables qui gardent leur état, dans la mémoire d'egui), puces d'origine, MIDI, tempo, pixel mapping. Un projecteur du patch montre ce que son vrai type a ; hors patch, son profil type. Sans sélection : la section « Plateau » (`inspector_stage.rs`). | `inspector.rs`. |
| `inspector_fixtures/rules.rs` | Règles de l'inspecteur, en fonctions pures : `rows`, une ligne par attribut qu'au moins un projecteur sélectionné a, et `Row::having`, les projecteurs qui l'ont (dans l'ordre de sélection). La valeur, l'effet au tempo, la touche MIDI et les presets de position n'agissent que sur eux ; la valeur affichée est celle du premier ; un compte discret (« 2/3 ») après la valeur quand tous ne l'ont pas. Strobe seulement hors patch. `color_labels`, `beyond_picture` (roue, CMY), `brightness_only`. Tests dans `inspector_fixtures/rules/tests.rs`. | `inspector_fixtures.rs`, à chaque image et sur les gestes. |
| `inspector_fixtures/header.rs` | En-tête : nom ou nombre, vrai type en gris (`type_line`), ou une pastille par modèle (« MegaPointe × 16 · MAC Aura XB × 24 » : clic = ne garder que lui, Maj + clic = le retirer) ; avertissement quand softlight ne peut pas régler la lumière d'un projecteur ; verrou ; « Revenir à la scène ». | `fixtures_panel`, à chaque image. |
| `inspector_fixtures/color.rs` | Section Couleur : le vrai système de couleur, les pastilles (elles colorent le plan, mais ne partent en DMX que vers rouge, vert, bleu et blanc : notes pour roue seule, CMY, pas de couleur, ambre au repos ; en pixel mapping, `picture_notes` : qui ne suit pas l'image en DMX, qui n'en prend que la luminosité) ; liste repliée « Autres canaux » (lecture seule). | `fixtures_panel`, à chaque image. |
| `inspector_stage.rs` | Section « Plateau » (rien de sélectionné, ou « Taille du plateau… ») : « Largeur », « Profondeur » (1 à 1000 m), « Point fixe » sur une grille 3 × 3, « Appliquer », « Annuler » ; grisée en Live. Les valeurs tapées attendent dans `aids.stage_edit`. | `inspector_fixtures::fixtures_panel`. |
| `inspector_groups.rs` | Groupes : liste de l'onglet et inspecteur. | `inspector.rs`, `sidebar.rs`. |
| `inspector_inputs.rs` | Lignes de réglages d'un média, lues dans son en-tête ISF. | `inspector.rs`, `inspector_surface.rs`. |
| `inspector_library.rs` | Nouveau matériau, dossier, ouverture dans un éditeur (Bloc-notes, `open -t`, `xdg-open`). | `inspector.rs`, `sidebar.rs`. |
| `inspector_surface.rs` | Réglages du média pour cette surface, correction de couleur, fusion. | `inspector.rs`. |
| `panels.rs` | Panneau du bas : menu (Scènes · Cues · Timelines, Liste de contrôle, Bibliothèque, éditeurs à venir, Moniteur DMX, Notes) ; moniteur DMX (512 canaux, noir appliqué comme à la sortie). Les notes sont `show.notes`, enregistrées avec le show. | `draw_panels` (reçoit `DesignApp.frames`). |
| `scenes_ui.rs` | Cartes de scènes et de cues, Go, fondu ; timeline à droite. Clic droit : « Assigner au MIDI ». | `panels.rs`. |
| `midi_list.rs` | La « Liste de contrôle » (chaque assignation : réglage, contrôle, effet modifiable, corbeille ; import) et le clic droit « Assigner au MIDI » (`assign_menu`, `entries`). | `panels.rs` ; `bars.rs`, `scenes_ui.rs`, `inspector.rs`. |
| `timeline_ui.rs` | Éditeur de timeline : règle, couloirs, clés, tête de lecture. « Animer un réglage » propose les vrais réglages de chaque projecteur, pour les 8 premiers de la sélection (le menu le dit). | `scenes_ui.rs`. |
| `palette.rs` | `Action` (tout ce qu'un raccourci ou la palette peut faire, dont `ToggleVideo`, `ShowAll` « Tout voir » sur Origine, et `SelectModel` « Sélectionner les <modèle> (N) », `Performances`, et `Output` pour la sortie ouverte dans l'inspecteur : `outputs::ops::palette_entries`), palette (Ctrl+K), aide (F1) ; les gestes du plan de l'aide diffèrent sur Mac (trackpad d'abord : `canvas_keys`). | `main.rs`. |
| `dialogs.rs` | Questions qui bloquent : changements non enregistrés, copie de secours trouvée. | `files.rs`. |
| `widgets.rs` | Composants communs : en-têtes, boutons, puces, ligne de réglage avec MIDI et tempo (`setting_row`). | Tous les panneaux. |
| `theme.rs` | Couleurs, espacements, polices ; `apply`. | Tous les panneaux. |

#### F. Sorties vidéo

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `outputs.rs` | `Output` (zone du plan, taille de l'image, destination, écran attendu `awaited_screen`, calage `OutputSettings`, mur LED `led`) ; `OutputKind` (« Vidéoprojecteur », « Écran LED ») et `set_kind` ; `Destination` (aperçu, fenêtre de test, écran) ; `Pattern` (mires, `offered` par type) ; `placed_picture` (place d'un mur pixel pour pixel), `real_size` (zone imposée par le pas de pixel : plus de poignées sur le plan), `screen_is` (l'entrée du processeur suit son écran), `set_resolution` (le trapèze garde sa forme), `repair` (valeurs d'un fichier de show remises dans les bornes à l'ouverture, avec un avertissement : `document.rs`) ; `outputs_on_screens` ; cadres bleus sur le plan ; liste de l'onglet Sorties (clic droit : `ops`) ; sorties de démo. | Canevas, inspecteur de sortie, `output_window.rs`, `document.rs`, `bars.rs`. |
| `outputs/calibration.rs` | Le calage et ses calculs, testés sans fenêtre : `OutputSettings` (luminosité, rotation, miroirs, mire, `edges`, gamma, niveau de noir, trapèze, retard) ; lecture des shows d'avant le 24 novembre 2026 (`Saved` : fondu gauche et droite, une courbe droite) ; `Edge`/`Edges` (largeur et courbe par côté ; `inner` : hors des fondus, où le noir est relevé), `Side` et `sent_side` (côté du plan → côté de l'image envoyée, selon rotation et miroirs), `Keystone` (coins en pixels, `fits` : la perspective reste vraie). Rampe d'un fondu : celle de Paul Bourke (`share`, `multiplier`), coupée en morceaux assez fins pour qu'aucune marche ne se voie (`ramp_stops`). Tout passe par le mélange ordinaire d'egui, prouvé exact dans l'en-tête et par les tests (`overlay`) : noir et transparence pour les fondus, blanc au niveau voulu pour le noir relevé, qui ne baisse jamais le blanc. | `output_view.rs`, `inspector_output/projector.rs`, `outputs/ops.rs`. |
| `outputs/led_wall.rs` | `LedWall` : dalles (colonnes × rangées, pixels par dalle), pas de pixel (`real_size`), entrée du processeur et position (`pixel_exact`) ; `from_picture` (mur d'un show d'avant, mis à l'échelle) ; `repaired` (valeurs d'un fichier ramenées dans les bornes) ; `placed` et `input_frame` (place du mur dans l'image du processeur, sans mise à l'échelle) ; `cabinets` (numérotées rangée par rangée). | `outputs.rs`, `output_view/patterns.rs`, `inspector_output/led.rs`. |
| `outputs/ops.rs` | Actions sur une sortie : `OutputAction` (dupliquer, supprimer, changer de type, fondu depuis le recouvrement), `refusal` (Live, cadenas), `run`, `delete` (renumérote `Focus`), `duplicate` ; `overlaps` et `edges_from_overlap` (« Calculer depuis le recouvrement ») ; `palette_entries`, `output_menu`. | Liste des sorties, inspecteur, clic droit du plan (`canvas/menus.rs`), palette (`Action::Output`), `main.rs::run`. |
| `outputs/tests.rs` | Tests de `outputs.rs` : zones, types, murs LED, ce qu'un changement de résolution garde, et les sorties à travers le fichier de show (nouveaux champs, show d'avant, valeurs impossibles). | `cargo test`. |
| `output_view.rs` | Dessine la zone d'une sortie dans un rectangle, avec son calage (rotation, miroirs, fondus des quatre côtés, luminosité, niveau de noir, puis trapèze) ou une mire ; un mur LED pixel pour pixel posé à sa place ; poignées du trapèze sur la vraie projection quand le curseur y est (C) ; une surface sans image y est noire. Même dessin pour l'aperçu (`draw`, qui peint d'abord un fond noir) et pour la vraie sortie (`draw_on_black`, sans fond : la fenêtre est déjà noire). | `inspector_output/preview.rs`, `output_window.rs`. |
| `output_view/patterns.rs` | Mires : grille (coins aux couleurs des poignées du trapèze), blanc, couleurs, dalles numérotées d'un mur LED. | `output_view.rs`. |
| `output_view/gpu_tests.rs` | Tests du dessin d'une sortie sur la vraie carte graphique, sans fenêtre, avec le moteur de rendu d'eframe, pixel par pixel : le niveau de noir relève le noir sans baisser le blanc ; un fondu suit sa courbe sans marche ; deux vidéoprojecteurs en recouvrement font une lumière égale ; un fondu courbé par le trapèze n'a aucune fente ; le trapèze pose les coins où on les a mis ; ses poignées se voient avec le curseur et jamais en Live ; un mur LED pixel pour pixel a des bords nets et du noir autour ; la mire des dalles est à sa place. Une seule carte ouverte pour tous, un test à la fois, attente bornée. Sautés sans carte graphique ; échouent avec `SOFTLIGHT_REQUIRE_GPU=1`. | `cargo test`. |
| `output_warp.rs` | Le trapèze au dessin : `Keystoned` (perspective d'une image vers ses coins déplacés), `bend_mesh` (chaque maillage coupé à l'image, puis en triangles assez petits pour suivre la perspective à 0,2 point près, chaque arête au même endroit pour les triangles voisins, au plus `BUDGET` triangles par vue) et `Sink` (là où dessine une vue : tout droit comme avant, ou courbé). | `output_view.rs`, à chaque image et par vue ; rien de plus quand le trapèze est plat. |
| `output_window.rs` | Écrans branchés (`monitors`, tailles en pixels : sur macOS les points sont convertis, `in_pixels`), écran inaccessible (`Monitor::usable` : sur macOS, « Unknown Display… ») ; identité d'un écran (`ScreenId` : nom, taille, rang), `find_screens`, `place_outputs` (donne aussi à un mur LED la taille de l'image de son processeur), `follow_screens` (une sortie suit son écran) ; `show_windows` : seulement bouton Vidéo allumé, une fenêtre plein écran par sortie, ouverte sans prendre le clavier (`with_active(false)`), jamais sur un écran inaccessible ; appelé sans le verrou, il le prend pour choisir la fenêtre suivante (`next_window`) et pour la dessiner (`DesignApp::draw_output` : Ctrl+B lu dedans et donné tout de suite à la sortie DMX, Échap la referme sauf en Live), jamais pendant qu'elle est affichée ; il rend le temps passé sous le verrou. `cleared_black` : une fenêtre de sortie est effacée en noir par eframe, son fond n'est pas peint. | `main.rs` (écrans au lancement), `between_frames.rs` (écrans toutes les 3 s, sans le verrou) ; `shell.rs::ui` (fenêtres à chaque image) ; `document.rs`. |
| `inspector_output.rs` | Inspecteur d'une sortie : type (`kind_choice`), aperçu, écran de diffusion (`choose_destination` : un vidéoprojecteur prend la taille de son écran, un mur LED garde la sienne), état d'envoi selon le bouton Vidéo, taille de l'image (vidéoprojecteur), calage commun, bouton pour relister les écrans, dupliquer et supprimer. Infobulles : « Miroir vertical » retourne l'image de haut en bas (un vidéoprojecteur accroché à l'envers demande « Rotation » 180°) ; « Rotation » 90° ou 270° pour un vidéoprojecteur posé sur le côté. | `inspector.rs`. |
| `inspector_output/preview.rs` | L'aperçu de la sortie, et ses coins de trapèze à glisser (bornés par `Keystone::fits` ; arrondis au pixel entier quand on les lâche) ; le contour de l'image du processeur pour un mur LED. | `inspector_output.rs`. |
| `inspector_output/projector.rs` | Trapèze (valeurs en pixels, « Remettre à plat »), fondus des quatre côtés, « Calculer depuis le recouvrement », niveau de noir. | `inspector_output.rs`. |
| `inspector_output/led.rs` | Dalles, pas de pixel, entrée du processeur, position, « Pixel pour pixel » ; réglages de vidéoprojecteur gardés d'avant un changement de type, et « Les retirer ». | `inspector_output.rs`. |

#### G. Patch réel et DMX

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `patch_bridge.rs` | Pont canevas → patch : la table partagée `ATTRIBUTES` (14 paires attribut du canevas → attribut du patch), `real_attribute`, `offered` (ce qu'un mode peut recevoir : exactement ce que `live_values` envoie et ce que l'inspecteur montre), `live_values`, `frames`, `sync_addresses`, `address_text`, `repair_links`, `light_controllable` (le mode a-t-il un gradateur, une couleur ou un blanc ?). Ajout : `add` (patch + plan + groupe en un pas d'annulation ; profil type d'après le vrai mode, `real_types::fallback_profile`), choix du groupe (`GroupChoice` : nouveau, existant, aucun ; `groups_in_tab`, `default_group`, `unique_group_name`, `new_group_name`). Strobe pas encore envoyé. | `main.rs::send_dmx` (chaque image) ; `add_fixtures.rs`, `patch_view.rs`, `files.rs` ; `real_types.rs` (`offered`). |
| `patch_bridge/light.rs` | Où va la lumière d'un projecteur, cellule par cellule : `Layout` (par type, dans `RealType::light` : canaux du projecteur, canaux de ses pixels, nombre de pixels, ce que le pixel mapping lui donne : `Follows`), `light_values` (intensité sur le gradateur ou dans la couleur ; couleur du projecteur, ou de l'image à l'endroit de chaque pixel ; luminosité pour un gradateur ou un blanc seuls ; roue et CMY ne suivent pas). Sans pixel mapping, des pixels tous pareils ne prennent qu'une valeur, celle du projecteur. | `patch_bridge::live_values`, à chaque tic. |
| `patch_bridge/old_shows.rs` | Test seulement : un show d'avant les pixels envoie exactement les mêmes trames (relevées avant le lot C). | `cargo test`. |
| `patch_bridge/rows.rs` | Où arrivent les projecteurs ajoutés : `place`, des rangées de 10 % à 90 % de la largeur du plateau, les lyres aux 9,5/12 de sa profondeur, les fixes aux 7,2/12 (les places d'avant sur 20 × 12 m), les rangées suivantes vers le public. Deux projecteurs d'une rangée ne se touchent pas (une barre tous les 1,25 m). Un nouveau lot se range à la suite de ceux de sa sorte, dans le patch ou non, et saute une rangée traversée par un autre projecteur. Jamais ramené dans le plateau. | `patch_bridge::add`. |
| `add_fixtures.rs` | Dialogue « Ajouter des projecteurs » : type (intégré ou GDTF), mode, nombre, numéros, adresses à la suite (univers suivant quand l'un est plein), « Onglet du canevas » (Lyres ou Fixes : suit le type, avec pan ou tilt → Lyres, jusqu'à un clic), groupe (par défaut un nouveau groupe au nom des projecteurs). Ouvert par `request` depuis un onglet, ou par la vue Patch (l'onglet suit aussi le type). « Fichier GDTF… » demande le dialogue (`deferred::ask`) ; le fichier est lu hors verrou, puis `gdtf_read` ajoute le type au patch. Le menu des types propose aussi les types intégrés que ce patch n'a pas (`missing_built_ins` : show enregistré avant eux) ; en choisir un l'ajoute au patch (`take_type`). | `main.rs`, à chaque image tant qu'il est ouvert ; `deferred.rs`. |
| `patch_view.rs` | Vue « Patch » : liste, ajout, suppression, réadressage (appliqué quand on lâche le nombre) ; avertit pour un mode dont softlight ne peut pas régler la lumière ; annuler et refaire du patch (les seuls de l'application). | `main.rs::central_view` (vue Patch). |
| `dmx_output.rs` | `DmxOutput` : la sortie DMX vue de la fenêtre. Interrupteur `on` (`is_on`) : arrêtée au lancement, le bouton bascule sur cet état seul. Partie réseau ouverte seulement s'il y a des destinations réseau (`open_network`, `Status::Unused` sinon), `restart_network`, `network_down`, `is_healthy`. Boîtiers : `boxes` (un `UsbOutput` par boîtier), `closing` (lumière coupée puis fil arrêté), `starting` (attend que l'ancien fil ait lâché le boîtier), `close_later`, `usb_lines`, `usb_waiting`, `usb_error`. `directed` et `card_broadcast` : diffusion Art-Net par la carte choisie. `with_fading` : destination réseau retirée. `stop` : section 1.5. Constantes `DARK_BEFORE_STOP`, `DARK_WAIT_LIMIT`, `FADE_FOR`, `JOIN_WAIT`. | `tick.rs` (`Ticking::send`, `toggle_dmx`), `main.rs` (`draw_panels`, `replace_show`, `exit`) ; `network_rate` pour `perf_window.rs`. Toujours sous le verrou : `set_blackout` et `sync` aussi depuis le fil de lecture. |
| `dmx_output/tests.rs` | Tests de `dmx_output.rs` avec de faux boîtiers : dernière trame reçue à l'arrêt (boîtier lent, écriture ratée), destination retirée, changement de protocole sans double ouverture, sortie USB seule sans réseau, diffusion dirigée. | `cargo test`. |
| `dmx_routes.rs` | Section DMX de la vue Interfaces : état de la partie réseau, interrupteur, « Relancer le réseau » (`DmxAction`), carte réseau (avertissement sur Mac pour la diffusion), destinations par univers : boîtier USB (une sortie porte un seul univers, un boîtier un seul protocole ; `describe_usb`, `as_protocol`), node trouvé, diffusion, IP à la main, sACN. Modifie par `Command::SetOutputs` (annulable). | `interfaces_view.rs`. |

#### H. Matériel autour

L'ancien `usb.rs` a disparu : la reconnaissance et la liste des boîtiers sont dans `crates/sl-usbdmx`.

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `interfaces.rs` | `Interfaces` : fil « softlight interfaces » (cartes réseau et `sl_usbdmx::list` toutes les 3 s, `Watched`, liste périmée après 10 s : `STALE_AFTER`) et `Discovery`. Les listes sont rendues en `Arc`. | `main.rs` (créé au lancement, lu à chaque image). |
| `discovery.rs` | Fil « softlight découverte » : ArtPoll toutes les 3 s (diffusion, 2.255.255.255, 10.255.255.255 et la diffusion de chaque carte), nodes gardés 12 s, 256 au plus ; `cards()` (cartes réseau IPv4, avec leur adresse de diffusion). | `interfaces.rs` ; `dmx_output.rs::card_broadcast`. |
| `interfaces_midi.rs` | Section « Contrôleurs MIDI » de la vue Interfaces : voyant, état (`state_line`), « Utilisé », profil, « Suivre l'horloge MIDI ». | `interfaces_view.rs`, à chaque image de cette vue. |
| `interfaces_view.rs` | Vue « Interfaces » : la section DMX (`dmx_routes.rs`), écrans (inaccessibles signalés, sorties qui attendent leur écran), cartes (VPN et 169.254 signalés), nodes, boîtiers USB (état d'après la liste et d'après leur fil : `box_state` ; boîtiers attendus mais pas branchés), puis les contrôleurs MIDI (`interfaces_midi.rs`). | `main.rs::central_view` (vue Interfaces). |
| `threads.rs` | `Worker` : un fil de fond qu'on peut arrêter ; la fermeture n'attend pas plus d'1 s ; `has_ended` (fini, ou tombé sur une panique). `lock` : prendre un verrou même laissé par un fil qui a paniqué. | `interfaces.rs`, `discovery.rs`, `playback_thread.rs` ; `shell.rs`, `deferred.rs` (`lock`). |

#### I. Fichiers

| Fichier | Rôle | Appelé par / quand |
|---|---|---|
| `files.rs` | `Files` et des méthodes de `DesignApp` : ouvrir au lancement, Ctrl+N/O/S, enregistrer sous, questions, copie de secours, titre de la fenêtre, préférences ; `follow_close_request` et `check_file_state` (aussi fenêtre cachée), `keep_changes_on_exit`. Enregistrer se fait en trois temps : `save`/`save_as` préparent (`Session::prepare`) et déposent un `Deferred::Save` (avec ce qui attendait l'enregistrement : `then`), `deferred.rs` écrit hors verrou, `finish_save` note et poursuit ; de même `finish_recovery`, qui vérifie que la copie écrite est encore celle du show en place (`after_recovery` : sinon, ou pendant la fermeture, elle est supprimée par un `Deferred::DiscardCopy`) ; `open_picked` pour un show choisi dans le dialogue ou déposé. En Live, ce qui ouvrirait un dialogue de fichier est refusé avec une ligne dans la barre d'état (`opens_dialog`, `dialog_allowed`) : « Ouvrir… », « Enregistrer sous… », et « Enregistrer » pour un show sans fichier, y compris depuis la question « Enregistrer avant de… ». | `main.rs`, à chaque image (`file_shortcuts`, `follow_files`) et dans `hidden_work` ; `deferred.rs` (`apply_outcome`). |
| `session.rs` | `Session` : le fichier en cours, détection des changements (`Current` : texte du canevas + révision du patch), copie de secours (chaque minute, ou tout de suite à une fermeture sans question : `write_recovery_now`), parties inconnues gardées. `Snapshot` : un état du show prêt à être écrit sans rien d'autre (`write_to`, `write_recovery_to`) ; `prepare`, `saved_to`, `prepare_recovery`, `recovery_written` encadrent l'écriture faite hors verrou. Chaque session a un numéro (`id`), que ses `Snapshot` portent : `recovery_written_at` ne note une copie de secours que si elle vient de cette session, à l'endroit où elle range encore sa copie, et contient autre chose que le fichier du show ; deux shows sans titre rangent leur copie au même endroit, d'où le numéro. `discard_copy` supprime une copie devenue inutile. | `files.rs` ; `deferred.rs`. |
| `document.rs` | La partie « canevas » du fichier, en JSON versionné (`PART`, `FORMAT` = 3) : écriture, relecture, réparations (`repair_indices`, `repair_timelines`, `repair_positions` : position infinie ramenée à 0 ; taille de plateau impossible : `Stage::repaired`), matériaux de l'utilisateur par leur chemin dans le dossier des matériaux, écrans retrouvés par leur nom, notes, taille du plateau. | `files.rs`, `session.rs`. |
| `preferences.rs` | Dossiers du système (`Folders`) et `preferences.json` (dernier show). | `files.rs`. |
| `capture.rs` | Capture d'écran automatique (`SOFTLIGHT_APERCU`, `SOFTLIGHT_APERCU_VUE`, dont la vue `performances`) et journal des temps (`SOFTLIGHT_PERF_LOG` : rapport écrit 6 s après le lancement, `perf_log_due` ; écriture ratée : `perf_log_failed`, trois essais puis abandon), puis fermeture une fois tout écrit ; une image de contrôle dont toutes les fenêtres sont réduites ne dessine rien : elle se ferme quand même au bout de 20 s (`overdue_while_hidden`, lu par `hidden_work`). | `main.rs`. |
| `capture/scenario.rs` | Le scénario des images de contrôle, sorti de `main.rs` : ce que montre chaque vue avant l'image (`DesignApp::apply_capture_step`). | `main.rs::prepare_frame`, une fois, une seconde après le lancement. |

### 3.9 Données livrées avec le programme

| Chemin | Contenu |
|---|---|
| `apps/softlight/materials/*.fs` | 34 fichiers : 32 matériaux, flux live simulés et effets ISF, plus `interne-copie.fs` et `interne-correction.fs`. Inclus dans le programme par `builtin_shaders.rs`. |
| `apps/softlight/demo/` | Vidéos et images du show de démo (`data_paths::samples`). |
| `materiaux/` | ISF de l'utilisateur (`data_paths::materials`). |

Les deux dossiers sont trouvés au lancement (`data_paths.rs`, section 3.8 A). Seule une version debug garde un chemin figé à la compilation (`CARGO_MANIFEST_DIR`). Un show garde un matériau de l'utilisateur par son chemin dans ce dossier (section 4.3).

### 3.10 `spikes/`

| Dossier (paquet) | Rôle |
|---|---|
| `spikes/dmx-timing` (`spike-dmx-timing`) | Essai 1 : régularité d'Art-Net à 44 Hz. A décidé la priorité haute du fil DMX. |
| `spikes/ui-gpu` (`spike-ui`) | Essais 2 et 3 : interface egui dense, canevas GPU, échantillonnage de pixels LED, vidéo par `ffmpeg`. |
| `spikes/gdtf-import` (`spike-gdtf`) | Essai 4 : la crate `gdtf` refusait les fichiers 1.0, d'où `sl-gdtf`. Ses fichiers d'exemple servent aux tests de `sl-gdtf` (seul `Generic@RGBW8@test.gdtf` est dans Git). |
| `spikes/midi-io` (`spike-midi`) | Essai 5 : MIDI avec retour (`midir`). Repris par `crates/sl-midi`. |
| `spikes/ui-design` (`spike-ui-design`) | La maquette d'ergonomie, gardée telle quelle comme référence. `apps/softlight` en est la copie branchée sur le moteur. |

### 3.11 `docs/`

| Fichier | Contenu |
|---|---|
| `docs/cahier-des-charges.md` | Le cahier des charges ; règles de code en section 8. |
| `docs/etape-1.md` | Avancement de l'étape 1 et de la fusion maquette → logiciel (étapes 1 à 8), audit et revues du 15 novembre, lecture et DMX sur leur propre fil et revue du 16 novembre (avec les mesures), ce qui reste à décider. Le plus à jour. |
| `docs/softlight.md` | Mode d'emploi du logiciel : écran, onglets Lyres et Fixes, ajout de projecteurs, plan et plateau, inspecteur des projecteurs, sortie DMX (réseau et boîtiers USB), Vidéo, médias, noir, clavier, enregistrement, performances (lignes « Lecture » et « DMX »), démarrage impossible et fichier `softlight-erreur.txt`, emplacement des matériaux. |
| `docs/verification-mac.md` | Liste de vérification à suivre sur le Mac Apple Silicon (étape 7). |
| `docs/fiche-lyres-et-plateau.md` | Fiche de l'étape 8, faite le 15 novembre 2026 : un seul onglet Lyres, l'inspecteur d'après le vrai type, l'onglet « Fixes », le plateau à la taille du lieu et « Tout voir », les corrections vidéo ; plus tard, les réglages par type de sortie et les modes de lecture vidéo. Garde les décisions prises. |
| `docs/outil-de-test.md` | Mode d'emploi de `sl-test`, boîtiers USB compris. |
| `docs/interface.md` | Principes d'ergonomie, décrits sur la maquette figée ; une note dit en quoi le logiciel en diffère. |
| `docs/creer-des-effets.md` | Guide : surfaces, médias, projecteurs, scènes, cues (écrit pour la maquette, tenu à jour pour le logiciel). |
| `docs/materiaux-isf.md` | Écrire ses matériaux ISF. Il renvoie aux exemples de `spikes/ui-design/materials/` ; ceux du logiciel sont dans `apps/softlight/materials/`. |
| `docs/essais-techniques.md` | Résultats des essais et décisions prises. |

---

## 4. Le fichier de show

### 4.1 Identité et versions

Un show est un fichier `.softlight` : une base SQLite.

| Marque | Valeur | Où | Si elle ne va pas |
|---|---|---|---|
| `PRAGMA application_id` | `0x534C5348` (« SLSH ») | `crates/sl-store/src/lib.rs` (`APPLICATION_ID`) | « ce fichier n'est pas un show softlight » |
| `PRAGMA user_version` | `3` (depuis le 25 novembre 2026) | `crates/sl-store/src/lib.rs` (`SCHEMA_VERSION`) | Plus grand : « version plus récente », refusé. Inférieur à 1 : show endommagé. `1` : s'ouvre, sans destination USB. `1` et `2` : s'ouvrent, chaque canal et chaque valeur sur tout le projecteur (cellule 0) |
| Champ `format` du JSON « canevas » | `3` (depuis le 15 novembre 2026) | `apps/softlight/src/document.rs` (`FORMAT`) | Plus grand : refusé avec la raison (« canevas d'une version plus récente de softlight (format N) : mets softlight à jour »). Absent : refusé. `1` et `2` : s'ouvrent |

Les deux versions sont indépendantes : les tables (le patch) et le canevas évoluent chacun de leur côté. Un softlight plus ancien refuse un canevas de format 3 au lieu de perdre, au prochain enregistrement, ce qu'il ne connaît pas (`MovingHead`, la taille du plateau). Il ne relit pas non plus la copie de secours d'un show de format 3. Le PC et le Mac se mettent donc à jour ensemble.

Le format 3 a changé deux choses d'un coup : une seule sorte pour toutes les lyres (`MovingHead` ; `Spot` et `Wash` des formats 1 et 2 sont relus comme elle, `#[serde(alias)]` sur `model::Kind`), et la taille du plateau (`stage`). `LedBar` garde son nom enregistré.

### 4.2 Les tables (le patch réel)

Créées par `SCHEMA` dans `crates/sl-store/src/write.rs`, relues par `read.rs` et `routes.rs`.

| Table | Colonnes | Contenu |
|---|---|---|
| `meta` | `key`, `value` | `master` (master du patch, en texte) ; `interface` (IP de la carte réseau ; absente : choix du système) |
| `fixture_types` | `id`, `manufacturer`, `name` | Types de projecteurs, intégrés compris. `id` = position dans la liste (0, 1, 2… sans trou) |
| `modes` | `type_id`, `position`, `name` | Modes de chaque type |
| `channels` | `type_id`, `mode`, `position`, `attribute`, `offset`, `fine`, `home`, `cell` | Canaux d'un mode : attribut (nom stable de `names.rs`), décalage, 16 bits ou non, valeur de repos sur 16 bits, cellule (format 3 ; 0 = tout le projecteur, 1 à 512 = un pixel) |
| `fixtures` | `id`, `position`, `name`, `type_id`, `mode`, `universe`, `channel`, `x`, `y` | Projecteurs : numéro, ordre, type, mode, adresse (`NULL` pour les deux : pas adressé), position en mètres |
| `fixture_values` | `fixture_id`, `cell`, `attribute`, `value` | Valeurs 0..1 réglées dans le patch, par cellule (`cell` : format 3) |
| `routes` | `position`, `universe`, `kind`, `address`, `number` | Destinations réseau : `artnet` (IP du node, Port-Address) ou `sacn` (univers sACN ; IP unicast, ou `NULL` pour le multicast) |
| `usb_routes` | `position`, `universe`, `vendor`, `product`, `serial`, `protocol`, `port` | Destinations USB (format 2) : le boîtier par ses numéros et son numéro de série (jamais le port COM), le protocole (`Family::key()` : `pro`, `open-dmx`, `udmx`…), la sortie du boîtier (0 = la première) |
| `parts` | `name`, `content` | Parties texte de l'application. Aujourd'hui une seule : `canevas` |

À l'ouverture, tout est vérifié : numérotation sans trou, modes qui tiennent dans 512 canaux sans chevauchement ni pixel au-delà de 512 (`Mode::check`), valeur d'un pixel impossible, mêmes règles qu'au patch à la main (`Patch::check`), numéros en double, valeur d'un projecteur absent, IP illisible, univers 0, protocole de boîtier inconnu, plus de 4096 destinations (réseau et USB ensemble), sortie de boîtier impossible. Un show incohérent est refusé avec la raison, jamais lu à moitié.

### 4.3 La partie « canevas » (JSON)

Écrite par `document::to_text` et `to_saved_text`, relue par `document::from_text`, avec `serde_json`.

| Champ | Contenu |
|---|---|
| `format` | Version du canevas (3) |
| `groups` | Nom, sorte de projecteurs (`kind` : `MovingHead` ou `LedBar` ; `Spot` et `Wash` relus comme `MovingHead`) ou groupe mixte, membres, verrou |
| `elements` | Projecteurs du plan : nom, sorte (`kind`, mêmes valeurs), profil type (par son nom complet, qui ne change jamais ; il ne sert plus que de repli sans type lisible dans le patch), groupe (`null` possible depuis le format 2 : projecteur ajouté sans groupe), position, étiquette d'adresse, verrou, `fixture` (numéro dans le patch) |
| `stage` | Taille du plateau : `{width, depth}` en mètres (format 3). Absent : 20 × 12. Taille impossible (nulle, négative, plus de 1000 m, infinie) : ramenée dans les bornes, avec un avertissement |
| `surfaces` | Forme, masque, verrou, découpes, grille fine, bords adoucis, cadrage de l'image |
| `outputs` | Chaque sortie (`output`) et son écran (`screen` : `Preview`, `Window` ou `Screen` avec nom, largeur, hauteur, rang) |
| `library` | Chaque média : nom, origine (`BuiltIn(nom)`, `UserMaterial(chemin)`, `File(chemin)`), réglages par défaut. Depuis le format 2, `UserMaterial` est le chemin dans le dossier des matériaux |
| `live` | État en cours : liste de paires (réglage, valeur) |
| `scenes`, `cues` | Nom, état, timeline (et fondu pour une scène) |
| `bpm`, `master` | Tempo, master de la barre du haut |
| `midi` | Assignations MIDI (`assignments` : contrôle `device` ou `null` pour tout contrôleur, `channel`, `kind`, `number` ; cible `target` ; effet `behaviour`), réglages des contrôleurs (`devices` : nom, `on`, `profile`), `follow_clock`. Absent avant le vrai MIDI. Relu assignation par assignation (`MidiMap::read`) : une assignation illisible est laissée de côté avec un avertissement |
| `midi_map` | Assignations d'avant le vrai MIDI (« CC 7 »), relues comme ce contrôle sur tout contrôleur, canal 1 ; écrit vide depuis |
| `notes` | Texte du panneau Notes (format 2 ; absent d'un canevas plus ancien : notes vides) |

Trois choses sont enregistrées autrement qu'en mémoire :

- l'écran d'une sortie, par son nom, sa taille et son rang (`output_window::ScreenId`), car le système renumérote les écrans ;
- un média, par son origine, car son programme compilé ne s'enregistre pas. L'ordre de la bibliothèque est gardé : les scènes désignent les médias par leur position ;
- un matériau de l'utilisateur, par son chemin dans le dossier des matériaux, pour qu'un show retrouve le fichier sur un autre ordinateur ou après un déplacement du projet. Un chemin de format 1 (absolu), ou un chemin qui sort du dossier, laisse la place au fichier du même nom dans le dossier (`user_material_path`).

À la relecture :

- `repair_indices` : un projecteur dont le groupe manque reste sans groupe ; un groupe oublie les membres qui n'existent pas ;
- `repair_timelines` : une longueur hors de 0,25 à 32 temps est ramenée dans ces bornes ; une clé à une position impossible (infinie) est retirée ;
- `repair_positions` : un projecteur à une position impossible (infinie) revient à 0 ; `Stage::repaired` : une taille de plateau impossible revient dans les bornes ;
- une sortie dont l'écran manque attend en aperçu ; un fichier média ou un matériau absent, un intégré inconnu donnent un avertissement et gardent leur place ;
- les intégrés ajoutés depuis et les nouveaux matériaux de l'utilisateur vont en fin de bibliothèque ;
- puis `patch_bridge::repair_links` retire un second lien vers un même projecteur du patch.

Chaque réparation donne un avertissement ; à l'ouverture, la barre d'état montre le premier et le nombre des autres (`files.rs`, `load`).

### 4.4 Enregistrer, copie de secours, ouvrir

- Ctrl+S : `files.rs` (`save`) → `document::to_saved_text` (le JSON est relu avant d'écrire, pour attraper un NaN) → `Session::prepare` (un `Snapshot`) → après l'image, hors verrou : le dialogue « Enregistrer sous… » si le show n'a pas de fichier (pas en Live : l'enregistrement est alors refusé, section 1.2), puis `Snapshot::write_to` → `sl_store::save` → sous le verrou : `finish_save` (`Session::saved_to`, préférences, message, puis ce qui attendait l'enregistrement).
- `sl_store::save` écrit le show complet dans un fichier temporaire à côté (`concert.softlight.enregistrement-<pid>-<n>`), le ferme, puis le renomme par-dessus l'ancien. Après une panne, il reste l'ancien show ou le nouveau, jamais un mélange.
- Les parties que cette version ne connaît pas (écrites par une version plus récente) sont gardées et réécrites telles quelles (`Session.parts`).
- « Modifié » : le texte du canevas diffère de celui enregistré, ou la révision du patch a changé (`session::Current`).
- Copie de secours : `concert.softlight.secours` à côté du show, ou `sans-titre.softlight.secours` dans le dossier de données de softlight pour un show jamais enregistré. Écrite au plus une fois par minute et seulement si le show a changé, aussi quand la fenêtre est cachée, hors verrou (`prepare_recovery`, `Snapshot::write_recovery_to`, `finish_recovery`) ; écrite tout de suite si softlight se ferme sans la question (⌘Q, fin de session : `keep_changes_on_exit`) ; supprimée après un enregistrement ou une fermeture voulue, y compris quand son écriture finit juste après (une copie demandée dans la même image qu'un « Enregistrer avant de… » : `Session::recovery_written_at`, `Deferred::DiscardCopy`) ; proposée au lancement si elle est plus récente que le show (`session::pending_recovery`, `dialogs.rs`).
- Lancement : le dernier show (`preferences.json`, clé `dernier_show`) s'ouvre, sortie DMX et vidéo arrêtées.
- Dossiers (`preferences.rs`, `Folders`, crate `directories`) : réglages et données de softlight du système (Windows : sous `%APPDATA%\softlight` ; macOS : `~/Library/Application Support/softlight`).
- Ouvrir : `Session::open` → `sl_store::load` → `document::from_text` → `patch_bridge::repair_links` → `sl_show::Show::from_data` → `DesignApp::replace_show`, qui arrête la sortie DMX, oublie les images GPU et arrête les vidéos.

### 4.5 Pas enregistré, ou enregistré sans servir

- Pas enregistré : sélection, focus de l'inspecteur, onglet, vue, cadrage du plan, aides du plan (`aids` : centre de la vue, taille tapée dans « Plateau »), reflet du patch (`real_types`, refait à l'ouverture), noms courts des profils (`label`, `unpatched`), mode Édition/Live, noir (repart éteint), bouton Vidéo (`video_on`, éteint à chaque show ouvert), scène et cues en cours, qualité d'image (`render_quality`), état de la sortie DMX (toujours arrêtée à l'ouverture).
- Enregistré mais pas utilisé par l'application aujourd'hui : la table `fixture_values` (les valeurs viennent du canevas à chaque image), `meta.master` (le master appliqué est celui du canevas), `fixtures.x` et `fixtures.y` (la position utile est `Element.pos`, dans le JSON). Ils ne servent qu'au modèle `sl-show` seul et à ses tests.

### 4.6 Faire évoluer le format

- Nouveau champ dans une structure du canevas : mettre `#[serde(default)]` sur le champ (exemples : `Element.fixture`, `Document.notes`), sinon les anciens shows ne s'ouvrent plus. Les noms des champs et des variantes (`Setting`, `Value`, `Shape`…) sont écrits dans le fichier : les renommer casse les anciens shows. Si l'ancien format ne peut plus être lu tel quel, monter `document::FORMAT`, dire ce qui change dans son commentaire et convertir l'ancien format à la lecture.
- Nouvelle table ou colonne : `SCHEMA` (`write.rs`), lecture (`read.rs`, `routes.rs`), `SCHEMA_VERSION`, et la lecture de l'ancienne version (modèles : `USB_ROUTES_SINCE`, la table `usb_routes` n'est lue qu'à partir du format 2 ; `CELLS_SINCE`, la colonne `cell` qu'à partir du format 3). Tests dans `crates/sl-store/src/lib.rs`, dont `a_show_saved_before_usb_boxes_opens_without_usb_destinations`.
- Nouvelle partie texte : un nouveau nom dans `parts`, ajouté par `Session::file` (`session.rs`).

---

## 5. Où regarder pour…

1. **Ajouter un attribut de projecteur**
   - `crates/sl-show/src/fixture_type.rs` : `Attribute` ; `is_intensity` s'il donne de la lumière (master et noir).
   - `crates/sl-gdtf/src/attributes.rs` : nom GDTF → attribut.
   - `crates/sl-store/src/names.rs` : nom stable dans les deux sens, et le test `every_attribute_reads_back_the_same`.
   - Canevas : `apps/softlight/src/fixtures.rs` (`Attribute`, `Attribute::ALL`, `family`, `label`, `default_value`, profils), puis `patch_bridge.rs` (`ATTRIBUTES`) : `offered` et donc l'inspecteur, le plan et la timeline le suivent seuls (`real_types.rs`).
   - Attention : un nom stable déjà écrit dans des shows ne change plus. `fixtures::AttrSet` tient sur 16 bits et il y a déjà 16 attributs : l'élargir avant d'en ajouter un.
2. **Ajouter une sorte de destination réseau**
   - `crates/sl-dmx/src/` : le format du paquet, écrit sans allocation, avec ses tests.
   - `crates/sl-engine/src/routes.rs` (`Target`, `socket_address`) et `output.rs` (`send_frame`, tampon et numéro de séquence dans `FrameState`, `send_termination` si le protocole a un paquet de fin).
   - `crates/sl-store/src/routes.rs` : texte de `kind`, relecture validée.
   - `apps/softlight/src/dmx_routes.rs` : menu « + Destination » (`add_menu`), `describe` ; `dmx_output.rs::directed` si elle passe par la diffusion.
   - Attention : le fil réseau ne doit ni allouer ni bloquer.
3. **Ajouter une famille de boîtiers USB**
   - `crates/sl-usbdmx/src/family.rs` : une variante de `Family` (`ALL`, `key`, `label`, `supported`) et sa reconnaissance (`recognise`), avec ses tests.
   - Un module `<famille>.rs` : `open(id)` qui rend un `Box<dyn Driver>`, et `impl Driver` (`send` sans allocation, `period`, `ports`), par `serial.rs`, `hid.rs` ou `raw_usb.rs`.
   - `lib.rs` : `pub mod` et la branche de `open`. `list.rs::access` : ce que l'utilisateur doit faire avant (pilote, Zadig…).
   - Application : `dmx_routes.rs::as_protocol` si le boîtier peut être confondu avec un autre ; affichage dans `interfaces_view.rs` ; compteur de la barre d'état (`bars.rs`, `Links`, rempli par `main.rs::links`).
   - `apps/sl-test/src/usb.rs` : le message d'erreur de `--protocole` liste les clés à la main.
   - Rien à changer dans `sl-engine` : un fil par boîtier, quel qu'il soit.
   - Attention : `Family::key` est écrite dans les shows (`usb_routes.protocol`) ; `MAX_PORTS` (4) borne les sorties d'un boîtier.
4. **Ajouter une catégorie de bibliothèque**
   - `apps/softlight/src/media.rs` : `Category` (`ALL`, `label`, `explanation`), puis le classement (`ShaderSource::category` pour un ISF, `from_file` pour un fichier).
   - `sidebar.rs` : `category_icon`, filtre de l'onglet Médias.
   - `layers.rs` (`draw_media`) si elle se dessine autrement ; `document.rs` (`SavedOrigin`) si elle a une nouvelle origine.
5. **Ajouter un réglage de sortie vidéo**
   - `apps/softlight/src/outputs/calibration.rs` : `OutputSettings` et son `Default`, et `Saved` (ce qui est lu d'un fichier) avec `#[serde(default)]` sur le champ.
   - `inspector_output.rs` (commun), `inspector_output/projector.rs` ou `inspector_output/led.rs` : le contrôle ; `output_view.rs` : l'effet sur l'image.
   - Pour mémoire : `latency_ms` se règle mais n'est pas appliqué.
6. **Ajouter un raccourci clavier**
   - Touche seule ou Ctrl : `main.rs::shortcuts` (touches de scène : `keys::pressed_in_place`, par la place de la touche ; pendant un dessin au stylo, seule Origine passe : `keys::while_drawing`). Fichiers : `files.rs::file_shortcuts`. Sûreté : `keys::safety_shortcuts` (Ctrl+B, aussi lu dans `output_window::show_windows`).
   - Nouvelle action : `palette.rs` (`Action`, et `actions` pour son libellé et le texte du raccourci), puis `main.rs::run`.
   - Touches déjà prises : Ctrl+B ; Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Maj+S ; Ctrl+K, Ctrl+Alt+S, Ctrl+U, Ctrl+A, Maj+Q, 1 à 9, F1, G, T (Tap tempo), L, E, Origine (« Tout voir », aussi pendant le dessin), Q, P, C, Suppr et Retour arrière (surface), Échap ; `pen.rs` (Entrée, Retour arrière, Échap pendant le dessin), `canvas_grab.rs` (flèches), `canvas.rs` (Espace), fenêtres de sortie (Échap en Édition, Ctrl+B). Pas de Ctrl+Z aujourd'hui.
7. **Ajouter un champ enregistré**
   - Canevas : le champ dans sa structure (`model.rs`, `surfaces.rs`, `outputs.rs`, `state.rs`, `timeline.rs`…) avec `#[serde(default)]`. Pour un champ de `model::Show` lui-même : `document.rs` (`Document`, `DocumentRef`, `to_text`, `from_text`), comme `notes` et `stage`.
   - Patch : `sl_show::ShowData`, puis `crates/sl-store` (section 4.6).
   - Vérifier : tests `the_demo_show_comes_back_the_same` (`document.rs`) et `the_demo_show_goes_through_a_real_file_unchanged` (`session.rs`).
8. **Ajouter un réglage que scènes, cues et timelines peuvent changer**
   - `state.rs` : `Setting`.
   - `model.rs` : `surface_of` et `fixture_of`, `effect_setting` (effet au tempo).
   - `model/settings.rs` : `setting_label`, `animatable_settings` ; `model/playback.rs` : `resting_value` (s'il doit se fondre), `effect_target` ; `model/surface_ops.rs` : `rebind_surface`, `swap_surface_settings`.
   - L'inspecteur qui l'affiche (`widgets::setting_row` donne la puce, le MIDI et le tempo) ; s'il doit partir en DMX : `patch_bridge.rs`.
9. **Ajouter un type de projecteur intégré**
   - `crates/sl-show/src/builtin.rs` : à la fin de `types()`, avec sa constante d'index.
   - Attention : un show enregistré garde ses propres types (copiés dans le fichier) ; le dialogue d'ajout lui propose le type nouveau (`add_fixtures.rs`, `missing_built_ins`, reconnu au fabricant et au nom), qui n'entre dans son patch que choisi. Les types sont repérés par leur position : ne pas réordonner.
10. **Changer ce qu'un projecteur reçoit du canevas** (intensité, couleur, RGBW, pixel mapping)
    - `apps/softlight/src/patch_bridge/light.rs` (intensité, couleur, pixels : `Layout`, `light_values` et ses tests), `pixel_map.rs` (couleur de l'image), `patch_bridge.rs` (`live_values`, les autres attributs), puis `crates/sl-show/src/render.rs` (master, 8 ou 16 bits).
    - Attention : le plan et le DMX doivent demander la couleur à la même fonction, aux mêmes points (`pixel_map::fixture_color`, `cell_point`). Test à garder vert : `patch_bridge/old_shows.rs`.
11. **Changer la cadence ou le comportement de la sortie DMX**
    - Réseau : `crates/sl-engine/src/output.rs` (`DEFAULT_RATE_HZ`, `run`, `send_frame`, `send_termination`).
    - Boîtiers : `crates/sl-engine/src/usb_output.rs` (`RETRY_EVERY`, `QUICK_RETRIES`, `DARK_WRITES`, `Sender`) ; la cadence de chaque boîtier est celle de son pilote (`Driver::period`).
    - Fenêtre : `apps/softlight/src/dmx_output.rs` (`start`, `stop`, `sync`, `DARK_BEFORE_STOP`, `DARK_WAIT_LIMIT`, `FADE_FOR`, `JOIN_WAIT`) et ses tests (`dmx_output/tests.rs`).
12. **Mieux lire les GDTF** (DMXBreak, roues)
    - `crates/sl-gdtf/src/description.rs` ; les cellules répétées : `geometry.rs` et `cells.rs` ; fichiers d'essai dans `spikes/gdtf-import/` ; contrôle à la main avec `sl-test lire-gdtf`.
13. **Livrer un matériau ou un effet**
    - Le fichier dans `apps/softlight/materials/`, puis une ligne dans `builtin_shaders.rs` (`BUILTIN`).
    - Attention : le nom affiché sert d'identité dans les shows enregistrés (`document.rs`). Le renommer donne « matériau intégré inconnu » à l'ouverture des anciens shows.
14. **Ajouter un panneau du bas**
    - `panels.rs` : `BottomPanel` (`ALL`, `label`, `icon`) et `bottom_panel`.
15. **Ajouter un onglet à gauche ou une vue centrale**
    - Onglet : `model.rs` (`Tab`), `sidebar.rs` (`TABS`, `side_bar`, `tab_count`), `edit_rules.rs` (`tab_allows`, `plan_scope`). Pour un onglet de projecteurs, aussi `model.rs` (`Kind`, enregistré : section 4.6), `sidebar/fixture_list.rs`, `fixture_models.rs`, `add_fixtures.rs` (« Onglet du canevas ») et `patch_bridge.rs` (`groups_in_tab`).
    - Vue : `model.rs` (`View` ; la vue Interfaces s'appelle `View::Outputs`), `bars.rs` (`view_tabs`), `main.rs::central_view`.
16. **Écrans et sorties vidéo qui changent de place**
    - `output_window.rs` (`monitors`, `in_pixels`, `Monitor::usable`, `find_screens`, `follow_screens`, `window_builder`, `show_windows`), `main.rs` (`SCREENS_EVERY`, `follow_screens`), `document.rs` (`saved_screen`, `restored_outputs`), bouton Vidéo (`bars.rs`, `show.video_on`).
17. **Copie de secours, question avant de fermer**
    - `session.rs` (`RECOVERY_EVERY`, noms des copies, `write_recovery_now`), `files.rs` (`CHECK_EVERY`, `follow_files`, `follow_close_request`, `check_file_state`, `keep_changes_on_exit`), `dialogs.rs`, `main.rs::hidden_work` (fenêtre cachée), `deferred.rs` (écriture hors verrou).
18. **Vérifier l'écran sans personne devant**
    - `capture.rs` : `SOFTLIGHT_APERCU=fichier.png`, et `SOFTLIGHT_APERCU_VUE` parmi `vide`, `help`, `palette`, `surface`, `media`, `look`, `output`, `warp`, `fit`, `group`, `spots` (« Lyres face » dans Lyres), `lyres` (les 14 lyres de la démo), `interfaces`, `patch` (deux lyres et une barre du patch, groupe « Lyres test »), `plateau` (60 × 40 m, « Tout voir »), `inspecteur` (sélection mixte) ; sans vue : l'onglet Lyres avec « Lyres contre » sélectionné. Le scénario est dans `capture/scenario.rs` (`apply_capture_step`).
19. **Comprendre pourquoi un node ou un boîtier ne reçoit rien**
    - Ce que la vue Interfaces affiche : `interfaces_view.rs` (`box_state`), `dmx_routes.rs` (`state_line`, `usb_state`), `dmx_output.rs` (`status`, `usb_lines`).
    - Les raisons et ce qu'il faut faire : `sl-usbdmx/src/list.rs` (`Access`), `driver.rs` (`UsbError`), `serial.rs` (port COM manquant), `raw_usb.rs` (`ZADIG_HINT`).
    - Sans l'interface : `sl-test decouvrir`, `canal`, `chenillard`, `usb`, `usb-chenillard` (`docs/outil-de-test.md`).
20. **Toucher à la sûreté de la lumière** (noir, arrêt)
    - `keys.rs::safety_shortcuts` et `output_window::show_windows` (Ctrl+B partout) ; `dmx_output.rs::stop` (section 1.5) ; `usb_output.rs` (`has_gone_dark`, `UsbStart`, `DARK_WRITES`) ; `output.rs::send_termination` ; `frames.rs::blacked_out_into`.
    - Tests à garder verts : `dmx_output/tests.rs`, les tests de `usb_output.rs` et de `output.rs`, `keys.rs::the_blackout_key_works_while_a_name_is_typed`.
21. **Changer la vue du plan ou le plateau**
    - Cadrage, zoom, gestes, grille, légende : `canvas/view.rs` et ses tests (`canvas/view/tests.rs`) ; `canvas.rs` (`CanvasState`, barre du plan) ; dessin : `canvas_draw.rs`.
    - Taille du plateau : `model/stage.rs` (`Stage`, `Anchor`, `Show::resize_stage`, `new_item_center`), `inspector_stage.rs`, `canvas/menus.rs` (« Taille du plateau… »), `document.rs` (`stage`).
    - Attention : `resize_stage` est la seule exception aux verrous (`edit_rules.rs`) ; un aller-retour de taille avec le même point fixe doit tout remettre en place.
22. **Changer ce que l'inspecteur montre d'un projecteur**
    - Ce qu'un type a : `real_types.rs` et `real_types/channels.rs` (couleur, autres canaux), d'après `patch_bridge::offered`.
    - Les lignes et la sélection mixte : `inspector_fixtures/rules.rs` et ses tests ; en-tête : `inspector_fixtures/header.rs` ; couleur et « Autres canaux » : `inspector_fixtures/color.rs`.
    - Attention : l'inspecteur et le DMX lisent la même table (`ATTRIBUTES`, `offered`) ; ne pas en faire une seconde.
23. **Toucher au rythme de la lumière (lecture et DMX), ou ajouter un dialogue de fichier**
    - Le tic : `tick.rs` (`Ticking::tick`, `send_dmx`) ; qui le fait et quand : `playback_thread.rs` (`decide`, `next_slot`, `STEP`, `RECENT`) et `main.rs::frame` (fin d'image) ; le verrou : `shell.rs` (et `output_window::show_windows` pour les fenêtres de sortie).
    - Vérifier : fenêtre « Performances », lignes « Lecture » et « DMX » ; sans personne devant, `SOFTLIGHT_PERF_LOG=rapport.txt` avec `SOFTLIGHT_GPU=cpu` (fenêtre à 1 ou 2 images/s : la ligne « Lecture » doit dire environ 50 calculs/s par le fil et un écart proche de 20 ms), et `SOFTLIGHT_TEST_SORTIE=3` pour les fenêtres de sortie. Lire dans le rapport la ligne « Premier plan » : mesuré en arrière-plan, un rapport peut montrer la limite du pilote (30, 20, 15 images/s avec 1, 2, 3 sorties) et non le rythme de softlight ; la ligne « dont verrou tenu » doit rester à quelques millisecondes.
    - Un nouveau dialogue de fichier, ou une écriture sur disque : jamais dans `frame`. Ajouter un cas à `deferred::Deferred` et à `Outcome`, le lancer dans `Deferred::run`, l'appliquer dans `apply_outcome` ; une vue le demande par `deferred::ask`. Un dialogue ne doit pas s'ouvrir en Live : passer par `Show::file_dialogs_allowed` (`Rules::allow` pour une demande d'une vue, `DesignApp::dialog_allowed` dans `files.rs`). Dans `apply_outcome`, ne pas supposer que le show est encore celui de la demande.
    - Quelque chose à relire régulièrement autour de l'ordinateur (appel au système, dossier) : `between_frames.rs`, sur le modèle des écrans et des matériaux (`without_lock`).
    - Attention : rien de ce qui attend (dialogue, disque, appel au système, écran, `thread::sleep`) sous le verrou ; ne jamais prendre le verrou deux fois sur le même fil ; le fil de lecture ne touche ni la fenêtre, ni le GPU, ni les fichiers. Exception connue et gardée : la réouverture de la partie réseau quand la carte change (120 ms, section 1.2). Une attente réveillable (`Condvar`, `park_timeout`) arrondit 20 ms à 31 ms sur Windows : garder `thread::sleep`.
    - Tests à garder verts : ceux de `playback_thread.rs`, `tick.rs`, `deferred.rs`, `between_frames.rs`, `files.rs`, `perf.rs` (`TickLog`), `model/tests.rs::time_never_goes_backwards_for_the_show`.
24. **Ajouter un profil de contrôleur MIDI, ou une cible assignable**
    - Profil : un fichier `crates/sl-midi/profiles/<modèle>.json` (modèle : `mackie-control.json` ; champs dans `profile.rs`), une ligne dans `builtin.rs` (`FILES`) et un test de ses octets au même endroit. Ce qui n'a pas été vérifié sur l'appareil va dans `uncertain`.
    - Cible : une variante de `Drives` (`midi/targets.rs` : `unit`, `set_unit`, `fire`, `led`, `exists`), son nom dans `Show::midi_label`, et son clic droit (`midi_list::assign_menu`). Une cible qui désigne quelque chose par son numéro suit les suppressions (`MidiMap::scene_deleted`, `rebind_settings`).
    - Effet : `sl_midi::behaviour`, puis `midi/input.rs::act` ; défauts et choix : `midi/assignments.rs` (`default_behaviour`, `behaviours_for`).
    - Attention : `Midi::input` et `Midi::feedback` tournent dans le tic, sous le verrou : rien qui attende ; le retour passe toujours par un `Gate`.

---

## 6. Ce qui reste à faire ou à décider

Seulement ce que le code ou `docs/etape-1.md` disent.

| Sujet | Où c'est dit |
|---|---|
| Strobe pas envoyé en DMX (le sens du canal dépend du projecteur) | En-tête de `patch_bridge.rs` ; `etape-1.md`, étape 4 |
| Pixel mapping : une lyre à roue ou CMY ne suit pas l'image (fiche GDTF, lot 3) ; la surface du dessus seulement, sans bords adoucis, fusion ni mélange ; une barre est toujours horizontale et longue de 1,10 m sur le plan (sa vraie taille et son angle ne sont pas lus) ; les têtes d'une multi-têtes prennent toutes la couleur au centre ; l'image est réduite par un point lu tous les 5 à 8 pixels, sans moyenne : un détail plus fin (étoiles, grain d'une vidéo) peut scintiller sur les pixels | `patch_bridge/light.rs`, `pixel_map.rs`, `canvas_draw.rs`, `layers.rs` |
| Inspecteur : les réglages du vrai type, mais seulement parmi les 15 que softlight pilote (en partie fait). Les autres canaux sont listés sans réglage (« Autres canaux »). Tous les canaux GDTF (CMY, couteaux, roue d'animation, vrai shutter et strobe, noms des emplacements de roues, degrés de zoom et de pan) viendront dans une fiche à part | `real_types/channels.rs`, `inspector_fixtures/color.rs` ; `fiche-lyres-et-plateau.md` |
| Plan : un PAR de l'onglet Fixes est dessiné comme une barre (la forme des appareils n'est pas lue dans le GDTF) ; un même pourcentage de zoom n'ouvre pas pareil sur deux modèles | `canvas_draw.rs` ; `fiche-lyres-et-plateau.md` |
| GDTF : canaux sur une deuxième adresse (DMXBreak), roues de gobos et de couleurs détaillées ; les modes pixels n'ont été essayés que sur des fichiers écrits pour les tests et un vrai fichier transformé (aucun fichier d'essai n'a de `GeometryReference`) | `sl-gdtf/src/description.rs` ; `etape-1.md` |
| Boîtiers USB écrits, pas encore essayés sur un vrai boîtier ; second univers de l'ENTTEC Pro Mk2 non piloté ; Nicolaudie jamais piloté (licence) | `etape-1.md`, étape 5 ; `interfaces_view.rs` ; `sl-usbdmx/src/family.rs` |
| Vérification sur le Mac Apple Silicon, à faire sur la machine | `etape-1.md`, étape 7 ; `verification-mac.md` |
| Soirée de test avec un node et de vrais projecteurs | `etape-1.md` |
| Annuler : seulement le patch, dans la vue Patch ; rien pour le canevas, pas de Ctrl+Z. Un changement de taille du plateau se défait en retapant l'ancienne taille avec le même point fixe | `patch_view.rs` ; aucun raccourci dans `main.rs` ; `model/stage.rs` |
| MIDI : écrit, pas encore essayé sur un vrai contrôleur ; chaque profil liste ce qui n'a pas été vérifié | `crates/sl-midi/profiles/*.json` (`uncertain`), `verification-mac.md` section 7 bis |
| MIDI : sous Windows, un port pris par softlight n'est plus visible des autres logiciels (et inversement) ; une entrée et une sortie au nom différent et sans profil connu ne sont pas réunies (pas de retour) ; X-Touch Mini et Compact : seules les LED de la couche A | `sl_midi::ports`, `hub.rs`, profils |
| Vidéo décodée par `ffmpeg` (4.3 ou plus), à sa forme dans 1280×720 au plus, toujours en boucle à son propre rythme ; un décodeur natif (HAP, H.264) est prévu, avec la vitesse et les modes de lecture. La lecture HAP est écrite et testée (`crates/sl-hap`, section 3.6 bis), mais aucun lecteur ne s'en sert encore | En-tête de `assets.rs` ; cahier des charges, 4.7 ; `fiche-suite-a-e.md`, lot D |
| Vignettes des vidéos : réglé le 16 novembre 2026, une seule image par vidéo, plus de décodage continu (section 2.3). Reste : à l'ouverture de l'onglet Médias, chaque vidéo de la bibliothèque est lancée le temps de donner sa première image ; une vidéo remplacée sur le disque garde son ancienne vignette jusqu'à la réouverture du show ; avec plus de 3,3 s entre deux images (pause d'arrêt alors supérieure à 10 s), le lecteur d'une vidéo illisible n'est pas oublié entre deux essais, donc pas relancé | `layers.rs`, `layers/still.rs`, `assets.rs` ; `fiche-lyres-et-plateau.md` (constat 3) |
| Sorties vidéo : gamma, contraste et température de couleur par sortie, grille fine par vidéoprojecteur, masque de sortie, découpage d'un mur LED entre plusieurs processeurs (`fiche-lyres-et-plateau.md`, section 3) ; ils demandent une image calculée pour chaque sortie. Niveau de noir : le même partout hors des fondus, donc un coin couvert par quatre vidéoprojecteurs reste un peu plus clair que les bandes couvertes par deux | `outputs/calibration.rs`, `output_view.rs` |
| Flux live (caméra NDI, caméra USB, Spout, silhouette) simulés | `materials/live-*.fs` |
| Délai d'une sortie (`latency_ms`) réglable mais pas appliqué | `outputs.rs`, `inspector_output.rs` |
| « Éditeur de matériaux (code) » et « Éditeur de fixtures » du panneau du bas : à venir | `panels.rs` |
| À décider : la règle de priorité entre réglage à la main, cues et timeline ; le glisser d'une clé de timeline par-dessus une autre ; le double-clic sur une scène ou une cue, qui la lance d'abord ; le déplacement des membres d'un groupe dans l'onglet Groupes ; le réglage fait dans l'inspecteur ne passe pas encore devant une cue (celui d'un contrôleur MIDI, si : `model/by_hand.rs`) | `etape-1.md` ; `model/playback.rs` |
| Fenêtres de sortie : dessinées et affichées par le fil principal, l'une après l'autre (viewports « immédiats », verrou libre pendant l'affichage). Au premier plan, toutes tournent au plafond. Reste : en arrière-plan, un pilote peut limiter les images de softlight, toutes fenêtres ensemble (softlight le signale, sans pouvoir l'empêcher) ; une fenêtre que le système tarde à afficher retient le fil principal (mesuré derrière un jeu qui occupe toute la carte graphique : 150 à 600 ms par fenêtre de sortie ; wgpu attend au plus 1 s), la lumière continue mais toutes les sorties se figent pendant ce temps ; fenêtre principale réduite, eframe ne redessine plus les sorties qu'environ 10 fois par seconde (lu dans son code, `INVISIBLE_WINDOW_REPAINT_INTERVAL`, à mesurer). Pour lever ces limites, il faudrait présenter chaque sortie depuis son propre fil, hors d'eframe | `output_window.rs` ; `softlight.md`, « Performances » |
| Dialogues de fichier : la lumière continue, mais la fenêtre et les sorties vidéo restent figées, et Ctrl+B sans effet, tant qu'un dialogue est ouvert. Décidé le 16 novembre 2026 : aucun dialogue en Live ; en Édition, la limite reste. Le rattachement des dialogues à la fenêtre principale (`set_parent`) n'a pas encore été vu à l'écran, ni sur Windows ni sur Mac | `deferred.rs`, `edit_rules.rs` |
| Encore sous le verrou, à savoir : la mise en texte du canevas toutes les 2 s (`check_file_state`), l'ouverture d'un show, « Nouveau matériau » (un fichier écrit, le dossier relu), la première lecture d'une image, la compilation d'un shader, la réouverture du réseau DMX après un changement de carte (120 ms) | `files.rs`, `model.rs`, `assets.rs`, `gpu_programs.rs`, `dmx_output.rs` |

