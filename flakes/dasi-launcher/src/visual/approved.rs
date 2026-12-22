// Half-open logical pixel boxes, expected premultiplied RGBA, channel tolerance.
// Obsidian stays constant; only the selected desktop swatch and its preview change.
pub type Patch = (&'static str, [u32; 4], [u8; 4], u8);

pub const SIZES: &[(f32, u32, u32)] = &[
    (1.0, 816, 544),
    (1.25, 1020, 680),
    (1.5, 1224, 816),
    (2.0, 1632, 1088),
];

pub const COMMON: &[Patch] = &[
    ("transparent margin", [0, 0, 3, 544], [0, 0, 0, 0], 0),
    ("ember dot", [77, 108, 81, 112], [255, 128, 102, 255], 1),
    ("iris dot", [77, 150, 81, 154], [182, 160, 255, 255], 1),
    ("mono dot", [77, 192, 81, 196], [255, 96, 72, 255], 1),
    ("paper dot", [77, 234, 81, 238], [186, 49, 25, 255], 1),
    ("card header", [642, 100, 762, 127], [12, 13, 15, 255], 0),
    ("card rule", [434, 127, 762, 128], [40, 40, 42, 255], 1),
    ("card body", [642, 158, 762, 207], [12, 13, 15, 255], 0),
    ("background chip", [425, 270, 433, 278], [12, 13, 15, 255], 0),
    ("foreground chip", [425, 292, 433, 300], [239, 239, 242, 255], 0),
    ("shadow", [11, 100, 12, 435], [0, 0, 0, 12], 1),
    ("header", [520, 24, 676, 81], [27, 27, 33, 252], 1),
    ("split", [408, 83, 409, 459], [42, 42, 48, 254], 3),
    ("list below rows", [32, 260, 408, 459], [23, 23, 28, 254], 2),
    ("preview below chips", [410, 336, 786, 459], [23, 23, 28, 254], 2),
    ("footer", [310, 462, 460, 506], [20, 20, 26, 255], 1),
];

pub const IRIS: &[Patch] = &[
    ("selection", [64, 91, 380, 94], [58, 57, 70, 253], 2),
    ("second row", [64, 133, 380, 136], [26, 26, 32, 253], 1),
    ("card highlight", [650, 136, 755, 156], [51, 32, 29, 255], 1),
    ("accent chip", [425, 314, 433, 322], [255, 128, 102, 255], 0),
];

pub const PAPER: &[Patch] = &[
    ("first row", [64, 91, 380, 94], [26, 26, 32, 252], 1),
    ("selection", [64, 133, 380, 136], [58, 57, 70, 253], 2),
    ("card highlight", [650, 136, 755, 156], [39, 37, 54, 255], 1),
    ("accent chip", [425, 314, 433, 322], [182, 160, 255, 255], 0),
];
