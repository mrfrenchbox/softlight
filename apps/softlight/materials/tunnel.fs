/*{
    "DESCRIPTION": "Un tunnel qui défile vers le centre. Effet d'aspiration.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": -4.0, "MAX": 4.0},
        {"NAME": "anneaux", "LABEL": "Nombre d'anneaux", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.5, "MAX": 12.0},
        {"NAME": "rotation", "LABEL": "Rotation", "TYPE": "float", "DEFAULT": 0.2, "MIN": -2.0, "MAX": 2.0},
        {"NAME": "teinte", "LABEL": "Teinte", "TYPE": "float", "DEFAULT": 0.7, "MIN": 0.0, "MAX": 1.0}
    ]
}*/

vec3 hsv(float h, float s, float v) {
    vec3 k = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
    return v * mix(vec3(1.0), k, s);
}

void main() {
    vec2 p = (isf_FragNormCoord - 0.5) * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0);
    float r = max(length(p), 0.01);
    float a = atan(p.y, p.x) / 6.2831853 + BEAT * rotation * 0.05;
    float depth = 0.3 / r + BEAT * vitesse * 0.25;
    float bands = 0.5 + 0.5 * sin(depth * anneaux * 6.2831853);
    float fog = min(r * 3.0, 1.0);
    gl_FragColor = vec4(hsv(fract(teinte + a + depth * 0.05), 0.85, bands * fog), 1.0);
}
