/*{
    "DESCRIPTION": "Une ligne qui balaie l'image et revient, comme un scanner.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 4.0},
        {"NAME": "largeur", "LABEL": "Largeur", "TYPE": "float", "DEFAULT": 0.08, "MIN": 0.01, "MAX": 0.5},
        {"NAME": "vertical", "LABEL": "Balayage vertical", "TYPE": "bool", "DEFAULT": false},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.1, 0.1, 1.0]}
    ]
}*/

void main() {
    float along = vertical ? isf_FragNormCoord.y : isf_FragNormCoord.x;
    // Goes and comes back once every four beats at speed 1.
    float pos = 0.5 + 0.5 * sin(BEAT * vitesse * 1.5708);
    float w = clamp(1.0 - abs(along - pos) / largeur, 0.0, 1.0);
    gl_FragColor = vec4(couleur.rgb * w * w, 1.0);
}
