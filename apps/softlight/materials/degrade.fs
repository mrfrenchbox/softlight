/*{
    "DESCRIPTION": "Un fondu entre deux couleurs qui défile lentement. Idéal pour un fond calme.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "couleurA", "LABEL": "Couleur A", "TYPE": "color", "DEFAULT": [0.1, 0.3, 1.0, 1.0]},
        {"NAME": "couleurB", "LABEL": "Couleur B", "TYPE": "color", "DEFAULT": [1.0, 0.2, 0.6, 1.0]},
        {"NAME": "vitesse", "LABEL": "Défilement", "TYPE": "float", "DEFAULT": 0.25, "MIN": 0.0, "MAX": 2.0},
        {"NAME": "angle", "LABEL": "Angle", "TYPE": "float", "DEFAULT": 0.0, "MIN": 0.0, "MAX": 360.0}
    ]
}*/

void main() {
    float a = radians(angle);
    vec2 p = isf_FragNormCoord - 0.5;
    float along = dot(p, vec2(cos(a), sin(a)));
    // One full A → B → A cycle every four bars at speed 1.
    float t = 0.5 + 0.5 * sin((along + BEAT * vitesse / 16.0) * 6.2831853);
    gl_FragColor = vec4(mix(couleurA.rgb, couleurB.rgb, t), 1.0);
}
