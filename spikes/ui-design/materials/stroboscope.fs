/*{
    "DESCRIPTION": "Un flash calé sur le tempo. La durée règle la dureté de l'effet.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "division", "LABEL": "Flashs", "TYPE": "long", "VALUES": [1, 2, 4, 8], "LABELS": ["1 par mesure", "2 par mesure", "1 par temps", "2 par temps"], "DEFAULT": 4},
        {"NAME": "duree", "LABEL": "Durée du flash", "TYPE": "float", "DEFAULT": 0.15, "MIN": 0.02, "MAX": 0.9},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 1.0, 1.0, 1.0]}
    ]
}*/

void main() {
    // A bar is four beats; `division` flashes per bar.
    float phase = fract(BEAT * float(division) / 4.0);
    float on = 1.0 - step(duree, phase);
    gl_FragColor = vec4(couleur.rgb * on, 1.0);
}
