//! GPUI + Bevy single-window integration.
//!
//! A GPUI window hosts a control panel (GPUI UI) next to a live Bevy 3D view.
//! Bevy renders a spinning cube into a texture on GPUI's *shared* wgpu device;
//! each frame GPUI composites that texture (zero copy) into the left pane and
//! schedules the next animation frame.
//!
//! Run (main() also sets these if unset):
//!   $env:GPUI_RENDERER = "wgpu"; cargo run

mod bevy_app;

use gpui::{
    App, Bounds, Context, Window, WindowBounds, WindowOptions, div, point, prelude::*, px, rgb,
    size,
};
use gpui_platform::application;

/// Logical-pixel layout constants for the window.
const PAD: f32 = 12.0;
const GAP: f32 = 12.0;
const PANEL_W: f32 = 240.0;

struct Demo {
    /// `None` only if the wgpu renderer wasn't active (DirectX fallback).
    bevy: Option<bevy_app::BevyView>,
    adapter_name: String,
    frame: u64,
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.frame += 1;

        let viewport = window.viewport_size();
        let bevy_w = (f32::from(viewport.width) - PAD * 2.0 - GAP - PANEL_W).max(1.0);
        let bevy_h = (f32::from(viewport.height) - PAD * 2.0).max(1.0);

        // Advance Bevy and composite its render target into the left pane.
        if let Some(bevy) = self.bevy.as_mut() {
            bevy.update();
            let overlay_bounds = Bounds {
                origin: point(px(PAD), px(PAD)),
                size: size(px(bevy_w), px(bevy_h)),
            };
            window.set_wgpu_overlays(vec![gpui::WgpuOverlay {
                view: bevy.gpui_view.clone(),
                bounds: overlay_bounds,
            }]);
            // Keep animating: redraw (and thus step Bevy) next frame.
            window.request_animation_frame();
        }

        div()
            .size_full()
            .bg(rgb(0x12121a))
            .flex()
            .flex_row()
            .p(px(PAD))
            .gap(px(GAP))
            .child(
                // Placeholder for the Bevy view; the composited texture is drawn
                // on top of this rect by the renderer.
                div()
                    .w(px(bevy_w))
                    .h(px(bevy_h))
                    .border_1()
                    .border_color(rgb(0x3a3a55))
                    .rounded_md(),
            )
            .child(
                div()
                    .w(px(PANEL_W))
                    .h(px(bevy_h))
                    .bg(rgb(0x1e1e2e))
                    .rounded_md()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .text_color(rgb(0xe6e6f0))
                    .child(div().text_xl().child("GPUI × Bevy"))
                    .child(
                        div()
                            .text_color(rgb(0x9aa0c0))
                            .child("one window · one shared wgpu device"),
                    )
                    .child(div().child(format!("GPU: {}", self.adapter_name)))
                    .child(div().child(format!("frame: {}", self.frame)))
                    .child(
                        div()
                            .text_color(rgb(0x7fd88f))
                            .child("◀ Bevy 3D, composited zero-copy"),
                    ),
            )
    }
}

fn main() {
    // Make `cargo run` work without manually exporting env vars: select the
    // wgpu renderer and request the GPU's full limits so Bevy (sharing the
    // device) isn't constrained to GPUI's downlevel defaults.
    if std::env::var_os("GPUI_RENDERER").is_none() {
        unsafe { std::env::set_var("GPUI_RENDERER", "wgpu") };
    }
    if std::env::var_os("GPUI_WGPU_FULL_DEVICE").is_none() {
        unsafe { std::env::set_var("GPUI_WGPU_FULL_DEVICE", "1") };
    }

    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                let demo = build_demo(window);
                cx.new(|_| demo)
            },
        )
        .unwrap();
        cx.activate(true);
    });
}

/// Pulls GPUI's shared wgpu handles and constructs the Bevy view on that device.
fn build_demo(window: &Window) -> Demo {
    let Some(shared) = window.wgpu_shared() else {
        eprintln!(
            "window.wgpu_shared() returned None — GPUI_RENDERER=wgpu not active. \
             Showing UI only."
        );
        return Demo {
            bevy: None,
            adapter_name: "(no wgpu renderer)".into(),
            frame: 0,
        };
    };

    let info = shared.adapter_info.clone();
    println!(
        "Shared wgpu device: {} ({:?}); building Bevy view…",
        info.name, info.backend
    );

    let mut bevy = bevy_app::BevyView::new(&shared, 1024, 768);
    // One-time sanity render + readback so we know Bevy is drawing on the device.
    for _ in 0..3 {
        bevy.update();
    }
    let px = bevy.read_center_pixel();
    println!("Bevy center pixel after warmup (RGBA8): {px:?}");

    Demo {
        bevy: Some(bevy),
        adapter_name: info.name,
        frame: 0,
    }
}
