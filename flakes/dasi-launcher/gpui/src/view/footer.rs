use super::*;
use crate::layout;

// Measure with the same fonts that will draw the keycaps. The controller's
// footer fitter decides action order, targets, compact mode and truncation.
struct Metrics<'a>(&'a WindowTextSystem);
impl Metrics<'_> {
    fn width(&self, text: &str, size: f32, mono: bool, bold: bool) -> f32 {
        let style = TextStyle {
            font_family: if mono { "Geist Mono" } else { "Geist" }.into(),
            font_weight: if bold {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            },
            ..Default::default()
        };
        let text = text.replace('\n', " ");
        let run = style.to_run(text.len());
        self.0
            .shape_line(text.into(), px(size), &[run], None)
            .width
            .into()
    }
}
impl layout::Metrics for Metrics<'_> {
    fn label(&mut self, text: &str, primary: bool) -> f32 {
        self.width(text, 12., false, primary)
    }
    fn key(&mut self, text: &str) -> f32 {
        self.width(text, 10.5, true, true)
    }
    fn metadata(&mut self, text: &str, max: f32) -> (String, f32) {
        (text.into(), self.width(text, 12.5, false, false).min(max))
    }
}
fn keycap(t: &Theme, key: &str) -> Div {
    bar()
        .flex_shrink_0()
        .justify_center()
        .rounded(px(5.))
        .px(px(4.))
        .h(px(20.))
        .border_1()
        .border_color(color(t.outline))
        .bg(color(t.surface))
        .font_family("Geist Mono")
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(10.5))
        .text_color(muted(t))
        .child(key.to_owned())
}
impl Launcher {
    pub(super) fn footer(
        v: &LauncherView,
        sheet: &layout::SheetLayout,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let t = v.theme;
        let footer = layout::footer(
            v,
            sheet,
            &Default::default(),
            &mut Metrics(window.text_system()),
        );
        let mut row = bar()
            .h(px(layout::FOOTER_H as f32))
            .flex_shrink_0()
            .border_t_1()
            .border_color(color(t.hairline))
            .text_size(px(12.))
            .text_color(muted(t))
            .px(px(8.))
            .gap(px(5.));
        let mut right = bar().gap_0().flex_shrink_0();
        for (i, b) in footer.buttons.into_iter().enumerate() {
            let target = b.target;
            let rev = v.revision;
            let surface = color(t.surface);
            let button = bar()
                .id(("footer", i))
                .role(Role::Button)
                .aria_label(b.label.to_owned())
                .cursor_pointer()
                .rounded_md()
                .hover(move |d| d.bg(surface))
                .gap(px(6.))
                .px(px(b.text_pad))
                .h(px(30.))
                .when(b.shorten, |d| d.w(px(b.rect.w)))
                .flex_shrink_0()
                .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                    this.click(target.clone(), event.modifiers().shift, rev, w, cx)
                }))
                .child(
                    line(b.label.to_owned())
                        .when(b.shorten, |d| d.flex_1())
                        .when(b.primary, |d| {
                            d.font_weight(FontWeight::MEDIUM).text_color(color(t.fg))
                        }),
                )
                .when(!b.compact, |d| d.child(keycap(t, b.key).w(px(b.cap))));
            if b.utility {
                row = row.child(button)
            } else {
                right = right.child(button)
            }
        }
        let mut hints = bar().flex_1().overflow_hidden().gap(px(6.));
        for segment in v.footer_hint.split(" · ") {
            if let Some((keys, label)) = segment.split_once("  ") {
                hints = hints.child(line(label.to_owned()));
                for key in keys.split(" / ") {
                    hints = hints.child(keycap(t, key));
                }
            } else {
                hints = hints.child(line(segment.to_owned()));
            }
        }
        row.child(hints).child(right)
    }
}
