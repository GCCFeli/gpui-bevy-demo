# GPUI + Bevy integration — status & plan

Goal: an example with a **GPUI Component UI** and a **Bevy 3D view** in one window,
sharing a single wgpu device (zero-copy render-to-texture).

## DONE — full integration working

A single GPUI window shows a control panel (GPUI UI) next to a live Bevy 3D
spinning cube. Bevy renders into a texture on GPUI's **shared** wgpu device and
GPUI composites that texture each frame — no cross-device copy, no CPU readback
in the render path. Verified on Windows / Vulkan / NVIDIA RTX 5090.

Run:
```powershell
cd C:\Users\feli\git\gpui-wgpu\gpui-bevy-demo
cargo run   # main() sets GPUI_RENDERER=wgpu and GPUI_WGPU_FULL_DEVICE=1 itself
```

### Foundation (verified earlier)

- **gpui_wgpu downgraded wgpu 29 (zed fork) → wgpu 27 (crates.io)** so GPUI shares
  a wgpu crate instance with Bevy 0.18 (wgpu 27). Branch `bevy-integration` in
  `../zed`. zed manifest keeps wgpu vulkan-only; this standalone demo workspace
  has no `trash` dep, so Bevy's dx12 backend resolves `windows` 0.58 cleanly.

### What was built (milestones A–D)

- **A — expose the shared device.** GPUI core had no public path to the wgpu
  device. Added `gpui::SharedWgpu` + `Window::wgpu_shared()` plumbed through
  `PlatformWindow` → `gpui_windows::WindowsRenderer` → `WgpuRenderer::shared_handles()`.
  Gated by a new `gpui/wgpu` feature (enabled transitively by `gpui_windows/wgpu`).
  - Architecture note: deps flow `gpui_platform → gpui_windows → gpui_wgpu → gpui(core)`.
    An app must depend on **`gpui_platform`** (with `windows-wgpu`) to get a window;
    depending on `gpui` alone never instantiates the platform.

- **B — headless Bevy on the shared device.** `src/bevy_app.rs` builds an App with
  `RenderCreation::manual(...)` fed GPUI's device/queue/adapter/instance, no winit,
  driven by manual `app.update()`. Renders a PBR cube into a `RenderTarget::TextureView`
  (`ManualTextureViews`). Required plugin set (no DefaultPlugins): TaskPool, Time,
  FrameCount, Transform, **WindowPlugin{primary_window:None}**, **MeshPlugin**, Image,
  **bevy_camera::CameraPlugin**, RenderPlugin, CorePipeline, **bevy_light::LightPlugin**,
  Pbr — plus `Tonemapping::None` on the camera (no LUT in this minimal setup).
  - GPUI device widened to `adapter.limits()` when `GPUI_WGPU_FULL_DEVICE=1`
    (`wgpu_context.rs`), else Bevy hits downlevel-limit validation errors. Features
    are NOT widened (requesting all adapter features fails device creation).

- **C — external-texture composite path in gpui_wgpu.** New `vs_external`/`fs_external`
  WGSL + `external` pipeline/bind-group-layout sampling an arbitrary `wgpu::Texture`
  into element bounds. `WgpuRenderer::set_external_textures(Vec<ExternalTextureDraw>)`;
  drawn in the main pass after the scene. Exposed app-side as `gpui::WgpuOverlay` +
  `Window::set_wgpu_overlays()` (logical→device bounds via window scale factor).

- **D — per-frame orchestration + UI.** `src/main.rs`: each GPUI frame the view
  calls `bevy.update()`, sets the overlay to Bevy's texture at the left-pane rect,
  and `request_animation_frame()` to keep animating. Right pane is a GPUI control
  panel (adapter name, live frame counter). Ran 30 s stable, no validation errors.

## Possible follow-ups

- Color: Bevy renders to `Rgba8UnormSrgb`; GPUI samples it as an sRGB view
  (auto-linearized) and writes to a non-sRGB surface. Looks correct enough; for
  exactness sample via a non-sRGB (`Rgba8Unorm`) view of the same texture.
- Resize: overlay rect tracks `viewport_size()` each frame, but the Bevy target
  texture is a fixed 1024×768 — recreate it on large size changes for crispness.
- Swap the plain-div control panel for real `gpui-component` widgets.
- Input: forward mouse/keyboard from the left pane into Bevy (orbit camera, etc.).
- Reduce per-frame allocations in `draw_external_textures` (reuse a uniform buffer).
