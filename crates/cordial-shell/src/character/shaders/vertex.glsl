layout(location = 0) in vec3 at;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
// For clothes: two parts of the body and the second one's share. Nothing else has it,
// and it is 0 there.
layout(location = 3) in vec3 hangs;
uniform mat4 model[ROLES], view, sun;
centroid out vec3 n, p;
centroid out vec2 t;
centroid out vec4 s;
void main() {
    mat4 m = model[int(hangs.x)];
    if (hangs.z > 0.) m = m * (1. - hangs.z) + model[int(hangs.y)] * hangs.z;
    vec4 w = m * vec4(at, 1.);
    p = w.xyz;
    n = mat3(m) * normal;
    t = uv;
    s = sun * w;
    gl_Position = view * w;
}
