#version 450

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
// Per-instance
layout(location = 2) in vec4 iM0;
layout(location = 3) in vec4 iM1;
layout(location = 4) in vec4 iM2;
layout(location = 5) in vec4 iM3;
layout(location = 6) in vec4 iCol; // rgb linear, a
layout(location = 7) in vec4 iEm;  // rgb emissive, a = unlit

layout(set = 0, binding = 0, std140) uniform FrameUbo {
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

layout(location = 0) out vec3 vNorm;
layout(location = 1) out vec3 vCol;
layout(location = 2) out float vAlpha;
layout(location = 3) out vec3 vEm;
layout(location = 4) out float vUnlit;
layout(location = 5) out float vDist;
layout(location = 6) out vec3 vWPos;

void main() {
    mat4 M = mat4(iM0, iM1, iM2, iM3);
    vec4 wp = M * vec4(aPos, 1.0);
    vNorm = normalize(mat3(M) * aNorm);
    vCol = iCol.rgb;
    vAlpha = iCol.a;
    vEm = iEm.rgb;
    vUnlit = iEm.a;
    vWPos = wp.xyz;
    vDist = length(wp.xyz - uCamPos.xyz);
    gl_Position = uViewProj * wp;
}
