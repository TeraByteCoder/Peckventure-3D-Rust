#version 450

layout(set = 0, binding = 0) uniform sampler2D uSrc;

layout(push_constant) uniform BrightPC {
    float uThresh;
};

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 fragColor;

void main() {
    vec3 c = texture(uSrc, vUv).rgb;
    if (any(isnan(c)) || any(isinf(c))) {
        c = vec3(0.0);
    }
    float lum = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float w = smoothstep(uThresh, uThresh + 0.35, lum);
    fragColor = vec4(c * w, 1.0);
}
