/*{
    "DESCRIPTION": "Des flammes qui montent du bas de l'image.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 4.0},
        {"NAME": "hauteur", "LABEL": "Hauteur des flammes", "TYPE": "float", "DEFAULT": 0.6, "MIN": 0.1, "MAX": 1.5},
        {"NAME": "intensite", "LABEL": "Intensité", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 2.0},
        {"NAME": "froid", "LABEL": "Flamme froide (bleue)", "TYPE": "bool", "DEFAULT": false}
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

void main() {
    vec2 uv = isf_FragNormCoord;
    float t = BEAT * vitesse * 0.5;
    float n = noise(vec2(uv.x * 8.0, uv.y * 6.0 - t * 3.0)) * 0.6
            + noise(vec2(uv.x * 16.0, uv.y * 12.0 - t * 5.0)) * 0.4;
    float heat = clamp((1.0 - uv.y / hauteur) * 0.9 + n * 0.7 - 0.45, 0.0, 1.0) * intensite;
    vec3 fire = vec3(pow(heat, 0.8), pow(heat, 1.8), pow(heat, 4.0));
    gl_FragColor = vec4(froid ? fire.bgr : fire, 1.0);
}
