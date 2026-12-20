#version 450

layout(location = 0) in ivec4 aPos;
layout(location = 1) in uvec2 aUv;
layout(location = 2) in uvec2 aS;
layout(location = 3) in uvec4 aL;

layout(push_constant) uniform DepthPC {
    mat4 uLightVP;
    vec4 uChunkOrigin;
};

layout(location = 0) out vec2 vUv;
layout(location = 1) flat out float vLayer;

void main() {
    float fracUv = step(7.5, mod(float(aS.y), 16.0));
    vec2 uvRaw = vec2(aUv);
    vUv = mix(uvRaw, uvRaw * (1.0 / 255.0), fracUv);
    vLayer = float(aL.x);
    vec3 p = vec3(aPos.xyz) * (1.0 / 64.0) + uChunkOrigin.xyz;
    gl_Position = uLightVP * vec4(p, 1.0);
}
