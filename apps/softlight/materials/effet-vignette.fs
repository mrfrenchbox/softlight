/*{
    "DESCRIPTION": "Assombrit les bords pour concentrer le regard au centre.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "rayon", "LABEL": "Taille du centre clair", "TYPE": "float", "DEFAULT": 0.35, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "douceur", "LABEL": "Douceur", "TYPE": "float", "DEFAULT": 0.4, "MIN": 0.01, "MAX": 1.0}
    ]
}*/

void main() {
    float d = length((isf_FragNormCoord - 0.5) * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0));
    float keep = 1.0 - smoothstep(rayon, rayon + douceur, d);
    gl_FragColor = IMG_THIS_PIXEL(inputImage) * keep;
}
