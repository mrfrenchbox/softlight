/*{
    "DESCRIPTION": "Une couleur unie. Le plus simple : utile pour colorer tout un mur de LED d'un coup.",
    "CATEGORIES": ["Generator"],
    "INPUTS": [
        {"NAME": "couleur", "LABEL": "Couleur", "TYPE": "color", "DEFAULT": [1.0, 0.55, 0.15, 1.0]},
        {"NAME": "niveau", "LABEL": "Luminosité", "TYPE": "float", "DEFAULT": 1.0, "MIN": 0.0, "MAX": 1.0}
    ]
}*/

void main() {
    gl_FragColor = vec4(couleur.rgb * niveau, 1.0);
}
