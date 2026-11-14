# Créer ses propres matériaux et effets

Dans softlight, un **matériau** (une image qui se dessine toute seule), un **flux live simulé** et un **effet** sont des petits programmes au format **ISF**, le même que MadMapper, Resolume ou VDMX. Ils sont calculés par la carte graphique : l'image est nette et ne charge pas le processeur.

Tous les matériaux livrés avec softlight sont eux-mêmes des fichiers ISF, à lire comme exemples : `spikes/ui-design/materials/`.

## Où mettre ses fichiers

Le dossier **`materiaux/`** à la racine du projet (bouton « Dossier » sous la bibliothèque des médias). Chaque fichier `.fs` qu'on y dépose apparaît dans la bibliothèque, sous Matériaux ou Effets, avec un petit crayon.

- Le bouton **« Nouveau matériau »** crée un modèle commenté et l'ouvre dans le Bloc-notes.
- **Enregistrer le fichier suffit** : softlight le recharge dans la seconde, sans redémarrer.
- **Une erreur ne casse rien** : le matériau reste noir et l'inspecteur affiche le message du compilateur, avec le numéro de ligne.
- Un fichier ISF trouvé sur Internet (par exemple sur editor.isf.video) se dépose tel quel dans ce dossier.

## Anatomie d'un fichier

```glsl
/*{
    "DESCRIPTION": "Une onde de couleur qui avance au tempo.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 4.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.2, 0.6, 1.0, 1.0]}
    ]
}*/

void main() {
    vec2 uv = isf_FragNormCoord;
    float onde = 0.5 + 0.5 * sin((uv.x - BEAT * vitesse * 0.25) * 6.2831853);
    gl_FragColor = vec4(couleur.rgb * onde, 1.0);
}
```

- **L'en-tête** (entre `/*{` et `}*/`) décrit le matériau. Chaque entrée de `INPUTS` devient un réglage dans l'inspecteur, avec son nom (`LABEL`), assignable au MIDI et animable au tempo comme tout autre réglage, et mémorisé dans les scènes.
- **Le code** calcule la couleur de chaque pixel (`gl_FragColor`).

## Les types de réglages

| Type | Dans l'inspecteur | Dans le code |
|---|---|---|
| `float` (avec `MIN`, `MAX`, `DEFAULT`) | un curseur, avec la valeur dans son unité | un nombre |
| `color` | un bouton de couleur | `vec4` (rouge, vert, bleu, opacité) |
| `bool` | une case à cocher | `bool` |
| `long` (avec `VALUES` et `LABELS`) | une liste | un entier |
| `point2D` | un curseur pour X (Y bientôt) | `vec2` |
| `image` nommé `inputImage` | — | l'image du dessous : le fichier devient un **effet** |

## Ce que le code peut lire

| Nom | Sens |
|---|---|
| `isf_FragNormCoord` | position du pixel, de (0, 0) en bas à gauche à (1, 1) en haut à droite |
| `gl_FragCoord.xy` | position du pixel, en pixels |
| `RENDERSIZE` | taille de l'image, en pixels |
| `TIME`, `TIMEDELTA` | secondes écoulées, et depuis l'image précédente |
| `BEAT`, `BPM` | **propres à softlight** : temps écoulés au tempo du show, et le tempo. `BEAT` avance de 1 par temps, de 4 par mesure : idéal pour caler un matériau sur la musique |
| `IMG_THIS_PIXEL(inputImage)` | dans un effet : la couleur du dessous, au même endroit |
| `IMG_NORM_PIXEL(inputImage, uv)` | la couleur du dessous ailleurs (uv entre 0 et 1) |
| `IMG_PIXEL(inputImage, xy)`, `IMG_SIZE(inputImage)` | la même chose en pixels, et la taille de l'image |

## Faire un effet

Ajouter `{"NAME": "inputImage", "TYPE": "image"}` dans les `INPUTS` et lire l'image avec `IMG_THIS_PIXEL(inputImage)`. Sur une surface, chaque effet a un curseur de **dosage** qui mélange l'image d'origine et l'image transformée : le code de l'effet n'a pas à s'en occuper.

## Limites actuelles

- Une seule passe : les fichiers à plusieurs passes (`PASSES`) jouent seulement la dernière, avec un avertissement.
- Pas encore de sons ni de FFT (`audio`, `audioFFT`), ni d'images importées en entrée autre que l'image du dessous.
- Le type `event` s'affiche mais ne se déclenche pas encore.
