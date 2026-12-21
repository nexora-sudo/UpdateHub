//! Single-draw-call custom WGSL backdrop renderer integrated directly into `eframe::egui_wgpu`.
//!
//! Renders subtle animated Fluent gradients, soft pointer-following ambient light,
//! scan-activity top-edge bloom, and procedural GPU background particles behind the main canvas
//! with zero per-frame GPU buffer allocations and automatic fallback if `wgpu` is unavailable.

use crate::ui::theme::Palette;
use eframe::egui_wgpu::{self, CallbackResources, RenderState, ScreenDescriptor};
use egui::{Color32, PaintCallbackInfo, Rect, Ui};
use std::borrow::Cow;
use tracing::{info, warn};

/// GPU uniform payload matching `BackdropUniforms` in `backdrop.wgsl` (80 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropUniforms {
    pub elapsed: f32,
    pub darkness: f32,
    pub scan_energy: f32,
    pub modal_dim: f32,
    pub pointer_uv: [f32; 2],
    pub aspect_ratio: f32,
    pub reduced_motion: bool,
    pub animate_orbs: bool,
    pub canvas_color: Color32,
    pub accent_color: Color32,
    pub secondary_color: Color32,
    pub particle_intensity: f32,
    pub pointer_light_intensity: f32,
}

impl BackdropUniforms {
    /// Builds properly calibrated uniform colors from the active Fluent [`Palette`].
    #[allow(clippy::too_many_arguments)]
    pub fn from_palette(
        palette: Palette,
        elapsed: f32,
        darkness: f32,
        scan_energy: f32,
        modal_dim: f32,
        pointer_uv: [f32; 2],
        rect: Rect,
        reduced_motion: bool,
    ) -> Self {
        let secondary_color = if palette.is_dark {
            Color32::from_rgb(0x4C, 0x3D, 0x99) // Subtle midnight indigo counterweight
        } else {
            Color32::from_rgb(0x63, 0x9D, 0xF2) // Soft airy sky tint
        };
        let aspect_ratio = (rect.width() / rect.height().max(1.0)).clamp(0.4, 4.0);
        Self {
            elapsed,
            darkness,
            scan_energy,
            modal_dim,
            pointer_uv,
            aspect_ratio,
            reduced_motion,
            animate_orbs: !reduced_motion,
            canvas_color: palette.bg_canvas,
            accent_color: palette.accent,
            secondary_color,
            particle_intensity: if reduced_motion { 0.0 } else { 0.85 },
            pointer_light_intensity: if reduced_motion { 0.0 } else { 1.0 },
        }
    }

    /// Applies granular performance feature intensities for particles, cursor light, and orb drift.
    #[inline]
    pub fn with_effects(
        mut self,
        particle_intensity: f32,
        pointer_light_intensity: f32,
        animate_orbs: bool,
    ) -> Self {
        self.particle_intensity = particle_intensity.clamp(0.0, 1.0);
        self.pointer_light_intensity = pointer_light_intensity.clamp(0.0, 1.0);
        self.animate_orbs = animate_orbs && !self.reduced_motion;
        self
    }

    /// Serializes the uniform struct to an 80-byte little-endian array matching WGSL `vec4<f32>` layout.
    pub fn to_wgsl_bytes(&self, is_srgb: bool) -> [u8; 80] {
        let rgb = |c: Color32| -> [f32; 3] {
            [
                c.r() as f32 / 255.0,
                c.g() as f32 / 255.0,
                c.b() as f32 / 255.0,
            ]
        };
        let canvas = rgb(self.canvas_color);
        let accent = rgb(self.accent_color);
        let secondary = rgb(self.secondary_color);
        let orb_motion = if self.animate_orbs && !self.reduced_motion {
            1.0
        } else {
            0.0
        };

        let floats: [f32; 20] = [
            // params
            self.elapsed,
            self.darkness,
            self.scan_energy,
            self.modal_dim,
            // view
            self.pointer_uv[0],
            self.pointer_uv[1],
            self.aspect_ratio,
            if is_srgb { 1.0 } else { 0.0 },
            // canvas_color + orb_motion
            canvas[0],
            canvas[1],
            canvas[2],
            orb_motion,
            // accent_color + particle_intensity
            accent[0],
            accent[1],
            accent[2],
            self.particle_intensity,
            // secondary_color + pointer_light_intensity
            secondary[0],
            secondary[1],
            secondary[2],
            self.pointer_light_intensity,
        ];

        let mut bytes = [0u8; 80];
        for (i, val) in floats.iter().enumerate() {
            bytes[i * 4..(i + 1) * 4].copy_from_slice(&val.to_le_bytes());
        }
        bytes
    }
}

/// Persistent GPU resources stored once in `egui_wgpu::CallbackResources`.
struct BackdropPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
    is_srgb: bool,
    last_uniform_bytes: Option<[u8; 80]>,
}

/// Initializes and registers the WGSL ambient backdrop pipeline onto `egui_wgpu`'s `RenderState`.
/// Returns `true` if GPU backdrop rendering is ready; gracefully returns `false` on unsupported setups.
pub fn init_gpu_backdrop(render_state: Option<&RenderState>) -> bool {
    let Some(rs) = render_state else {
        warn!("wgpu RenderState unavailable; using standard solid canvas fallback");
        return false;
    };

    let device = &rs.device;
    let target_format = rs.target_format;
    let is_srgb = target_format.is_srgb();

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("updatehub_backdrop_wgsl"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("backdrop.wgsl"))),
    });

    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("updatehub_backdrop_uniforms"),
        size: 80,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("updatehub_backdrop_bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(80),
            },
            count: None,
        }],
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("updatehub_backdrop_bg"),
        layout: &bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buffer.as_entire_binding(),
        }],
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("updatehub_backdrop_pipeline_layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("updatehub_backdrop_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    });

    rs.renderer
        .write()
        .callback_resources
        .insert(BackdropPipeline {
            pipeline,
            bind_group,
            uniform_buffer,
            is_srgb,
            last_uniform_bytes: None,
        });

    info!(
        ?target_format,
        is_srgb, "Initialized custom WGSL ambient backdrop pipeline"
    );
    true
}

struct BackdropCallback {
    uniforms: BackdropUniforms,
}

impl egui_wgpu::CallbackTrait for BackdropCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(res) = callback_resources.get_mut::<BackdropPipeline>() {
            let bytes = self.uniforms.to_wgsl_bytes(res.is_srgb);
            if res.last_uniform_bytes.as_ref() != Some(&bytes) {
                queue.write_buffer(&res.uniform_buffer, 0, &bytes);
                res.last_uniform_bytes = Some(bytes);
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        if let Some(res) = callback_resources.get::<BackdropPipeline>() {
            render_pass.set_pipeline(&res.pipeline);
            render_pass.set_bind_group(0, &res.bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

/// Schedules the single-draw-call WGSL backdrop across `rect` (or paints a clean solid fallback
/// when the GPU pipeline is disabled/unavailable).
pub fn paint_gpu_backdrop(ui: &Ui, rect: Rect, uniforms: BackdropUniforms, gpu_ready: bool) {
    if !rect.is_positive() {
        return;
    }
    if gpu_ready {
        let cb = egui_wgpu::Callback::new_paint_callback(rect, BackdropCallback { uniforms });
        ui.painter().add(egui::Shape::Callback(cb));
    } else {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::ZERO, uniforms.canvas_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_uniform_serialization_is_80_bytes_and_aligned() {
        let uniforms = BackdropUniforms::from_palette(
            Palette::DARK,
            1.25,
            1.0,
            0.5,
            0.0,
            [0.4, 0.6],
            Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 700.0)),
            false,
        );
        let bytes = uniforms.to_wgsl_bytes(false);
        assert_eq!(bytes.len(), 80);

        let elapsed = f32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let darkness = f32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let is_srgb = f32::from_le_bytes(bytes[28..32].try_into().unwrap());
        assert!((elapsed - 1.25).abs() < 1e-6);
        assert!((darkness - 1.0).abs() < 1e-6);
        assert!((is_srgb - 0.0).abs() < 1e-6);
    }
}
