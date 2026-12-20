#version 450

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

layout(location = 0) in vec3 vNorm;
layout(location = 1) in vec3 vCol;
layout(location = 2) in float vAlpha;
layout(location = 3) in vec3 vEm;
layout(location = 4) in float vUnlit;
layout(location = 5) in float vDist;
layout(location = 6) in vec3 vWPos;

layout(location = 0) out vec4 fragColor;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2(1.0, 0.0)), f.x),
        mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), f.x),
        f.y
    );
}

void main() {
    float uTime = uParams0.x;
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
        vec3 viewDir = vDist > 0.0001 ? (vWPos - uCamPos.xyz) / vDist : vec3(0.0, 0.0, 1.0);
        float fd = vDist / max(uFogFar, 1.0);
        float distFog = smoothstep(0.28, 1.0, fd);
        float fog = clamp(distFog * distFog * 0.72 + (1.0 - exp(-fd * 0.62)) * 0.14, 0.0, 0.94);
        float mu = dot(viewDir, normalize(uSunDir.xyz));
        float hor = exp(-max(viewDir.y, 0.0) * 5.0);
        vec3 fogBase = mix(uFogCol.rgb, uSkyCol.rgb * 0.68 + uAmb.rgb * 0.32, 0.25 * (1.0 - hor));
        float mie = pow(max(mu, 0.0001), 5.0) * 0.45 + pow(max(mu, 0.0001), 24.0) * 0.35;
        vec3 fc = fogBase + uSkyCol.rgb * vec3(1.12, 0.88, 0.60) * mie * (0.45 + 0.55 * hor);
        if (uUnder > 0.5) {
            fog = clamp(vDist / 18.0, 0.0, 1.0);
            fc = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
        }
        col = mix(col, fc, fog);
    }
    fragColor = vec4(col, vAlpha);
}
