/*{
    "DESCRIPTION": "Agrandit les pixels : rendu rétro, et très lisible sur des LED.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "colonnes", "LABEL": "Nombre de colonnes", "TYPE": "float", "DEFAULT": 32.0, "MIN": 4.0, "MAX": 200.0}
    ]
}*/

void main() {
    vec2 cells = vec2(colonnes, colonnes * RENDERSIZE.y / RENDERSIZE.x);
    vec2 uv = (floor(isf_FragNormCoord * cells) + 0.5) / cells;
    gl_FragColor = IMG_NORM_PIXEL(inputImage, uv);
}
