# Vague 1 : le show garde ses matériaux (`vague1/materiaux`)

Fait le 19 décembre 2026. Décision du plan (`docs/plan-vagues.md`, 2.3) : le fichier `.softlight` garde une copie des matériaux, et une alerte bien visible remplace la ligne de la barre d'état quand il manque quelque chose.

## Ce qui a été fait

- **Copie dans le show.** À chaque enregistrement et dans chaque copie de secours, le texte de chaque matériau `.fs` de la bibliothèque (ceux du dossier `materiaux/`, pas les matériaux livrés avec softlight) est écrit dans une partie du fichier nommée `materiaux`. Le plan disait « les matériaux utilisés » : la bibliothèque est ce que le show connaît, donc tous ses matériaux du dossier sont copiés (une trentaine de fichiers de 3 à 8 Ko chez l'utilisateur, environ 100 Ko).
- **À l'ouverture.** Fichier présent dans le dossier : c'est lui qui joue, comme avant. Fichier absent : la copie joue, sans message, et rien n'est écrit dans le dossier. Fichier absent et pas de copie : le matériau est listé comme manquant et attend son fichier, comme avant.
- **Le fichier gagne.** Quand le fichier revient ou est modifié, la relecture de chaque seconde le prend à la place de la copie. La copie est refaite au prochain enregistrement. Un fichier supprimé en cours de travail reste signalé comme disparu (comportement inchangé) ; sa copie n'est alors plus enregistrée.
- **Alerte.** Fenêtre au milieu de l'écran (`dialogs.rs`, `Question::Missing`) qui liste les matériaux, images et vidéos introuvables. « Choisir le dossier où les chercher… » : le dossier est fouillé par nom de fichier (quatre niveaux, 50 000 entrées au plus, dossiers cachés et liens ignorés). Les matériaux trouvés sont recopiés dans le dossier `materiaux/` sans jamais écraser un fichier existant ; les images et vidéos sont reprises là où elles sont trouvées, sans copie. Ce qui manque encore revient dans la fenêtre. « Continuer sans » ferme l'alerte. L'alerte attend la fin de la question de copie de secours si les deux arrivent ensemble.
- **Live.** Aucun dialogue de fichier en mode Live : le bouton du dossier est grisé et le refus dit pourquoi.

## Fichiers touchés

- Nouveaux : `apps/softlight/src/material_copies.rs` (la partie `materiaux`), `missing_files.rs` (liste de ce qui manque, recherche, mise en place), `document/media_restore.rs` (retour d'une entrée de bibliothèque ; déplacé de `document.rs`, qui dépassait 800 lignes), `files/missing.rs` (l'alerte côté fenêtre).
- Modifiés : `media.rs` (`ShaderSource` garde son texte et une marque « vient de la copie » ; `mark_deleted` ne vide pas une entrée venue de la copie ; `load_shader_copy`), `document.rs` (`from_text_with`, `Opened`), `session.rs` (`materials_text`, `set_materials`), `files.rs`, `dialogs.rs`, `deferred.rs` (`Deferred::Search`, `Outcome::Searched`, `Outcome::SearchCancelled`, `Chooser::folder`), `main.rs`.

## Données ajoutées au show

- Une partie `materiaux` dans la table `parts` du fichier SQLite : `{"format":1,"files":{"vague.fs":"<texte>", …}}`. Absente dans un ancien show (il s'ouvre comme avant). **Aucun numéro de format changé** (ni celui du fichier, ni celui du canevas). Un softlight plus ancien garde la partie telle quelle et ne la met pas à jour. Une partie illisible ou d'un format plus récent est ignorée avec un avertissement : le show s'ouvre.
- Limite : un fichier de plus de 1 Mo n'est pas copié, sans message (`MAX_COPY`, raccourci assumé dans `material_copies.rs`).

## Sûreté de l'écriture

Rien ne change dans `sl-store` : le show est réécrit en entier dans un fichier temporaire puis renommé, il reste l'ancien ou le nouveau, jamais un mélange. Les copies passent par le même chemin, dans la même transaction. Mesure (test) : 40 matériaux de 8 Ko donnent une partie de moins de 400 Ko et un enregistrement en quelques millisecondes ; la copie est préparée sous le verrou (quelques chaînes), l'écriture se fait hors verrou comme avant.

## À essayer avec le matériel et à l'écran

1. Enregistrer un show qui utilise des matériaux perso, copier **seulement** le `.softlight` sur un autre PC (ou renommer le dossier `materiaux`) : il s'ouvre complet, sans alerte, et les matériaux jouent.
2. Remettre un `.fs` modifié dans le dossier pendant que le show tourne : il remplace la copie en une seconde ; puis Ctrl+S.
3. Ouvrir un ancien show (sans copie) sur un PC qui n'a pas les fichiers : l'alerte, puis la recherche dans une clé USB. Vérifier que les `.fs` arrivent dans `materiaux/` et que les images et vidéos retrouvées jouent.
4. Pendant que l'alerte est affichée au lancement avec une copie de secours : la copie de secours d'abord, l'alerte ensuite.
5. Mode Live : le bouton du dossier est grisé.

## Pour plus tard

- **Les vidéos ne sont pas copiées dans le show** (trop lourdes). Question à poser : doit-on les empaqueter quand même, par exemple dans un dossier à côté du `.softlight` (« show + médias ») plutôt que dedans, avec une taille limite et une confirmation ? Même question pour les images (plus légères : une copie dans le show serait possible).
- Un matériau supprimé du dossier pendant le travail pourrait lui aussi continuer à jouer d'après sa copie plutôt que d'être signalé disparu (cela changerait le comportement actuel : à décider).
- La relecture après une recherche se fait sous le verrou (quelques fichiers) ; sans souci à cette taille.

## Lignes à ajouter à la carte du code (`docs/carte-du-code.md`, à faire à la fusion)

| Fichier | Rôle | Appelé par |
|---|---|---|
| `material_copies.rs` | Partie `materiaux` du fichier de show : `text_of` (texte à écrire, depuis la bibliothèque), `Copies::read` (relecture, tolérante), `MAX_COPY`. | `files.rs` (avant un enregistrement ou une copie de secours), `document.rs` |
| `missing_files.rs` | `Missing` (ce qui manque à l'ouverture), `search` (fouille d'un dossier, copie des matériaux sans écraser), `apply` (mise en place sous le verrou). | `document/media_restore.rs`, `deferred.rs`, `files/missing.rs` |
| `document/media_restore.rs` | Une entrée de bibliothèque enregistrée revient : fichier, sinon copie, sinon liste de ce qui manque. | `document.rs` (`from_text_with`) |
| `files/missing.rs` | L'alerte de fichiers manquants et la suite d'une recherche (`alert_missing`, `search_missing`, `search_done`). | `files.rs` |

Dans `media.rs` : `ShaderSource.text` et `.from_copy`, `Media::is_from_copy`, `load_shader_copy` ; `mark_deleted` saute les entrées venues d'une copie. Dans `session.rs` : `materials_text`, `set_materials`. Dans `deferred.rs` : `Deferred::Search`, `Chooser::folder`.
