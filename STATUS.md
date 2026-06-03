# GPUI + Bevy integration — status & plan

Goal: an example with a **GPUI Component UI** and a **Bevy 3D view** in one window,
sharing a single wgpu device (zero-copy render-to-texture).

## Done & verified

- **gpui_wgpu downgraded wgpu 29 (zed fork) → wgpu 27 (crates.io)** so GPUI can share
  a wgpu crate instance with Bevy 0.18 (which targets wgpu 27).
  - Branch `bevy-integration` in `../zed`, commits `3a62bc6451` and `5011bbc88d`.
  - zed manifest keeps wgpu **vulkan-only** (the zed app's `trash` dep pins
    `windows` 0.56, which breaks the wgpu-hal dx12 backend).
  - Ported API deltas in `crates/gpui_wgpu/src/`: `get_current_texture`
    (enum → `Result`), `InstanceDescriptor.display` removed +
    `raw_display_handle_for`, `Instance::new(&desc)`, sync `enumerate_adapters`,
    `pop_error_scope`, `PipelineLayoutDescriptor.push_constant_ranges`, `multiview`.
  - `gpui` example `hello_world` compiles + renders on Vulkan/wgpu 27.

- **This demo workspace proves gpui + bevy link in one graph.**
  - `cargo run` prints both `gpui::App` and `bevy ...::RenderDevice` types.
  - Single `wgpu 27.0.1`; Bevy's hard-enabled **dx12** backend compiles because
    this workspace has no `trash`, so `gpu-allocator` resolves `windows` 0.58 to
    match `wgpu-hal` (no D3D12 type mismatch).

## Remaining steps (the actual rendering integration)

1. **Expose `GpuContext`** (device/queue/adapter/instance) publicly from `gpui_wgpu`.
2. **Share the device with Bevy**: build the Bevy `App` headless (no winit) and feed
   GPUI's device/queue/adapter/instance via `RenderPlugin { render_creation:
   RenderCreation::Manual(...) }`.
3. **Bevy render-to-texture**: a `Camera` with `target` = an `Image` backed by a
   wgpu texture (shared device), rendering a simple scene (spinning cube).
4. **GPUI external-texture element** (hardest): add a draw path in
   `gpui_wgpu`'s renderer to sample an externally-provided `wgpu::Texture`
   (Bevy's render target) into a GPUI element's bounds — a textured quad.
5. **Per-frame orchestration**: each GPUI frame, `app.update()` the Bevy world so it
   renders into the shared texture, then GPUI composites it. Wrap with
   gpui-component UI (controls). Both engines on the same device/queue, so
   synchronization is a queue submission ordering concern, not cross-device.

## How to resume

```powershell
cd C:\Users\feli\git\gpui-wgpu\gpui-bevy-demo
$env:GPUI_RENDERER = "wgpu"
cargo run
```

Bevy feature set (in `Cargo.toml`) is currently minimal (`bevy_pbr`,
`bevy_core_pipeline`, `bevy_asset`); add what each step needs.
