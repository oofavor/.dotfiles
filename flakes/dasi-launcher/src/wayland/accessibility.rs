//! Publish only the visible surface. Route AT-SPI clicks through the same
//! activation and confirmation checks as pointer input, on the Wayland thread.
use crate::layout::{HitMap, HitTarget};
use crate::state::{ItemAction, LauncherState};
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Live, Node,
    NodeId, Role, TreeId, TreeInfo, TreeUpdate,
};
use calloop::channel::Sender;
use std::sync::atomic::{AtomicU64, Ordering};

const ROOT: NodeId = NodeId(0);
const EDIT: NodeId = NodeId(1);
const STATUS: NodeId = NodeId(2);
const GRID: NodeId = NodeId(3);
static NEXT: AtomicU64 = AtomicU64::new(4);

pub(super) enum Event {
    Refresh,
    Click(NodeId),
}
struct Handler(Sender<Event>);
impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let _ = self.0.send(Event::Refresh);
        None
    }
}
impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        if request.action == Action::Click && request.target_tree == TreeId::ROOT {
            let _ = self.0.send(Event::Click(request.target_node));
        }
    }
}
struct Deactivate;
impl DeactivationHandler for Deactivate {
    fn deactivate_accessibility(&mut self) {}
}

#[derive(PartialEq)]
struct Control {
    target: HitTarget,
    label: String,
    action: Option<ItemAction>,
}

pub(super) struct Surface {
    pub adapter: accesskit_unix::Adapter,
    controls: Vec<(NodeId, Control)>,
}
impl Surface {
    pub fn new(tx: Sender<Event>) -> Self {
        Self {
            adapter: accesskit_unix::Adapter::new(Handler(tx.clone()), Handler(tx), Deactivate),
            controls: vec![],
        }
    }
    pub fn target(&self, id: NodeId) -> Option<HitTarget> {
        self.controls
            .iter()
            .find(|(node, _)| *node == id)
            .map(|(_, c)| c.target.clone())
    }
    pub fn update(&mut self, state: &LauncherState, hits: &HitMap) {
        self.adapter
            .update_if_active(|| build_tree(state, hits, &mut self.controls));
    }
}

fn build_tree(
    state: &LauncherState,
    hits: &HitMap,
    previous: &mut Vec<(NodeId, Control)>,
) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("Dasi Launcher");
    root.push_child(EDIT);
    let mut edit = Node::new(Role::SearchInput);
    let mut status = String::new();
    if state.pending_network.is_some() {
        edit.set_role(Role::PasswordInput);
        edit.set_label("Wi-Fi password");
        if state.wifi_error {
            status = "Enter a password to connect".into();
        }
    } else if state.show_help {
        edit.set_label("Find shortcuts");
        edit.set_value(state.help_query.clone());
        status = state
            .help_bindings()
            .into_iter()
            .map(|(group, k, v)| format!("{group}, {k}: {v}"))
            .collect::<Vec<_>>()
            .join("; ");
        if status.is_empty() {
            status = "No matching shortcuts".into();
        }
    } else if let Some(panel) = &state.panel {
        edit.set_label(panel.title.clone());
        edit.set_value(panel.query.clone());
        if panel.len() == 0 {
            status = panel.empty_message().into();
        }
    } else if state.dashboard() {
        edit.set_label(
            "Search apps and commands. Dashboard: arrows to navigate or adjust, Space to toggle.",
        );
        edit.set_value(state.input.clone());
    } else if let Some(notice) = &state.action_notice {
        edit.set_role(Role::ListBox);
        edit.set_label(format!(
            "Actions for {}",
            if notice.summary.is_empty() {
                &notice.sender
            } else {
                &notice.summary
            }
        ));
    } else {
        edit.set_label(state.mode_label());
        edit.set_value(state.input.clone());
        if state.items.is_empty() {
            status = state.empty_message();
        } else if let Some(item) = state.items.get(state.selected)
            && item.kind == crate::state::ItemKind::Hint
        {
            // Noninteractive calculator feedback has no row hit target.
            status = item.name.clone();
        }
    }
    let mut nodes = vec![];
    let mut controls = vec![];
    let mut grid = Node::new(Role::Grid);
    if let Some(label) = hits.grid_label { grid.set_label(label); }
    let mut grid_rows: Vec<(NodeId, Node, f32)> = Vec::new();
    for (bounds, target) in &hits.targets {
        if state.show_help && !matches!(target, HitTarget::ToggleHelp) {
            continue;
        }
        if state.panel.is_some()
            && !matches!(
                target,
                HitTarget::PanelRow(_) | HitTarget::PanelBack | HitTarget::TogglePanel
            )
        {
            continue;
        }
        let mut selected = false;
        let mut action = None;
        let label = match target {
            HitTarget::Row(i) => {
                let item = &state.items[*i];
                selected = state.selected == *i;
                action = Some(item.action.clone());
                let label = format!("{} {} {}", item.display_title(), item.detail, item.badge);
                if state.screen_policy().row_press == crate::experience::RowPress::Select {
                    format!("Select {label}")
                } else {
                    label
                }
            }
            HitTarget::PanelRow(i) => {
                let Some(p) = &state.panel else { continue };
                let Some(choice) = p.choice(*i) else { continue };
                selected = p.selected == *i;
                if selected && p.confirming {
                    format!("Confirm {}: {}", choice.label, p.title)
                } else if p.query.is_empty() && !p.standalone {
                    format!("{}, {}", choice.group(), choice.label)
                } else {
                    choice.label.clone()
                }
            }
            HitTarget::TogglePanel => if state.panel.is_some() { "Close actions" } else { "Open actions" }.into(),
            HitTarget::ConfirmDelete => {
                action = state.items.get(state.selected).map(|i| i.action.clone());
                "Confirm delete".into()
            }
            HitTarget::ToggleHelp => "Toggle keyboard shortcuts".into(),
            HitTarget::TogglePreview => "Toggle preview".into(),
            HitTarget::Back if state.pending_network.is_some() || !state.armed.is_empty() => {
                "Cancel".into()
            }
            HitTarget::PanelBack if state.panel.as_ref().is_some_and(|p| p.confirming) => {
                "Cancel".into()
            }
            HitTarget::Back | HitTarget::PanelBack => "Back".into(),
            HitTarget::ClearInput => "Clear search".into(),
            HitTarget::TogglePasswordVis => if state.show_password {
                "Hide password"
            } else {
                "Show password"
            }
            .into(),
            HitTarget::ActivateSelected => {
                action = state.items.get(state.selected).map(|i| i.action.clone());
                state.primary_action_label()
            }
            HitTarget::PanelBody | HitTarget::HelpBody | HitTarget::LevelBar { .. } => {
                continue;
            }
        };
        let control = Control {
            label,
            target: target.clone(),
            action,
        };
        let id = previous
            .iter()
            .find(|(_, old)| *old == control)
            .map_or_else(
                || NodeId(NEXT.fetch_add(1, Ordering::Relaxed)),
                |(id, _)| *id,
            );
        let cell = hits.grid_label.is_some() && matches!(target, HitTarget::Row(_));
        let mut node = Node::new(if cell { Role::GridCell } else { Role::Button });
        if cell {
            node.set_selected(selected);
            if grid_rows.last().is_none_or(|r| r.2 != bounds.y) {
                let row = NodeId(NEXT.fetch_add(1, Ordering::Relaxed));
                grid.push_child(row);
                grid_rows.push((row, Node::new(Role::Row), bounds.y));
            }
            grid_rows.last_mut().unwrap().1.push_child(id);
        } else {
            root.push_child(id);
        }
        node.set_label(control.label.clone());
        node.set_bounds(accesskit::Rect::new(
            bounds.x as f64,
            bounds.y as f64,
            (bounds.x + bounds.w) as f64,
            (bounds.y + bounds.h) as f64,
        ));
        node.add_action(Action::Click);
        if selected {
            status = if state.panel.is_some() || state.armed.is_empty() {
                control.label.clone()
            } else {
                format!(
                    "{}. {} with Enter. Esc to cancel.",
                    control.label,
                    state.primary_action_label()
                )
            };
            edit.set_active_descendant(id);
        }
        nodes.push((id, node));
        controls.push((id, control));
    }
    if !grid_rows.is_empty() {
        root.push_child(GRID);
        nodes.push((GRID, grid));
        nodes.extend(grid_rows.into_iter().map(|(id, row, _)| (id, row)));
    }
    *previous = controls;
    let mut live = Node::new(Role::Status);
    live.set_live(Live::Polite);
    live.set_label(status);
    root.push_child(STATUS);
    nodes.extend([(STATUS, live), (EDIT, edit), (ROOT, root)]);
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: EDIT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::resolve_viewport;
    use crate::presentation::LauncherView;
    use crate::traces::Fixed;

    #[test]
    fn search_keyboard_tracks_the_active_descendant() {
        let mut s = LauncherState::fixture();
        s.open = true;
        for name in ["Agenda", "Meeting"] {
            s.prefs.snippets.insert(name.into(), "body".into());
        }
        s.start("snippet");
        let mut controls = Vec::new();
        s.move_selection(1, 5);
        for index in [1, 0] {
            assert_eq!(s.selected, index);
            let (sheet, _) = resolve_viewport(&mut s, 1280, 800, None, None);
            let hits = sheet.hit_map(&LauncherView::new(&s), &Default::default(), &mut Fixed);
            let tree = build_tree(&s, &hits, &mut controls);
            let edit = &tree.nodes.iter().find(|(id, _)| *id == EDIT).unwrap().1;
            let (id, _) = controls.iter().find(|(_, c)| c.target == HitTarget::Row(index)).unwrap();
            assert_eq!(edit.active_descendant(), Some(*id));
            assert!(controls.iter().any(|(_, c)| c.target == HitTarget::ActivateSelected));
            s.move_selection(-1, sheet.visible_rows);
        }
    }

    #[test]
    fn visible_actions_share_bounds_and_never_announce_passwords() {
        let mut state = LauncherState::fixture();
        state.start("+note");
        let (sheet, _) = resolve_viewport(&mut state, 760, 492, None, None);
        let hits = sheet.hit_map(&LauncherView::new(&state), &Default::default(), &mut Fixed);
        let mut controls = Vec::new();
        let tree = build_tree(&state, &hits, &mut controls);
        let (id, _) = controls
            .iter()
            .find(|(_, c)| c.target == HitTarget::Row(0))
            .unwrap();
        let node = &tree.nodes.iter().find(|(i, _)| i == id).unwrap().1;
        let bounds = node.bounds().unwrap();
        let x = ((bounds.x0 + bounds.x1) * 0.5) as f32;
        let y = ((bounds.y0 + bounds.y1) * 0.5) as f32;
        assert_eq!(hits.hit(x, y), Some(HitTarget::Row(0)));
        state.pending_network = Some("fixture".into());
        state.password = "private fixture".into();
        state.show_password = true;
        state.rebuild_items();
        let (sheet, _) = resolve_viewport(&mut state, 760, 492, None, None);
        let hits = sheet.hit_map(&LauncherView::new(&state), &Default::default(), &mut Fixed);
        let tree = build_tree(&state, &hits, &mut controls);
        let edit = &tree.nodes.iter().find(|(id, _)| *id == EDIT).unwrap().1;
        assert_eq!(edit.role(), Role::PasswordInput);
        assert!(edit.value().is_none());
        assert!(
            !controls
                .iter()
                .any(|(_, c)| c.label.contains("private fixture"))
        );
    }
}
