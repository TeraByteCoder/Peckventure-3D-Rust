#version 450

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec4 aCol; // rgb = sRGB/255 (normalized), a = shade/255

layout(set = 0, binding = 0, std140) uniform FrameUbo {
    mat4 uViewProj;
    mat4 uShadowM;
    vec4 uCamPos;
    vec4 uSkyCol;
    vec4 uAmb;
    vec4 uTorch;
    vec4 uFogCol;
    vec4 uSunDir;
    vec4 uParams0; // time, fogFar, under, flash
    vec4 uParams1; // shadowOn, nearFade, 0, 0
};

layout(location = 0) out vec3 vCol;
layout(location = 1) out float vShade;
layout(location = 2) out vec3 vWPos;
layout(location = 3) out float vFlags;

void main() {
    // sRGB -> linear
    vCol = pow(max(aCol.rgb, vec3(0.0)), vec3(2.2));
    vShade = aCol.a;
    vWPos = aPos;
    // Flag via exakter Wasserhöhe (30.875)
    vFlags = (abs(aPos.y - 30.875) < 0.02 && aCol.b > aCol.r + 0.1) ? 1.0 : 0.0;
    gl_Position = uViewProj * vec4(aPos, 1.0);
}
