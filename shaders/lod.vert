#version 450

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec4 aCol;   // rgb = Tint, a = Shade
layout(location = 2) in uint aLayer;
layout(location = 3) in uint aFlags; // 1 = Wasser, 2 = Baum

layout(set = 0, binding = 2, std140) uniform FrameUbo {
    mat4 uViewProj;
    mat4 uInvViewProj;
    mat4 uPrevViewProj;
    mat4 uShadowM;
    mat4 uShadowMFar;
    vec4 uCamPos;
    vec4 uSkyCol;
    vec4 uAmb;
    vec4 uTorch;
    vec4 uFogCol;
    vec4 uSunDir;
    vec4 uParams0; // time, fogFar, under, flash
    vec4 uParams1; // shadowOn, nearFade, volValid, frameIdx
};

layout(location = 0) out vec3 vWPos;
layout(location = 1) out float vShade;
layout(location = 2) flat out uint vSide;
layout(location = 3) flat out uint vLayer;
layout(location = 4) flat out uint vFlags;

void main() {
    vWPos = aPos;
    vShade = aCol.a;
    vSide = uint(floor(aCol.r * 255.0 + 0.5));
    vLayer = aLayer;
    vFlags = aFlags;
    gl_Position = uViewProj * vec4(aPos, 1.0);
}
