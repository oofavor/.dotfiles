use crate::{
    config::{Rgba as Color, Theme},
    engine::DaemonApp,
    layout::HitTarget,
    presentation::{LauncherView, Mode},
};
use gpui::{prelude::*, *};
mod footer;
mod results;
use results::Images;

fn color(c: Color) -> Rgba {
    rgba(u32::from_be_bytes([c.r, c.g, c.b, c.a]))
}
fn muted(t: &Theme) -> Rgba {
    color(t.dim.mix(t.fg, 0.28))
}
fn line(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}
fn bar() -> Div {
    div().flex().items_center().gap_2().min_w_0()
}

pub struct Launcher {
    engine: DaemonApp,
    focus: FocusHandle,
    images: Images,
    wheel: f32,
    width: i32,
    height: i32,
}

impl Launcher {
    pub fn new(
        engine: DaemonApp,
        events: async_channel::Receiver<crate::engine::Wake>,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let Ok(close) = this.update(cx, |this, cx| {
                    let was_open = this.engine.state.open;
                    let dirty = this.engine.wake(event);
                    if dirty && this.engine.state.open {
                        this.update_viewport();
                        cx.notify();
                    }
                    was_open && !this.engine.state.open
                }) else {
                    break;
                };
                if close {
                    cx.update(|cx| {
                        for handle in cx.windows() {
                            let _ = handle.update(cx, |_, window, _| window.remove_window());
                        }
                    });
                }
            }
        })
        .detach();
        Self {
            engine,
            focus,
            images: Images::default(),
            wheel: 0.,
            width: 760,
            height: 492,
        }
    }
    pub fn mount(&mut self, prefix: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.engine.open(prefix);
        window.focus(&self.focus, cx);
        self.update_viewport();
    }
    pub fn closed(&mut self) {
        self.engine.close_window();
        self.images = Images::default();
        self.wheel = 0.;
    }
    pub fn command(
        &mut self,
        command: &crate::ipc::Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::ipc::Op;
        match command.cmd {
            Op::Open => self.engine.open(&command.prefix),
            Op::Toggle => self.engine.toggle(&command.prefix),
            Op::Close | Op::Quit => self.engine.close_window(),
        }
        self.changed(window, cx);
        self.engine.state.open
    }
    fn update_viewport(&mut self) {
        self.engine.viewport(self.width, self.height);
    }
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.engine.state.open {
            self.update_viewport();
            cx.notify();
        } else {
            window.remove_window();
        }
    }
    fn click(
        &mut self,
        target: HitTarget,
        shift: bool,
        revision: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.engine.click(target, shift, revision);
        self.changed(window, cx);
    }
    fn button(
        v: &LauncherView,
        id: &'static str,
        label: impl Into<SharedString>,
        target: HitTarget,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let rev = v.revision;
        let label = label.into();
        let accessible = match id {
            "back" => SharedString::from("Back"),
            "clear" => SharedString::from("Clear input"),
            "help" if !v.sheet.show_help => SharedString::from("Keyboard shortcuts"),
            _ => label.clone(),
        };
        let surface = color(v.theme.surface);
        bar()
            .id(id)
            .role(Role::Button)
            .aria_label(accessible)
            .cursor_pointer()
            .flex_shrink_0()
            .h(px(30.))
            .px_2()
            .text_sm()
            .rounded_md()
            .hover(move |d| d.bg(surface))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.click(target.clone(), event.modifiers().shift, rev, w, cx)
            }))
            .child(label)
    }
    fn header(v: &LauncherView, layout: &crate::layout::SheetLayout, cx: &Context<Self>) -> Div {
        let t = v.theme;
        let (label, value, caret, hint) = if v.sheet.show_help {
            (
                "Shortcuts",
                v.help_query.as_str(),
                v.help_query.len(),
                "Filter shortcuts",
            )
        } else if let Some(menu) = &v.panel {
            (
                menu.title,
                menu.query.as_str(),
                menu.query.len(),
                if menu.editing_alias() {
                    "Enter an alias"
                } else if menu.confirming {
                    "Confirm action"
                } else {
                    "Filter actions"
                },
            )
        } else if let Some(network) = v.pending_network {
            (
                network,
                v.password.as_ref(),
                v.password_cursor,
                "Wi-Fi password",
            )
        } else if let Some(summary) = v.action_notice {
            (v.mode_label, summary, summary.len(), "")
        } else {
            (
                v.mode_label,
                v.input.as_str(),
                v.cursor,
                v.placeholder.as_str(),
            )
        };
        let (left, right) = value.split_at_checked(caret).unwrap_or((value, ""));
        let mut row = bar()
            .h(px(crate::layout::INPUT_H as f32))
            .px_4()
            .flex_shrink_0()
            .border_b_1()
            .border_color(color(t.hairline));
        if v.sheet.show_help || v.panel.is_some() || v.can_step_back || v.pending_network.is_some()
        {
            let target = if v.sheet.show_help {
                HitTarget::ToggleHelp
            } else if v.panel.is_some() {
                HitTarget::PanelBack
            } else {
                HitTarget::Back
            };
            row = row.child(Self::button(v, "back", "←", target, cx));
        } else {
            row = row.child(
                bar()
                    .w(px(26.))
                    .justify_center()
                    .font_family("Material Symbols Rounded")
                    .text_size(px(20.))
                    .text_color(muted(t))
                    .child("\u{e8b6}"),
            );
        }
        let mut field = bar()
            .id("editor")
            .role(Role::TextInput)
            .aria_label(if v.pending_network.is_some() {
                "Wi-Fi password".to_string()
            } else {
                format!("{label}: {value}")
            })
            .flex_1()
            .overflow_hidden()
            .gap_0()
            .text_size(px(20.))
            .whitespace_nowrap();
        if v.action_notice.is_some() && v.panel.is_none() && !v.sheet.show_help {
            field = field.child(line(value.to_owned()));
        } else {
            field = field
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .overflow_hidden()
                        .min_w_0()
                        .child(div().flex_shrink_0().child(left.to_owned())),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .w(px(2.))
                        .h(px(22.))
                        .when(!v.sheet.dashboard, |d| d.bg(color(t.accent))),
                )
                .child(line(right.to_owned()));
            if value.is_empty() {
                field = field.child(line(hint.to_owned()).text_color(muted(t)).ml_1());
            } else if v.panel.is_none()
                && !v.sheet.show_help
                && v.pending_network.is_none()
                && right.is_empty()
            {
                field = field.child(line(v.suggestion.clone()).text_color(muted(t)));
            }
        }
        row = row
            .when(
                v.pending_network.is_some() || v.panel.is_some() || v.sheet.show_help,
                |d| {
                    d.child(
                        line(label.to_owned())
                            .max_w(relative(0.28))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(color(t.surface))
                            .text_color(color(t.accent))
                            .text_sm(),
                    )
                },
            )
            .child(field);
        if let Some(position) = v.result_position(layout.sheet_w, layout.max_rows) {
            row = row.child(
                line(position)
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(muted(t)),
            );
        }
        if v.pending_network.is_some() && !v.privacy {
            row = row.child(Self::button(
                v,
                "visibility",
                if v.show_password { "Hide" } else { "Show" },
                HitTarget::TogglePasswordVis,
                cx,
            ));
        } else if !value.is_empty()
            && v.action_notice.is_none()
            && v.panel.is_none()
            && !v.sheet.show_help
            && v.pending_network.is_none()
        {
            row = row.child(Self::button(v, "clear", "×", HitTarget::ClearInput, cx));
        }
        if v.is_loading || v.discovering_bt || v.scanning_wifi {
            row = row.child(line("…").text_color(color(t.accent)));
        }
        row
    }
    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.wheel -= f32::from(event.delta.pixel_delta(px(36.)).y);
        let steps = (self.wheel / 36.).trunc() as isize;
        if steps == 0 {
            return;
        }
        self.wheel -= steps as f32 * 36.;
        let s = &mut self.engine.state;
        if s.show_help {
            s.scroll_help(steps);
        } else if let Some(menu) = &mut s.panel {
            menu.step(steps);
        } else if !s.dashboard() && s.pending_network.is_none() {
            let columns = self
                .engine
                .layout()
                .and_then(|l| l.grid)
                .map_or(1, |g| g.columns);
            let cap = self.engine.layout().map_or(8, |l| l.max_rows);
            self.engine
                .state
                .page_selection(steps * columns as isize, cap);
        }
        self.update_viewport();
        cx.notify();
    }
}
impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        if (w as i32, h as i32) != (self.width, self.height) {
            self.width = w as i32;
            self.height = h as i32;
            self.engine.resize(self.width, self.height);
        }
        let v = LauncherView::new(&self.engine.state);
        let t = v.theme;
        let layout = self.engine.layout().unwrap();
        let body = Self::body(&v, layout, w, h, &mut self.images, cx);
        self.images.finish(window, cx);
        div()
            .id("launcher")
            .font_family("Geist")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(18.))
            .border_1()
            .border_color(color(t.outline))
            .bg(color(t.panel_bg))
            .text_color(color(t.fg))
            .text_size(px(14.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.engine.key(event);
                this.changed(window, cx);
                cx.stop_propagation();
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    this.engine.drag(event.position.x);
                    cx.notify();
                } else {
                    this.engine.release();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.engine.release()),
            )
            .on_scroll(cx.listener(Self::wheel))
            .child(Self::header(&v, layout, cx))
            .child(body)
            .child(Self::footer(&v, layout, window, cx))
    }
}

// Exercise the real key routing and render each step, without activating results.
pub fn check_ui(root: Entity<Launcher>, window: &mut Window, index: usize) {
    const STEPS: &[&[&str]] = &[
        &["alt-1", "@"],
        &["down"],
        &["ctrl-/"],
        &["a"],
        &["escape", "alt-3"],
        &["right"],
        &["alt-1", ":"],
        &["alt-1", "="],
        &["alt-1", ">"],
        &["alt-1", "+"],
        &["alt-1", "?"],
        &["alt-1", "a", "b", "left", "backspace"],
    ];
    window.on_next_frame(move |window, cx| {
        let Some(keys) = STEPS.get(index) else {
            eprintln!("GPUI keyboard checks passed");
            window.remove_window();
            return;
        };
        for key in *keys {
            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
        }
        let state = &root.read(cx).engine.state;
        let ok = match index {
            0 => state.mode() == Mode::Controls,
            1 => state.selected == 1,
            2 => state.show_help,
            3 => state.help_query == "a",
            4 => state.dashboard(),
            5 => state.selected == 1,
            6 => state.mode() == Mode::Emoji,
            7 => state.mode() == Mode::Calc,
            8 => state.mode() == Mode::Run,
            9 => state.mode() == Mode::Note,
            10 => state.mode() == Mode::Files,
            _ => state.input == "b" && state.cursor == 0,
        };
        if !ok {
            eprintln!("GPUI keyboard check failed at step {}", index + 1);
            std::process::exit(1);
        }
        check_ui(root, window, index + 1);
    });
}
