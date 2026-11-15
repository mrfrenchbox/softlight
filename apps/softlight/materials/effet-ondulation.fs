/*{
    "DESCRIPTION": "Fait onduler l'image comme sous l'eau.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "amplitude", "LABEL": "Amplitude", "TYPE": "float", "DEFAULT": 0.02, "MIN": 0.0, "MAX": 0.1},
        {"NAME": "frequence", "LABEL": "Fréquence", "TYPE": "float", "DEFAULT": 18.0, "MIN": 1.0, "MAX": 60.0},
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 4.0}
    ]
}*/

void main() {
    vec2 uv = isf_FragNormCoord;
    float t = BEAT * vitesse;
    uv += vec2(sin(uv.y * frequence + t * 3.0), cos(uv.x * frequence * 0.8 + t * 2.0)) * amplitude;
    gl_FragColor = IMG_NORM_PIXEL(inputImage, uv);
}
