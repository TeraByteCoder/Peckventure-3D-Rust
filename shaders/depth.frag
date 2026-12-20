#version 450

layout(set = 0, binding = 0) uniform sampler2DArray uTex;

layout(location = 0) in vec2 vUv;
layout(location = 1) flat in float vLayer;

void main() {
    if (texture(uTex, vec3(vUv, vLayer)).a < 0.5) discard;
}
