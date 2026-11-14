/*{
    "DESCRIPTION": "Des bandes qui défilent : sur des barres LED, c'est un chenillard.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": -4.0, "MAX": 4.0},
        {"NAME": "nombre", "LABEL": "Nombre de bandes", "TYPE": "float", "DEFAULT": 6.0, "MIN": 1.0, "MAX": 40.0},
        {"NAME": "largeur", "LABEL": "Largeur allumée", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.05, "MAX": 0.95},
        {"NAME": "douceur", "LABEL": "Douceur des bords", "TYPE": "float", "DEFAULT": 0.05, "MIN": 0.0, "MAX": 0.5},
        {"NAME": "angle", "LABEL": "Angle", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 360.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.45, 0.1, 1.0]},
        {"NAME": "fond", "LABEL": "Couleur du fond", "TYPE": "color", "DEFAULT": [0.0, 0.0, 0.0, 1.0]}
    ]
}*/

void main() {
    float a = radians(angle);
    float along = dot(isf_FragNormCoord - 0.5, vec2(cos(a), sin(a)));
    // One band per beat at speed 1.
    float f = fract(along * nombre - BEAT * vitesse);
    float edge = max(douceur * 0.5, 0.001);
    float on = smoothstep(0.0, edge, f) * (1.0 - smoothstep(largeur - edge, largeur, f));
    gl_FragColor = vec4(mix(fond.rgb, couleur.rgb, on), 1.0);
}
