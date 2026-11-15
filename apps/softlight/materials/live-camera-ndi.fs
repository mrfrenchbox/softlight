/*{
    "DESCRIPTION": "Une caméra ou un logiciel qui diffuse en NDI sur le réseau. (Simulée dans la maquette.)",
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
    float x = 0.5 + 0.3 * sin(TIME * 0.45 + 1.0);
    float body = length(vec2((uv.x - x) * 3.5, (uv.y - 0.62) * 1.6));
    float head = length(vec2((uv.x - x) * 3.5, (uv.y - 0.25) * 3.5));
    float figure = step(min(body - 0.35, head - 0.3), 0.0);
    float grain = hash(floor(uv * RENDERSIZE) + floor(TIME * 25.0)) * 0.12 * (1.0 - contraste);
    vec3 color = mix(vec3(0.1, 0.12, 0.2), vec3(0.8, 0.7, 0.6), figure) + grain;
    gl_FragColor = vec4(color, 1.0);
}
