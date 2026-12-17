// Folio Obsidian Glass material shaders (wgpu / WGSL).
// - Pass 1 (backdrop): synthetic test backdrops for isolated visual proof (or clear transparent in Wayland mode).
// - Pass 2 (glass_card): per-card Obsidian glass pass drawn back-to-front, refracting owned rear-card textures
//   along beveled edges with stable center, zero rainbow dispersion fringes, soft analytical SDF drop shadows,
//   localized dark feather behind the straddling app identity, and crisp 5 px rim cutout around icon + app name.
// - Pass 3 (overlay_composite): composites crisp premultiplied text/icon overlay strictly last (never refracted).

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> VsOut {
    // Fullscreen triangle covering clip space [-1, 1] x [-1, 1].
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    // UV origin top-left (0, 0) -> bottom-right (1, 1).
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

// ── Pass 1: Synthetic Backdrop (prototype visual proof only) ─────────────────

struct BackdropUniform {
    resolution: vec2<f32>,
    scale: f32,
    kind: u32, // 0 = transparent, 1 = Folio Mono dark, 2 = Folio Paper light, 3 = Pure White, 4 = Rich dark photo-like gradient
};

@group(0) @binding(0) var<uniform> u_bg: BackdropUniform;

@fragment
fn fs_backdrop(in: VsOut) -> @location(0) vec4<f32> {
    if (u_bg.kind == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let uv = in.uv;
    let px = uv * u_bg.resolution / max(u_bg.scale, 0.5);

    if (u_bg.kind == 1u) {
        // Folio Mono dark desktop with subtle warm editorial lighting and faint window edge behind top-right.
        let base_top = vec3<f32>(0.105, 0.102, 0.112); // ~#1b1a1c
        let base_bot = vec3<f32>(0.055, 0.056, 0.064); // ~#0e0e10
        var col = mix(base_top, base_bot, clamp(uv.y * 1.15, 0.0, 1.0));
        // Subtle radial ambient glow like a dark wallpaper + soft iris/amber warmth.
        let d1 = length((uv - vec2<f32>(0.78, 0.24)) * vec2<f32>(1.4, 1.0));
        col += vec3<f32>(0.070, 0.058, 0.125) * exp(-d1 * d1 * 3.4);
        let d2 = length((uv - vec2<f32>(0.22, 0.78)) * vec2<f32>(1.3, 1.0));
        col += vec3<f32>(0.075, 0.042, 0.032) * exp(-d2 * d2 * 3.0);
        // Subtle fine grid/editorial grain feel to demonstrate frost/refraction clearly.
        let bar = smoothstep(0.0, 1.0, sin(px.x * 0.045) * 0.5 + 0.5);
        col += vec3<f32>(0.012, 0.012, 0.016) * bar;
        return vec4<f32>(col, 1.0);
    }

    if (u_bg.kind == 2u) {
        // Folio Paper light theme (#f2efe8) with subtle warm sunlit gradient + editorial column tint.
        let top = vec3<f32>(0.961, 0.949, 0.922); // #f5f2eb
        let bot = vec3<f32>(0.925, 0.908, 0.872); // #ece7de
        var col = mix(top, bot, uv.y);
        let d1 = length((uv - vec2<f32>(0.80, 0.18)) * vec2<f32>(1.3, 1.0));
        col = mix(col, vec3<f32>(0.985, 0.976, 0.955), 0.35 * exp(-d1 * d1 * 2.8));
        // Subtle crisp desktop content rule (like a light editor window underneath) so glass edges read.
        let rule = smoothstep(1.0, 0.0, abs(px.y - 110.0)) * 0.045
                 + smoothstep(1.0, 0.0, abs(px.x - 160.0)) * 0.035;
        col -= vec3<f32>(rule);
        return vec4<f32>(col, 1.0);
    }

    if (u_bg.kind == 3u) {
        // Pure white (#ffffff) stress test for identity feather and Obsidian contrast.
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }

    // Kind 4: Vibrant blurred desktop (high-chroma violet/coral/teal waves) to show edge refraction
    // without chromatic fringes and verify text contrast stability.
    let w1 = sin(uv.x * 5.2 + uv.y * 2.1) * 0.5 + 0.5;
    let w2 = cos(uv.x * 3.1 - uv.y * 4.4) * 0.5 + 0.5;
    var col = mix(vec3<f32>(0.12, 0.14, 0.24), vec3<f32>(0.36, 0.22, 0.42), w1);
    col = mix(col, vec3<f32>(0.84, 0.56, 0.46), w2 * 0.42);
    return vec4<f32>(col, 1.0);
}

// ── Pass 2: Obsidian Glass Card ──────────────────────────────────────────────

struct CardUniform {
    // Surface resolution in physical pixels, logical scale, and card depth (0=front, 1=rear1, 2=rear2).
    resolution: vec2<f32>,
    scale: f32,
    depth: f32,

    // Card rectangle in physical pixels: (x, y, w, h).
    card_rect: vec4<f32>,
    // (radius_px, opacity_mul, urgent_flag, has_identity_cutout).
    card_params: vec4<f32>,

    // Badge bounds in physical pixels:
    // (badge_left_px, badge_right_px, cut_left_px, cut_right_px).
    cutout_rect: vec4<f32>,
    // (badge_half_h_px, badge_radius_px, badge_mode, badge_alpha).
    // badge_mode: 0 = none/unbroken, 1 = Pill, 2 = FolderTab, 3 = Chip
    feather_params: vec4<f32>,
    // (hover_t, press_t, pointer_local_u, pointer_local_v).
    hover_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_card: CardUniform;
@group(0) @binding(1) var t_backdrop: texture_2d<f32>;
@group(0) @binding(2) var s_backdrop: sampler;

// Exact analytical signed distance to a rounded rectangle centered at origin.
fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// Polynomial smooth minimum for silky concave folder-tab fillets.
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

// Unified front/rear card SDF (includes smooth Folio Folder Tab when badge_mode == 2).
fn eval_card_sdf(px: vec2<f32>, center: vec2<f32>, half_size: vec2<f32>, radius: f32, s: f32, badge_mode: i32) -> f32 {
    let d_card = sd_rounded_box(px - center, half_size, radius);
    if (badge_mode == 2) {
        let bl = u_card.cutout_rect.x;
        let br = u_card.cutout_rect.y;
        let tab_top = u_card.card_rect.y - u_card.feather_params.x;
        let tab_bot = u_card.card_rect.y + 18.0 * s;
        let tab_center = vec2<f32>((bl + br) * 0.5, (tab_top + tab_bot) * 0.5);
        let tab_half = vec2<f32>(max((br - bl) * 0.5, 4.0 * s), (tab_bot - tab_top) * 0.5);
        let tab_r = min(u_card.feather_params.y, min(tab_half.x, tab_half.y));
        let d_tab = sd_rounded_box(px - tab_center, tab_half, tab_r);
        return smin(d_card, d_tab, 5.5 * s);
    }
    return d_card;
}

// Analytical outward normal of the active card SDF (used for localized edge refraction bevel).
fn eval_card_normal(px: vec2<f32>, center: vec2<f32>, half_size: vec2<f32>, radius: f32, s: f32, badge_mode: i32) -> vec2<f32> {
    let eps = 1.0;
    let dx = eval_card_sdf(px + vec2<f32>(eps, 0.0), center, half_size, radius, s, badge_mode)
           - eval_card_sdf(px - vec2<f32>(eps, 0.0), center, half_size, radius, s, badge_mode);
    let dy = eval_card_sdf(px + vec2<f32>(0.0, eps), center, half_size, radius, s, badge_mode)
           - eval_card_sdf(px - vec2<f32>(0.0, eps), center, half_size, radius, s, badge_mode);
    let g = vec2<f32>(dx, dy);
    let len = length(g);
    if (len < 1e-4) {
        return vec2<f32>(0.0, 0.0);
    }
    return g / len;
}

// Premultiplied source-over blend helper.
fn over_premul(src: vec4<f32>, dst: vec4<f32>) -> vec4<f32> {
    return src + dst * (1.0 - src.a);
}

// Smooth 13-tap dual-ring Gaussian frost sample from owned backdrop texture.
fn sample_frosted(uv: vec2<f32>, blur_px: f32) -> vec4<f32> {
    let texel = vec2<f32>(1.0) / u_card.resolution;
    let r1 = texel * (blur_px * 0.55);
    let r2 = texel * blur_px;
    var acc = textureSample(t_backdrop, s_backdrop, uv) * 0.16;
    // Inner ring (4 cardinal)
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( r1.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.10;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>(-r1.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.10;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( 0.0,  r1.y), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.10;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( 0.0, -r1.y), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.10;
    // Outer ring (8 octants)
    let d = 0.7071;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( r2.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>(-r2.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( 0.0,  r2.y), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( 0.0, -r2.y), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( r2.x * d,  r2.y * d), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>(-r2.x * d,  r2.y * d), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>( r2.x * d, -r2.y * d), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    acc += textureSample(t_backdrop, s_backdrop, clamp(uv + vec2<f32>(-r2.x * d, -r2.y * d), vec2<f32>(0.0), vec2<f32>(1.0))) * 0.055;
    return acc;
}

@fragment
fn fs_glass_card(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.pos.xy; // physical pixel coordinates
    let s = max(u_card.scale, 0.5);
    let opacity_mul = u_card.card_params.y;
    let is_urgent = u_card.card_params.z > 0.5;
    let is_front = u_card.card_params.w > 0.5;
    let badge_mode = select(0, i32(round(u_card.feather_params.z)), is_front);
    let badge_alpha = clamp(u_card.feather_params.w, 0.0, 1.0);
    let hover_t = clamp(u_card.hover_params.x, 0.0, 1.0);
    let press_t = clamp(u_card.hover_params.y, 0.0, 1.0);
    let ptr_u = clamp(u_card.hover_params.z, 0.0, 1.0);
    let ptr_v = clamp(u_card.hover_params.w, 0.0, 1.0);
    // Net buoyant lift factor: rises on hover, settles back down on press.
    let lift_t = hover_t * (1.0 - 0.85 * press_t);

    let half_size = u_card.card_rect.zw * 0.5;
    let center = u_card.card_rect.xy + half_size;
    let radius = min(u_card.card_params.x, min(half_size.x, half_size.y));

    let d = eval_card_sdf(px, center, half_size, radius, s, badge_mode);

    // Start from the existing scene behind this card (premultiplied RGBA).
    var out = textureSample(t_backdrop, s_backdrop, in.uv);

    // ── 1. Compact-support Gaussian drop shadow + dynamic 3D parallax (exact 0 alpha at surface borders) ──
    if (d > -1.0) {
        let base_y_off = select(5.0, 2.8, u_card.depth > 0.5);
        let lift_y_off = select(2.2, 1.4, u_card.depth > 0.5) * lift_t - 1.6 * press_t;
        let tilt_sh_x = -(ptr_u - 0.5) * 4.4 * lift_t * s;
        let tilt_sh_y = -(ptr_v - 0.5) * 2.4 * lift_t * s;
        let shadow_off = vec2<f32>(tilt_sh_x, max(base_y_off + lift_y_off, 1.4) * s + tilt_sh_y);
        let d_sh = eval_card_sdf(px - shadow_off, center, half_size, radius, s, badge_mode);
        let d_tight = eval_card_sdf(
            px - vec2<f32>(tilt_sh_x * 0.35, (1.2 + 0.30 * lift_t - 0.45 * press_t) * s),
            center,
            half_size,
            radius,
            s,
            badge_mode,
        );

        let max_sh_r = (13.0 + 1.8 * lift_t) * s;
        let sh_win = smoothstep(max_sh_r, max_sh_r * 0.22, max(d_sh, 0.0));
        let amb_sigma = (5.4 + 1.2 * lift_t - 1.0 * press_t) * s;
        let d_norm = max(d_sh, 0.0) / amb_sigma;
        let amb_strength = select(0.24, 0.14, u_card.depth > 0.5) + 0.06 * lift_t - 0.04 * press_t;
        let ambient = exp(-d_norm * d_norm) * sh_win * max(amb_strength, 0.06);

        let contact_win = smoothstep(6.0 * s, 1.0 * s, max(d_tight, 0.0));
        let contact = exp(-max(d_tight, 0.0) / (1.7 * s))
            * contact_win
            * (select(0.36, 0.20, u_card.depth > 0.5) + 0.05 * press_t);

        let edge_dist = min(
            min(px.x, u_card.resolution.x - px.x),
            min(px.y, u_card.resolution.y - px.y),
        );
        let border_guard = smoothstep(1.0 * s, 5.0 * s, edge_dist);

        let sh_a = clamp((ambient + contact) * opacity_mul, 0.0, 0.54)
            * smoothstep(-0.8, 1.0, d)
            * border_guard;
        if (sh_a > 0.001) {
            let sh_col = vec4<f32>(0.008 * sh_a, 0.008 * sh_a, 0.016 * sh_a, sh_a);
            out = over_premul(sh_col, out);
        }
    }

    // ── 2. Subtle dark outer hairline (smoothly closes as badge_alpha -> 0 on hover) ──
    let cut_l = u_card.cutout_rect.z;
    let cut_r = u_card.cutout_rect.w;
    var rim_cut_mask = 1.0;
    if ((badge_mode == 1 || badge_mode == 3) && badge_alpha > 0.001 && px.y < center.y) {
        let left_keep = smoothstep(cut_l + 1.0 * s, cut_l - 1.0 * s, px.x);
        let right_keep = smoothstep(cut_r - 1.0 * s, cut_r + 1.0 * s, px.x);
        let raw_mask = clamp(max(left_keep, right_keep), 0.0, 1.0);
        rim_cut_mask = mix(1.0, raw_mask, badge_alpha);
    }

    let outer_ring = (1.0 - smoothstep(0.0, 0.68 * s, abs(d - 0.35 * s))) * rim_cut_mask;
    if (outer_ring > 0.001) {
        let outer_base = select(0.24, 0.20, u_card.depth > 0.5);
        let oa = outer_base * outer_ring * opacity_mul;
        out = over_premul(vec4<f32>(0.0, 0.0, 0.0, oa), out);
    }

    // ── 3. Pushed macOS-style Obsidian Glass interior + sculpted bevel + hair-thin Fresnel rim ──
    let cov = 1.0 - smoothstep(-0.65, 0.65, d);
    if (cov > 0.001) {
        let inset_lp = max(-d / s, 0.0);

        // Edge refraction band (9 px wide) with smooth convex/pushed lens falloff.
        let bevel_w = 9.0;
        let bevel_t = clamp(1.0 - inset_lp / bevel_w, 0.0, 1.0);
        let bevel_curve = bevel_t * bevel_t * (3.0 - 2.0 * bevel_t);
        let normal = eval_card_normal(px, center, half_size, radius, s, badge_mode);

        // Localized edge refraction bends backdrop slightly inward along curved glass bezel
        // while keeping the text-bearing center completely stable and zero-chromatic.
        let refract_strength = select(6.0, 3.0, u_card.depth > 0.5) * s;
        let refracted_uv = clamp(
            in.uv - normal * (bevel_curve * refract_strength) / u_card.resolution,
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        );
        let frosted_bg = sample_frosted(refracted_uv, select(8.0, 5.2, u_card.depth > 0.5) * s);

        // Card-normalized coordinates u_t, v_t in [0, 1] for directional & pointer-tracking glass lighting.
        let u_t = clamp((px.x - u_card.card_rect.x) / max(u_card.card_rect.z, 1.0), 0.0, 1.0);
        let v_t = clamp((px.y - u_card.card_rect.y) / max(u_card.card_rect.w, 1.0), 0.0, 1.0);
        let aspect = u_card.card_rect.z / max(u_card.card_rect.w, 1.0);
        let ptr_dp = vec2<f32>((u_t - ptr_u) * aspect, v_t - ptr_v);
        let ptr_dist2 = dot(ptr_dp, ptr_dp);
        let tilt_vec = vec2<f32>((ptr_u - 0.5) * 2.0, (ptr_v - 0.5) * 2.0) * hover_t;

        // Deep smoked Obsidian glass body with subtle pressed/recessed interior shading:
        // slightly deeper core than edge bezel so the card feels physically pushed/inset like macOS glass.
        let col_edge = vec3<f32>(0.145, 0.147, 0.178); // smoked edge sheen
        let col_core = vec3<f32>(0.088, 0.089, 0.112); // rich recessed obsidian center
        let col_bot  = vec3<f32>(0.110, 0.112, 0.138); // subtle bottom bounce light

        var glass_rgb = mix(col_core, col_bot, smoothstep(0.55, 1.0, v_t));
        // Studio diagonal reflection sweeps dynamically with pointer angle as card tilts.
        let diag_coord = (u_t - tilt_vec.x * 0.24) * 0.44 + (v_t - tilt_vec.y * 0.22) * 0.76;
        let diag_sheen = pow(clamp(1.0 - diag_coord, 0.0, 1.0), 2.1) * (0.052 + 0.032 * lift_t);
        glass_rgb += vec3<f32>(0.88, 0.90, 1.00) * diag_sheen;

        // Hover elevation & tactile press response across the frosted Obsidian plane.
        let hover_tint = select(vec3<f32>(0.90, 0.94, 1.00), vec3<f32>(1.00, 0.72, 0.68), is_urgent && is_front);
        glass_rgb += vec3<f32>(0.018, 0.020, 0.030) * lift_t;
        glass_rgb -= vec3<f32>(0.016, 0.016, 0.020) * press_t;

        // Silky, clearly responsive cursor-tracking liquid-glass spotlight (broad aura + crisp specular core).
        let ptr_aura = exp(-ptr_dist2 * 1.45) * 0.072;
        let ptr_core = exp(-ptr_dist2 * 6.50) * 0.055;
        let ptr_sheen = (ptr_aura + ptr_core) * hover_t * (1.0 - 0.35 * press_t);
        glass_rgb += hover_tint * ptr_sheen;

        // Pushed inner bevel: subtle dark recessed shadow right inside the top/left rim
        // paired with dynamic luminous glass thickness catchlight around the outer bevel ring.
        let inner_recess = exp(-max(inset_lp - 1.0, 0.0) / 3.2) * smoothstep(0.0, 1.4, inset_lp);
        let top_recess_dir = clamp(dot(-normal, vec2<f32>(0.22, 0.97)) * 0.65 + 0.35, 0.0, 1.0);
        glass_rgb *= (1.0 - (0.22 + 0.06 * press_t) * inner_recess * top_recess_dir);

        // Outer glass thickness luminance lift + crisp cursor-tracking bevel catchlight.
        let bezel_glow = pow(bevel_t, 2.5);
        let ptr_bevel = exp(-ptr_dist2 * 1.9) * hover_t * (1.0 - 0.30 * press_t);
        glass_rgb = mix(
            glass_rgb,
            col_edge + vec3<f32>(0.07, 0.07, 0.10) + hover_tint * (0.075 * lift_t + 0.28 * ptr_bevel),
            bezel_glow * (0.28 + 0.18 * hover_t),
        );

        // Rear layers: softly recede with opacity_mul so rear 1 & rear 2 gently fade back.
        if (u_card.depth > 0.5) {
            let depth_tone = select(0.95, 0.86, u_card.depth > 1.5);
            let focus_lift = max(smoothstep(0.80, 0.94, opacity_mul), hover_t);
            glass_rgb *= mix(depth_tone, 1.0, focus_lift);
        }

        // Subtle urgent warmth whisper along the upper bevel when critical.
        if (is_urgent && is_front) {
            let urgent_tint = vec3<f32>(1.0, 0.576, 0.537); // #ff9389
            glass_rgb = mix(glass_rgb, urgent_tint, (0.075 + 0.040 * hover_t) * (1.0 - v_t) * bevel_curve);
        }

        // Translucent smoked glass alpha (~0.80 front) lets frosted wallpaper glow softly through
        // while keeping single cards and fanned children richly Obsidian even over pure #ffffff.
        let base_alpha = (select(0.80, 0.77, u_card.depth > 0.5) + 0.025 * hover_t) * opacity_mul;
        let tinted = vec4<f32>(glass_rgb * base_alpha, base_alpha);
        var card_pixel = over_premul(tinted, frosted_bg);

        // Delicate inner top & bottom glass specular lips (brighten dynamically near pointer).
        let top_spec = exp(-inset_lp / 1.25) * smoothstep(0.32, 0.0, v_t) * rim_cut_mask;
        let bot_spec = exp(-inset_lp / 1.40) * smoothstep(0.72, 1.0, v_t);
        let ptr_spec_near = exp(-ptr_dist2 * 2.2) * hover_t * (1.0 - 0.30 * press_t);
        let spec_boost = 1.0 + 0.55 * lift_t + 1.35 * ptr_spec_near - 0.25 * press_t;
        let spec_a = (0.062 * top_spec + 0.032 * bot_spec) * spec_boost * opacity_mul;
        card_pixel = over_premul(vec4<f32>(vec3<f32>(0.94, 0.96, 1.0) * spec_a, spec_a), card_pixel);

        // Razor-thin directional macOS Fresnel glass hairline (#eef0ff):
        // subtle specular catch along top-left & bottom-right curves, plus vivid cursor-tracking rim glint!
        let rim_band = 1.0 - smoothstep(0.0, 0.65 * s, abs(d + 0.32 * s));
        if (rim_band > 0.001) {
            let light_dir = normalize(vec2<f32>(-0.42 + tilt_vec.x * 0.55, -0.91 + tilt_vec.y * 0.45));
            let tl_catch = pow(max(dot(normal, light_dir), 0.0), 1.6);
            let br_catch = pow(max(dot(normal, -light_dir), 0.0), 2.0);
            let dir_profile = 0.45 + 0.85 * tl_catch + 0.52 * br_catch;
            let ptr_rim = exp(-ptr_dist2 * 2.2) * hover_t * (1.0 - 0.30 * press_t);
            let ptr_rim_tight = exp(-ptr_dist2 * 8.0) * hover_t * (1.0 - 0.35 * press_t);

            var rim_alpha = 0.0;
            if (is_front) {
                let base_rim = (0.145 + 0.085 * lift_t) * dir_profile + 0.34 * ptr_rim + 0.20 * ptr_rim_tight;
                rim_alpha = clamp(base_rim * rim_band * rim_cut_mask * opacity_mul, 0.0, 0.60);
            } else {
                let fade = pow(clamp(opacity_mul, 0.0, 1.0), 1.35);
                let rear_profile = 0.42 + 0.82 * br_catch + 0.40 * tl_catch;
                let base_rim = (0.165 + 0.095 * lift_t) * rear_profile + 0.34 * ptr_rim + 0.18 * ptr_rim_tight;
                rim_alpha = clamp(base_rim * fade * rim_band, 0.0, 0.56);
            }
            var rim_rgb = vec3<f32>(0.94, 0.95, 1.00);
            if (is_urgent && is_front) {
                rim_rgb = mix(rim_rgb, vec3<f32>(1.0, 0.576, 0.537), 0.55 * (1.0 - v_t * 0.6));
            }
            card_pixel = over_premul(vec4<f32>(rim_rgb * rim_alpha, rim_alpha), card_pixel);
        }

        out = mix(out, card_pixel, cov);
    }

    // ── 4. Straddling Obsidian Badge Box (Option A: Pill, Option C: Darker Chip) ──
    if (is_front && (badge_mode == 1 || badge_mode == 3) && badge_alpha > 0.001) {
        let bl = u_card.cutout_rect.x;
        let br = u_card.cutout_rect.y;
        let bh = u_card.feather_params.x;
        let b_rad = u_card.feather_params.y;
        let b_center = vec2<f32>((bl + br) * 0.5, u_card.card_rect.y);
        let b_half = vec2<f32>(max((br - bl) * 0.5, 4.0 * s), bh);
        let r_clamped = min(b_rad, min(b_half.x, b_half.y));
        let d_b = sd_rounded_box(px - b_center, b_half, r_clamped);
        let ba = badge_alpha * opacity_mul;

        // Cursor proximity to chip so moving mouse toward top-left illuminates chip rim smoothly.
        let chip_u = clamp((b_center.x - u_card.card_rect.x) / max(u_card.card_rect.z, 1.0), 0.0, 1.0);
        let chip_dp = vec2<f32>((ptr_u - chip_u) * (u_card.card_rect.z / max(u_card.card_rect.w, 1.0)), ptr_v);
        let chip_ptr_glow = exp(-dot(chip_dp, chip_dp) * 1.4) * hover_t * (1.0 - 0.35 * press_t);

        // Compact-support micro contact shadow under the badge box so it sits crisply on the top edge.
        if (d_b > -1.0) {
            let d_bsh = sd_rounded_box(px - (b_center + vec2<f32>(0.0, 1.5 * s)), b_half, r_clamped);
            let bsh_win = smoothstep(7.0 * s, 1.5 * s, max(d_bsh, 0.0));
            let bsh_a = exp(-max(d_bsh, 0.0) / (2.4 * s)) * bsh_win * select(0.26, 0.22, badge_mode == 3)
                * smoothstep(-0.6, 0.9, d_b) * ba;
            if (bsh_a > 0.001) {
                out = over_premul(vec4<f32>(0.008 * bsh_a, 0.008 * bsh_a, 0.016 * bsh_a, bsh_a), out);
            }
        }

        // Hair-thin dark outer edge around the badge box.
        let b_outer = 1.0 - smoothstep(0.0, 0.68 * s, abs(d_b - 0.35 * s));
        if (b_outer > 0.001) {
            let boa = 0.26 * b_outer * ba;
            out = over_premul(vec4<f32>(0.0, 0.0, 0.0, boa), out);
        }

        let b_cov = 1.0 - smoothstep(-0.65, 0.65, d_b);
        if (b_cov > 0.001) {
            let bv = clamp((px.y - (b_center.y - bh)) / max(2.0 * bh, 1.0), 0.0, 1.0);
            let b_inset = max(-d_b / s, 0.0);
            var b_rgb = vec3<f32>(0.0);
            var b_alpha = 0.88;
            if (badge_mode == 1) {
                let top_c = vec3<f32>(0.150, 0.152, 0.186);
                let bot_c = vec3<f32>(0.095, 0.096, 0.122);
                b_rgb = mix(top_c, bot_c, bv);
                b_alpha = 0.86 * ba;
            } else {
                // Option C: Tighter deeper pushed smoked-Obsidian chip
                let top_c = vec3<f32>(0.105, 0.107, 0.136);
                let bot_c = vec3<f32>(0.068, 0.070, 0.092);
                b_rgb = mix(top_c, bot_c, bv);
                b_alpha = 0.90 * ba;
            }
            b_rgb += vec3<f32>(0.016, 0.018, 0.026) * lift_t + vec3<f32>(0.032, 0.035, 0.048) * chip_ptr_glow - vec3<f32>(0.012, 0.012, 0.015) * press_t;
            let b_recess = exp(-max(b_inset - 1.0, 0.0) / 2.0) * smoothstep(0.0, 1.1, b_inset);
            b_rgb *= (1.0 - 0.15 * b_recess * (1.0 - bv));
            if (is_urgent) {
                b_rgb = mix(b_rgb, vec3<f32>(1.0, 0.576, 0.537), 0.08 * (1.0 - bv));
            }
            var b_px = over_premul(vec4<f32>(b_rgb * b_alpha, b_alpha), out);

            // Subtle top specular lip inside chip
            let b_spec = (exp(-b_inset / 1.2) * smoothstep(0.42, 0.0, bv) * 0.055
                        + exp(-b_inset / 1.2) * smoothstep(0.68, 1.0, bv) * 0.025)
                        * (1.0 + 0.45 * lift_t + 0.75 * chip_ptr_glow) * ba;
            b_px = over_premul(vec4<f32>(vec3<f32>(0.94, 0.95, 1.0) * b_spec, b_spec), b_px);

            // Hair-thin #eef0ff rim on the badge (illuminates cleanly in sync with parent card & cursor proximity)
            let b_rim = 1.0 - smoothstep(0.0, 0.62 * s, abs(d_b + 0.32 * s));
            if (b_rim > 0.001) {
                let rim_base = select(0.17, 0.155, badge_mode == 3) + 0.085 * lift_t + 0.16 * chip_ptr_glow;
                let b_ra = clamp(rim_base * mix(1.18, 0.72, bv) * b_rim * ba, 0.0, 0.48);
                var b_rc = vec3<f32>(0.94, 0.95, 1.00);
                if (is_urgent) {
                    b_rc = mix(b_rc, vec3<f32>(1.0, 0.576, 0.537), 0.45);
                }
                b_px = over_premul(vec4<f32>(b_rc * b_ra, b_ra), b_px);
            }
            out = mix(out, b_px, b_cov);
        }
    }

    return out;
}

// ── Pass 3: Foreground Overlay Composite (text + icons composited last) ──────

@group(0) @binding(0) var t_overlay: texture_2d<f32>;
@group(0) @binding(1) var s_overlay: sampler;

@fragment
fn fs_overlay(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(t_overlay, s_overlay, in.uv);
}
