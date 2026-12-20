#version 450

layout(set = 0, binding = 0) uniform sampler2D uDepth;
layout(set = 0, binding = 1) uniform sampler2D uShadowMap;
layout(set = 0, binding = 2) uniform sampler2D uShadowMapFar;
layout(set = 0, binding = 3) uniform sampler2D uVolPrev;
layout(set = 0, binding = 4) uniform sampler2D uPrevDepth;
layout(set = 0, binding = 5, std140) uniform FrameUbo {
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

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 fragVol; // rgb = inScatter, a = transmittance

float ign(vec2 p) {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

float h3(vec3 p) {
    p = fract(p * 0.3183099 + 0.1);
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

float vnoise3(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float n000 = h3(i + vec3(0.0, 0.0, 0.0));
    float n100 = h3(i + vec3(1.0, 0.0, 0.0));
    float n010 = h3(i + vec3(0.0, 1.0, 0.0));
    float n110 = h3(i + vec3(1.0, 1.0, 0.0));
    float n001 = h3(i + vec3(0.0, 0.0, 1.0));
    float n101 = h3(i + vec3(1.0, 0.0, 1.0));
    float n011 = h3(i + vec3(0.0, 1.0, 1.0));
    float n111 = h3(i + vec3(1.0, 1.0, 1.0));
    return mix(
        mix(mix(n000, n100, f.x), mix(n010, n110, f.x), f.y),
        mix(mix(n001, n101, f.x), mix(n011, n111, f.x), f.y),
        f.z
    );
}

float hgPhase(float cosTheta, float g) {
    float g2 = g * g;
    float denom = max(1.0 + g2 - 2.0 * g * cosTheta, 0.0001);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

vec3 worldFromDepth(vec2 uv, float depth) {
    vec4 ndc = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    vec4 wp = uInvViewProj * ndc;
    return wp.xyz / max(wp.w, 0.00001);
}

float volFogDensity(vec3 p, float t) {
    if (p.y > 70.0) return 0.0;

    vec3 mp1 = vec3(p.x * 0.018 + t * 0.052, p.y * 0.048, p.z * 0.018 - t * 0.034);
    float n1 = vnoise3(mp1);
    float ceilY = 56.0 + (n1 - 0.5) * 12.5;
    float hMask = smoothstep(ceilY + 7.0, ceilY - 15.0, p.y);
    if (hMask <= 0.001) return 0.0;
    float fbm = n1;
    if (n1 > 0.16) {
        vec3 mp2 = vec3(p.x * 0.046 - t * 0.078, p.y * 0.092 + t * 0.02, p.z * 0.046 + t * 0.048);
        fbm = n1 * 0.65 + vnoise3(mp2) * 0.35;
    }

    float valley = smoothstep(43.5, 30.2, p.y);
    float patches = smoothstep(0.26, 0.78, fbm);
    return (0.007 + patches * 0.048) * hMask * (1.0 + valley * 1.20);
}

// 2-Kaskaden Shadow-Map-Abfrage für echte volumetrische Lichtschächte über das ganze Tal!
float sampleVolShadow(vec3 p, float shadowOn, float sunUp) {
    if (shadowOn <= 0.01 || sunUp <= 0.01) {
        return mix(0.28, 0.85, smoothstep(32.0, 62.0, p.y));
    }
    vec4 sh0 = uShadowM * vec4(p, 1.0);
    vec3 sc0 = sh0.xyz / max(sh0.w, 0.0001);
    if (sc0.x > 0.02 && sc0.x < 0.98 && sc0.y > 0.02 && sc0.y < 0.98 && sc0.z > 0.0 && sc0.z < 1.0) {
        float s0 = step(sc0.z - 0.0012, texture(uShadowMap, sc0.xy).r);
        float edge = smoothstep(0.0, 0.08, min(min(sc0.x, 1.0 - sc0.x), min(sc0.y, 1.0 - sc0.y)));
        return mix(0.55, s0, edge);
    }
    vec4 sh1 = uShadowMFar * vec4(p, 1.0);
    vec3 sc1 = sh1.xyz / max(sh1.w, 0.0001);
    if (sc1.x > 0.02 && sc1.x < 0.98 && sc1.y > 0.02 && sc1.y < 0.98 && sc1.z > 0.0 && sc1.z < 1.0) {
        float s1 = step(sc1.z - 0.0022, texture(uShadowMapFar, sc1.xy).r);
        float edge = smoothstep(0.0, 0.08, min(min(sc1.x, 1.0 - sc1.x), min(sc1.y, 1.0 - sc1.y)));
        return mix(0.55, s1, edge);
    }
    return 0.55;
}

void main() {
    float uTime = uParams0.x;
    float uUnder = uParams0.z;
    float uShadowOn = uParams1.x;
    float uVolValid = uParams1.z;
    float uFrameIdx = uParams1.w;

    if (uUnder > 0.5) {
        fragVol = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }

    float rawDepth = texture(uDepth, vUv).r;
    bool isSky = rawDepth >= 0.99985;
    vec3 ro = uCamPos.xyz;
    vec3 wp = worldFromDepth(vUv, isSky ? 0.999 : rawDepth);
    vec3 rayVec = wp - ro;
    float sceneDist = isSky ? 280.0 : length(rayVec);
    vec3 rd = sceneDist > 0.0001 ? rayVec / max(sceneDist, 0.0001) : vec3(0.0, 0.0, 1.0);
    vec3 sunDir = normalize(uSunDir.xyz);

    float maxVolDist = min(sceneDist, 260.0);
    float trans = 1.0;
    vec3 inScatter = vec3(0.0);

    if (maxVolDist > 0.6 && (ro.y < 88.0 || rd.y < -0.02)) {
        const int STEPS = 16; // Mit ~7x TAA-Akkumulation -> ~112 glatte effektive Samples bei 2x FPS!
        // Temporaler IGN-Jitter (Goldener Schnitt je Frame) -> glättet sich per TAA komplett rauschfrei!
        float jitter = fract(ign(gl_FragCoord.xy) + uFrameIdx * 0.61803398875);
        float mu = dot(rd, sunDir);
        float phase = mix(hgPhase(mu, -0.18), hgPhase(mu, 0.74), 0.78);
        float sunUp = smoothstep(-0.04, 0.16, sunDir.y);

        vec3 ambMist = mix(uFogCol.rgb, vec3(0.42, 0.54, 0.62) * (0.18 + uSkyCol.g * 0.85), 0.45);
        vec3 sunMist = uSkyCol.rgb * vec3(1.22, 0.98, 0.72) * (0.30 + 2.25 * phase) * sunUp;

        float prevT = 0.0;
        for (int i = 0; i < STEPS; i++) {
            float f = (float(i) + jitter) / float(STEPS);
            float t = maxVolDist * f * f;
            float dt = max(t - prevT, 0.0);
            prevT = t;
            if (t < 0.8) continue;

            vec3 p = ro + rd * t;
            float dens = volFogDensity(p, uTime);
            if (dens <= 0.0002) continue;

            dens *= smoothstep(1.2, 6.2, t);
            float sunVis = sampleVolShadow(p, uShadowOn, sunUp);

            // Beer-Lambert-Integration
            float stepExt = dens * dt * 0.62;
            float stepTrans = exp(-stepExt);
            vec3 sampleLit = ambMist * 0.50 + sunMist * sunVis * 0.72;
            inScatter += trans * sampleLit * (1.0 - stepTrans);
            trans *= stepTrans;
            if (trans < 0.04) break;
        }

        if (isSky) {
            float skyProtect = smoothstep(0.24, 0.02, rd.y);
            trans = mix(1.0, trans, skyProtect);
            inScatter *= skyProtect;
        }
    }

    vec4 curr = vec4(max(inScatter, vec3(0.0)), clamp(trans, 0.0, 1.0));

    // Temporal Accumulation (Reprojection über prev_view_proj + Tiefen-Validierung)
    if (uVolValid > 0.5) {
        vec4 prevClip = uPrevViewProj * vec4(wp, 1.0);
        if (prevClip.w > 0.001) {
            vec2 prevNdc = prevClip.xy / prevClip.w;
            vec2 prevUv = vec2(prevNdc.x * 0.5 + 0.5, 0.5 - prevNdc.y * 0.5);
            if (prevUv.x > 0.002 && prevUv.x < 0.998 && prevUv.y > 0.002 && prevUv.y < 0.998) {
                float pDepth = texture(uPrevDepth, prevUv).r;
                float depthDiff = abs(pDepth - (prevClip.z / prevClip.w));
                if (isSky || depthDiff < 0.008) {
                    vec4 hist = texture(uVolPrev, prevUv);
                    // Sanfte Anpassung (~7 Frames Mittelung -> butterweicher 3D-Nebel!)
                    curr = mix(hist, curr, 0.16);
                }
            }
        }
    }

    fragVol = curr;
}
