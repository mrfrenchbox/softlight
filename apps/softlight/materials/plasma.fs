/*{
    "DESCRIPTION": "Des formes organiques qui se mélangent. Classique des clubs, très fluide.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 3.0},
        {"NAME": "zoom", "LABEL": "Taille des formes", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.5, "MAX": 12.0},
        {"NAME": "teinte", "LABEL": "Teinte", "TYPE": "float", "DEFAULT": 0.75, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "etendue", "LABEL": "Variété des couleurs", "TYPE": "float", "DEFAULT": 0.35, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "contraste", "LABEL": "Contraste", "TYPE": "float", "DEFAULT": 0.4, "MIN": 0.0, "MAX": 1.0}
    ]
}*/

vec3 hsv(float h, float s, float v) {
    vec3 k = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
    return v * mix(vec3(1.0), k, s);
}

void main() {
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0) * zoom;
    float t = BEAT * vitesse * 0.25;
    float k = sin(p.x + t) + sin(p.y * 1.3 - t * 1.2) + sin((p.x + p.y) * 0.7 + t * 0.6)
            + sin(length(p) * 2.0 - t * 1.6);
    float level = mix(1.0, 0.5 + 0.5 * sin(k * 1.5708), contraste);
    gl_FragColor = vec4(hsv(fract(teinte + k * etendue * 0.25), 0.9, level), 1.0);
}
