# Classic launcher

Classic is the only launcher layout. Click or press Enter to activate a result,
Alt+P toggles the preview and Ctrl+O opens Actions. Emoji uses a symbol grid.

## Changing the design

- Compose each mode in [ScreenPolicy::for_mode](src/experience.rs). `SheetSpec`
  controls geometry and styling. Keep preset names out of shared components.
- [Layout](src/layout/mod.rs) resolves bounds for painting, pointer targets,
  accessibility and Wayland placement. Keep privacy and activation in the engine.
- Run `cargo test` for interaction checks and `render-test` for screenshots
  and offline warm-open timings. `just launcher` runs the local build;
  `just launcher-reset` restores the installed launcher.
