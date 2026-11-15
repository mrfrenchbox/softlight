/*{
    "DESCRIPTION": "Recopie une moitié de l'image sur l'autre : image symétrique.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "axe", "LABEL": "Axe", "TYPE": "long", "VALUES": [0, 1, 2], "LABELS": ["Gauche → droite", "Haut → bas", "Les deux"], "DEFAULT": 0}
    ]
}*/

void main() {
    vec2 uv = isf_FragNormCoord;
    if (axe != 1) { uv.x = 0.5 - abs(uv.x - 0.5); }
    if (axe != 0) { uv.y = 0.5 + abs(uv.y - 0.5); }
    gl_FragColor = IMG_NORM_PIXEL(inputImage, uv);
}
