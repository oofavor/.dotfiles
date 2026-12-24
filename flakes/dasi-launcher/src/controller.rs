//! The update step runs before publishing geometry, independently of paint.
use crate::experience::RowPress;
use crate::layout::{DashboardGrid, Direction, HitTarget, SheetLayout, layout_at};
use crate::presentation::SheetView;
use crate::state::{
    LauncherState,
    dashboard::{LIGHT, VOLUME},
};

pub fn resolve_viewport(
    state: &mut LauncherState,
    width: i32,
    height: i32,
    pixels: Option<f32>,
    previous: Option<&SheetLayout>,
) -> (SheetLayout, bool) {
    let mut layout = layout_at(&SheetView::new(state), width, height, pixels);
    let changed = pixels.is_some()
        && previous.is_none_or(|old| {
            old.scroll_y != layout.scroll_y
                || old.first_full != layout.first_full
                || old.visible_rows != layout.visible_rows
        });
    if changed {
        let selected = state.selected;
        state.follow_viewport(layout.first_full, layout.visible_rows);
        if selected != state.selected {
            layout = layout_at(&SheetView::new(state), width, height, pixels);
        }
    }
    if !state.show_help
        && !state.dashboard()
        && state.panel.is_none()
        && state.pending_network.is_none()
        && !state.items.is_empty()
    {
        state.viewport_y = Some(layout.scroll_y);
        state.scroll_offset = layout.first_full;
        state.queue_thumbnails(layout.visible_rows);
    }
    if let Some(panel) = &mut state.panel {
        panel.first_visible = panel.viewport_start(layout.panel_capacity());
    }
    if state.show_help {
        let (rows, columns) = layout.help_grid();
        state.help_offset = state
            .help_offset
            .min(state.help_bindings().len().saturating_sub(rows * columns));
    }
    (layout, changed)
}

pub fn move_dashboard(state: &mut LauncherState, dir: Direction, fine: bool) {
    let i = state.selected;
    if matches!(i, VOLUME | LIGHT) && matches!(dir, Direction::Left | Direction::Right) {
        let step = if fine { 1 } else { 5 };
        state.dashboard_step(
            i,
            if matches!(dir, Direction::Right) {
                step
            } else {
                -step
            },
        );
    } else {
        state.selected = DashboardGrid::neighbor(i, state.items.len(), dir);
    }
}

// A platform target is meaningful only in the result snapshot it was built for.
// Direct keyboard intents refer to the current selection instead.
pub fn dispatch(s: &mut LauncherState, target: HitTarget, shift: bool, revision: Option<u64>) {
    if !s.open || revision.is_some_and(|r| r != s.revision) {
        return;
    }
    match target {
        HitTarget::TogglePanel => s.toggle_panel(),
        HitTarget::ToggleHelp => s.toggle_help(),
        HitTarget::TogglePreview => s.toggle_preview(),
        HitTarget::PanelBack => s.panel_back(),
        HitTarget::PanelRow(i) => {
            if let Some(menu) = &mut s.panel
                && i < menu.len()
            {
                menu.select(i);
                s.run_panel_action();
            }
        }
        HitTarget::Back => s.step_back(),
        HitTarget::ClearInput => s.clear_input(),
        HitTarget::TogglePasswordVis => s.show_password = !s.qs.privacy && !s.show_password,
        HitTarget::Row(i) if s.panel.is_none() && !s.show_help => match s.screen_policy().row_press {
            RowPress::Activate => s.activate(i, shift),
            RowPress::Select => {
                if s.pending_network.is_none()
                    && s.items.get(i).is_some_and(|row| row.kind != crate::state::ItemKind::Hint)
                {
                    s.armed.clear();
                    s.selected = i;
                }
            }
        },
        HitTarget::ConfirmDelete if s.armed == "Delete" => s.activate(s.selected, true),
        HitTarget::ActivateSelected => s.activate(s.selected, shift),
        _ => {}
    }
}
