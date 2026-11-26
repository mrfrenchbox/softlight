/*{
    "DESCRIPTION": "Une image vidéo en YUV 4:2:0 (un plan de luminance, deux plans de couleur à demi-taille) devenue RVB (utilisée par softlight, pas dans la bibliothèque). Les réglages sont la matrice de conversion : rouge = rougeY × Y + rougeU × U + rougeV × V + rougeK, et de même pour le vert et le bleu.",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "luma", "TYPE": "image"},
        {"NAME": "planU", "TYPE": "image"},
        {"NAME": "planV", "TYPE": "image"},
        {"NAME": "rougeY", "TYPE": "float"},
        {"NAME": "rougeU", "TYPE": "float"},
        {"NAME": "rougeV", "TYPE": "float"},
        {"NAME": "rougeK", "TYPE": "float"},
        {"NAME": "vertY", "TYPE": "float"},
        {"NAME": "vertU", "TYPE": "float"},
        {"NAME": "vertV", "TYPE": "float"},
        {"NAME": "vertK", "TYPE": "float"},
        {"NAME": "bleuY", "TYPE": "float"},
        {"NAME": "bleuU", "TYPE": "float"},
        {"NAME": "bleuV", "TYPE": "float"},
        {"NAME": "bleuK", "TYPE": "float"},
        {"NAME": "decalage", "TYPE": "float"}
    ]
}*/

void main() {
    vec2 p = isf_FragNormCoord;
    float y = IMG_NORM_PIXEL(luma, p).r;
    // Colour samples sitting on the left of each pair of pixels are read
    // a quarter of a colour sample further right.
    vec2 c = p + vec2(decalage, 0.0);
    vec3 yuv = vec3(y, IMG_NORM_PIXEL(planU, c).r, IMG_NORM_PIXEL(planV, c).r);
    vec3 rgb = vec3(
        dot(vec3(rougeY, rougeU, rougeV), yuv) + rougeK,
        dot(vec3(vertY, vertU, vertV), yuv) + vertK,
        dot(vec3(bleuY, bleuU, bleuV), yuv) + bleuK
    );
    gl_FragColor = vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
