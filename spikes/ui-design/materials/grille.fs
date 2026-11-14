/*{
    "DESCRIPTION": "Une grille dont les cases s'allument au hasard, en rythme.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "cases", "LABEL": "Nombre de cases", "TYPE": "float", "DEFAULT": 6.0, "MIN": 2.0, "MAX": 32.0},
        {"NAME": "rythme", "LABEL": "Changement", "TYPE": "long", "VALUES": [1, 2, 4], "LABELS": ["Chaque temps", "Tous les 2 temps", "Chaque mesure"], "DEFAULT": 1},
        {"NAME": "remplissage", "LABEL": "Cases allumées", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "marge", "LABEL": "Espace entre cases", "TYPE": "float", "DEFAULT": 0.1, "MIN": 0.0, "MAX": 0.45},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.2, 0.8, 1.0, 1.0]}
    ]
}*/

float hash(vec3 p) {
    return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

void main() {
    vec2 p = isf_FragNormCoord * vec2(cases * RENDERSIZE.x / RENDERSIZE.y, cases);
    float step_index = floor(BEAT / float(rythme));
    float lit = step(1.0 - remplissage, hash(vec3(floor(p), step_index)));
    vec2 inside = abs(fract(p) - 0.5);
    float box = step(max(inside.x, inside.y), 0.5 - marge);
    gl_FragColor = vec4(couleur.rgb * lit * box, 1.0);
}
