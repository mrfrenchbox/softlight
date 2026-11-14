/*{
    "DESCRIPTION": "Correction de couleur d'une surface (utilisée par softlight, pas dans la bibliothèque). 0,5 = neutre.",
    "CATEGORIES": ["Internal"],
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "luminosite", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "contraste", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "saturation", "TYPE": "float", "DEFAULT": 0.5},
        {"NAME": "teinte", "TYPE": "float", "DEFAULT": 0.0}
    ]
}*/

vec3 rotate_hue(vec3 c, float turns) {
    float a = turns * 6.2831853;
    vec3 k = vec3(0.57735);
    return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - cos(a));
}

void main() {
    vec4 c = IMG_THIS_PIXEL(inputImage);
    vec3 rgb = rotate_hue(c.rgb, teinte);
    float luma = dot(rgb, vec3(0.299, 0.587, 0.114));
    rgb = mix(vec3(luma), rgb, saturation * 2.0);
    rgb = (rgb - 0.5) * (contraste * 2.0) + 0.5;
    gl_FragColor = vec4(clamp(rgb * luminosite * 2.0, 0.0, 1.0), c.a);
}
