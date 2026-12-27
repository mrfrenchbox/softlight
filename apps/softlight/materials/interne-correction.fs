/*{
    "DESCRIPTION": "Cadrage et correction de couleur d'une surface (utilisée par softlight, pas dans la bibliothèque). Valeurs reçues telles quelles ; 0,5 = neutre pour la couleur.",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "luminosite", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "contraste", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "saturation", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "teinte", "TYPE": "float", "DEFAULT": 0.0},
        {"NAME": "aspect", "TYPE": "float", "DEFAULT": 1.0},
        {"NAME": "largeur", "TYPE": "float", "DEFAULT": 1.0},
        {"NAME": "hauteur", "TYPE": "float", "DEFAULT": 1.0},
        {"NAME": "zoom", "TYPE": "float", "DEFAULT": 1.0},
        {"NAME": "rotation", "TYPE": "float", "DEFAULT": 0.0},
        {"NAME": "decalageX", "TYPE": "float", "DEFAULT": 0.0},
        {"NAME": "decalageY", "TYPE": "float", "DEFAULT": 0.0},
        {"NAME": "bandes", "TYPE": "float", "DEFAULT": 0.0}
    ]
}*/

vec3 rotate_hue(vec3 c, float turns) {
    float a = turns * 6.2831853;
    vec3 k = vec3(0.57735);
    return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - cos(a));
}

void main() {
    // Surface coordinates with y down, like the rest of softlight.
    vec2 uv = vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y);
    // Into the surface's real proportions, turned and zoomed…
    vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
    float a = radians(rotation);
    p = vec2(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a)) / max(zoom, 0.05);
    // …then into the picture, laid as the fit asks.
    vec2 q = p / vec2(largeur, hauteur) + 0.5 + vec2(decalageX, decalageY);
    if (q.x < 0.0 || q.x > 1.0 || q.y < 0.0 || q.y > 1.0) {
        // Outside the picture: what is below shows (0), or black bars (1).
        gl_FragColor = vec4(0.0, 0.0, 0.0, bandes);
        return;
    }
    vec4 c = IMG_NORM_PIXEL(inputImage, vec2(q.x, 1.0 - q.y));
    vec3 rgb = rotate_hue(c.rgb, teinte);
    float luma = dot(rgb, vec3(0.299, 0.587, 0.114));
    rgb = mix(vec3(luma), rgb, saturation * 2.0);
    rgb = (rgb - 0.5) * (contraste * 2.0) + 0.5;
    gl_FragColor = vec4(clamp(rgb * luminosite * 2.0, 0.0, 1.0), c.a);
}
