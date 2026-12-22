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
    dispatch(&mut state, HitTarget::TogglePanel, false, None);
    let (layout, _) = resolve_viewport(&mut state, 760, 492, None, None);
    let hits = layout.hit_map(&LauncherView::new(&state), &Default::default(), &mut Fixed);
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
