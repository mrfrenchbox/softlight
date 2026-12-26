# Plan de travail en deux vagues

> **24 décembre 2026** : document historique. L'ordre du travail est dans `docs/roadmap.md`.

> **19 décembre 2026, soir** : les vagues 1 et 2 (sauf `ia-suite`) sont fusionnées. La suite est dans `docs/plan-vague3.md`, qui remplace la section 3.2 (timeline) ci-dessous.

Décidé avec l'utilisateur le 19 décembre 2026. Une discussion Claude Code et une branche git par point, en parallèle. Chaque vague se termine par une fusion, une vérification, puis un envoi vers la partition Commun pour l'essai Windows.

Ce fichier fait foi pour les décisions ci-dessous. Chaque discussion lit **seulement sa section** ici, puis `CLAUDE.md`. Elle ne relit pas tout `docs/`.

## 1. Règles communes à toutes les discussions

- **Base** : `main` au commit qui contient ce fichier. **Dossier séparé** (worktree) : `~/softlight-wt/<nom>` sur la branche `vague1/<nom>` ou `vague2/<nom>`.
- **Compilation séparée** : préfixer **chaque** commande cargo par `CARGO_TARGET_DIR=~/softlight-wt/target-<nom> CARGO_BUILD_JOBS=4` (un `export` ne reste pas d'une commande à l'autre dans Claude Code). Le PC a 16 cœurs et 30 Go de mémoire : 4 cœurs par discussion évitent de le saturer.
- **Graphify** : `graphify update .` au début dans le worktree, puis `def` / `outline` / `callers` avant de lire un fichier entier ou d'en modifier une fonction.
- **Ponytail** : faire le plus petit changement complet, avec ses tests, et respecter les garde-fous de `CLAUDE.md` (noir d'urgence, priorités, anciens shows, copie de secours).
- **Tests d'abord** pour le moteur, les protocoles et les fichiers. Une branche est **prête** quand `cargo test --workspace` passe et que `cargo clippy --workspace --all-targets` ne donne **aucun avertissement** (pas « presque »).
- **Relecture légère** avant de dire fini : `/code-review medium` sur la branche, puis correction de ce qu'elle trouve.
- **Pas de fenêtre** : ne jamais lancer `cargo run`, ni rien qui ouvre softlight à l'écran. L'utilisateur essaiera tout après la fusion.
- **Pas de matériel branché** : boîtier DMX, manette, carte son, MadMapper. Essayer avec des fichiers son, une manette simulée et des messages réseau en local.
- **Format du show** : ne pas changer le numéro de format. Ajouter les nouvelles données de façon optionnelle, avec une valeur par défaut (un ancien show s'ouvre sans changement). La fusion fixe le numéro une seule fois.
- **Docs** : mettre à jour le mode d'emploi (`docs/softlight.md`) et les `fiche-*.md` de son sujet. **Ne pas toucher** `docs/reprise.md` ni `docs/carte-du-code.md`. Écrire à la place `docs/vagues/<nom>.md` : ce qui a été fait, les fichiers touchés, les données ajoutées au show, ce qu'il faudra essayer avec le matériel, les lignes à ajouter à la carte du code.
- **Coffre Obsidian** (`~/coffre/10-projets/softlight/`) : le lire seulement si une information manque. Ne pas y écrire : seule la discussion de fusion le met à jour, pour éviter les écritures en même temps.
- **Git** : un commit par étape vérifiée (`feat:`, `fix:`, `test:`, `docs:`), en français ou en anglais comme le reste. Aucun push : la fusion s'en charge.
- **Questions** : si un choix d'usage n'est pas tranché ici, le demander à l'utilisateur (ce qu'il veut voir et faire, pas la technique). Ne pas deviner.

## 2. Vague 1 (six branches en parallèle)

### 2.1 `vague1/pont-ia` : réparer et compléter le pont IA

Le pont existe (`crates/sl-mcp`, `apps/softlight/src/mcp_listener.rs`, commits `3fac92a` et `1997732`), écrit par un autre modèle. Défauts constatés le 19 décembre :

1. **Windows ne compile plus** : `std::os::unix` est utilisé sans condition. Il faut une connexion locale qui marche sur Windows, Mac et Linux. Piste : une seule bibliothèque pour les trois (par exemple `interprocess`) plutôt que deux morceaux de code. Vérifier avec `cargo check --target x86_64-pc-windows-gnu` (ajouter la cible avec `rustup target add`).
2. **Noir d'urgence** : l'IA peut le **déclencher**, jamais le **lever** (décision de l'utilisateur). Seul un humain le lève (clavier, manette, écran).
3. **Annulation** : vérifier par un test que chaque changement fait par l'IA devient une étape de l'historique (`history.rs` ne compare qu'à la fin d'un geste). Ctrl+Z doit l'annuler.
4. **Accès** : la porte n'est ouverte qu'à l'utilisateur de la session (socket dans `$XDG_RUNTIME_DIR` avec droits 0600, pas `/tmp` ouvert à tous ; sous Windows, un tuyau réservé à l'utilisateur).
5. Corriger les avertissements clippy, et la phrase fausse « clippy sans avertissement » dans `docs/reprise.md` (exception permise à la règle des docs).
6. **Pouvoirs en plus** (décision : « tout le jeu, pas le patch ») : couleurs, intensité et position des projecteurs, effets, palettes, médias sur les surfaces, cues. **Pas** le patch ni le plan.
7. Le verrou partagé avec la fenêtre ne doit jamais bloquer la lumière : garder les accès courts et vérifier que le fil de lecture n'attend pas l'IA.

Documenter dans `docs/softlight.md` comment brancher Claude Code ou Claude Desktop sur `sl-mcp`.

### 2.2 `vague1/tubes` : tubes et barres sur le plan

Décidé le 14 décembre (`docs/reprise.md`, ligne « Tubes ») : à la souris sur le plan, on **déplace** le tube, on l'**étire par ses coins** (longueur et proportions), une **petite poignée** le fait **tourner**. La taille d'origine (1,10 m) reste la valeur par défaut.

- **Pixel 1 à gauche par défaut**, avec un réglage « inverser le sens » par tube (décision du 19 décembre).
- Angle, longueur et sens doivent être pris en compte partout : le dessin (`canvas_draw.rs` `BAR_LENGTH`), le patch (`patch_bridge/rows.rs` `BAR_BODY`), la lecture des pixels (`pixel_map.rs`), l'historique et le fichier de show.
- Les anciens shows s'ouvrent avec des barres horizontales de 1,10 m, pixel 1 à gauche.
- En Live, le plan ne bouge pas : même règle que le reste du plan (`edit_rules.rs`).

### 2.3 `vague1/materiaux` : le show garde ses matériaux

Décision : le fichier `.softlight` **garde une copie des matériaux** qu'il utilise, pour s'ouvrir complet sur un autre PC.

- À l'enregistrement, les matériaux utilisés sont copiés dans le show. À l'ouverture, softlight se sert de la copie si le fichier d'origine manque.
- S'il manque quand même quelque chose (ancien show, fichier abîmé), une **fenêtre d'alerte bien visible** liste ce qui manque et propose de choisir le dossier où le trouver. Une ligne dans la barre d'état ne suffit plus (`files.rs`).
- Ne jamais toucher aux fichiers de `materiaux/` (hors git, ceux de l'utilisateur).
- L'écriture du show reste sûre : après une panne, il reste l'ancien ou le nouveau, jamais un mélange (`sl-store`). Surveiller la taille du fichier et le temps d'enregistrement : pas de gel de la lumière.
- Les vidéos ne sont pas copiées dans cette branche (trop lourdes). Noter la question dans `docs/vagues/materiaux.md` pour plus tard.

### 2.4 `vague1/bpm-auto` : tempo au son et scènes qui s'enchaînent

Référence de comportement : le script `bpm-carte-son.ps1` de la soirée (`~/softlight-show-2026-12-13/bpm-carte-son.ps1`). Il détectait le BPM au son et changeait de scène sur un temps, tous les 16 temps.

- **Sources du son** : le son joué par le PC lui-même (capture de la sortie : PipeWire sous Linux, WASAPI loopback sous Windows, CoreAudio sous Mac) et une entrée ligne ou un micro. Réglage « Source du tempo : Manuel / Son du PC / Entrée son », avec le choix du périphérique.
- **Le tempo réseau n'est pas dans cette branche** : il va dans `vague1/osc`. La fusion réunira les deux dans un seul choix.
- **Enchaînement automatique** : changer de scène sur un temps, tous les N temps (16 par défaut, réglable). Ordre des scènes : celui du show, avec un réglage pour en exclure.
- La détection tourne sur son propre fil et ne ralentit jamais la lumière. Si le son s'arrête ou que le périphérique disparaît, garder le dernier tempo, sans planter.
- Tester la détection avec de **courts fichiers son générés** dans les tests (clics à 120, 128 et 174 BPM, musique avec bruit), sans matériel.

### 2.5 `vague1/osc` : lien avec MadMapper et entre PC

Cahier des charges, section 4.10. Partager **BPM, scènes et couleurs dans les deux sens**.

- Réglage **« qui mène »** : softlight / MadMapper / les deux. Il empêche que chacun relance l'autre en boucle.
- Recevoir le tempo par le réseau (OSC). Ableton Link seulement si une bibliothèque mûre existe pour Windows, Mac et Linux. Sinon, l'écrire dans `docs/vagues/osc.md` pour plus tard.
- Ports et adresse dans les préférences de la machine, pas dans le show.
- Tout ce qui arrive du réseau est contrôlé : valeurs bornées, messages inconnus ignorés, pas de plantage sur un paquet abîmé.
- Tester en local : deux sockets sur la même machine.
- Documenter les adresses OSC dans `docs/softlight.md`, pour qu'Olivia puisse les régler dans MadMapper.

### 2.6 `vague1/installateurs` : installateurs Windows et Mac à jour

Partir de `commun/claude/zip-installers-windows-mac-d59532` (commit `20817e1`, 12 décembre), **la rebaser sur `main`** et corriger les conflits.

- Ajouter Linux au script de fabrication s'il est simple de le faire : archive avec le binaire et la règle udev `packaging/linux/99-softlight.rules`, plus un mot dans le LISEZ-MOI.
- L'installateur Mac n'a jamais été essayé sur un vrai Mac : le dire dans `docs/vagues/installateurs.md`, ne pas prétendre le contraire.
- Le paquet doit être complet, sans rien à télécharger à l'installation (leçon de la soirée sur Mac).

## 3. Vague 2 (trois branches, après la fusion de la vague 1)

### 3.1 `vague2/invites` : manette pour les invités

- **Mode invité à activer** dans softlight avant de prêter la manette (décision de l'utilisateur).
- En mode invité : l'invité joue (scènes, effets, lyres, couleurs, tout configurable, sans limite imposée). Quand il lâche, le show reprend tout seul après un délai (30 s par défaut, réglable), avec l'enchaînement automatique de la vague 1.
- En mode invité, il ne peut jamais lever le noir d'urgence, changer de show, toucher au patch ni quitter.
- Ajouts demandés le 14 décembre : « scène précédente », et une cue **tenue tant qu'on appuie**.
- Tester avec une manette simulée.

### 3.2 `vague2/timeline` : la grande timeline

- Chaque matériau et chaque effet peut être réglé séparément dans le temps.
- **Tout est animable, place comprise** : couleurs, intensité, effets, vitesse, et aussi la place, la taille et l'angle des surfaces et des tubes. Décision du 19 décembre : elle **remplace la règle 4.9** du cahier des charges, qui est à mettre à jour.
- C'est la plus grosse branche. Commencer par écrire dans `docs/vagues/timeline.md` un découpage en étapes, puis le **faire valider par l'utilisateur** avant de coder.
- Les anciennes timelines et les anciens shows s'ouvrent sans changement.

### 3.3 `vague2/ia-suite` : l'IA connaît les nouveautés

Donner au pont IA les commandes des fonctions de la vague 1 : place et angle des tubes (c'est du plan, donc refusé en Live comme pour un humain), choix de la source du tempo, enchaînement automatique, réglages OSC. Les règles de la vague 1 restent : noir levé par un humain seulement, tout annulable, pas de patch.

**Fait le 25 décembre 2026**, branche `nuit/ia-suite` : tout, sauf les réglages OSC (`sl-osc` n'est pas branché dans l'application, il n'y a rien à régler). En plus : déplacer surfaces et projecteurs, fusion et volume d'une surface, grandes timelines, son des vidéos, enregistrer dans le fichier du show (jamais de dialogue), couper les lasers (jamais les allumer). Comme dans la vague 1, ce qui se joue et les réglages de l'ordinateur ne sont pas des étapes d'annulation, comme à la main.

## 4. Fusion et vérification (à la fin de chaque vague)

- **Ordre de fusion de la vague 1** : pont-ia, materiaux, tubes, bpm-auto, osc, installateurs. Les trois premières touchent le fichier de show. Vague 2 : timeline, invites, ia-suite.
- Une seule montée du **numéro de format** du canevas pour toute la vague. Test : un show de format 6 (celui du 12-13 décembre, `~/softlight-show-2026-12-13/`) s'ouvre et tourne pareil.
- Réunir dans un seul réglage « Source du tempo » : Manuel / Son du PC / Entrée son / Réseau.
- Rassembler les `docs/vagues/*.md` dans `docs/reprise.md` et `docs/carte-du-code.md`, puis vider `docs/vagues/`.
- Envoi vers Windows après vérification : `git push commun main` (accord de l'utilisateur du 19 décembre, à la fin de chaque vague).
- Ensuite, sous Windows : compiler, lancer les tests, puis un essai à l'écran par l'utilisateur.
- **Tout à la fin** (après la vague 2) : refaire la remise en forme du code (`cargo fmt`, ancienne branche `chore/rustfmt` à refaire, pas à fusionner), seule, quand plus aucune branche n'est en cours.

## 5. Quel modèle pour quelle discussion

Prix pour 1 million de mots-jetons (entrée / sortie), à titre de comparaison : Haiku 5.5 0,10 $ / 0,50 $, Sonnet 5.5 2 $ / 10 $, Opus 5.5 4 $ / 20 $, Fable 5.2 8 $ / 40 $. Avec un abonnement, la consommation suit à peu près les mêmes proportions. Choisir le modèle avec `/model` et l'effort avec `/effort` au début de la discussion.

| Discussion | Modèle | Effort | Pourquoi |
|---|---|---|---|
| `vague1/pont-ia` | Opus 5.5 | high | Noir d'urgence, fils de travail, verrou partagé avec la lumière, trois systèmes |
| `vague1/tubes` | Opus 5.5 | high | Touche le dessin, les pixels, l'historique et le fichier de show en même temps |
| `vague1/materiaux` | Sonnet 5.5 | high | Bien délimité, mais touche le fichier de show : passer à Opus en cas de blocage |
| `vague1/bpm-auto` | Opus 5.5 | high | Traitement du son et capture différente sur chaque système |
| `vague1/osc` | Sonnet 5.5 | medium | Protocole simple et bien décrit |
| `vague1/installateurs` | Sonnet 5.5 | medium | Scripts de fabrication, rebasage |
| `vague2/invites` | Sonnet 5.5 | high | S'appuie sur l'enchaînement automatique déjà fait |
| `vague2/timeline` | Opus 5.5 | xhigh | Le plus gros morceau, avec beaucoup de décisions de structure |
| `vague2/ia-suite` | Sonnet 5.5 | medium | Ajouter des commandes sur un modèle déjà en place |
| Fusion d'une vague | Opus 5.5 | high | Conflits qui demandent de comprendre le sens, montée du format |
| Vérification d'une vague | Opus 5.5 | high | Une relecture sérieuse, une seule fois |
| Essai Windows (compiler et tester) | Haiku 5.5 | medium | Lancer des commandes et rapporter : pas besoin de plus |

Fable 5.2 coûte deux fois Opus : inutile ici.

**Économiser les jetons** :
- Une discussion = un point. Pas de « tant qu'on y est ».
- Lire seulement sa section de ce plan, puis utiliser Graphify (`def`, `outline`, `callers`) au lieu d'ouvrir des fichiers entiers.
- Réduire la sortie des tests et de clippy : `cargo test --workspace 2>&1 | grep -E '^test result|FAILED|panicked|^error'`.
- `/compact` quand la discussion devient longue, plutôt que d'en ouvrir une nouvelle en racontant tout depuis le début.
- Pas de sous-agents sans raison : chacun repart de zéro.

## 6. Les prompts

À coller, un par nouvelle discussion Claude Code ouverte dans `~/softlight`.

### 6.1 Prompt d'une branche (vague 1 : pont-ia, tubes, materiaux, bpm-auto, osc, installateurs)

Exemple pour `pont-ia`. Pour les autres, remplacer les trois occurrences de `pont-ia` et le numéro de section (2.1 à 2.6). Pour `installateurs`, le worktree part de `commun/claude/zip-installers-windows-mac-d59532` au lieu de `main` (voir 2.6).

```text
Projet softlight (~/softlight). Tu travailles sur UN seul point : la branche vague1/pont-ia.

1. Crée le worktree : git -C ~/softlight worktree add ~/softlight-wt/pont-ia -b vague1/pont-ia main
   Travaille uniquement dans ~/softlight-wt/pont-ia, avec :
   préfixe chaque commande cargo par CARGO_TARGET_DIR=~/softlight-wt/target-pont-ia CARGO_BUILD_JOBS=4
2. Lis CLAUDE.md, puis dans docs/plan-vagues.md la section 1 (règles communes) et la section 2.1 (ton point). Rien d'autre dans docs/ sauf si c'est nécessaire.
3. Lance graphify update . dans le worktree. Cherche avec Graphify avant d'ouvrir des fichiers entiers. Applique Ponytail avec les garde-fous du projet.
4. Avant de coder, résume-moi en 5 lignes ce que tu vas faire, et pose-moi les questions d'usage qui restent. Attends mon accord.
5. Tests d'abord, un commit par étape vérifiée. Jamais de fenêtre softlight, jamais de push.
6. Fini quand : cargo test --workspace passe, cargo clippy --workspace --all-targets ne donne aucun avertissement, /code-review medium a été fait et ses remarques corrigées, et docs/vagues/pont-ia.md est écrit.
7. Ton dernier message : ce qui marche, ce qui n'est pas fait, ce qu'il faudra essayer avec le matériel. Les chiffres exacts des tests, sans arrondir ni embellir.
```

### 6.2 Prompt d'une branche (vague 2 : invites, timeline, ia-suite)

Comme 6.1, avec `vague2/<nom>` et les sections 3.1 à 3.3. **À lancer seulement après la fusion de la vague 1.** Pour `timeline`, ajouter à la fin du point 4 : « Écris d'abord le découpage en étapes dans docs/vagues/timeline.md et fais-le-moi valider. »

### 6.3 Prompt de fusion (à la fin d'une vague)

```text
Projet softlight (~/softlight). Tu fusionnes la vague 1 dans main. Remplace 1 par 2 pour la vague 2.

1. Lis CLAUDE.md et docs/plan-vagues.md sections 1 et 4.
2. Vérifie que chaque branche vague1/* est prête : tests verts et clippy sans avertissement dans son worktree, docs/vagues/<nom>.md présent. S'il en manque une, arrête-toi et dis-moi laquelle.
3. Fusionne dans main dans l'ordre de la section 4, une branche à la fois, avec git merge --no-ff. Après chaque fusion : cargo test --workspace et cargo clippy --workspace --all-targets. Résous les conflits en gardant le sens des deux côtés. En cas de doute sur ce que l'utilisateur voit, demande-moi.
4. Monte une seule fois le numéro de format du canevas et prouve par un test que le show du 12-13 décembre (format 6) s'ouvre pareil.
5. Réunis les réglages de tempo en un seul choix (section 4).
6. Rassemble docs/vagues/*.md dans docs/reprise.md et docs/carte-du-code.md, puis supprime docs/vagues/. Commit.
7. Mets à jour la fiche ~/coffre/10-projets/softlight/softlight.md (section « Où il en est », avec la date) : ce qui est fusionné et ce qui reste. Pas de secret.
8. Ne pousse pas encore : la vérification vient d'abord. Retire les worktrees fusionnés (git worktree remove) et leurs dossiers target-*, après m'avoir donné la liste.
```

### 6.4 Prompt de vérification (après la fusion)

```text
Projet softlight (~/softlight). Tu vérifies main après la fusion de la vague 1 (ou 2). Tu ne codes pas de nouvelle fonction.

1. Lis CLAUDE.md, docs/plan-vagues.md (sections 1, 2 ou 3 selon la vague, et 4) et docs/reprise.md.
2. graphify update . puis cargo test --workspace et cargo clippy --workspace --all-targets : rapporte les chiffres exacts.
3. cargo check --target x86_64-pc-windows-gnu (cible à ajouter avec rustup si elle manque) : la version Windows doit compiler.
4. Lance /code-review high sur tout ce qui a changé depuis le début de la vague (git diff <commit de départ>..main).
5. Pour chaque décision du plan, dis si elle est tenue, avec le fichier et la ligne : noir levé par un humain seulement, annulation, pixel 1 réglable, anciens shows, matériaux dans le show, source du tempo, qui mène, etc.
6. Corrige seulement les défauts réels, un commit par correction, tests et clippy après chacun.
7. Si tout est vert : git push commun main (accord donné le 19 décembre), puis complète la fiche du coffre ~/coffre/10-projets/softlight/softlight.md.
8. Dernier message : le verdict en une phrase, puis la liste des essais à faire à l'écran et avec le matériel, à cocher.
```

### 6.5 Prompt de l'essai Windows (Haiku 5.5)

```text
Projet softlight sous Windows : dossier softlight du Bureau. Tu ne modifies aucun code.

1. git fetch commun, puis git merge --ff-only commun/main sur main. Si ce n'est pas possible, arrête-toi et dis-moi pourquoi.
2. cargo build --release -p softlight -p sl-test, puis cargo test --workspace. Rapporte les chiffres exacts.
3. En cas d'erreur, copie le message complet et le fichier concerné, sans essayer de corriger.
4. Ne lance pas la fenêtre : je le ferai moi-même.
```
