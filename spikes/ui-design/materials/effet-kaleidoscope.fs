/*{
    "DESCRIPTION": "Découpe l'image en facettes tournantes autour du centre.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "facettes", "LABEL": "Nombre de facettes", "TYPE": "float", "DEFAULT": 6.0, "MIN": 2.0, "MAX": 16.0},
        {"NAME": "vitesse", "LABEL": "Rotation au tempo", "TYPE": "float", "DEFAULT": 0.25, "MIN": -2.0, "MAX": 2.0}
    ]
}*/

void main() {
    vec2 aspect = vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0);
    vec2 p = (isf_FragNormCoord - 0.5) * aspect;
    float slice = 6.2831853 / floor(facettes);
    float a = atan(p.y, p.x) + BEAT * vitesse * 0.1;
    a = mod(a, slice);
    a = abs(a - slice * 0.5);
    vec2 q = vec2(cos(a), sin(a)) * length(p);
    gl_FragColor = IMG_NORM_PIXEL(inputImage, q / aspect + 0.5);
}
