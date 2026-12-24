//! Classic screen composition. Layout and input consume the resolved policy.
use crate::state::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RowPress {
    #[default]
    Activate,
    Select,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileContent {
    Symbol,
    IconLabel,
}

#[derive(Clone, Copy, Debug)]
pub struct GridSpec {
    pub content: TileContent,
    pub list_on_preview: bool,
    pub min_width: u16,
    pub min_height: u16,
    pub label: &'static str,
}

#[derive(Clone, Copy, Default)]
pub enum InputEdge {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Default)]
pub enum ActionsPlacement {
    #[default]
    Footer,
    Inline,
}

#[derive(Clone, Copy)]
pub struct SheetSpec {
    pub max_width: i32,
    pub body_limit: Option<i32>,
    pub centered: bool,
    pub input: InputEdge,
    pub actions: ActionsPlacement,
    pub preview_left: bool,
    pub selection_radius: f32,
    pub accent_mix: f32,
}

impl Default for SheetSpec {
    fn default() -> Self {
        Self {
            max_width: 760,
            body_limit: None,
            centered: false,
            input: InputEdge::Top,
            actions: ActionsPlacement::Footer,
            preview_left: false,
            selection_radius: 10.,
            accent_mix: 0.04,
        }
    }
}

#[derive(Default)]
pub struct ScreenPolicy {
    pub sheet: SheetSpec,
    pub instant: bool,
    pub stop_at_edges: bool,
    pub row_press: RowPress,
    pub preview_by_default: bool,
    pub grid: Option<GridSpec>,
}

impl ScreenPolicy {
    pub fn for_mode(mode: Mode) -> Self {
        let mut policy = Self::default();
        if mode == Mode::Emoji {
            policy.grid = Some(GridSpec {
                content: TileContent::Symbol,
                list_on_preview: false,
                min_width: 54,
                min_height: 52,
                label: "Symbols and emoji",
            });
        }
        policy
    }

    /// Overlays need the full footer and normal input location, not a different result policy.
    pub fn with_standard_sheet(mut self) -> Self {
        self.sheet = SheetSpec::default();
        self
    }
}
