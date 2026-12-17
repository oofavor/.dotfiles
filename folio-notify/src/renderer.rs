use crate::layout::{BadgeStyle, CARD_W, LogicalRect, layout_decks};
use crate::model::Notice;
use crate::motion::AnimatedCardPose;
use crate::text::{IdentityPlacement, Rgba8, TextAndIconRenderer};
use bytemuck::{Pod, Zeroable};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::Instant;
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BackdropKind {
    Transparent = 0,
    FolioMonoDark = 1,
    FolioPaperLight = 2,
    PureWhite = 3,
    RichEditorial = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BackdropUniform {
    resolution: [f32; 2],
    scale: f32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CardUniform {
    resolution: [f32; 2],
    scale: f32,
    depth: f32,
    card_rect: [f32; 4],
    card_params: [f32; 4],
    cutout_rect: [f32; 4],
    feather_params: [f32; 4],
    hover_params: [f32; 4],
}

/// One deck to render in a static frame.
#[derive(Clone, Debug)]
pub struct DeckSpec {
    pub front: Notice,
    /// Total count of distinct live messages in this deck (1 = no count badge, 2+ = badge + rear lips).
    pub count: usize,
}

/// One deck with explicit animated poses (back-to-front) for motion previews or live transitions.
#[derive(Clone, Debug)]
pub struct AnimatedDeckSpec {
    pub front: Notice,
    pub count: usize,
    pub origin_x: f32,
    pub origin_y: f32,
    pub card_w: f32,
    pub poses: Vec<AnimatedCardPose>,
    pub badge: BadgeStyle,
    pub placement: IdentityPlacement,
    /// Opacity multiplier for the straddling badge (`1.0` at rest, fades to `0.0` on hover).
    pub badge_alpha: f32,
    /// Optional previous notifications (depth 1, depth 2) with per-card text opacity when fanning out on hover.
    pub rear_notices: Vec<(Notice, f32)>,
}

/// Result of an offscreen GPU render pass.
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    /// Straight (un-premultiplied) RGBA8 pixels ready for PNG/GIF export or inspection.
    pub rgba: Vec<u8>,
    pub text_ms: f64,
    pub gpu_ms: f64,
}

struct FrameCache {
    px_w: u32,
    px_h: u32,
    bytes_per_row: u32,
    tex_a: wgpu::Texture,
    view_a: wgpu::TextureView,
    tex_b: wgpu::Texture,
    view_b: wgpu::TextureView,
    overlay_tex: wgpu::Texture,
    overlay_view: wgpu::TextureView,
    read_buf: wgpu::Buffer,
}

/// Self-contained wgpu/WGSL Obsidian glass renderer (usable headless or on a Wayland layer surface).
pub struct GlassRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    backdrop_pipeline: wgpu::RenderPipeline,
    card_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    backdrop_bgl: wgpu::BindGroupLayout,
    card_bgl: wgpu::BindGroupLayout,
    overlay_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    frame_cache: Option<FrameCache>,
    pub text: TextAndIconRenderer,
}

impl GlassRenderer {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| format!("failed to find GPU adapter: {e}"))?;

        let adapter_info = adapter.get_info();
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("folio-notify-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .map_err(|e| format!("failed to create wgpu device: {e}"))?;

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("folio-notify-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear-clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // 1. Backdrop pipeline
        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("backdrop-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let backdrop_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("backdrop-pl"),
            bind_group_layouts: &[Some(&backdrop_bgl)],
            immediate_size: 0,
        });
        let backdrop_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("backdrop-pipeline"),
            layout: Some(&backdrop_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_backdrop"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 2. Obsidian Glass Card pipeline (reads previous scene texture as backdrop, writes full blended frame).
        let card_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("card-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let card_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("card-pl"),
            bind_group_layouts: &[Some(&card_bgl)],
            immediate_size: 0,
        });
        let card_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("card-pipeline"),
            layout: Some(&card_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_glass_card"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 3. Foreground overlay pipeline (premultiplied alpha composite over finished glass).
        let overlay_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let overlay_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("overlay-pl"),
            bind_group_layouts: &[Some(&overlay_bgl)],
            immediate_size: 0,
        });
        let overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("overlay-pipeline"),
            layout: Some(&overlay_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_overlay"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Ok(Self {
            device,
            queue,
            adapter_info,
            backdrop_pipeline,
            card_pipeline,
            overlay_pipeline,
            backdrop_bgl,
            card_bgl,
            overlay_bgl,
            sampler,
            frame_cache: None,
            text: TextAndIconRenderer::new(),
        })
    }

    /// Release cached GPU render targets and readback buffer when the Wayland surface is unmapped.
    pub fn release_frame_cache(&mut self) {
        self.frame_cache = None;
    }

    pub fn describe_adapter(&self) -> String {
        format!(
            "{} ({:?}, {})",
            self.adapter_info.name, self.adapter_info.backend, self.adapter_info.driver
        )
    }

    /// Render a static stack of decks at native physical pixel size using the locked Chip badge.
    pub fn render_decks(
        &mut self,
        decks: &[DeckSpec],
        card_w: f32,
        scale: f32,
        backdrop: BackdropKind,
    ) -> Result<RenderedFrame, String> {
        self.render_decks_with_badge(decks, card_w, scale, backdrop, BadgeStyle::Chip)
    }

    /// Render a static stack of decks using an explicit `BadgeStyle`.
    pub fn render_decks_with_badge(
        &mut self,
        decks: &[DeckSpec],
        card_w: f32,
        scale: f32,
        backdrop: BackdropKind,
        badge: BadgeStyle,
    ) -> Result<RenderedFrame, String> {
        let rear_counts: Vec<usize> = decks
            .iter()
            .map(|d| d.count.saturating_sub(1).min(2))
            .collect();
        let stack = layout_decks(&rear_counts, card_w, scale);
        let placement = match badge {
            BadgeStyle::FolderTab => IdentityPlacement::FolderTab,
            BadgeStyle::None => IdentityPlacement::Hidden,
            BadgeStyle::Pill | BadgeStyle::Chip => IdentityPlacement::Straddling,
        };

        let animated: Vec<AnimatedDeckSpec> = decks
            .iter()
            .zip(stack.decks.iter())
            .map(|(spec, dl)| {
                let mut poses = Vec::with_capacity(dl.rears.len() + 1);
                for rear in &dl.rears {
                    poses.push(AnimatedCardPose {
                        width_delta: card_w - rear.rect.w,
                        height: rear.rect.h,
                        radius: rear.radius,
                        y_offset: rear.rect.y - dl.front.rect.y,
                        scale: 1.0,
                        opacity: rear.opacity,
                        depth: rear.depth,
                        ..Default::default()
                    });
                }
                poses.push(AnimatedCardPose {
                    width_delta: 0.0,
                    height: dl.front.rect.h,
                    radius: dl.front.radius,
                    y_offset: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    depth: 0,
                    ..Default::default()
                });
                AnimatedDeckSpec {
                    front: spec.front.clone(),
                    count: spec.count,
                    origin_x: dl.front.rect.x,
                    origin_y: dl.front.rect.y,
                    card_w,
                    poses,
                    badge,
                    placement,
                    badge_alpha: if badge == BadgeStyle::None { 0.0 } else { 1.0 },
                    rear_notices: Vec::new(),
                }
            })
            .collect();

        self.render_animated(&animated, stack.surface_w, stack.surface_h, scale, backdrop)
    }

    /// Render a stack of animated decks into an explicit logical surface size at `scale`.
    pub fn render_animated(
        &mut self,
        decks: &[AnimatedDeckSpec],
        surface_w_logical: f32,
        surface_h_logical: f32,
        scale: f32,
        backdrop: BackdropKind,
    ) -> Result<RenderedFrame, String> {
        self.render_animated_labeled(
            decks,
            surface_w_logical,
            surface_h_logical,
            scale,
            backdrop,
            &[],
        )
    }

    /// Render a stack of animated decks with optional sheet captions `(text, x_logical, cy_logical, color)`.
    /// Returns straight RGBA8 pixels suitable for PNG/GIF export.
    pub fn render_animated_labeled(
        &mut self,
        decks: &[AnimatedDeckSpec],
        surface_w_logical: f32,
        surface_h_logical: f32,
        scale: f32,
        backdrop: BackdropKind,
        captions: &[(&str, f32, f32, Rgba8)],
    ) -> Result<RenderedFrame, String> {
        self.render_animated_core(
            decks,
            surface_w_logical,
            surface_h_logical,
            scale,
            backdrop,
            captions,
            true,
        )
    }

    /// Render a transparent live Wayland frame returning premultiplied RGBA8 directly (ready for
    /// zero-conversion `wl_shm::Format::Abgr8888` memcpy or `Argb8888` swizzle).
    pub fn render_animated_premul(
        &mut self,
        decks: &[AnimatedDeckSpec],
        surface_w_logical: f32,
        surface_h_logical: f32,
        scale: f32,
    ) -> Result<RenderedFrame, String> {
        self.render_animated_core(
            decks,
            surface_w_logical,
            surface_h_logical,
            scale,
            BackdropKind::Transparent,
            &[],
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_animated_core(
        &mut self,
        decks: &[AnimatedDeckSpec],
        surface_w_logical: f32,
        surface_h_logical: f32,
        scale: f32,
        backdrop: BackdropKind,
        captions: &[(&str, f32, f32, Rgba8)],
        unpremultiply: bool,
    ) -> Result<RenderedFrame, String> {
        let px_w = (surface_w_logical * scale).round().max(1.0) as u32;
        let px_h = (surface_h_logical * scale).round().max(1.0) as u32;
        let format = wgpu::TextureFormat::Rgba8Unorm;

        // 1. CPU text & icon pass: paint peeking child cards (back-to-front) then front cards onto a
        //    crisp premultiplied overlay pixmap and record straddling identity bounds.
        let t_text = Instant::now();
        let mut overlay_pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| "failed to allocate overlay pixmap".to_string())?;
        for &(label, cx, cy, col) in captions {
            self.text
                .draw_caption(&mut overlay_pm, label, cx, cy, scale, col);
        }
        let mut deck_identities = Vec::with_capacity(decks.len());
        for deck in decks {
            // Paint peeking previous notifications (child 2 then child 1) if hovered/fanned open.
            for pose in &deck.poses {
                if pose.depth == 0 {
                    continue;
                }
                let rear_idx = (pose.depth - 1) as usize;
                if let Some((rear_notice, text_alpha)) = deck.rear_notices.get(rear_idx)
                    && *text_alpha > 0.004
                {
                    let rw = (deck.card_w - pose.width_delta).max(160.0) * pose.scale;
                    let rh = pose.height * pose.scale;
                    let rx = deck.origin_x + (deck.card_w - rw) * 0.5 + pose.x_offset;
                    // Center compact child text vertically within the actual child height (54..56 px).
                    let ry = deck.origin_y
                        + (pose.height - rh) * 0.5
                        + pose.y_offset
                        + (rh - 55.0) * 0.5;
                    self.text.paint_front_content(
                        &mut overlay_pm,
                        rear_notice,
                        1,
                        rx,
                        ry,
                        rw,
                        scale,
                        *text_alpha,
                        IdentityPlacement::Child,
                        0.0,
                    );
                }
            }

            let front_pose = deck.poses.iter().find(|p| p.depth == 0).copied();
            let (fx, fy, fw, falpha) = if let Some(fp) = front_pose {
                let sw = deck.card_w * fp.scale;
                let sh = fp.height * fp.scale;
                let dx = (deck.card_w - sw) * 0.5 + fp.x_offset;
                let dy = (fp.height - sh) * 0.5 + fp.y_offset;
                (deck.origin_x + dx, deck.origin_y + dy, sw, fp.opacity)
            } else {
                (deck.origin_x, deck.origin_y, deck.card_w, 1.0)
            };
            let id_metrics = self.text.paint_front_content(
                &mut overlay_pm,
                &deck.front,
                deck.count,
                fx,
                fy,
                fw,
                scale,
                falpha,
                deck.placement,
                deck.badge_alpha,
            );
            deck_identities.push(id_metrics);
        }
        let text_ms = t_text.elapsed().as_secs_f64() * 1000.0;

        // 2. GPU multi-pass rendering with cached ping-pong scene textures (owned rear-card refraction).
        let t_gpu = Instant::now();
        let need_realloc = self
            .frame_cache
            .as_ref()
            .is_none_or(|c| c.px_w != px_w || c.px_h != px_h);
        if need_realloc {
            let make_rt = |label: &str| {
                let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: px_w,
                        height: px_h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = tex.create_view(&Default::default());
                (tex, view)
            };
            let (tex_a, view_a) = make_rt("scene-a");
            let (tex_b, view_b) = make_rt("scene-b");
            let overlay_tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("overlay-tex"),
                size: wgpu::Extent3d {
                    width: px_w,
                    height: px_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let overlay_view = overlay_tex.create_view(&Default::default());
            let bytes_per_row = (px_w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size: (bytes_per_row * px_h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.frame_cache = Some(FrameCache {
                px_w,
                px_h,
                bytes_per_row,
                tex_a,
                view_a,
                tex_b,
                view_b,
                overlay_tex,
                overlay_view,
                read_buf,
            });
        }
        let cache = self.frame_cache.as_ref().expect("frame cache populated");
        let tex_a = &cache.tex_a;
        let view_a = &cache.view_a;
        let tex_b = &cache.tex_b;
        let view_b = &cache.view_b;
        let overlay_view = &cache.overlay_view;
        let bytes_per_row = cache.bytes_per_row;
        let read_buf = &cache.read_buf;

        self.queue.write_texture(
            cache.overlay_tex.as_image_copy(),
            overlay_pm.data(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(px_w * 4),
                rows_per_image: Some(px_h),
            },
            wgpu::Extent3d {
                width: px_w,
                height: px_h,
                depth_or_array_layers: 1,
            },
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("folio-notify-encoder"),
            });

        // Pass 1: Backdrop -> scene-a
        let bg_uniform = BackdropUniform {
            resolution: [px_w as f32, px_h as f32],
            scale,
            kind: backdrop as u32,
        };
        let bg_buf = create_uniform_buf(&self.device, "bg-u", bytemuck::bytes_of(&bg_uniform));
        let bg_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg-bind"),
            layout: &self.backdrop_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: bg_buf.as_entire_binding(),
            }],
        });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("backdrop-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: view_a,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.backdrop_pipeline);
            rpass.set_bind_group(0, &bg_bind, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Ping-pong tracker: `cur_is_a == true` means latest rendered scene lives in `tex_a`.
        let mut cur_is_a = true;

        // Pass 2: Draw every deck's cards back-to-front (rear 2 -> rear 1 -> front).
        // Each card samples the current scene texture (including rear cards already drawn!).
        // Keep uniform buffers alive until submission.
        let mut temp_bufs = Vec::new();
        let mut temp_bgs = Vec::new();

        for (deck_idx, deck) in decks.iter().enumerate() {
            let idm = deck_identities[deck_idx];
            let is_urgent = deck.front.urgency.is_critical();

            for pose in &deck.poses {
                if pose.opacity <= 0.002 {
                    continue;
                }
                let raw_w = (deck.card_w - pose.width_delta).max(160.0) * pose.scale;
                let raw_h = pose.height * pose.scale;
                let raw_x = deck.origin_x + (deck.card_w - raw_w) * 0.5 + pose.x_offset;
                let raw_y = deck.origin_y + (pose.height - raw_h) * 0.5 + pose.y_offset;
                let snapped = LogicalRect {
                    x: raw_x,
                    y: raw_y,
                    w: raw_w,
                    h: raw_h,
                }
                .snap_edges(scale);

                let is_front = pose.depth == 0;
                let (badge_l, badge_r, cut_l, cut_r, badge_hh, badge_rad, badge_mode) = if is_front
                {
                    match deck.badge {
                        BadgeStyle::None => (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
                        BadgeStyle::Pill => {
                            let bl = snapped.x + idm.left - 6.0;
                            let br = snapped.x + idm.right + 10.0;
                            (bl, br, bl - 3.5, br + 3.5, 13.0, 13.0, 1.0)
                        }
                        BadgeStyle::FolderTab => {
                            let bl = snapped.x + idm.left - 7.0;
                            let br = snapped.x + idm.right + 11.0;
                            (bl, br, 0.0, 0.0, 14.0, 10.5, 2.0)
                        }
                        BadgeStyle::Chip => {
                            let bl = snapped.x + idm.left - 5.5;
                            let br = snapped.x + idm.right + 9.0;
                            (bl, br, bl - 0.5, br + 0.5, 12.0, 7.5, 3.0)
                        }
                    }
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
                };

                let cu = CardUniform {
                    resolution: [px_w as f32, px_h as f32],
                    scale,
                    depth: pose.depth as f32,
                    card_rect: [
                        snapped.x * scale,
                        snapped.y * scale,
                        snapped.w * scale,
                        snapped.h * scale,
                    ],
                    card_params: [
                        pose.radius * scale,
                        pose.opacity,
                        if is_urgent { 1.0 } else { 0.0 },
                        if is_front { 1.0 } else { 0.0 },
                    ],
                    cutout_rect: [
                        badge_l * scale,
                        badge_r * scale,
                        cut_l * scale,
                        cut_r * scale,
                    ],
                    feather_params: [
                        badge_hh * scale,
                        badge_rad * scale,
                        badge_mode,
                        if is_front { deck.badge_alpha } else { 0.0 },
                    ],
                    hover_params: [pose.hover_t, pose.press_t, pose.pointer_u, pose.pointer_v],
                };

                let ubuf = create_uniform_buf(&self.device, "card-u", bytemuck::bytes_of(&cu));
                let (src_view, dst_view) = if cur_is_a {
                    (&view_a, &view_b)
                } else {
                    (&view_b, &view_a)
                };
                let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("card-bg"),
                    layout: &self.card_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: ubuf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(src_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });

                {
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("card-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: dst_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    rpass.set_pipeline(&self.card_pipeline);
                    rpass.set_bind_group(0, &bg, &[]);
                    rpass.draw(0..3, 0..1);
                }

                temp_bufs.push(ubuf);
                temp_bgs.push(bg);
                cur_is_a = !cur_is_a;
            }
        }

        // Pass 3: Composite unrefracted text + native icons strictly last.
        let (final_tex, final_view) = if cur_is_a {
            (&tex_a, &view_a)
        } else {
            (&tex_b, &view_b)
        };
        let overlay_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("overlay-bg"),
            layout: &self.overlay_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(overlay_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: final_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.overlay_pipeline);
            rpass.set_bind_group(0, &overlay_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Copy final premultiplied RGBA8 into cached readback buffer.
        encoder.copy_texture_to_buffer(
            final_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: read_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(px_h),
                },
            },
            wgpu::Extent3d {
                width: px_w,
                height: px_h,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit([encoder.finish()]);
        let slice = read_buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| format!("failed to map readback buffer: {e}"))?;
        let mut rgba = Vec::with_capacity((px_w * px_h * 4) as usize);
        for y in 0..px_h {
            let row_start = (y * bytes_per_row) as usize;
            let row = &mapped[row_start..row_start + (px_w * 4) as usize];
            if unpremultiply && backdrop == BackdropKind::Transparent {
                // Un-premultiply for standard PNG RGBA8 output.
                for px in row.as_chunks::<4>().0 {
                    let a = px[3];
                    if a == 0 {
                        rgba.extend_from_slice(&[0, 0, 0, 0]);
                    } else if a == 255 {
                        rgba.extend_from_slice(px);
                    } else {
                        let af = a as f32 / 255.0;
                        rgba.push(((px[0] as f32 / af).round().min(255.0)) as u8);
                        rgba.push(((px[1] as f32 / af).round().min(255.0)) as u8);
                        rgba.push(((px[2] as f32 / af).round().min(255.0)) as u8);
                        rgba.push(a);
                    }
                }
            } else {
                rgba.extend_from_slice(row);
            }
        }
        drop(mapped);
        read_buf.unmap();
        drop(temp_bgs);
        drop(temp_bufs);

        Ok(RenderedFrame {
            width: px_w,
            height: px_h,
            rgba,
            text_ms,
            gpu_ms,
        })
    }
}

/// Blit premultiplied RGBA8 pixels into a Wayland `wl_shm` buffer (`Abgr8888` direct memcpy or
/// `Argb8888` fast R<->B swap on little-endian systems).
pub fn blit_premul_rgba_to_wl_shm(premul_rgba: &[u8], dst: &mut [u8], use_abgr: bool) {
    let n = premul_rgba.len().min(dst.len());
    if use_abgr {
        dst[..n].copy_from_slice(&premul_rgba[..n]);
    } else {
        for (src_px, dst_px) in premul_rgba[..n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst[..n].as_chunks_mut::<4>().0.iter_mut())
        {
            dst_px[0] = src_px[2]; // B
            dst_px[1] = src_px[1]; // G
            dst_px[2] = src_px[0]; // R
            dst_px[3] = src_px[3]; // A
        }
    }
}

fn create_uniform_buf(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    let size = (bytes.len() as u64).max(16).next_multiple_of(16);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    buf.slice(..bytes.len() as u64)
        .get_mapped_range_mut()
        .expect("mapped uniform buffer")
        .copy_from_slice(bytes);
    buf.unmap();
    buf
}

/// Write an RGBA8 frame to a PNG file.
pub fn save_png(
    path: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    Ok(())
}

/// Stitch multiple RGBA8 panels side-by-side or vertically into a single comparison sheet PNG.
pub fn compose_grid_png(
    path: &std::path::Path,
    cells: &[(&RenderedFrame, u32, u32)],
    out_w: u32,
    out_h: u32,
    bg_rgba: [u8; 4],
) -> Result<(), String> {
    let mut canvas = vec![0u8; (out_w * out_h * 4) as usize];
    for px in canvas.as_chunks_mut::<4>().0 {
        *px = bg_rgba;
    }
    for &(frame, ox, oy) in cells {
        for y in 0..frame.height {
            let dy = oy + y;
            if dy >= out_h {
                continue;
            }
            for x in 0..frame.width {
                let dx = ox + x;
                if dx >= out_w {
                    continue;
                }
                let si = ((y * frame.width + x) * 4) as usize;
                let di = ((dy * out_w + dx) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&frame.rgba[si..si + 4]);
            }
        }
    }
    save_png(path, out_w, out_h, &canvas)
}

/// Write an animated looping GIF from rendered RGBA8 frames (used for the stacking-motion preview).
pub fn save_gif(
    path: &std::path::Path,
    width: u32,
    height: u32,
    frames: &[(Vec<u8>, u16)], // (rgba, delay_cs in 10ms units)
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc =
        gif::Encoder::new(file, width as u16, height as u16, &[]).map_err(|e| e.to_string())?;
    enc.set_repeat(gif::Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    for (rgba, delay_cs) in frames {
        let mut pixels = rgba.clone();
        let mut frame = gif::Frame::from_rgba_speed(width as u16, height as u16, &mut pixels, 10);
        frame.delay = *delay_cs;
        enc.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Compute WCAG 2.1 contrast ratio between two sRGB colors.
pub fn wcag_contrast(fg: [u8; 3], bg: [u8; 3]) -> f32 {
    fn rel_lum(c: [u8; 3]) -> f32 {
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }
    let l1 = rel_lum(fg);
    let l2 = rel_lum(bg);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Sample average sRGB color in a pixel rectangle of a rendered frame.
pub fn sample_region_rgb(frame: &RenderedFrame, x0: u32, y0: u32, x1: u32, y1: u32) -> [u8; 3] {
    let x0 = x0.min(frame.width.saturating_sub(1));
    let y0 = y0.min(frame.height.saturating_sub(1));
    let x1 = x1.min(frame.width).max(x0 + 1);
    let y1 = y1.min(frame.height).max(y0 + 1);
    let mut sum = [0u64; 3];
    let mut n = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * frame.width + x) * 4) as usize;
            sum[0] += frame.rgba[i] as u64;
            sum[1] += frame.rgba[i + 1] as u64;
            sum[2] += frame.rgba[i + 2] as u64;
            n += 1;
        }
    }
    [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
}

/// Minimal zero-dependency single-threaded future executor for wgpu setup calls.
fn block_on<F: Future>(fut: F) -> F::Output {
    struct ThreadWaker(thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut fut = Box::pin(fut);
    loop {
        match Pin::as_mut(&mut fut).poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => thread::park(),
        }
    }
}

/// Convenience helper for standard width.
pub fn default_card_w() -> f32 {
    CARD_W
}
