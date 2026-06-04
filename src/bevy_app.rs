//! Milestone B: a headless Bevy app that shares GPUI's wgpu device/queue and
//! renders a spinning PBR cube into an offscreen texture (no winit, no window).
//!
//! The texture is created on GPUI's shared device, handed to Bevy as a
//! `ManualTextureView` (target of a `RenderTarget::TextureView` camera), and is
//! the same texture GPUI will later sample (milestone C). Frames are driven
//! manually via `BevyView::update()` so GPUI controls pacing.

use std::sync::Arc;

use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::{AssetPlugin, Assets};
use bevy::camera::{Camera3d, CameraPlugin, ManualTextureViewHandle, RenderTarget};
use bevy::color::Color;
use bevy::core_pipeline::CorePipelinePlugin;
use bevy::diagnostic::FrameCountPlugin;
use bevy::image::ImagePlugin;
use bevy::math::primitives::Cuboid;
use bevy::math::{UVec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d, MeshPlugin};
use bevy::pbr::{MeshMaterial3d, PbrPlugin, StandardMaterial};
use bevy::prelude::{Component, Query, Res, Transform, With};
use bevy::render::RenderPlugin;
use bevy::render::render_resource::TextureView as BevyTextureView;
use bevy::render::renderer::{
    RenderAdapter, RenderAdapterInfo, RenderDevice, RenderInstance, RenderQueue, WgpuWrapper,
};
use bevy::render::settings::RenderCreation;
use bevy::render::texture::{ManualTextureView, ManualTextureViews};
use bevy::time::{Time, TimePlugin};
use bevy::transform::TransformPlugin;
use bevy::window::{ExitCondition, WindowPlugin};

/// The slot in `ManualTextureViews` our render-target texture lives in.
const TARGET_HANDLE: ManualTextureViewHandle = ManualTextureViewHandle(0);
/// Render target format. sRGB so PBR tonemapping output looks right; GPUI will
/// sample this in milestone C.
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Marks the cube so the rotation system can find it.
#[derive(Component)]
struct Spin;

/// A headless Bevy world rendering into a GPUI-shared texture.
pub struct BevyView {
    app: App,
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    texture: wgpu::Texture,
    /// A view GPUI can sample / we can read back. Same texture Bevy renders to.
    #[allow(dead_code)]
    pub gpui_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl BevyView {
    /// Builds the headless Bevy app on GPUI's shared device and wires a camera
    /// to render into a freshly-created `width`x`height` texture.
    pub fn new(shared: &gpui::SharedWgpu, width: u32, height: u32) -> Self {
        let texture = shared.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bevy_render_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bevy_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let gpui_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Feed GPUI's wgpu objects into Bevy instead of letting it create its own.
        let render_creation = RenderCreation::manual(
            RenderDevice::from(shared.device.as_ref().clone()),
            RenderQueue(Arc::new(WgpuWrapper::new(shared.queue.as_ref().clone()))),
            RenderAdapterInfo(WgpuWrapper::new(shared.adapter_info.clone())),
            RenderAdapter(Arc::new(WgpuWrapper::new(shared.adapter.clone()))),
            RenderInstance(Arc::new(WgpuWrapper::new(shared.instance.clone()))),
        );

        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            TimePlugin,
            FrameCountPlugin,
            TransformPlugin,
            // Headless: register window event types but spawn no actual window
            // and never auto-exit (we drive frames manually). No winit involved.
            WindowPlugin {
                primary_window: None,
                primary_cursor_options: None,
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
            },
            AssetPlugin::default(),
            // Registers the `Mesh` asset (`Assets<Mesh>`); RenderPlugin only adds
            // the render-side mesh plugin, and PbrPlugin's fog setup needs this.
            MeshPlugin,
            ImagePlugin::default(),
            // Main-world camera plugin: inits `ClearColor` and the Visibility
            // plugins that compute `ViewVisibility` (required to render meshes).
            // Distinct from the render-side CameraPlugin that RenderPlugin adds.
            CameraPlugin,
            RenderPlugin {
                render_creation,
                // Compile pipelines synchronously so the cube renders on the
                // very first frames instead of after a few async warmups.
                synchronous_pipeline_compilation: true,
                ..Default::default()
            },
            CorePipelinePlugin,
            // Initializes main-world light resources (shadow maps, clusterable
            // object config) that PbrPlugin's extract systems read.
            bevy::light::LightPlugin,
            PbrPlugin::default(),
        ));
        app.add_systems(bevy::app::Update, rotate_cube);

        {
            let world = app.world_mut();

            // Register the external texture as the camera's render target.
            world.resource_mut::<ManualTextureViews>().insert(
                TARGET_HANDLE,
                ManualTextureView {
                    texture_view: BevyTextureView::from(bevy_view),
                    size: UVec2::new(width, height),
                    view_format: TARGET_FORMAT,
                },
            );

            let mesh = world.resource_mut::<Assets<Mesh>>().add(Cuboid::new(1.6, 1.6, 1.6));
            let material = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    base_color: Color::srgb(0.9, 0.2, 0.25),
                    ..Default::default()
                });
            world.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default(), Spin));

            world.spawn((
                bevy::light::DirectionalLight::default(),
                Transform::from_xyz(4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
            ));

            // In Bevy 0.18 the render target and ambient light are components on
            // the camera entity (no longer a `Camera` field / global resource).
            world.spawn((
                Camera3d::default(),
                // Tonemapping samples an embedded LUT image; in this minimal
                // headless setup that LUT isn't available, so disable it (else
                // the pass outputs Bevy's magenta missing-texture fallback).
                bevy::core_pipeline::tonemapping::Tonemapping::None,
                bevy::core_pipeline::tonemapping::DebandDither::Disabled,
                RenderTarget::TextureView(TARGET_HANDLE),
                bevy::light::AmbientLight {
                    color: Color::WHITE,
                    brightness: 600.0,
                    ..Default::default()
                },
                Transform::from_xyz(0.0, 1.6, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
            ));
        }

        // Required before manually driving update() (App::run would do this).
        app.finish();
        app.cleanup();

        Self {
            app,
            device: shared.device.clone(),
            queue: shared.queue.clone(),
            texture,
            gpui_view,
            width,
            height,
        }
    }

    /// Advances the Bevy world by one frame, rendering into the shared texture.
    pub fn update(&mut self) {
        self.app.update();
    }

    /// Reads back the center pixel of the rendered texture (RGBA8). Used to
    /// verify Bevy actually drew geometry on the shared device.
    pub fn read_center_pixel(&self) -> [u8; 4] {
        const BPP: u32 = 4;
        const ALIGN: u32 = 256; // wgpu COPY_BYTES_PER_ROW_ALIGNMENT
        let padded_bpr = ((self.width * BPP + ALIGN - 1) / ALIGN) * ALIGN;
        let size = (padded_bpr * self.height) as u64;

        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bevy_readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("bevy_readback_encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });

        let data = slice.get_mapped_range();
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let idx = (y * padded_bpr + x * BPP) as usize;
            [data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]
        };
        let center = sample(self.width / 2, self.height / 2);
        let corner = sample(4, 4);
        println!("    corner pixel (clear color): {corner:?}");
        drop(data);
        buffer.unmap();
        center
    }
}

/// Spins the cube around two axes each frame.
fn rotate_cube(time: Res<Time>, mut query: Query<&mut Transform, With<Spin>>) {
    let dt = time.delta_secs();
    for mut transform in &mut query {
        transform.rotate_y(dt * 0.9);
        transform.rotate_x(dt * 0.5);
    }
}
