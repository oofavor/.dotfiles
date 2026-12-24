use crate::presentation::LauncherView;
use super::DaemonApp;
use super::input::{is_repeatable, normalize_command_keysym};
use smithay_client_toolkit::compositor::CompositorHandler;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RepeatInfo,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_registry,
    delegate_seat, delegate_shm, registry_handlers,
};
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_output::{Transform as WlTransform, WlOutput};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_subcompositor::WlSubcompositor;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self as effects, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

impl CompositorHandler for DaemonApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        new_factor: i32,
    ) {
        if new_factor > 0 && new_factor != self.scale {
            self.scale = new_factor;
            if self.state.open {
                self.mark_content_dirty();
                self.redraw();
            }
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _new_transform: WlTransform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _time: u32,
    ) {
        let Some(win) = &mut self.window else { return };
        if win.layer.wl_surface() != _surface {
            return;
        }
        win.pending_frame = false;
        if self.dirty {
            self.redraw();
        }
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        output: &WlOutput,
    ) {
        if let Some(info) = self.output_state.info(output)
            && info.scale_factor > 0
            && info.scale_factor != self.scale
        {
            self.scale = info.scale_factor;
            if self.state.open {
                self.mark_content_dirty();
                self.redraw();
            }
        }
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _output: &WlOutput,
    ) {
    }
}

impl OutputHandler for DaemonApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_scale();
    }

    fn update_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_scale();
    }

    fn output_destroyed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
    }
}

impl LayerShellHandler for DaemonApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        if self
            .window
            .as_ref()
            .is_some_and(|w| w.layer.wl_surface() == _layer.wl_surface())
        {
            self.state.close();
            self.cancel_repeat();
            self.destroy_window();
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if let Some(ref mut win) = self.window {
            if win.layer.wl_surface() != _layer.wl_surface() {
                return;
            }
            if configure.new_size.0 > 0 {
                win.width = configure.new_size.0 as i32;
            }
            if configure.new_size.1 > 0 {
                win.height = configure.new_size.1 as i32;
            }
            win.configured = true;
            win.scrim = None;
            win.blur_bounds = None;
            win.last_sub_pos = None;
            win.last_blitted_opacity = None;
            win.content_dirty = true;
        }
        if self.state.open {
            self.redraw();
        }
    }
}

impl SeatHandler for DaemonApp {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            self.cancel_repeat();
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer
            && let Some(ptr) = self.pointer.take()
        {
            ptr.release();
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: WlSeat) {}
}

impl KeyboardHandler for DaemonApp {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _surface: &WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
        self.access.adapter.update_window_focus_state(true);
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _surface: &WlSurface,
        _serial: u32,
    ) {
        self.access.adapter.update_window_focus_state(false);
        self.cancel_repeat();
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        self.cancel_repeat();
        let before = self.state.mode();
        let dashboard = self.state.dashboard();
        let help = self.state.show_help;
        self.handle_key_action(event.keysym, event.utf8.as_deref());
        let cmd_key = normalize_command_keysym(event.keysym);
        let non_repeat_chord = (self.modifiers.ctrl
            && matches!(
                cmd_key,
                Keysym::c
                    | Keysym::C
                    | Keysym::bracketleft
                    | Keysym::l
                    | Keysym::o
                    | Keysym::O
                    | Keysym::r
                    | Keysym::h
                    | Keysym::y
                    | Keysym::z
                    | Keysym::space
                    | Keysym::slash
                    | Keysym::question
            ))
            || (self.modifiers.alt && matches!(cmd_key, Keysym::p | Keysym::h | Keysym::v));
        if self.state.open
            // Delete dismisses a notification, not a character, in the inbox.
            && !(event.keysym == Keysym::Delete && self.state.inbox())
            && dashboard == self.state.dashboard()
            && help == self.state.show_help
            && !non_repeat_chord
            && is_repeatable(event.keysym, before, self.state.mode())
        {
            self.start_repeat(event);
        }
    }

    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        // Shift can be released first, changing the symbol from @ to 2.
        if let Some(ref rep) = self.repeat_key
            && rep.raw_code == event.raw_code
        {
            self.cancel_repeat();
        }
    }

    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.modifiers = modifiers;
    }

    fn update_repeat_info(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        info: RepeatInfo,
    ) {
        self.repeat_info = info;
    }
}

impl ShmHandler for DaemonApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for DaemonApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

impl Dispatch<WlSubcompositor, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubcompositor,
        _event: <WlSubcompositor as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for DaemonApp {
    fn event(
        app: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: effects::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let effects::Event::Capabilities { flags } = event {
            let glass = u32::from(flags) & effects::Capability::Blur.bits() != 0;
            let changed = app.renderer.glass != glass;
            app.renderer.glass = glass;
            if app.state.open {
                if changed {
                    app.mark_content_dirty();
                    app.redraw();
                }
            } else if changed {
                let view = LauncherView::new(&app.state);
                let layout = crate::layout::compute_layout(&view.sheet, 1280, 800);
                app.renderer
                    .prewarm_chrome(&view, &layout, app.scale.max(1) as f32);
            }
        }
    }
}

wayland_client::delegate_noop!(DaemonApp: ignore ExtBackgroundEffectSurfaceV1);

impl Dispatch<WlSubsurface, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubsurface,
        _event: <WlSubsurface as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewporter, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewporter,
        _event: <WpViewporter as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewport, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewport,
        _event: <WpViewport as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_compositor!(DaemonApp);
delegate_output!(DaemonApp);
delegate_shm!(DaemonApp);
delegate_seat!(DaemonApp);
delegate_keyboard!(DaemonApp);
delegate_layer!(DaemonApp);
delegate_registry!(DaemonApp);
