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

layout(location = 0) in vec3 vNorm;
layout(location = 1) in vec3 vCol;
layout(location = 2) in float vAlpha;
layout(location = 3) in vec3 vEm;
layout(location = 4) in float vUnlit;
layout(location = 5) in float vDist;

layout(location = 0) out vec4 fragColor;

void main() {
    float uFogFar = uParams0.y;
    float uUnder = uParams0.z;
    vec3 col;
    if (vUnlit > 0.5) {
        col = vCol + vEm;
    } else {
        float ndl = max(dot(normalize(vNorm), uSunDir.xyz), 0.0);
        float hemi = normalize(vNorm).y * 0.25 + 0.75;
        vec3 lit = (uAmb.rgb * 1.4 + uSkyCol.rgb * (0.45 + ndl * 0.55)) * hemi;
        col = vCol * lit + vEm;
    }
    if (vUnlit < 0.8) {
        float fd = vDist / max(uFogFar, 1.0);
        float fog = smoothstep(0.08, 0.97, fd);
        fog = clamp(fog * fog * (3.0 - 2.0 * fog) + (1.0 - exp(-fd * 1.55)) * 0.24, 0.0, 1.0);
        vec3 fc = uFogCol.rgb;
        if (uUnder > 0.5) {
            fog = clamp(vDist / 18.0, 0.0, 1.0);
            fc = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
        }
        col = mix(col, fc, fog);
    }
    fragColor = vec4(col, vAlpha);
}
