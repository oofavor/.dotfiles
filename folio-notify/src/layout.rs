use crate::model::MAX_DECKS;

/// Front card nominal logical dimensions (DESIGN.md).
pub const CARD_W: f32 = 376.0;
pub const CARD_H: f32 = 68.0;
pub const FRONT_RADIUS: f32 = 20.0;

/// Rear card dimensions, radii, vertical offsets, and opacity multipliers.
pub const REAR_SPECS: [(f32, f32, f32, f32); 2] = [
    // (width_delta, radius, y_offset, opacity_mul)
    (24.0, 18.0, 9.0, 0.78),  // width 352
    (48.0, 16.0, 18.0, 0.56), // width 328
];

/// Visual style for the front card's app icon + name identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BadgeStyle {
    /// No straddling badge and unbroken top border (used on fanned/hidden hover states).
    None = 0,
    /// Option A: Straddling rounded Obsidian pill/capsule centered on the top border.
    Pill = 1,
    /// Option B: Unified Folio folder tab smoothly merged into the card SDF silhouette.
    FolderTab = 2,
    /// Option C: Tighter, deeper smoked-Obsidian label chip pinned on the top border.
    Chip = 3,
}

/// Straddling app identity metrics in front-card-local logical coordinates.
pub const ICON_X: f32 = 20.0;
pub const ICON_Y: f32 = -13.0;
pub const ICON_SIZE: f32 = 18.0;
pub const APP_NAME_X: f32 = 44.0;
pub const APP_NAME_CY: f32 = 0.0;
pub const RIM_CUTOUT_PAD: f32 = 4.0;

/// Content row metrics in front-card-local logical coordinates.
pub const TEXT_X: f32 = 16.0;
pub const RIGHT_INSET: f32 = 16.0;
pub const TITLE_CY: f32 = 28.0;
pub const BODY_CY: f32 = 48.0;
pub const SINGLE_LINE_CY: f32 = 38.0;
pub const COUNT_GAP: f32 = 10.0;

/// Typography sizes in logical px.
pub const FONT_APP_PX: f32 = 12.0;
pub const FONT_TITLE_PX: f32 = 14.0;
pub const FONT_BODY_PX: f32 = 14.0;
pub const FONT_COUNT_PX: f32 = 12.0;

/// Minimum vertical spacing between painted decks (including lower rear lips and next icon).
pub const MIN_DECK_GAP: f32 = 12.0;
/// Preferred deck spacing giving clean visual breathing room.
pub const DECK_GAP: f32 = 14.0;

/// Extra transparent padding around the rendered stack for drop shadows, protruding icon, and AA.
/// Top and right pads match Folio's 18 px minimum screen inset so layer-shell margins stay >= 0
/// while placing the chip top at exact `top_inset` and card right edge at exact `right_inset`.
pub const SURFACE_PAD_LEFT: f32 = 24.0;
pub const SURFACE_PAD_RIGHT: f32 = 18.0;
pub const SURFACE_PAD_TOP: f32 = 18.0;
pub const SURFACE_PAD_BOTTOM: f32 = 30.0;

/// Proximity margin (logical px) around a hovered group so staying near the cards or crossing
/// inter-card gaps keeps the group focused without flickering.
pub const HOVER_PROXIMITY_MARGIN: f32 = 14.0;
/// Grace delay (ms) after the pointer exits the proximity box before collapsing the group.
pub const HOVER_LEAVE_GRACE_MS: u64 = 180;

/// Folio default top-right bar clearances (matching Theme.qml / NotificationPopup.qml).
pub const DEFAULT_SIDE_INSET: f32 = 18.0;
pub const DEFAULT_TOP_INSET_BAR_VISIBLE: f32 = 42.0; // barTotal (36) + 6
pub const DEFAULT_TOP_INSET_BAR_HIDDEN: f32 = 18.0;

#[derive(Clone, Copy, Debug)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub fn snap_edges(self, scale: f32) -> Self {
        let s = scale.max(0.5);
        let x0 = (self.x * s).round() / s;
        let y0 = (self.y * s).round() / s;
        let x1 = ((self.x + self.w) * s).round() / s;
        let y1 = ((self.y + self.h) * s).round() / s;
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(1.0 / s),
            h: (y1 - y0).max(1.0 / s),
        }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CardLayout {
    pub rect: LogicalRect,
    pub radius: f32,
    pub opacity: f32,
    /// 0 = front, 1 = rear 1, 2 = rear 2
    pub depth: u8,
}

#[derive(Clone, Debug)]
pub struct DeckLayout {
    pub front: CardLayout,
    /// Rear cards ordered back-to-front (deepest first).
    pub rears: Vec<CardLayout>,
    /// Lowest painted y of the card shapes (excluding soft shadow).
    pub painted_bottom: f32,
    /// Highest painted y (the top of the protruding 24×24 icon at front.y - 12).
    pub painted_top: f32,
}

#[derive(Clone, Debug)]
pub struct StackLayout {
    pub card_w: f32,
    pub max_decks: usize,
    pub decks: Vec<DeckLayout>,
    /// Total logical surface bounds including transparent shadow/AA padding.
    pub surface_w: f32,
    pub surface_h: f32,
    /// Origin offset inside the surface where the first deck's front card top-left sits.
    pub origin_x: f32,
    pub origin_y: f32,
}

/// Compute effective front card width and deck limit for a given output viewport and insets.
pub fn viewport_limits(
    output_w: f32,
    output_h: f32,
    top_inset: f32,
    side_inset: f32,
) -> (f32, usize) {
    let avail_w = (output_w - 2.0 * side_inset).max(240.0);
    let card_w = CARD_W.min(avail_w);

    // Worst-case painted height of one full 3+ deck: 12 (icon top) + 68 (front) + 14 (rear 2) = 94.
    let worst_deck_h = (-ICON_Y) + CARD_H + REAR_SPECS[1].2;
    let avail_h = (output_h - top_inset - side_inset).max(worst_deck_h);
    let mut fit = 1usize;
    for n in 2..=MAX_DECKS {
        let needed = (n as f32) * worst_deck_h + ((n - 1) as f32) * DECK_GAP;
        if needed <= avail_h {
            fit = n;
        }
    }
    (card_w, fit)
}

/// Lay out a slice of deck rear-layer counts (0, 1, or 2) inside a transparent padded surface.
pub fn layout_decks(rear_counts: &[usize], card_w: f32, scale: f32) -> StackLayout {
    let origin_x = SURFACE_PAD_LEFT;
    let origin_y = SURFACE_PAD_TOP + (-ICON_Y); // highest painted pixel sits at SURFACE_PAD_TOP

    let mut decks = Vec::with_capacity(rear_counts.len());
    let mut cursor_top_painted = SURFACE_PAD_TOP;

    for &rear_n in rear_counts {
        let front_y = cursor_top_painted + (-ICON_Y);
        let front_rect = LogicalRect {
            x: origin_x,
            y: front_y,
            w: card_w,
            h: CARD_H,
        }
        .snap_edges(scale);

        let front = CardLayout {
            rect: front_rect,
            radius: FRONT_RADIUS,
            opacity: 1.0,
            depth: 0,
        };

        let clamped_rears = rear_n.min(2);
        let mut rears = Vec::with_capacity(clamped_rears);
        // Back to front: depth 2 first, then depth 1.
        for depth_idx in (0..clamped_rears).rev() {
            let (w_delta, radius, y_off, opacity) = REAR_SPECS[depth_idx];
            let rw = (card_w - w_delta).max(180.0);
            let rx = origin_x + (card_w - rw) * 0.5;
            let ry = front_y + y_off;
            rears.push(CardLayout {
                rect: LogicalRect {
                    x: rx,
                    y: ry,
                    w: rw,
                    h: CARD_H,
                }
                .snap_edges(scale),
                radius,
                opacity,
                depth: (depth_idx + 1) as u8,
            });
        }

        let lip_extend = if clamped_rears == 0 {
            0.0
        } else {
            REAR_SPECS[clamped_rears - 1].2
        };
        let painted_top = front_y + ICON_Y;
        let painted_bottom = front_y + CARD_H + lip_extend;

        decks.push(DeckLayout {
            front,
            rears,
            painted_bottom,
            painted_top,
        });

        cursor_top_painted = painted_bottom + DECK_GAP;
    }

    let last_bottom = decks
        .last()
        .map(|d| d.painted_bottom)
        .unwrap_or(origin_y + CARD_H);
    let surface_w = (SURFACE_PAD_LEFT + card_w + SURFACE_PAD_RIGHT).ceil();
    let surface_h = (last_bottom + SURFACE_PAD_BOTTOM).ceil();

    StackLayout {
        card_w,
        max_decks: MAX_DECKS,
        decks,
        surface_w,
        surface_h,
        origin_x,
        origin_y,
    }
}

/// Compute the continuous pointer-proximity hit box for a grouped notification deck.
///
/// When `expanded` is true, this covers the parent card, its straddling identity chip,
/// all fanned-out child cards, every inter-card gap between them, AND a surrounding
/// `HOVER_PROXIMITY_MARGIN` (14 px) halo so hovering near the group or moving between
/// parent and child cards keeps the group continuously focused.
pub fn hover_proximity_rect(
    origin_x: f32,
    origin_y: f32,
    card_w: f32,
    rear_count: usize,
    expanded: bool,
) -> LogicalRect {
    let clamped_rears = rear_count.min(2);
    let top = origin_y + ICON_Y;
    let bottom = if expanded {
        match clamped_rears {
            0 => origin_y + CARD_H,
            1 => origin_y + CARD_H + crate::motion::HOVER_PEEK_GAP + crate::motion::CHILD_1_H,
            _ => {
                origin_y
                    + CARD_H
                    + crate::motion::HOVER_PEEK_GAP
                    + crate::motion::CHILD_1_H
                    + crate::motion::HOVER_PEEK_GAP
                    + crate::motion::CHILD_2_H
            }
        }
    } else if clamped_rears == 0 {
        origin_y + CARD_H
    } else {
        origin_y + CARD_H + REAR_SPECS[clamped_rears - 1].2
    };

    let m = HOVER_PROXIMITY_MARGIN;
    LogicalRect {
        x: origin_x - m,
        y: top - m,
        w: card_w + 2.0 * m,
        h: (bottom - top) + 2.0 * m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rear_geometry_matches_design_spec() {
        let stack = layout_decks(&[2], CARD_W, 1.0);
        let d = &stack.decks[0];
        assert_eq!(d.front.rect.w, 376.0);
        assert_eq!(d.front.rect.h, 68.0);
        assert_eq!(d.front.radius, 20.0);
        // Back to front: rears[0] is depth 2 (328, r=16, +18), rears[1] is depth 1 (352, r=18, +9)
        assert_eq!(d.rears.len(), 2);
        assert_eq!(d.rears[0].rect.w, 328.0);
        assert_eq!(d.rears[0].radius, 16.0);
        assert_eq!(d.rears[0].rect.y - d.front.rect.y, 18.0);
        assert_eq!(d.rears[1].rect.w, 352.0);
        assert_eq!(d.rears[1].radius, 18.0);
        assert_eq!(d.rears[1].rect.y - d.front.rect.y, 9.0);
    }

    #[test]
    fn deck_gap_respects_12px_minimum_including_lips_and_protruding_icons() {
        let stack = layout_decks(&[2, 1, 0], CARD_W, 1.0);
        for w in stack.decks.windows(2) {
            let gap = w[1].painted_top - w[0].painted_bottom;
            assert!(
                gap >= MIN_DECK_GAP,
                "gap between deck painted bottom and next icon top was {gap} < {MIN_DECK_GAP}"
            );
        }
    }

    #[test]
    fn small_viewports_clamp_safely() {
        let (w800, cap800) = viewport_limits(800.0, 600.0, 42.0, 18.0);
        assert_eq!(w800, 376.0);
        assert_eq!(cap800, 3);

        let (w360, cap360) = viewport_limits(360.0, 220.0, 42.0, 18.0);
        assert!(w360 <= 324.0);
        assert_eq!(cap360, 1);
    }

    #[test]
    fn hover_proximity_bridges_gaps_and_near_edges() {
        let r = hover_proximity_rect(28.0, 40.0, CARD_W, 2, true);
        // Gap between parent (bottom 108) and child 1 (top 114) stays inside focus box.
        assert!(r.contains(200.0, 111.0));
        // Gap between child 1 (bottom 170) and child 2 (top 176) stays inside focus box.
        assert!(r.contains(200.0, 173.0));
        // Hovering 10 px outside the left or bottom edge still keeps group focused.
        assert!(r.contains(18.0, 140.0));
        assert!(r.contains(200.0, 240.0));
        // Far away outside proximity margin releases focus.
        assert!(!r.contains(200.0, 270.0));
    }
}
