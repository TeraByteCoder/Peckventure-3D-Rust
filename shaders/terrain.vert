#version 450

layout(location = 0) in ivec4 aPos;
layout(location = 1) in uvec2 aUv;
layout(location = 2) in uvec2 aS;
layout(location = 3) in uvec4 aL;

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

layout(push_constant) uniform TerrainPC {
    vec3 uChunkOrigin;
    int uIsWater;
};

layout(location = 0) out vec2 vUv;
layout(location = 1) flat out float vLayer;
layout(location = 2) out float vSky;
layout(location = 3) out float vBlk;
layout(location = 4) out float vAO;
layout(location = 5) out float vShade;
layout(location = 6) flat out float vFlags;
layout(location = 7) out float vDist;
layout(location = 8) out vec3 vWPos;

void main() {
    vec3 p = vec3(aPos.xyz) * (1.0 / 64.0) + uChunkOrigin;
    float p0y = p.y;
    float fl = float(aS.y);
    float fracUv = step(7.5, mod(fl, 16.0));
    float flLow = mod(fl, 8.0);
    float wind = mod(flLow, 2.0);
    float leaf = step(3.5, flLow);
    float t = uParams0.x;

    vec2 uvRaw = vec2(aUv);
    vec2 uv = mix(uvRaw, uvRaw * (1.0 / 255.0), fracUv);

    if (uIsWater != 0) {
        p.y += (sin(t * 1.6 + p.x * 0.9 + p.z * 0.6) * 0.04 + sin(t * 2.3 - p.z * 1.3) * 0.025) * step(0.5, fract(p0y));
    }
    if (wind > 0.5) {
        float s = sin(t * 2.1 + p.x * 0.8 + p.z * 0.55) + sin(t * 3.3 + p.z * 1.1) * 0.4;
        p.x += s * 0.07 * uv.y;
        p.z += s * 0.05 * uv.y;
    }
    if (leaf > 0.5) {
        p.x += sin(t * 1.3 + p.y * 0.7 + p.z * 0.4) * 0.035;
        p.z += cos(t * 1.1 + p.x * 0.6) * 0.03;
    }

    vUv = uv;
    vLayer = float(aL.x);
    vSky = float(aL.y) * (1.0 / 255.0);
    vBlk = float(aL.z) * (1.0 / 255.0);
    vAO = float(aL.w) * (1.0 / 255.0);
    vShade = float(aS.x) * (1.0 / 255.0);
    vFlags = flLow;
    vWPos = p;
    vDist = length(p - uCamPos.xyz);
    gl_Position = uViewProj * vec4(p, 1.0);
}
