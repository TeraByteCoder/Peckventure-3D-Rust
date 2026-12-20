#version 450

layout(set = 0, binding = 0) uniform sampler2D uTex;

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec4 vCol;

layout(location = 0) out vec4 fragColor;

void main() {
    vec4 t = texture(uTex, vUv);
    if (t.a < 0.35) discard;
    fragColor = vec4(t.rgb * vCol.rgb, t.a * vCol.a);
}
