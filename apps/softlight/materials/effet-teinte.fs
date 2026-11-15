/*{
    "DESCRIPTION": "Fait tourner toutes les couleurs du média. Une vidéo bleue devient rouge, verte…",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "rotation", "LABEL": "Rotation de teinte", "TYPE": "float", "DEFAULT": 0.33, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "vitesse", "LABEL": "Rotation au tempo", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 2.0}
    ]
}*/

// Turns colours around the grey axis (keeps their lightness).
vec3 rotate_hue(vec3 c, float turns) {
    float a = turns * 6.2831853;
    vec3 k = vec3(0.57735);
    return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - cos(a));
}

void main() {
    vec4 c = IMG_THIS_PIXEL(inputImage);
    gl_FragColor = vec4(clamp(rotate_hue(c.rgb, rotation + BEAT * vitesse / 16.0), 0.0, 1.0), c.a);
}
