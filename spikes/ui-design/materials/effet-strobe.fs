/*{
    "DESCRIPTION": "Coupe l'image en rythme : des flashs calés sur le tempo.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "division", "LABEL": "Flashs", "TYPE": "long", "VALUES": [1, 2, 4, 8], "LABELS": ["1 par mesure", "2 par mesure", "1 par temps", "2 par temps"], "DEFAULT": 4},
        {"NAME": "duree", "LABEL": "Durée allumée", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.05, "MAX": 0.95}
    ]
}*/

void main() {
    float phase = fract(BEAT * float(division) / 4.0);
    gl_FragColor = IMG_THIS_PIXEL(inputImage) * (1.0 - step(duree, phase));
}
