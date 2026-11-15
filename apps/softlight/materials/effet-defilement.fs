/*{
    "DESCRIPTION": "Fait défiler l'image en boucle.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "vitesseX", "LABEL": "Vitesse horizontale", "TYPE": "float", "DEFAULT": 0.25, "MIN": -2.0, "MAX": 2.0},
        {"NAME": "vitesseY", "LABEL": "Vitesse verticale", "TYPE": "float", "DEFAULT": 0.0, "MIN": -2.0, "MAX": 2.0}
    ]
}*/

void main() {
    // One full turn every four bars at speed 1.
    vec2 shift = vec2(vitesseX, vitesseY) * BEAT / 16.0;
    gl_FragColor = IMG_NORM_PIXEL(inputImage, fract(isf_FragNormCoord + shift));
}
