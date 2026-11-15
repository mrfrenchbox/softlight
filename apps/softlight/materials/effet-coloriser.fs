/*{
    "DESCRIPTION": "Teinte tout le média d'une seule couleur, en gardant la lumière.",
    "CATEGORIES": ["Filter"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.3, 0.1, 1.0]}
    ]
}*/

void main() {
    vec4 c = IMG_THIS_PIXEL(inputImage);
    float light = dot(c.rgb, vec3(0.299, 0.587, 0.114));
    gl_FragColor = vec4(clamp(couleur.rgb * light * 1.5, 0.0, 1.0), c.a);
}
