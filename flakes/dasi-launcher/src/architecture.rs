//! Dependency guard for our single-crate module boundaries. Check nested modules too.
use std::path::Path;

fn violations(source: &str, forbidden: &[&str]) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| {
            let code = line.split("//").next().unwrap_or_default();
            code.split('"')
                .step_by(2)
                .flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'))
                .find(|token| forbidden.contains(token))
                .map(str::to_owned)
        })
        .collect()
}

fn check(path: &Path, forbidden: &[&str]) {
    if path.is_dir() {
        for entry in path.read_dir().unwrap() {
            check(&entry.unwrap().path(), forbidden);
        }
    } else if path.extension().is_some_and(|ext| ext == "rs") {
        let deps = violations(&std::fs::read_to_string(path).unwrap(), forbidden);
        assert!(
            deps.is_empty(),
            "{} crosses module boundaries: {deps:?}",
            path.display()
        );
    }
}

#[test]
fn dependency_directions() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for module in ["render", "layout", "presentation", "controller.rs", "wayland/input.rs"] {
        check(&src.join(module), &["ScreenPolicy"]);
    }
    let graphics = [
        "render",
        "wayland",
        "smithay_client_toolkit",
        "wayland_client",
        "tiny_skia",
        "cosmic_text",
    ];
    assert_eq!(
        violations(
            "use crate::{render::Renderer, wayland::DaemonApp};",
            &graphics
        ),
        ["render"]
    );
    for module in [
        "state",
        "presentation",
        "layout",
        "controller.rs",
        "experience.rs",
        "apps.rs",
        "config.rs",
    ] {
        check(&src.join(module), &graphics);
    }
    check(
        &src.join("state"),
        &["presentation", "layout", "controller"],
    );
    check(
        &src.join("layout"),
        &["LauncherState", "LauncherItem", "ItemAction"],
    );
    check(
        &src.join("render"),
        &[
            "LauncherState",
            "LauncherItem",
            "ItemAction",
            "ActionPanel",
            "apps",
            "qs_ipc",
            "system",
            "niri",
            "sources",
            "wayland",
            "HitMap",
        ],
    );
}
