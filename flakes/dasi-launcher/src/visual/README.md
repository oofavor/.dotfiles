# Theme picker screenshot regression

`render-test` runs the baseline checks automatically in the Iris and Paper theme picker scenarios.

`approved.rs` is a compact, hand-authored reference for the 1280×800 viewport. It fixes physical sizes at 1×, 1.25×, 1.5× and 2× and compares every pixel in the listed half-open logical rectangles, in premultiplied RGBA. Tolerances are per channel for gradients and raster rounding, not a budget for missing pixels. Text and curved edges are masked out of the persistent baseline to avoid host-font differences. A second render must match the entire first image byte for byte; a deliberately damaged copy must fail the baseline comparison.

A mismatch stops `render-test` with the scale, region and first differing physical pixel or size. Inspect `visual-<theme>-<scale>x.png` in the output directory (also `.warm.png` for redraw instability). For intentional design changes, review the renders at all scales before manually editing and approving the affected reference values. The test never writes its own baseline.

The test process installs the historical four-swatch catalog before reading settings (`config::install_visual_catalog`). Its Mono swatch uses the original orange accent; the live desktop uses silver. The approved regions are unchanged. A change to the installed catalog must not change this fixture.
