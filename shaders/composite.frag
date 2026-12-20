#version 450

layout(set = 0, binding = 0) uniform sampler2D uScene;
layout(set = 0, binding = 1) uniform sampler2D uBloom;
layout(set = 0, binding = 2) uniform sampler2D uDepth;
layout(set = 0, binding = 3) uniform sampler2D uVol;
layout(set = 0, binding = 4, std140) uniform FrameUbo {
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

layout(push_constant) uniform CompPC {
    vec4 uParams; // bloomStr, vig, warm, hurt
    vec4 uSunUV;  // sun_sx, sun_sy, rayStrength, time
    vec4 uSunCol; // r, g, b, underwater
};

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 fragColor;

float ign(vec2 p) {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

vec3 worldFromDepth(vec2 uv, float depth) {
    vec4 ndc = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    vec4 wp = uInvViewProj * ndc;
    return wp.xyz / max(wp.w, 0.00001);
}

// Derivative × IterationT AgX-inspiriertes Filmic Tone Mapping
vec3 filmicAgX(vec3 x) {
    x = max(x, vec3(0.0));
    vec3 a = x * (x + 0.0245786) - 0.000090537;
    vec3 b = x * (0.983729 * x + 0.4329510) + 0.238081;
    vec3 mapped = clamp(a / b, 0.0, 1.0);
    return clamp(mix(mapped, mapped * mapped * (3.0 - 2.0 * mapped), 0.26), 0.0, 1.0);
}

// Schnelles Screen-Space Horizon-Based AO (HBAO / Contact Shadows an Wurzeln, Farnen & Ästen)
float computeSSAO(vec2 uv, float centerDepth, vec3 centerWp, vec2 texel) {
    if (centerDepth >= 0.9998) return 1.0;
    float camDist = length(centerWp - uCamPos.xyz);
    if (camDist > 52.0) return 1.0;

    // Stabile Normale aus minimaler Nachbarsteigung
    vec3 wpL = worldFromDepth(uv - vec2(texel.x, 0.0), texture(uDepth, uv - vec2(texel.x, 0.0)).r);
    vec3 wpR = worldFromDepth(uv + vec2(texel.x, 0.0), texture(uDepth, uv + vec2(texel.x, 0.0)).r);
    vec3 wpD = worldFromDepth(uv - vec2(0.0, texel.y), texture(uDepth, uv - vec2(0.0, texel.y)).r);
    vec3 wpU = worldFromDepth(uv + vec2(0.0, texel.y), texture(uDepth, uv + vec2(0.0, texel.y)).r);
    vec3 dx = (length(wpR - centerWp) < length(wpL - centerWp)) ? (wpR - centerWp) : (centerWp - wpL);
    vec3 dy = (length(wpU - centerWp) < length(wpD - centerWp)) ? (wpU - centerWp) : (centerWp - wpD);
    vec3 n = normalize(cross(dx, dy));
    if (dot(n, uCamPos.xyz - centerWp) < 0.0) n = -n;

    float radiusPx = clamp(24.0 / max(camDist * 0.22, 1.0), 4.0, 18.0);
    float ang0 = ign(gl_FragCoord.xy) * 6.2831853;
    float occ = 0.0;
    const int TAPS = 6;
    for (int i = 0; i < TAPS; i++) {
        float fi = float(i);
        float a = ang0 + fi * 2.3999632; // Goldener Winkel
        float r = (fi + 0.5) / float(TAPS) * radiusPx;
        vec2 suv = clamp(uv + vec2(cos(a), sin(a)) * texel * r, vec2(0.001), vec2(0.999));
        float sd = texture(uDepth, suv).r;
        if (sd >= 0.9998) continue;
        vec3 swp = worldFromDepth(suv, sd);
        vec3 v = swp - centerWp;
        float dist = length(v);
        if (dist < 0.05 || dist > 2.6) continue;
        float dotNV = max(dot(n, v / dist) - 0.12, 0.0);
        float fall = smoothstep(2.6, 0.35, dist);
        occ += dotNV * fall;
    }
    occ = clamp(occ * (2.2 / float(TAPS)), 0.0, 0.62);
    float distFade = smoothstep(52.0, 16.0, camDist);
    return 1.0 - occ * distFade;
}

// Tiefenbewusstes bilaterales Upsampling des Half-Res TAA-Volumennebels (scharfe Nadelkanten!)
vec4 upsampleVol(vec2 uv, float centerDepth) {
    vec2 volSz = vec2(textureSize(uVol, 0));
    vec2 texel = 1.0 / max(volSz, vec2(1.0));
    vec2 base = (floor(uv * volSz - 0.5) + 0.5) * texel;
    vec4 acc = vec4(0.0);
    float wSum = 0.0;
    for (int y = 0; y <= 1; y++) {
        for (int x = 0; x <= 1; x++) {
            vec2 suv = clamp(base + vec2(float(x), float(y)) * texel, vec2(0.001), vec2(0.999));
            float sd = texture(uDepth, suv).r;
            float dw = exp(-abs(sd - centerDepth) * 95.0);
            vec4 sv = texture(uVol, suv);
            float w = max(dw, 0.01);
            acc += sv * w;
            wSum += w;
        }
    }
    return acc / max(wSum, 0.0001);
}

void main() {
    float uBloomStr = uParams.x;
    float uVig = uParams.y;
    float uWarm = uParams.z;
    float uHurt = uParams.w;
    float uUnder = uSunCol.w;

    vec3 sceneCol = texture(uScene, vUv).rgb;
    vec3 bloomCol = texture(uBloom, vUv).rgb;
    float rawDepth = texture(uDepth, vUv).r;
    vec2 fullTexel = 1.0 / max(vec2(textureSize(uDepth, 0)), vec2(1.0));
    vec3 wp = worldFromDepth(vUv, rawDepth >= 0.9998 ? 0.999 : rawDepth);

    // 1. Kontakt-Schatten (SSAO) vor dem volumetrischen Nebel anwenden!
    vec3 c = sceneCol;
    if (uUnder < 0.5) {
        float ao = computeSSAO(vUv, rawDepth, wp, fullTexel);
        c *= ao;
    }

    c += bloomCol * uBloomStr;

    // 2. Bilateral hochskalierter, rauschfreier TAA-3D-Nebel + Fackel-/Glühpilz-Lichthöfe!
    if (uUnder < 0.5) {
        vec4 vol = upsampleVol(vUv, rawDepth);
        float trans = clamp(vol.a, 0.0, 1.0);
        vec3 inScatter = vol.rgb;
        c = c * trans + inScatter;

        // Automatischer Lichthof um helle Fackeln / Glühpilze / Kristalle im dichten Nebel!
        float mistAmt = clamp(1.0 - trans, 0.0, 1.0);
        c += bloomCol * mistAmt * 0.42;

        // Dezente tiefen-maskierte Screen-Space God Rays durch feinste Nadelkronen
        float rayStr = uSunUV.z;
        if (rayStr > 0.005) {
            vec2 delta = uSunUV.xy - vUv;
            float distToSun = length(delta);
            vec2 stepUv = delta * (0.86 / 12.0);
            vec2 uv = vUv + stepUv * ign(gl_FragCoord.xy + 19.3);
            float weight = 1.0;
            float shafts = 0.0;
            for (int i = 0; i < 12; i++) {
                uv += stepUv;
                if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) break;
                shafts += smoothstep(0.9965, 0.9999, texture(uDepth, uv).r) * weight;
                weight *= 0.90;
            }
            shafts *= (1.0 / 12.0);
            float phase = 0.32 + 0.92 * exp(-distToSun * 2.3);
            c += uSunCol.rgb * shafts * rayStr * phase * 0.55;
        }
    }

    // 3. Sanfte Auto-Exposure (spärliches 4×4-Metering, hält dunklen Wald stimmungsvoll)
    float avgLum = 0.0;
    for (int y = 0; y < 4; y++) {
        for (int x = 0; x < 4; x++) {
            vec2 suv = (vec2(float(x), float(y)) + 0.5) * 0.25;
            vec3 sc = texture(uScene, suv).rgb;
            avgLum += dot(sc, vec3(0.2126, 0.7152, 0.0722));
        }
    }
    avgLum *= (1.0 / 16.0);
    float exposure = clamp(pow(max(0.24 / max(avgLum, 0.05), 0.001), 0.28), 0.80, 1.32);
    c *= exposure;

    // 4. Derivative × IterationT Color Grading
    vec2 dv = vUv - 0.5;
    float vig = clamp(1.0 - dot(dv, dv) * 1.92, 0.0, 1.0);
    c *= mix(1.0, vig, uVig * 0.90);

    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c = mix(vec3(l), c, 1.09);
    float shadowMask = clamp(1.0 - l * 1.75, 0.0, 1.0);
    c *= mix(vec3(1.0), vec3(0.86, 0.94, 1.05), shadowMask * 0.23);
    c *= 0.94;
    c *= vec3(1.0 + uWarm * 0.09, 1.0 + uWarm * 0.015, 1.0 - uWarm * 0.06);
    c = mix(c, c * vec3(1.4, 0.45, 0.4), uHurt * (1.0 - vig) * 1.4);

    c = filmicAgX(c);
    c = pow(max(c, vec3(0.0)), vec3(1.0 / 2.2));
    fragColor = vec4(c, 1.0);
}
