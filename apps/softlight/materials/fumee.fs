/*{
    "DESCRIPTION": "Un bruit doux et mouvant, façon fumée ou nuage. Bon fond discret.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 0.3, "MIN": 0.0, "MAX": 2.0},
        {"NAME": "grain", "LABEL": "Taille des volutes", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.5, "MAX": 12.0},
        {"NAME": "contraste", "LABEL": "Contraste", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.45, 0.6, 1.0, 1.0]}
    ]
}*/

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 s = f * f * (3.0 - 2.0 * f);
    float a = mix(hash(i), hash(i + vec2(1.0, 0.0)), s.x);
    float b = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), s.x);
    return mix(a, b, s.y);
}

// Four layers of noise, each finer and fainter: soft, natural volutes.
float fbm(vec2 p) {
    float v = 0.0;
    float amp = 0.5;
    for (int i = 0; i < 4; i++) {
        v += amp * noise(p);
        p = p * 2.03 + vec2(1.7, 9.2);
        amp *= 0.5;
    }
    return v;
}

void main() {
    vec2 p = isf_FragNormCoord * vec2(RENDERSIZE.x / RENDERSIZE.y, 1.0) * grain;
    float t = BEAT * vitesse * 0.1;
    float n = fbm(p + vec2(t, -t * 0.6) + fbm(p - t) * 0.8);
    float level = clamp((n - 0.5) * (1.0 + contraste * 4.0) + 0.5, 0.0, 1.0);
    gl_FragColor = vec4(couleur.rgb * level, 1.0);
}
