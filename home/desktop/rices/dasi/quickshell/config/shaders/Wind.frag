#version 440
// qsb --qt6 -o Wind.frag.qsb Wind.frag
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float elapsed;
    float clock;
    float reach;
    float stir;
    float gale;
    vec2 pointer;
    vec2 size;
    vec4 ink;
    vec4 paper;
};

float bell(float d) { return exp(-d * d); }

// A single stream of dust. Shear bends the stream back on itself, while
// slower crosswinds change its thickness independently of forward travel.
float wind(vec2 p) {
    float t = elapsed * 0.12;
    float curl = 0.52 + 0.25 * sin(clock * 0.083) + 0.20 * cos(clock * 0.147);
    vec2 q = vec2(p.x * 4.2 - t * 0.58, (p.y - 0.71) * 6.0);
    q.y += 0.58 * sin(q.x * 1.25 + 0.6 * sin(t * 0.57)) + 0.29 * cos(2.1 * q.x + t);
    for (int i = 0; i < 4; ++i) {
        float f = float(i) + 1.0;
        q += (0.33 + 0.57 * curl) / f * sin(q.yx * f + vec2(1.37, 0.71) * t / f + f * 2.3);
    }

    float width = 0.92 + 0.30 * sin(q.x * 1.37 - t * 0.49) + 0.17 * cos(clock * 0.119);
    float v = q.y / width;
    float fold = v + 0.52 * sin(q.x * 1.73 - t * 0.43 + v * 0.69);
    float strands = 0.5 + 0.5 * cos(7.5 * fold + 1.3 * sin(2.6 * q.x + t));
    float cloud = bell(v * 0.83) * (0.32 + 0.17 * sin(2.8 * q.x + 0.73 * t) + 0.18 * strands);
    float silk = bell(fold * (2.7 + 1.5 * curl)) * (0.36 + 0.16 * cos(q.x - t));
    return cloud + silk + 0.09 * bell(q.y * 0.48);
}

void main() {
    vec2 cell = floor(qt_TexCoord0 * size);
    vec2 delta = cell - pointer;
    float d = length(delta);
    float ripple = 4.0 * stir * sin(d * 0.5 - clock * 8.0) * exp(-d / 46.0);
    vec2 pos = cell - delta / max(d, 1.0) * reach * (18.0 * exp(-d*d / 1100.0) + ripple);
    vec2 p = vec2((pos.x - 0.5 * size.x) / size.y, pos.y / size.y);
    float tone = wind(p);
    tone *= smoothstep(0.28, 0.55, p.y) * (1.0 - 0.85 * reach * exp(-d*d / 260.0));
    tone = pow(max(tone, 0.0), 1.32) * (0.90 + 0.16 * gale);
    float order = fract(dot(cell, vec2(0.754877666, 0.569840296)));
    fragColor = (tone > order ? ink : paper) * qt_Opacity;
}
