use crate::layout::{
    BadgeStyle, CARD_H, DECK_GAP, DEFAULT_SIDE_INSET, DEFAULT_TOP_INSET_BAR_VISIBLE, FRONT_RADIUS,
    HOVER_LEAVE_GRACE_MS, ICON_Y, LogicalRect, REAR_SPECS, SURFACE_PAD_BOTTOM, SURFACE_PAD_LEFT,
    SURFACE_PAD_RIGHT, SURFACE_PAD_TOP, hover_proximity_rect,
};
use crate::model::{Deck, DeckKey, DeckStore, Notice};
use crate::motion::{
    ARRIVAL_DURATION_MS, AnimatedCardPose, CHILD_1_H, CHILD_1_RADIUS, CHILD_1_W_DELTA, CHILD_2_H,
    CHILD_2_RADIUS, CHILD_2_W_DELTA, DECK_Y_TAU_MS, EXIT_DURATION_MS, HOVER_ENTER_TAU_MS,
    HOVER_LEAVE_TAU_MS, HOVER_PEEK_CLOSE_MS, HOVER_PEEK_DURATION_MS, HOVER_PEEK_GAP,
    POINTER_UV_TAU_MS, PRESS_TAU_MS, STACK_DURATION_MS, arrival_pose, ease_out_quint, exp_approach,
    hover_peek_stagger, lerp, stack_transition_poses,
};
use crate::protocol::{ClientMsg, ShellMsg};
use crate::renderer::AnimatedDeckSpec;
use crate::text::IdentityPlacement;
use std::collections::HashMap;

/// Linux input button codes (evdev `BTN_LEFT`, `BTN_RIGHT`).
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;

const EPS_UNIT: f32 = 0.002;
const EPS_PX: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DeckAnimKind {
    None,
    Arrival {
        start_ms: u64,
    },
    Stack {
        start_ms: u64,
        prev_rears: usize,
        next_rears: usize,
    },
}

#[derive(Clone, Copy, Debug)]
struct DeckMotion {
    kind: DeckAnimKind,
    /// Current normalized hover-peek open progress `[0.0, 1.0]`.
    peek_t: f32,
    /// Target hover-peek progress (`1.0` when hovered with >1 message, `0.0` otherwise).
    peek_target: f32,
    /// Per-card eased hover intensity `[0.0, 1.0]` for depths 0 (front), 1 (child 1), 2 (child 2).
    card_hover: [f32; 3],
    card_hover_target: [f32; 3],
    /// Per-card eased press intensity `[0.0, 1.0]` for depths 0, 1, 2.
    card_press: [f32; 3],
    card_press_target: [f32; 3],
    /// Per-card smoothed local pointer UV `[u, v]` in `[0.0, 1.0]` for glass specular sheen.
    pointer_uv: [[f32; 2]; 3],
    pointer_uv_target: [[f32; 2]; 3],
    /// Smoothly interpolated vertical front-card origin for zero-teleport deck reflow.
    y_current: Option<f32>,
    y_target: Option<f32>,
    /// Last monotonic timestamp (ms) used to advance continuous motion state.
    last_tick_ms: u64,
}

impl DeckMotion {
    fn new_arrival(now_ms: u64, reduced_motion: bool) -> Self {
        Self {
            kind: if reduced_motion {
                DeckAnimKind::None
            } else {
                DeckAnimKind::Arrival { start_ms: now_ms }
            },
            peek_t: 0.0,
            peek_target: 0.0,
            card_hover: [0.0; 3],
            card_hover_target: [0.0; 3],
            card_press: [0.0; 3],
            card_press_target: [0.0; 3],
            pointer_uv: [[0.5, 0.35]; 3],
            pointer_uv_target: [[0.5, 0.35]; 3],
            y_current: None,
            y_target: None,
            last_tick_ms: now_ms,
        }
    }

    /// Reset `last_tick_ms` only when waking from stationary rest so rapid input events mid-motion
    /// never starve `dt` on the next compositor frame.
    fn wake(&mut self, now_ms: u64, reduced_motion: bool) {
        if !self.is_animating(now_ms, reduced_motion) {
            self.last_tick_ms = now_ms;
        }
    }

    fn is_animating(&self, now_ms: u64, reduced_motion: bool) -> bool {
        if reduced_motion {
            return false;
        }
        let kind_active = match self.kind {
            DeckAnimKind::None => false,
            DeckAnimKind::Arrival { start_ms } => {
                (now_ms.saturating_sub(start_ms) as f32) < ARRIVAL_DURATION_MS
            }
            DeckAnimKind::Stack { start_ms, .. } => {
                (now_ms.saturating_sub(start_ms) as f32) < STACK_DURATION_MS
            }
        };
        if kind_active || (self.peek_t - self.peek_target).abs() > EPS_UNIT {
            return true;
        }
        for i in 0..3 {
            if (self.card_hover[i] - self.card_hover_target[i]).abs() > EPS_UNIT
                || (self.card_press[i] - self.card_press_target[i]).abs() > EPS_UNIT
            {
                return true;
            }
            if (self.card_hover[i] > EPS_UNIT || self.card_hover_target[i] > EPS_UNIT)
                && ((self.pointer_uv[i][0] - self.pointer_uv_target[i][0]).abs() > EPS_UNIT
                    || (self.pointer_uv[i][1] - self.pointer_uv_target[i][1]).abs() > EPS_UNIT)
            {
                return true;
            }
        }
        if let (Some(yc), Some(yt)) = (self.y_current, self.y_target)
            && (yc - yt).abs() > EPS_PX
        {
            return true;
        }
        false
    }

    fn advance(&mut self, now_ms: u64, reduced_motion: bool) -> bool {
        let mut changed = false;
        if reduced_motion {
            if self.kind != DeckAnimKind::None {
                self.kind = DeckAnimKind::None;
                changed = true;
            }
            if (self.peek_t - self.peek_target).abs() > 0.0001 {
                self.peek_t = self.peek_target;
                changed = true;
            }
            for i in 0..3 {
                if self.card_hover[i] != self.card_hover_target[i] {
                    self.card_hover[i] = self.card_hover_target[i];
                    changed = true;
                }
                if self.card_press[i] != self.card_press_target[i] {
                    self.card_press[i] = self.card_press_target[i];
                    changed = true;
                }
                if self.pointer_uv[i] != self.pointer_uv_target[i] {
                    self.pointer_uv[i] = self.pointer_uv_target[i];
                    changed = true;
                }
            }
            if let Some(yt) = self.y_target
                && self.y_current != Some(yt)
            {
                self.y_current = Some(yt);
                changed = true;
            }
            self.last_tick_ms = now_ms;
            return changed;
        }

        match self.kind {
            DeckAnimKind::None => {}
            DeckAnimKind::Arrival { start_ms } => {
                if (now_ms.saturating_sub(start_ms) as f32) >= ARRIVAL_DURATION_MS {
                    self.kind = DeckAnimKind::None;
                }
                changed = true;
            }
            DeckAnimKind::Stack { start_ms, .. } => {
                if (now_ms.saturating_sub(start_ms) as f32) >= STACK_DURATION_MS {
                    self.kind = DeckAnimKind::None;
                }
                changed = true;
            }
        }

        let dt = now_ms.saturating_sub(self.last_tick_ms) as f32;
        self.last_tick_ms = now_ms;

        if (self.peek_t - self.peek_target).abs() > EPS_UNIT {
            if dt > 0.0 {
                let dur = if self.peek_t < self.peek_target {
                    HOVER_PEEK_DURATION_MS
                } else {
                    HOVER_PEEK_CLOSE_MS
                };
                let step = dt / dur;
                if self.peek_t < self.peek_target {
                    self.peek_t = (self.peek_t + step).min(self.peek_target);
                } else {
                    self.peek_t = (self.peek_t - step).max(self.peek_target);
                }
                if (self.peek_t - self.peek_target).abs() <= EPS_UNIT {
                    self.peek_t = self.peek_target;
                }
            }
            changed = true;
        } else if self.peek_t != self.peek_target {
            self.peek_t = self.peek_target;
            changed = true;
        }

        for i in 0..3 {
            let h_tau = if self.card_hover[i] < self.card_hover_target[i] {
                HOVER_ENTER_TAU_MS
            } else {
                HOVER_LEAVE_TAU_MS
            };
            let (nh, hc) = exp_approach(
                self.card_hover[i],
                self.card_hover_target[i],
                dt,
                h_tau,
                EPS_UNIT,
            );
            self.card_hover[i] = nh;
            changed |= hc;

            let (np, pc) = exp_approach(
                self.card_press[i],
                self.card_press_target[i],
                dt,
                PRESS_TAU_MS,
                EPS_UNIT,
            );
            self.card_press[i] = np;
            changed |= pc;

            if self.card_hover[i] > EPS_UNIT || self.card_hover_target[i] > EPS_UNIT {
                let (nu, uc) = exp_approach(
                    self.pointer_uv[i][0],
                    self.pointer_uv_target[i][0],
                    dt,
                    POINTER_UV_TAU_MS,
                    EPS_UNIT,
                );
                let (nv, vc) = exp_approach(
                    self.pointer_uv[i][1],
                    self.pointer_uv_target[i][1],
                    dt,
                    POINTER_UV_TAU_MS,
                    EPS_UNIT,
                );
                self.pointer_uv[i] = [nu, nv];
                changed |= uc || vc;
            }
        }

        if let (Some(yc), Some(yt)) = (self.y_current, self.y_target) {
            let (ny, yc_changed) = exp_approach(yc, yt, dt, DECK_Y_TAU_MS, EPS_PX);
            self.y_current = Some(ny);
            changed |= yc_changed;
        }

        changed
    }
}

/// Snapshot of a locally dismissed/expired deck fading cleanly out over `EXIT_DURATION_MS`.
/// Cleared immediately with zero animation on privacy suppression, disconnect, or epoch bump.
#[derive(Clone, Debug)]
struct ExitingDeck {
    front: Notice,
    count: usize,
    origin_y: f32,
    poses: Vec<AnimatedCardPose>,
    rear_notices: Vec<(Notice, f32)>,
    bottom_rel: f32,
    start_ms: u64,
}

/// A single clickable card (front parent or visible fanned child) in surface-local logical coords.
#[derive(Clone, Debug)]
pub struct HitCard {
    pub deck_key: DeckKey,
    pub notice_id: u32,
    pub sequence: u64,
    pub rect: LogicalRect,
    pub depth: u8,
}

/// Snapshot of the pressed pointer target so activation cancels if the visible ID changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PressedTarget {
    deck_key: DeckKey,
    notice_id: u32,
    sequence: u64,
    depth: u8,
    button: u32,
}

/// Complete live layout output for one frame: render specs, hit-test cards, input & blur regions.
#[derive(Clone, Debug)]
pub struct LiveLayout {
    pub surface_w: f32,
    pub surface_h: f32,
    pub card_w: f32,
    pub decks: Vec<AnimatedDeckSpec>,
    /// Clickable card targets ordered front-to-back (checked first-match on click).
    pub hit_cards: Vec<HitCard>,
    /// Per-deck interactive pointer/proximity bounds (key, rect, prox_rect, rear_count) for hover tracking.
    pub deck_zones: Vec<(DeckKey, LogicalRect, LogicalRect, usize)>,
    /// Exact rectangles to include in Wayland `wl_surface::set_input_region`.
    pub input_rects: Vec<LogicalRect>,
    /// Rounded card rects `(rect, radius)` for `ext_background_effect_v1` blur regions.
    pub blur_cards: Vec<(LogicalRect, f32)>,
    /// True only while an animation is actively progressing; false when stationary.
    pub animating: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickOutcome {
    pub changed: bool,
    pub animating: bool,
    /// Nearest monotonic wake timestamp (ms) for expiry or hover-leave grace, if any.
    pub next_wake_ms: Option<u64>,
}

/// Pure, deterministic, fake-clock-testable presentation controller for `folio-notify`.
pub struct OverlayState {
    pub store: DeckStore,
    /// Starts suppressed per ARCHITECTURE.md until shell sends an unsuppressed `State`.
    pub suppressed: bool,
    pub epoch: u64,
    pub has_state: bool,
    pub last_seq: u64,
    pub focused_output: Option<String>,
    pub top_inset: f32,
    pub right_inset: f32,
    pub reduced_motion: bool,

    motions: HashMap<DeckKey, DeckMotion>,
    exiting_decks: Vec<ExitingDeck>,
    hovered_key: Option<DeckKey>,
    hover_leave_at_ms: Option<u64>,
    pointer_pos: Option<(f32, f32)>,
    pressed: Option<PressedTarget>,
    last_layout: Option<LiveLayout>,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayState {
    pub fn new() -> Self {
        Self {
            store: DeckStore::new(),
            suppressed: true,
            epoch: 0,
            has_state: false,
            last_seq: 0,
            focused_output: None,
            top_inset: DEFAULT_TOP_INSET_BAR_VISIBLE,
            right_inset: DEFAULT_SIDE_INSET,
            reduced_motion: false,
            motions: HashMap::new(),
            exiting_decks: Vec::new(),
            hovered_key: None,
            hover_leave_at_ms: None,
            pointer_pos: None,
            pressed: None,
            last_layout: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.suppressed || (self.store.decks.is_empty() && self.exiting_decks.is_empty())
    }

    pub fn hovered_deck(&self) -> Option<&DeckKey> {
        self.hovered_key.as_ref()
    }

    /// True when the pointer is currently positioned directly over a clickable card (for `Shape::Pointer`).
    pub fn is_pointer_over_clickable_card(&self) -> bool {
        if self.suppressed || self.store.decks.is_empty() {
            return false;
        }
        self.pointer_pos
            .and_then(|(x, y)| self.hit_card_at(x, y))
            .is_some()
    }

    /// Update deck capacity based on current output viewport dimensions.
    pub fn set_capacity(&mut self, cap: usize) {
        self.store.set_capacity(cap);
        self.prune_orphans();
    }

    /// Immediately clear all transient presentation state (used on suppression, disconnect, or reset).
    /// Privacy invariant: never animates exiting decks when clearing for suppression/disconnect.
    pub fn clear_all(&mut self) {
        self.store.clear();
        self.motions.clear();
        self.exiting_decks.clear();
        self.hovered_key = None;
        self.hover_leave_at_ms = None;
        self.pressed = None;
        self.last_layout = None;
    }

    /// Handle bridge socket disconnect: drop all previews, cancel pending clicks, suppress until fresh state.
    pub fn on_disconnect(&mut self) {
        self.suppressed = true;
        self.has_state = false;
        self.clear_all();
    }

    /// Apply a validated `ShellMsg` from the Quickshell bridge. Returns `true` if visual state changed.
    pub fn apply_shell_msg(&mut self, msg: ShellMsg, now_ms: u64) -> bool {
        match msg {
            ShellMsg::State {
                v: _,
                epoch,
                suppressed,
                focused_output,
                top_inset,
                right_inset,
                reduced_motion,
            } => {
                // Ignore stale epochs once we have accepted an epoch.
                if self.has_state && epoch < self.epoch {
                    return false;
                }
                let epoch_changed = !self.has_state || epoch > self.epoch;
                if epoch_changed {
                    self.epoch = epoch;
                    self.last_seq = 0;
                    self.has_state = true;
                }

                let mut changed = false;
                if self.focused_output != focused_output {
                    self.focused_output = focused_output;
                    changed = true;
                }
                let clean_top = top_inset.clamp(0.0, 400.0);
                let clean_right = right_inset.clamp(0.0, 400.0);
                if (self.top_inset - clean_top).abs() > 0.25 {
                    self.top_inset = clean_top;
                    changed = true;
                }
                if (self.right_inset - clean_right).abs() > 0.25 {
                    self.right_inset = clean_right;
                    changed = true;
                }
                if self.reduced_motion != reduced_motion {
                    self.reduced_motion = reduced_motion;
                    if reduced_motion {
                        self.exiting_decks.clear();
                        for m in self.motions.values_mut() {
                            m.advance(now_ms, true);
                        }
                    }
                    changed = true;
                }

                if suppressed {
                    let had_visible =
                        !self.store.decks.is_empty() || !self.exiting_decks.is_empty();
                    self.suppressed = true;
                    self.clear_all();
                    return changed || had_visible;
                }

                // Transitioning from suppressed -> unsuppressed or epoch bump starts clean (no replay).
                if self.suppressed || epoch_changed {
                    self.suppressed = false;
                    if epoch_changed {
                        self.clear_all();
                    }
                    changed = true;
                }
                changed
            }
            ShellMsg::Upsert { epoch, seq, .. } => {
                if !self.has_state || self.suppressed || epoch != self.epoch {
                    return false;
                }
                if seq > 0 && seq <= self.last_seq {
                    return false;
                }
                self.last_seq = seq;
                let Some((_, notice)) = msg.into_bounded_notice() else {
                    return false;
                };
                let key = notice.deck_key();
                let prev_deck = self.store.decks.iter().find(|d| d.key == key);
                let prev_rears = prev_deck.map(|d| d.rear_layers()).unwrap_or(0);
                let had_same_id =
                    prev_deck.is_some_and(|d| d.items.iter().any(|n| n.id == notice.id));
                let existed = prev_deck.is_some();

                self.store.upsert(notice, now_ms);
                self.prune_orphans();
                self.validate_pressed_target();

                let next_rears = self
                    .store
                    .decks
                    .iter()
                    .find(|d| d.key == key)
                    .map(|d| d.rear_layers())
                    .unwrap_or(0);

                let entry = self
                    .motions
                    .entry(key.clone())
                    .or_insert_with(|| DeckMotion::new_arrival(now_ms, self.reduced_motion));
                if !self.reduced_motion {
                    if !existed {
                        entry.kind = DeckAnimKind::Arrival { start_ms: now_ms };
                    } else if !had_same_id && next_rears >= 1 {
                        entry.kind = DeckAnimKind::Stack {
                            start_ms: now_ms,
                            prev_rears,
                            next_rears,
                        };
                    }
                }
                // If this deck is currently hovered and just gained a 2nd message, smoothly peek!
                if self.hovered_key.as_ref() == Some(&key) && next_rears >= 1 {
                    entry.wake(now_ms, self.reduced_motion);
                    entry.peek_target = 1.0;
                }
                true
            }
            ShellMsg::Remove { epoch, seq, id } => {
                if !self.has_state || self.suppressed || epoch != self.epoch {
                    return false;
                }
                if seq > 0 && seq <= self.last_seq {
                    return false;
                }
                self.last_seq = seq;

                // Capture any deck that will become empty on removal so it glides smoothly out.
                if !self.reduced_motion {
                    let departing: Vec<DeckKey> = self
                        .store
                        .decks
                        .iter()
                        .filter(|d| d.items.len() == 1 && d.items[0].id == id)
                        .map(|d| d.key.clone())
                        .collect();
                    for k in departing {
                        self.spawn_exiting_deck(&k, now_ms);
                    }
                }

                let changed = self.store.remove_notice(id);
                if changed {
                    self.prune_orphans();
                    self.validate_pressed_target();
                    self.sync_hover_targets(now_ms);
                    self.update_card_hover_targets(now_ms);
                }
                changed
            }
        }
    }

    /// Handle pointer enter / motion in surface-local logical coordinates.
    pub fn on_pointer_motion(&mut self, x: f32, y: f32, now_ms: u64) -> bool {
        self.pointer_pos = Some((x, y));
        if self.suppressed || self.store.decks.is_empty() {
            return false;
        }

        // Determine which deck (if any) the pointer focuses:
        // 1. If a grouped deck is currently hovered and pointer stays inside its continuous proximity rect
        //    (covering parent + fanned children + inter-card gaps + 14 px halo), keep it focused!
        //    For single-card decks (rear_count == 0), require direct card containment so hover
        //    releases crisply the moment the pointer leaves the card!
        let mut target_key: Option<DeckKey> = None;
        if let Some(layout) = &self.last_layout {
            if let Some(cur) = &self.hovered_key
                && let Some((_, direct_rect, prox_rect, rear_count)) =
                    layout.deck_zones.iter().find(|(k, _, _, _)| k == cur)
            {
                let stays = if *rear_count > 0 {
                    prox_rect.contains(x, y)
                } else {
                    direct_rect.contains(x, y)
                };
                if stays {
                    target_key = Some(cur.clone());
                }
            }

            // 2. Otherwise check direct card/chip hit areas first, then grouped proximity halo.
            if target_key.is_none() {
                for (key, direct_rect, _, _) in &layout.deck_zones {
                    if direct_rect.contains(x, y) {
                        target_key = Some(key.clone());
                        break;
                    }
                }
            }
            if target_key.is_none() {
                for (key, _, prox_rect, rear_count) in &layout.deck_zones {
                    if *rear_count > 0 && prox_rect.contains(x, y) {
                        target_key = Some(key.clone());
                        break;
                    }
                }
            }
        }

        let mut changed = false;
        match target_key {
            Some(key) => {
                if self.hover_leave_at_ms.take().is_some() {
                    changed = true;
                }
                if self.hovered_key.as_ref() != Some(&key) {
                    if let Some(old_key) = self.hovered_key.take() {
                        self.set_deck_hovered(&old_key, false, now_ms);
                    }
                    self.hovered_key = Some(key.clone());
                    self.set_deck_hovered(&key, true, now_ms);
                    changed = true;
                }
            }
            None => {
                // Single cards release hover immediately on leave for crisp response; grouped decks
                // keep the 180 ms proximity grace timer so edge grazes don't flicker them shut.
                if let Some(cur) = self.hovered_key.clone() {
                    let has_rears = self
                        .store
                        .decks
                        .iter()
                        .find(|d| d.key == cur)
                        .is_some_and(|d| d.rear_layers() > 0);
                    if has_rears {
                        if self.hover_leave_at_ms.is_none() {
                            self.hover_leave_at_ms =
                                Some(now_ms.saturating_add(HOVER_LEAVE_GRACE_MS));
                            changed = true;
                        }
                    } else {
                        self.hovered_key = None;
                        self.hover_leave_at_ms = None;
                        self.set_deck_hovered(&cur, false, now_ms);
                        changed = true;
                    }
                }
            }
        }

        // Update per-card hover highlight, press containment, and cursor-tracking glass sheen UV.
        if self.update_card_hover_targets(now_ms) {
            changed = true;
        }
        changed
    }

    /// Handle Wayland `wl_pointer::leave`.
    /// Immediately releases per-card hover highlights; keeps the 180 ms grace timer only for grouped stacks.
    pub fn on_pointer_leave(&mut self, now_ms: u64) -> bool {
        self.pointer_pos = None;
        self.pressed = None;
        let mut changed = self.update_card_hover_targets(now_ms);
        if let Some(cur) = self.hovered_key.clone() {
            let has_rears = self
                .store
                .decks
                .iter()
                .find(|d| d.key == cur)
                .is_some_and(|d| d.rear_layers() > 0);
            if has_rears {
                if self.hover_leave_at_ms.is_none() {
                    self.hover_leave_at_ms = Some(now_ms.saturating_add(HOVER_LEAVE_GRACE_MS));
                    changed = true;
                }
            } else {
                self.hovered_key = None;
                self.hover_leave_at_ms = None;
                self.set_deck_hovered(&cur, false, now_ms);
                changed = true;
            }
        }
        changed
    }

    /// Handle pointer button press/release (`BTN_LEFT` = activate, `BTN_RIGHT` = hide deck locally).
    pub fn on_pointer_button(
        &mut self,
        button: u32,
        pressed: bool,
        now_ms: u64,
    ) -> (bool, Option<ClientMsg>) {
        if self.suppressed || self.store.decks.is_empty() {
            self.pressed = None;
            return (false, None);
        }
        let Some((x, y)) = self.pointer_pos else {
            if !pressed {
                self.pressed = None;
                let changed = self.update_card_hover_targets(now_ms);
                return (changed, None);
            }
            return (false, None);
        };

        let hit = self.hit_card_at(x, y).cloned();

        if pressed {
            self.pressed = hit.map(|h| PressedTarget {
                deck_key: h.deck_key,
                notice_id: h.notice_id,
                sequence: h.sequence,
                depth: h.depth,
                button,
            });
            let changed = self.update_card_hover_targets(now_ms);
            return (changed, None);
        }

        // Release: verify matching button and stable target identity!
        let Some(prev) = self.pressed.take() else {
            return (false, None);
        };
        let mut changed = self.update_card_hover_targets(now_ms);
        if prev.button != button {
            return (changed, None);
        }
        let Some(current) = hit else {
            return (changed, None);
        };

        match button {
            BTN_LEFT => {
                // Cancel activation if a different notification moved under the pressed pointer.
                if current.deck_key == prev.deck_key
                    && current.notice_id == prev.notice_id
                    && current.sequence == prev.sequence
                    && self.deck_still_has_notice(
                        &current.deck_key,
                        current.notice_id,
                        current.sequence,
                    )
                {
                    let msg = ClientMsg::Activate {
                        epoch: self.epoch,
                        id: current.notice_id,
                        seq: current.sequence,
                    };
                    (changed, Some(msg))
                } else {
                    (changed, None)
                }
            }
            BTN_RIGHT => {
                if current.deck_key == prev.deck_key {
                    self.spawn_exiting_deck(&current.deck_key, now_ms);
                    let removed = self.store.hide_deck(&current.deck_key);
                    if removed {
                        if self.hovered_key.as_ref() == Some(&current.deck_key) {
                            self.hovered_key = None;
                            self.hover_leave_at_ms = None;
                        }
                        self.prune_orphans();
                        self.sync_hover_targets(now_ms);
                        self.update_card_hover_targets(now_ms);
                        changed = true;
                    }
                    (changed, None)
                } else {
                    (changed, None)
                }
            }
            _ => (changed, None),
        }
    }

    /// Advance timers (hover-leave grace, deck expiry, motion interpolation, exiting decks) at `now_ms`.
    pub fn tick(&mut self, now_ms: u64) -> TickOutcome {
        if self.suppressed {
            return TickOutcome::default();
        }
        let mut changed = false;

        // 1. Resolve hover-leave grace timer if elapsed.
        if let Some(leave_at) = self.hover_leave_at_ms
            && now_ms >= leave_at
        {
            self.hover_leave_at_ms = None;
            if let Some(old_key) = self.hovered_key.take() {
                self.set_deck_hovered(&old_key, false, now_ms);
                changed = true;
            }
        }

        // 2. Snapshot expiring decks into smooth exit animations, then expire from live store.
        if !self.reduced_motion {
            let expired_keys: Vec<DeckKey> = self
                .store
                .decks
                .iter()
                .filter(|d| d.is_expired(now_ms))
                .map(|d| d.key.clone())
                .collect();
            for k in expired_keys {
                self.spawn_exiting_deck(&k, now_ms);
            }
        }
        if self.store.expire(now_ms) {
            self.prune_orphans();
            self.validate_pressed_target();
            self.update_card_hover_targets(now_ms);
            changed = true;
        }

        // 3. Advance per-deck animations.
        let mut animating = false;
        for deck in &self.store.decks {
            if let Some(motion) = self.motions.get_mut(&deck.key) {
                if motion.advance(now_ms, self.reduced_motion) {
                    changed = true;
                }
                if motion.is_animating(now_ms, self.reduced_motion) {
                    animating = true;
                }
            }
        }

        // 4. Advance & prune smooth exiting decks.
        if !self.exiting_decks.is_empty() {
            self.exiting_decks
                .retain(|e| (now_ms.saturating_sub(e.start_ms) as f32) < EXIT_DURATION_MS);
            changed = true;
            if !self.exiting_decks.is_empty() {
                animating = true;
            }
        }

        // 5. Nearest stationary wake deadline (expiry or hover-leave grace).
        let mut next_wake = self.store.next_deadline_ms();
        if let Some(leave_at) = self.hover_leave_at_ms {
            next_wake = Some(next_wake.map_or(leave_at, |d| d.min(leave_at)));
        }

        TickOutcome {
            changed,
            animating,
            next_wake_ms: next_wake,
        }
    }

    /// Compute the complete live frame layout, hit-test geometry, Wayland input regions, and blur regions.
    pub fn compute_live_layout(&mut self, card_w: f32, scale: f32, now_ms: u64) -> LiveLayout {
        let origin_x = SURFACE_PAD_LEFT;
        let mut cursor_top_painted = SURFACE_PAD_TOP;
        let mut resting_cursor = SURFACE_PAD_TOP;
        let mut max_extra_peek: f32 = 0.0;

        let mut specs = Vec::with_capacity(self.store.decks.len() + self.exiting_decks.len());
        let mut hit_cards = Vec::new();
        let mut deck_zones = Vec::with_capacity(self.store.decks.len());
        let mut input_rects = Vec::new();
        let mut blur_cards = Vec::new();
        let mut any_animating = !self.exiting_decks.is_empty();

        // 1. Draw exiting decks behind live decks (fading cleanly out with zero hit-testing).
        let mut max_painted_bottom: f32 = SURFACE_PAD_TOP + (-ICON_Y) + CARD_H;
        for ex in &self.exiting_decks {
            let raw_t =
                ((now_ms.saturating_sub(ex.start_ms) as f32) / EXIT_DURATION_MS).clamp(0.0, 1.0);
            let e = ease_out_quint(raw_t);
            let fade = 1.0 - e;
            if fade <= 0.01 {
                continue;
            }
            let exit_scale = lerp(1.0, 0.984, e);
            let exit_dy = lerp(0.0, -4.0, e);

            let mut ex_poses = Vec::with_capacity(ex.poses.len());
            for mut p in ex.poses.iter().copied() {
                p.opacity *= fade;
                p.scale *= exit_scale;
                p.y_offset += exit_dy;
                p.hover_t *= fade;
                p.press_t = 0.0;
                if p.opacity > 0.20 {
                    let raw_w = (card_w - p.width_delta).max(160.0) * p.scale;
                    let raw_h = p.height * p.scale;
                    let raw_x = origin_x + (card_w - raw_w) * 0.5 + p.x_offset;
                    let raw_y = ex.origin_y + (p.height - raw_h) * 0.5 + p.y_offset;
                    let rect = LogicalRect {
                        x: raw_x,
                        y: raw_y,
                        w: raw_w,
                        h: raw_h,
                    }
                    .snap_edges(scale);
                    blur_cards.push((rect, p.radius));
                }
                ex_poses.push(p);
            }
            let rear_notices: Vec<(Notice, f32)> = ex
                .rear_notices
                .iter()
                .map(|(n, a)| (n.clone(), a * fade))
                .collect();
            max_painted_bottom = max_painted_bottom.max(ex.origin_y + ex.bottom_rel);
            specs.push(AnimatedDeckSpec {
                front: ex.front.clone(),
                count: ex.count,
                origin_x,
                origin_y: ex.origin_y,
                card_w,
                poses: ex_poses,
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices,
            });
        }

        // 2. Live decks with smooth vertical reflow and per-card hover/press polish.
        let mut prev_peeking_bottom: Option<f32> = None;
        for deck in &self.store.decks {
            let rear_count = deck.rear_layers();
            let resting_bottom_rel = CARD_H + resting_lip_extend(rear_count);
            let expanded_bottom_rel = expanded_deck_bottom_rel(rear_count);
            max_extra_peek = max_extra_peek.max(expanded_bottom_rel - resting_bottom_rel);
            resting_cursor += (-ICON_Y) + resting_bottom_rel + DECK_GAP;

            let target_front_y = cursor_top_painted + (-ICON_Y);
            let motion = self
                .motions
                .entry(deck.key.clone())
                .or_insert_with(|| DeckMotion::new_arrival(now_ms, self.reduced_motion));

            // Initialize vertical position on first appearance; smoothly glide on subsequent shifts.
            let was_animating = motion.is_animating(now_ms, self.reduced_motion);
            motion.y_target = Some(target_front_y);
            let front_y = match motion.y_current {
                Some(mut yc) if !self.reduced_motion => {
                    // Never allow a lower deck to lag inside a peeking deck's fanned children above.
                    if let Some(min_top) = prev_peeking_bottom {
                        let min_front_y = min_top + (-ICON_Y);
                        if yc < min_front_y {
                            yc = min_front_y;
                            motion.y_current = Some(yc);
                        }
                    }
                    if (yc - target_front_y).abs() > EPS_PX && !was_animating {
                        motion.last_tick_ms = now_ms;
                    }
                    yc
                }
                _ => {
                    motion.y_current = Some(target_front_y);
                    target_front_y
                }
            };

            if motion.is_animating(now_ms, self.reduced_motion) {
                any_animating = true;
            }

            // Build poses + rear peek notices + deck vertical extent.
            let (poses, rear_notices, deck_bottom_rel) =
                eval_deck_poses(deck, motion, now_ms, self.reduced_motion);

            // Record blur regions (every clearly visible card, tracking magnetic lean) and
            // clickable hit cards (anchored without magnetic lean to prevent edge jitter).
            let mut deck_hit_cards = Vec::with_capacity(poses.len());
            for pose in &poses {
                if pose.opacity <= 0.01 {
                    continue;
                }
                let unscaled_w = (card_w - pose.width_delta).max(160.0);
                let unscaled_h = pose.height;
                let raw_w = unscaled_w * pose.scale;
                let raw_h = unscaled_h * pose.scale;
                let base_x = origin_x + (card_w - raw_w) * 0.5;
                let raw_y = front_y + (unscaled_h - raw_h) * 0.5 + pose.y_offset;
                if pose.opacity > 0.20 {
                    let blur_rect = LogicalRect {
                        x: base_x + pose.x_offset,
                        y: raw_y,
                        w: raw_w,
                        h: raw_h,
                    }
                    .snap_edges(scale);
                    blur_cards.push((blur_rect, pose.radius));
                }

                // Keep hit boxes anchored to unscaled card geometry (no magnetic lean or press
                // shrink) so clicking near a card edge never drops between press and release.
                let hit_rect = LogicalRect {
                    x: origin_x + (card_w - unscaled_w) * 0.5,
                    y: front_y + pose.y_offset,
                    w: unscaled_w,
                    h: unscaled_h,
                }
                .snap_edges(scale);

                if pose.depth == 0 {
                    let front = deck.front();
                    // Include protruding chip height in front clickable rect.
                    let clickable = LogicalRect {
                        x: hit_rect.x,
                        y: hit_rect.y + ICON_Y,
                        w: hit_rect.w,
                        h: hit_rect.h - ICON_Y,
                    };
                    deck_hit_cards.push(HitCard {
                        deck_key: deck.key.clone(),
                        notice_id: front.id,
                        sequence: front.sequence,
                        rect: clickable,
                        depth: 0,
                    });
                } else if motion.peek_t > 0.35 {
                    let idx = pose.depth as usize;
                    if let Some(child_notice) = deck.items.get(idx) {
                        deck_hit_cards.push(HitCard {
                            deck_key: deck.key.clone(),
                            notice_id: child_notice.id,
                            sequence: child_notice.sequence,
                            rect: hit_rect,
                            depth: pose.depth,
                        });
                    }
                }
            }
            // Front-to-back hit order so clicking overlapping edges hits the topmost card.
            deck_hit_cards.sort_by_key(|c| c.depth);
            hit_cards.extend(deck_hit_cards);

            let direct_rect = LogicalRect {
                x: origin_x,
                y: front_y + ICON_Y,
                w: card_w,
                h: deck_bottom_rel - ICON_Y,
            };
            let is_expanded_or_peeking =
                self.hovered_key.as_ref() == Some(&deck.key) || motion.peek_t > 0.01;
            let prox_rect = hover_proximity_rect(
                origin_x,
                front_y,
                card_w,
                rear_count,
                is_expanded_or_peeking,
            );

            // Input region:
            // - For a hovered/peeking grouped deck: cover its full proximity rect (bridging parent-child gaps + 14 px halo).
            // - For stationary unhovered grouped decks: cover card + chip + rear lips + gentle 6 px halo.
            // - For single cards: cover the exact card + chip (slight 2 px hover expansion margin).
            let input_rect = if is_expanded_or_peeking && rear_count > 0 {
                prox_rect
            } else if rear_count > 0 {
                LogicalRect {
                    x: direct_rect.x - 6.0,
                    y: direct_rect.y - 6.0,
                    w: direct_rect.w + 12.0,
                    h: direct_rect.h + 12.0,
                }
            } else {
                LogicalRect {
                    x: direct_rect.x - 3.0,
                    y: direct_rect.y - 3.0,
                    w: direct_rect.w + 6.0,
                    h: direct_rect.h + 6.0,
                }
            };
            input_rects.push(input_rect);
            deck_zones.push((deck.key.clone(), direct_rect, prox_rect, rear_count));

            specs.push(AnimatedDeckSpec {
                front: deck.front().clone(),
                count: deck.count(),
                origin_x,
                origin_y: front_y,
                card_w,
                poses,
                badge: BadgeStyle::Chip,
                placement: IdentityPlacement::Straddling,
                badge_alpha: 1.0,
                rear_notices,
            });

            let target_painted_bottom = target_front_y + deck_bottom_rel;
            let actual_painted_bottom = front_y + deck_bottom_rel;
            max_painted_bottom = max_painted_bottom.max(actual_painted_bottom);
            prev_peeking_bottom = if rear_count > 0 && motion.peek_t > 0.01 {
                Some(actual_painted_bottom + 6.0)
            } else {
                None
            };
            cursor_top_painted = target_painted_bottom + DECK_GAP;
        }

        // Reserve stable surface height across hover-peek (expanded height for the largest grouped deck)
        // so fanning children open/closed never causes frame-by-frame Wayland surface resize or GPU
        // texture reallocation. Extra transparent space stays click-through via `input_rects`.
        let resting_last_bottom = if self.store.decks.is_empty() {
            SURFACE_PAD_TOP + (-ICON_Y) + CARD_H
        } else {
            resting_cursor - DECK_GAP
        };
        let stable_bottom = max_painted_bottom.max(resting_last_bottom + max_extra_peek);
        let surface_w = (SURFACE_PAD_LEFT + card_w + SURFACE_PAD_RIGHT).ceil();
        let surface_h = (stable_bottom + SURFACE_PAD_BOTTOM).ceil();

        let layout = LiveLayout {
            surface_w,
            surface_h,
            card_w,
            decks: specs,
            hit_cards,
            deck_zones,
            input_rects,
            blur_cards,
            animating: any_animating,
        };
        self.last_layout = Some(layout.clone());
        layout
    }

    fn hit_card_at(&self, x: f32, y: f32) -> Option<&HitCard> {
        let layout = self.last_layout.as_ref()?;
        layout.hit_cards.iter().find(|c| c.rect.contains(x, y))
    }

    fn deck_still_has_notice(&self, key: &DeckKey, id: u32, seq: u64) -> bool {
        self.store
            .decks
            .iter()
            .any(|d| d.key == *key && d.items.iter().any(|n| n.id == id && n.sequence == seq))
    }

    fn set_deck_hovered(&mut self, key: &DeckKey, hovered: bool, now_ms: u64) {
        let mut rear_count = 0usize;
        if let Some(deck) = self.store.decks.iter_mut().find(|d| &d.key == key) {
            deck.set_hovered(hovered, now_ms);
            rear_count = deck.rear_layers();
        }
        if let Some(motion) = self.motions.get_mut(key) {
            let new_target = if hovered && rear_count > 0 { 1.0 } else { 0.0 };
            if (motion.peek_target - new_target).abs() > 0.0001 {
                motion.wake(now_ms, self.reduced_motion);
                motion.peek_target = new_target;
                if self.reduced_motion {
                    motion.peek_t = motion.peek_target;
                }
            }
        }
    }

    fn sync_hover_targets(&mut self, now_ms: u64) {
        let hovered = self.hovered_key.clone();
        for deck in &self.store.decks {
            let is_hov = hovered.as_ref() == Some(&deck.key);
            if let Some(motion) = self.motions.get_mut(&deck.key) {
                let new_target = if is_hov && deck.rear_layers() > 0 {
                    1.0
                } else {
                    0.0
                };
                if (motion.peek_target - new_target).abs() > 0.0001 {
                    motion.wake(now_ms, self.reduced_motion);
                    motion.peek_target = new_target;
                    if self.reduced_motion {
                        motion.peek_t = motion.peek_target;
                    }
                }
            }
        }
    }

    /// Synchronize per-card hover highlights, press states, and local pointer UVs from `pointer_pos`.
    /// Returns `true` if any target changed (meaning a redraw should be scheduled).
    fn update_card_hover_targets(&mut self, now_ms: u64) -> bool {
        let active_hit = self.pointer_pos.and_then(|(x, y)| {
            let card = self.hit_card_at(x, y)?;
            let u = ((x - card.rect.x) / card.rect.w.max(1.0)).clamp(0.0, 1.0);
            let v = ((y - card.rect.y) / card.rect.h.max(1.0)).clamp(0.0, 1.0);
            Some((card.deck_key.clone(), card.depth as usize, u, v))
        });

        let pressed_match = self.pressed.as_ref().and_then(|p| {
            let (hk, hd, _, _) = active_hit.as_ref()?;
            if hk == &p.deck_key && *hd == p.depth as usize {
                Some((p.deck_key.clone(), p.depth as usize))
            } else {
                None
            }
        });

        let reduced = self.reduced_motion;
        let mut changed = false;
        for (key, motion) in &mut self.motions {
            let mut slot_changed = false;
            for depth in 0..3 {
                let is_hov = active_hit
                    .as_ref()
                    .is_some_and(|(hk, hd, _, _)| hk == key && *hd == depth);
                let h_target = if is_hov { 1.0 } else { 0.0 };
                if (motion.card_hover_target[depth] - h_target).abs() > 0.0001 {
                    motion.wake(now_ms, reduced);
                    // Snap UV immediately when freshly entering an unhovered card so sheen starts under cursor.
                    if is_hov
                        && motion.card_hover[depth] <= EPS_UNIT
                        && let Some((_, _, u, v)) = active_hit.as_ref()
                    {
                        motion.pointer_uv[depth] = [*u, *v];
                        motion.pointer_uv_target[depth] = [*u, *v];
                    }
                    motion.card_hover_target[depth] = h_target;
                    if reduced {
                        motion.card_hover[depth] = h_target;
                    }
                    slot_changed = true;
                }

                if is_hov {
                    if let Some((_, _, u, v)) = active_hit.as_ref()
                        && ((motion.pointer_uv_target[depth][0] - *u).abs() > EPS_UNIT
                            || (motion.pointer_uv_target[depth][1] - *v).abs() > EPS_UNIT)
                    {
                        motion.wake(now_ms, reduced);
                        motion.pointer_uv_target[depth] = [*u, *v];
                        if reduced {
                            motion.pointer_uv[depth] = [*u, *v];
                        }
                        slot_changed = true;
                    }
                } else if motion.card_hover[depth] > EPS_UNIT
                    && ((motion.pointer_uv_target[depth][0] - 0.5).abs() > EPS_UNIT
                        || (motion.pointer_uv_target[depth][1] - 0.35).abs() > EPS_UNIT)
                {
                    motion.wake(now_ms, reduced);
                    motion.pointer_uv_target[depth] = [0.5, 0.35];
                    if reduced {
                        motion.pointer_uv[depth] = [0.5, 0.35];
                    }
                    slot_changed = true;
                }

                let is_pressed = pressed_match
                    .as_ref()
                    .is_some_and(|(pk, pd)| pk == key && *pd == depth);
                let p_target = if is_pressed { 1.0 } else { 0.0 };
                if (motion.card_press_target[depth] - p_target).abs() > 0.0001 {
                    motion.wake(now_ms, reduced);
                    motion.card_press_target[depth] = p_target;
                    if reduced {
                        motion.card_press[depth] = p_target;
                    }
                    slot_changed = true;
                }
            }
            changed |= slot_changed;
        }
        changed
    }

    /// Snapshot a live deck into `exiting_decks` right before removing it from `store`.
    fn spawn_exiting_deck(&mut self, key: &DeckKey, now_ms: u64) {
        if self.reduced_motion {
            return;
        }
        let Some(deck) = self.store.decks.iter().find(|d| &d.key == key) else {
            return;
        };
        let motion = self
            .motions
            .get(key)
            .copied()
            .unwrap_or_else(|| DeckMotion::new_arrival(now_ms, false));
        let origin_y = motion.y_current.unwrap_or(SURFACE_PAD_TOP + (-ICON_Y));
        let (poses, rear_notices, bottom_rel) = eval_deck_poses(deck, &motion, now_ms, false);
        self.exiting_decks.push(ExitingDeck {
            front: deck.front().clone(),
            count: deck.count(),
            origin_y,
            poses,
            rear_notices,
            bottom_rel,
            start_ms: now_ms,
        });
    }

    fn prune_orphans(&mut self) {
        self.motions
            .retain(|k, _| self.store.decks.iter().any(|d| &d.key == k));
        if let Some(hov) = &self.hovered_key
            && !self.store.decks.iter().any(|d| &d.key == hov)
        {
            self.hovered_key = None;
            self.hover_leave_at_ms = None;
        }
    }

    fn validate_pressed_target(&mut self) {
        if let Some(p) = &self.pressed
            && !self.deck_still_has_notice(&p.deck_key, p.notice_id, p.sequence)
        {
            self.pressed = None;
        }
    }
}

fn resting_lip_extend(rear_count: usize) -> f32 {
    if rear_count == 0 {
        0.0
    } else {
        REAR_SPECS[rear_count.min(2) - 1].2
    }
}

fn expanded_deck_bottom_rel(rear_count: usize) -> f32 {
    match rear_count.min(2) {
        0 => CARD_H,
        1 => CARD_H + HOVER_PEEK_GAP + CHILD_1_H,
        _ => CARD_H + HOVER_PEEK_GAP + CHILD_1_H + HOVER_PEEK_GAP + CHILD_2_H,
    }
}

/// Apply tactile hover elevation, magnetic cursor lean & press-down physics to a card pose.
fn apply_card_interaction(pose: &mut AnimatedCardPose, motion: &DeckMotion, reduced_motion: bool) {
    let idx = (pose.depth as usize).min(2);
    let hover = motion.card_hover[idx].clamp(0.0, 1.0);
    let press = motion.card_press[idx].clamp(0.0, 1.0);
    pose.hover_t = hover;
    pose.press_t = press;
    pose.pointer_u = motion.pointer_uv[idx][0];
    pose.pointer_v = motion.pointer_uv[idx][1];

    // Subtle opacity focus boost on hovered fanned child cards (even in reduced motion).
    if pose.depth > 0 && hover > 0.001 {
        pose.opacity = lerp(pose.opacity, 1.0, hover);
    }

    if !reduced_motion {
        // Hover lifts slightly, breathes outward, and gently leans magnetically toward the cursor;
        // press pushes crisply inward and settles the lean.
        let hover_scale = if pose.depth == 0 { 1.012 } else { 1.016 };
        let hover_lift_y = if pose.depth == 0 { -1.6 } else { -1.1 };
        let net_lift = hover * (1.0 - press);
        let dx_norm = (pose.pointer_u - 0.5).clamp(-0.5, 0.5);
        let dy_norm = (pose.pointer_v - 0.5).clamp(-0.5, 0.5);
        let mag_x = if pose.depth == 0 { 4.4 } else { 5.2 };
        let mag_y = if pose.depth == 0 { 2.4 } else { 2.0 };
        pose.scale *= lerp(1.0, hover_scale, net_lift) * lerp(1.0, 0.984, press);
        pose.x_offset += dx_norm * mag_x * net_lift;
        pose.y_offset +=
            lerp(0.0, hover_lift_y, net_lift) + dy_norm * mag_y * net_lift + lerp(0.0, 1.2, press);
    }
}

/// Evaluate poses, optional peeking child notices, and bottom offset relative to `front_y` for one deck.
fn eval_deck_poses(
    deck: &Deck,
    motion: &DeckMotion,
    now_ms: u64,
    reduced_motion: bool,
) -> (Vec<AnimatedCardPose>, Vec<(Notice, f32)>, f32) {
    let rear_count = deck.rear_layers();

    // 1. If hovering / peeking (and deck has at least 1 rear message), cascade cleanly toward
    //    parent (376x68 with identity chip) + smaller child cards (356x56, 344x54).
    if rear_count > 0 && motion.peek_t > 0.001 {
        let (e1, e2) = hover_peek_stagger(motion.peek_t, reduced_motion);
        let child1_y = CARD_H + HOVER_PEEK_GAP;
        let child2_y = child1_y + CHILD_1_H + HOVER_PEEK_GAP;

        let mut poses = Vec::with_capacity(rear_count + 1);
        let mut bottom_rel = CARD_H;

        if rear_count >= 2 {
            let (w2, r2, y2, o2) = REAR_SPECS[1];
            let h = lerp(CARD_H, CHILD_2_H, e2);
            let y = lerp(y2, child2_y, e2);
            bottom_rel = bottom_rel.max(y + h);
            let mut p = AnimatedCardPose {
                width_delta: lerp(w2, CHILD_2_W_DELTA, e2),
                height: h,
                radius: lerp(r2, CHILD_2_RADIUS, e2),
                y_offset: y,
                scale: 1.0,
                opacity: lerp(o2, 0.88, e2),
                depth: 2,
                ..Default::default()
            };
            apply_card_interaction(&mut p, motion, reduced_motion);
            poses.push(p);
        }
        if rear_count >= 1 {
            let (w1, r1, y1, o1) = REAR_SPECS[0];
            let h = lerp(CARD_H, CHILD_1_H, e1);
            let y = lerp(y1, child1_y, e1);
            bottom_rel = bottom_rel.max(y + h);
            let mut p = AnimatedCardPose {
                width_delta: lerp(w1, CHILD_1_W_DELTA, e1),
                height: h,
                radius: lerp(r1, CHILD_1_RADIUS, e1),
                y_offset: y,
                scale: 1.0,
                opacity: lerp(o1, 0.94, e1),
                depth: 1,
                ..Default::default()
            };
            apply_card_interaction(&mut p, motion, reduced_motion);
            poses.push(p);
        }
        let mut front_p = AnimatedCardPose {
            width_delta: 0.0,
            height: CARD_H,
            radius: FRONT_RADIUS,
            y_offset: 0.0,
            scale: 1.0,
            opacity: 1.0,
            depth: 0,
            ..Default::default()
        };
        apply_card_interaction(&mut front_p, motion, reduced_motion);
        poses.push(front_p);

        let r1_alpha = if reduced_motion {
            e1
        } else {
            ((e1 - 0.26) / 0.54).clamp(0.0, 1.0)
        };
        let r2_alpha = if reduced_motion {
            e2
        } else {
            ((e2 - 0.32) / 0.52).clamp(0.0, 1.0)
        };

        let mut rear_notices = Vec::with_capacity(2);
        if let Some(n1) = deck.items.get(1) {
            rear_notices.push((n1.clone(), r1_alpha));
        }
        if let Some(n2) = deck.items.get(2) {
            rear_notices.push((n2.clone(), r2_alpha));
        }
        return (poses, rear_notices, bottom_rel);
    }

    // 2. Otherwise evaluate arrival / stack pushdown / resting stack.
    let bottom_rel = CARD_H + resting_lip_extend(rear_count);

    let mut poses = match motion.kind {
        DeckAnimKind::Arrival { start_ms } if !reduced_motion => {
            let t =
                ((now_ms.saturating_sub(start_ms) as f32) / ARRIVAL_DURATION_MS).clamp(0.0, 1.0);
            vec![arrival_pose(t, false)]
        }
        DeckAnimKind::Stack {
            start_ms,
            prev_rears,
            next_rears,
        } if !reduced_motion => {
            let t = ((now_ms.saturating_sub(start_ms) as f32) / STACK_DURATION_MS).clamp(0.0, 1.0);
            stack_transition_poses(prev_rears, next_rears, t, false)
        }
        _ => {
            let mut p = Vec::with_capacity(rear_count + 1);
            for depth_idx in (0..rear_count).rev() {
                let (w_delta, radius, y_off, opacity) = REAR_SPECS[depth_idx];
                p.push(AnimatedCardPose {
                    width_delta: w_delta,
                    height: CARD_H,
                    radius,
                    y_offset: y_off,
                    scale: 1.0,
                    opacity,
                    depth: (depth_idx + 1) as u8,
                    ..Default::default()
                });
            }
            p.push(AnimatedCardPose {
                width_delta: 0.0,
                height: CARD_H,
                radius: FRONT_RADIUS,
                y_offset: 0.0,
                scale: 1.0,
                opacity: 1.0,
                depth: 0,
                ..Default::default()
            });
            p
        }
    };

    // Apply front-card hover/press polish on single and resting cards!
    for pose in &mut poses {
        if pose.depth == 0 {
            apply_card_interaction(pose, motion, reduced_motion);
        }
    }

    (poses, Vec::new(), bottom_rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::CARD_W;
    use crate::model::Urgency;

    fn state_msg(epoch: u64, suppressed: bool, reduced: bool) -> ShellMsg {
        ShellMsg::State {
            v: 1,
            epoch,
            suppressed,
            focused_output: Some("eDP-1".into()),
            top_inset: 42.0,
            right_inset: 18.0,
            reduced_motion: reduced,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert(
        epoch: u64,
        seq: u64,
        id: u32,
        app: &str,
        hint: Option<&str>,
        summary: &str,
        body: &str,
        urgency: Urgency,
    ) -> ShellMsg {
        ShellMsg::Upsert {
            epoch,
            seq,
            id,
            app_id: app.into(),
            app_label: app.into(),
            icon_key: None,
            thread_hint: hint.map(str::to_string),
            summary: summary.into(),
            body: body.into(),
            urgency,
        }
    }

    #[test]
    fn starts_suppressed_and_ignores_arrivals_until_unsuppressed() {
        let mut st = OverlayState::new();
        assert!(st.suppressed);
        assert!(!st.apply_shell_msg(
            upsert(
                1,
                1,
                10,
                "Telegram",
                None,
                "Alice",
                "Secret",
                Urgency::Critical
            ),
            100
        ));
        assert!(st.is_empty());

        st.apply_shell_msg(state_msg(1, false, false), 200);
        assert!(st.apply_shell_msg(
            upsert(
                1,
                1,
                10,
                "Telegram",
                None,
                "Alice",
                "Visible",
                Urgency::Critical
            ),
            210
        ));
        assert_eq!(st.store.decks.len(), 1);

        // Suppression immediately drops even critical decks and invalidates future arrivals.
        st.apply_shell_msg(state_msg(2, true, false), 250);
        assert!(st.is_empty());
        assert!(!st.apply_shell_msg(
            upsert(
                2,
                1,
                11,
                "Telegram",
                None,
                "Alice",
                "Blocked",
                Urgency::Critical
            ),
            260
        ));
        // Unsuppressing starts empty (no replay).
        st.apply_shell_msg(state_msg(3, false, false), 300);
        assert!(st.is_empty());
    }

    #[test]
    fn ignores_stale_epochs_and_duplicate_sequences() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(5, false, true), 0);
        assert!(st.apply_shell_msg(
            upsert(5, 10, 1, "Telegram", None, "Alice", "A1", Urgency::Normal),
            100
        ));
        // Duplicate seq 10 ignored
        assert!(!st.apply_shell_msg(
            upsert(5, 10, 2, "Telegram", None, "Alice", "Dup", Urgency::Normal),
            110
        ));
        // Stale epoch 4 ignored
        assert!(!st.apply_shell_msg(state_msg(4, true, true), 120));
        assert!(!st.apply_shell_msg(
            upsert(4, 99, 3, "Telegram", None, "Bob", "Old", Urgency::Normal),
            130
        ));
        assert_eq!(st.store.decks.len(), 1);
        assert_eq!(st.store.decks[0].count(), 1);
    }

    #[test]
    fn acceptance_four_senders_cap_at_three_and_same_hint_title_change_stays_grouped() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, true), 0);
        st.apply_shell_msg(
            upsert(
                1,
                1,
                1,
                "Telegram",
                Some("t-alice"),
                "Alice",
                "M1",
                Urgency::Normal,
            ),
            100,
        );
        // Same thread hint with updated title stays grouped!
        st.apply_shell_msg(
            upsert(
                1,
                2,
                2,
                "Telegram",
                Some("t-alice"),
                "Alice (online)",
                "M2",
                Urgency::Normal,
            ),
            200,
        );
        assert_eq!(st.store.decks.len(), 1);
        assert_eq!(st.store.decks[0].count(), 2);

        // Add 3 more distinct senders -> oldest deck evicted from presentation, max 3 kept.
        st.apply_shell_msg(
            upsert(1, 3, 3, "Telegram", None, "Bob", "B", Urgency::Normal),
            300,
        );
        st.apply_shell_msg(
            upsert(1, 4, 4, "Signal", None, "Cara", "C", Urgency::Normal),
            400,
        );
        st.apply_shell_msg(
            upsert(1, 5, 5, "Discord", None, "Dan", "D", Urgency::Normal),
            500,
        );
        assert_eq!(st.store.decks.len(), 3);
        assert_eq!(st.store.decks[0].front().summary, "Dan");
        assert_eq!(st.store.decks[1].front().summary, "Cara");
        assert_eq!(st.store.decks[2].front().summary, "Bob");
    }

    #[test]
    fn remove_reveals_prior_live_item_and_preserves_deadline() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, true), 0);
        st.apply_shell_msg(
            upsert(1, 1, 10, "Telegram", None, "Alice", "M1", Urgency::Normal),
            1000,
        );
        st.apply_shell_msg(
            upsert(1, 2, 11, "Telegram", None, "Alice", "M2", Urgency::Normal),
            2000,
        );
        assert_eq!(st.store.decks[0].deadline_ms, 7000);

        st.apply_shell_msg(
            ShellMsg::Remove {
                epoch: 1,
                seq: 3,
                id: 11,
            },
            3000,
        );
        assert_eq!(st.store.decks.len(), 1);
        assert_eq!(st.store.decks[0].front().id, 10);
        assert_eq!(st.store.decks[0].count(), 1);
        assert_eq!(st.store.decks[0].deadline_ms, 7000);
    }

    #[test]
    fn hover_peek_grace_timer_child_click_and_right_click_hide() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, false), 0);
        st.apply_shell_msg(
            upsert(1, 1, 1, "Telegram", None, "Alice", "M1", Urgency::Normal),
            0,
        );
        st.apply_shell_msg(
            upsert(1, 2, 2, "Telegram", None, "Alice", "M2", Urgency::Normal),
            100,
        );
        st.apply_shell_msg(
            upsert(1, 3, 3, "Telegram", None, "Alice", "M3", Urgency::Normal),
            200,
        );
        st.apply_shell_msg(
            upsert(1, 4, 4, "Signal", None, "Maya", "Hi", Urgency::Normal),
            300,
        );

        // Compute layout so hit targets exist; note Maya is deck 0, Alice (3 msgs) is deck 1.
        let layout0 = st.compute_live_layout(CARD_W, 2.0, 500);
        let alice_direct = layout0.deck_zones[1].1;

        // Hover Alice at t=500 -> pauses Alice only and starts fanning out children.
        assert!(st.on_pointer_motion(alice_direct.x + 50.0, alice_direct.y + 30.0, 500));
        assert!(st.hovered_deck().is_some());

        // Advance past peek animation (240ms) -> Alice fully fanned open with 2 smaller children!
        let _ = st.tick(800);
        let layout_open = st.compute_live_layout(CARD_W, 2.0, 800);
        let child1 = layout_open
            .hit_cards
            .iter()
            .find(|c| c.notice_id == 2 && c.depth == 1)
            .expect("child 1 should be clickable while peeking");

        // Move pointer into the 6 px gap between parent and child 1 -> stays focused!
        let gap_y = child1.rect.y - 3.0;
        st.on_pointer_motion(child1.rect.x + 40.0, gap_y, 820);
        assert!(st.hovered_deck().is_some());
        assert!(st.hover_leave_at_ms.is_none());

        // Left-click Child 1 -> activates notice id=2, seq=2!
        st.on_pointer_motion(child1.rect.x + 40.0, child1.rect.y + 20.0, 850);
        let (_, act_down) = st.on_pointer_button(BTN_LEFT, true, 850);
        assert!(act_down.is_none());
        let (_, act_up) = st.on_pointer_button(BTN_LEFT, false, 880);
        assert_eq!(
            act_up,
            Some(ClientMsg::Activate {
                epoch: 1,
                id: 2,
                seq: 2
            })
        );

        // Pointer leaves -> stays focused during 180 ms grace window, collapses after!
        st.on_pointer_leave(900);
        st.tick(1000);
        assert!(st.hovered_deck().is_some());
        st.tick(1080);
        assert!(st.hovered_deck().is_none());

        // Right-click Maya hides Maya locally without affecting Alice.
        let layout_after = st.compute_live_layout(CARD_W, 2.0, 1400);
        let maya_card = layout_after
            .hit_cards
            .iter()
            .find(|c| c.notice_id == 4)
            .unwrap();
        st.on_pointer_motion(maya_card.rect.x + 30.0, maya_card.rect.y + 20.0, 1400);
        st.on_pointer_button(BTN_RIGHT, true, 1400);
        let (changed, msg) = st.on_pointer_button(BTN_RIGHT, false, 1420);
        assert!(changed);
        assert!(msg.is_none());
        assert_eq!(st.store.decks.len(), 1);
        assert_eq!(st.store.decks[0].front().summary, "Alice");
    }

    #[test]
    fn cancels_left_click_if_visible_id_changes_under_pressed_pointer() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, true), 0);
        st.apply_shell_msg(
            upsert(1, 1, 10, "Telegram", None, "Alice", "M1", Urgency::Normal),
            100,
        );
        let layout = st.compute_live_layout(CARD_W, 1.0, 100);
        let c = &layout.hit_cards[0];

        st.on_pointer_motion(c.rect.x + 20.0, c.rect.y + 20.0, 110);
        st.on_pointer_button(BTN_LEFT, true, 120);

        // New message arrives before release, changing the visible ID on the front card!
        st.apply_shell_msg(
            upsert(1, 2, 11, "Telegram", None, "Alice", "M2", Urgency::Normal),
            130,
        );
        let _ = st.compute_live_layout(CARD_W, 1.0, 130);
        let (_, act) = st.on_pointer_button(BTN_LEFT, false, 140);
        assert!(
            act.is_none(),
            "must cancel activation when visible ID changed under pointer"
        );
    }

    #[test]
    fn reduced_motion_is_instant_and_stationary_is_not_animating() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, true), 0);
        st.apply_shell_msg(
            upsert(1, 1, 1, "Telegram", None, "Alice", "M1", Urgency::Normal),
            100,
        );
        let l = st.compute_live_layout(CARD_W, 2.0, 100);
        assert!(!l.animating);
        let tick = st.tick(100);
        assert!(!tick.animating);
        assert_eq!(tick.next_wake_ms, Some(5100));
    }

    #[test]
    fn single_card_hover_and_press_animate_and_settle_cleanly() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, false), 0);
        st.apply_shell_msg(
            upsert(1, 1, 1, "Signal", None, "Maya", "Hello", Urgency::Normal),
            0,
        );
        // Settle arrival first.
        st.tick(300);
        let base = st.compute_live_layout(CARD_W, 2.0, 300);
        assert!(!base.animating);
        let card = base.hit_cards[0].rect;

        // Hover left side of single card -> starts lift, hover glow & leftward magnetic lean.
        assert!(st.on_pointer_motion(card.x + 40.0, card.y + 30.0, 350));
        assert!(st.is_pointer_over_clickable_card());

        let mid_tick = st.tick(390);
        assert!(mid_tick.animating);
        let mid = st.compute_live_layout(CARD_W, 2.0, 390);
        let front_mid = mid.decks[0].poses.iter().find(|p| p.depth == 0).unwrap();
        assert!(front_mid.hover_t > 0.3 && front_mid.hover_t < 1.0);
        assert!(front_mid.scale > 1.0);
        assert!(front_mid.x_offset < -0.5, "should lean left toward pointer");
        assert!(front_mid.y_offset < 0.0);

        // Move pointer to right side -> magnetic lean tracks rightward smoothly.
        assert!(st.on_pointer_motion(card.x + card.w - 40.0, card.y + 50.0, 400));
        for step in 1..=25 {
            st.tick(400 + step * 16);
        }
        let settled = st.compute_live_layout(CARD_W, 2.0, 800);
        assert!(!settled.animating);
        let front_settled = settled.decks[0]
            .poses
            .iter()
            .find(|p| p.depth == 0)
            .unwrap();
        assert!((front_settled.hover_t - 1.0).abs() < 0.001);
        assert!(
            front_settled.x_offset > 1.0,
            "should lean right toward pointer"
        );

        // Press down -> animates scale below 1.0 and increases press_t.
        let (changed, _) = st.on_pointer_button(BTN_LEFT, true, 820);
        assert!(changed);
        st.tick(860);
        let pressed = st.compute_live_layout(CARD_W, 2.0, 860);
        let front_pressed = pressed.decks[0]
            .poses
            .iter()
            .find(|p| p.depth == 0)
            .unwrap();
        assert!(front_pressed.press_t > 0.5);
        assert!(front_pressed.scale < 1.0);

        // Pointer leaves single card -> immediately releases hover without 180 ms grouped grace wait,
        // and settles cleanly back to neutral x_offset = 0.
        assert!(st.on_pointer_leave(900));
        assert!(st.hovered_deck().is_none());
        assert!(!st.is_pointer_over_clickable_card());
        for step in 1..=30 {
            st.tick(900 + step * 16);
        }
        let after_leave = st.compute_live_layout(CARD_W, 2.0, 1380);
        assert!(!after_leave.animating);
        let front_rest = after_leave.decks[0]
            .poses
            .iter()
            .find(|p| p.depth == 0)
            .unwrap();
        assert!(front_rest.x_offset.abs() < 0.001);
    }

    #[test]
    fn hover_peek_keeps_surface_height_stable_and_highlights_hovered_child() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, false), 0);
        st.apply_shell_msg(
            upsert(1, 1, 1, "Telegram", None, "Alice", "M1", Urgency::Normal),
            0,
        );
        st.apply_shell_msg(
            upsert(1, 2, 2, "Telegram", None, "Alice", "M2", Urgency::Normal),
            50,
        );
        st.apply_shell_msg(
            upsert(1, 3, 3, "Telegram", None, "Alice", "M3", Urgency::Normal),
            100,
        );
        st.tick(400);
        let collapsed = st.compute_live_layout(CARD_W, 2.0, 400);
        let h_collapsed = collapsed.surface_h;
        let front_rect = collapsed.hit_cards[0].rect;

        // Hover to fan open -> surface_h remains identical during & after peek (zero resize churn!).
        st.on_pointer_motion(front_rect.x + 60.0, front_rect.y + 30.0, 450);
        st.tick(550);
        let mid_peek = st.compute_live_layout(CARD_W, 2.0, 550);
        assert_eq!(mid_peek.surface_h, h_collapsed);

        st.tick(750);
        let open = st.compute_live_layout(CARD_W, 2.0, 750);
        assert_eq!(open.surface_h, h_collapsed);

        // Move pointer onto Child 1 -> Child 1 lights up individually while Parent cools down.
        let child1_rect = open.hit_cards.iter().find(|c| c.depth == 1).unwrap().rect;
        st.on_pointer_motion(child1_rect.x + 50.0, child1_rect.y + 20.0, 760);
        for step in 1..=15 {
            st.tick(760 + step * 16);
        }
        let child_hov = st.compute_live_layout(CARD_W, 2.0, 1000);
        let p0 = child_hov.decks[0]
            .poses
            .iter()
            .find(|p| p.depth == 0)
            .unwrap();
        let p1 = child_hov.decks[0]
            .poses
            .iter()
            .find(|p| p.depth == 1)
            .unwrap();
        assert!(p1.hover_t > 0.9, "child 1 should be highlighted");
        assert!(p0.hover_t < 0.1, "parent should have cooled down");
        assert!(
            (p1.opacity - 1.0).abs() < 0.02,
            "hovered child focuses to full opacity"
        );
    }

    #[test]
    fn local_dismiss_animates_out_while_suppression_clears_instantly() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, false), 0);
        st.apply_shell_msg(
            upsert(1, 1, 1, "Telegram", None, "Alice", "M1", Urgency::Normal),
            0,
        );
        st.tick(300);
        let l0 = st.compute_live_layout(CARD_W, 2.0, 300);
        let card = l0.hit_cards[0].rect;

        // Right-click hides deck into smooth 150 ms exit animation.
        st.on_pointer_motion(card.x + 30.0, card.y + 30.0, 310);
        st.on_pointer_button(BTN_RIGHT, true, 310);
        st.on_pointer_button(BTN_RIGHT, false, 320);
        assert!(st.store.decks.is_empty());
        assert!(!st.is_empty(), "exiting deck animates briefly before unmap");

        let mid = st.compute_live_layout(CARD_W, 2.0, 370);
        assert!(mid.animating);
        assert_eq!(mid.decks.len(), 1);
        assert!(
            mid.hit_cards.is_empty(),
            "exiting decks must never capture clicks"
        );

        // Privacy suppression must clear exiting decks instantaneously (0 lingering pixels)!
        st.apply_shell_msg(state_msg(2, true, false), 380);
        assert!(st.is_empty());
        assert!(st.exiting_decks.is_empty());
    }

    #[test]
    fn edge_click_activates_despite_press_scale_down() {
        let mut st = OverlayState::new();
        st.apply_shell_msg(state_msg(1, false, false), 0);
        st.apply_shell_msg(
            upsert(
                1,
                1,
                77,
                "Twilight",
                None,
                "Web Test",
                "Click me",
                Urgency::Normal,
            ),
            0,
        );
        st.tick(300);
        let l0 = st.compute_live_layout(CARD_W, 2.0, 300);
        let card = l0.hit_cards[0].rect;

        // Hover and press right near the left 1 px border of the card.
        let edge_x = card.x + 1.0;
        let edge_y = card.y + card.h * 0.5;
        st.on_pointer_motion(edge_x, edge_y, 310);
        st.on_pointer_button(BTN_LEFT, true, 310);

        // Advance time while held so press_t approaches 1.0 and visual scale dips below 1.0.
        st.tick(380);
        let _ = st.compute_live_layout(CARD_W, 2.0, 380);

        let (_, act) = st.on_pointer_button(BTN_LEFT, false, 390);
        assert_eq!(
            act,
            Some(ClientMsg::Activate {
                epoch: 1,
                id: 77,
                seq: 1
            }),
            "edge click must still activate after press-down micro-scaling"
        );
    }
}
