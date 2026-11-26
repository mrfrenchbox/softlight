/*{
    "DESCRIPTION": "Une image vidéo RVBA (transparence droite) recopiée à alpha prémultiplié, ce que l'affichage attend (utilisée par softlight, pas dans la bibliothèque).",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"}
    ]
}*/

void main() {
    vec4 c = IMG_THIS_PIXEL(inputImage);
    gl_FragColor = vec4(c.rgb * c.a, c.a);
}
