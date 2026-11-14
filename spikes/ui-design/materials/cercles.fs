/*{
    "DESCRIPTION": "Des cercles qui partent du centre, comme une onde dans l'eau.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": -4.0, "MAX": 4.0},
        {"NAME": "espacement", "LABEL": "Nombre de cercles", "TYPE": "float", "DEFAULT": 5.0, "MIN": 1.0, "MAX": 30.0},
        {"NAME": "epaisseur", "LABEL": "Épaisseur", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.02, "MAX": 0.9},
        {"NAME": "centre", "LABEL": "Centre", "TYPE": "point2D", "DEFAULT": [0.5, 0.5], "MIN": [0.0, 0.0], "MAX": [1.0, 1.0]},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.2, 1.0, 0.8, 1.0]}
    ]
}*/

void main() {
    vec2 d = (isf_FragNormCoord - centre) * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0);
    float f = fract(length(d) * espacement - BEAT * vitesse);
    float ring = smoothstep(0.0, 0.08, f) * (1.0 - smoothstep(epaisseur, epaisseur + 0.08, f));
    gl_FragColor = vec4(couleur.rgb * ring, 1.0);
}
