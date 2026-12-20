#version 450

layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec4 aCol;

layout(push_constant) uniform UiPC {
    vec2 uSize;
    int uUseTex;
    int _pad;
};

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec4 vCol;

void main() {
    vec2 ndc = (aPos / uSize) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, ndc.y, 0.0, 1.0);
    vUv = aUv;
    vCol = aCol;
}
