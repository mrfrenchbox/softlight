# Packs de projecteurs

Les fiches livrées avec softlight, faites par ceux qui s'en servent. softlight les propose quand on ajoute des projecteurs et dans l'éditeur de projecteurs.

*In English below.*

## Proposer un projecteur

1. Dans softlight : menu du panneau du bas, **Éditeur de projecteurs**. Pars de zéro, d'une copie ou d'un fichier.
2. Essaie chaque canal sur le vrai projecteur : **Essayer les canaux**.
3. **Enregistrer**, puis **Préparer un pack** : ton nom ou un pseudo, la licence, et si tu l'as essayé en vrai.
4. Envoie le pack avec le formulaire « Proposer un projecteur » : <https://github.com/mrfrenchbox/softlight/issues/new/choose>.

## Ce qui est accepté

- Des fiches que tu as faites toi-même, d'après la notice ou en essayant.
- Une licence libre : CC0-1.0 de préférence, CC-BY-4.0, CC-BY-SA-4.0 ou GPL-3.0-or-later.
- **Pas le fichier d'un fabricant**, ni une fiche prise sur GDTF Share : ils ne sont pas à nous. Chacun peut les ouvrir dans son softlight, pas les partager ici.
- « Essayé sur le vrai matériel » seulement si c'est vrai. Une fiche jamais essayée est la bienvenue, dite comme telle.

## Comment c'est rangé

Un dossier par pack :

- `pack.json`, la carte : `format` (1), `name`, `author`, `licence`, `description`, `tested` (vrai ou faux) ;
- un fichier `.gdtf` par projecteur. C'est un format ouvert (DIN SPEC 15800), lu par d'autres logiciels : une archive zip avec un texte lisible, `description.xml`.

Un pack à partager est ce même dossier, en `.zip`.

Le test `the_packs_that_come_with_softlight_are_sound` relit chaque pack : carte complète, fichiers lisibles, pas deux fois le même projecteur.

---

# Fixture packs (English)

Fixture sheets shipped with softlight, made by its users. To propose one: make it in softlight (**Éditeur de projecteurs**), try every channel on the real fixture, export a pack, and send it with the "Propose a fixture" form. Only send sheets you made yourself, under a free licence (CC0-1.0 preferred). Never a manufacturer's file or one taken from GDTF Share. Say honestly whether it was tried on the real fixture.
