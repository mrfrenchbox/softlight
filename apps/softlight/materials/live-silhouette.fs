/*{
    "DESCRIPTION": "La silhouette détectée par la caméra, en blanc sur noir : sert de masque ou fait réagir les effets. (Simulée dans la maquette.)",
    "CATEGORIES": ["Live"],
    "INPUTS": [
        {"NAME": "douceur", "LABEL": "Douceur du contour", "TYPE": "float", "DEFAULT": 0.02, "MIN": 0.0, "MAX": 0.2}
    ]
}*/

void main() {
    vec2 uv = vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y);
    float x = 0.5 + 0.3 * sin(TIME * 0.6);
    float body = length(vec2((uv.x - x) * 3.5, (uv.y - 0.62) * 1.6)) - 0.35;
    float head = length(vec2((uv.x - x) * 3.5, (uv.y - 0.25) * 3.5)) - 0.3;
    float figure = 1.0 - smoothstep(-douceur, douceur, min(body, head));
    gl_FragColor = vec4(vec3(figure), 1.0);
}
