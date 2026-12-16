#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float uTime;
    float uPaper;
    vec2 uSize;
    vec2 uCam;
    vec4 uBg;
    vec4 uAccent;
    vec4 uWarm;
    vec4 uCool;
};

// Precision-stable hash without sine
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Quintic value noise
float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));

    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

const mat2 OCT_ROT = mat2(0.80, -0.60, 0.60, 0.80);

float fbm4(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * vnoise(p);
        p = OCT_ROT * p * 2.03 + vec2(17.1, 31.7);
        a *= 0.5;
    }
    return v;
}

float fbm5(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 5; i++) {
        v += a * vnoise(p);
        p = OCT_ROT * p * 2.02 + vec2(13.7, 29.3);
        a *= 0.5;
    }
    return v;
}

float ridged4(vec2 p) {
    float v = 0.0;
    float a = 0.52;
    float w = 1.0;
    for (int i = 0; i < 4; i++) {
        float n = 1.0 - abs(vnoise(p) * 2.0 - 1.0);
        n = n * n * w;
        w = clamp(n * 1.65, 0.18, 1.0);
        v += n * a;
        p = OCT_ROT * p * 2.07 + vec2(9.2, 41.3);
        a *= 0.48;
    }
    return v;
}

mat2 rot2(float a) {
    float c = cos(a), s = sin(a);
    return mat2(c, -s, s, c);
}

// Sculpted tilted spiral galaxy with organic arms, H-II star-forming knots, and dark dust lanes.
// Smooth radial fade guarantees zero cutoff seam anywhere.
vec4 renderGalaxy(
    vec2 p,
    vec2 center,
    float tiltAngle,
    float squash,
    float scale,
    float spinDir,
    float t,
    vec3 coreCol,
    vec3 innerCol,
    vec3 outerCol,
    vec3 knotCol
) {
    vec2 d = (p - center) / scale;
    d = rot2(tiltAngle) * d;

    vec2 disk = vec2(d.x, d.y / squash);
    float r = length(disk);

    // Smooth outer window hits exact 0.0 before early-out
    if (r > 1.75) {
        return vec4(0.0);
    }
    float window = smoothstep(1.72, 0.52, r);

    float angle = atan(disk.y, disk.x);
    float rot = t * 0.012 * spinDir / (0.30 + r * 1.25);
    float theta = angle + rot;

    vec2 ds = rot2(rot * 0.55) * disk;
    float warp1 = fbm4(ds * 3.1 + vec2(2.3, -1.7)) - 0.5;
    float warp2 = fbm4(ds * 6.8 - vec2(4.1, 3.3)) - 0.5;
    float logR = log(r + 0.048);

    // Tight, graceful 2-arm logarithmic spiral + delicate trailing spurs
    float phaseMain = 2.0 * theta - spinDir * 4.65 * logR + warp1 * 1.35 + warp2 * 0.45;
    float armMain = pow(0.5 + 0.5 * cos(phaseMain), 3.1);

    float phaseSpur = 4.0 * theta - spinDir * 8.4 * logR + warp1 * 1.9;
    float armSpur = pow(0.5 + 0.5 * cos(phaseSpur), 4.2) * 0.45;

    // Subtle inner galactic bar
    float bar = exp(-r * r * 26.0) * pow(abs(cos(theta - spinDir * 0.45)), 5.0) * 0.42;

    // Clumpy star-cloud density & wispy starlight ridges
    float clouds = smoothstep(0.22, 0.85, fbm5(ds * 6.5 + vec2(warp1, warp2) * 1.25));
    float wisps = ridged4(ds * 11.5 + vec2(warp2, -warp1));

    float diskEnv = exp(-r * 2.45) * window;
    float armMask = smoothstep(0.045, 0.21, r);
    float armDensity = (armMain * (0.35 + 1.05 * clouds) + armSpur * clouds + wisps * 0.30 * armMain) * diskEnv * armMask;

    // Luminous compact core + warm 3D ellipsoidal bulge
    vec2 bulgePos = vec2(d.x, d.y / mix(squash, 1.0, 0.34));
    float rBulge = length(bulgePos);
    float coreHot  = exp(-rBulge * 22.0) * 1.75 * window;
    float coreWarm = exp(-rBulge * 7.8) * 0.82 * window;
    float bulgeHalo = exp(-rBulge * 3.1) * 0.24 * window;
    float softDisk = exp(-r * 2.1) * 0.09 * window;

    // Dark dust lanes along concave inner edge of spiral arms + near-side bulge cut
    float dustPhase = 2.0 * theta - spinDir * 4.65 * logR + 0.62 + warp1 * 1.25;
    float dustBand = pow(0.5 + 0.5 * cos(dustPhase), 2.8);
    float dustTex = ridged4(ds * 9.5 + vec2(6.7, -2.9));
    float nearSide = smoothstep(-0.14, 0.24, d.y);
    float dustLane = dustBand * (0.30 + 1.05 * dustTex) * smoothstep(0.05, 0.20, r) * smoothstep(1.18, 0.24, r);
    float bulgeDust = dustTex * exp(-rBulge * 4.8) * nearSide * 0.68;
    float extinction = clamp((dustLane * 0.85 + bulgeDust) * window, 0.0, 0.86);

    // Ionized H-II star-forming knots beaded tightly along the spiral ridges
    float knotN = fbm4(ds * 18.0 + vec2(warp1 * 2.1, -warp2 * 2.1));
    float knots = smoothstep(0.66, 0.86, knotN) * armMain * smoothstep(0.11, 0.24, r) * exp(-r * 1.95) * window;

    // Rich astrophotography color progression (molten ivory core -> apricot/iris inner -> sapphire outer)
    vec3 diskTint = mix(innerCol, outerCol, smoothstep(0.16, 0.78, r));
    vec3 col = vec3(0.0);
    col += mix(coreCol, vec3(1.0, 0.96, 0.88), 0.58) * coreHot;
    col += mix(coreCol, innerCol, 0.20) * (coreWarm + bar * window);
    col += mix(coreCol, innerCol, 0.55) * bulgeHalo;
    col += mix(innerCol, outerCol, 0.60) * softDisk;
    col += diskTint * armDensity * 1.65;
    col += mix(outerCol, vec3(0.88, 0.94, 1.0), 0.42) * wisps * armMain * diskEnv * armMask * 0.55;
    col += knotCol * knots * 1.85;

    // Interstellar dust extinction (darkens and subtly reddens transmitted light)
    vec3 absorbed = col * vec3(0.95, 0.56, 0.36) * 0.14;
    col = mix(col, absorbed, extinction);

    float density = clamp((coreWarm + bulgeHalo + armDensity * 1.05 + softDisk) * window, 0.0, 1.0);
    return vec4(col, density);
}

void main() {
    vec2 uv = qt_TexCoord0;
    float aspect = uSize.x / max(1.0, uSize.y);
    vec2 p = (uv - 0.5) * vec2(aspect, 1.0);

    float t = uTime;
    vec3 acc = uAccent.rgb;
    vec3 warm = uWarm.rgb;
    vec3 cool = uCool.rgb;

    // Deep velvety obsidian void (leaves ~65% calm negative space so light truly sings)
    vec3 voidDeep = mix(uBg.rgb * 0.30, vec3(0.012, 0.014, 0.024), 0.72);

    // ── 1. Sculpted Cosmic Nebula Veils (Chiaroscuro Depth, Never Milky Fog) ──
    vec2 nebP = p - uCam * 0.24;

    // Two asymmetric painterly cloud banks framing the open deep-space sky:
    // Upper-left ionized nebula curtain + lower-right warm dust filament
    float bandA = exp(-length((nebP - vec2(-0.50, -0.14)) * vec2(1.35, 1.95)) * 2.85) * 0.72;
    float bandB = exp(-length((nebP - vec2(0.48, 0.30)) * vec2(1.25, 1.85)) * 2.55) * 0.85;
    float bridgeY = nebP.y - (nebP.x * 0.34 + 0.04 + 0.07 * sin(nebP.x * 3.0 + 0.4));
    float bridge = exp(-bridgeY * bridgeY * 20.0) * smoothstep(0.92, 0.18, abs(nebP.x)) * 0.46;
    float macroMask = clamp(bandA + bandB + bridge, 0.0, 1.0);

    // Slow domain-warped advection
    vec2 drift = vec2(t * 0.0038, -t * 0.0022);
    vec2 q = vec2(
        fbm4(nebP * 2.3 + drift + vec2(1.7, 9.2)),
        fbm4(nebP * 2.3 - drift * 0.7 + vec2(8.3, 2.8))
    );
    vec2 rWarp = vec2(
        fbm4(nebP * 3.3 + 1.55 * q + vec2(t * 0.0025, 4.1)),
        fbm4(nebP * 3.3 + 1.55 * q + vec2(2.4, -t * 0.0020))
    );

    float gasA = fbm5(nebP * 2.7 + 1.35 * rWarp);
    float gasB = fbm4(nebP * 5.2 + 0.85 * q - vec2(3.1, 5.7));

    // Photo-ionization rim lighting facing the hero galaxy core (razor-delicate luminous cliffs)
    vec2 lightDir = normalize(vec2(0.14, -0.05) - nebP + vec2(0.001));
    float gasLit = fbm4((nebP + lightDir * 0.022) * 2.7 + 1.35 * rWarp);
    float rimGlow = pow(clamp((gasA - gasLit) * 5.2, 0.0, 1.0), 1.45) * smoothstep(0.48, 0.80, gasA);

    // High-contrast wispy tendrils + dark velvet Bok-globule absorption rifts
    float tendrils = pow(ridged4(nebP * 4.4 + 1.15 * q), 1.6);
    float darkRift = smoothstep(0.40, 0.74, fbm4(nebP * 3.6 - 1.05 * rWarp + vec2(5.2, 1.4)));

    // Jewel-like saturated low-key nebular palette (deep indigo/iris silk, warm golden cliff edge)
    vec3 deepShadow = mix(vec3(0.024, 0.034, 0.110), acc * 0.24, 0.52);
    vec3 ionizedMid = mix(acc * 0.54, cool * 0.48, smoothstep(0.30, 0.76, gasB));
    vec3 hAlpha     = mix(warm, vec3(0.95, 0.30, 0.44), 0.62);
    vec3 goldenRim  = mix(warm, vec3(1.0, 0.74, 0.48), 0.38);

    float cloudBody = smoothstep(0.38, 0.84, gasA) * macroMask;
    float fineCloud = smoothstep(0.46, 0.86, gasA) * tendrils * macroMask;

    vec3 nebCol = vec3(0.0);
    nebCol += deepShadow * smoothstep(0.22, 0.74, gasA) * macroMask * 0.95;
    nebCol += ionizedMid * fineCloud * 0.86;
    nebCol += hAlpha * smoothstep(0.58, 0.88, gasB) * fineCloud * 0.46;
    nebCol += goldenRim * rimGlow * (0.30 + 0.70 * tendrils) * macroMask * 0.66;

    // Carve dark velvety dust clouds across the nebula
    nebCol *= 1.0 - darkRift * cloudBody * 0.84;

    // ── 2. Distant Deep-Field Galaxies ───────────────────────────────────────
    // Whisper-faint distant edge-on spindle galaxy in upper-left void
    vec4 farGal = renderGalaxy(
        p - uCam * 0.14,
        vec2(-0.56, -0.30),
        -0.92,
        0.18,
        0.105,
        -1.0,
        t * 0.45,
        mix(warm, vec3(0.96, 0.92, 0.86), 0.45),
        mix(cool, acc, 0.40),
        cool,
        warm
    );

    // Elegant distant companion spiral in lower-left deep field
    vec4 compGal = renderGalaxy(
        p - uCam * 0.24,
        vec2(-0.46, 0.24),
        0.52,
        0.34,
        0.20,
        -1.0,
        t * 0.70,
        mix(warm, vec3(1.0, 0.92, 0.82), 0.30),
        mix(acc, cool, 0.52),
        mix(cool, vec3(0.58, 0.76, 1.0), 0.45),
        mix(acc, vec3(0.96, 0.44, 0.56), 0.45)
    );

    // ── 3. Sovereign Hero Grand Spiral Galaxy (Golden-Ratio Focal Point) ─────
    vec4 heroGal = renderGalaxy(
        p - uCam * 0.44,
        vec2(0.14, -0.05),
        -0.34,
        0.39,
        0.48,
        1.0,
        t,
        warm,
        mix(warm, acc, 0.42),
        mix(cool, acc, 0.36),
        mix(warm, vec3(1.0, 0.36, 0.46), 0.56)
    );

    // Softly calm nebula right behind hero galaxy so its dark dust lanes & spiral arms pop cleanly
    vec3 hdr = voidDeep + nebCol * (1.0 - heroGal.a * 0.42);
    hdr += farGal.rgb * 0.55;
    hdr += compGal.rgb * 0.82;
    hdr += heroGal.rgb * 1.15;

    // Encode HDR softly into [0,1] RGBA8; alpha carries galactic + nebular density for star clustering
    vec3 encoded = hdr / (1.0 + hdr * 0.82);
    float structure = clamp(heroGal.a * 1.15 + compGal.a * 0.65 + fineCloud * 0.45, 0.0, 1.0);

    fragColor = vec4(clamp(encoded, 0.0, 1.0), structure) * qt_Opacity;
}
