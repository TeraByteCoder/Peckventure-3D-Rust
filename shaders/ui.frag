#version 450

layout(set = 0, binding = 0) uniform sampler2D uTex;

layout(push_constant) uniform UiPC {
    vec2 uSize;
    int uUseTex;
    int _pad;
};

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec4 vCol;

layout(location = 0) out vec4 fragColor;

void main() {
    if (uUseTex != 0) {
        vec4 t = texture(uTex, vUv);
        fragColor = t * vCol;
    } else {
        fragColor = vCol;
    }
    if (fragColor.a < 0.004) discard;
}
