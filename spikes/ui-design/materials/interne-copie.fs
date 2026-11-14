/*{
    "DESCRIPTION": "Recopie une image, par exemple en plus petit pour le pixel mapping (utilisée par softlight).",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"}
    ]
}*/

void main() {
    gl_FragColor = IMG_THIS_PIXEL(inputImage);
}
