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
layout(set = 0, binding = 3) uniform sampler2D uBgCol;
layout(set = 0, binding = 4) uniform sampler2D uBgDepth;
layout(set = 0, binding = 5) uniform sampler2D uShadowMapFar;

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

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.23);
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

float waveHeight(vec2 p, float t) {
    float h = 0.0;
    h += vnoise(p * 0.55 + vec2(t * 0.34, t * 0.19)) * 0.48;
    h += vnoise(p * 1.15 - vec2(t * 0.28, -t * 0.24) + 13.7) * 0.28;
    h += vnoise(p * 2.35 + vec2(t * 0.45, -t * 0.38) + 31.2) * 0.15;
    h += vnoise(p * 4.70 - vec2(t * 0.62, t * 0.51) + 7.1) * 0.09;
    return h;
}

vec3 worldFromDepth(vec2 uv, float depth) {
    vec4 ndc = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    vec4 wp = uInvViewProj * ndc;
    return wp.xyz / max(wp.w, 0.00001);
}

float sampleShadowCSM(vec3 wp, float sunOn) {
    if (sunOn <= 0.01) return 1.0;
    vec4 sh0 = uShadowM * vec4(wp, 1.0);
    vec3 sc0 = sh0.xyz / max(sh0.w, 0.0001);
    if (sc0.x > 0.04 && sc0.x < 0.96 && sc0.y > 0.04 && sc0.y < 0.96 && sc0.z > 0.0 && sc0.z < 1.0) {
        return step(sc0.z - 0.001, texture(uShadowMap, sc0.xy).r);
    }
    vec4 sh1 = uShadowMFar * vec4(wp, 1.0);
    vec3 sc1 = sh1.xyz / max(sh1.w, 0.0001);
    if (sc1.x > 0.02 && sc1.x < 0.98 && sc1.y > 0.02 && sc1.y < 0.98 && sc1.z > 0.0 && sc1.z < 1.0) {
        return step(sc1.z - 0.002, texture(uShadowMapFar, sc1.xy).r);
    }
    return 1.0;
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
    float uShadowOn = uParams1.x;

    vec3 viewVec = vWPos - uCamPos.xyz;
    float camDist = length(viewVec);
    vec3 viewDir = camDist > 0.0001 ? viewVec / camDist : vec3(0.0, 0.0, 1.0);
    vec3 sunDir = normalize(uSunDir.xyz);

    // Bildschirm-UV aus gl_FragCoord und UBO-Größe über inv_view_proj / clip
    vec2 screenSize = vec2(textureSize(uBgCol, 0));
    vec2 screenUv = clamp(gl_FragCoord.xy / max(screenSize, vec2(1.0)), vec2(0.0), vec2(1.0));

    // Mehrschichtige prozedurale fBm-Wassernormale
    float eps = 0.14;
    float hC = waveHeight(vWPos.xz, uTime);
    float hX = waveHeight(vWPos.xz + vec2(eps, 0.0), uTime);
    float hZ = waveHeight(vWPos.xz + vec2(0.0, eps), uTime);
    float waveAmp = mix(0.26, 0.07, smoothstep(14.0, 85.0, camDist));
    vec3 N = normalize(vec3((hC - hX) * waveAmp / eps, 1.0, (hC - hZ) * waveAmp / eps));

    // Echte Wassertiefe aus dem Opaque-Depth-Buffer (vor dem Wasser-Pass kopiert!)
    float bgD = texture(uBgDepth, screenUv).r;
    vec3 bgWp = worldFromDepth(screenUv, bgD);
    float waterDist = max(length(bgWp - vWPos), 0.0);
    float vertDepth = max(vWPos.y - bgWp.y, 0.0);
    float optDepth = mix(waterDist, vertDepth * 1.4, 0.35);

    // Leichte Bildschirm-Brechung (Refraction) mit Schutz gegen Über-Wasser-Artefakte
    float refrAmt = clamp(optDepth * 0.0045, 0.0, 0.016) * smoothstep(90.0, 6.0, camDist);
    vec2 refrUv = clamp(screenUv + N.xz * refrAmt, vec2(0.001), vec2(0.999));
    float refrD = texture(uBgDepth, refrUv).r;
    vec3 refrWp = worldFromDepth(refrUv, refrD);
    if (refrWp.y > vWPos.y + 0.08) {
        refrUv = screenUv;
        refrWp = bgWp;
    }
    vec3 underCol = texture(uBgCol, refrUv).rgb;

    // Beer-Lambert Tiefenabsorption für düstere, klare Gebirgsbäche & tiefe Moorseen!
    float sky = pow(max(vSky, 0.0001), 1.4);
    vec3 absorb = exp(-vec3(0.55, 0.28, 0.24) * optDepth * 0.92);
    vec3 deepTint = vec3(0.015, 0.048, 0.056) * (0.28 + uSkyCol.g * 0.95 + uAmb.g * 0.55) * sky;
    vec3 refracted = mix(deepTint, underCol * absorb, clamp(exp(-optDepth * 0.28), 0.0, 1.0));

    // Schlick-Fresnel & prozedurale Himmel-/Wolken-/Tannen-Spiegelung
    float ndv = clamp(dot(N, -viewDir), 0.0, 1.0);
    float fres = clamp(0.04 + 0.96 * pow(max(1.0 - ndv, 0.0001), 4.2), 0.04, 0.94);

    vec3 reflDir = reflect(viewDir, N);
    vec3 reflSky = evalAerialFog(normalize(vec3(reflDir.x, max(reflDir.y, 0.02), reflDir.z)), sunDir);
    // Helle Wolken-Reflexe über den Bäumen
    vec2 cldUv = (vWPos.xz + reflDir.xz * 190.0 + vec2(uTime * 2.4, uTime * 1.1)) * 0.0018;
    float cld = smoothstep(0.45, 0.80, vnoise(cldUv) * 0.65 + vnoise(cldUv * 2.2 + 4.3) * 0.35);
    reflSky = mix(reflSky, uSkyCol.rgb * 0.95 + uAmb.rgb * 0.45, cld * 0.55 * sky);
    // Dunkles Waldsilhouetten-Echo im tiefen See
    float bankDark = smoothstep(0.28, 0.04, reflDir.y);
    reflSky *= mix(1.0, 0.38, bankDark * 0.72);

    float sunVis = sampleShadowCSM(vWPos + vec3(0.0, 0.08, 0.0), uShadowOn);
    // Ziehende Wolkenschatten auch auf dem Wasser
    vec2 cshUv = (vWPos.xz + vec2(uTime * 2.4, uTime * 1.1)) * 0.00145 * 1.85;
    float cldShade = mix(1.0, 0.68, smoothstep(0.46, 0.82, vnoise(cshUv) * 0.65 + vnoise(cshUv * 2.1 + 4.3) * 0.35));

    // Knackiges Sonnen-Glitzern (GGX-artig)
    vec3 halfV = normalize(sunDir - viewDir);
    float ndh = max(dot(N, halfV), 0.0001);
    float sunSpec = pow(ndh, 190.0) * 3.8 + pow(ndh, 32.0) * 0.22;
    vec3 specCol = uSkyCol.rgb * vec3(1.25, 1.05, 0.82) * sunSpec * sunVis * cldShade * sky;

    vec3 col = mix(refracted, reflSky * (0.65 + 0.35 * cldShade), fres) + specCol;

    // Dezenter weiß-grauer Uferschaum an Steinen & flachen Bachufern
    float foamMask = smoothstep(0.42, 0.04, waterDist) * smoothstep(0.0, 0.05, waterDist);
    float foamNoise = vnoise(vWPos.xz * 3.8 + vec2(uTime * 0.45, -uTime * 0.35));
    float foam = foamMask * smoothstep(0.32, 0.78, foamNoise) * 0.55;
    col = mix(col, (uSkyCol.rgb * 0.72 + uAmb.rgb * 0.55) * sky, foam);

    // Leichte Fackel-/Glühpilz-Aufhellung nahe am Ufer
    col += uTorch.rgb * pow(max(vBlk, 0.0001), 2.0) * 0.45;

    // Richtungsabhängige Luftperspektive
    float fd = camDist / max(uFogFar, 1.0);
    float distFog = smoothstep(0.28, 1.0, fd);
    float fog = clamp(distFog * distFog * 0.72 + (1.0 - exp(-fd * 0.62)) * 0.14, 0.0, 0.94);
    vec3 fogCol = evalAerialFog(viewDir, sunDir);
    if (uUnder > 0.5) {
        fog = clamp(camDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);

    // Deckend zeichnen (Brechung ist bereits exakt aus uBgCol berechnet!)
    fragColor = vec4(max(col, vec3(0.0)), 1.0);
}
