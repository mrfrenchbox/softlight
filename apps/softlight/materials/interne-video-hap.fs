/*{
    "DESCRIPTION": "Une image HAP telle que la carte graphique la décompresse, devenue RVB à alpha prémultiplié (utilisée par softlight, pas dans la bibliothèque). forme : 0 HAP (couleur seule), 1 HAP Alpha ou HAP R, 2 HAP Q (YCoCg), 3 HAP Q Alpha (YCoCg et texture d'alpha), 4 HAP Alpha seule. largeur, hauteur : la part de la texture qui est l'image (elle est arrondie à des blocs de 4 pixels).",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "couleur", "TYPE": "image"},
        {"NAME": "transparence", "TYPE": "image"},
        {"NAME": "forme", "TYPE": "float"},
        {"NAME": "largeur", "TYPE": "float", "DEFAULT": 1.0},
        {"NAME": "hauteur", "TYPE": "float", "DEFAULT": 1.0}
    ]
}*/

void main() {
    // Texture coordinates, top row first, kept half a texel inside the
    // picture so the blocks' padding never bleeds in.
    vec2 part = vec2(largeur, hauteur);
    vec2 t = vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y) * part;
    t = min(t, part - 0.5 / IMG_SIZE(couleur));
    vec2 q = vec2(t.x, 1.0 - t.y);
    vec4 c = IMG_NORM_PIXEL(couleur, q);
    vec3 rgb = c.rgb;
    float a = 1.0;
    if (forme > 3.5) {
        // A matte: white, as transparent as it says.
        rgb = vec3(1.0);
        a = c.r;
    } else if (forme > 1.5) {
        // Scaled YCoCg: red = Co, green = Cg, blue = scale, alpha = Y.
        float scale = c.b * (255.0 / 8.0) + 1.0;
        float co = (c.r - 128.0 / 255.0) / scale;
        float cg = (c.g - 128.0 / 255.0) / scale;
        rgb = vec3(c.a + co - cg, c.a + cg, c.a - co - cg);
        if (forme > 2.5) {
            a = IMG_NORM_PIXEL(transparence, q).r;
        }
    } else if (forme > 0.5) {
        a = c.a;
    }
    a = clamp(a, 0.0, 1.0);
    gl_FragColor = vec4(clamp(rgb, 0.0, 1.0) * a, a);
}
