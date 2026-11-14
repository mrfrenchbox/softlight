/*{
    "DESCRIPTION": "L'image d'un autre logiciel sur le même PC, par exemple TouchDesigner, par Spout (Windows) ou Syphon (Mac). (Simulée dans la maquette.)",
    "CATEGORIES": ["Live"],
    "INPUTS": [
        {"NAME": "fond", "LABEL": "Niveau du fond", "TYPE": "float", "DEFAULT": 0.25, "MIN": 0.0, "MAX": 1.0}
    ]
}*/

vec3 hsv(float h, float s, float v) {
    vec3 k = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
    return v * mix(vec3(1.0), k, s);
}

void main() {
    vec2 uv = vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y);
    float x = 0.5 + 0.3 * sin(TIME * 0.6);
    float body = length(vec2((uv.x - x) * 3.5, (uv.y - 0.62) * 1.6));
    float head = length(vec2((uv.x - x) * 3.5, (uv.y - 0.25) * 3.5));
    float figure = step(min(body - 0.35, head - 0.3), 0.0);
    gl_FragColor = vec4(hsv(fract(uv.x + TIME * 0.1), 1.0, mix(fond, 1.0, figure)), 1.0);
}
