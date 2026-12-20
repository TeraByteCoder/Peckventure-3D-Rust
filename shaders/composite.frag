#version 450

layout(set = 0, binding = 0) uniform sampler2D uScene;
layout(set = 0, binding = 1) uniform sampler2D uBloom;

layout(push_constant) uniform CompPC {
    vec4 uParams; // bloomStr, vig, warm, hurt
};

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 fragColor;

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    float uBloomStr = uParams.x;
    float uVig = uParams.y;
    float uWarm = uParams.z;
    float uHurt = uParams.w;
    vec3 c = texture(uScene, vUv).rgb + texture(uBloom, vUv).rgb * uBloomStr;
    vec2 d = vUv - 0.5;
    float v = clamp(1.0 - dot(d, d) * 2.2, 0.0, 1.0);
    c *= mix(1.0, v, uVig);
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(l), c, 1.08);
    c *= vec3(1.0 + uWarm * 0.06, 1.0, 1.0 - uWarm * 0.06);
    c = mix(c, c * vec3(1.4, 0.45, 0.4), uHurt * (1.0 - v) * 1.4);
    c = aces(c);
    c = pow(max(c, vec3(0.0)), vec3(1.0 / 2.2));
    fragColor = vec4(c, 1.0);
}
