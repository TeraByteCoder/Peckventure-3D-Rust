#version 450

layout(set = 0, binding = 0) uniform sampler2DArray uTex;
layout(set = 0, binding = 1) uniform sampler2D uShadowMap;
layout(set = 0, binding = 2, std140) uniform FrameUbo {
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

layout(push_constant) uniform TerrainPC {
    vec3 uChunkOrigin;
    int uIsWater;
};

layout(location = 0) in vec2 vUv;
layout(location = 1) flat in float vLayer;
layout(location = 2) in float vSky;
layout(location = 3) in float vBlk;
layout(location = 4) in float vAO;
layout(location = 5) in float vShade;
layout(location = 6) flat in float vFlags;
layout(location = 7) in float vDist;
layout(location = 8) in vec3 vWPos;

layout(location = 0) out vec4 fragColor;

float bayer4(vec2 p) {
    ivec2 c = ivec2(p) & 3;
    int x = c.x ^ c.y;
    int b0 = ((x & 1) << 3) | ((c.y & 1) << 2) | (x & 2) | ((c.y & 2) >> 1);
    return float(b0) * (1.0 / 16.0);
}

void main() {
    float uTime = uParams0.x;
    float uFogFar = uParams0.y;
    float uUnder = uParams0.z;
    float uFlash = uParams0.w;
    float uShadowOn = uParams1.x;
    float uNearFade = uParams1.y;

    if (uNearFade > 0.0 && uIsWater == 0) {
        float camDist = length(vWPos - uCamPos.xyz);
        float keep = smoothstep(0.95, 2.8, camDist);
        if (keep <= 0.0 || (keep < 1.0 && bayer4(gl_FragCoord.xy) >= keep)) {
            discard;
        }
    }

    vec4 t = texture(uTex, vec3(vUv, vLayer));
    if (uIsWater != 0) {
        vec2 wuv = vWPos.xz * 0.5 + vec2(uTime * 0.05, uTime * 0.03);
        vec4 t2 = texture(uTex, vec3(fract(wuv), vLayer));
        t.rgb = mix(t.rgb, t2.rgb, 0.5);
    } else if (t.a < 0.5) {
        discard;
    }
    vec3 albedo = t.rgb;

    float sunVis = 1.0;
    if (uShadowOn > 0.01 && vSky > 0.3 && uIsWater == 0) {
        vec3 N = normalize(cross(dFdx(vWPos), dFdy(vWPos)));
        vec4 sh = uShadowM * vec4(vWPos + N * 0.06 + uSunDir.xyz * 0.04, 1.0);
        vec3 sc = sh.xyz / sh.w;
        if (sc.x > 0.0 && sc.x < 1.0 && sc.y > 0.0 && sc.y < 1.0 && sc.z < 1.0) {
            float s = 0.0;
            for (int i = 0; i < 4; i++) {
                vec2 o = vec2(float(i % 2) - 0.5, float(i / 2) - 0.5) * (1.2 / 1024.0);
                s += step(sc.z - 0.0008, texture(uShadowMap, sc.xy + o).r);
            }
            s *= 0.25;
            float ndl = dot(N, uSunDir.xyz);
            float facing = mod(floor(vFlags), 2.0) > 0.5 ? 1.0 : smoothstep(-0.05, 0.2, ndl);
            float edge = smoothstep(0.0, 0.08, min(min(sc.x, 1.0 - sc.x), min(sc.y, 1.0 - sc.y)));
            sunVis = mix(1.0, min(s, facing), edge);
        }
    }

    float sky = pow(max(vSky, 0.0001), 1.6) * (1.0 - uShadowOn * 0.5 * (1.0 - sunVis));
    float blk = pow(max(vBlk, 0.0001), 2.1) * 1.15;
    vec3 light = uSkyCol.rgb * sky + uTorch.rgb * blk + uAmb.rgb * (0.35 + 0.65 * sky) + vec3(uFlash) * sky;
    light *= vAO * vShade;
    vec3 col = albedo * light;

    float glow = mod(floor(vFlags * 0.5), 2.0);
    if (glow > 0.5) {
        float lum = max(albedo.r, max(albedo.g, albedo.b));
        col += albedo * 2.2 * smoothstep(0.42, 0.95, lum);
    }

    float camDist = length(vWPos - uCamPos.xyz);
    float alpha = 1.0;
    if (uIsWater != 0) {
        float fres = clamp(1.0 - abs(normalize(uCamPos.xyz - vWPos).y), 0.0, 1.0);
        col = mix(col, uFogCol.rgb * (0.35 + 0.5 * sky), pow(max(fres, 0.0001), 3.0) * 0.55 * sky);
        float spWave = max(0.0, sin(vWPos.x * 7.3 + uTime * 1.7 + sin(vWPos.z * 1.3)) * sin(vWPos.z * 6.1 - uTime * 1.3 + sin(vWPos.x * 1.7)));
        float spark = pow(max(spWave, 0.0001), 60.0);
        col += uSkyCol.rgb * spark * 0.28 * sky * (1.0 - smoothstep(10.0, 40.0, camDist));
        alpha = 0.72 + pow(max(fres, 0.0001), 2.0) * 0.24;
    }

    float fd = camDist / max(uFogFar, 1.0);
    float fog = smoothstep(0.08, 0.97, fd);
    fog = clamp(fog * fog * (3.0 - 2.0 * fog) + (1.0 - exp(-fd * 1.55)) * 0.24, 0.0, 1.0);
    vec3 fogCol = uFogCol.rgb;
    if (uUnder > 0.5) {
        fog = clamp(camDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);
    fragColor = vec4(col, alpha);
}
