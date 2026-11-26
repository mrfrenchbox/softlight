/*{
    "DESCRIPTION": "Réduit une image en faisant la moyenne de chaque zone, pour le pixel mapping (utilisée par softlight).",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"}
    ]
}*/

// Each pixel of the small copy is the average of the pixels of the picture
// it covers. Read exactly on the edge between two pixels, the card's
// filtering gives their average: N reads two pixels apart cover 2N pixels
// (at most 8 x 8 reads). How many depends on the sizes alone, the same for
// every pixel. Without it, a detail finer than the copy (the grain of a
// video, a star) would be read or missed depending on where it falls, and
// flicker on the LED pixels.
void main() {
    vec2 size = IMG_SIZE(inputImage);
    vec2 reads = clamp(ceil(size / RENDERSIZE * 0.5), vec2(1.0), vec2(8.0));
    // The first edge, so that the 2N pixels read are centred on this pixel.
    vec2 first = floor(isf_FragNormCoord * size - reads + 0.5) + 1.0;
    vec4 sum = vec4(0.0);
    for (int y = 0; y < 8; y++) {
        if (float(y) >= reads.y) {
            break;
        }
        for (int x = 0; x < 8; x++) {
            if (float(x) >= reads.x) {
                break;
            }
            sum += IMG_NORM_PIXEL(inputImage, (first + 2.0 * vec2(float(x), float(y))) / size);
        }
    }
    gl_FragColor = sum / (reads.x * reads.y);
}
