/*{
    "DESCRIPTION": "Un damier qui alterne au tempo. Effet très graphique sur un écran.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "cases", "LABEL": "Nombre de cases", "TYPE": "float", "DEFAULT": 6.0, "MIN": 2.0, "MAX": 32.0},
        {"NAME": "rythme", "LABEL": "Alternance", "TYPE": "long", "VALUES": [0, 1, 2, 4], "LABELS": ["Fixe", "Chaque temps", "Tous les 2 temps", "Chaque mesure"], "DEFAULT": 1},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.95, 0.2, 0.9, 1.0]},
        {"NAME": "fond", "LABEL": "Couleur 2", "TYPE": "color", "DEFAULT": [0.02, 0.02, 0.02, 1.0]}
    ]
}*/

void main() {
    vec2 p = isf_FragNormCoord * vec2(cases * RENDERSIZE.x / RENDERSIZE.y, cases);
    float step = rythme > 0 ? floor(BEAT / float(rythme)) : 0.0;
    float cell = mod(floor(p.x) + floor(p.y) + step, 2.0);
    gl_FragColor = vec4(mix(couleur.rgb, fond.rgb, cell), 1.0);
}
