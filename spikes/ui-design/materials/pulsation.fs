/*{
    "DESCRIPTION": "L'image entière respire au rythme du tempo.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "division", "LABEL": "Pulsations", "TYPE": "long", "VALUES": [1, 2, 4], "LABELS": ["1 par mesure", "2 par mesure", "1 par temps"], "DEFAULT": 4},
        {"NAME": "decroissance", "LABEL": "Rapidité d'extinction", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.5, "MAX": 10.0},
        {"NAME": "rayon", "LABEL": "Taille du halo", "TYPE": "float", "DEFAULT": 0.8, "MIN": 0.1, "MAX": 2.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.2, 0.5, 1.0]}
    ]
}*/

void main() {
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0);
    float phase = fract(BEAT * float(division) / 4.0);
    float level = pow(1.0 - phase, decroissance);
    float halo = clamp(1.0 - length(p) / rayon, 0.0, 1.0);
    gl_FragColor = vec4(couleur.rgb * level * halo, 1.0);
}
