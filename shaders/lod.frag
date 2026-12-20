#version 450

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

layout(location = 0) in vec3 vCol;
layout(location = 1) in float vShade;
layout(location = 2) in vec3 vWPos;
layout(location = 3) in float vFlags;

layout(location = 0) out vec4 fragColor;

void main() {
    float uTime = uParams0.x;
    float uFogFar = uParams0.y;
    float uUnder = uParams0.z;
    float uFlash = uParams0.w;

    // Sanftes Sonnen-/Himmelslicht passend zum Terrain-Shader
    vec3 light = uSkyCol.rgb * 0.96 + uAmb.rgb * 0.95 + vec3(uFlash);
    light *= vShade;
    vec3 col = vCol * light;

    // Leichtes Fresnel-Schimmern auf dem fernen Ozean
    float camDist = length(vWPos - uCamPos.xyz);
    if (vFlags > 0.5) {
        vec3 N = vec3(0.0, 1.0, 0.0);
        vec3 V = normalize(uCamPos.xyz - vWPos);
        float fres = clamp(1.0 - abs(dot(N, V)), 0.0, 1.0);
        col = mix(col, uFogCol.rgb * 0.85, pow(max(fres, 0.0001), 3.0) * 0.5);
        float wave = sin(vWPos.x * 0.11 + uTime * 0.8) * cos(vWPos.z * 0.09 - uTime * 0.6);
        col += uSkyCol.rgb * max(wave, 0.0) * 0.04;
    }

    // Einheitlicher atmosphärischer Fernnebel über volle 3000+ Blöcke
    float fd = camDist / max(uFogFar, 1.0);
    float fog = smoothstep(0.08, 0.97, fd);
    fog = clamp(fog * fog * (3.0 - 2.0 * fog) + (1.0 - exp(-fd * 1.55)) * 0.24, 0.0, 1.0);
    vec3 fogCol = uFogCol.rgb;
    if (uUnder > 0.5) {
        fog = clamp(camDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);
    fragColor = vec4(col, 1.0);
}
