use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Maximum number of active notification decks displayed simultaneously.
pub const MAX_DECKS: usize = 3;
/// Maximum number of distinct notifications retained per deck in presentation memory.
pub const MAX_ITEMS_PER_DECK: usize = 64;
/// Standard expiry duration for a normal deck (ms).
pub const NORMAL_EXPIRY_MS: u64 = 5_000;
/// Extended expiry duration when the front message is critical (ms).
pub const CRITICAL_EXPIRY_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

impl Urgency {
    pub fn is_critical(self) -> bool {
        matches!(self, Self::Critical)
    }

    pub fn expiry_ms(self) -> u64 {
        if self.is_critical() {
            CRITICAL_EXPIRY_MS
        } else {
            NORMAL_EXPIRY_MS
        }
    }
}

/// Sanitized, plain-text notification arrival received from the shell bridge (or synthetic fixture).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub id: u32,
    pub sequence: u64,
    pub app_id: String,
    pub app_label: String,
    pub icon_key: Option<String>,
    /// Optional explicit conversation/thread hint (`x-conversation-id` or `x-thread-id`).
    pub thread_hint: Option<String>,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
}

impl Notice {
    /// Clean plain-text summary (HTML tags stripped, entities decoded, whitespace collapsed).
    pub fn clean_summary(&self) -> String {
        plain_text(&self.summary)
    }

    /// Clean plain-text body (HTML tags stripped, entities decoded, whitespace collapsed).
    pub fn clean_body(&self) -> String {
        plain_text(&self.body)
    }

    /// Clean plain-text app label.
    pub fn clean_app_label(&self) -> String {
        let label = plain_text(&self.app_label);
        if label.is_empty() {
            let fallback = plain_text(&self.app_id);
            if fallback.is_empty() {
                "Notification".to_string()
            } else {
                fallback
            }
        } else {
            label
        }
    }

    /// Stable grouping key per ARCHITECTURE.md:
    /// tuple of stable desktop entry (fallback app name) and distinct namespace for
    /// thread hint, cleaned summary, or notification ID. Never groups solely by app.
    pub fn deck_key(&self) -> DeckKey {
        let app_scope = if !self.app_id.trim().is_empty() {
            self.app_id.trim().to_lowercase()
        } else {
            self.clean_app_label().to_lowercase()
        };

        let thread = if let Some(hint) = self
            .thread_hint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            ThreadKey::Hint(hint.to_string())
        } else {
            let summary = self.clean_summary();
            if !summary.is_empty() {
                ThreadKey::Summary(summary)
            } else {
                ThreadKey::NoticeId(self.id)
            }
        };

        DeckKey { app_scope, thread }
    }

    /// Resolve the displayed title/body lines per DESIGN.md:
    /// - Collapse whitespace, render plain text only.
    /// - If summary equals app name or body, show the useful text once, vertically centered.
    /// - Handle absent title/body without blank rows.
    pub fn display_lines(&self) -> DisplayLines {
        let app = self.clean_app_label();
        let summary = self.clean_summary();
        let body = self.clean_body();

        let summary_is_app = !summary.is_empty() && summary.eq_ignore_ascii_case(&app);
        let summary_eq_body = !summary.is_empty() && !body.is_empty() && summary == body;

        match (summary.is_empty() || summary_is_app, body.is_empty()) {
            (false, false) if !summary_eq_body => DisplayLines::TwoLines {
                title: summary,
                body,
            },
            (false, _) => DisplayLines::SingleLine {
                text: summary,
                strong: false,
            },
            (true, false) => DisplayLines::SingleLine {
                text: body,
                strong: false,
            },
            (true, true) => DisplayLines::SingleLine {
                text: app,
                strong: true,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplayLines {
    TwoLines { title: String, body: String },
    SingleLine { text: String, strong: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ThreadKey {
    Hint(String),
    Summary(String),
    NoticeId(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DeckKey {
    pub app_scope: String,
    pub thread: ThreadKey,
}

/// A live transient preview deck for a single conversation/thread.
#[derive(Clone, Debug)]
pub struct Deck {
    pub key: DeckKey,
    /// Distinct live notifications in recency order (index 0 is the front card).
    pub items: VecDeque<Notice>,
    /// Monotonic expiry timestamp in ms (when not hovered).
    pub deadline_ms: u64,
    /// Remaining ms saved when pointer hovers this deck.
    pub paused_remaining_ms: Option<u64>,
    /// Timestamp (ms) of the last arrival/update to drive arrival/stack animation.
    pub last_event_ms: u64,
    /// Number of times a distinct new card stacked onto this deck (triggers stack pushdown).
    pub stack_generation: u64,
}

impl Deck {
    pub fn front(&self) -> &Notice {
        self.items.front().expect("deck is never empty")
    }

    /// Number of distinct active notifications in this preview deck.
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// Number of visible rear cards (0, 1, or 2 — never a fourth layer).
    pub fn rear_layers(&self) -> usize {
        self.items.len().saturating_sub(1).min(2)
    }

    pub fn is_hovered(&self) -> bool {
        self.paused_remaining_ms.is_some()
    }

    pub fn is_expired(&self, now_ms: u64) -> bool {
        self.paused_remaining_ms.is_none() && now_ms >= self.deadline_ms
    }

    pub fn set_hovered(&mut self, hovered: bool, now_ms: u64) {
        match (hovered, self.paused_remaining_ms) {
            (true, None) => {
                self.paused_remaining_ms = Some(self.deadline_ms.saturating_sub(now_ms));
            }
            (false, Some(rem)) => {
                self.deadline_ms = now_ms.saturating_add(rem.max(1));
                self.paused_remaining_ms = None;
            }
            _ => {}
        }
    }
}

/// Pure, clock-driven transient presentation store for decks.
#[derive(Clone, Debug, Default)]
pub struct DeckStore {
    pub decks: Vec<Deck>,
    pub capacity: usize,
}

impl DeckStore {
    pub fn new() -> Self {
        Self {
            decks: Vec::new(),
            capacity: MAX_DECKS,
        }
    }

    pub fn set_capacity(&mut self, cap: usize) {
        self.capacity = cap.clamp(1, MAX_DECKS);
        self.decks.truncate(self.capacity);
    }

    /// Insert or replace a notification according to ARCHITECTURE.md's grouping algorithm.
    pub fn upsert(&mut self, notice: Notice, now_ms: u64) {
        let target_key = notice.deck_key();
        let notice_id = notice.id;
        let expiry_ms = notice.urgency.expiry_ms();

        // 1. Remove any previous copy of this notification ID (including across thread changes).
        let mut was_same_deck_replacement = false;
        for deck in &mut self.decks {
            if let Some(pos) = deck.items.iter().position(|n| n.id == notice_id) {
                if deck.key == target_key {
                    was_same_deck_replacement = true;
                }
                deck.items.remove(pos);
            }
        }
        self.decks.retain(|d| !d.items.is_empty());

        // 2. Find existing deck for this key or create a new one, then move to top.
        if let Some(idx) = self.decks.iter().position(|d| d.key == target_key) {
            let mut deck = self.decks.remove(idx);
            deck.items.push_front(notice);
            deck.items.truncate(MAX_ITEMS_PER_DECK);
            if deck.paused_remaining_ms.is_some() {
                deck.paused_remaining_ms = Some(expiry_ms);
            } else {
                deck.deadline_ms = now_ms.saturating_add(expiry_ms);
            }
            deck.last_event_ms = now_ms;
            if !was_same_deck_replacement && deck.items.len() >= 2 {
                deck.stack_generation = deck.stack_generation.wrapping_add(1);
            }
            self.decks.insert(0, deck);
        } else {
            let mut items = VecDeque::with_capacity(4);
            items.push_front(notice);
            let deck = Deck {
                key: target_key,
                items,
                deadline_ms: now_ms.saturating_add(expiry_ms),
                paused_remaining_ms: None,
                last_event_ms: now_ms,
                stack_generation: 0,
            };
            self.decks.insert(0, deck);
        }

        // 3. Evict oldest excess decks from presentation only.
        self.decks.truncate(self.capacity.clamp(1, MAX_DECKS));
    }

    /// Remove a specific notification ID (closed/read/cleared in inbox).
    /// Reveals the next live item and preserves the deck's remaining deadline.
    pub fn remove_notice(&mut self, notice_id: u32) -> bool {
        let mut changed = false;
        for deck in &mut self.decks {
            if let Some(pos) = deck.items.iter().position(|n| n.id == notice_id) {
                deck.items.remove(pos);
                changed = true;
            }
        }
        self.decks.retain(|d| !d.items.is_empty());
        changed
    }

    /// Hide an entire deck locally (right-click or expiry).
    pub fn hide_deck(&mut self, key: &DeckKey) -> bool {
        let before = self.decks.len();
        self.decks.retain(|d| &d.key != key);
        self.decks.len() != before
    }

    /// Advance fake/real clock and drop expired decks.
    pub fn expire(&mut self, now_ms: u64) -> bool {
        let before = self.decks.len();
        self.decks.retain(|d| !d.is_expired(now_ms));
        self.decks.len() != before
    }

    /// Next expiry timestamp across unhovered decks, for sleeping the event loop.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.decks
            .iter()
            .filter(|d| !d.is_hovered())
            .map(|d| d.deadline_ms)
            .min()
    }

    pub fn clear(&mut self) {
        self.decks.clear();
    }
}

/// Strip HTML/Pango markup tags, decode common XML/HTML entities, and collapse all whitespace
/// into single spaces (matching Folio's `Logic.plain()`).
pub fn plain_text(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }

    // 1. Strip tags while converting `<br>` to a space.
    let mut no_tags = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some(end_rel) = raw[i + 1..].find('>')
        {
            let inner = &raw[i + 1..i + 1 + end_rel];
            let trimmed = inner.trim_start_matches('/');
            let looks_like_tag = trimmed
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic());
            if looks_like_tag {
                let tag_name: String = trimmed
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                if tag_name.eq_ignore_ascii_case("br") {
                    no_tags.push(' ');
                }
                i += end_rel + 2;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        no_tags.push(ch);
        i += ch.len_utf8();
    }

    // 2. Decode basic entities.
    let decoded = no_tags
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");

    // 3. Collapse all runs of whitespace and control characters into single ASCII spaces.
    let mut out = String::with_capacity(decoded.len());
    let mut prev_space = true;
    for ch in decoded.chars() {
        if ch.is_whitespace() || ch.is_control() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: u32, app: &str, hint: Option<&str>, summary: &str, body: &str) -> Notice {
        Notice {
            id,
            sequence: id as u64,
            app_id: app.into(),
            app_label: app.into(),
            icon_key: None,
            thread_hint: hint.map(str::to_string),
            summary: summary.into(),
            body: body.into(),
            urgency: Urgency::Normal,
        }
    }

    #[test]
    fn stack_depth_caps_at_two_rear_layers() {
        let mut store = DeckStore::new();
        for i in 1..=5 {
            store.upsert(
                msg(i, "org.telegram.desktop", None, "Alice", &format!("M{i}")),
                i as u64 * 100,
            );
        }
        assert_eq!(store.decks.len(), 1);
        assert_eq!(store.decks[0].count(), 5);
        assert_eq!(store.decks[0].rear_layers(), 2);
        assert_eq!(store.decks[0].front().body, "M5");
    }

    #[test]
    fn interleaved_senders_keep_separate_decks_and_deadlines() {
        let mut store = DeckStore::new();
        store.upsert(msg(1, "org.telegram.desktop", None, "Alice", "A1"), 1000);
        store.upsert(msg(2, "org.telegram.desktop", None, "Bob", "B1"), 2000);
        store.upsert(msg(3, "org.telegram.desktop", None, "Alice", "A2"), 3000);

        assert_eq!(store.decks.len(), 2);
        assert_eq!(store.decks[0].front().summary, "Alice");
        assert_eq!(store.decks[0].count(), 2);
        assert_eq!(store.decks[0].deadline_ms, 8000);
        assert_eq!(store.decks[1].front().summary, "Bob");
        assert_eq!(store.decks[1].count(), 1);
        assert_eq!(store.decks[1].deadline_ms, 7000);
    }

    #[test]
    fn distinct_namespaces_and_apps_never_collide() {
        let mut store = DeckStore::new();
        store.upsert(msg(1, "org.telegram.desktop", None, "Alice", "Hi"), 100);
        store.upsert(msg(2, "signal-desktop", None, "Alice", "Hi"), 200);
        store.upsert(
            msg(3, "org.telegram.desktop", Some("Alice"), "Renamed", "Hint"),
            300,
        );
        assert_eq!(store.decks.len(), 3);
    }

    #[test]
    fn replacement_across_thread_does_not_duplicate() {
        let mut store = DeckStore::new();
        store.upsert(msg(10, "org.telegram.desktop", None, "Alice", "First"), 100);
        store.upsert(
            msg(11, "org.telegram.desktop", None, "Alice", "Second"),
            200,
        );
        assert_eq!(store.decks[0].count(), 2);

        // Replace ID 11 and move it to Bob.
        store.upsert(msg(11, "org.telegram.desktop", None, "Bob", "Moved"), 300);
        assert_eq!(store.decks.len(), 2);
        assert_eq!(store.decks[0].front().summary, "Bob");
        assert_eq!(store.decks[0].count(), 1);
        assert_eq!(store.decks[1].front().summary, "Alice");
        assert_eq!(store.decks[1].count(), 1);
        assert_eq!(store.decks[1].front().id, 10);
    }

    #[test]
    fn hover_pauses_only_that_deck() {
        let mut store = DeckStore::new();
        let mut crit = msg(1, "org.telegram.desktop", None, "Alert", "Urgent");
        crit.urgency = Urgency::Critical;
        store.upsert(crit, 0);
        store.upsert(msg(2, "org.telegram.desktop", None, "Alice", "Normal"), 0);

        // Hover Alice at t=2000 (3000ms remaining).
        store.decks[0].set_hovered(true, 2000);
        assert!(!store.expire(6000)); // Alice paused, Alert has 10s deadline.
        assert_eq!(store.decks.len(), 2);

        // Leave Alice at t=6000 -> deadline becomes 9000.
        store.decks[0].set_hovered(false, 6000);
        assert!(!store.expire(8999));
        assert!(store.expire(9000));
        assert_eq!(store.decks.len(), 1);
        assert_eq!(store.decks[0].front().id, 1);
    }

    #[test]
    fn plain_text_strips_markup_and_collapses_whitespace() {
        assert_eq!(
            plain_text("<b>Hello</b><br/>  world &amp; <i>friends</i>\n\t!"),
            "Hello world & friends !"
        );
    }
}
