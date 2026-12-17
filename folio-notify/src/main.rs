use folio_notify::layout::{
    BadgeStyle, CARD_H, CARD_W, FRONT_RADIUS, REAR_SPECS, SURFACE_PAD_LEFT, SURFACE_PAD_TOP,
    layout_decks,
};
use folio_notify::model::{Notice, Urgency};
use folio_notify::motion::{
    AnimatedCardPose, arrival_pose, hover_peek_poses, stack_transition_poses,
};
use folio_notify::renderer::{
    AnimatedDeckSpec, BackdropKind, DeckSpec, GlassRenderer, compose_grid_png, sample_region_rgb,
    save_gif, save_png, wcag_contrast,
};
use folio_notify::text::{IdentityPlacement, Rgba8};
use std::env;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn telegram_alice(id: u32, body: &str) -> Notice {
    Notice {
        id,
        sequence: id as u64,
        app_id: "org.telegram.desktop".into(),
        app_label: "Telegram".into(),
        icon_key: Some("telegram".into()),
        thread_hint: Some("chat-alice".into()),
        summary: "Alice".into(),
        body: body.into(),
        urgency: Urgency::Normal,
    }
}

fn telegram_bob(id: u32, body: &str) -> Notice {
    Notice {
        id,
        sequence: id as u64,
        app_id: "org.telegram.desktop".into(),
        app_label: "Telegram".into(),
        icon_key: Some("telegram".into()),
        thread_hint: Some("chat-bob".into()),
        summary: "Bob".into(),
        body: body.into(),
        urgency: Urgency::Normal,
    }
}

fn render_milestone1_pack(out_dir: &Path) -> Result<(), String> {
    let t_cold = Instant::now();
    let mut renderer = GlassRenderer::new()?;
    let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

    println!("GPU adapter: {}", renderer.describe_adapter());
    println!(
        "Fonts: sans='{}', mono='{}'",
        renderer.text.sans_family(),
        renderer.text.mono_family()
    );
    println!("Cold init: {:.2} ms", cold_ms);

    // ── 1. Three reference states (1, 2, 3+ messages) at native 1x and HiDPI 2x ──
    let state1 = vec![DeckSpec {
        front: telegram_alice(1, "Are you coming tonight?"),
        count: 1,
    }];
    let state2 = vec![DeckSpec {
        front: telegram_alice(2, "We're leaving in an hour."),
        count: 2,
    }];
    let state3 = vec![DeckSpec {
        front: telegram_alice(5, "Let me know when you're ready."),
        count: 5,
    }];

    for (tag, backdrop) in [
        ("dark", BackdropKind::FolioMonoDark),
        ("paper", BackdropKind::FolioPaperLight),
        ("white", BackdropKind::PureWhite),
        ("transparent", BackdropKind::Transparent),
    ] {
        // Render at 2x (laptop eDP-1 native scale) AND 1x (external HDMI-A-1 native scale).
        for (scale_tag, scale) in [("2x", 2.0_f32), ("1x", 1.0_f32)] {
            if tag == "transparent" && scale_tag == "1x" {
                continue;
            }
            let f1 = renderer.render_decks(&state1, CARD_W, scale, backdrop)?;
            let f2 = renderer.render_decks(&state2, CARD_W, scale, backdrop)?;
            let f3 = renderer.render_decks(&state3, CARD_W, scale, backdrop)?;

            if scale_tag == "2x" {
                save_png(
                    &out_dir.join(format!("ref_1msg_{tag}_2x.png")),
                    f1.width,
                    f1.height,
                    &f1.rgba,
                )?;
                save_png(
                    &out_dir.join(format!("ref_2msg_{tag}_2x.png")),
                    f2.width,
                    f2.height,
                    &f2.rgba,
                )?;
                save_png(
                    &out_dir.join(format!("ref_3plus_{tag}_2x.png")),
                    f3.width,
                    f3.height,
                    &f3.rgba,
                )?;
                println!(
                    "  [{tag:11} 2x] 1msg ({}x{}): text={:.2}ms gpu={:.2}ms | 2msg: gpu={:.2}ms | 3+: gpu={:.2}ms",
                    f1.width, f1.height, f1.text_ms, f1.gpu_ms, f2.gpu_ms, f3.gpu_ms
                );
            }

            // Combined vertical reference sheet of the 3 states (1, 2, 3+) for clean side-by-side review.
            if tag != "transparent" {
                let pad = (16.0 * scale) as u32;
                let max_w = f1.width.max(f2.width).max(f3.width);
                let total_h = f1.height + f2.height + f3.height + pad * 2;
                let sheet_bg = match backdrop {
                    BackdropKind::FolioMonoDark => [18, 18, 22, 255],
                    BackdropKind::FolioPaperLight => [242, 239, 232, 255],
                    BackdropKind::PureWhite => [255, 255, 255, 255],
                    _ => [0, 0, 0, 0],
                };
                compose_grid_png(
                    &out_dir.join(format!("sheet_3states_{tag}_{scale_tag}.png")),
                    &[
                        (&f1, 0, 0),
                        (&f2, 0, f1.height + pad),
                        (&f3, 0, f1.height + f2.height + pad * 2),
                    ],
                    max_w,
                    total_h,
                    sheet_bg,
                )?;
            }
        }
    }

    // ── 2. Independent chats together (Alice 3+ & Bob 1 in Telegram + Signal/Calendar) ──
    let multi_chats = vec![
        DeckSpec {
            front: telegram_alice(12, "Let me know when you're ready."),
            count: 5,
        },
        DeckSpec {
            front: telegram_bob(13, "Pushed the review fixes to main — looks clean."),
            count: 2,
        },
        DeckSpec {
            front: Notice {
                id: 14,
                sequence: 14,
                app_id: "signal-desktop".into(),
                app_label: "Signal".into(),
                icon_key: Some("signal-desktop".into()),
                thread_hint: Some("maya".into()),
                summary: "Maya".into(),
                body: "Boarding group B, see you at the gate ✈️".into(),
                urgency: Urgency::Normal,
            },
            count: 1,
        },
    ];
    for (tag, backdrop) in [
        ("dark", BackdropKind::FolioMonoDark),
        ("paper", BackdropKind::FolioPaperLight),
        ("rich", BackdropKind::RichEditorial),
    ] {
        let fm = renderer.render_decks(&multi_chats, CARD_W, 2.0, backdrop)?;
        save_png(
            &out_dir.join(format!("multi_decks_{tag}_2x.png")),
            fm.width,
            fm.height,
            &fm.rgba,
        )?;
        println!(
            "  [multi {tag:5} 2x] ({}x{}): text={:.2}ms gpu={:.2}ms",
            fm.width, fm.height, fm.text_ms, fm.gpu_ms
        );
    }

    // ── 3. Edge cases showcase: Urgent + Monogram fallback + Single-line dedup + Long elision + RTL/Emoji ──
    let edge_cases = vec![
        DeckSpec {
            front: Notice {
                id: 21,
                sequence: 21,
                app_id: "com.folio.battery".into(),
                app_label: "Power".into(),
                icon_key: None, // forces monogram fallback
                thread_hint: Some("battery-low".into()),
                summary: "Battery critically low (5%)".into(),
                body: "Connect charger soon to avoid suspend.".into(),
                urgency: Urgency::Critical,
            },
            count: 1,
        },
        DeckSpec {
            front: Notice {
                id: 22,
                sequence: 22,
                app_id: "discord".into(),
                app_label: "Discord".into(),
                icon_key: Some("discord".into()),
                thread_hint: Some("long-thread".into()),
                summary: "Design Systems & Typography Guild — Weekly Critique".into(),
                body: "<b>Check</b> the updated <i>Obsidian</i> spacing &amp; grapheme elision 🚀✨ with long trailing words that must elide cleanly".into(),
                urgency: Urgency::Normal,
            },
            count: 14,
        },
        DeckSpec {
            front: Notice {
                id: 23,
                sequence: 23,
                app_id: "org.telegram.desktop".into(),
                app_label: "Telegram".into(),
                icon_key: Some("telegram".into()),
                thread_hint: Some("rtl-single".into()),
                summary: "Telegram".into(), // equals app name -> single vertically-centered line!
                body: "مرحبا! هل أنت جاهز لاجتماع المساء؟".into(),
                urgency: Urgency::Normal,
            },
            count: 2,
        },
    ];
    for (tag, backdrop) in [
        ("dark", BackdropKind::FolioMonoDark),
        ("white", BackdropKind::PureWhite),
    ] {
        let fe = renderer.render_decks(&edge_cases, CARD_W, 2.0, backdrop)?;
        save_png(
            &out_dir.join(format!("edge_cases_{tag}_2x.png")),
            fe.width,
            fe.height,
            &fe.rgba,
        )?;
    }

    // ── 4. Contrast measurement on pure white & Paper backdrops (card interior + straddling feather) ──
    // Render a blank-text card (just glass + feather) over Pure White to inspect the exact background
    // pixels behind the title, body, and protruding upper half of the app name.
    let probe_notice = Notice {
        id: 99,
        sequence: 99,
        app_id: "org.telegram.desktop".into(),
        app_label: "Telegram".into(),
        icon_key: None,
        thread_hint: None,
        summary: "".into(),
        body: "".into(),
        urgency: Urgency::Normal,
    };
    let probe_layout = layout_decks(&[2], CARD_W, 2.0);
    // Measure card interior background luminance on Pure White using a frame with only the glass drawn
    // (sampled inside the clear right half of the card interior).
    let white_card = renderer.render_decks(
        &[DeckSpec {
            front: telegram_alice(100, "Short"),
            count: 1,
        }],
        CARD_W,
        2.0,
        BackdropKind::PureWhite,
    )?;
    let fx_px = (probe_layout.decks[0].front.rect.x * 2.0) as u32;
    let fy_px = (probe_layout.decks[0].front.rect.y * 2.0) as u32;
    // Sample interior background away from text (x = front + 240..320, y = front + 20..52).
    let interior_rgb = sample_region_rgb(
        &white_card,
        fx_px + 480,
        fy_px + 40,
        fx_px + 640,
        fy_px + 104,
    );
    // Sample feather background just above card top behind app name (using an empty-label probe? No,
    // sample a blank region right between "Telegram" glyphs or render glass-only by alpha=0).
    let empty_text_probe = renderer.render_animated(
        &[AnimatedDeckSpec {
            front: probe_notice,
            count: 1,
            origin_x: SURFACE_PAD_LEFT,
            origin_y: SURFACE_PAD_TOP + 13.0,
            card_w: CARD_W,
            poses: vec![AnimatedCardPose {
                width_delta: 0.0,
                height: 68.0,
                radius: 20.0,
                y_offset: 0.0,
                scale: 1.0,
                opacity: 1.0,
                depth: 0,
                ..Default::default()
            }],
            badge: BadgeStyle::Chip,
            placement: IdentityPlacement::Straddling,
            badge_alpha: 1.0,
            rear_notices: Vec::new(),
        }],
        probe_layout.surface_w,
        probe_layout.surface_h,
        2.0,
        BackdropKind::PureWhite,
    )?;
    // Upper half of app label sits inside the Chip badge at y = front_y - 4..-1, x = front_x + 50..90 (logical).
    let feather_rgb = sample_region_rgb(
        &empty_text_probe,
        fx_px + 104,
        fy_px.saturating_sub(8),
        fx_px + 170,
        fy_px.saturating_sub(2),
    );
    let title_cr = wcag_contrast([255, 255, 255], interior_rgb);
    let body_cr = wcag_contrast([239, 239, 242], interior_rgb);
    let count_cr = wcag_contrast([194, 185, 245], interior_rgb);
    let app_upper_cr = wcag_contrast([245, 245, 250], feather_rgb);
    println!(
        "Contrast on pure #ffffff backdrop:\n  interior bg={:?} -> title={:.2}:1, body={:.2}:1, count={:.2}:1\n  badge bg={:?} -> app_name={:.2}:1",
        interior_rgb, title_cr, body_cr, count_cr, feather_rgb, app_upper_cr
    );

    // ── 5. Stacking-motion animated GIF preview (0 -> 1 -> 2 -> 3 messages) + keyframe strip ──
    render_motion_preview(&mut renderer, out_dir)?;

    Ok(())
}

fn render_motion_preview(renderer: &mut GlassRenderer, out_dir: &Path) -> Result<(), String> {
    let scale = 1.5_f32;
    let layout = layout_decks(&[2], CARD_W, scale);
    let ox = layout.decks[0].front.rect.x;
    let oy = layout.decks[0].front.rect.y;
    let sw = layout.surface_w;
    let sh = layout.surface_h;

    let mut gif_frames: Vec<(Vec<u8>, u16)> = Vec::new();
    let mut keyframes = Vec::new();

    let m1 = telegram_alice(1, "Are you coming tonight?");
    let m2 = telegram_alice(2, "We're leaving in an hour.");
    let m3 = telegram_alice(3, "Let me know when you're ready.");

    // Helper to render one frame of the motion timeline.
    let mut push_frame = |front: &Notice,
                          count: usize,
                          poses: Vec<AnimatedCardPose>,
                          delay_cs: u16,
                          capture_keyframe: bool|
     -> Result<(), String> {
        let frame = renderer.render_animated(
            &[AnimatedDeckSpec {
                front: front.clone(),
                count,
                origin_x: ox,
                origin_y: oy,
                card_w: CARD_W,
                poses,
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            }],
            sw,
            sh,
            scale,
            BackdropKind::FolioMonoDark,
        )?;
        if capture_keyframe {
            keyframes.push(frame.rgba.clone());
        }
        gif_frames.push((frame.rgba, delay_cs));
        Ok(())
    };

    // Phase A: Arrival of message 1 (180 ms across 10 steps, then hold 650 ms).
    for i in 0..=9 {
        let t = i as f32 / 9.0;
        let pose = arrival_pose(t, false);
        push_frame(&m1, 1, vec![pose], if i == 9 { 65 } else { 2 }, i == 9)?;
    }

    // Phase B: Message 2 arrives (220 ms pushdown across 12 steps, then hold 650 ms).
    for i in 0..=11 {
        let t = i as f32 / 11.0;
        let poses = stack_transition_poses(0, 1, t, false);
        push_frame(
            &m2,
            2,
            poses,
            if i == 11 { 65 } else { 2 },
            i == 4 || i == 11,
        )?;
    }

    // Phase C: Message 3 arrives (220 ms pushdown across 12 steps, then hold 950 ms).
    for i in 0..=11 {
        let t = i as f32 / 11.0;
        let poses = stack_transition_poses(1, 2, t, false);
        push_frame(
            &m3,
            3,
            poses,
            if i == 11 { 95 } else { 2 },
            i == 4 || i == 11,
        )?;
    }

    let w_px = (sw * scale).round() as u32;
    let h_px = (sh * scale).round() as u32;
    let gif_path = out_dir.join("motion_stacking.gif");
    save_gif(&gif_path, w_px, h_px, &gif_frames)?;
    println!(
        "  [motion GIF] {} ({}x{}, {} frames)",
        gif_path.display(),
        w_px,
        h_px,
        gif_frames.len()
    );

    if keyframes.len() == 5 {
        let pad = 12u32;
        let out_h = h_px * 5 + pad * 4;
        let mut strip = vec![0u8; (w_px * out_h * 4) as usize];
        for px in strip.as_chunks_mut::<4>().0 {
            *px = [18, 18, 22, 255];
        }
        for (idx, kf) in keyframes.iter().enumerate() {
            let oy_px = idx as u32 * (h_px + pad);
            for y in 0..h_px {
                let si = (y * w_px * 4) as usize;
                let di = ((oy_px + y) * w_px * 4) as usize;
                strip[di..di + (w_px * 4) as usize]
                    .copy_from_slice(&kf[si..si + (w_px * 4) as usize]);
            }
        }
        save_png(
            &out_dir.join("motion_keyframes_strip.png"),
            w_px,
            out_h,
            &strip,
        )?;
    }

    Ok(())
}

fn stacked_poses(rear_count: usize, front_h: f32) -> Vec<AnimatedCardPose> {
    let mut poses = Vec::with_capacity(rear_count + 1);
    for depth_idx in (0..rear_count.min(2)).rev() {
        let (w_delta, radius, y_off, opacity) = REAR_SPECS[depth_idx];
        poses.push(AnimatedCardPose {
            width_delta: w_delta,
            height: CARD_H,
            radius,
            y_offset: (front_h - CARD_H) + y_off,
            scale: 1.0,
            opacity,
            depth: (depth_idx + 1) as u8,
            ..Default::default()
        });
    }
    poses.push(AnimatedCardPose {
        width_delta: 0.0,
        height: front_h,
        radius: FRONT_RADIUS,
        y_offset: 0.0,
        scale: 1.0,
        opacity: 1.0,
        depth: 0,
        ..Default::default()
    });
    poses
}

/// Generate final Milestone 1 design review assets:
/// 1. 1 / 2 / 3+ layer progression with locked Chip C, razor-thin borders, pushed macOS glass, faded +9/+18 px layers.
/// 2. Resting vs Hovered-Peek 2x stills showing retained top Telegram chip + 2 smaller child notifications underneath.
/// 3. Smooth animation GIFs: arrival -> stacking -> hover peek (retained parent chip + smaller children) -> collapse.
fn render_explore_pack(out_dir: &Path) -> Result<(), String> {
    let mut renderer = GlassRenderer::new()?;
    let scale = 2.0_f32;
    let alice_m3 = telegram_alice(5, "Let me know when you're ready.");
    let alice_m2 = telegram_alice(4, "We're leaving in an hour.");
    let alice_m1 = telegram_alice(3, "Are you coming tonight?");

    // ── 1. 1 / 2 / 3+ layer progression (dark, rich wallpaper, pure white) ──
    for (tag, backdrop, cap_col) in [
        (
            "dark",
            BackdropKind::FolioMonoDark,
            Rgba8(215, 215, 228, 220),
        ),
        (
            "rich",
            BackdropKind::RichEditorial,
            Rgba8(238, 236, 248, 235),
        ),
        ("white", BackdropKind::PureWhite, Rgba8(48, 48, 58, 230)),
    ] {
        let ox = 28.0_f32;
        let sw = ox + CARD_W + 28.0;
        let y1 = 44.0;
        let y2 = y1 + 124.0;
        let y3 = y2 + 134.0;
        let sh = y3 + CARD_H + 18.0 + 34.0;

        let decks = vec![
            AnimatedDeckSpec {
                front: alice_m1.clone(),
                count: 1,
                origin_x: ox,
                origin_y: y1,
                card_w: CARD_W,
                poses: stacked_poses(0, CARD_H),
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: alice_m2.clone(),
                count: 2,
                origin_x: ox,
                origin_y: y2,
                card_w: CARD_W,
                poses: stacked_poses(1, CARD_H),
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: alice_m3.clone(),
                count: 5,
                origin_x: ox,
                origin_y: y3,
                card_w: CARD_W,
                poses: stacked_poses(2, CARD_H),
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
        ];
        let captions = [
            ("1 message", ox, y1 - 26.0, cap_col),
            ("2 messages (+9 px faded rear lip)", ox, y2 - 26.0, cap_col),
            (
                "3+ messages (+9 / +18 px faded rear lips)",
                ox,
                y3 - 26.0,
                cap_col,
            ),
        ];
        let frame = renderer.render_animated_labeled(&decks, sw, sh, scale, backdrop, &captions)?;
        save_png(
            &out_dir.join(format!("final_layers_123_{tag}_2x.png")),
            frame.width,
            frame.height,
            &frame.rgba,
        )?;
    }

    // ── 2. Resting vs Hovered-Peek 2x stills (retained parent Telegram chip + 2 smaller child cards) ──
    for (tag, backdrop, cap_col) in [
        (
            "dark",
            BackdropKind::FolioMonoDark,
            Rgba8(215, 215, 228, 220),
        ),
        (
            "rich",
            BackdropKind::RichEditorial,
            Rgba8(238, 236, 248, 235),
        ),
        ("white", BackdropKind::PureWhite, Rgba8(48, 48, 58, 230)),
    ] {
        let ox = 28.0_f32;
        let sw = ox + CARD_W + 28.0;
        let y_rest = 46.0;
        let y_hover = y_rest + CARD_H + 18.0 + 58.0;
        // Expanded height: 68 (parent) + 6 + 56 (child 1) + 6 + 54 (child 2) = 190 px
        let sh = y_hover + 190.0 + 34.0;
        let hp_open = hover_peek_poses(2, 1.0, false);

        let decks = vec![
            AnimatedDeckSpec {
                front: alice_m3.clone(),
                count: 5,
                origin_x: ox,
                origin_y: y_rest,
                card_w: CARD_W,
                poses: stacked_poses(2, CARD_H),
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: alice_m3.clone(),
                count: 5,
                origin_x: ox,
                origin_y: y_hover,
                card_w: CARD_W,
                poses: hp_open.poses,
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: hp_open.badge_alpha,
                rear_notices: vec![
                    (alice_m2.clone(), hp_open.rear_text_alphas[0]),
                    (alice_m1.clone(), hp_open.rear_text_alphas[1]),
                ],
            },
        ];
        let captions = [
            (
                "Resting stack (Chip C, thinner borders)",
                ox,
                y_rest - 26.0,
                cap_col,
            ),
            (
                "Hovered peek (parent retains Telegram + 2 smaller child cards)",
                ox,
                y_hover - 26.0,
                cap_col,
            ),
        ];
        let frame = renderer.render_animated_labeled(&decks, sw, sh, scale, backdrop, &captions)?;
        save_png(
            &out_dir.join(format!("final_hover_peek_{tag}_2x.png")),
            frame.width,
            frame.height,
            &frame.rgba,
        )?;
    }

    // ── 3. Full Animation GIFs: 0 -> 1 -> 2 -> 3 stacking + Hover Peek (retained chip + smaller children) -> Collapse ──
    let gif_scale = 1.5_f32;
    let ox = 28.0_f32;
    let oy = 38.0_f32;
    let sw = ox + CARD_W + 28.0;
    // Fits parent (68) + gap (6) + child 1 (56) + gap (6) + child 2 (54) = 190 px + bottom shadow pad
    let sh = oy + 190.0 + 34.0;
    let w_px = (sw * gif_scale).round() as u32;
    let h_px = (sh * gif_scale).round() as u32;

    for (tag, backdrop) in [
        ("dark", BackdropKind::FolioMonoDark),
        ("rich", BackdropKind::RichEditorial),
    ] {
        let mut gif_frames: Vec<(Vec<u8>, u16)> = Vec::new();

        // Phase 1: Message 1 arrives (180 ms, 9 frames, hold 550 ms)
        for i in 0..=8 {
            let t = i as f32 / 8.0;
            let pose = arrival_pose(t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m1.clone(),
                    count: 1,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses: vec![pose],
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: 1.0,
                    rear_notices: Vec::new(),
                }],
                sw,
                sh,
                gif_scale,
                backdrop,
            )?;
            gif_frames.push((f.rgba, if i == 8 { 55 } else { 2 }));
        }

        // Phase 2: Message 2 arrives & pushes Message 1 to rear 1 (+9 px)
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            let poses = stack_transition_poses(0, 1, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m2.clone(),
                    count: 2,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: 1.0,
                    rear_notices: Vec::new(),
                }],
                sw,
                sh,
                gif_scale,
                backdrop,
            )?;
            gif_frames.push((f.rgba, if i == 10 { 55 } else { 2 }));
        }

        // Phase 3: Message 3 arrives & pushes to 3-card stack (+9 / +18 px)
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            let poses = stack_transition_poses(1, 2, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m3.clone(),
                    count: 3,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: 1.0,
                    rear_notices: Vec::new(),
                }],
                sw,
                sh,
                gif_scale,
                backdrop,
            )?;
            gif_frames.push((f.rgba, if i == 10 { 75 } else { 2 }));
        }

        // Phase 4: Hover enters -> parent keeps Telegram chip & 2 smaller child cards fan out!
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let hp = hover_peek_poses(2, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m3.clone(),
                    count: 3,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses: hp.poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: hp.badge_alpha,
                    rear_notices: vec![
                        (alice_m2.clone(), hp.rear_text_alphas[0]),
                        (alice_m1.clone(), hp.rear_text_alphas[1]),
                    ],
                }],
                sw,
                sh,
                gif_scale,
                backdrop,
            )?;
            gif_frames.push((f.rgba, if i == 12 { 130 } else { 2 }));
        }

        // Phase 5: Hover leaves -> smoothly tucks back into faded stack!
        for i in 1..=11 {
            let t = 1.0 - (i as f32 / 11.0);
            let hp = hover_peek_poses(2, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m3.clone(),
                    count: 3,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses: hp.poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: hp.badge_alpha,
                    rear_notices: vec![
                        (alice_m2.clone(), hp.rear_text_alphas[0]),
                        (alice_m1.clone(), hp.rear_text_alphas[1]),
                    ],
                }],
                sw,
                sh,
                gif_scale,
                backdrop,
            )?;
            gif_frames.push((f.rgba, if i == 11 { 95 } else { 2 }));
        }

        let gif_path = out_dir.join(format!("anim_full_lifecycle_{tag}.gif"));
        save_gif(&gif_path, w_px, h_px, &gif_frames)?;
        println!(
            "  [lifecycle GIF {tag}] {} ({}x{}, {} frames)",
            gif_path.display(),
            w_px,
            h_px,
            gif_frames.len()
        );
    }

    // ── 4. Hover-peek loop GIF on pure white backdrop ──
    {
        let mut gif_frames: Vec<(Vec<u8>, u16)> = Vec::new();
        for i in 0..=12 {
            let t = i as f32 / 12.0;
            let hp = hover_peek_poses(2, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m3.clone(),
                    count: 5,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses: hp.poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: hp.badge_alpha,
                    rear_notices: vec![
                        (alice_m2.clone(), hp.rear_text_alphas[0]),
                        (alice_m1.clone(), hp.rear_text_alphas[1]),
                    ],
                }],
                sw,
                sh,
                gif_scale,
                BackdropKind::PureWhite,
            )?;
            let delay = if i == 0 {
                70
            } else if i == 12 {
                125
            } else {
                2
            };
            gif_frames.push((f.rgba, delay));
        }
        for i in 1..=11 {
            let t = 1.0 - (i as f32 / 11.0);
            let hp = hover_peek_poses(2, t, false);
            let f = renderer.render_animated(
                &[AnimatedDeckSpec {
                    front: alice_m3.clone(),
                    count: 5,
                    origin_x: ox,
                    origin_y: oy,
                    card_w: CARD_W,
                    poses: hp.poses,
                    badge: BadgeStyle::Chip,
                    placement: IdentityPlacement::Straddling,
                    badge_alpha: hp.badge_alpha,
                    rear_notices: vec![
                        (alice_m2.clone(), hp.rear_text_alphas[0]),
                        (alice_m1.clone(), hp.rear_text_alphas[1]),
                    ],
                }],
                sw,
                sh,
                gif_scale,
                BackdropKind::PureWhite,
            )?;
            gif_frames.push((f.rgba, if i == 11 { 75 } else { 2 }));
        }
        let gif_path = out_dir.join("anim_hover_peek_white.gif");
        save_gif(&gif_path, w_px, h_px, &gif_frames)?;
        println!(
            "  [hover GIF white] {} ({}x{}, {} frames)",
            gif_path.display(),
            w_px,
            h_px,
            gif_frames.len()
        );
    }

    println!(
        "Rendered final Milestone 1 sheets & animation GIFs to {}",
        out_dir.display()
    );
    Ok(())
}

fn run_daemon_cli(args: &[String]) -> Result<(), String> {
    let mut socket_path = folio_notify::protocol::default_socket_path();
    let mut trace = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" if i + 1 < args.len() => {
                socket_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--trace" => {
                trace = true;
                i += 1;
            }
            other => {
                return Err(format!("unknown daemon argument '{other}'"));
            }
        }
    }

    let stats = folio_notify::wayland::run_daemon(folio_notify::wayland::DaemonConfig {
        socket_path,
        exit_after_ms: None,
        trace,
    })?;
    if trace {
        eprintln!("[folio-notify] daemon exited cleanly: {stats:?}");
    }
    Ok(())
}

/// Isolated end-to-end Milestone 2 verification: runs a private mock Unix bridge server against
/// the live `run_daemon` Wayland layer-shell client (designed to run inside an isolated Wayland
/// compositor + private `dbus-run-session`, never touching the user's running notification service).
fn run_verify_isolated() -> Result<(), String> {
    use folio_notify::protocol::{ClientMsg, PROTOCOL_VERSION, ShellMsg};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::thread;
    use std::time::Duration;

    let tmp_dir = env::temp_dir().join(format!("folio-notify-m2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&tmp_dir, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    let sock_path = tmp_dir.join("bridge.sock");

    let listener = UnixListener::bind(&sock_path).map_err(|e| e.to_string())?;
    let saw_hello = Arc::new(AtomicBool::new(false));
    let saw_hello_srv = Arc::clone(&saw_hello);

    let srv = thread::spawn(move || -> Result<(), String> {
        let (mut stream, _) = listener.accept().map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let hello: ClientMsg = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
        if hello
            != (ClientMsg::Hello {
                v: PROTOCOL_VERSION,
                ready: true,
            })
        {
            return Err(format!("unexpected hello: {hello:?}"));
        }
        saw_hello_srv.store(true, Ordering::SeqCst);

        let send = |s: &mut std::os::unix::net::UnixStream, msg: &ShellMsg| -> Result<(), String> {
            let mut b = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
            b.push(b'\n');
            s.write_all(&b).map_err(|e| e.to_string())?;
            s.flush().map_err(|e| e.to_string())
        };

        // 1. Unsuppress epoch 1
        send(
            &mut stream,
            &ShellMsg::State {
                v: 1,
                epoch: 1,
                suppressed: false,
                focused_output: None,
                top_inset: 42.0,
                right_inset: 18.0,
                reduced_motion: false,
            },
        )?;
        // 2. Arrival + stacking burst (Alice 1 -> 2 -> 3)
        for (seq, id, body) in [
            (1u64, 101u32, "Are you coming tonight?"),
            (2, 102, "We're leaving in an hour."),
            (3, 103, "Let me know when you're ready."),
        ] {
            send(
                &mut stream,
                &ShellMsg::Upsert {
                    epoch: 1,
                    seq,
                    id,
                    app_id: "org.telegram.desktop".into(),
                    app_label: "Telegram".into(),
                    icon_key: Some("telegram".into()),
                    thread_hint: Some("chat-alice".into()),
                    summary: "Alice".into(),
                    body: body.into(),
                    urgency: Urgency::Normal,
                },
            )?;
            thread::sleep(Duration::from_millis(260));
        }

        // 3. Independent deck (Bob) + Remove Alice top item
        send(
            &mut stream,
            &ShellMsg::Upsert {
                epoch: 1,
                seq: 4,
                id: 201,
                app_id: "org.telegram.desktop".into(),
                app_label: "Telegram".into(),
                icon_key: Some("telegram".into()),
                thread_hint: Some("chat-bob".into()),
                summary: "Bob".into(),
                body: "Pushed the review fixes to main.".into(),
                urgency: Urgency::Normal,
            },
        )?;
        thread::sleep(Duration::from_millis(250));
        send(
            &mut stream,
            &ShellMsg::Remove {
                epoch: 1,
                seq: 5,
                id: 103,
            },
        )?;
        thread::sleep(Duration::from_millis(220));

        // 4. Instant suppression (epoch 2) -> must unmap immediately & ignore critical arrival!
        send(
            &mut stream,
            &ShellMsg::State {
                v: 1,
                epoch: 2,
                suppressed: true,
                focused_output: None,
                top_inset: 42.0,
                right_inset: 18.0,
                reduced_motion: false,
            },
        )?;
        thread::sleep(Duration::from_millis(120));
        send(
            &mut stream,
            &ShellMsg::Upsert {
                epoch: 2,
                seq: 1,
                id: 301,
                app_id: "com.folio.battery".into(),
                app_label: "Power".into(),
                icon_key: None,
                thread_hint: None,
                summary: "Suppressed Critical".into(),
                body: "Must never appear while suppressed".into(),
                urgency: Urgency::Critical,
            },
        )?;
        thread::sleep(Duration::from_millis(150));

        // 5. Unsuppress epoch 3 + urgent alert -> maps cleanly, then disconnect unmaps!
        send(
            &mut stream,
            &ShellMsg::State {
                v: 1,
                epoch: 3,
                suppressed: false,
                focused_output: None,
                top_inset: 42.0,
                right_inset: 18.0,
                reduced_motion: true,
            },
        )?;
        send(
            &mut stream,
            &ShellMsg::Upsert {
                epoch: 3,
                seq: 1,
                id: 401,
                app_id: "com.folio.battery".into(),
                app_label: "Power".into(),
                icon_key: None,
                thread_hint: Some("battery".into()),
                summary: "Battery critically low (5%)".into(),
                body: "Connect charger soon.".into(),
                urgency: Urgency::Critical,
            },
        )?;
        thread::sleep(Duration::from_millis(600));
        drop(stream); // Disconnect -> must unmap immediately!
        Ok(())
    });

    let stats = folio_notify::wayland::run_daemon(folio_notify::wayland::DaemonConfig {
        socket_path: sock_path.clone(),
        exit_after_ms: Some(2_700),
        trace: true,
    })?;

    srv.join()
        .map_err(|_| "mock bridge thread panicked".to_string())??;
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let rss_kb = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .map(|l| l.trim().to_string())
        })
        .unwrap_or_else(|| "VmRSS: unknown".into());

    println!("Isolated Wayland verification summary:");
    println!("  hello_verified: {}", saw_hello.load(Ordering::SeqCst));
    println!("  cold_init_ms: {:.2}", stats.cold_init_ms);
    println!(
        "  first_frame_ms: {}",
        stats
            .first_frame_ms
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "none".into())
    );
    println!(
        "  frames_rendered: {} (avg={:.2}ms, max={:.2}ms)",
        stats.frames_rendered, stats.avg_render_ms, stats.max_render_ms
    );
    println!("  maps: {} | unmaps: {}", stats.maps, stats.unmaps);
    println!(
        "  scale: {:.2} | frac_scale_proto: {} | blur_capable: {}",
        stats.last_scale, stats.fractional_scale_supported, stats.blur_supported
    );
    println!("  outputs: {:?}", stats.output_names);
    println!("  memory: {rss_kb}");

    if !saw_hello.load(Ordering::SeqCst) {
        return Err("bridge never received ready hello".into());
    }
    if stats.maps < 2 || stats.unmaps < 2 || stats.frames_rendered == 0 {
        return Err(format!(
            "expected >=2 maps/unmaps and >0 rendered frames, got {stats:?}"
        ));
    }
    Ok(())
}

fn render_hover_preview(out_dir: &Path) -> Result<(), String> {
    use folio_notify::protocol::ShellMsg;
    use folio_notify::state::{BTN_LEFT, OverlayState};

    let mut renderer = GlassRenderer::new()?;
    let scale = 2.0_f32;

    let alice_m1 = telegram_alice(1, "Are you coming tonight?");
    let alice_m2 = telegram_alice(2, "We're leaving in an hour.");
    let alice_m3 = telegram_alice(3, "Let me know when you're ready.");
    let maya = Notice {
        id: 10,
        sequence: 10,
        app_id: "signal-desktop".into(),
        app_label: "Signal".into(),
        icon_key: Some("signal-desktop".into()),
        thread_hint: Some("maya".into()),
        summary: "Maya".into(),
        body: "Boarding group B, see you at the gate".into(),
        urgency: Urgency::Normal,
    };

    // 1. 2x comparison sheet: Resting vs Hovered vs Pressed + Fanned Child 1 Hovered
    for (tag, backdrop, cap_col) in [
        (
            "dark",
            BackdropKind::FolioMonoDark,
            Rgba8(215, 215, 228, 220),
        ),
        ("white", BackdropKind::PureWhite, Rgba8(48, 48, 58, 230)),
    ] {
        let ox = 28.0_f32;
        let sw = ox + CARD_W + 28.0;
        let y_rest = 46.0;
        let y_hov = y_rest + CARD_H + 50.0;
        let y_press = y_hov + CARD_H + 50.0;
        let y_fan = y_press + CARD_H + 54.0;
        let sh = y_fan + 190.0 + 34.0;

        let mut hp_child1 = hover_peek_poses(2, 1.0, false);
        for p in &mut hp_child1.poses {
            if p.depth == 1 {
                p.hover_t = 1.0;
                p.pointer_u = 0.62;
                p.pointer_v = 0.48;
                p.scale = 1.016;
                p.y_offset -= 1.0;
                p.opacity = 1.0;
            }
        }

        let decks = vec![
            AnimatedDeckSpec {
                front: maya.clone(),
                count: 1,
                origin_x: ox,
                origin_y: y_rest,
                card_w: CARD_W,
                poses: vec![AnimatedCardPose::default()],
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: maya.clone(),
                count: 1,
                origin_x: ox,
                origin_y: y_hov,
                card_w: CARD_W,
                poses: vec![AnimatedCardPose {
                    scale: 1.012,
                    y_offset: -1.5,
                    hover_t: 1.0,
                    pointer_u: 0.34,
                    pointer_v: 0.42,
                    ..Default::default()
                }],
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: maya.clone(),
                count: 1,
                origin_x: ox,
                origin_y: y_press,
                card_w: CARD_W,
                poses: vec![AnimatedCardPose {
                    scale: 0.984,
                    y_offset: 1.0,
                    hover_t: 1.0,
                    press_t: 1.0,
                    pointer_u: 0.50,
                    pointer_v: 0.50,
                    ..Default::default()
                }],
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices: Vec::new(),
            },
            AnimatedDeckSpec {
                front: alice_m3.clone(),
                count: 5,
                origin_x: ox,
                origin_y: y_fan,
                card_w: CARD_W,
                poses: hp_child1.poses,
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: hp_child1.badge_alpha,
                rear_notices: vec![
                    (alice_m2.clone(), hp_child1.rear_text_alphas[0]),
                    (alice_m1.clone(), hp_child1.rear_text_alphas[1]),
                ],
            },
        ];
        let captions = [
            ("Single card — Resting", ox, y_rest - 26.0, cap_col),
            (
                "Single card — Hovered (lift + liquid-glass sheen + rim catchlight)",
                ox,
                y_hov - 26.0,
                cap_col,
            ),
            (
                "Single card — Pressed (0.984 push-in + tight shadow)",
                ox,
                y_press - 26.0,
                cap_col,
            ),
            (
                "Grouped stack — Child 1 individually hovered",
                ox,
                y_fan - 26.0,
                cap_col,
            ),
        ];
        let frame = renderer.render_animated_labeled(&decks, sw, sh, scale, backdrop, &captions)?;
        save_png(
            &out_dir.join(format!("hover_states_{tag}_2x.png")),
            frame.width,
            frame.height,
            &frame.rgba,
        )?;
        if tag == "white" {
            // Measure hovered card interior contrast on Pure White over open glass near the sheen.
            let bg = sample_region_rgb(
                &frame,
                ((ox + 260.0) * scale) as u32,
                ((y_hov + 20.0) * scale) as u32,
                ((ox + 330.0) * scale) as u32,
                ((y_hov + 34.0) * scale) as u32,
            );
            let title_cr = wcag_contrast([0xff, 0xff, 0xff], bg);
            let body_cr = wcag_contrast([0xef, 0xef, 0xf2], bg);
            println!(
                "Hovered Pure-White contrast (bg={bg:?}): title={title_cr:.2}:1 body={body_cr:.2}:1"
            );
        }
    }

    // 2. Looping animation GIF driven directly by OverlayState (real live physics!):
    //    Single card hover sweep + click press -> grouped stack staggered fan-out -> child 1 -> child 2 -> collapse
    let mut st = OverlayState::new();
    st.apply_shell_msg(
        ShellMsg::State {
            v: 1,
            epoch: 1,
            suppressed: false,
            focused_output: Some("eDP-1".into()),
            top_inset: 42.0,
            right_inset: 18.0,
            reduced_motion: false,
        },
        0,
    );
    st.apply_shell_msg(
        ShellMsg::Upsert {
            epoch: 1,
            seq: 1,
            id: 1,
            app_id: alice_m1.app_id.clone(),
            app_label: alice_m1.app_label.clone(),
            icon_key: alice_m1.icon_key.clone(),
            thread_hint: alice_m1.thread_hint.clone(),
            summary: alice_m1.summary.clone(),
            body: alice_m1.body.clone(),
            urgency: Urgency::Normal,
        },
        0,
    );
    st.apply_shell_msg(
        ShellMsg::Upsert {
            epoch: 1,
            seq: 2,
            id: 2,
            app_id: alice_m2.app_id.clone(),
            app_label: alice_m2.app_label.clone(),
            icon_key: alice_m2.icon_key.clone(),
            thread_hint: alice_m2.thread_hint.clone(),
            summary: alice_m2.summary.clone(),
            body: alice_m2.body.clone(),
            urgency: Urgency::Normal,
        },
        20,
    );
    st.apply_shell_msg(
        ShellMsg::Upsert {
            epoch: 1,
            seq: 3,
            id: 3,
            app_id: alice_m3.app_id.clone(),
            app_label: alice_m3.app_label.clone(),
            icon_key: alice_m3.icon_key.clone(),
            thread_hint: alice_m3.thread_hint.clone(),
            summary: alice_m3.summary.clone(),
            body: alice_m3.body.clone(),
            urgency: Urgency::Normal,
        },
        40,
    );
    st.apply_shell_msg(
        ShellMsg::Upsert {
            epoch: 1,
            seq: 4,
            id: 10,
            app_id: maya.app_id.clone(),
            app_label: maya.app_label.clone(),
            icon_key: maya.icon_key.clone(),
            thread_hint: maya.thread_hint.clone(),
            summary: maya.summary.clone(),
            body: maya.body.clone(),
            urgency: Urgency::Normal,
        },
        60,
    );
    // Let initial arrival settle cleanly.
    for t in (100..=360).step_by(20) {
        st.tick(t);
        let _ = st.compute_live_layout(CARD_W, 1.0, t);
    }

    let init_layout = st.compute_live_layout(CARD_W, 1.0, 380);
    let gif_w = init_layout.surface_w;
    let gif_h = init_layout.surface_h;
    let maya_rect = init_layout
        .hit_cards
        .iter()
        .find(|c| c.notice_id == 10)
        .unwrap()
        .rect;
    let alice_rect = init_layout
        .hit_cards
        .iter()
        .find(|c| c.notice_id == 3)
        .unwrap()
        .rect;

    let mut gif_frames: Vec<(Vec<u8>, u16)> = Vec::new();
    let step_ms = 25u64;
    let mut now = 400u64;
    let mut record = |st: &mut OverlayState, now: u64, delay_cs: u16| -> Result<(), String> {
        st.tick(now);
        let layout = st.compute_live_layout(CARD_W, 1.0, now);
        let f = renderer.render_animated(
            &layout.decks,
            gif_w,
            gif_h,
            1.0,
            BackdropKind::FolioMonoDark,
        )?;
        gif_frames.push((f.rgba, delay_cs));
        Ok(())
    };

    // Pause briefly at rest.
    record(&mut st, now, 35)?;
    // Sweep pointer smoothly across single card (Maya) -> lift + moving liquid-glass sheen.
    for i in 0..22 {
        now += step_ms;
        let u = 0.14 + 0.72 * (i as f32 / 21.0);
        st.on_pointer_motion(maya_rect.x + maya_rect.w * u, maya_rect.y + 38.0, now);
        record(&mut st, now, 3)?;
    }
    // Press & release Maya.
    now += step_ms;
    let _ = st.on_pointer_button(BTN_LEFT, true, now);
    for _ in 0..6 {
        now += step_ms;
        record(&mut st, now, 3)?;
    }
    now += step_ms;
    let _ = st.on_pointer_button(BTN_LEFT, false, now);
    for _ in 0..6 {
        now += step_ms;
        record(&mut st, now, 3)?;
    }

    // Move onto grouped deck (Alice) -> staggered child fan-out!
    now += step_ms;
    st.on_pointer_motion(alice_rect.x + 120.0, alice_rect.y + 38.0, now);
    for _ in 0..14 {
        now += step_ms;
        record(&mut st, now, 3)?;
    }

    // Glide down onto Child 1, hold, then Child 2, hold!
    let open_layout = st.compute_live_layout(CARD_W, 1.0, now);
    let c1 = open_layout
        .hit_cards
        .iter()
        .find(|c| c.notice_id == 2 && c.depth == 1)
        .unwrap()
        .rect;
    let c2 = open_layout
        .hit_cards
        .iter()
        .find(|c| c.notice_id == 1 && c.depth == 2)
        .unwrap()
        .rect;

    for i in 0..14 {
        now += step_ms;
        let u = 0.22 + 0.56 * (i as f32 / 13.0);
        st.on_pointer_motion(c1.x + c1.w * u, c1.y + c1.h * 0.5, now);
        record(&mut st, now, 3)?;
    }
    for i in 0..14 {
        now += step_ms;
        let u = 0.75 - 0.52 * (i as f32 / 13.0);
        st.on_pointer_motion(c2.x + c2.w * u, c2.y + c2.h * 0.5, now);
        record(&mut st, now, 3)?;
    }

    // Leave -> child highlight releases immediately, then stack tucks smoothly back after grace.
    now += step_ms;
    st.on_pointer_leave(now);
    for _ in 0..24 {
        now += step_ms;
        record(&mut st, now, 3)?;
    }
    record(&mut st, now + 50, 40)?;

    save_gif(
        &out_dir.join("hover_polish_dark.gif"),
        gif_w.round() as u32,
        gif_h.round() as u32,
        &gif_frames,
    )?;
    println!(
        "Wrote hover preview pack ({} GIF frames, {}x{}) to {}",
        gif_frames.len(),
        gif_w.round() as u32,
        gif_h.round() as u32,
        out_dir.display()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let out_dir = args
        .get(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("previews"));

    match args.get(1).map(String::as_str) {
        Some("preview") | None => {
            if let Err(e) = render_milestone1_pack(&out_dir) {
                eprintln!("folio-notify preview error: {e}");
                std::process::exit(1);
            }
        }
        Some("explore") => {
            if let Err(e) = render_explore_pack(&out_dir) {
                eprintln!("folio-notify explore error: {e}");
                std::process::exit(1);
            }
        }
        Some("hover-preview") => {
            if let Err(e) = render_hover_preview(&out_dir) {
                eprintln!("folio-notify hover-preview error: {e}");
                std::process::exit(1);
            }
        }
        Some("daemon") => {
            if let Err(e) = run_daemon_cli(&args[2..]) {
                eprintln!("folio-notify daemon error: {e}");
                std::process::exit(1);
            }
        }
        Some("verify-isolated") => {
            if let Err(e) = run_verify_isolated() {
                eprintln!("folio-notify verify-isolated error: {e}");
                std::process::exit(1);
            }
        }
        Some(other) => {
            eprintln!(
                "Unknown command '{other}'. Usage: folio-notify [preview|explore|hover-preview|daemon|verify-isolated]"
            );
            std::process::exit(2);
        }
    }
}
