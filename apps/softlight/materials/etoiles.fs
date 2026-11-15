/*{
    "DESCRIPTION": "Des points qui scintillent au hasard. Joli sur des LED clairsemées.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "densite", "LABEL": "Densité", "TYPE": "float", "DEFAULT": 0.15, "MIN": 0.01, "MAX": 0.8},
        {"NAME": "scintillement", "LABEL": "Scintillement", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 4.0},
        {"NAME": "taille", "LABEL": "Nombre de cases", "TYPE": "float", "DEFAULT": 60.0, "MIN": 8.0, "MAX": 200.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.95, 0.8, 1.0]}
    ]
}*/

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void main() {
    vec2 p = isf_FragNormCoord * vec2(taille * RENDERSIZE.x / RENDERSIZE.y, taille);
    vec2 cell = floor(p);
    float star = step(1.0 - densite, hash(cell));
    // Round star in the middle of its cell.
    float shape = 1.0 - smoothstep(0.15, 0.45, length(fract(p) - 0.5));
    float twinkle = 0.5 + 0.5 * sin(BEAT * scintillement * 3.0 + hash(cell + 7.0) * 6.2831853);
    gl_FragColor = vec4(couleur.rgb * star * shape * twinkle, 1.0);
}
