/*{
    "DESCRIPTION": "Toutes les couleurs qui défilent. Sur des barres LED, donne un arc-en-ciel qui court.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 0.5, "MIN": -2.0, "MAX": 2.0},
        {"NAME": "cycles", "LABEL": "Répétitions", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.2, "MAX": 6.0},
        {"NAME": "saturation", "LABEL": "Saturation", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "angle", "LABEL": "Angle", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 360.0}
    ]
}*/

vec3 hsv(float h, float s, float v) {
    vec3 k = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
    return v * mix(vec3(1.0), k, s);
}

void main() {
    float a = radians(angle);
    float along = dot(isf_FragNormCoord - 0.5, vec2(cos(a), sin(a)));
    float hue = along * cycles - BEAT * vitesse / 8.0;
    gl_FragColor = vec4(hsv(fract(hue), saturation, 1.0), 1.0);
}
