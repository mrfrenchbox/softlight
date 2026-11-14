/*{
    "DESCRIPTION": "Une webcam ou une carte de capture branchée en USB. (Simulée dans la maquette : une silhouette qui se déplace.)",
    "CATEGORIES": ["Live"],
    "INPUTS": [
        {"NAME": "contraste", "LABEL": "Contraste", "TYPE": "float", "DEFAULT": 0.5, "MIN": 0.0, "MAX": 1.0}
    ]
}*/

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void main() {
    vec2 uv = vec2(isf_FragNormCoord.x, 1.0 - isf_FragNormCoord.y);
    float x = 0.5 + 0.3 * sin(TIME * 0.6);
    float body = length(vec2((uv.x - x) * 3.5, (uv.y - 0.62) * 1.6));
    float head = length(vec2((uv.x - x) * 3.5, (uv.y - 0.25) * 3.5));
    float figure = step(min(body - 0.35, head - 0.3), 0.0);
    float grain = hash(floor(uv * RENDERSIZE) + floor(TIME * 25.0)) * 0.15 * (1.0 - contraste);
    vec3 color = mix(vec3(0.12, 0.13, 0.16), vec3(0.75, 0.6, 0.5), figure) + grain;
    gl_FragColor = vec4(color, 1.0);
}
