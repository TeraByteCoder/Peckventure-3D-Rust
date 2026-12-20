#version 450

layout(location = 0) in vec3 aPos;

layout(push_constant) uniform SkyPC {
    mat4 uViewProjNoTrans;
    vec4 uZenith;  // w = uNight
    vec4 uHorizon; // w = uTime
    vec4 uSunDir;
    vec4 uSunCol;
};

layout(location = 0) out vec3 vDir;

void main() {
    vDir = aPos;
    vec4 p = uViewProjNoTrans * vec4(aPos, 1.0);
    gl_Position = p.xyww;
}
