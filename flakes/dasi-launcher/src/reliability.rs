//! End-of-render-test checks. Requests are inspected as data, never dispatched.
use crate::presentation::SheetView;
use crate::qs_ipc::QsNotice;
use crate::state::{AsyncRequest, LauncherState, Mode};

pub fn check(state: &mut crate::state::LauncherState) {
    state.close();
    state.pending_requests.clear();
    state.qs.privacy = false;

    repeated_sessions(state);
    clipboard_privacy(state);
    inbox_privacy(state);
    navigation(state);
    editing(state);
    late_answers(state);

    state.close();
    state.pending_requests.clear();
}

// open_with reads theme metadata. Starting while closed skips that I/O and
// prevents the previous session from becoming a Back destination.
fn begin(s: &mut LauncherState, prefix: &str) {
    assert!(!s.open);
    s.start(prefix);
    s.open = true;
    assert!(s.nav_history.is_empty());
    assert_eq!((s.selected, s.scroll_offset), (0, 0));
}

fn repeated_sessions(s: &mut LauncherState) {
    for cycle in 0..32 {
        begin(s, ";");
        assert!(s.items.is_empty() && !s.preview_visible());
        assert!(matches!(
            s.pending_requests.as_slice(),
            [AsyncRequest::Cliphist(_)]
        ));
        s.pending_requests.clear();
        s.loading_clip = false;
        s.clip_entries = vec!["1\talpha".into(), "2\tbeta".into()];
        s.rebuild_items();
        s.move_selection(-1, 1);
        assert_eq!((s.selected, s.scroll_offset), (1, 1));
        s.mark_clip();
        s.toggle_preview();
        assert_eq!(s.preview_modes.get(&s.mode()).copied(), Some(false));
        match cycle % 3 {
            0 => {
                s.toggle_panel();
                assert!(s.panel.is_some());
            }
            1 => s.toggle_help(),
            _ => {
                s.start("@w ");
                s.pending_network = Some("fixture".into());
                s.rebuild_items();
                s.insert_text("jq /@? 🦀");
                assert!(s.password == "jq /@? 🦀" && s.input.is_empty());
                s.show_password = true;
                s.wifi_error = true;
            }
        }
        assert!(s.open);
        s.toggle("");
        assert!(!s.open);
        s.close();
        assert!(!s.open && !s.show_help && s.panel.is_none());
        assert!(s.pending_network.is_none() && s.password.is_empty());
        assert!(s.password_cursor == 0 && !s.show_password && !s.wifi_error);
        assert!(s.clip_entries.is_empty() && s.marked_clips.is_empty());
        assert!(s.preview_modes.is_empty() && s.nav_history.is_empty());
        assert!(s.input.is_empty() && s.cursor == 0 && s.current_prefix_sig().is_empty());
        s.pending_requests.clear();
    }
}

fn clipboard_privacy(s: &mut LauncherState) {
    begin(s, ";");
    s.loading_clip = false;
    s.clip_entries = vec![
        "7\tfixture text".into(),
        "8\t[[ binary data 42 B png 2x2 ]]".into(),
    ];
    s.rebuild_items();
    s.mark_clip();
    assert_eq!(s.marked_clips, ["7"]);
    let wide = crate::layout::compute_layout(&SheetView::new(s), 1280, 900);
    // Two frames of the same viewport must schedule just one thumbnail.
    s.queue_thumbnails(wide.visible_rows);
    s.queue_thumbnails(wide.visible_rows);
    assert_eq!(
        s.pending_requests
            .iter()
            .filter(|r| matches!(r,
                AsyncRequest::ClipThumb { clip_id, .. } if clip_id == "8"
            ))
            .count(),
        1
    );
    assert_eq!(s.items[1].name, "Image (2×2)");
    assert!(wide.preview_w > wide.list_w());
    assert_eq!(crate::layout::compute_layout(&SheetView::new(s), 560, 900).preview_w, 0);
    s.selected = 1;
    s.pending_requests.clear();
    s.toggle_preview();
    s.queue_clip_preview();
    assert!(s.pending_requests.is_empty());
    s.toggle_preview();
    s.queue_clip_preview();
    s.queue_clip_preview();
    assert!(matches!(s.pending_requests.as_slice(),
        [AsyncRequest::ClipThumb { clip_id, preview: true, .. }] if clip_id == "8"
    ));
    s.selected = 0;
    s.toggle_panel();
    s.panel.as_mut().unwrap().edit("delete");
    assert_eq!(s.panel.as_ref().unwrap().len(), 1);
    s.pending_requests.clear();
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(s.clip_preview.is_none());
    // Simulate another worker snapshot arriving during sharing.
    s.clip_entries
        .insert(0, "9\t[[ binary data 99 B png 3x3 ]]".into());
    s.rebuild_items();
    assert!(s.items.is_empty() && s.marked_clips.is_empty());
    assert!(!s.preview_visible() && !s.has_actions());
    assert!(s.pending_requests.is_empty());
    let panel = s.panel.as_ref().unwrap();
    assert!(panel.len() == 0 && !panel.title.contains("fixture"));
    s.panel_back();
    s.open_search_list(true);
    assert!(s.panel.is_none());
    s.close();
    s.qs.privacy = false;

    begin(s, ";");
    assert!(s.items.is_empty() && s.clip_thumb_requested.is_empty());
    s.loading_clip = false;
    s.clip_entries = vec!["7\told".into()];
    s.rebuild_items();
    s.toggle_panel();
    // A replacement in the same slot with the same ID isn't the old target.
    s.clip_entries[0] = "7\treplacement".into();
    s.rebuild_items();
    assert_eq!(s.panel.as_ref().unwrap().len(), 0);
    assert!(s.jump_back() && s.panel.is_none());
    assert_eq!(s.items[s.selected].name, "replacement");
    s.close();
}

fn inbox_privacy(s: &mut LauncherState) {
    s.qs.notifications.items = [11, 12, 13]
        .into_iter()
        .map(|id| QsNotice {
            id,
            sender: "fixture".into(),
            summary: format!("message {id}"),
            unread: id != 12,
            ..Default::default()
        })
        .collect();
    s.qs.notifications.count = 3;
    s.qs.notifications.unread_count = 2;
    begin(s, "@n ");
    s.open_notice_actions();
    assert!(s.action_notice.is_some());
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(s.action_notice.is_none() && s.items.is_empty());
    s.pending_requests.clear();
    s.close();
    assert!(s.pending_requests.is_empty());

    begin(s, "@n ");
    assert!(s.items.is_empty());
    s.qs.privacy = false;
    s.rebuild_items();
    assert_eq!(s.items.len(), 3);
    s.pending_requests.clear();
    s.close();
    s.close();
    let receipts: Vec<_> = s
        .pending_requests
        .iter()
        .filter_map(|r| match r {
            AsyncRequest::ReadNotices(ids) => Some(ids.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(receipts, ["11,13"]);
}

fn navigation(s: &mut LauncherState) {
    begin(s, ";");
    s.loading_clip = false;
    s.clip_entries = (1..=7).map(|id| format!("{id}\trow {id}")).collect();
    s.rebuild_items();
    s.follow_viewport(0, 0);
    assert_eq!((s.selected, s.scroll_offset), (0, 0));
    s.page_selection(100, 3);
    assert_eq!((s.selected, s.scroll_offset), (6, 4));
    s.move_selection(1, 3);
    assert_eq!((s.selected, s.scroll_offset), (0, 0));
    s.follow_viewport(4, 3);
    assert_eq!((s.selected, s.scroll_offset), (4, 4));
    s.insert_text("missing");
    s.move_selection(-1, 1);
    s.page_selection(100, 1);
    s.follow_viewport(0, 0);
    assert!(s.items.is_empty());
    assert_eq!((s.selected, s.scroll_offset), (0, 0));
    s.clear_input();
    assert_eq!(s.items.len(), 7);
    s.close();

    // Overflow the 32-entry stack, then verify every surviving query and caret.
    begin(s, "+é0");
    for i in 1..=40 {
        s.cursor = "é".len();
        let prefix = if i % 2 == 0 { '+' } else { '>' };
        s.start(&format!("{prefix}é{i}"));
    }
    assert_eq!(s.nav_history.len(), 32);
    s.toggle_help();
    assert!(s.jump_back() && !s.show_help);
    for i in (8..40).rev() {
        assert!(s.jump_back());
        assert_eq!(s.mode(), if i % 2 == 0 { Mode::Note } else { Mode::Run });
        assert_eq!(s.input, format!("é{i}"));
        assert_eq!(s.cursor, "é".len());
    }
    assert!(s.nav_history.is_empty());
    s.close();
}

fn editing(s: &mut LauncherState) {
    s.open = true;
    s.insert_text("+猫  café\u{2003}🦀");
    assert_eq!(s.mode(), Mode::Note);
    s.cursor = "猫  café\u{2003}".len();
    s.delete_text(true);
    assert_eq!((s.input.as_str(), s.cursor), ("猫  🦀", "猫  ".len()));
    s.delete_text(false);
    s.delete_text(false);
    s.insert_text("🙂");
    s.backspace();
    assert_eq!((s.input.as_str(), s.cursor), ("猫  ", "猫  ".len()));
    s.cursor = 0;
    s.backspace();
    s.delete_text(true);
    s.insert_text("@?");
    assert_eq!(s.mode(), Mode::Note);
    assert_eq!((s.input.as_str(), s.cursor), ("@?猫  ", 2));
    s.close();
}

fn late_answers(s: &mut LauncherState) {
    begin(s, "=1 km to m");
    s.start("=2 km to m");
    s.apply_qalc_result("2 km to m".into(), Some("2000 m".into()));
    s.apply_qalc_result("1 km to m".into(), Some("1000 m".into()));
    assert!(s.calculator_answer());
    assert_eq!(s.items[0].name, "2000 m");
    s.close();
    begin(s, "=6*7");
    s.apply_qalc_result("2 km to m".into(), None);
    assert!(s.calculator_answer());
    assert_eq!(s.items[0].name, "42");
}

// Expected destinations are independent of the runtime intent registry. Check
// both surfaces: aliases, favorites and device detail differ between them.
// Compare directory filtering with Search without parsing multiword phrases as @ paths.
pub fn filter_controls(state: &mut LauncherState, query: &str) {
    state.start("@");
    state.input = query.into();
    state.cursor = query.len();
    state.rebuild_items();
}

pub fn rankings(s: &mut LauncherState) {
    let mut seen = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    for (key, phrases) in [
        (
            "cmd:Wi-Fi",
            "wifi settings|wi fi off|wi-fi on|turn off wifi|turn on wi-fi|connect to network|copy ip|ip address|local ip|enable wifi|disable wifi|disconnect network|wireless settings|network connection|wifi networks|network settings|copy local ip|show ip address|ipv4 address|internet settings|wifii settings|wfii settings",
        ),
        (
            "cmd:Bluetooth",
            "blue tooth|bluetooth on|bt off|turn off bluetooth|toggle bluetooth|pair device|pair new device|paired devices|scan for devices|enable bluetooth|bluetooth settings|connect bluetooth|disconnect bluetooth|bluetooth devices|add bluetooth device|connect headphones|pair headphones|scan bluetooth|pair bt device|bluetoth|bluetooh settings",
        ),
        (
            "cmd:Power & display",
            "lock screen|sign out|log out|power off|shut down|end session|battery saver|power profile|power settings|performance mode|battery status|battery life|energy saver|lock session|restart computer|reboot computer|shut down computer|sleep computer|suspend system|restart|shutdown",
        ),
        (
            "mode:@display",
            "refresh rate|night shift|blue light|night light|blue light filter|color temperature|colour temperature|screen brightness|monitor settings|screen settings|display refresh rate|change refresh rate|adjust brightness|night light on|warm screen|dipslay settings",
        ),
        (
            "cmd:Audio",
            "mute mic|mute microphone|unmute mic|mic off|mute speakers|audio input|sound settings|volume mixer|switch output|audio settings|audio output|sound input|sound output device|switch audio output|speaker volume|mute audio|unmute speakers|microphone settings|adjust volume|change volume",
        ),
        (
            "mode:@theme",
            "dark mode|light mode|dark theme|light theme|color scheme|colour scheme|change theme|switch theme|theme settings|color palette|colour palette|dark appearance|switch light mode",
        ),
        (
            "cmd:Notifications",
            "notification center|notification centre|notification history|unread notifications|recent notifications|show notifications|unread alerts|notification list",
        ),
        (
            "mode:@tms",
            "tmux sessions|project folders|open project|switch session",
        ),
        (
            "mode:@ssh",
            "remote login|remote hosts|ssh hosts|ssh server|tailscale peers",
        ),
    ] {
        for phrase in phrases.split('|') {
            for query in [
                phrase.to_owned(),
                phrase
                    .split_whitespace()
                    .rev()
                    .collect::<Vec<_>>()
                    .join(" "),
            ] {
                if !seen.insert(query.clone()) {
                    continue;
                }
                s.start(&query);
                for controls in [false, true] {
                    // Explicit session presets take precedence over fuzzy intent in Search.
                    if !controls && matches!(query.as_str(), "session end" | "session lock" | "session switch") {
                        let name = query.strip_prefix("session ").unwrap();
                        assert!(matches!(s.items.first().map(|r| &r.action),
                            Some(crate::state::ItemAction::ExecDetached(argv))
                                if argv == &["dasi-session", "restore", name]));
                        continue;
                    }
                    if controls {
                        filter_controls(s, &query);
                    }
                    if !s
                        .items
                        .first()
                        .is_some_and(|r| r.key == key && r.destination().is_some())
                        || s.items.iter().filter(|r| r.key == key).count() != 1
                        || s.items.iter().any(|r| r.confirm)
                    {
                        failures.push((query.clone(), controls, s.items.first().map(|r| r.key.clone())));
                    }
                }
                s.pending_requests.clear();
            }
        }
    }
    assert!(
        failures.is_empty(),
        "ranking mismatches (query, Controls, first result): {failures:?}"
    );
    assert!(seen.len() >= 200);
    println!(
        "Verified {} search phrases in Search and Controls",
        seen.len()
    );
}
