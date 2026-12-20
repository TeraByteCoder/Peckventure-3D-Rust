#version 450

layout(set = 0, binding = 0) uniform sampler2DArray uTex;
layout(set = 0, binding = 1) uniform sampler2D uShadowMap;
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
layout(set = 0, binding = 3) uniform sampler2DArray uNormalTex;
layout(set = 0, binding = 4) uniform sampler2D uShadowMapFar;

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

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Screen-Space Cotangent Frame für Normal Mapping ohne zusätzliche Vertex-Attribute
vec3 perturbNormal(vec3 N, vec3 wp, vec2 uv, vec3 mapN) {
    vec3 dp1 = dFdx(wp);
    vec3 dp2 = dFdy(wp);
    vec2 duv1 = dFdx(uv);
    vec2 duv2 = dFdy(uv);
    vec3 dp2perp = cross(dp2, N);
    vec3 dp1perp = cross(N, dp1);
    vec3 T = dp2perp * duv1.x + dp1perp * duv2.x;
    vec3 B = dp2perp * duv1.y + dp1perp * duv2.y;
    float invmax = inversesqrt(max(max(dot(T, T), dot(B, B)), 1e-8));
    return normalize(T * (mapN.x * invmax) + B * (mapN.y * invmax) + N * mapN.z);
}

// Schnelle 2-Kaskaden Shadow-Map-Abfrage (6 Taps nah, 4 Taps fern -> butterweich & 2x schneller!)
float sampleShadowMapPCF(sampler2D smap, vec3 sc, float texelSz, float bias, float ang, bool farCascade) {
    mat2 rot = mat2(cos(ang), -sin(ang), sin(ang), cos(ang));
    const vec2 POISSON[6] = vec2[6](
        vec2(-0.613, 0.617), vec2(0.170, -0.040), vec2(-0.299, -0.791),
        vec2(0.645, 0.493), vec2(-0.651, -0.506), vec2(0.421, 0.145)
    );
    float rad = texelSz * (farCascade ? 1.85 : 2.15);
    float s = 0.0;
    if (farCascade) {
        for (int i = 0; i < 4; i++) {
            s += step(sc.z - bias, texture(smap, sc.xy + (rot * POISSON[i]) * rad).r);
        }
        return s * 0.25;
    }
    for (int i = 0; i < 6; i++) {
        s += step(sc.z - bias, texture(smap, sc.xy + (rot * POISSON[i]) * rad).r);
    }
    return s * (1.0 / 6.0);
}

vec3 evalAerialFog(vec3 viewDir, vec3 sunDir) {
    float mu = dot(viewDir, sunDir);
    float hor = exp(-max(viewDir.y, 0.0) * 5.0);
    vec3 base = mix(uFogCol.rgb, uSkyCol.rgb * 0.68 + uAmb.rgb * 0.32, 0.25 * (1.0 - hor));
    float mie = pow(max(mu, 0.0001), 5.0) * 0.45 + pow(max(mu, 0.0001), 24.0) * 0.35;
    return base + uSkyCol.rgb * vec3(1.12, 0.88, 0.60) * mie * (0.45 + 0.55 * hor);
}

void main() {
    float uTime = uParams0.x;
    float uFogFar = uParams0.y;
    float uUnder = uParams0.z;
    float uFlash = uParams0.w;
    float uShadowOn = uParams1.x;
    float uNearFade = uParams1.y;

    float leaf = step(3.5, vFlags);
    if (uNearFade > 0.0) {
        float camDist = length(vWPos - uCamPos.xyz);
        float keep = smoothstep(0.95, 2.8, camDist);
        if (keep <= 0.0 || (keep < 1.0 && bayer4(gl_FragCoord.xy) >= keep)) {
            discard;
        }
    }

    vec4 t = texture(uTex, vec3(vUv, vLayer));
    if (t.a < 0.5) {
        discard;
    }
    vec3 albedo = t.rgb;

    vec3 viewVec = vWPos - uCamPos.xyz;
    float camDist = length(viewVec);
    vec3 viewDir = camDist > 0.0001 ? viewVec / camDist : vec3(0.0, 0.0, 1.0);
    vec3 sunDir = normalize(uSunDir.xyz);

    // Auto-generierte Tangent-Space Normal- & Roughness-Map (nur im Nahbereich < 72 m)
    vec3 geoN = normalize(cross(dFdx(vWPos), dFdy(vWPos)));
    if (dot(geoN, -viewDir) < 0.0) geoN = -geoN;
    vec3 N = geoN;
    float rough = 0.68;
    if (camDist < 72.0) {
        vec4 nr = texture(uNormalTex, vec3(vUv, vLayer));
        vec3 mapN = nr.xyz * 2.0 - 1.0;
        float nFade = smoothstep(72.0, 16.0, camDist) * (leaf > 0.5 ? 0.52 : 0.86);
        mapN.xy *= nFade;
        N = perturbNormal(geoN, vWPos, vUv, normalize(mapN));
        rough = nr.w;
    }

    // Leichte Feuchtigkeit in Bachtälern & an unteren Stämmen
    float damp = 0.0;
    if (leaf < 0.5) {
        damp = smoothstep(38.0, 30.2, vWPos.y) * 0.58;
        albedo *= 1.0 - damp * 0.22;
        rough = mix(rough, rough * 0.36, damp);
    }

    // 2-Kaskaden CSM-Schatten (Nahbereich ±44 m + Fernbereich ±136 m mit weichem Übergang!)
    float sunVis = 1.0;
    if (uShadowOn > 0.01 && vSky > 0.22) {
        float ang = bayer4(gl_FragCoord.xy) * 6.2831853;
        float ndl = dot(geoN, sunDir);
        float facing = (leaf > 0.5 || mod(floor(vFlags), 2.0) > 0.5) ? 1.0 : smoothstep(-0.05, 0.18, ndl);

        vec4 sh0 = uShadowM * vec4(vWPos + geoN * 0.05 + sunDir * 0.04, 1.0);
        vec3 sc0 = sh0.xyz / max(sh0.w, 0.0001);
        float in0 = smoothstep(0.0, 0.09, min(min(sc0.x, 1.0 - sc0.x), min(sc0.y, 1.0 - sc0.y)));
        float v0 = 1.0;
        if (sc0.x > 0.0 && sc0.x < 1.0 && sc0.y > 0.0 && sc0.y < 1.0 && sc0.z < 1.0) {
            v0 = min(sampleShadowMapPCF(uShadowMap, sc0, 1.0 / 2048.0, 0.00075, ang, false), facing);
        } else {
            in0 = 0.0;
        }

        vec4 sh1 = uShadowMFar * vec4(vWPos + geoN * 0.14 + sunDir * 0.10, 1.0);
        vec3 sc1 = sh1.xyz / max(sh1.w, 0.0001);
        float in1 = smoothstep(0.0, 0.09, min(min(sc1.x, 1.0 - sc1.x), min(sc1.y, 1.0 - sc1.y)));
        float v1 = 1.0;
        if (in0 < 0.99 && sc1.x > 0.0 && sc1.x < 1.0 && sc1.y > 0.0 && sc1.y < 1.0 && sc1.z < 1.0) {
            v1 = min(sampleShadowMapPCF(uShadowMapFar, sc1, 1.0 / 1024.0, 0.0022, ang, true), facing);
        } else {
            in1 = 0.0;
        }

        float farVis = mix(1.0, v1, in1);
        sunVis = mix(farVis, v0, in0);
    }

    // Ziehende Wolkenschatten synchron zur 3D-Wolkenschicht in `sky.frag`
    vec2 cldUv = (vWPos.xz + vec2(uTime * 2.4, uTime * 1.1)) * 0.00135 * 1.85;
    float cldShade = mix(1.0, 0.70, smoothstep(0.44, 0.82, vnoise(cldUv) * 0.65 + vnoise(cldUv * 2.1 + 4.3) * 0.35));

    // Normal-Map Streiflicht-Relief (nur auf direktem Sonnenlicht -> plastische Rinde & Steine!)
    float nRelief = leaf > 0.5 ? 1.0 : mix(0.76, 1.24, clamp(dot(N, sunDir) * 0.5 + 0.5, 0.0, 1.0));
    float sky = pow(max(vSky, 0.0001), 1.6) * (1.0 - uShadowOn * 0.58 * (1.0 - sunVis)) * mix(0.68, 1.0, cldShade) * mix(1.0, nRelief, 0.42 * sunVis);
    float blk = pow(max(vBlk, 0.0001), 2.1) * 1.15;
    vec3 light = uSkyCol.rgb * sky + uTorch.rgb * blk + uAmb.rgb * (0.35 + 0.65 * sky) + vec3(uFlash) * sky;
    light *= vAO * vShade;
    vec3 col = albedo * light;

    // Roughness-basiertes Sonnen-Glanzlicht (feuchter Boden, Steine, Erz, wachsige Nadeln)
    vec3 halfV = normalize(sunDir - viewDir);
    float shin = mix(64.0, 8.0, rough);
    float spec = pow(max(dot(N, halfV), 0.0001), shin) * (1.0 - rough * 0.82) * sunVis * sky;
    col += uSkyCol.rgb * spec * (0.28 + damp * 0.42) * cldShade;

    // Warm-grüne Transluzenz / Gegenlicht durch einzelne Nadeln & Zweige!
    if (leaf > 0.5) {
        float back = pow(max(dot(viewDir, sunDir), 0.0001), 3.0);
        float skyUp = 0.25 + 0.75 * max(viewDir.y, 0.0);
        vec3 sssCol = albedo * vec3(1.55, 1.75, 0.68) * uSkyCol.rgb;
        col += sssCol * (back * 1.18 + skyUp * 0.14) * sky * (0.35 + 0.65 * sunVis);
    }

    float glow = mod(floor(vFlags * 0.5), 2.0);
    if (glow > 0.5) {
        float lum = max(albedo.r, max(albedo.g, albedo.b));
        col += albedo * 2.4 * smoothstep(0.42, 0.95, lum);
    }

    // Richtungsabhängige Rayleigh/Mie-Luftperspektive für die 3-km-Fernsicht
    float fd = camDist / max(uFogFar, 1.0);
    float distFog = smoothstep(0.28, 1.0, fd);
    float fog = clamp(distFog * distFog * 0.72 + (1.0 - exp(-fd * 0.62)) * 0.14, 0.0, 0.94);
    vec3 fogCol = evalAerialFog(viewDir, sunDir);
    if (uUnder > 0.5) {
        fog = clamp(camDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);
    fragColor = vec4(max(col, vec3(0.0)), 1.0);
}
