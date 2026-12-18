#version 440
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float phase;
    float aspect;
    vec4 ink;
};

void main() {
    vec2 uv = qt_TexCoord0;
    vec2 p = (uv - vec2(.76, .42)) * vec2(aspect, 1.);
    // Two ridges and a saddle. Keep the lower left clear for the lock clock.
    p += .09 * sin(p.yx * vec2(7., 4.) + phase);
    float z = 2.2 * exp(-4. * dot(p, p));
    p += vec2(.87, .35);
    z += 1.6 * exp(-5. * dot(p, p));
    z += .13 * sin(10. * p.x + 5. * p.y - phase);
    float level = z * 10.;
    float width = max(fwidth(level), .0001);
    float line = 1. - smoothstep(.16, 1.15, abs(fract(level + .5) - .5) / width);
    float major = 1. - step(.5, mod(floor(level + .5), 5.));
    float fade = smoothstep(.04, .85, uv.x + .6 * (1. - uv.y));
    fragColor = ink * (line * (.12 + .10 * major) * fade * qt_Opacity);
}
