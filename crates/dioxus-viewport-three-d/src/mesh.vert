uniform mat4 transform;
uniform mat3 rotation;
uniform vec3 translation;
in vec3 position;
out vec3 rgb;
#ifndef EDGES
in vec3 normal;
in uint face;
uniform vec3 base;
uniform int mode;
uniform uint selectedFace;
#endif

vec3 srgb(vec3 linearColor) {
    return mix(12.92 * linearColor, 1.055 * pow(linearColor, vec3(1.0 / 2.4)) - 0.055,
               greaterThan(linearColor, vec3(0.0031308)));
}

void main() {
    gl_Position = transform * vec4(rotation * position + translation, 1.0);
    // The shared camera maps depth to [0, 1]; WebGL clips at [-1, 1].
    gl_Position.z = 2.0 * gl_Position.z - gl_Position.w;
#ifdef EDGES
    gl_Position.z -= 0.000004 * gl_Position.w;
    rgb = srgb(vec3(0.02, 0.04, 0.06));
#else
    float k = 0.46 + 0.54 * max(dot(normalize(vec3(-0.4, -0.5, 0.8)), rotation * normal), 0.0);
    bool highlight = mode == 2 || (mode == 1 && face == selectedFace);
    rgb = srgb(highlight ? vec3(1.0, 0.59, 0.14) : base * k);
#endif
}
