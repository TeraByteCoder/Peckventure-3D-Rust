//! Alle GLSL 330 Core Shader für Peckventure 3D.

pub const TERRAIN_VS: &str = r#"#version 330 core
layout(location = 0) in vec4 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec2 aS;
layout(location = 3) in vec4 aL;

uniform mat4 uViewProj;
uniform vec3 uChunkOrigin;
uniform float uTime;
uniform int uIsWater;

out vec2 vUv;
flat out float vLayer;
out float vSky;
out float vBlk;
out float vAO;
out float vShade;
flat out float vFlags;
out float vDist;
out vec3 vWPos;

uniform vec3 uCamPos;

void main() {
    vec3 p = aPos.xyz * (1.0 / 64.0) + uChunkOrigin;
    float p0y = p.y;
    float fl = aS.y;
    float fracUv = step(7.5, mod(fl, 16.0));
    float flLow = mod(fl, 8.0);
    float wind = mod(flLow, 2.0);
    float leaf = step(3.5, flLow);

    vec2 uv = mix(aUv, aUv * (1.0 / 255.0), fracUv);

    if (uIsWater != 0) {
        p.y += (sin(uTime * 1.6 + p.x * 0.9 + p.z * 0.6) * 0.04 + sin(uTime * 2.3 - p.z * 1.3) * 0.025) * step(0.5, fract(p0y));
    }
    if (wind > 0.5) {
        float s = sin(uTime * 2.1 + p.x * 0.8 + p.z * 0.55) + sin(uTime * 3.3 + p.z * 1.1) * 0.4;
        p.x += s * 0.07 * uv.y;
        p.z += s * 0.05 * uv.y;
    }
    if (leaf > 0.5) {
        p.x += sin(uTime * 1.3 + p.y * 0.7 + p.z * 0.4) * 0.035;
        p.z += cos(uTime * 1.1 + p.x * 0.6) * 0.03;
    }

    vUv = uv;
    vLayer = aL.x;
    vSky = aL.y * (1.0 / 255.0);
    vBlk = aL.z * (1.0 / 255.0);
    vAO = aL.w * (1.0 / 255.0);
    vShade = aS.x * (1.0 / 255.0);
    vFlags = flLow;
    vWPos = p;
    vDist = length(p - uCamPos);
    gl_Position = uViewProj * vec4(p, 1.0);
}
"#;

pub const TERRAIN_FS: &str = r#"#version 330 core
uniform sampler2DArray uTex;
uniform sampler2D uShadowMap;
uniform mat4 uShadowM;
uniform vec3 uCamPos;
uniform vec3 uSkyCol;
uniform vec3 uAmb;
uniform vec3 uTorch;
uniform vec3 uFogCol;
uniform vec3 uSunDirW;
uniform float uFogFar;
uniform float uTime;
uniform float uUnder;
uniform float uFlash;
uniform float uShadowOn;
uniform int uIsWater;

in vec2 vUv;
flat in float vLayer;
in float vSky;
in float vBlk;
in float vAO;
in float vShade;
flat in float vFlags;
in float vDist;
in vec3 vWPos;

out vec4 fragColor;

void main() {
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
        vec4 sh = uShadowM * vec4(vWPos + N * 0.06 + uSunDirW * 0.04, 1.0);
        vec3 sc = sh.xyz / sh.w;
        if (sc.x > 0.0 && sc.x < 1.0 && sc.y > 0.0 && sc.y < 1.0 && sc.z < 1.0) {
            float s = 0.0;
            for (int i = 0; i < 4; i++) {
                vec2 o = vec2(float(i % 2) - 0.5, float(i / 2) - 0.5) * (1.2 / 1024.0);
                s += step(sc.z - 0.0008, texture(uShadowMap, sc.xy + o).r);
            }
            s *= 0.25;
            float ndl = dot(N, uSunDirW);
            float facing = mod(floor(vFlags), 2.0) > 0.5 ? 1.0 : smoothstep(-0.05, 0.2, ndl);
            float edge = smoothstep(0.0, 0.08, min(min(sc.x, 1.0 - sc.x), min(sc.y, 1.0 - sc.y)));
            sunVis = mix(1.0, min(s, facing), edge);
        }
    }

    float sky = pow(vSky, 1.6) * (1.0 - uShadowOn * 0.5 * (1.0 - sunVis));
    float blk = pow(vBlk, 2.1) * 1.15;
    vec3 light = uSkyCol * sky + uTorch * blk + uAmb * (0.35 + 0.65 * sky) + vec3(uFlash) * sky;
    light *= vAO * vShade;
    vec3 col = albedo * light;

    float glow = mod(floor(vFlags * 0.5), 2.0);
    if (glow > 0.5) {
        float lum = max(albedo.r, max(albedo.g, albedo.b));
        col += albedo * 2.2 * smoothstep(0.42, 0.95, lum);
    }

    float alpha = 1.0;
    if (uIsWater != 0) {
        float fres = clamp(1.0 - abs(normalize(uCamPos - vWPos).y), 0.0, 1.0);
        col = mix(col, uFogCol * (0.35 + 0.5 * sky), pow(fres, 3.0) * 0.55 * sky);
        float spark = pow(max(0.0, sin(vWPos.x * 7.3 + uTime * 1.7 + sin(vWPos.z * 1.3)) * sin(vWPos.z * 6.1 - uTime * 1.3 + sin(vWPos.x * 1.7))), 60.0);
        col += uSkyCol * spark * 0.28 * sky * (1.0 - smoothstep(10.0, 40.0, vDist));
        alpha = 0.72 + pow(fres, 2.0) * 0.24;
    }

    float fd = vDist / max(uFogFar, 1.0);
    float fog = clamp((fd - 0.5) / 0.5, 0.0, 1.0);
    fog = clamp(fog * fog * (3.0 - 2.0 * fog) + fd * 0.05, 0.0, 1.0);
    vec3 fogCol = uFogCol;
    if (uUnder > 0.5) {
        fog = clamp(vDist / 18.0, 0.0, 1.0);
        fogCol = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
    }
    col = mix(col, fogCol, fog);
    fragColor = vec4(col, alpha);
}
"#;

pub const DEPTH_VS: &str = r#"#version 330 core
layout(location = 0) in vec4 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec2 aS;
layout(location = 3) in vec4 aL;
uniform mat4 uLightVP;
uniform vec3 uChunkOrigin;
out vec2 vUv;
flat out float vLayer;
void main() {
    float fracUv = step(7.5, mod(aS.y, 16.0));
    vUv = mix(aUv, aUv * (1.0 / 255.0), fracUv);
    vLayer = aL.x;
    vec3 p = aPos.xyz * (1.0 / 64.0) + uChunkOrigin;
    gl_Position = uLightVP * vec4(p, 1.0);
}
"#;

pub const DEPTH_FS: &str = r#"#version 330 core
uniform sampler2DArray uTex;
in vec2 vUv;
flat in float vLayer;
void main() {
    if (texture(uTex, vec3(vUv, vLayer)).a < 0.5) discard;
}
"#;

pub const SKY_VS: &str = r#"#version 330 core
layout(location = 0) in vec3 aPos;
uniform mat4 uViewProjNoTrans;
out vec3 vDir;
void main() {
    vDir = aPos;
    vec4 p = uViewProjNoTrans * vec4(aPos, 1.0);
    gl_Position = p.xyww;
}
"#;

pub const SKY_FS: &str = r#"#version 330 core
uniform vec3 uZenith;
uniform vec3 uHorizon;
uniform vec3 uSunDir;
uniform vec3 uSunCol;
uniform float uNight;
uniform float uTime;
in vec3 vDir;
out vec4 fragColor;

float h3(vec3 p) {
    p = fract(p * 0.3183099 + 0.1);
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

void main() {
    vec3 d = normalize(vDir);
    float y = max(d.y, -0.2);
    vec3 col = mix(uHorizon, uZenith, pow(clamp(y, 0.0, 1.0), 0.55));
    if (d.y < 0.0) {
        col = mix(uHorizon, uHorizon * 0.6, clamp(-d.y * 4.0, 0.0, 1.0));
    }
    float sd = dot(d, uSunDir);
    col += uSunCol * pow(max(sd, 0.0), 8.0) * 0.35;
    col += uSunCol * smoothstep(0.9975, 0.999, sd) * 6.0;
    float md = dot(d, -uSunDir);
    col += vec3(0.85, 0.9, 1.0) * smoothstep(0.9988, 0.9993, md) * 1.6 * uNight;
    col += vec3(0.5, 0.6, 0.9) * pow(max(md, 0.0), 30.0) * 0.12 * uNight;
    if (uNight > 0.01 && d.y > 0.0) {
        vec3 g = floor(d * 220.0);
        float s = h3(g);
        if (s > 0.9975) {
            col += vec3(1.0, 0.96, 0.9) * uNight * uNight * uNight
                * (0.6 + 0.4 * sin(uTime * 2.0 + s * 300.0))
                * clamp(d.y * 3.0, 0.0, 1.0) * 1.4;
        }
    }
    fragColor = vec4(col, 1.0);
}
"#;

/// Instanced-Box-Shader für Figuren, Wolken, Partikel, Regen & Auswahlrahmen.
pub const BOX_VS: &str = r#"#version 330 core
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
// Per-instance (divisor = 1)
layout(location = 2) in vec4 iM0;
layout(location = 3) in vec4 iM1;
layout(location = 4) in vec4 iM2;
layout(location = 5) in vec4 iM3;
layout(location = 6) in vec4 iCol; // rgb linear, a
layout(location = 7) in vec4 iEm;  // rgb emissive, a = unlit (1.0 -> ignoriert Licht)

uniform mat4 uViewProj;
uniform vec3 uCamPos;

out vec3 vNorm;
out vec3 vCol;
out float vAlpha;
out vec3 vEm;
out float vUnlit;
out float vDist;

void main() {
    mat4 M = mat4(iM0, iM1, iM2, iM3);
    vec4 wp = M * vec4(aPos, 1.0);
    vNorm = normalize(mat3(M) * aNorm);
    vCol = iCol.rgb;
    vAlpha = iCol.a;
    vEm = iEm.rgb;
    vUnlit = iEm.a;
    vDist = length(wp.xyz - uCamPos);
    gl_Position = uViewProj * wp;
}
"#;

pub const BOX_FS: &str = r#"#version 330 core
uniform vec3 uSunDir;
uniform vec3 uSkyCol;
uniform vec3 uAmb;
uniform vec3 uFogCol;
uniform float uFogFar;
uniform float uUnder;

in vec3 vNorm;
in vec3 vCol;
in float vAlpha;
in vec3 vEm;
in float vUnlit;
in float vDist;

out vec4 fragColor;

void main() {
    vec3 col;
    if (vUnlit > 0.5) {
        col = vCol + vEm;
    } else {
        float ndl = max(dot(normalize(vNorm), uSunDir), 0.0);
        float hemi = normalize(vNorm).y * 0.25 + 0.75;
        vec3 lit = (uAmb * 1.4 + uSkyCol * (0.45 + ndl * 0.55)) * hemi;
        col = vCol * lit + vEm;
    }
    if (vUnlit < 0.8) {
        float fd = vDist / max(uFogFar, 1.0);
        float fog = clamp((fd - 0.5) / 0.5, 0.0, 1.0);
        fog = clamp(fog * fog * (3.0 - 2.0 * fog), 0.0, 1.0);
        vec3 fc = uFogCol;
        if (uUnder > 0.5) {
            fog = clamp(vDist / 18.0, 0.0, 1.0);
            fc = vec3(0.05, 0.16, 0.3) * (0.3 + uSkyCol.g);
        }
        col = mix(col, fc, fog);
    }
    fragColor = vec4(col, vAlpha);
}
"#;

/// Billboard-Sprite-Shader für Item-Drops in der 3D-Welt.
pub const SPRITE_VS: &str = r#"#version 330 core
layout(location = 0) in vec2 aCorner; // -0.5..0.5
layout(location = 1) in vec4 iPosScale; // xyz = world pos, w = size
layout(location = 2) in vec4 iUv; // u0, v0, u1, v1
layout(location = 3) in vec4 iCol;

uniform mat4 uViewProj;
uniform vec3 uCamRight;
uniform vec3 uCamUp;

out vec2 vUv;
out vec4 vCol;

void main() {
    vec3 wp = iPosScale.xyz + (uCamRight * aCorner.x + uCamUp * aCorner.y) * iPosScale.w;
    vUv = mix(iUv.xy, iUv.zw, vec2(aCorner.x + 0.5, 0.5 - aCorner.y));
    vCol = iCol;
    gl_Position = uViewProj * vec4(wp, 1.0);
}
"#;

pub const SPRITE_FS: &str = r#"#version 330 core
uniform sampler2D uTex;
in vec2 vUv;
in vec4 vCol;
out vec4 fragColor;
void main() {
    vec4 t = texture(uTex, vUv);
    if (t.a < 0.35) discard;
    fragColor = vec4(t.rgb * vCol.rgb, t.a * vCol.a);
}
"#;

/// Vollbild-Dreieck für Post-Processing.
pub const FS_QUAD_VS: &str = r#"#version 330 core
out vec2 vUv;
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    vUv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

pub const BLOOM_BRIGHT_FS: &str = r#"#version 330 core
uniform sampler2D uSrc;
uniform float uThresh;
in vec2 vUv;
out vec4 fragColor;
void main() {
    vec3 c = texture(uSrc, vUv).rgb;
    float lum = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float w = smoothstep(uThresh, uThresh + 0.35, lum);
    fragColor = vec4(c * w, 1.0);
}
"#;

pub const BLOOM_BLUR_FS: &str = r#"#version 330 core
uniform sampler2D uSrc;
uniform vec2 uDir;
in vec2 vUv;
out vec4 fragColor;
void main() {
    vec3 c = texture(uSrc, vUv).rgb * 0.227027;
    c += texture(uSrc, vUv + uDir * 1.384615).rgb * 0.316216;
    c += texture(uSrc, vUv - uDir * 1.384615).rgb * 0.316216;
    c += texture(uSrc, vUv + uDir * 3.230769).rgb * 0.070270;
    c += texture(uSrc, vUv - uDir * 3.230769).rgb * 0.070270;
    fragColor = vec4(c, 1.0);
}
"#;

/// Finale Komposition: Bloom + Vignette + Farbsättigung + Abendwärme + Trefferblitz + ACES Filmic + sRGB!
pub const COMPOSITE_FS: &str = r#"#version 330 core
uniform sampler2D uScene;
uniform sampler2D uBloom;
uniform float uBloomStr;
uniform float uVig;
uniform float uWarm;
uniform float uHurt;
in vec2 vUv;
out vec4 fragColor;

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec3 c = texture(uScene, vUv).rgb + texture(uBloom, vUv).rgb * uBloomStr;
    vec2 d = vUv - 0.5;
    float v = clamp(1.0 - dot(d, d) * 2.2, 0.0, 1.0);
    c *= mix(1.0, v, uVig);
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(l), c, 1.08);
    c *= vec3(1.0 + uWarm * 0.06, 1.0, 1.0 - uWarm * 0.06);
    c = mix(c, c * vec3(1.4, 0.45, 0.4), uHurt * (1.0 - v) * 1.4);
    c = aces(c);
    c = pow(max(c, vec3(0.0)), vec3(1.0 / 2.2));
    fragColor = vec4(c, 1.0);
}
"#;
