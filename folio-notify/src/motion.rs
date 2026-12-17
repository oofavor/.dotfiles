use crate::layout::{CARD_H, FRONT_RADIUS, REAR_SPECS};

/// Arrival animation duration (ms): 0.98 -> 1.0 scale and 4 px downward settle.
pub const ARRIVAL_DURATION_MS: f32 = 200.0;
/// Same-conversation stacking pushdown duration (ms): previous card recedes, newest settles in front.
pub const STACK_DURATION_MS: f32 = 220.0;
/// Smooth exit animation duration (ms) for local expiry / right-click hide (shorter than enter).
pub const EXIT_DURATION_MS: f32 = 150.0;

/// Hover peek fan-out open duration (ms): smooth zero-bounce reveal of up to 2 previous notifications.
pub const HOVER_PEEK_DURATION_MS: f32 = 240.0;
/// Hover peek close duration (ms): slightly snappier tuck-in when pointer leaves proximity.
pub const HOVER_PEEK_CLOSE_MS: f32 = 190.0;

/// Critically-damped exponential time constants (ms) for smooth retargetable interaction polish.
pub const HOVER_ENTER_TAU_MS: f32 = 38.0;
pub const HOVER_LEAVE_TAU_MS: f32 = 48.0;
pub const PRESS_TAU_MS: f32 = 24.0;
pub const DECK_Y_TAU_MS: f32 = 36.0;
pub const POINTER_UV_TAU_MS: f32 = 18.0;

/// Monotonic, critically-damped-like ease-out with zero overshoot (no bounce).
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Frame-rate-independent, zero-overshoot exponential approach that snaps cleanly once within `eps`
/// so stationary animations always terminate with zero idle redraws.
#[inline]
pub fn exp_approach(current: f32, target: f32, dt_ms: f32, tau_ms: f32, eps: f32) -> (f32, bool) {
    let diff = target - current;
    if diff.abs() <= eps {
        if current != target {
            (target, true)
        } else {
            (target, false)
        }
    } else if dt_ms <= 0.0 {
        (current, true)
    } else {
        let factor = 1.0 - (-dt_ms / tau_ms.max(1.0)).exp();
        let next = current + diff * factor;
        if (target - next).abs() <= eps {
            (target, true)
        } else {
            (next, true)
        }
    }
}

/// Evaluate staggered ease factors `(child1_e, child2_e)` for a hover-peek progress `peek_t`.
/// Opening leads with Child 1 while Child 2 cascades ~24 ms behind; closing tucks Child 2 first.
#[inline]
pub fn hover_peek_stagger(peek_t: f32, reduced_motion: bool) -> (f32, f32) {
    if reduced_motion {
        let v = if peek_t >= 0.5 { 1.0 } else { 0.0 };
        return (v, v);
    }
    let e1 = ease_out_quint((peek_t / 0.88).clamp(0.0, 1.0));
    let e2 = ease_out_quint(((peek_t - 0.10) / 0.90).clamp(0.0, 1.0));
    (e1, e2)
}

/// Animated pose of a single glass card slot during arrival, stacking, hover, press, or exit.
#[derive(Clone, Copy, Debug)]
pub struct AnimatedCardPose {
    /// Width delta relative to `card_w` (0 for front, 24 for rear 1, 48 for rear 2).
    pub width_delta: f32,
    pub height: f32,
    pub radius: f32,
    /// Horizontal magnetic parallax offset relative to centered slot `x`.
    pub x_offset: f32,
    /// Vertical offset relative to resting front card `y`.
    pub y_offset: f32,
    /// Uniform scale around card center.
    pub scale: f32,
    /// Opacity multiplier (1.0 front, 0.78 rear 1, 0.56 rear 2).
    pub opacity: f32,
    /// Depth index (0 = front, 1 = rear 1, 2 = rear 2).
    pub depth: u8,
    /// Per-card eased hover intensity `[0.0, 1.0]` for glass elevation, rim shimmer & sheen.
    pub hover_t: f32,
    /// Per-card eased press intensity `[0.0, 1.0]` for tactile click depression.
    pub press_t: f32,
    /// Pointer X normalized to this card's bounds `[0.0, 1.0]`.
    pub pointer_u: f32,
    /// Pointer Y normalized to this card's bounds `[0.0, 1.0]`.
    pub pointer_v: f32,
}

impl Default for AnimatedCardPose {
    fn default() -> Self {
        Self {
            width_delta: 0.0,
            height: CARD_H,
            radius: FRONT_RADIUS,
            x_offset: 0.0,
            y_offset: 0.0,
            scale: 1.0,
            opacity: 1.0,
            depth: 0,
            hover_t: 0.0,
            press_t: 0.0,
            pointer_u: 0.5,
            pointer_v: 0.35,
        }
    }
}

/// Compute back-to-front card poses for a deck during a stacking transition (t in 0..=1).
///
/// `prev_rear_layers`: rear layer count BEFORE this new message arrived (0, 1, or 2).
/// `next_rear_layers`: rear layer count AFTER this new message arrived (1 or 2).
/// `t`: normalized animation progress in `[0.0, 1.0]` (if `reduced_motion`, pass `1.0`).
pub fn stack_transition_poses(
    prev_rear_layers: usize,
    next_rear_layers: usize,
    t: f32,
    reduced_motion: bool,
) -> Vec<AnimatedCardPose> {
    let e = if reduced_motion {
        1.0
    } else {
        ease_out_quint(t)
    };
    let next_rears = next_rear_layers.min(2);
    let mut poses = Vec::with_capacity(next_rears + 2);

    // If we already had 2 rear layers and a new message pushes the deepest one out:
    // fade out the outgoing 3rd rear card cleanly behind slot 2 (never showing a 4th resting layer).
    if prev_rear_layers >= 2 && next_rears == 2 && e < 0.999 {
        let (w2, r2, y2, o2) = REAR_SPECS[1];
        poses.push(AnimatedCardPose {
            width_delta: lerp(w2, w2 + 12.0, e),
            height: CARD_H,
            radius: lerp(r2, r2 - 1.5, e),
            y_offset: lerp(y2, y2 + 4.0, e),
            scale: 1.0,
            opacity: lerp(o2, 0.0, e),
            depth: 2,
            ..Default::default()
        });
    }

    // Rear slot 2 (receding from slot 1 -> slot 2).
    if next_rears >= 2 {
        let (w1, r1, y1, o1) = REAR_SPECS[0];
        let (w2, r2, y2, o2) = REAR_SPECS[1];
        poses.push(AnimatedCardPose {
            width_delta: lerp(w1, w2, e),
            height: CARD_H,
            radius: lerp(r1, r2, e),
            y_offset: lerp(y1, y2, e),
            scale: 1.0,
            opacity: lerp(o1, o2, e),
            depth: 2,
            ..Default::default()
        });
    }

    // Rear slot 1 (previous front receding from slot 0 -> slot 1).
    if next_rears >= 1 {
        let (w1, r1, y1, o1) = REAR_SPECS[0];
        poses.push(AnimatedCardPose {
            width_delta: lerp(0.0, w1, e),
            height: CARD_H,
            radius: lerp(FRONT_RADIUS, r1, e),
            y_offset: lerp(0.0, y1, e),
            scale: 1.0,
            opacity: lerp(1.0, o1, e),
            depth: 1,
            ..Default::default()
        });
    }

    // New front card: arrives from -4 px upward with 0.98 -> 1.0 scale settle.
    poses.push(AnimatedCardPose {
        width_delta: 0.0,
        height: CARD_H,
        radius: FRONT_RADIUS,
        y_offset: lerp(-4.0, 0.0, e),
        scale: lerp(0.98, 1.0, e),
        opacity: lerp(0.0, 1.0, (e * 1.45).min(1.0)),
        depth: 0,
        ..Default::default()
    });

    poses
}

/// Gap in logical px between parent and smaller child cards during hover peek.
pub const HOVER_PEEK_GAP: f32 = 6.0;
/// Compact dimensions for the 2 fanned-out child cards beneath the 376x68 parent.
pub const CHILD_1_W_DELTA: f32 = 20.0; // 356 px
pub const CHILD_1_H: f32 = 56.0;
pub const CHILD_1_RADIUS: f32 = 16.0;
pub const CHILD_2_W_DELTA: f32 = 32.0; // 344 px
pub const CHILD_2_H: f32 = 54.0;
pub const CHILD_2_RADIUS: f32 = 15.0;

/// Result of evaluating a hover-peek transition at normalized progress `t in [0.0, 1.0]`.
#[derive(Clone, Debug)]
pub struct HoverPeekFrame {
    /// Card poses ordered back-to-front (rear 2 -> rear 1 -> front).
    pub poses: Vec<AnimatedCardPose>,
    /// Opacity of the parent card's straddling identity chip (stays 1.0 so parent retains identity).
    pub badge_alpha: f32,
    /// Text opacity for child 1 (previous notification) and child 2 (2nd previous notification).
    pub rear_text_alphas: [f32; 2],
}

/// Compute smooth back-to-front poses for hovering near/over a stacked group to peek through
/// the last 2 notifications. The top parent card keeps its identity chip and full size while
/// up to 2 smaller child cards fan out cleanly underneath.
/// `t = 0.0` is collapsed resting stack; `t = 1.0` is fully fanned hover peek.
pub fn hover_peek_poses(rear_count: usize, t: f32, reduced_motion: bool) -> HoverPeekFrame {
    let (e1, e2) = hover_peek_stagger(t, reduced_motion);
    let clamped_rears = rear_count.min(2);
    let mut poses = Vec::with_capacity(clamped_rears + 1);

    let child1_y = CARD_H + HOVER_PEEK_GAP;
    let child2_y = child1_y + CHILD_1_H + HOVER_PEEK_GAP;

    if clamped_rears >= 2 {
        let (w2, r2, y2, o2) = REAR_SPECS[1];
        poses.push(AnimatedCardPose {
            width_delta: lerp(w2, CHILD_2_W_DELTA, e2),
            height: lerp(CARD_H, CHILD_2_H, e2),
            radius: lerp(r2, CHILD_2_RADIUS, e2),
            y_offset: lerp(y2, child2_y, e2),
            scale: 1.0,
            opacity: lerp(o2, 0.88, e2),
            depth: 2,
            ..Default::default()
        });
    }

    if clamped_rears >= 1 {
        let (w1, r1, y1, o1) = REAR_SPECS[0];
        poses.push(AnimatedCardPose {
            width_delta: lerp(w1, CHILD_1_W_DELTA, e1),
            height: lerp(CARD_H, CHILD_1_H, e1),
            radius: lerp(r1, CHILD_1_RADIUS, e1),
            y_offset: lerp(y1, child1_y, e1),
            scale: 1.0,
            opacity: lerp(o1, 0.94, e1),
            depth: 1,
            ..Default::default()
        });
    }

    // Parent card stays anchored at y = 0, full 376x68 size, and retains its identity chip.
    poses.push(AnimatedCardPose {
        width_delta: 0.0,
        height: CARD_H,
        radius: FRONT_RADIUS,
        y_offset: 0.0,
        scale: 1.0,
        opacity: 1.0,
        depth: 0,
        ..Default::default()
    });

    // Parent retains its app chip; child cards underneath omit the chip and fade text in cleanly.
    let badge_alpha = 1.0;
    let r1_text = if reduced_motion {
        e1
    } else {
        ((e1 - 0.26) / 0.54).clamp(0.0, 1.0)
    };
    let r2_text = if reduced_motion {
        e2
    } else {
        ((e2 - 0.32) / 0.52).clamp(0.0, 1.0)
    };

    HoverPeekFrame {
        poses,
        badge_alpha,
        rear_text_alphas: [r1_text, r2_text],
    }
}

/// Compute front-card arrival pose for a brand-new 1-message deck (200 ms, 0.98->1.0, 4 px settle).
pub fn arrival_pose(t: f32, reduced_motion: bool) -> AnimatedCardPose {
    let e = if reduced_motion {
        1.0
    } else {
        ease_out_quint(t)
    };
    AnimatedCardPose {
        width_delta: 0.0,
        height: CARD_H,
        radius: FRONT_RADIUS,
        y_offset: lerp(-4.0, 0.0, e),
        scale: lerp(0.98, 1.0, e),
        opacity: lerp(0.0, 1.0, (e * 1.4).min(1.0)),
        depth: 0,
        ..Default::default()
    }
}
