#version 450

layout(push_constant) uniform SkyPC {
    mat4 uViewProjNoTrans;
    vec4 uZenith;  // w = uNight
    vec4 uHorizon; // w = uTime
    vec4 uSunDir;
    vec4 uSunCol;
};

layout(location = 0) in vec3 vDir;
layout(location = 0) out vec4 fragColor;

float h3(vec3 p) {
    p = fract(p * 0.3183099 + 0.1);
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

void main() {
    float uNight = uZenith.w;
    float uTime = uHorizon.w;
    vec3 d = normalize(vDir);
    float y = max(d.y, -0.2);
    vec3 col = mix(uHorizon.rgb, uZenith.rgb, pow(max(clamp(y, 0.0, 1.0), 0.0001), 0.55));
    if (d.y < 0.0) {
        col = mix(uHorizon.rgb, uHorizon.rgb * 0.6, clamp(-d.y * 4.0, 0.0, 1.0));
    }
    float sd = dot(d, uSunDir.xyz);
    col += uSunCol.rgb * pow(max(sd, 0.0001), 8.0) * 0.35;
    col += uSunCol.rgb * smoothstep(0.9975, 0.999, sd) * 6.0;
    float md = dot(d, -uSunDir.xyz);
    col += vec3(0.85, 0.9, 1.0) * smoothstep(0.9988, 0.9993, md) * 1.6 * uNight;
    col += vec3(0.5, 0.6, 0.9) * pow(max(md, 0.0001), 30.0) * 0.12 * uNight;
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
