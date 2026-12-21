// UpdateHub Fluent Ambient Backdrop Shader (WGSL / wgpu)
//
// Single-draw-call fullscreen triangle rendering:
// 1. Subtle animated multi-stop Fluent gradient (Dark graphite / Light Mica)
// 2. Soft animated ambient lighting orbs + Fluent pointer-following halo
// 3. Analytical 2-layer procedural background particle motes (zero vertex/instance buffers)
// 4. Calm scan-activity radial bloom + modal frosted depth vignette
// 5. Anti-banding interleaved gradient dithering + exact sRGB/linear output matching

struct BackdropUniforms {
    // x: elapsed_time, y: darkness (0..1), z: scan_energy (0..1), w: modal_dim (0..1)
    params: vec4<f32>,
    // x: pointer_u (0..1), y: pointer_v (0..1), z: aspect_ratio (w/h), w: is_srgb (0 or 1)
    view: vec4<f32>,
    // rgb: palette.bg_canvas (sRGB 0..1), w: orb_motion (0 = static, 1 = animated)
    canvas_color: vec4<f32>,
    // rgb: palette.accent (sRGB 0..1), w: particle_intensity (0..1)
    accent_color: vec4<f32>,
    // rgb: secondary accent tint (sRGB 0..1), w: pointer_light_intensity (0..1)
    secondary_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: BackdropUniforms;

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    // Fullscreen triangle covering NDC [-1, 1] with 3 vertices and zero vertex buffers.
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    var out: VertexOut;
    out.clip_pos = vec4<f32>(x, -y, 0.0, 1.0);
    // uv: (0, 0) top-left, (1, 1) bottom-right
    out.uv = vec2<f32>((x + 1.0) * 0.5, (y + 1.0) * 0.5);
    return out;
}

// Fast 2D hash for procedural particle placement (zero texture lookups).
fn hash22(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

// Interleaved gradient noise for banding-free 8-bit gradients.
fn ign_dither(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

// Evaluates one sparse procedural layer of softly twinkling background motes.
fn particle_layer(uv: vec2<f32>, aspect: f32, grid_scale: f32, drift_speed: f32, time: f32) -> f32 {
    var st = vec2<f32>(uv.x * aspect, uv.y) * grid_scale;
    // Gentle upward float + whisper-soft horizontal sway
    st.y += time * drift_speed;
    st.x += sin(time * 0.25 + uv.y * 3.0) * 0.14;

    let cell = floor(st);
    let local = fract(st) - 0.5;
    let rnd = hash22(cell);

    // Keep particle field sparse and refined (~45% of cells populated)
    if rnd.x > 0.45 {
        return 0.0;
    }

    let offset = (rnd - 0.5) * 0.56;
    let delta = local - offset;
    let radius = mix(0.022, 0.055, rnd.y);
    let max_r = radius * 3.0;
    let dist_sq = dot(delta, delta);
    if dist_sq > max_r * max_r {
        return 0.0;
    }

    let dist = sqrt(dist_sq);
    let glow = smoothstep(radius, 0.0, dist);
    let soft_halo = smoothstep(max_r, 0.0, dist) * 0.22;
    let twinkle = 0.55 + 0.45 * sin(time * (0.9 + rnd.y * 1.4) + rnd.x * 24.0);

    return (glow * glow + soft_halo) * twinkle;
}

fn srgb_to_linear_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(col: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_channel(col.r),
        srgb_to_linear_channel(col.g),
        srgb_to_linear_channel(col.b),
    );
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let time = u.params.x;
    let darkness = clamp(u.params.y, 0.0, 1.0);
    let scan_energy = clamp(u.params.z, 0.0, 1.0);
    let modal_dim = clamp(u.params.w, 0.0, 1.0);
    let pointer = u.view.xy;
    let aspect = max(u.view.z, 0.5);
    let is_srgb = u.view.w;
    let orb_motion = u.canvas_color.w;
    let particle_strength = clamp(u.accent_color.w, 0.0, 1.0);
    let pointer_strength = clamp(u.secondary_color.w, 0.0, 1.0);

    let uv = in.uv;
    let aspect_scale = vec2<f32>(aspect, 1.0);
    let base = u.canvas_color.rgb;
    let accent = u.accent_color.rgb;
    let secondary = u.secondary_color.rgb;

    // 1. Subtle animated multi-stop Fluent atmospheric gradient (avoids sqrt via squared distance)
    var orb1_center = vec2<f32>(0.84, 0.14);
    var orb2_center = vec2<f32>(0.16, 0.86);
    if orb_motion > 0.5 {
        let phase = time * 0.22;
        orb1_center += vec2<f32>(0.045 * sin(phase), 0.035 * cos(phase * 0.8));
        orb2_center += vec2<f32>(0.04 * cos(phase * 0.7), 0.03 * sin(phase * 0.9));
    }

    let v_orb1 = (uv - orb1_center) * aspect_scale;
    let v_orb2 = (uv - orb2_center) * aspect_scale;

    let orb1 = exp(-dot(v_orb1, v_orb1) * 2.1);
    let orb2 = exp(-dot(v_orb2, v_orb2) * 2.6);

    // Subtle elevation gradient from top-center to bottom-edge
    let vertical_sheen = (1.0 - uv.y) * 0.022 * mix(0.6, 1.0, darkness);

    // Light vs Dark intensity calibration so UI cards always pop cleanly
    let orb1_weight = mix(0.055, 0.095, darkness) + scan_energy * 0.045;
    let orb2_weight = mix(0.035, 0.065, darkness);

    var color = base + vec3<f32>(vertical_sheen);
    color = mix(color, accent, clamp(orb1 * orb1_weight, 0.0, 0.18));
    color = mix(color, secondary, clamp(orb2 * orb2_weight, 0.0, 0.12));

    // 2. Soft Fluent pointer-following ambient lighting halo (skipped cleanly when disabled)
    if pointer_strength > 0.005 {
        let v_ptr = (uv - pointer) * aspect_scale;
        let ptr_glow = exp(-dot(v_ptr, v_ptr) * 5.2);
        let ptr_weight = mix(0.028, 0.055, darkness) * pointer_strength;
        color = mix(color, accent, clamp(ptr_glow * ptr_weight, 0.0, 0.09));
    }

    // 3. Calm scan / update top-horizon breathing wave when actively checking or installing
    if scan_energy > 0.005 {
        let wave_x = fract(time * 0.28);
        let dx = abs(uv.x - wave_x);
        let wrap_dx = min(dx, 1.0 - dx);
        let horizon = exp(-uv.y * 9.0) * exp(-wrap_dx * wrap_dx * 16.0);
        let breath = 0.72 + 0.28 * sin(time * 2.2);
        color = mix(color, accent, clamp(horizon * scan_energy * breath * 0.16, 0.0, 0.2));
    }

    // 4. Analytical 2-layer GPU background particle field (skipped cleanly when disabled)
    if particle_strength > 0.01 {
        let p_far = particle_layer(uv, aspect, 7.5, 0.038, time);
        let p_near = particle_layer(uv + vec2<f32>(0.37, 0.19), aspect, 4.8, 0.062, time);
        let particles = (p_far * 0.55 + p_near * 0.75) * particle_strength;
        let particle_tint = mix(accent, vec3<f32>(0.85, 0.93, 1.0), darkness * 0.65);
        let p_alpha = clamp(particles * mix(0.09, 0.14, darkness), 0.0, 0.22);
        color = mix(color, particle_tint, p_alpha);
    }

    // 5. Soft edge vignette + modal frosted depth darkening
    let centered = uv - vec2<f32>(0.5, 0.5);
    let vignette = dot(centered, centered);
    color *= 1.0 - vignette * mix(0.035, 0.12, darkness);
    if modal_dim > 0.001 {
        let focus_dim = mix(0.08, 0.18, darkness) * modal_dim * (0.65 + vignette * 0.9);
        color *= 1.0 - clamp(focus_dim, 0.0, 0.35);
    }

    // 6. Subtle 1-LSB dithering to eliminate gradient banding on 8-bit displays
    let dither = (ign_dither(in.clip_pos.xy) - 0.5) / 255.0;
    color = clamp(color + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));

    if is_srgb > 0.5 {
        color = srgb_to_linear(color);
    }

    return vec4<f32>(color, 1.0);
}
