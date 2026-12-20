#version 450

layout(set = 0, binding = 0) uniform sampler2D uSrc;

layout(push_constant) uniform BlurPC {
    vec2 uDir;
};

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 fragColor;

void main() {
    vec3 c = texture(uSrc, vUv).rgb * 0.227027;
    c += texture(uSrc, vUv + uDir * 1.384615).rgb * 0.316216;
    c += texture(uSrc, vUv - uDir * 1.384615).rgb * 0.316216;
    c += texture(uSrc, vUv + uDir * 3.230769).rgb * 0.070270;
    c += texture(uSrc, vUv - uDir * 3.230769).rgb * 0.070270;
    fragColor = vec4(c, 1.0);
}
