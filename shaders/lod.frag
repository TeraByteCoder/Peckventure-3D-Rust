#version 450

layout(set = 0, binding = 0) uniform sampler2DArray uTex;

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

layout(location = 0) in vec3 vWPos;
layout(location = 1) in float vShade;
layout(location = 2) flat in uint vSide;
layout(location = 3) flat in uint vLayer;
layout(location = 4) flat in uint vFlags;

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
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    float uTime = uParams0.x;
    float uFogFar = uParams0.y;
    float uUnder = uParams0.z;
    float uFlash = uParams0.w;

    bool isWater = (vFlags & 1u) != 0u;
    bool isTree = (vFlags & 2u) != 0u;
    bool isCanopy = (vFlags & 4u) != 0u;

    vec3 cr = cross(dFdx(vWPos), dFdy(vWPos));
    float cl = length(cr);
    vec3 n = cl > 1e-6 ? cr / cl : vec3(0.0, 1.0, 0.0);
    vec3 an = abs(n);

    vec2 uv = vWPos.xz;
    float slope = 1.0;
    float face = 1.0;
    if (isTree) {
        // Triplanar-projizierte Blocktextur wie beim Voxel-Mesher (1 Kachel pro Block).
        if (an.y >= an.x && an.y >= an.z) {
            uv = vWPos.xz;
            slope = 1.0;
        } else if (an.x >= an.z) {
            uv = vec2(vWPos.z, vWPos.y);
            slope = 0.82;
        } else {
            uv = vec2(vWPos.x, vWPos.y);
            slope = 0.70;
        }
        face = slope;
    } else if (!isWater) {
        slope = clamp(an.y, 0.0, 1.0);
        face = 0.72 + 0.28 * slope;
    }

    vec4 t;
    if (!isTree && !isWater) {
        float topW = smoothstep(0.48, 0.98, slope);
        vec4 tt = texture(uTex, vec3(uv, float(vLayer)));
        vec4 st = texture(uTex, vec3(uv, float(vSide)));
        t = mix(st, tt, topW);
    } else {
        t = texture(uTex, vec3(uv, float(vLayer)));
    }
    if (!isWater && !isCanopy && !isTree && t.a < 0.5) {
        discard;
    }
    // Fern-Impostoren und Kronenhülle mit tiefem Fichten-Schatten statt Alpha-Löchern füllen
    vec3 albedo = (isCanopy || isTree)
        ? mix(vec3(0.018, 0.042, 0.028), t.rgb, clamp(t.a * 1.15, 0.0, 1.0))
        : t.rgb;

    if (isWater) {
        vec2 wuv = fract(vWPos.xz * 0.5 + vec2(uTime * 0.05, uTime * 0.03));
        vec4 t2 = texture(uTex, vec3(wuv, float(vLayer)));
        albedo = mix(albedo, t2.rgb, 0.5);
    } else {
        // Grobe Makro-Variation bricht die einfarbigen Fernflächen auf.
        float n1 = vnoise(vWPos.xz * 0.11);
        float n2 = vnoise(vWPos.xz * 0.37 + 13.7);
        float detail = (n1 - 0.5) * 0.18 + (n2 - 0.5) * 0.10;
        if (isCanopy) detail *= 1.6;
        albedo *= 1.0 + detail;
    }

    // Ziehende Wolkenschatten synchron zur 3D-Wolkenschicht auf den kilometerweiten Taiga-Hügeln
    vec2 cldUv = (vWPos.xz + vec2(uTime * 2.4, uTime * 1.1)) * 0.00135 * 1.85;
    float cldShade = mix(1.0, 0.68, smoothstep(0.44, 0.82, vnoise(cldUv) * 0.65 + vnoise(cldUv * 2.1 + 4.3) * 0.35));
    float sky = (isTree ? (0.70 + 0.30 * slope) : (!isWater ? (0.55 + 0.45 * slope) : 1.0)) * cldShade;
    vec3 light = uSkyCol.rgb * sky + uAmb.rgb * (0.35 + 0.65 * sky) + vec3(uFlash) * 0.7 * sky;
    light *= vShade * face;
    vec3 col = albedo * light;

    float camDist = length(vWPos - uCamPos.xyz);
    float alpha = 1.0;
    if (isWater) {
        vec3 viewDir = normalize(uCamPos.xyz - vWPos);
        float fres = clamp(1.0 - abs(viewDir.y), 0.0, 1.0);
        col = mix(col, uFogCol.rgb * 0.85, pow(max(fres, 0.0001), 3.0) * 0.55);
        float wave = max(0.0, sin(vWPos.x * 0.31 + uTime * 1.2 + sin(vWPos.z * 0.17))
            * cos(vWPos.z * 0.29 - uTime * 0.7));
        col += uSkyCol.rgb * pow(max(wave, 0.0001), 16.0) * 0.12 * (1.0 - smoothstep(8.0, 38.0, camDist));
        alpha = 0.72 + pow(max(fres, 0.0001), 2.0) * 0.24;
    }

    // Richtungsabhängige Rayleigh/Mie-Luftperspektive (verschmilzt nahtlos mit der Skybox!)
    vec3 viewVec = vWPos - uCamPos.xyz;
    vec3 viewDir = camDist > 0.0001 ? viewVec / camDist : vec3(0.0, 0.0, 1.0);
    vec3 sunDir = normalize(uSunDir.xyz);
    float fd = camDist / max(uFogFar, 1.0);
    float distFog = smoothstep(0.28, 1.0, fd);
    float fog = clamp(distFog * distFog * 0.72 + (1.0 - exp(-fd * 0.62)) * 0.14, 0.0, 0.94);
    float mu = dot(viewDir, sunDir);
    float hor = exp(-max(viewDir.y, 0.0) * 5.0);
    vec3 fogBase = mix(uFogCol.rgb, uSkyCol.rgb * 0.68 + uAmb.rgb * 0.32, 0.25 * (1.0 - hor));
    float mie = pow(max(mu, 0.0001), 5.0) * 0.45 + pow(max(mu, 0.0001), 24.0) * 0.35;
    vec3 fogCol = fogBase + uSkyCol.rgb * vec3(1.12, 0.88, 0.60) * mie * (0.45 + 0.55 * hor);
    if (uUnder > 0.5) {
        fog = clamp(camDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);
    fragColor = vec4(col, alpha);
}
