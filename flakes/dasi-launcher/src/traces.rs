//! Offline event traces. Never dispatch effects or start provider threads.
use crate::state::{AsyncRequest, LauncherState};

#[test]
fn navigation_and_late_results() {
    let mut state = LauncherState::fixture();
    state.start("@");
    state.open = true;
    state.move_selection(1, 5);
    let key = state.items[state.selected].key.clone();
    state.start("=");
    state.insert_text("1 km to m");
    state.start("=2 km to m");
    state.apply_qalc_result("2 km to m".into(), Some("2000 m".into()));
    state.apply_qalc_result("1 km to m".into(), Some("1000 m".into()));
    assert_eq!(state.items[0].name, "2000 m");
    assert!(state.jump_back());
    assert_eq!(state.items[state.selected].key, key);
    assert!(state.panel.is_none());
    assert!(
        state
            .pending_requests
            .iter()
            .any(|r| matches!(r, AsyncRequest::Qalc(_)))
    );
}

use crate::controller::{dispatch, resolve_viewport};
use crate::layout::{DashboardGrid, Direction::*, HitMap, HitTarget, Metrics};
use crate::presentation::LauncherView;

pub(crate) struct Fixed;
impl Metrics for Fixed {
    fn label(&mut self, text: &str, _: bool) -> f32 {
        text.len() as f32 * 6.
    }
    fn key(&mut self, text: &str) -> f32 {
        text.len() as f32 * 6.
    }
    fn metadata(&mut self, text: &str, max: f32) -> (String, f32) {
        (text.into(), (text.len() as f32 * 6.).min(max))
    }
}

#[test]
fn dashboard_focus_without_paint() {
    for (count, down) in [
        (8, vec![3, 3, 3, 4, 6, 5, 6, 7]),
        (11, vec![3, 3, 3, 4, 6, 8, 9, 10, 8, 9, 10]),
    ] {
        for (dir, expected) in [
            (Down, down),
            (Up, vec![0, 1, 2, 1, 3, 4, 4, 4, 5, 6, 7]),
            (Left, vec![2, 0, 1, 3, 4, 7, 5, 6, 10, 8, 9]),
            (Right, vec![1, 2, 0, 3, 4, 6, 7, 5, 9, 10, 8]),
        ] {
            for i in 0..count {
                assert_eq!(DashboardGrid::neighbor(i, count, dir), expected[i]);
            }
        }
    }
}

#[test]
fn stale_activation_never_targets_a_replacement() {
    let mut s = LauncherState::fixture();
    s.start("+first");
    s.open = true;
    let (layout, _) = resolve_viewport(&mut s, 1280, 800, None, None);
    let hits = layout.hit_map(&LauncherView::new(&s), &Default::default(), &mut Fixed);
    assert!(hits.targets.iter().any(|(_, t)| *t == HitTarget::Row(0)));
    s.start("+second");
    s.pending_requests.clear();
    dispatch(&mut s, HitTarget::Row(0), false, Some(hits.revision));
    assert!(s.pending_requests.is_empty());
    dispatch(&mut s, HitTarget::ActivateSelected, false, None);
    assert!(
        matches!(s.pending_requests.as_slice(), [AsyncRequest::Note(_,text)] if text=="second")
    );
}

#[derive(Debug, PartialEq)]
struct Observation {
    selected: usize,
    scroll_offset: usize,
    query: String,
    rows: Vec<String>,
    panel: bool,
    requests: Vec<std::mem::Discriminant<AsyncRequest>>,
    hits: HitMap,
}

fn scroll_trace(
    mut paint: impl FnMut(&LauncherView, &crate::layout::SheetLayout),
) -> Vec<Observation> {
    let mut s = LauncherState::fixture();
    s.start(";");
    s.open = true;
    s.loading_clip = false;
    s.clip_entries = (1..=30).map(|id| format!("{id}\trow {id}")).collect();
    s.rebuild_items();
    let mut previous = None;
    let mut trace = Vec::new();
    for (i, pixels) in [None, Some(105.), Some(105.), None, None, None, None]
        .into_iter()
        .enumerate()
    {
        match i {
            3 => s.move_selection(1, 3),
            4 => s.toggle_help(),
            5 => {
                s.toggle_help();
                s.insert_text("no match");
            }
            6 => s.clear_input(),
            _ => {}
        }
        let (layout, _) = resolve_viewport(&mut s, 800, 360, pixels, previous.as_ref());
        let view = LauncherView::new(&s);
        let hits = layout.hit_map(&view, &Default::default(), &mut Fixed);
        paint(&view, &layout);
        trace.push(Observation {
            selected: s.selected,
            scroll_offset: s.scroll_offset,
            query: s.input.clone(),
            rows: s.items.iter().map(|r| r.clip_id.clone()).collect(),
            panel: s.panel.is_some(),
            requests: s
                .pending_requests
                .iter()
                .map(std::mem::discriminant)
                .collect(),
            hits,
        });
        previous = Some(layout);
    }
    trace
}
#[test]
fn headless_scroll_resolves_once_and_survives_empty_results() {
    let trace = scroll_trace(|_, _| {});
    assert!(trace[1].selected > 0);
    assert_eq!(trace[1], trace[2]);
    assert_eq!(trace[3].selected, trace[2].selected + 1);
    assert!(
        trace[4]
            .hits
            .targets
            .iter()
            .any(|(_, t)| *t == HitTarget::HelpBody)
    );
    assert_eq!(trace[5].selected, 0);
    assert!(trace[5].hits.list_rect.is_none());
}
#[test]
fn painting_frequency_does_not_change_interactions() {
    let reference = scroll_trace(|_, _| {});
    let mut renderer = crate::render::Renderer::new(&Default::default());
    for count in [1, 3] {
        assert_eq!(
            reference,
            scroll_trace(|v, l| {
                for _ in 0..count {
                    renderer.render_sheet(v, l, 1.);
                }
            })
        );
    }
}

#[test]
fn presentation_hides_private_values() {
    let mut s = LauncherState::fixture();
    s.start(";");
    s.loading_clip = false;
    s.clip_entries = vec!["1\tsynthetic marker".into()];
    s.rebuild_items();
    assert_eq!(
        LauncherView::new(&s).sheet.items.at(0).clip_text(),
        "synthetic marker"
    );
    s.qs.privacy = true;
    s.rebuild_items();
    let view = LauncherView::new(&s);
    assert!(
        view.sheet.items.is_empty() && view.clip_preview.is_none() && view.clip_thumbs.is_none()
    );
    s.action_notice = Some(crate::qs_ipc::QsNotice {
        summary: "private title".into(),
        ..Default::default()
    });
    assert!(LauncherView::new(&s).action_notice.is_none());
    s.pending_network = Some("test".into());
    s.password = "a🦀b".into();
    s.password_cursor = 5;
    let view = LauncherView::new(&s);
    assert_eq!(view.password, "***");
    assert_eq!(view.password_cursor, 2);
}

#[test]
fn headless_menu_has_priority_and_no_stale_rows() {
    let mut state = LauncherState::fixture();
    state.start("@");
    state.open = true;
    let mut motion = crate::motion::Motion::default();
    let now = std::time::Instant::now();
    motion.frame(now, &state, 100., false);
    let settled = now + std::time::Duration::from_millis(500);
    motion.frame(settled, &state, 100., false);
    dispatch(&mut state, HitTarget::TogglePanel, false, None);
    let (layout, _) = resolve_viewport(&mut state, 760, 492, None, None);
    let frame = motion.frame(settled, &state, 100., false);
    assert!(!frame.moving, "opening Actions should not schedule animation frames");
    let hits = layout.hit_map(&LauncherView::new(&state), &frame, &mut Fixed);
    assert!(hits.targets.iter().any(|(_, t)| matches!(t, HitTarget::PanelRow(_))));
    let (bounds, _) = hits
        .targets
        .iter()
        .find(|(_, t)| *t == HitTarget::PanelBody)
        .unwrap();
    assert_eq!(
        hits.hit(bounds.x + 1., bounds.y + 1.),
        Some(HitTarget::PanelBody)
    );
    let count = state.pending_requests.len();
    dispatch(
        &mut state,
        HitTarget::PanelRow(usize::MAX),
        false,
        Some(hits.revision),
    );
    assert_eq!(state.pending_requests.len(), count);
    assert!(state.panel.is_some());
}

#[test]
fn file_generations_survive_repeated_queries_and_privacy() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.file_worker = true;
    s.start("?inv");
    let first = s.file_epoch;
    assert!(s.accept_files(first));
    s.insert_text("o");
    let second = s.file_epoch;
    s.backspace();
    assert_eq!(s.arg(), "inv");
    assert!(!s.accept_files(first) && !s.accept_files(second));
    let last = s.file_epoch;
    assert!(s.accept_files(last));
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(s.items.is_empty() && !s.accept_files(last));
    s.qs.privacy = false;
    s.rebuild_items();
    assert!(s.accept_files(s.file_epoch) && !s.accept_files(last));
    s.close();
    assert!(!s.accept_files(s.file_epoch));
}

#[test]
fn grid_clicks_match_visible_symbols_after_resize() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.emojis = (0..119).map(|i| crate::sources::EmojiEntry {
        ch: "★".into(), name_lower: format!("star {i}"), pretty: format!("Star {i}"),
    }).collect();
    s.start(":");
    s.selected = 118;
    for width in [1280, 360, 800] {
        let (sheet, _) = resolve_viewport(&mut s, width, 640, None, None);
        let grid = sheet.grid.unwrap();
        let hits = sheet.hit_map(&LauncherView::new(&s), &Default::default(), &mut Fixed);
        assert!(grid.cells().any(|(i, _)| i == s.selected));
        for (i, rect) in grid.cells() {
            assert_eq!(hits.hit(rect.x + rect.w / 2., rect.y + rect.h / 2.), Some(HitTarget::Row(i)));
        }
    }
}

#[test]
fn clipboard_filters_are_local_and_private() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.start(";type:links example");
    s.clip_entries = vec!["1\thttps://example.org".into(), "2\texample".into()];
    s.rebuild_items();
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].clip_id, "1");
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(s.items.is_empty());
}

#[test]
fn pending_files_do_not_give_web_temporary_focus() {
    use crate::state::{ItemAction, ItemKind};
    let mut s = LauncherState::fixture();
    s.open = true;
    s.file_worker = true;
    s.prefs.global_files = true;
    s.prefs.web_engines.push(crate::preferences::WebEngine {
        name: "Web".into(),
        url: "https://example.org/?q={query}".into(),
    });
    s.start("zqxinvoice.txt");
    assert!(s.loading_files && s.items.is_empty());
    assert_eq!(s.empty_message(), "Searching files…");
    assert!(s.primary_action_label().is_empty());
    s.rebuild_items(); // Still waiting after an empty cached result.
    assert!(s.items.is_empty());
    s.file_entries.push(crate::files::FileEntry::new(
        "zqxinvoice.txt".into(), "zqxinvoice.txt".into(), "root".into(),
        "/root/zqxinvoice.txt".into(), false, true, "txt".into(),
    ));
    s.loading_files = false;
    s.rebuild_items();
    assert_eq!(s.items[s.selected].kind, ItemKind::File);
    assert!(matches!(s.items.last().unwrap().action, ItemAction::WebSearch(_)));

    s.start("zqxmissing.txt");
    assert!(s.loading_files && s.items.is_empty());
    s.loading_files = false;
    s.rebuild_items();
    assert!(matches!(s.items[s.selected].action, ItemAction::WebSearch(_)));
}

#[test]
fn global_files_are_opt_in_capped_and_reversible() {
    use crate::state::{ItemKind, Mode};
    let mut s = LauncherState::fixture();
    s.open = true;
    s.file_worker = true;
    s.start("Invoice");
    assert!(!s.loading_files);
    s.prefs.global_files = true;
    s.start("In");
    assert!(!s.loading_files);
    s.start("Invoice");
    assert!(s.accept_files(s.file_epoch));
    s.loading_files = false;
    s.file_entries = (0..5).map(|i| crate::files::FileEntry::new(
        "invoice.txt".into(), "invoice.txt".into(), format!("root{i}"),
        format!("/root{i}/invoice.txt"), false, true, "txt".into(),
    )).collect();
    s.rebuild_items();
    let files: Vec<_> = s.items.iter().filter(|r| r.kind == ItemKind::File).collect();
    assert_eq!(files.len(), 3);
    assert_ne!(files[0].key, files[1].key);
    assert!(files.iter().all(|r| !r.personal()));
    s.selected = s.items.iter().position(|r| r.kind == ItemKind::File).unwrap();
    assert_eq!(s.visible_file_path(), Some("/root0/invoice.txt"));
    assert!(resolve_viewport(&mut s, 1280, 800, None, None).0.preview_w > 0);
    s.move_selection(1, 5);
    assert_eq!(s.visible_file_path(), Some("/root1/invoice.txt"));
    s.qs.privacy = true;
    assert!(s.visible_file_path().is_none());
    s.qs.privacy = false;
    s.toggle_preview();
    assert!(s.visible_file_path().is_none());
    s.toggle_preview();
    assert_eq!(s.visible_file_path(), Some("/root1/invoice.txt"));
    s.selected = s.items.iter().position(|r| r.key == "files:more").unwrap();
    assert!(!s.preview_visible());
    s.activate(s.selected, false);
    assert_eq!(s.mode(), Mode::Files);
    assert_eq!(s.items.len(), 5);
    assert!(s.visible_file_path().is_some());
    s.toggle_preview();
    assert!(s.visible_file_path().is_none());
    s.step_back();
    assert_eq!(s.mode(), Mode::Search);
    assert_eq!(s.input, "Invoice");
    assert_eq!(s.items[s.selected].key, "files:more");
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(s.file_entries.is_empty());
    assert!(!s.items.iter().any(|r| r.kind == ItemKind::File));
}

#[test]
fn snippets_search_by_name_and_copy_only_on_request() {
    let mut s = LauncherState::fixture();
    s.open = true;
    let body = "fixture-body {date} {time}";
    s.prefs.snippets.insert("Meeting notes".into(), body.into());
    s.start("snippet");
    s.selected = s.items.iter().position(|r| r.name == "Meeting notes").unwrap();
    assert!(!s.items[s.selected].personal());
    assert!(!format!("{:?}", s.items).contains(body));
    assert!(!serde_json::to_string(&s.prefs).unwrap().contains(body));
    assert!(s.copy_selected_quick());
    assert!(matches!(s.pending_requests.pop(), Some(AsyncRequest::CopySnippet(_, t)) if t == body));
    s.qs.privacy = true;
    s.rebuild_items();
    assert!(!s.items.iter().any(|r| r.name == "Meeting notes"));
}

#[test]
fn search_shortcut_toggles_but_open_is_idempotent() {
    let mut s = LauncherState::fixture();
    s.toggle("");
    assert!(s.open);
    s.toggle("");
    assert!(!s.open);
    s.open_with("");
    s.insert_text("typed query");
    s.open_with("");
    assert!(s.open);
    assert_eq!(s.input, "typed query");
    s.toggle("");
    assert!(!s.open);
}

#[test]
fn picker_refresh_is_quiet_and_preserves_surviving_networks() {
    use std::time::{Duration, Instant};
    let mut s = LauncherState::fixture();
    let net = |name: &str| crate::system::WifiNet { name: name.into(), ..Default::default() };
    s.open = true;
    s.sys.wifi.enabled = true;
    s.sys.wifi.networks = vec![net("A"), net("B"), net("C")];
    s.start("@wifi connect ");
    assert!(s.finish_scan(s.scan_generation, s.wifi_epoch, Some(s.sys.clone())));
    let now = Instant::now();
    assert!(!s.tick_scan(now + Duration::from_secs(14)));
    assert!(s.tick_scan(now + Duration::from_secs(15)));
    assert!(!s.scanning_wifi);
    assert_eq!(s.footer_hint(), "F5  Rescan");
    assert!(!s.tick_scan(now + Duration::from_secs(31)));
    let mut fresh = s.sys.clone();
    fresh.wifi.networks = vec![net("D"), net("C"), net("A")];
    assert!(s.finish_scan(s.scan_generation, s.wifi_epoch, Some(fresh)));
    assert_eq!(s.sys.wifi.networks, vec![net("A"), net("C"), net("D")]);
    assert!(s.tick_scan(now + Duration::from_secs(30)));
    assert!(!s.finish_scan(s.scan_generation, s.wifi_epoch, None));
    assert!(!s.scan_failed);
    assert_eq!(s.sys.wifi.networks.len(), 3);
    s.start("@");
    assert!(!s.tick_scan(now + Duration::from_secs(60)));
}

#[test]
fn bluetooth_renews_quietly_and_manual_refresh_reuses_discovery() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.sys.bluetooth.enabled = true;
    s.start("@bluetooth pair ");
    assert!(s.finish_scan(s.scan_generation, 0, Some(s.sys.clone())));
    assert!(s.tick_scan(std::time::Instant::now()));
    assert!(!s.discovering_bt);
    let generation = s.scan_generation;
    s.rescan();
    assert!(s.discovering_bt);
    assert_eq!(s.scan_generation, generation);
    s.close();
    assert!(!s.finish_scan(generation, 0, Some(s.sys.clone())));
    assert!(!s.tick_scan(std::time::Instant::now()));
}

#[test]
fn picker_scan_ignores_late_completion_and_allows_manual_retry() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.start("@bluetooth pair ");
    assert!(!s.discovering_bt);
    s.sys.bluetooth.enabled = true;
    s.reconcile_scan();
    assert!(s.discovering_bt);
    let old = s.scan_generation;
    s.start("@");
    s.start("@bluetooth pair ");
    assert!(!s.finish_scan(old, 0, None));
    assert!(s.discovering_bt);
    assert!(s.finish_scan(s.scan_generation, 0, Some(s.sys.clone())));
    s.reconcile_scan();
    assert!(!s.discovering_bt && !s.scan_failed);
    assert_eq!(s.footer_hint(), "F5  Rescan");
    s.rescan();
    assert!(s.discovering_bt);
    let active = s.scan_generation;
    s.rescan();
    assert_eq!(s.scan_generation, active);
    s.start("@wifi connect ");
    s.sys.wifi.enabled = true;
    s.reconcile_scan();
    assert!(s.scanning_wifi);
    assert!(s.finish_scan(s.scan_generation, 0, None));
    assert!(!s.scanning_wifi && s.scan_failed);
    assert_eq!(s.footer_hint(), "F5  Retry scan");
    s.rescan();
    assert!(s.scanning_wifi && !s.scan_failed);
    s.qs.privacy = true;
    s.reconcile_scan();
    s.rebuild_items();
    s.rescan();
    assert!(!s.scanning_wifi && !s.discovering_bt);
    assert!(s.items.is_empty() && !s.scan_failed);
}

#[test]
fn privacy_masks_previously_revealed_password_before_rebuild() {
    let mut s = LauncherState::fixture();
    s.pending_network = Some("private ssid".into());
    s.password = "a🦀b".into();
    s.password_cursor = 5;
    s.show_password = true;
    s.qs.privacy = true;
    let view = LauncherView::new(&s);
    assert!(!view.show_password);
    assert_eq!(view.password, "***");
    assert_ne!(view.pending_network, Some("private ssid"));
    assert!(!s.context_path().iter().any(|entry| entry == "private ssid"));
    s.rebuild_items();
    assert!(!s.show_password);
}

#[test]
fn thumbnails_follow_scrolled_rows_and_deduplicate() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.start(";");
    s.clip_entries = (1..=24).map(|id| format!("{id}\t[[ binary data 42 B png 3x4 ]]")).collect();
    s.rebuild_items();
    s.scroll_offset = 16;
    s.queue_thumbnails(5);
    assert!(s.clip_thumb_requested.contains(&s.items[18].clip_id));
    let count = s.pending_requests.len();
    s.queue_thumbnails(5);
    assert_eq!(s.pending_requests.len(), count);
}

#[test]
fn rejected_launch_does_not_train_ranking() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.start("@");
    let row = &mut s.items[0];
    row.key = "app:example".into();
    row.kind = crate::state::ItemKind::App;
    row.confirm = false;
    row.action = crate::state::ItemAction::LaunchApp(crate::apps::DesktopApp {
        id: "example".into(), command: vec!["example".into()], ..Default::default()
    });
    s.active_prefix.clear();
    s.input = "example".into();
    s.items[0].name = "Example".into();
    s.activate(0, false);
    let Some(AsyncRequest::Launch(ticket, ..)) = s.pending_requests.pop() else { panic!("expected launch") };
    s.finish_launch(ticket, false);
    assert!(s.prefs.history().is_empty());
    assert!(s.apps.snapshot_usage().is_empty());
}

#[test]
fn classic_click_activates_only_current_results() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.prefs.snippets.insert("Meeting notes".into(), "fixture body".into());
    s.prefs.snippets.insert("Agenda".into(), "other".into());
    s.start("snippet");
    let i = s.items.iter().position(|r| r.name == "Meeting notes").unwrap();
    let other = s.items.iter().position(|r| r.name == "Agenda").unwrap();
    s.selected = other;
    s.armed = "old confirmation".into();
    let rev = s.revision;
    dispatch(&mut s, HitTarget::Row(i), false, Some(rev.wrapping_sub(1)));
    assert_eq!(s.selected, other);
    dispatch(&mut s, HitTarget::Row(i), false, Some(rev));
    assert_eq!(s.selected, i);
    assert!(s.armed.is_empty());
    assert!(matches!(s.pending_requests.pop(), Some(AsyncRequest::CopySnippet(_, body)) if body == "fixture body"));
}

#[test]
fn classic_search_respects_privacy_motion_and_header_bounds() {
    let mut s = LauncherState::fixture();
    s.open = true;
    s.prefs.snippets.insert("Agenda".into(), "body".into());
    s.start("snippet");
    assert!(s.reduce_motion(true));
    s.preview_modes.insert(s.mode(), true);
    assert!(s.preview_visible());
    s.qs.privacy = true;
    assert!(!s.can_preview() && !s.preview_visible());
    s.qs.privacy = false;
    for width in [360, 591, 592, 1280] {
        let (sheet, _) = resolve_viewport(&mut s, width, 640, None, None);
        let view = LauncherView::new(&s);
        let hits = sheet.hit_map(&view, &Default::default(), &mut Fixed);
        let (actions, clear) = sheet.input_controls(view.has_actions);
        assert!(actions.is_none() && sheet.has_footer);
        assert_eq!(hits.hit(clear.x + 13., clear.y + 13.), Some(HitTarget::ClearInput));
    }
    s.items[0].kind = crate::state::ItemKind::Hint;
    let (sheet, _) = resolve_viewport(&mut s, 1280, 640, None, None);
    let hits = sheet.hit_map(&LauncherView::new(&s), &Default::default(), &mut Fixed);
    assert!(!hits.targets.iter().any(|(_, target)| *target == HitTarget::Row(0)));
}

#[test]
fn keep_awake_footer_stays_visible_until_the_shell_confirms() {
    let mut s = LauncherState::fixture();
    s.shell_online = true;
    s.open = true;
    s.qs.toggles.caffeine = false;
    s.start("keep awake");
    s.selected = s.items.iter().position(|row| row.key == "cmd:toggles.caffeine").unwrap();
    assert_eq!(s.primary_action_label(), "Turn on");
    s.activate(s.selected, false);
    let ticket = s.pending_requests.iter().find_map(|r| match r {
        AsyncRequest::Shell { ticket, func: "caffeine", .. } => Some(*ticket),
        _ => None,
    }).unwrap();
    assert_eq!(s.primary_action_label(), "Turn on");
    let requests = s.pending_requests.len();
    s.activate(s.selected, false);
    assert_eq!(s.pending_requests.len(), requests);
    s.effects.finish(ticket, true);
    s.qs.toggles.caffeine = true;
    s.rebuild_items();
    assert_eq!(s.primary_action_label(), "Turn off");
}

#[test]
fn learning_waits_for_restart_but_manual_changes_do_not() {
    let mut s = LauncherState::fixture();
    let id = "cmd:Wi-Fi";
    s.learn_selection((id.into(), "wifi".into()));
    s.open_with("");
    s.close();
    s.open_with("");
    assert!(!s.items.iter().any(|row| row.key == id));
    assert_eq!(s.prefs.history(), ["wifi"]);
    s.ranking = s.prefs.ranking(crate::preferences::now(), &s.apps.snapshot_usage());
    s.rebuild_items();
    assert_eq!(s.items[0].key, id);
    s.reset_ranking(id);
    s.rebuild_items();
    assert!(!s.items.iter().any(|row| row.key == id));
    s.prefs.favorites.push(id.into());
    s.rebuild_items();
    assert_eq!(s.items[0].key, id);
}

#[test]
fn rapid_search_edits_keep_the_first_row_anchored() {
    use std::time::{Duration, Instant};
    let mut s = LauncherState::fixture();
    s.open = true;
    s.file_worker = true;
    s.prefs.global_files = true;
    s.prefs.snippets.insert("Invoice".into(), "fixture".into());
    s.start("in");
    let mut motion = crate::motion::Motion::default();
    let now = Instant::now();
    let mut sample = |s: &mut LauncherState, ms| {
        let (sheet, _) = resolve_viewport(s, 1280, 800, None, None);
        let y = sheet.row_y(s.selected, s.active_row_height() as f32);
        let frame = motion.frame(now + Duration::from_millis(ms), s, y.unwrap_or_default(), false);
        assert_eq!((frame.selection, frame.selection_alpha), (0., 1.));
        y
    };
    let first = sample(&mut s, 0).unwrap();
    s.insert_text("v");
    assert_eq!(sample(&mut s, 8), Some(first));
    s.file_entries.push(crate::files::FileEntry::new(
        "invoice.txt".into(), "invoice.txt".into(), "root".into(),
        "/root/invoice.txt".into(), false, true, "txt".into(),
    ));
    s.loading_files = false;
    s.rebuild_items();
    assert_eq!(sample(&mut s, 12), Some(first));
    let old_epoch = s.file_epoch;
    s.insert_text("oice.txt");
    assert!(s.loading_files && !s.accept_files(old_epoch));
    assert_eq!(sample(&mut s, 20), Some(first));
    assert_eq!(s.items[s.selected].key, "/root/invoice.txt");
    assert_ne!(s.footer_hint(), "Searching files…");
    s.insert_text("x");
    assert_eq!(sample(&mut s, 21), None);
    assert!(s.file_entries.is_empty());
    s.backspace();
    s.file_entries.push(crate::files::FileEntry::new(
        "invoice.txt".into(), "invoice.txt".into(), "root".into(),
        "/root/invoice.txt".into(), false, true, "txt".into(),
    ));
    s.loading_files = false;
    s.rebuild_items();
    assert_eq!(sample(&mut s, 24), Some(first));
}
