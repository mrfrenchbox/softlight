/*{
    "DESCRIPTION": "Des vagues de lumière qui traversent l'image ; la vitesse suit le tempo.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "vitesse", "LABEL": "Vitesse", "TYPE": "float", "DEFAULT": 1.0, "MIN": -4.0, "MAX": 4.0},
        {"NAME": "frequence", "LABEL": "Nombre de vagues", "TYPE": "float", "DEFAULT": 3.0, "MIN": 0.5, "MAX": 20.0},
        {"NAME": "nettete", "LABEL": "Netteté", "TYPE": "float", "DEFAULT": 0.4, "MIN": 0.0, "MAX": 1.0},
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [0.1, 0.55, 1.0, 1.0]},
        {"NAME": "fond", "LABEL": "Couleur du fond", "TYPE": "color", "DEFAULT": [0.0, 0.02, 0.08, 1.0]}
    ]
}*/

void main() {
    vec2 uv = isf_FragNormCoord;
    float phase = uv.x * frequence - BEAT * vitesse * 0.25 + 0.15 * sin(uv.y * 6.0);
    float w = 0.5 + 0.5 * sin(phase * 6.2831853);
    w = pow(w, 1.0 + nettete * 12.0);
    gl_FragColor = vec4(mix(fond.rgb, couleur.rgb, w), 1.0);
}
