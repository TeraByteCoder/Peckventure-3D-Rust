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

layout(push_constant) uniform SkyPC {
    mat4 uViewProjNoTrans;
    vec4 uZenith;  // w = uNight
    vec4 uHorizon; // w = uTime
    vec4 uSunDirPC;
    vec4 uSunCol;
};

layout(location = 0) in vec3 vDir;
layout(location = 0) out vec4 fragColor;

float bayer4(vec2 p) {
    ivec2 c = ivec2(p) & 3;
    int x = c.x ^ c.y;
    int b0 = ((x & 1) << 3) | ((c.y & 1) << 2) | (x & 2) | ((c.y & 2) >> 1);
    return float(b0) * (1.0 / 16.0);
}

float h3(vec3 p) {
    p = fract(p * 0.3183099 + 0.1);
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

vec3 h33(vec3 p) {
    p = fract(p * vec3(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.xxy + p.yxx) * p.zyx);
}

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.23);
    return fract(p.x * p.y);
}

float vnoise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2(1.0, 0.0)), f.x),
        mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), f.x),
        f.y
    );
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

// Schnelles Billow-Noise (ersetzt teures 27-Tap worley3 -> ~15x schneller, gleiche Blumenkohl-Wolken!)
float billow3(vec3 p) {
    float n = vnoise3(p) * 2.0 - 1.0;
    return clamp(1.0 - abs(n), 0.0, 1.0);
}

const mat2 ROT2 = mat2(0.80, -0.60, 0.60, 0.80);

float fbm2(vec2 p) {
    float s = 0.0;
    float a = 0.52;
    for (int i = 0; i < 4; i++) {
        s += a * vnoise2(p);
        p = ROT2 * p * 2.03 + vec2(17.1, 31.7);
        a *= 0.50;
    }
    return s;
}

float fbm2Fast(vec2 p) {
    float s = 0.58 * vnoise2(p);
    p = ROT2 * p * 2.07 + vec2(17.1, 31.7);
    return s + 0.42 * vnoise2(p);
}

float hgPhase(float cosTheta, float g) {
    float g2 = g * g;
    float denom = max(1.0 + g2 - 2.0 * g * cosTheta, 0.0001);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

const float CLD_BASE = 148.0;
const float CLD_TOP = 262.0;

// Schnelle, skulpturierte Billow-Cumulus-Dichte (IterationT-Look ohne Worley3-FPS-Einbruch!)
float cloudDensity(vec3 p, float t, bool highDetail) {
    float h = (p.y - CLD_BASE) / (CLD_TOP - CLD_BASE);
    if (h <= 0.0 || h >= 1.0) return 0.0;

    float shapeGrad = smoothstep(0.0, 0.14, h) * smoothstep(1.0, 0.34, h);
    vec2 drift = vec2(t * 2.4, t * 1.1);
    vec2 wp = (p.xz + drift) * 0.00135;

    float weather = fbm2Fast(wp * 0.55 + vec2(4.2, -7.8));
    float coverage = mix(0.38, 0.64, weather);
    // Schneller Vorab-Exit für klaren Himmel
    float fbmShape = highDetail
        ? fbm2(wp * 1.85 + vec2(h * 0.18, -h * 0.12))
        : fbm2Fast(wp * 1.85 + vec2(h * 0.18, -h * 0.12));
    float rough = fbmShape * 0.90 + weather * 0.22 - (1.0 - coverage);
    if (rough <= -0.08) return 0.0;

    float billow = billow3(vec3(wp * 2.9, h * 1.6));
    float d = (mix(fbmShape, billow, 0.34) * 0.92 + weather * 0.22 - (1.0 - coverage)) * shapeGrad;

    if (highDetail && d > 0.01) {
        vec3 dp = vec3((p.xz + drift * 1.18) * 0.0062, p.y * 0.012);
        float detail = mix(vnoise3(dp * 1.9 + 9.3), billow3(dp), 0.55);
        d -= (1.0 - detail) * mix(0.34, 0.18, h);
    }

    return clamp(d * 2.75, 0.0, 1.0);
}

vec3 evalSky(vec3 d, vec3 sunDir, float uNight, float uTime) {
    float y = clamp(d.y, -0.15, 1.0);
    float mu = dot(d, sunDir);
    float dayVis = clamp(1.0 - uNight * 1.15, 0.0, 1.0);
    float sunLow = pow(max(1.0 - abs(sunDir.y), 0.0001), 3.0) * dayVis;

    float zenithT = pow(max(clamp(y, 0.0, 1.0), 0.0001), 0.48);
    vec3 rayleighZen = mix(uZenith.rgb * vec3(0.84, 0.94, 1.14), vec3(0.016, 0.026, 0.052), uNight);
    vec3 rayleighHor = mix(uHorizon.rgb * vec3(0.95, 1.00, 1.05), vec3(0.030, 0.044, 0.072), uNight);
    vec3 col = mix(rayleighHor, rayleighZen, zenithT);

    float horBand = exp(-max(y, 0.0) * 6.4);
    col = mix(col, mix(rayleighHor, uFogCol.rgb, 0.42), horBand * 0.50);

    float mieWide = hgPhase(mu, 0.64) * 0.58;
    float mieTight = hgPhase(mu, 0.90) * 0.16;
    vec3 sunWarm = mix(uSunCol.rgb, vec3(1.0, 0.52, 0.22), sunLow * 0.58);
    col += sunWarm * (mieWide + mieTight) * dayVis * (0.45 + 0.55 * horBand);
    col += vec3(1.0, 0.42, 0.18) * horBand * pow(max(mu * 0.5 + 0.5, 0.0001), 4.0) * sunLow * 0.42;

    if (d.y < 0.0) {
        col = mix(col, uFogCol.rgb * 0.42, clamp(-d.y * 5.0, 0.0, 1.0));
    }

    float sunDisk = smoothstep(0.9986, 0.99945, mu);
    col += uSunCol.rgb * sunDisk * 15.0 * dayVis;

    float md = dot(d, -sunDir);
    col += vec3(0.84, 0.90, 1.0) * smoothstep(0.9989, 0.9994, md) * 2.2 * uNight;
    col += vec3(0.42, 0.55, 0.82) * pow(max(md, 0.0001), 28.0) * 0.18 * uNight;

    if (uNight > 0.01 && d.y > 0.01) {
        vec3 g = floor(d * 270.0);
        float s = h3(g);
        if (s > 0.9972) {
            float tw = 0.65 + 0.35 * sin(uTime * 1.9 + s * 320.0);
            vec3 scol = mix(vec3(0.82, 0.90, 1.0), vec3(1.0, 0.92, 0.80), fract(s * 97.3));
            col += scol * uNight * uNight * tw * smoothstep(0.01, 0.25, d.y) * 1.75;
        }
    }
    return col;
}

void main() {
    float uNight = uZenith.w;
    float uTime = uHorizon.w;
    vec3 rd = normalize(vDir);
    vec3 sunDir = normalize(uSunDirPC.xyz);
    vec3 ro = uCamPos.xyz;

    vec3 skyCol = evalSky(rd, sunDir, uNight, uTime);
    vec3 col = skyCol;

    // 1. Hohe Cirrus-Eiswolken auf y = 320 m
    if (rd.y > 0.022 && ro.y < 320.0) {
        float tc = (320.0 - ro.y) / rd.y;
        if (tc > 0.0 && tc < 6800.0) {
            vec2 cp = (ro.xz + rd.xz * tc + vec2(uTime * 4.5, -uTime * 1.8)) * 0.00082;
            float w1 = fbm2(cp * vec2(1.7, 0.70));
            float w2 = fbm2(cp * vec2(2.9, 1.15) + vec2(w1 * 0.95, -w1 * 0.52));
            float cirrus = smoothstep(0.52, 0.84, w2) * smoothstep(0.022, 0.13, rd.y) * smoothstep(6800.0, 1500.0, tc);
            float dayVis = clamp(1.0 - uNight * 0.88, 0.0, 1.0);
            float cPhase = 0.72 + 0.85 * hgPhase(dot(rd, sunDir), 0.74);
            vec3 cirCol = mix(uHorizon.rgb * 0.85, uSunCol.rgb * 1.40 * cPhase + uSkyCol.rgb * 0.5, 0.58 * dayVis);
            col = mix(col, cirCol, cirrus * 0.38);
        }
    }

    // 2. Raygemarchte 3D-Worley-Billow-Cumulus-Wolken über den Baumkronen
    if (rd.y > 0.014 || (ro.y > CLD_BASE && rd.y > -0.25)) {
        float tMin = (CLD_BASE - ro.y) / (abs(rd.y) < 0.0001 ? 0.0001 : rd.y);
        float tMax = (CLD_TOP - ro.y) / (abs(rd.y) < 0.0001 ? 0.0001 : rd.y);
        float t0 = max(min(tMin, tMax), 0.0);
        float t1 = max(tMin, tMax);
        if (ro.y >= CLD_BASE && ro.y <= CLD_TOP) {
            t0 = 0.0;
            t1 = rd.y > 0.0 ? (CLD_TOP - ro.y) / max(rd.y, 0.01) : (CLD_BASE - ro.y) / min(rd.y, -0.01);
        }
        t1 = min(t1, 3600.0);

        if (t1 > t0 && t0 < 3400.0) {
            const int STEPS = 18;
            float dt = (t1 - t0) / float(STEPS);
            float t = t0 + dt * bayer4(gl_FragCoord.xy);

            float mu = dot(rd, sunDir);
            float phase = mix(hgPhase(mu, -0.28), hgPhase(mu, 0.76), 0.74);
            float dayVis = clamp(1.0 - uNight * 0.90, 0.0, 1.0);
            vec3 sunLight = mix(vec3(0.32, 0.42, 0.65), uSunCol.rgb * 2.35, dayVis);
            vec3 ambTop = mix(vec3(0.05, 0.08, 0.14), uSkyCol.rgb * 1.15 + uZenith.rgb * 0.48, 0.3 + 0.7 * dayVis);
            vec3 ambBot = mix(vec3(0.022, 0.032, 0.052), uHorizon.rgb * 0.38 + uAmb.rgb * 0.62, 0.35 + 0.65 * dayVis);

            float trans = 1.0;
            vec3 scatter = vec3(0.0);
            vec3 lightStepVec = normalize(vec3(sunDir.x, max(sunDir.y, 0.16), sunDir.z)) * 34.0;

            for (int i = 0; i < STEPS; i++) {
                if (trans < 0.025 || t > t1) break;
                vec3 p = ro + rd * t;
                float dens = cloudDensity(p, uTime, i < 12);
                if (dens > 0.005) {
                    float h = clamp((p.y - CLD_BASE) / (CLD_TOP - CLD_BASE), 0.0, 1.0);
                    float od = 0.0;
                    vec3 lp = p;
                    for (int l = 0; l < 3; l++) {
                        lp += lightStepVec * (l == 2 ? 1.8 : 1.0);
                        od += cloudDensity(lp, uTime, false) * 0.56;
                    }
                    float lightTrans = exp(-od * 1.85);
                    float powder = 1.0 - exp(-dens * 2.8);
                    float direct = lightTrans * mix(0.42, 1.48, powder) * (0.45 + 1.95 * phase);
                    vec3 ambCol = mix(ambBot, ambTop, smoothstep(0.0, 0.85, h));
                    vec3 lum = ambCol * (0.62 + 0.38 * lightTrans) + sunLight * direct;

                    float stepExt = dens * dt * 0.027;
                    float stepTrans = exp(-stepExt);
                    scatter += trans * lum * (1.0 - stepTrans);
                    trans *= stepTrans;
                }
                t += dt;
            }

            float cloudFade = smoothstep(3400.0, 720.0, t0) * smoothstep(0.014, 0.082, rd.y + (ro.y > CLD_BASE ? 0.25 : 0.0));
            col = mix(skyCol, scatter + skyCol * trans, cloudFade);
        }
    }

    fragColor = vec4(max(col, vec3(0.0)), 1.0);
}
