//! Offline screenshot checks for render-test's two built-in theme picker scenarios.
use crate::presentation::{LauncherView,SheetView};
use crate::render::Renderer;
use crate::layout::compute_layout;
use crate::state::LauncherState;
use std::path::Path;
use tiny_skia::Pixmap;

#[path = "visual/approved.rs"]
mod approved;

fn compare(
    image: &Pixmap,
    (scale, width, height): (f32, u32, u32),
    patches: &[approved::Patch],
) -> Result<(), String> {
    if (image.width(), image.height()) != (width, height) {
        return Err(format!(
            "expected {width}x{height}, got {}x{}",
            image.width(),
            image.height()
        ));
    }
    for &(label, bounds, rgba, tolerance) in approved::COMMON.iter().chain(patches) {
        // Snap both edges independently: a logical hairline can span two pixels.
        let [left, top, right, bottom] = bounds.map(|v| (v as f32 * scale).round() as u32);
        assert!(left < right && top < bottom && right <= width && bottom <= height);
        for y in top..bottom {
            let start = ((y * width + left) * 4) as usize;
            let end = ((y * width + right) * 4) as usize;
            for (i, pixel) in image.data()[start..end].chunks_exact(4).enumerate() {
                if pixel
                    .iter()
                    .zip(rgba)
                    .any(|(&a, b)| a.abs_diff(b) > tolerance)
                {
                    return Err(format!(
                        "{label} at ({}, {y}): expected {rgba:?} ±{tolerance}, got {pixel:?}",
                        left + i as u32
                    ));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn check(
    renderer: &mut Renderer,
    state: &LauncherState,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let theme = state.theme.id.as_str();
    let patches = match theme {
        "iris" => approved::IRIS,
        "paper" => approved::PAPER,
        _ => return Err(format!("no visual baseline for {theme}").into()),
    };
    // Never capture app results, history, clipboard entries or live windows.
    if state.locked_section != "theme"
        || !state.input.is_empty()
        || state.items.len() != 4
        || state.items.iter().any(|row| row.swatch.is_none())
        || state.panel.is_some()
        || state.show_help
        || state.pending_network.is_some()
    {
        return Err("expected the built-in @theme fixture".into());
    }
    let layout = compute_layout(&SheetView::new(state), 1280, 800);
    for &size in approved::SIZES {
        let scale = size.0;
        let actual = renderer.render_sheet(&LauncherView::new(state), &layout, scale);
        let path = out_dir.join(format!("visual-{theme}-{scale}x.png"));
        if let Err(detail) = compare(actual, size, patches) {
            actual.save_png(&path)?;
            return Err(format!("screenshot mismatch {}: {detail}", path.display()).into());
        }

        // Also compare every byte (including host-dependent glyphs) on warm redraw.
        let mut first = actual.clone();
        let warm = renderer.render_sheet(&LauncherView::new(state), &layout, scale);
        if first.data() != warm.data() {
            first.save_png(&path)?;
            warm.save_png(path.with_extension("warm.png"))?;
            return Err(format!("unstable screenshot on redraw: {}", path.display()).into());
        }

        // Negative control: a one-pixel error in the actual preview must fail,
        // even though the dimensions and all other pixels are identical.
        let x = (428.0 * scale) as u32;
        let y = (317.0 * scale) as u32;
        let offset = ((y * first.width() + x) * 4) as usize;
        first.data_mut()[offset..offset + 4].copy_from_slice(&[0, 0, 0, 255]);
        assert!(
            matches!(compare(&first, size, patches), Err(msg) if msg.starts_with("accent chip")),
            "missed screenshot corruption at {theme} {scale}x"
        );
    }
    Ok(())
}
