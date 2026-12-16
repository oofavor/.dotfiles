#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float uTime;
    float uPaper;
    float uCount;
    float uHovered;
    float uPulse;
    vec2 uSize;
    vec2 uCam;
    vec2 uPointer;
    vec4 uBg;
    vec4 uFg;
    vec4 uAccent;
    vec4 uWarm;
    vec4 uCool;
    vec4 uSignal;
    vec4 b0;
    vec4 b1;
    vec4 b2;
    vec4 b3;
    vec4 b4;
    vec4 b5;
    vec4 b6;
    vec4 b7;
    vec4 b8;
    vec4 b9;
    vec4 b10;
    vec4 b11;
};

layout(binding = 1) uniform sampler2D uNebula;

// Precision-stable hashes
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec3 hash23(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

mat2 rot2(float a) {
    float c = cos(a), s = sin(a);
    return mat2(c, -s, s, c);
}

// Physically inspired blackbody stellar tint (O/B icy blue -> A/F pearl -> G/K gold -> M coral-amber)
vec3 starColor(float temp, vec3 cool, vec3 warm) {
    if (temp < 0.24) {
        return mix(vec3(0.64, 0.80, 1.0), cool, 0.32);
    } else if (temp < 0.62) {
        return mix(vec3(0.94, 0.96, 1.0), vec3(1.0, 0.96, 0.89), (temp - 0.24) / 0.38);
    } else if (temp < 0.86) {
        return mix(vec3(1.0, 0.91, 0.76), warm, 0.55);
    }
    return mix(warm, vec3(1.0, 0.58, 0.44), (temp - 0.86) / 0.14);
}

// Crisp sub-pixel pinpoint star layer with power-law stellar luminosity distribution
vec3 starLayer(vec2 p, float scale, float densityCut, float t, float twinkleAmt, vec3 cool, vec3 warm, float clusterBoost) {
    vec2 gv = p * scale;
    vec2 id = floor(gv);
    vec2 f = fract(gv) - 0.5;

    vec3 h = hash23(id + scale * 13.7);
    float cut = densityCut - clusterBoost * 0.28;
    if (h.z < cut) {
        return vec3(0.0);
    }

    vec2 offset = (h.xy - 0.5) * 0.76;
    vec2 d = f - offset;
    float dist = length(d);

    float mag = (h.z - cut) / max(0.001, 1.0 - cut);
    float bright = pow(mag, 3.2) * 1.55 + 0.10 * mag;

    float phase = h.x * 62.83 + h.y * 19.4;
    float twinkle = 1.0 + twinkleAmt * (0.65 * sin(t * (0.85 + h.y * 1.5) + phase)
                                      + 0.35 * sin(t * (1.9 + h.x * 1.2) - phase * 0.7));

    float radius = mix(0.015, 0.036, pow(mag, 2.2));
    float core = exp(-dist * dist / (radius * radius));
    float halo = exp(-dist * 17.0) * 0.16 * mag;

    vec3 col = starColor(fract(h.x * 17.3 + h.y * 5.1), cool, warm);
    return col * (core + halo) * bright * twinkle;
}

// Ultra-fine resolved diamond star-dust sparkling inside the spiral galaxies (Hubble M31 glint!)
vec3 galaxyStarDust(vec2 p, float structure, float t, vec3 cool, vec3 warm) {
    if (structure < 0.08) {
        return vec3(0.0);
    }
    vec2 gv = p * 128.0;
    vec2 id = floor(gv);
    vec2 f = fract(gv) - 0.5;
    vec3 h = hash23(id + vec2(37.1, 89.3));
    float cut = 0.88 - structure * 0.42;
    if (h.z < cut) {
        return vec3(0.0);
    }
    vec2 d = f - (h.xy - 0.5) * 0.72;
    float dist = length(d);
    float mag = (h.z - cut) / max(0.001, 1.0 - cut);
    float glint = exp(-dist * dist * 1650.0) * pow(mag, 2.4) * structure;
    float shimmer = 0.82 + 0.18 * sin(t * (1.2 + h.x * 2.0) + h.y * 50.0);
    vec3 col = starColor(fract(h.x * 11.7 + h.y * 7.3), cool, warm);
    return col * glint * shimmer * 1.05;
}

// Sparse, jewel-delicate hero stars with razor-thin optical 4-point diffraction needles
vec3 heroStars(vec2 p, float scale, float t, vec3 cool, vec3 warm, float paper) {
    vec2 gv = p * scale;
    vec2 id = floor(gv);
    vec2 f = fract(gv) - 0.5;

    vec3 accum = vec3(0.0);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 nb = id + vec2(float(x), float(y));
            vec3 h = hash23(nb + vec2(101.3, 47.9));
            // Sparse & irregular (~5-8 across the whole canvas)
            if (h.z < 0.915) {
                continue;
            }
            vec2 offset = (h.xy - 0.5) * 0.78;
            vec2 d = f - vec2(float(x), float(y)) - offset;
            float dist = length(d);

            float mag = (h.z - 0.915) / 0.085;
            float amp = 0.42 + 0.88 * pow(mag, 1.4);
            float breathe = 0.90 + 0.10 * sin(t * (0.75 + h.x * 0.95) + h.y * 40.0);

            // Slight subtle optical tilt per telescope vane (uniform 14 deg)
            vec2 ds = rot2(0.24) * d;
            float rayLen = mix(14.0, 7.2, mag);

            if (paper > 0.5) {
                // Crisp antique copperplate 4-point engraved star glyph
                float dotCore = exp(-dist * dist * 2400.0) * 1.1;
                float spH = exp(-abs(ds.y) * 240.0) * exp(-abs(ds.x) * (rayLen * 1.35));
                float spV = exp(-abs(ds.x) * 240.0) * exp(-abs(ds.y) * (rayLen * 1.35));
                accum += vec3(dotCore + (spH + spV) * 0.72) * amp;
            } else {
                // Razor-thin Hubble optical diffraction needles + silky pinpoint airy core
                float core = exp(-dist * dist * 1600.0) * 1.55;
                float glow = exp(-dist * 17.5) * 0.22;
                float spikeH = exp(-abs(ds.y) * 220.0) * exp(-abs(ds.x) * rayLen);
                float spikeV = exp(-abs(ds.x) * 220.0) * exp(-abs(ds.y) * rayLen);

                vec3 col = starColor(fract(h.x * 9.7 + h.y * 3.3), cool, warm);
                vec3 coreTint = mix(col, vec3(1.0, 0.99, 0.97), 0.65);
                accum += (coreTint * core + col * (glow + (spikeH + spikeV) * 0.58)) * amp * breathe;
            }
        }
    }
    return accum;
}

// Rare, poetic shooting star gliding delicately across an open sky quadrant
vec3 shootingStar(vec2 p, float t, vec3 warm) {
    float period = 18.0;
    float cycle = floor(t / period);
    float local = fract(t / period) * period;

    float startAt = 5.5 + hash21(vec2(cycle, 2.3)) * 8.0;
    float dur = 0.82;
    float u = (local - startAt) / dur;
    if (u < 0.0 || u > 1.0) {
        return vec3(0.0);
    }

    vec3 h = hash23(vec2(cycle + 11.0, 7.1));
    vec2 startPos = vec2(mix(-0.55, 0.42, h.x), mix(-0.36, 0.06, h.y));
    float angle = mix(-0.56, -0.20, h.z);
    vec2 dir = vec2(cos(angle), sin(angle));
    float travel = 0.44;

    float prog = 1.0 - pow(1.0 - u, 1.65);
    vec2 head = startPos + dir * (prog * travel);
    vec2 rel = p - head;
    float along = dot(rel, dir);
    float perp = abs(dot(rel, vec2(-dir.y, dir.x)));

    float tailLen = 0.13 * sin(u * 3.14159);
    float inTail = smoothstep(-tailLen, 0.0, along) * smoothstep(0.0035, -0.001, along);
    float taper = clamp(1.0 + along / max(0.001, tailLen), 0.0, 1.0);
    float streak = exp(-perp * 880.0 / max(0.25, taper)) * inTail * pow(taper, 1.7);
    float headGlow = exp(-length(rel) * 185.0);

    float env = sin(u * 3.14159);
    vec3 col = mix(warm, vec3(0.95, 0.98, 1.0), taper);
    return col * (streak * 1.25 + headGlow * 1.05) * env;
}

float segDist(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / max(0.00001, dot(ba, ba)), 0.0, 1.0);
    return length(pa - ba * h);
}

// Render interactive Niri workspace beacon.
// In paper mode returns vec4(inkColor.rgb, inkAlpha); in dark mode returns vec4(additiveRGB, 0).
vec4 renderBeacon(
    vec2 px,
    vec2 galCenterPx,
    vec4 b,
    float idx,
    float hovered,
    float pulse,
    vec3 accent,
    vec3 warm,
    vec3 signalCol,
    vec3 fgCol,
    float paper
) {
    vec2 pos = b.xy * uSize;
    float rad = max(5.5, b.z);
    bool urgent = b.w < 0.0;
    bool isHov = abs(idx - hovered) < 0.25;

    vec2 d = px - pos;
    float dist = length(d);

    // Whisper-quiet astrometric sightline from galactic core (illuminates cleanly on hover)
    float lineD = segDist(px, galCenterPx, pos);
    float fadeEnd = smoothstep(18.0, 56.0, length(px - galCenterPx)) * smoothstep(rad + 5.0, rad + 22.0, dist);
    float sightAlpha = (isHov ? 0.28 : 0.06) * fadeEnd;
    float sightLine = smoothstep(1.15, 0.25, lineD) * sightAlpha;

    // Crisp 1px orbital reticle ring
    float ringR = rad + (isHov ? 6.0 : 3.5) + (urgent ? pulse * 2.0 : 0.0);
    float ring = smoothstep(1.25, 0.25, abs(dist - ringR));
    float ringAlpha = isHov ? 0.92 : (urgent ? 0.80 : 0.44);

    // Tiny orbital satellite dot gliding on reticle ring
    float orbAngle = uTime * (0.42 + idx * 0.07) + idx * 2.1;
    vec2 satPos = pos + vec2(cos(orbAngle), sin(orbAngle)) * ringR;
    float sat = smoothstep(2.2, 0.65, length(px - satPos)) * (isHov ? 0.95 : 0.62);

    // Luminous 4-point star beacon core
    float starCore = exp(-dist * dist / (rad * rad * 0.14));
    float starHalo = exp(-dist / (rad * (isHov ? 1.45 : 0.85))) * (isHov ? 0.65 : 0.34);
    float spikeH = exp(-abs(d.y) * 1.35) * exp(-abs(d.x) / (rad * (isHov ? 2.2 : 1.35)));
    float spikeV = exp(-abs(d.x) * 1.35) * exp(-abs(d.y) / (rad * (isHov ? 2.2 : 1.35)));

    if (paper > 0.5) {
        // High-contrast charcoal / vermilion ink beacon on parchment
        vec3 inkCol = urgent ? signalCol : (isHov ? signalCol : fgCol);
        float a = clamp(starCore * 0.92 + ring * ringAlpha + sat * 0.9 + sightLine * 1.2 + (spikeH + spikeV) * 0.48, 0.0, 1.0);
        return vec4(inkCol, a);
    }

    vec3 baseCol = urgent ? signalCol : (isHov ? warm : mix(accent, warm, 0.45));
    vec3 coreCol = urgent ? mix(signalCol, vec3(1.0), 0.45) : vec3(1.0, 0.98, 0.94);

    vec3 outCol = vec3(0.0);
    outCol += baseCol * sightLine;
    outCol += baseCol * (ring * ringAlpha + sat + starHalo);
    outCol += baseCol * (spikeH + spikeV) * (isHov ? 0.65 : 0.30);
    outCol += coreCol * starCore * (isHov ? 1.35 : 1.08);
    return vec4(outCol, 0.0);
}

// ACES filmic tonemapper (with subtle shadow richness preserved)
vec3 acesFilm(vec3 x) {
    const float a = 2.51;
    const float b = 0.03;
    const float c = 2.43;
    const float d = 0.59;
    const float e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

void main() {
    vec2 uv = qt_TexCoord0;
    vec2 px = uv * uSize;
    float aspect = uSize.x / max(1.0, uSize.y);
    vec2 p = (uv - 0.5) * vec2(aspect, 1.0);

    // Sample half-res nebula + galaxies and decode back to linear HDR
    vec4 nebSample = texture(uNebula, uv);
    vec3 nebEnc = clamp(nebSample.rgb, 0.0, 0.992);
    vec3 hdr = nebEnc / max(vec3(0.008), 1.0 - nebEnc * 0.82);
    float structure = nebSample.a;

    // 4-layer crisp native-resolution starfield + galactic resolved star-dust
    vec3 stars = vec3(0.0);
    stars += starLayer(p - uCam * 0.10, 84.0, 0.68, uTime * 0.55, 0.09, uCool.rgb, uWarm.rgb, structure) * 0.48;
    stars += starLayer(p - uCam * 0.22, 42.0, 0.75, uTime * 0.75, 0.16, uCool.rgb, uWarm.rgb, structure) * 0.78;
    stars += starLayer(p - uCam * 0.40, 20.0, 0.82, uTime * 0.95, 0.22, uCool.rgb, uWarm.rgb, structure * 0.65) * 0.94;
    stars += galaxyStarDust(p - uCam * 0.44, structure, uTime, uCool.rgb, uWarm.rgb) * 1.18;
    stars += heroStars(p - uCam * 0.58, 6.2, uTime, uCool.rgb, uWarm.rgb, uPaper) * 0.90;

    // Occasional delicate meteor
    vec3 meteor = shootingStar(p - uCam * 0.34, uTime, uWarm.rgb);

    // Subtle telescope pointer presence
    vec2 ptrP = (uPointer - 0.5) * vec2(aspect, 1.0);
    float ptrDist = length(p - ptrP);
    float ptrAura = exp(-ptrDist * ptrDist * 22.0) * 0.025;

    // Hero galaxy center in screen pixels (matches CosmosNebula.frag)
    vec2 galWorld = vec2(0.14, -0.05) + uCam * 0.44;
    vec2 galUv = galWorld / vec2(aspect, 1.0) + 0.5;
    vec2 galPx = galUv * uSize;

    // Subtle Folio editorial declination hair-ticks at top & bottom center
    float frameTick = 0.0;
    float edgePad = 36.0;
    if (abs(px.x - uSize.x * 0.5) < 0.7 && (abs(px.y - edgePad) < 5.0 || abs(px.y - (uSize.y - edgePad)) < 5.0)) {
        frameTick = 0.09;
    }

    vec3 finalCol;

    if (uPaper > 0.5) {
        // ── PAPER MODE: Museum-Grade Antique Celestial Copperplate / Ink-Wash Atlas ──
        float nebLum = dot(hdr, vec3(0.26, 0.58, 0.16));
        float starLum = dot(stars + meteor, vec3(0.28, 0.58, 0.14));
        float wash = 1.0 - exp(-nebLum * 2.45);
        float starInk = 1.0 - exp(-starLum * 2.5);

        vec3 parchment = uBg.rgb;
        vec3 indigoInk = mix(uFg.rgb, vec3(0.14, 0.19, 0.31), 0.42);
        vec3 sepiaInk  = mix(uFg.rgb, vec3(0.42, 0.23, 0.16), 0.38);
        float warmth = clamp((hdr.r - hdr.b) * 1.9, 0.0, 1.0);
        vec3 washTint = mix(indigoInk, sepiaInk, warmth * 0.55);

        finalCol = mix(parchment, washTint, clamp(wash * 0.72, 0.0, 0.76));
        finalCol = mix(finalCol, uFg.rgb, clamp(starInk * 0.88 + frameTick, 0.0, 0.94));

        // Composite crisp archival ink/vermilion beacons
        vec4 bRes;
        if (uCount > 0.0)  { bRes = renderBeacon(px, galPx, b0,  0.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 1.0)  { bRes = renderBeacon(px, galPx, b1,  1.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 2.0)  { bRes = renderBeacon(px, galPx, b2,  2.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 3.0)  { bRes = renderBeacon(px, galPx, b3,  3.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 4.0)  { bRes = renderBeacon(px, galPx, b4,  4.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 5.0)  { bRes = renderBeacon(px, galPx, b5,  5.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 6.0)  { bRes = renderBeacon(px, galPx, b6,  6.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 7.0)  { bRes = renderBeacon(px, galPx, b7,  7.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 8.0)  { bRes = renderBeacon(px, galPx, b8,  8.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 9.0)  { bRes = renderBeacon(px, galPx, b9,  9.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 10.0) { bRes = renderBeacon(px, galPx, b10, 10.0, uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
        if (uCount > 11.0) { bRes = renderBeacon(px, galPx, b11, 11.0, uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 1.0); finalCol = mix(finalCol, bRes.rgb, bRes.a); }
    } else {
        // ── DARK MODES: Deep-Space Astrophotography (Iris / Ember / Mono) ────────
        vec3 scene = hdr + stars + meteor + uAccent.rgb * ptrAura + uFg.rgb * frameTick;

        if (uCount > 0.0)  scene += renderBeacon(px, galPx, b0,  0.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 1.0)  scene += renderBeacon(px, galPx, b1,  1.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 2.0)  scene += renderBeacon(px, galPx, b2,  2.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 3.0)  scene += renderBeacon(px, galPx, b3,  3.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 4.0)  scene += renderBeacon(px, galPx, b4,  4.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 5.0)  scene += renderBeacon(px, galPx, b5,  5.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 6.0)  scene += renderBeacon(px, galPx, b6,  6.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 7.0)  scene += renderBeacon(px, galPx, b7,  7.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 8.0)  scene += renderBeacon(px, galPx, b8,  8.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 9.0)  scene += renderBeacon(px, galPx, b9,  9.0,  uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 10.0) scene += renderBeacon(px, galPx, b10, 10.0, uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;
        if (uCount > 11.0) scene += renderBeacon(px, galPx, b11, 11.0, uHovered, uPulse, uAccent.rgb, uWarm.rgb, uSignal.rgb, uFg.rgb, 0.0).rgb;

        // Filmic tonemapping + subtle saturation preservation in deep astrophotography midtones
        finalCol = acesFilm(scene * 1.12);
        float lum = dot(finalCol, vec3(0.2126, 0.7152, 0.0722));
        finalCol = clamp(mix(vec3(lum), finalCol, 1.14), 0.0, 1.0);

        // Soft top/bottom feather into Theme.bg for seamless Folio bar & switcher integration
        float topFade = smoothstep(0.0, 0.055, uv.y);
        float botFade = smoothstep(1.0, 0.91, uv.y);
        finalCol = mix(uBg.rgb, finalCol, mix(0.55, 1.0, topFade * botFade));
    }

    // R2 quasirandom dither for silky zero-banding dark gradients
    float dither = fract(dot(floor(gl_FragCoord.xy), vec2(0.7548776662, 0.5698402909))) - 0.5;
    finalCol = clamp(finalCol + dither / 255.0, 0.0, 1.0);

    fragColor = vec4(finalCol * qt_Opacity, qt_Opacity);
}
