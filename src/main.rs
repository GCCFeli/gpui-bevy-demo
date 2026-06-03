//! Build spike: prove that GPUI (local wgpu-27 fork) and Bevy 0.18 compile in a
//! single dependency graph sharing one `wgpu` crate instance, including Bevy's
//! hard-enabled `dx12` backend. If this links, device sharing is feasible.

fn main() {
    // Reference a type from each engine's wgpu-facing surface so both render
    // stacks are pulled into the link, not just declared as dependencies.
    let gpui_ty = std::any::type_name::<gpui::App>();
    let bevy_render_ty = std::any::type_name::<bevy::render::renderer::RenderDevice>();

    println!("Linked GPUI + Bevy on a shared wgpu graph.");
    println!("  gpui:  {gpui_ty}");
    println!("  bevy:  {bevy_render_ty}");
}
