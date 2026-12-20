#version 450

layout(location = 0) in vec2 aCorner;
layout(location = 1) in vec4 iPosScale;
layout(location = 2) in vec4 iUv;
layout(location = 3) in vec4 iCol;

layout(push_constant) uniform SpritePC {
    mat4 uViewProj;
    vec4 uCamRight;
    vec4 uCamUp;
};

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec4 vCol;

void main() {
    vec3 wp = iPosScale.xyz + (uCamRight.xyz * aCorner.x + uCamUp.xyz * aCorner.y) * iPosScale.w;
    vUv = mix(iUv.xy, iUv.zw, vec2(aCorner.x + 0.5, 0.5 - aCorner.y));
    vCol = iCol;
    gl_Position = uViewProj * vec4(wp, 1.0);
}
