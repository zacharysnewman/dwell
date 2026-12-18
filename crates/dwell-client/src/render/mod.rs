//! Dwell's wgpu renderer (ARCHITECTURE.md §5, ADR 0028; WebGPU only): terrain chunks, LOD sections
//! with their skirts and stand-ins, players, the block outline, debug lines, the sky, height fog
//! and tone mapping. The scene draws in two passes split at LOD_NEAR_SPLIT_M (§6.6) into an
//! offscreen frame (`frame.rs`: linear colour and view depth); a composite pass tone-maps, fogs and
//! puts the sky behind it into the canvas, and the lines draw over that. Everything is drawn
//! relative to the camera (origins in f64, offsets in f32), so the world stays precise far from
//! the origin. It is the Three.js renderer's interface (render/Renderer.ts) in Rust.

pub mod arena;
pub mod blades;
pub mod blasts;
pub mod bloom;
pub mod camera;
pub mod characters;
pub mod display;
pub mod face_shading;
pub mod flames;
pub mod flow;
pub mod frame;
pub mod fxaa;
pub mod geometry;
pub mod glitter;
pub mod heightfield;
pub mod impostors;
pub mod lights;
pub mod lod_map;
pub mod lod_shadows;
pub mod moon;
pub mod pacing;
pub mod pipeline;
pub mod pixel_art;
pub mod point_shadows;
pub mod reflection;
pub mod seam;
pub mod shaders;
pub mod shadows;
pub mod skinned;
pub mod ssao;
pub mod staged;
pub mod streaming;
pub mod timing;
pub mod tree_fade;
#[cfg(test)]
mod tree_once;
pub mod upscale;
pub mod water;
pub mod water_debug;
pub mod water_glide;
pub mod water_tiles;
pub mod waterfalls;

use dwell_world::hash::HashMap;

use dwell_game::brush_tool::{BrushOutline, GhostFace, GhostKind};
use dwell_lod::fade::Fade;
use dwell_look::clouds::{CLOUDS, CloudQuality, cloud_disc, cloud_uniforms, rim_cover};
use dwell_look::daynight::{DAY_SKY_FLOATS, DayState};
use dwell_look::fog::{self, fog_sigma};
use dwell_look::lod_shadows::LOD_SHADOWS;
use dwell_look::motion::{MOTION, vanishing_point};
use dwell_look::outline::{OUTLINE, OutlineMode, outline_uniforms};
use dwell_look::pixel_art::{AtlasFilter, PIXEL_ART, PixelArtPreset};
use dwell_look::reflections::{REFLECTIONS, reflection_uniforms};
use dwell_look::shadows::{SHADOWS, ShadowQuality, ShadowTier};
use dwell_look::shafts::{
    LIGHT_SHAFT_VEC4S, ShaftLight, ShaftQuality, ShaftTier, ShaftView, light_shaft_uniforms,
    shaft_uniforms,
};
use dwell_look::{DEFAULT_EXPOSURE, hex, sanitize_exposure, srgb_to_linear};
use dwell_mesh::{ChunkMeshes, FlatMesh, MeshArrays, SectionMeshes};
use dwell_world::fluid::EyeFluid;
use dwell_world::{CELL_H, CHUNK_EXTENT_M, ChunkCoord, FaceFrame, chunk_of, chunk_origin_m};

use arena::{Arena, ArenaRef, Region};
use camera::{Basis, V3, aim, mul, perspective_reversed, vertical_fov, view_matrix};
pub use display::RenderStats;
use frame::{DEPTH, DEPTH_CLEAR, DEPTH_COMPARE, HDR, Targets, VIEW_DEPTH};
use seam::TerrainRenderer;
use timing::GpuTimer;
use water::WaterQuality;
use water_tiles::WaterTiles;

/// Beyond this the far pass draws (§6.6); the near pass's far plane.
pub const NEAR_SPLIT: f64 = dwell_protocol::lod::NEAR_SPLIT_M as f64;
pub const NEAR_PLANE: f64 = 0.05;
pub const FAR_PLANE: f64 = 5e7;
/// Face-local height the default terrain stays under (m): above the highest of it and of the
/// terrain drawn (`far_pass_near`), nothing is nearer than the altitude over it, so the far pass's
/// near plane moves out with it.
const TERRAIN_TOP_M: f64 = 1024.0;

/// The far pass's near plane for an eye at face-local height `eye_y` (m) over terrain drawn up to
/// face-local `drawn_top` (m; the highest top of the sections and chunks shown, or −∞): pushed out
/// with the altitude over the higher of it and `TERRAIN_TOP_M`, never inside the near pass's split.
/// A test world's 4800 m peak stands far over `TERRAIN_TOP_M`: from over its summit the near plane
/// clipped the cone (docs/BUGS.md #68).
///
/// `nearest_piece_m` is the distance from the eye to the nearest shown piece's bounding sphere
/// (∞ with none): the plane stays short of it too. The moon's near mesh is a piece (M-5): from home
/// ~600 km up its orbit, near it, the plane sat at ~480 km by the altitude alone and clipped the
/// whole mesh, its far disc already off, so nothing drew (BUGS.md #149).
pub fn far_pass_near(eye_y: f64, drawn_top: f64, nearest_piece_m: f64) -> f64 {
    let altitude = eye_y - TERRAIN_TOP_M.max(drawn_top);
    (NEAR_SPLIT * 0.95).max((altitude * 0.8).min(nearest_piece_m * 0.8))
}
pub const SAMPLES: u32 = 4;

// A CPU (software) adapter — SwiftShader: CI, machines without a GPU — draws the cheapest tier of
// everything, whatever the settings: there every pixel and sample is the CPU's time, shared with
// the game and its workers, and a frame of the full look takes whole seconds (CI's e2e suite timed
// out). The functions below are that policy, one per cost; a GPU keeps the settings.

pub fn is_cpu(device_type: wgpu::DeviceType) -> bool {
    device_type == wgpu::DeviceType::Cpu
}

/// Multisampling for an adapter: 4× on a GPU; none on a CPU adapter.
pub fn samples_for(device_type: wgpu::DeviceType, requested: u32) -> u32 {
    if is_cpu(device_type) || requested == 1 {
        1
    } else {
        SAMPLES
    }
}

/// WebGPU's largest `maxAnisotropy`.
pub const MAX_ANISOTROPY: u16 = 16;

/// The block atlas's anisotropic filtering for the setting's `requested` (shared/render/
/// antialias.json `anisotropy`): 1 (off) on a CPU adapter (the cheapest tier: a loop of taps per
/// pixel), else the request in [1, 16].
pub fn anisotropy_for(device_type: wgpu::DeviceType, requested: u16) -> u16 {
    if is_cpu(device_type) {
        1
    } else {
        requested.clamp(1, MAX_ANISOTROPY)
    }
}

/// Whether the FXAA post pass runs (the Anti-aliasing setting's `fxaa`): never on a CPU adapter.
pub fn fxaa_for(device_type: wgpu::DeviceType, on: bool) -> bool {
    on && !is_cpu(device_type)
}

/// The block atlas's sampler for `anisotropy` (`anisotropy_for`). Off (1) it is the crisp sampler:
/// nearest up close, filtered between mips far away. Anisotropic filtering needs every filter linear
/// (WebGPU), so from 2 the magnification is linear too, and the shaders keep texels crisp up close
/// by sampling level 0 at texel centres (shaders.rs `atlas_crisp`).
pub fn atlas_sampler_descriptor(anisotropy: u16) -> wgpu::SamplerDescriptor<'static> {
    let anisotropy = anisotropy.clamp(1, MAX_ANISOTROPY);
    wgpu::SamplerDescriptor {
        label: Some("atlas"),
        mag_filter: if anisotropy > 1 {
            wgpu::FilterMode::Linear
        } else {
            wgpu::FilterMode::Nearest
        },
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: anisotropy,
        ..Default::default()
    }
}

/// The clouds a frame draws with the Clouds setting `quality`: none on a CPU adapter (the deck's
/// per-pixel noise).
pub fn clouds_for(device_type: wgpu::DeviceType, quality: CloudQuality) -> CloudQuality {
    if is_cpu(device_type) {
        CloudQuality::Off
    } else {
        quality
    }
}

/// The clouds' baked shape noise on the GPU (docs/CLOUDS.md §9.3): the base and detail 3D textures
/// at the data's sizes (`form.baseSize`, `form.detailSize`; RGBA8), made empty at start and filled
/// slab by slab from the job workers' bakes (`Job::CloudNoise`), and their repeating trilinear
/// sampler. The volume draws once every slab of both has arrived.
pub struct CloudNoise {
    base: (wgpu::Texture, wgpu::TextureView),
    detail: (wgpu::Texture, wgpu::TextureView),
    sampler: wgpu::Sampler,
    /// The weather field's map (docs/CLOUDS.md §11; RGBA8, `weatherField.sizeCells`²): neutral
    /// weather until the first bake comes back from the job workers, then the latest.
    weather: (wgpu::Texture, wgpu::TextureView),
    /// The map it holds (its face, corner and clock), and whether a bake is out.
    weather_at: Option<dwell_look::weather_field::MapAt>,
    weather_pending: bool,
    /// The slices of each texture written so far (base, detail).
    written: [u32; 2],
    /// The bake was handed to the game (`Renderer::take_cloud_noise_request`).
    requested: bool,
}

impl CloudNoise {
    fn new(device: &wgpu::Device, t: &dwell_look::clouds::CloudTunables) -> Self {
        let make = |label, size: u32| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: size,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            (texture, view)
        };
        let repeat = wgpu::AddressMode::Repeat;
        let n = t.weather_field.size_cells;
        let weather = {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cloud weather map"),
                size: wgpu::Extent3d {
                    width: n,
                    height: n,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            (texture, view)
        };
        Self {
            base: make("cloud base noise", t.form.base_size),
            detail: make("cloud detail noise", t.form.detail_size),
            weather,
            weather_at: None,
            weather_pending: false,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("cloud noise"),
                address_mode_u: repeat,
                address_mode_v: repeat,
                address_mode_w: repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            written: [0, 0],
            requested: false,
        }
    }

    /// Both textures are whole.
    fn ready(&self) -> bool {
        self.written[0] >= self.base.0.size().depth_or_array_layers
            && self.written[1] >= self.detail.0.size().depth_or_array_layers
    }

    /// The neutral weather everywhere (before the first bake): written once at start.
    fn write_neutral_weather(&self, queue: &wgpu::Queue, t: &dwell_look::clouds::CloudTunables) {
        let cell = dwell_look::weather_field::encode(
            t,
            &dwell_look::weather_field::WeatherCell::neutral(t),
        );
        let n = t.weather_field.size_cells as usize;
        self.write_weather(queue, &cell.repeat(n * n));
    }

    fn write_weather(&self, queue: &wgpu::Queue, texels: &[u8]) {
        let n = self.weather.0.size().width;
        if texels.len() != (4 * n * n) as usize {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.weather.0,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * n),
                rows_per_image: Some(n),
            },
            wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: 1,
            },
        );
    }

    fn write(&mut self, queue: &wgpu::Queue, detail: bool, z0: u32, texels: &[u8]) {
        let (tex, k) = if detail {
            (&self.detail.0, 1)
        } else {
            (&self.base.0, 0)
        };
        let n = tex.size().width;
        let slices = (texels.len() / (4 * (n * n) as usize)) as u32;
        if slices == 0 || z0 + slices > n {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z: z0 },
                aspect: wgpu::TextureAspect::All,
            },
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * n),
                rows_per_image: Some(n),
            },
            wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: slices,
            },
        );
        self.written[k] += slices;
    }
}

/// The clouds' shape-noise bake as worker jobs (`Job::CloudNoise`): (detail, z0, z1) slabs of at
/// most `slices` slices each, the base's then the detail's.
pub fn cloud_noise_slabs(
    t: &dwell_look::clouds::CloudTunables,
    slices: u32,
) -> Vec<(bool, u32, u32)> {
    let mut out = Vec::new();
    for (detail, size) in [(false, t.form.base_size), (true, t.form.detail_size)] {
        let mut z = 0;
        while z < size {
            let z1 = (z + slices.max(1)).min(size);
            out.push((detail, z, z1));
            z = z1;
        }
    }
    out
}

/// The volumetric clouds' buffer size for a drawing buffer of `size` at `tier` (its resolution
/// divisor, rounded up); 1 × 1 without the volume.
pub fn cloud_buffer_size(
    size: (u32, u32),
    tier: Option<dwell_look::clouds::VolumeTier>,
) -> (u32, u32) {
    tier.map_or((1, 1), |t| {
        let d = t.divisor.max(1);
        (size.0.div_ceil(d).max(1), size.1.div_ceil(d).max(1))
    })
}

/// How far (m) the eye may move in one frame and keep the clouds' history: past it (a teleport, a
/// respawn) the accumulation starts over.
pub const CLOUD_HISTORY_JUMP_M: f64 = 200.0;

/// The clouds pass's uniform (`CloudPrev`, docs/CLOUDS.md §8.6): the last frame's camera `prev`
/// (none: this frame's, with no history), the share `blend` of the new frame, the frame index and
/// how far the eye moved.
pub fn cloud_prev_block(
    prev: Option<([[f32; 4]; 4], V3)>,
    view: [[f32; 4]; 4],
    eye: V3,
    blend: f64,
    frame_index: u32,
) -> [[f32; 4]; 5] {
    let (camera, moved, share) = match prev {
        Some((camera, then)) => {
            let d = ((eye[0] - then[0]).powi(2)
                + (eye[1] - then[1]).powi(2)
                + (eye[2] - then[2]).powi(2))
            .sqrt();
            (
                camera,
                d,
                if d > CLOUD_HISTORY_JUMP_M { 1.0 } else { blend },
            )
        }
        None => (view, 0.0, 1.0),
    };
    [
        camera[0],
        camera[1],
        camera[2],
        camera[3],
        [share as f32, (frame_index % 4096) as f32, moved as f32, 0.0],
    ]
}

/// The water a frame draws with the Water setting `quality`: the data's CPU tier on a CPU adapter
/// (opaque: no scene copy, one layer of ripples; shared/look/watertiers.json `cpu`).
pub fn water_for(device_type: wgpu::DeviceType, quality: WaterQuality) -> WaterQuality {
    if is_cpu(device_type) {
        WaterQuality::cpu()
    } else {
        quality
    }
}

/// Whether the near water's surface is drawn from the GPU heightfield: the tier's switch, unless the
/// dev override (`?heightfield=0|1`) forces it.
pub fn heightfield_drawn(tier: bool, forced: Option<bool>) -> bool {
    forced.unwrap_or(tier)
}

/// Whether the wind's edge blur draws (four more loads of the finished image per pixel): not on a
/// CPU adapter. The streaks and vignette still do.
pub fn motion_blur_for(device_type: wgpu::DeviceType) -> bool {
    !is_cpu(device_type)
}

/// Whether this frame draws the wind (docs/MOTION_EFFECTS.md): then the composite writes the
/// finished image (`finished_fs`) and the motion pass (`motion_fs`) reads it, blurs it and draws
/// the streaks over it into the canvas; otherwise the composite draws into the canvas
/// (`composite_fs`). The shader's own test of the intensity (`frame.wind_point.z`) is the same.
pub fn motion_pass(wind_intensity: f64) -> bool {
    wind_intensity > 1e-3
}

/// The light shafts a frame draws with the Light shafts setting `quality` (ADR 0064): none on a CPU
/// adapter (a loop of samples per pixel).
pub fn shafts_for(device_type: wgpu::DeviceType, quality: ShaftQuality) -> ShaftQuality {
    if is_cpu(device_type) {
        ShaftQuality::Off
    } else {
        quality
    }
}

/// Whether the leaf cards (shared/look/leaves.json `cards`) are meshed: the data's switch for the
/// tier (`cards.tiers`: a CPU adapter's, the cheapest tier of everything; else a phone page's or a
/// desktop's; their alpha-cut overdraw is per pixel), unless the dev override (`?cards=0|1`)
/// forces it.
pub fn cards_for(device_type: wgpu::DeviceType, phone: bool, forced: Option<bool>) -> bool {
    let tiers = dwell_look::leaves::LEAVES.cards.tiers;
    forced.unwrap_or(if is_cpu(device_type) {
        tiers.cpu
    } else if phone {
        tiers.phone
    } else {
        tiers.desktop
    })
}

/// The Tall grass setting (0–1) as the mesher's percent of cross plants
/// (`dwell_mesh::ChunkFlags::plants`); anything not a number draws them all.
pub fn plant_percent_of(tall_grass: f64) -> u8 {
    if tall_grass.is_finite() {
        (tall_grass.clamp(0.0, 1.0) * 100.0).round() as u8
    } else {
        100
    }
}

/// Whether the moon's disc is lit by its baked normals (moon.rs): not on a CPU adapter, which
/// draws its baked albedo alone, lit as a flat disc.
pub fn moon_normals_for(device_type: wgpu::DeviceType) -> bool {
    !is_cpu(device_type)
}

/// Whether the night sky draws its stars (a hashed grid per pixel): not on a CPU adapter.
pub fn stars_for(device_type: wgpu::DeviceType) -> bool {
    !is_cpu(device_type)
}

/// Whether the flames are animated (docs/LIGHTS.md §6): a CPU adapter draws them still (no noise,
/// no embers).
pub fn flames_animated(device_type: wgpu::DeviceType) -> bool {
    !is_cpu(device_type)
}

/// The stars' visibility in the day sky block (`DaySky.stars.x`, dwell-look's `pack`: the ninth
/// vec4).
const DAY_STARS: usize = 8 * 4;

/// The drawing buffer's share of the screen's pixels on a CPU adapter (each axis): the frame's
/// cost there is per pixel (measured on SwiftShader: 0.75 frames/s at full size, 1.5 at half).
pub const CPU_RESOLUTION: f64 = 0.5;

/// The drawing buffer's pixels per CSS pixel on an adapter, for a screen of `pixel_ratio`
/// (the device's, capped, times `?scale=`): that ratio on a GPU, `CPU_RESOLUTION` of it on a CPU.
pub fn pixel_ratio_for(device_type: wgpu::DeviceType, pixel_ratio: f64) -> f64 {
    if is_cpu(device_type) {
        pixel_ratio * CPU_RESOLUTION
    } else {
        pixel_ratio
    }
}

/// The pixel-art preview a frame draws with the preset asked for (`?pixelart=`): none on a CPU
/// adapter (a preview; the CPU tier keeps its own reduced buffer).
pub fn pixel_art_for(
    device_type: wgpu::DeviceType,
    preset: Option<&'static PixelArtPreset>,
) -> Option<&'static PixelArtPreset> {
    preset.filter(|_| !is_cpu(device_type))
}

/// How the composite splits the view at the waterline (WATER_RENDERING.md §10; `frame.water.x`):
/// 1 the eye so deep under the surface that no pixel's lens point reaches it (past the look's
/// `reach_m`, so the switch changes no pixel: the whole view under, the
/// cheap path, no per-pixel test); within the line's reach, 2 with the eye under the surface and 3
/// above it, each pixel under it or not by its own ray.
fn waterline_state(e: EyeFluid, eye_y: f64, face: FaceFrame) -> f32 {
    let name = dwell_blocks::FLUIDS
        .get(usize::from(e.fluid))
        .map_or("", |f| f.name);
    let look = dwell_look::underwater::underwater_look(name);
    let depth = face.y(e.surface_y) - face.y(eye_y);
    if !e.under {
        3.0
    } else if depth > look.reach_m() {
        1.0
    } else {
        2.0
    }
}

/// A shaking block's cells (world, `lo` to `hi`) and its scale on x and z (>= 1), for the frame
/// (shaders.rs `block_shake`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockShake {
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    pub scale: [f64; 2],
}

/// The frame uniform's `shake_*` vec4s: the centre relative to `eye` (w 1), the half-size, the
/// scale (x, 1, z); zeros when nothing shakes.
pub(crate) fn shake_uniforms(shake: Option<BlockShake>, eye: [f64; 3]) -> [[f32; 4]; 3] {
    let Some(b) = shake else {
        return [[0.0; 4]; 3];
    };
    let c: [f64; 3] = std::array::from_fn(|k| 0.5 * (b.lo[k] + b.hi[k]) - eye[k]);
    let h: [f64; 3] = std::array::from_fn(|k| 0.5 * (b.hi[k] - b.lo[k]));
    [
        [c[0] as f32, c[1] as f32, c[2] as f32, 1.0],
        [h[0] as f32, h[1] as f32, h[2] as f32, 0.0],
        [b.scale[0] as f32, 1.0, b.scale[1] as f32, 0.0],
    ]
}

/// A hull's dry air this frame (docs/CANNONS.md §12 H3): its box's centre (world m), half-size (its
/// body's frame) and the body's rotation (x, y, z, w).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DryHull {
    pub centre: [f64; 3],
    pub half: [f64; 3],
    pub rotation: [f64; 4],
}

/// The frame uniform's `dry_hulls` (shaders.rs `in_dry_hull`): for each of `DRY_HULLS` (the first
/// of `hulls`), its centre relative to `eye` (w 1), its half-size and rotation; zeros past them.
pub(crate) fn dry_hull_uniforms(hulls: &[DryHull], eye: [f64; 3]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(DRY_HULLS * 3);
    for k in 0..DRY_HULLS {
        match hulls.get(k) {
            Some(h) => {
                let c: [f64; 3] = std::array::from_fn(|i| h.centre[i] - eye[i]);
                out.push([c[0] as f32, c[1] as f32, c[2] as f32, 1.0]);
                out.push([h.half[0] as f32, h.half[1] as f32, h.half[2] as f32, 0.0]);
                out.push(h.rotation.map(|v| v as f32));
            }
            None => out.extend([[0.0; 4]; 3]),
        }
    }
    out
}

/// The frame uniform's `lean_*` vec4s (shaders.rs `tree_lean`): the hinge relative to `eye` and
/// the radius, the tree's up and height, the turn's axis and angle (0: nothing leans).
pub(crate) fn lean_uniforms(lean: Option<crate::chop::TreeLean>, eye: [f64; 3]) -> [[f32; 4]; 3] {
    let Some(l) = lean else {
        return [[0.0; 4]; 3];
    };
    let h: [f32; 3] = std::array::from_fn(|k| (l.hinge[k] - eye[k]) as f32);
    let f = |v: [f64; 3], w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
    [
        [h[0], h[1], h[2], l.radius as f32],
        f(l.up, l.height),
        f(l.axis, l.angle),
    ]
}

/// The frame uniform's `water` vec4 (shaders.rs `Frame`): x [`waterline_state`] (0: the eye
/// neither under a fluid's drawn surface nor just above it), y its fluid id, z the surface's world
/// y (zeros when there is none); w the water tier's switches (`WaterQuality::bits`).
fn water_uniform(
    eye_fluid: Option<EyeFluid>,
    eye_y: f64,
    face: FaceFrame,
    quality: WaterQuality,
) -> [f32; 4] {
    match eye_fluid {
        Some(e) => [
            waterline_state(e, eye_y, face),
            f32::from(e.fluid),
            e.surface_y as f32,
            quality.bits(),
        ],
        None => [0.0, 0.0, 0.0, quality.bits()],
    }
}
/// Draw uniforms live at this stride (WebGPU's minimum uniform offset alignment).
/// Bytes per draw in the draws storage array (`Draw` in the shaders: six vec4f).
const DRAW_STRIDE: u64 = 96;
const MAX_STAND_INS: usize = 64;
/// Debug tints of LOD levels (setLodLevelColors), sRGB.
const LEVEL_TINTS: [u32; 20] = [
    0xffffff, 0xff6060, 0xffb060, 0xffff60, 0x80ff60, 0x60ffd0, 0x60a0ff, 0x9060ff, 0xff60e0,
    0xff8080, 0xffd080, 0xffff90, 0xa0ff90, 0x90ffe0, 0x90c0ff, 0xb090ff, 0xff90f0, 0xc0c0c0,
    0x808080, 0x404040,
];

/// A player drawn by the renderer as the full body (docs/CHARACTERS.md §9.2): remote players,
/// and the local one when dead. The game animates it (`dwell_characters::animator`); the renderer
/// draws the pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerView {
    /// Feet position.
    pub feet: V3,
    /// The face the player stands on: face B draws it upside down.
    pub face: FaceFrame,
    /// Degrees; 0 = +Z.
    pub yaw: f64,
    /// The look it wears (a variant of the player character's data; `DEFAULT_LOOK` for everyone
    /// until looks are chosen, CHARACTERS.md §9.4).
    pub look: &'static str,
    /// The bones' rotations this frame.
    pub pose: dwell_characters::anim::Pose,
    /// The base role playing (`walk`, `sprint`: telemetry and tests).
    pub role: &'static str,
    /// The swing playing, if any (`break`, `place`).
    pub action: Option<&'static str>,
    pub held: Held,
    /// The flood light it stands in, eased (sky and block level / 15; `BodyDraw::light`).
    pub light: [f32; 2],
}

/// Your own first-person arms (docs/CHARACTERS.md §5), drawn in their own pass; none while dead,
/// zoomed in the spyglass, or hidden in the settings.
pub type ArmsView = characters::ArmsDraw;
pub use characters::Held;

/// The wind to draw this frame (docs/MOTION_EFFECTS.md): none when `intensity` is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindView {
    /// 0–1.
    pub intensity: f64,
    /// The flight layer, 0–1.
    pub flight: f64,
    /// Unit world direction of travel.
    pub direction: V3,
    /// Seconds of animation.
    pub time: f64,
}

/// A debug line segment, sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: V3,
    pub to: V3,
    pub color: u32,
}

/// A box of cells outlined over everything (the region tools' selection and paste ghost, §6.5):
/// its min corner and size in metres, and an sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionBox {
    pub min: V3,
    pub size: V3,
    pub color: u32,
}

/// An ancestor section drawn clipped to a box (world metres) where the traversal has nothing ready.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandIn {
    pub id: i64,
    pub lo: V3,
    pub hi: V3,
    /// Its share of the pixels while a swap cross-fades it (dwell-lod fade.rs).
    pub fade: Fade,
}

/// A mesh in the arena's pages (arena.rs): its vertices with their attributes interleaved (one
/// format per `Kind`) and its indices, drawn from `first_index` with `base_vertex`.
struct GpuMesh {
    region: Region,
    base_vertex: i32,
    first_index: u32,
    /// Index ranges: [0] the surface; for LOD sections, [1 + face] each side's skirt.
    parts: Vec<std::ops::Range<u32>>,
    bytes: u64,
    arena: ArenaRef,
}

/// Bytes per vertex of each `Kind`'s interleaved format (the pipelines' vertex layouts), in the
/// enum's order: `Kind as usize` indexes it.
const STRIDES: [u64; 6] = [
    // Terrain: position, normal (snorm8x4), colour, uv, tile (unorm16x4), light and flood
    // (unorm8x4), crack (unorm8x4): 52 bytes (`packed_lit`, WORK_QUEUE item 32: 84 before; the
    // tile in 16 bits since the 60 fps pass, 2026-11-15: 60 before).
    4 * (3 + 1 + 3 + 2 + 2 + 1 + 1),
    4 * (3 + 3 + 3),             // Flat: position, normal, colour
    4 * (3 + 3 + 3 + 1),         // Line: position, colour, the other end, side (a quad corner)
    4 * (3 + 3),                 // Ghost: position, colour (triangles)
    4 * (3 + 3 + 3 + 1 + 2 + 1), // Fluid: position, normal, colour, fluid id, flood, rise
    // Cutout: position, normal (snorm8x4), colour (unorm8x4 over a scale, `scaled_rgb`), uv
    // (float16x2), tile (unorm16x4), plant (sway, wind speed, fade; a leaf card's packed normal in
    // its y, so full floats), and light, flood and bare (unorm8x4): 52 bytes (`packed_lit`,
    // WORK_QUEUE item 32: the forest edge's near pass is its leaves' vertices; 92 bytes before, 64
    // before the 60 fps pass, 2026-11-15).
    4 * (3 + 1 + 1 + 1 + 2 + 4 + 1),
];

pub(crate) fn floats(v: &[f32]) -> &[u8] {
    bytemuck_cast(v)
}
fn u32s(v: &[u32]) -> &[u8] {
    bytemuck_cast(v)
}
/// Plain-old-data as bytes (f32 and u32 slices only; `unsafe` is forbidden, so this copies through
/// a safe path when the platform's byte order is the GPU's, little-endian everywhere we run).
fn bytemuck_cast<T: Copy + ToLeBytes>(v: &[T]) -> &[u8] {
    T::as_bytes(v)
}
trait ToLeBytes: Sized {
    fn as_bytes(v: &[Self]) -> &[u8];
}
impl ToLeBytes for f32 {
    fn as_bytes(v: &[Self]) -> &[u8] {
        bytemuck::cast_slice(v)
    }
}
impl ToLeBytes for u32 {
    fn as_bytes(v: &[Self]) -> &[u8] {
        bytemuck::cast_slice(v)
    }
}

/// Index ranges with the empty ones dropped and touching ones joined: a section's surface and the
/// skirts drawn with it are consecutive in its index buffer, so most draw as one call.
fn merge_ranges(ranges: Vec<std::ops::Range<u32>>) -> Vec<std::ops::Range<u32>> {
    let mut out: Vec<std::ops::Range<u32>> = Vec::with_capacity(ranges.len());
    for r in ranges.into_iter().filter(|r| !r.is_empty()) {
        match out.last_mut() {
            Some(last) if last.end == r.start => last.end = r.end,
            _ => out.push(r),
        }
    }
    out
}

/// Streams of `n` floats per vertex, interleaved vertex by vertex (in the pipelines' attribute
/// order, `vertex_layout`).
///
/// One stream at a time into its column of the vertex (BUGS.md #72: vertex by vertex, a small
/// copy per stream, it was 411 ms of the main thread in an 11 s flight on the phone page).
fn interleave(streams: &[(&[f32], usize)]) -> Vec<f32> {
    let count = streams.first().map_or(0, |(s, n)| s.len() / n);
    let stride: usize = streams.iter().map(|(_, n)| n).sum();
    let mut out = vec![0.0; count * stride];
    if stride == 0 {
        return out;
    }
    let mut offset = 0;
    for &(s, n) in streams {
        for (dst, src) in out
            .chunks_exact_mut(stride)
            .zip(s[..count * n].chunks_exact(n))
        {
            dst[offset..offset + n].copy_from_slice(src);
        }
        offset += n;
    }
    out
}

/// A terrain or cutout mesh's interleaved vertices (`STRIDES`, the pipelines' layouts): position,
/// normal, colour, uv, tile, (the cutout's plant and bare,) light and flood light.
fn textured_vertices(m: &MeshArrays, kind: Kind) -> Vec<f32> {
    // A mesh without baked light (an older mesher's, a hand-made one) is lit as open.
    let count = m.positions.len() / 3;
    let light: std::borrow::Cow<'_, [f32]> = if m.light.len() == count {
        std::borrow::Cow::Borrowed(&m.light)
    } else {
        std::borrow::Cow::Owned(vec![1.0; count])
    };
    let flood: std::borrow::Cow<'_, [f32]> = if m.flood.len() == 2 * count {
        std::borrow::Cow::Borrowed(&m.flood)
    } else {
        std::borrow::Cow::Owned([1.0, 0.0].repeat(count))
    };
    let (normals, lit) = packed_lit(m, &light, &flood, kind == Kind::Cutout);
    // The cutout's colour as four bytes (`scaled_rgb`); the terrain's stays three floats (its lava
    // faces code a stop in it, `terrain_fs`).
    let colors: Vec<f32>;
    let (colors, per) = if kind == Kind::Cutout {
        colors = (0..count)
            .map(|k| {
                let c = m.colors.get(3 * k..3 * k + 3).unwrap_or(&[1.0, 1.0, 1.0]);
                scaled_rgb([c[0], c[1], c[2]])
            })
            .collect();
        (&colors[..], 1)
    } else {
        (&m.colors[..], 3)
    };
    // The tile rectangle in 16 bits a value (unorm16x4: an atlas offset and size within 0..1).
    let tiles: Vec<f32> = m
        .tiles
        .chunks_exact(4)
        .flat_map(|t| [unorm16x2(t[0], t[1]), unorm16x2(t[2], t[3])])
        .collect();
    // The cutout's uv as halves (float16x2): a plant's or a leaf's few blocks of it.
    let uvs: Vec<f32>;
    let mut streams: Vec<(&[f32], usize)> = vec![(&m.positions, 3), (&normals, 1), (colors, per)];
    if kind == Kind::Cutout {
        uvs = m.uvs.chunks_exact(2).map(|u| f16x2(u[0], u[1])).collect();
        streams.push((&uvs, 1));
        streams.push((&tiles, 2));
        streams.push((&m.plants, 4));
    } else {
        streams.push((&m.uvs, 2));
        streams.push((&tiles, 2));
    }
    streams.push((&lit, 1));
    // The terrain's crack overlay (docs/BLOCK_DAMAGE.md §6.3): four unorm bytes a vertex in one
    // float's slot, its bits copied as they are (0: no crack, a chunk without cracks has none).
    let cracks: Vec<f32>;
    if kind == Kind::Terrain {
        // A stream shorter than the vertices (none, or a mesher's appended vertices past it)
        // keeps what it has and is 0 past it, so one short layer never hides every crack.
        cracks = (0..count)
            .map(|k| f32::from_bits(m.cracks.get(k).copied().unwrap_or(0)))
            .collect();
        streams.push((&cracks, 1));
    }
    interleave(&streams)
}

/// A unit vector as four snorm bytes (x, y, z, 0) in one float's slot, its bits as they are (the
/// cutout pipeline reads it as snorm8x4); a zero vector stays zero.
fn snorm8x3(n: [f32; 3]) -> f32 {
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let k = if len > 1e-12 { 1.0 / len } else { 0.0 };
    let b = |c: f32| u32::from((((c * k).clamp(-1.0, 1.0) * 127.0).round() as i8) as u8);
    f32::from_bits(b(n[0]) | b(n[1]) << 8 | b(n[2]) << 16)
}

/// Two 0–1 values as unorm16s in one float's slot, its bits as they are (two of them a vertex
/// the pipeline reads as unorm16x4).
fn unorm16x2(a: f32, b: f32) -> f32 {
    let q = |c: f32| u32::from((c.clamp(0.0, 1.0) * 65535.0).round() as u16);
    f32::from_bits(q(a) | q(b) << 16)
}

/// An f32 as IEEE half bits (round to nearest; past the half's range, its largest; tiny values
/// flushed to zero).
fn f16_bits(v: f32) -> u32 {
    let b = v.to_bits();
    let sign = (b >> 16) & 0x8000;
    let x = v.abs();
    if x.is_nan() {
        return sign | 0x7e00;
    }
    if x < 6.103_515_6e-5 {
        // Under the half's least normal: its subnormals (steps of 2^-24) or zero.
        return sign | (x * 16_777_216.0).round() as u32;
    }
    if x >= 65504.0 {
        return sign | 0x7bff;
    }
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let mant = b & 0x7f_ffff;
    // Round the 23-bit mantissa to 10 (ties away), carrying into the exponent.
    let r = ((e as u32) << 10) + ((mant + 0x1000) >> 13);
    sign | r.min(0x7bff)
}

/// Two f32s as halves in one float's slot (the pipeline reads it as float16x2).
fn f16x2(a: f32, b: f32) -> f32 {
    f32::from_bits(f16_bits(a) | f16_bits(b) << 16)
}

/// Four 0–1 values as unorm bytes in one float's slot (the pipeline reads it as unorm8x4).
fn unorm8x4(v: [f32; 4]) -> f32 {
    let b = |c: f32| u32::from((c.clamp(0.0, 1.0) * 255.0).round() as u8);
    f32::from_bits(b(v[0]) | b(v[1]) << 8 | b(v[2]) << 16 | b(v[3]) << 24)
}

/// The most a cutout's colour channel holds (`scaled_rgb`): a tint over 1 brightens a texel.
const SCALED_RGB_MAX: f32 = 4.0;

/// A colour whose channels may pass 1 (tints) as unorm8x4 in one float's slot (WORK_QUEUE item 32):
/// rgb over a scale `1 + 3a`, `a` the fourth byte, the smallest step at or over the brightest
/// channel (1 for any colour within 0–1, so those keep the plain 8-bit rounding), channels capped
/// at [`SCALED_RGB_MAX`]. The cutout shader reads `rgb * (1 + 3a)`.
fn scaled_rgb(c: [f32; 3]) -> f32 {
    let top = c.iter().fold(0.0f32, |m, v| m.max(*v)).min(SCALED_RGB_MAX);
    let a = (((top - 1.0) / 3.0).max(0.0) * 255.0).ceil().min(255.0);
    let scale = 1.0 + 3.0 * a / 255.0;
    unorm8x4([c[0] / scale, c[1] / scale, c[2] / scale, a / 255.0])
}

/// A terrain or cutout mesh's packed streams (WORK_QUEUE item 32): each vertex's normal as
/// snorm8x4 and its light, flood light (sky, block) and (`bare`: a cutout's) bare flag as
/// unorm8x4. The shaders take light clamped to 0–1 and bare as below or over ½, so only the 8-bit
/// rounding changes (under 1/255).
fn packed_lit(m: &MeshArrays, light: &[f32], flood: &[f32], bare: bool) -> (Vec<f32>, Vec<f32>) {
    let count = m.positions.len() / 3;
    let normals = (0..count)
        .map(|k| {
            let n = m.normals.get(3 * k..3 * k + 3).unwrap_or(&[0.0, 1.0, 0.0]);
            snorm8x3([n[0], n[1], n[2]])
        })
        .collect();
    let lit = (0..count)
        .map(|k| {
            // w: a cutout's bare flag, or an opaque face's wet ground (`MeshArrays::wet`,
            // GROUND_WATER.md §4; `terrain_fs`).
            let bare = if bare {
                m.bare.get(k).copied().unwrap_or(0.0)
            } else {
                m.wet.get(k).copied().unwrap_or(0.0)
            };
            unorm8x4([light[k], flood[2 * k], flood[2 * k + 1], bare])
        })
        .collect();
    (normals, lit)
}

/// A fluid mesh's interleaved vertices (`STRIDES`' Fluid): position, normal, colour, fluid id,
/// flood light (sky, block as shares of 15) and rise (`water_glide.rs`: how far above it the
/// vertex starts its glide, m; none without the stream). A mesh without the flood stream (an LOD
/// section's water, which is open sea) is lit as open sky.
fn fluid_vertices(
    positions: &[f32],
    normals: &[f32],
    colors: &[f32],
    fluids: &[f32],
    flood: &[f32],
    rise: &[f32],
) -> Vec<f32> {
    let count = positions.len() / 3;
    let mut rise = rise.to_vec();
    rise.resize(count, 0.0);
    let mut ids = fluids.to_vec();
    ids.resize(count, dwell_mesh::NO_FLUID);
    let flood: std::borrow::Cow<'_, [f32]> = if flood.len() == 2 * count {
        std::borrow::Cow::Borrowed(flood)
    } else {
        std::borrow::Cow::Owned([1.0, 0.0].repeat(count))
    };
    interleave(&[
        (positions, 3),
        (normals, 3),
        (colors, 3),
        (&ids, 1),
        (&flood, 2),
        (&rise, 1),
    ])
}

impl GpuMesh {
    fn upload(
        arena: &ArenaRef,
        kind: Kind,
        vertices: &[f32],
        indices: &[u32],
        parts: Vec<std::ops::Range<u32>>,
        bytes: u64,
    ) -> Self {
        Self::upload_to(arena, kind, vertices, indices, parts, bytes, None)
    }

    /// [`Self::upload`], or with `staged` its room reserved and its bytes handed over to be
    /// written later (`staged.rs`): not to be drawn until they are.
    fn upload_to(
        arena: &ArenaRef,
        kind: Kind,
        vertices: &[f32],
        indices: &[u32],
        parts: Vec<std::ops::Range<u32>>,
        bytes: u64,
        staged: Option<&mut Vec<staged::Write>>,
    ) -> Self {
        let mut a = arena.borrow_mut();
        let region = match staged {
            None => a.upload(kind as usize, floats(vertices), u32s(indices)),
            Some(out) => {
                let (v, i) = (floats(vertices), u32s(indices));
                let r = a.reserve(kind as usize, v.len() as u64, i.len() as u64);
                out.push(staged::Write {
                    format: r.format,
                    page: r.page,
                    offset: r.vertex_offset,
                    data: v.to_vec(),
                });
                out.push(staged::Write {
                    format: r.format,
                    page: r.page,
                    offset: r.index_offset,
                    data: i.to_vec(),
                });
                r
            }
        };
        Self {
            base_vertex: a.base_vertex(&region),
            first_index: (region.index_offset / 4) as u32,
            region,
            parts,
            bytes,
            arena: arena.clone(),
        }
    }

    fn textured(arena: &ArenaRef, m: &MeshArrays) -> Option<Self> {
        Self::textured_as(arena, m, Kind::Terrain)
    }

    /// The index range a chunk's `part` draws: a cutout's plants alone its second range (all of
    /// it when it has none), else the whole mesh.
    fn part(&self, part: Part) -> std::ops::Range<u32> {
        match part {
            Part::Plants => self.parts.get(1).unwrap_or(&self.parts[0]).clone(),
            // After the plants: none when the mesh has no split (all of it counts as plants).
            Part::Leaves => {
                let all = &self.parts[0];
                self.parts
                    .get(1)
                    .map_or(all.end..all.end, |p| p.end..all.end)
            }
            _ => self.parts[0].clone(),
        }
    }

    /// The indices `part` draws.
    fn drawn(&self, part: Part) -> u32 {
        self.part(part).len() as u32
    }

    /// A chunk's cutout mesh: the terrain format and its `plants` stream.
    fn cutout(arena: &ArenaRef, m: &MeshArrays) -> Option<Self> {
        Self::textured_as(arena, m, Kind::Cutout)
    }

    fn textured_as(arena: &ArenaRef, m: &MeshArrays, kind: Kind) -> Option<Self> {
        Self::textured_staged(arena, m, kind, None)
    }

    fn textured_staged(
        arena: &ArenaRef,
        m: &MeshArrays,
        kind: Kind,
        staged: Option<&mut Vec<staged::Write>>,
    ) -> Option<Self> {
        if m.indices.is_empty() {
            return None;
        }
        let vertices = textured_vertices(m, kind);
        Some(Self::upload_to(
            arena,
            kind,
            &vertices,
            &m.indices,
            std::iter::once(0..m.indices.len() as u32).collect(),
            m.byte_len() as u64,
            staged,
        ))
    }

    /// A fluid mesh (a chunk's transparent mesh, a section's water): position, normal, colour,
    /// fluid id (`dwell_mesh::NO_FLUID` where the stream is short) and flood light per vertex
    /// (`fluid_vertices`). The water shader draws its ripples procedurally, so the chunks' uvs and
    /// tiles are left behind. With `staged`, its bytes are handed over to be written later.
    #[allow(clippy::too_many_arguments)]
    fn fluid(
        arena: &ArenaRef,
        positions: &[f32],
        normals: &[f32],
        colors: &[f32],
        fluids: &[f32],
        flood: &[f32],
        rise: &[f32],
        indices: &[u32],
        staged: Option<&mut Vec<staged::Write>>,
    ) -> Option<Self> {
        if indices.is_empty() {
            return None;
        }
        let vertices = fluid_vertices(positions, normals, colors, fluids, flood, rise);
        let bytes = 4 * (vertices.len() + indices.len()) as u64;
        Some(Self::upload_to(
            arena,
            Kind::Fluid,
            &vertices,
            indices,
            std::iter::once(0..indices.len() as u32).collect(),
            bytes,
            staged,
        ))
    }

    /// Flat meshes concatenated into one (an LOD section's surface and its six skirts).
    fn flat(arena: &ArenaRef, meshes: &[&FlatMesh]) -> Option<Self> {
        if meshes.iter().all(|m| m.indices.is_empty()) {
            return None;
        }
        let (mut p, mut n, mut c, mut idx, mut parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for m in meshes {
            let base = (p.len() / 3) as u32;
            let start = idx.len() as u32;
            p.extend_from_slice(&m.positions);
            n.extend_from_slice(&m.normals);
            c.extend_from_slice(&m.colors);
            idx.extend(m.indices.iter().map(|i| i + base));
            parts.push(start..idx.len() as u32);
        }
        let bytes = 4 * (p.len() + n.len() + c.len() + idx.len()) as u64;
        let vertices = interleave(&[(&p, 3), (&n, 3), (&c, 3)]);
        Some(Self::upload(
            arena,
            Kind::Flat,
            &vertices,
            &idx,
            parts,
            bytes,
        ))
    }

    /// Line segments (`points` in pairs: each end and its colour) as quads `line_vs` widens to a
    /// constant width on screen: four corners a segment, each with its other end and its side.
    fn lines(arena: &ArenaRef, points: &[([f32; 3], [f32; 3])]) -> Self {
        let (vertices, idx) = line_quads(points);
        let bytes = 4 * (vertices.len() + idx.len()) as u64;
        Self::upload(
            arena,
            Kind::Line,
            &vertices,
            &idx,
            std::iter::once(0..idx.len() as u32).collect(),
            bytes,
        )
    }

    /// See-through triangles for the ghost pipeline (position and colour per vertex, three
    /// floats each): debug water's mesh (docs/WATER_DEBUG.md).
    fn tris(arena: &ArenaRef, positions: &[f32], colours: &[f32], idx: &[u32]) -> Self {
        let bytes = 4 * (positions.len() + colours.len() + idx.len()) as u64;
        let vertices = interleave(&[(positions, 3), (colours, 3)]);
        Self::upload(
            arena,
            Kind::Ghost,
            &vertices,
            idx,
            std::iter::once(0..idx.len() as u32).collect(),
            bytes,
        )
    }

    /// A brush preview's ghost (BRUSHES.md §3): two triangles per face (position, colour), drawn
    /// by the ghost pipeline.
    fn ghost(arena: &ArenaRef, faces: &[GhostFace]) -> Self {
        let mut p: Vec<f32> = Vec::with_capacity(faces.len() * 12);
        let mut c: Vec<f32> = Vec::with_capacity(faces.len() * 12);
        let mut idx: Vec<u32> = Vec::with_capacity(faces.len() * 6);
        for (k, (quad, kind)) in faces.iter().enumerate() {
            let colour = hex(ghost_color(*kind)).map(|v| v as f32);
            for v in quad {
                p.extend_from_slice(v);
                c.extend_from_slice(&colour);
            }
            let b = 4 * k as u32;
            idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        let bytes = 4 * (p.len() + c.len() + idx.len()) as u64;
        let vertices = interleave(&[(&p, 3), (&c, 3)]);
        Self::upload(
            arena,
            Kind::Ghost,
            &vertices,
            &idx,
            std::iter::once(0..idx.len() as u32).collect(),
            bytes,
        )
    }
}

/// A ghost cell's colour by what it becomes: blocks put down in the brush's orange, removals red,
/// repaints a pale yellow.
fn ghost_color(kind: GhostKind) -> u32 {
    match kind {
        GhostKind::Put => BRUSH_COLOR,
        GhostKind::Remove => 0xff5040,
        GhostKind::Paint => 0xfff0a0,
    }
}

/// A mesh's regions go back to its page when it goes (the pages themselves are destroyed with the
/// arena: wgpu's WebGPU backend frees nothing on drop).
impl Drop for GpuMesh {
    fn drop(&mut self) {
        self.arena.borrow_mut().free(&self.region);
    }
}

struct Chunk {
    origin: V3,
    opaque: Option<GpuMesh>,
    water: Option<GpuMesh>,
    cutout: Option<GpuMesh>,
    /// Its opaque mesh's listed trees' logs set by set of the trees that grew them (anchors,
    /// face-local) with their index ranges (`dwell_mesh::tree_log_ranges`), drawn while those trees
    /// are their real selves (BUGS.md #197).
    tree_logs: Vec<(Vec<[i32; 3]>, std::ops::Range<u32>)>,
    /// Its cutout mesh's tree leaves the same way (`dwell_mesh::tree_leaf_ranges`; empty when
    /// meshed without claims: then its leaves draw whole and fade by the map alone).
    tree_leaves: Vec<(Vec<[i32; 3]>, std::ops::Range<u32>)>,
}

/// `Part::Facing`'s bit for the listed trees' logs (`MeshArrays::tree_logs`): left out past the
/// far trees' hand-over, where their impostors draw the trunks (owner, 2026-11-15: "fold trunks
/// into billboards").
const TREE_LOGS_BIT: u8 = 1 << dwell_mesh::FACING_GROUPS;

/// How far outside its chunk's box an opaque vertex may lie (m) for the facing test
/// (`dwell_mesh::facing_mask`): ground items and damaged faces stand a little proud of it.
const FACING_MARGIN_M: f64 = 1.0;

/// The index ranges drawing the facing groups in `mask` of a chunk's opaque mesh (its `parts`:
/// [0] all, [1 + g] group g, [8] the listed trees' logs, `TREE_LOGS_BIT`), neighbours merged into
/// one draw; the whole mesh when everything is in, or when the mesh has no groups.
fn facing_draws(parts: &[std::ops::Range<u32>], mask: u8) -> Vec<std::ops::Range<u32>> {
    let groups = parts.get(1..);
    if mask == u8::MAX {
        return vec![parts[0].clone()];
    }
    let Some(groups) = groups.filter(|g| g.len() >= dwell_mesh::FACING_GROUPS) else {
        return vec![parts[0].clone()];
    };
    // The groups, then the trees' logs where the mesh has them.
    let n = groups.len().min(dwell_mesh::FACING_GROUPS + 1);
    let mut out: Vec<std::ops::Range<u32>> = Vec::new();
    for (g, r) in groups[..n].iter().enumerate() {
        if mask & (1 << g) == 0 || r.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.end == r.start => last.end = r.end,
            _ => out.push(r.clone()),
        }
    }
    out
}

/// Which of a chunk's meshes a draw is (one per render mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Opaque,
    Water,
    Cutout,
    /// The cutout mesh's plants alone, not its trees' leaves (`impostors::CutoutDraw::Plants`).
    Plants,
    /// The cutout mesh's trees' leaves alone (the shadow casters past `plantCascades`, which
    /// plants don't cast into and leaves do: BUGS.md #156).
    Leaves,
    /// The opaque mesh's facing groups in the mask (`dwell_mesh::facing_mask`): the ones that can
    /// face the camera; the rest would be culled after their vertices were shaded.
    Facing(u8),
    /// [`Part::Facing`] with the listed trees' logs of the trees drawn as themselves, not as
    /// their impostors (`impostors::tree_logs_drawn`, BUGS.md #197), in place of all of them.
    FacingTrees(u8),
    /// [`Part::Cutout`] with the tree leaves whose trees are drawn as themselves (BUGS.md #197,
    /// the chunk's `tree_leaves` runs) in place of all of them: the main passes', with impostors.
    CutoutTrees,
    /// [`Part::CutoutCards`] the same way.
    CutoutCardsTrees,
    /// The cutout mesh past `blades::BILLBOARD_M`: its plants' first quads (each a card turned to
    /// the eye there) and its trees' leaves, without the plants' other quads.
    CutoutCards,
    /// [`Part::Plants`] past `blades::BILLBOARD_M`: the plants' first quads alone.
    PlantCards,
}

/// A falling piece's meshes (docs/FELLING.md §3): blocks of its cells, opaque and cutout, their
/// positions relative to its reference cell's centre, and how far they reach from it (m).
struct PieceMeshes {
    parts: Vec<(Option<GpuMesh>, Option<GpuMesh>)>,
    radius: f64,
}

struct Section {
    origin: V3,
    cell: f64,
    level: usize,
    opaque: Option<GpuMesh>,
    water: Option<GpuMesh>,
}

/// The mesher's terrain renderer behind the seam (`seam.rs`): chunk and section meshes in the
/// arena's pages, drawn by `Renderer::render`'s raster passes (with the players and water).
pub struct RasterTerrain {
    arena: ArenaRef,
    chunks: HashMap<ChunkCoord, Chunk>,
    sections: HashMap<i64, Section>,
    pieces: HashMap<u32, PieceMeshes>,
    shown: Vec<(i64, u8, Fade)>,
    stand_ins: Vec<StandIn>,
    /// Chunks whose meshes are being written a slice a frame (`staged.rs`; BUGS.md #72), drawn
    /// once whole, their old meshes until then, and the writes waiting.
    pending: HashMap<ChunkCoord, Chunk>,
    writes: staged::WriteQueue<ChunkCoord>,
    /// The chunks' water glides between its steps (`water_glide.rs`).
    glides: water_glide::Glides,
    /// A frame's upload budget in bytes (`shared/render/streaming.json`; unlimited: written at
    /// once).
    stage_budget: u64,
}

impl RasterTerrain {
    fn new(arena: ArenaRef) -> Self {
        Self {
            arena,
            chunks: HashMap::default(),
            sections: HashMap::default(),
            pieces: HashMap::default(),
            shown: Vec::new(),
            stand_ins: Vec::new(),
            pending: HashMap::default(),
            writes: staged::WriteQueue::default(),
            glides: water_glide::Glides::default(),
            stage_budget: u64::MAX,
        }
    }

    /// Writes this frame's share of the staged chunk meshes; the chunks now whole replace their
    /// old meshes.
    fn pump_staged(&mut self) {
        if self.writes.is_empty() {
            return;
        }
        let t0 = crate::telemetry::now_ms();
        let mut bytes = 0usize;
        let arena = self.arena.clone();
        let a = arena.borrow();
        let done = self
            .writes
            .pump(self.stage_budget, |format, page, offset, data| {
                bytes += data.len();
                a.write_at(format, page, offset, data);
            });
        drop(a);
        for c in done {
            if let Some(chunk) = self.pending.remove(&c) {
                self.chunks.insert(c, chunk);
            }
        }
        crate::telemetry::add("upload.staged", crate::telemetry::now_ms() - t0);
        crate::telemetry::add("upload.staged_bytes", bytes as f64);
    }
}

impl TerrainRenderer for RasterTerrain {
    /// Replaces (or, with `None`, removes) a terrain chunk; meshes are chunk-local.
    fn set_chunk(&mut self, coord: ChunkCoord, meshes: Option<&ChunkMeshes>) {
        // A mesh still being written is superseded either way.
        if self.pending.remove(&coord).is_some() {
            self.writes.cancel(coord);
        }
        let Some(m) = meshes else {
            self.chunks.remove(&coord);
            self.glides.remove(coord);
            return;
        };
        let t0 = crate::telemetry::now_ms();
        let t = &m.transparent;
        // where its water was drawn: the new mesh glides from there over a water step
        let rise = if t.indices.is_empty() {
            self.glides.remove(coord);
            Vec::new()
        } else {
            self.glides
                .arrive(coord, &t.positions, &t.normals, &t.indices, t0)
        };
        // Over the frame's budget, its bytes are written a slice a frame and the old mesh drawn
        // until they are all there; else at once, as before.
        let mut writes = Vec::new();
        let stage = (m.opaque.byte_len() + m.transparent.byte_len() + m.cutout.byte_len()) as u64
            > self.stage_budget;
        // Its parts: [0] all, [1] the plants before the trees' leaves (`Part::Plants`).
        let cutout = GpuMesh::textured_staged(
            &self.arena,
            &m.cutout,
            Kind::Cutout,
            stage.then_some(&mut writes),
        )
        .map(|mut g| {
            g.parts
                .push(0..dwell_mesh::tree_leaves_from(&m.cutout) as u32);
            // [2] before the plants' quads past their first (`Part::PlantCards`).
            g.parts
                .push(0..dwell_mesh::second_quads_from(&m.cutout) as u32);
            g
        });
        // Its parts: [0] all, [1 + g] facing group g (`Part::Facing`).
        let opaque = GpuMesh::textured_staged(
            &self.arena,
            &m.opaque,
            Kind::Terrain,
            stage.then_some(&mut writes),
        )
        .map(|mut g| {
            g.parts.extend(dwell_mesh::facing_ranges(&m.opaque));
            // [8] the listed trees' logs (`Part::Facing`'s bit 7).
            g.parts.push(dwell_mesh::tree_logs_range(&m.opaque));
            g
        });
        let water = GpuMesh::fluid(
            &self.arena,
            &t.positions,
            &t.normals,
            &t.colors,
            &t.fluids,
            &t.flood,
            &rise,
            &t.indices,
            stage.then_some(&mut writes),
        );
        crate::telemetry::add("upload.chunk", crate::telemetry::now_ms() - t0);
        crate::telemetry::add("upload.chunks", 1.0);
        crate::telemetry::add(
            "upload.bytes",
            [&opaque, &water, &cutout]
                .iter()
                .map(|m| m.as_ref().map_or(0, |m| m.bytes))
                .sum::<u64>() as f64,
        );
        if opaque.is_none() && water.is_none() && cutout.is_none() {
            self.chunks.remove(&coord);
            return;
        }
        let chunk = Chunk {
            origin: chunk_origin_m(coord),
            tree_logs: if opaque.is_some() {
                dwell_mesh::tree_log_ranges(&m.opaque)
            } else {
                Vec::new()
            },
            tree_leaves: if cutout.is_some() {
                dwell_mesh::tree_leaf_ranges(&m.cutout)
            } else {
                Vec::new()
            },
            opaque,
            water,
            cutout,
        };
        if stage {
            self.pending.insert(coord, chunk);
            self.writes.push(coord, writes);
        } else {
            self.chunks.insert(coord, chunk);
        }
    }

    /// LOD sections (§6.6): adds, replaces or removes a section's meshes (in cells from `origin`,
    /// scaled by `cell_size`). Nothing shows until `show_lod_sections` lists it.
    fn set_section(&mut self, id: i64, origin: V3, cell_size: f64, meshes: Option<&SectionMeshes>) {
        self.sections.remove(&id);
        let Some(m) = meshes else { return };
        let mut parts: Vec<&FlatMesh> = vec![&m.opaque];
        parts.extend(m.skirts.iter());
        let t0 = crate::telemetry::now_ms();
        let opaque = GpuMesh::flat(&self.arena, &parts);
        let w = &m.water;
        let water = GpuMesh::fluid(
            &self.arena,
            &w.positions,
            &w.normals,
            &w.colors,
            &w.fluids,
            &[],
            &[],
            &w.indices,
            None,
        );
        crate::telemetry::add("upload.section", crate::telemetry::now_ms() - t0);
        crate::telemetry::add("upload.sections", 1.0);
        crate::telemetry::add(
            "upload.bytes",
            (opaque.as_ref().map_or(0, |m| m.bytes) + water.as_ref().map_or(0, |m| m.bytes)) as f64,
        );
        let level = cell_size.log2().round().max(0.0) as usize;
        self.sections.insert(
            id,
            Section {
                origin,
                cell: cell_size,
                level,
                opaque,
                water,
            },
        );
    }
    fn show_sections(&mut self, visible: &[(i64, u8, Fade)]) {
        self.shown = visible.to_vec();
    }
    fn show_stand_ins(&mut self, stand_ins: &[StandIn]) {
        self.stand_ins = stand_ins.to_vec();
    }
    fn clear(&mut self) {
        self.chunks.clear();
        self.pending.clear();
        self.writes.clear();
        self.sections.clear();
        self.shown.clear();
        self.stand_ins.clear();
    }
    fn gpu_bytes(&self) -> u64 {
        self.chunks
            .values()
            .flat_map(|c| [&c.opaque, &c.water, &c.cutout])
            .chain(self.sections.values().flat_map(|s| [&s.opaque, &s.water]))
            .flatten()
            .map(|m| m.bytes)
            .sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind {
    Terrain,
    Flat,
    Line,
    /// A brush preview's see-through faces: triangles in the lines' format, drawn with them over
    /// the composite, fainter where the scene hides them.
    Ghost,
    /// Fluids (chunk and LOD water): the water shader.
    Fluid,
    /// Cutout terrain (ladders, plants): alpha-tested, depth-writing, both sides, wind sway.
    Cutout,
}

impl Kind {
    /// Drawn over the composite, into the canvas (lines and the brush's ghost).
    fn overlay(self) -> bool {
        matches!(self, Self::Line | Self::Ghost)
    }
}

/// One draw, collected before the passes record.
#[derive(Clone)]
struct DrawItem {
    kind: Kind,
    water: bool,
    no_depth: bool,
    offset: [f32; 4],
    clip: Option<([f32; 3], [f32; 3])>,
    /// The LOD cross-fade (dwell-lod `Fade::shader_value`: 0 full, 1 + t in, −(1 + t) out).
    fade: f32,
    tint: [f32; 4],
    /// Turn about +y (cos, sin of the yaw): players face their heading; fluids carry their origin's
    /// x and z wrapped for the normal detail in zw (`water::wrapped_origin`).
    rotation: [f32; 4],
    /// The draw's own rotation, a unit quaternion (x, y, z, w) about its offset: a falling piece's
    /// (docs/FELLING.md); [`IDENTITY_QUAT`] for the rest.
    quat: [f32; 4],
    mesh: DrawMesh,
    /// The arena page the mesh is in (filled in by `collect`): draws from a page bind it once.
    page: usize,
    /// The depth passes it is drawn in (bit per pass).
    passes: u8,
    /// Its place in the draw order (`draw_order`, filled in by `collect`).
    key: u128,
}

/// The draw order as one integer. Opaque first, then the see-through, then lines; the see-through
/// far to near; the opaque by pipeline and page (each bound once, `render`), then near to far, so
/// the GPU's depth test rejects what nearer meshes hide before shading it (their order does not
/// change the picture: depth decides). Distances compare by their f32 bits (non-negative floats
/// order as their bits do).
fn draw_order(d: &DrawItem) -> u128 {
    let rank = u128::from(u8::from(d.water) + 2 * u8::from(d.kind.overlay()));
    let dist = (d.offset[0] * d.offset[0] + d.offset[1] * d.offset[1] + d.offset[2] * d.offset[2])
        .to_bits();
    let rest: u128 = if d.kind.overlay() {
        // The ghost before the lines over it.
        u128::from(d.kind == Kind::Line)
    } else if d.water {
        u128::from(u32::MAX - dist)
    } else {
        (u128::from(d.kind as u8) << 72)
            | (u128::from(u8::from(d.no_depth)) << 64)
            | ((d.page as u128 & 0xffff_ffff) << 32)
            | u128::from(dist)
    };
    rank << 96 | rest
}

/// No turn.
const NO_ROTATION: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
/// No rotation as a quaternion (a draw's `quat`).
const IDENTITY_QUAT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// An LOD section's (or stand-in's) `rotation`: no turn, its tops open to the colour map.
const LOD_ROTATION: [f32; 4] = [1.0, 0.0, lod_map::LOD_DRAW, 0.0];

/// Whether a shadow caster needs the shadow pass's fragment stage: plants (their texels' alpha),
/// draws in an LOD swap (its dither) and stand-ins (their clip box); the rest draw depth only.
fn shadow_fs(d: &DrawItem) -> bool {
    d.kind == Kind::Cutout || d.fade != 0.0 || d.clip.is_some()
}

/// A shadow caster this frame (`Renderer::shadow_candidates`): its draw, its box (centre relative
/// to the eye, half-size) and its identity.
struct Candidate {
    draw: DrawItem,
    /// Which cascades it casts into (`shadows::casts`).
    kind: shadows::CasterKind,
    centre: V3,
    half: V3,
    id: u64,
}

/// A falling piece's part's shadow-caster identity (`Renderer::shadow_candidates`): its id and
/// part, not its pose. A moving piece is a moving caster, as other players are: a kept far cascade
/// holding it is drawn again every `refreshFrames` (`shadows::Cache::wants`, `Want::Moving`), not
/// every frame. With its pose in it (until 0.50.15) every flying piece redrew a far cascade every
/// frame (docs/DEV_TOOLS.md "Blasts and floods (M1 Air)"). A piece that comes or goes changes it.
fn piece_shadow_tag(id: u32, part: usize) -> u64 {
    shadows::mix(u64::from(id) ^ 0x9ec3_0000_0000 ^ (part as u64) << 32)
}

/// A body's box as a moving shadow caster (half-size, m, about its feet: up or down, either face).
const BODY_CASTER_HALF: V3 = [1.0, 2.0, 1.0];

/// The shadows' moving casters (`shadows::Cache::wants`'s `moving`), each a box (world centre,
/// half-size): other players' bodies (`players`, their feet), and falling pieces (`radius` of
/// each). Loose items (ADR 0066) are not: they only spin and bob in place, for minutes, too small
/// to show in a far cascade; the nearest, drawn every frame, holds them. Until 0.50.35 any item
/// lying anywhere redrew every far cascade every `refreshFrames`; a far cascade is drawn again
/// for the moving casters touching its box only (WORK_QUEUE item 32).
fn moving_casters(
    players: impl Iterator<Item = V3>,
    poses: &[(u32, V3, [f32; 4])],
    radius: &dyn Fn(u32) -> Option<f64>,
) -> Vec<(V3, V3)> {
    use crate::loose_items::ID_BASE;
    let pieces = poses
        .iter()
        .filter(|&&(id, ..)| id & ID_BASE != ID_BASE)
        .map(|&(id, origin, _)| {
            let r = radius(id).unwrap_or(1.0);
            (origin, [r; 3])
        });
    players
        .map(|feet| (feet, BODY_CASTER_HALF))
        .chain(pieces)
        .collect()
}

/// Whether a candidate casts into cascade `i` at all (`shadows::casts`: plants into the nearest
/// `plantCascades` only, their alpha-tested blades cost the most per texel; a tree's leaves and
/// everything else into every cascade).
fn casts_into(c: &Candidate, _cascade: &shadows::Cascade, i: usize, tier: &ShadowTier) -> bool {
    shadows::casts(c.kind, i, tier)
}

/// This frame's dynamic lights and torch shadows (`Renderer::torch_frame`).
#[derive(Default)]
struct TorchFrame {
    lights: Vec<dwell_look::lights::PointLight>,
    /// Each slot's maps as read this frame (none: holds no map for a light drawn now).
    slots: Vec<Option<point_shadows::SlotMaps>>,
    /// The casters of the maps drawn now, and per drawn slot its range of them.
    casters: Vec<DrawItem>,
    draw: Vec<(usize, std::ops::Range<usize>)>,
}

/// The signature of the casters a cascade's box holds (`shadows::signature`): it changes when one
/// of them comes, goes or changes, and then a kept map is drawn again.
fn caster_signature(
    candidates: &[Candidate],
    cascade: &shadows::Cascade,
    i: usize,
    tier: &ShadowTier,
) -> u64 {
    shadows::signature(
        candidates
            .iter()
            .filter(|c| casts_into(c, cascade, i, tier) && cascade.touches(c.centre, c.half))
            .map(|c| c.id),
    )
}

/// A fluid draw's `rotation`: no turn, and its origin wrapped for the normal detail.
fn fluid_rotation(origin: V3) -> [f32; 4] {
    let [x, z] = water::wrapped_origin(origin);
    [1.0, 0.0, x, z]
}

#[derive(Clone)]
enum DrawMesh {
    Chunk(ChunkCoord, Part),
    /// A falling piece's block `usize`, opaque or cutout.
    Piece(u32, usize, Part),
    Section(i64, bool, u8),
    Outline,
    Debug,
    Region(usize),
    /// The brush preview's ghost (true) or lines.
    Brush(bool),
    /// Debug water's boxes (docs/WATER_DEBUG.md).
    WaterDebug,
    /// A chunk's water surface on the shared grid (`heightfield.rs`; its face in the draw's quat).
    Heightfield,
}

/// A line's width on screen in CSS pixels (the block outline, the region boxes, the brush preview,
/// debug lines; owner, 2026-11-06: constant on screen, not in the world, so far outlines read).
const LINE_WIDTH_CSS_PX: f64 = 2.0;

/// A line's width in the drawing buffer's pixels: [`LINE_WIDTH_CSS_PX`] × the pixel ratio, at
/// least one pixel.
fn line_width_px(pixel_ratio: f64) -> f64 {
    (LINE_WIDTH_CSS_PX * pixel_ratio).max(1.0)
}

/// Line segments as quads (`line_vs`'s format): per segment four corners (position, colour, the
/// other end, side) and two triangles.
fn line_quads(points: &[([f32; 3], [f32; 3])]) -> (Vec<f32>, Vec<u32>) {
    let mut v = Vec::with_capacity(points.len() / 2 * 40);
    let mut idx = Vec::with_capacity(points.len() / 2 * 6);
    for (k, pair) in points.chunks_exact(2).enumerate() {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        // Seen from b the segment runs the other way, so its sides swap: corners 0 and 3 are one
        // side of the segment, 1 and 2 the other.
        for (p, c, o, side) in [
            (a, ca, b, 1.0),
            (a, ca, b, -1.0),
            (b, cb, a, 1.0),
            (b, cb, a, -1.0),
        ] {
            v.extend_from_slice(&p);
            v.extend_from_slice(&c);
            v.extend_from_slice(&o);
            v.push(side);
        }
        let i = 4 * k as u32;
        idx.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    (v, idx)
}

/// A line quad's corner in clip space (`line_vs`, the WGSL it mirrors): the end `a` (clip) of a
/// segment to `b`, moved `side` half a width across the segment on screen and half a width out
/// past its end, for a drawing `size` (px) and a `width` (px).
#[cfg(test)]
fn line_corner(a: [f64; 4], b: [f64; 4], side: f64, size: [f64; 2], width: f64) -> [f64; 4] {
    let pa = [a[0] / a[3] * size[0], a[1] / a[3] * size[1]];
    let pb = [b[0] / b[3] * size[0], b[1] / b[3] * size[1]];
    let mut d = [pb[0] - pa[0], pb[1] - pa[1]];
    let len = d[0].hypot(d[1]);
    d = if len > 1e-6 {
        [d[0] / len, d[1] / len]
    } else {
        [1.0, 0.0]
    };
    let half = 0.5 * width;
    let px = [(-d[1] * side - d[0]) * half, (d[0] * side - d[1]) * half];
    [
        a[0] + px[0] * 2.0 / size[0] * a[3],
        a[1] + px[1] * 2.0 / size[1] * a[3],
        a[2],
        a[3],
    ]
}

/// The brush outline's colour (BRUSHES.md): warm, apart from the region tools' white and blue.
const BRUSH_COLOR: u32 = 0xffb347;
/// How far a brush outline reaches from its centre at most (m): a line's length aside, the
/// largest brush stretched, for the passes it is drawn in.
const MAX_BRUSH_EXTENT: f32 = 80.0;
/// A brush ghost's opacity where nothing hides it (the shader draws hidden parts at a third).
const GHOST_ALPHA: f32 = 0.38;

/// A brush preview as uploaded.
struct BrushDraw {
    version: u64,
    origin: [f64; 3],
    lines: Option<GpuMesh>,
    ghost: Option<GpuMesh>,
}

pub struct Renderer {
    device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    /// The size the frame draws at: the canvas's, or the pixel-art preview's low-res picture.
    size: (u32, u32),
    /// The drawing buffer's pixels per CSS pixel at `size`.
    pixel_ratio: f64,
    /// The canvas's size and pixels per CSS pixel (`resize`).
    canvas: (u32, u32),
    canvas_ratio: f64,
    /// The pixel-art preview (`?pixelart=`; docs/proposals/PIXEL_ART_LOOK.md): the preset asked
    /// for (none by default), its grid on the canvas while it draws, the camera snap's shift this
    /// frame (low-res pixels), its post pass (made on first use) and the atlas filter the frame
    /// groups were made with.
    pixel_art: Option<&'static PixelArtPreset>,
    pixel_grid: Option<dwell_look::pixel_art::Grid>,
    pixel_shift: [f64; 2],
    pixel_pass: Option<pixel_art::PixelPass>,
    /// Render scale's upscale pass (render/upscale.rs): the kind, the scene's size while a pass
    /// upscales it onto the canvas (none at 100 % or with the browser's stretch), RCAS's sharpness
    /// and the passes (made on first use).
    upscaler: upscale::Upscaler,
    upscale_render: Option<(u32, u32)>,
    upscale_sharpness: f32,
    upscale_pass: Option<upscale::UpscalePass>,
    groups_atlas: Option<AtlasFilter>,
    /// The Anisotropic filtering setting (`set_antialias`), and the anisotropy the frame groups'
    /// atlas sampler was made with.
    anisotropy: u16,
    groups_anisotropy: u16,
    /// The Anti-aliasing setting's FXAA post pass (render/fxaa.rs), made on first use.
    fxaa: bool,
    fxaa_pass: Option<fxaa::FxaaPass>,
    /// The ink outline's mode (`?outline=`; docs/ART_DIRECTION.md §7), none by default.
    ink_outline: Option<&'static OutlineMode>,
    /// The spyglass's magnification this frame (1 unzoomed): the outline's fade follows it.
    magnification: f64,
    /// The frame's targets (made when first needed).
    targets: Option<Targets>,
    samples: u32,
    draw_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<(Kind, bool, bool), pipeline::Lazy>,
    /// The scene targets as the composite and lines read them (`frame::scene_layout`).
    scene_layout: wgpu::BindGroupLayout,
    /// The light shafts (ADR 0064): the setting, the scene targets as their pass reads them
    /// (`frame::scene_read_layout`) and the pass's pipeline.
    shafts: ShaftQuality,
    scene_read_layout: wgpu::BindGroupLayout,
    shafts_pipeline: pipeline::Lazy,
    /// Bloom (WORK_QUEUE item 19): the setting, its levels' group layout and its passes'
    /// pipelines (`bloom.rs`).
    bloom: dwell_look::bloom::BloomQuality,
    bloom_layout: wgpu::BindGroupLayout,
    bloom_pipelines: bloom::BloomPipelines,
    /// Screen-space ambient occlusion (docs/SSAO.md): the setting and its strength, its passes'
    /// group layout, uniform and pipelines (`ssao.rs`).
    ssao: dwell_look::ssao::SsaoQuality,
    ssao_strength: f64,
    /// The ambient occlusion's Settings look (`dwell_look::ssao::level`: weak, normal, strong).
    ssao_level: dwell_look::ssao::SsaoLevel,
    ssao_layout: wgpu::BindGroupLayout,
    ssao_uniform: wgpu::Buffer,
    ssao_pipelines: ssao::SsaoPipelines,
    /// The volumetric clouds pass (docs/CLOUDS.md §8.6): its group layout, uniform, pipeline, the
    /// last frame's camera (right, up, forward, tangents; the eye) and the frame count (jitter).
    cloud_layout: wgpu::BindGroupLayout,
    /// The clouds' march group's layout and the baked shape noise (docs/CLOUDS.md §9.3).
    cloud_march_layout: wgpu::BindGroupLayout,
    cloud_noise: CloudNoise,
    /// The resolve (BUGS.md #90): this frame's march with the clamped history.
    cloud_resolve_pipeline: pipeline::Lazy,
    /// Whether the eye was near the cloud layer last frame (`near_layer`'s band).
    cloud_near: std::cell::Cell<bool>,
    cloud_prev_buffer: wgpu::Buffer,
    /// The run-time plumes' uniform (docs/CLOUDS.md §8.7), written each frame from `plumes`.
    cloud_plume_buffer: wgpu::Buffer,
    /// The run-time plume list (steam over lava, a volcano's ash, a weather system's towers): the
    /// game and the dev tools add, move and remove plumes here.
    pub plumes: dwell_look::plumes::PlumeList,
    clouds_pipeline: pipeline::Lazy,
    cloud_prev: std::cell::Cell<Option<([[f32; 4]; 4], V3)>>,
    cloud_frames: std::cell::Cell<u32>,
    /// The pipelines' warm-up while the loading screen is up (pipeline.rs, bug #71).
    warmup: pipeline::Warmup,
    composite_pipeline: pipeline::Lazy,
    /// While the wind is on (`motion_pass`): the composite into the finished image, the motion
    /// pass from it into the canvas, the image's layout, and the image (made when first needed).
    finished_pipeline: pipeline::Lazy,
    motion_pipeline: pipeline::Lazy,
    finished_layout: wgpu::BindGroupLayout,
    finished: Option<frame::Finished>,
    /// The water that reads the scene (W3, Medium and High): its pipeline, drawn in each raster
    /// scene pass's water half, and its view of the scene (`frame::under_layout`) with the sampler.
    water_scene_pipeline: pipeline::Lazy,
    /// The water's GPU heightfield (proposals/WATER_GPU_SURFACE.md §3): the near chunks' surface
    /// tiles and the water pipelines over the shared grid.
    heightfield: heightfield::HeightfieldGpu,
    under_layout: wgpu::BindGroupLayout,
    under_sampler: wgpu::Sampler,
    /// The terrain's chunks and LOD sections (seam.rs).
    terrain: RasterTerrain,
    /// The vertical FOV the game chose for this frame (the speed boost, `set_fov`); none: the
    /// screen's own (`vertical_fov`).
    fov: Option<f64>,
    /// The wind streaks and edge blur, drawn by the composite.
    wind: WindView,
    /// GPU pass timing, when the device has timestamp queries (`timing.rs`).
    timer: Option<GpuTimer>,
    /// The frame uniforms: the far pass's, the near pass's and the first-person arms' (their own
    /// projection, characters.rs).
    frame_buffers: [wgpu::Buffer; 3],
    frame_groups: [wgpu::BindGroup; 3],
    /// What the frame groups are made of besides the frame buffers (made again with new maps).
    frame_bindings: FrameBindings,
    /// The sun's or moon's shadow maps (shadows.rs; a 1×1 stand-in while the setting is Off), the
    /// casters' pipelines by (kind, with a fragment stage), and the Shadows setting.
    shadow_maps: shadows::ShadowMaps,
    shadow_pipelines: HashMap<(Kind, bool), pipeline::Lazy>,
    shadow_quality: ShadowQuality,
    /// The last frame's shadow plan (the cascades as drawn: `shadows::stagger`) and a frame count
    /// for the far cascades' turns.
    shadow_cache: shadows::Cache,
    shadow_frame: u64,
    /// The distant terrain's shadows (lod_shadows.rs; docs/DAY_NIGHT.md §12): its heightmaps (a
    /// 1×1 stand-in while off), their fills' turns, the fills' pipelines by (kind, with a fragment
    /// stage), and the dev switch that turns them off (`?lodshadows=off`).
    lod_maps: lod_shadows::LodShadowMaps,
    /// The LOD colour map (lod_map.rs; `?lodmap=on`): its texture (a stand-in until a strip
    /// arrives), the rings this frame (none: off), and whether the frame groups bind the full one.
    color_map: lod_map::ColorMapGpu,
    lod_map: Option<crate::lod_map::LodMap>,
    /// Each other player's paint key and your own's (the Character painter, `set_paints`).
    paint_keys: dwell_world::hash::HashMap<u32, u64>,
    paint_own: u64,
    lod_map_full: bool,
    lod_schedule: lod_shadows::Schedule,
    height_pipelines: HashMap<(Kind, bool), pipeline::Lazy>,
    lod_shadows_off: bool,
    /// Torch shadows (point_shadows.rs; docs/LIGHTS.md §4): the maps (a 1×1 stand-in while Off),
    /// the setting, which light each slot holds, and this frame's placed lights near the eye
    /// (`set_placed_lights`).
    point_maps: point_shadows::PointShadowMaps,
    torch_shadow_quality: ShadowQuality,
    torch_cache: dwell_look::lights::TorchShadowCache,
    placed_lights: Vec<lights::PlacedLight>,
    /// The hulls' dry air near the eye (`set_dry_hulls`).
    dry_hulls: Vec<DryHull>,
    /// The weather's ground round the eye (`WeatherGround`), the last the server sent.
    weather_ground: Option<dwell_protocol::WeatherGround>,
    draw_buffer: wgpu::Buffer,
    draw_group: wgpu::BindGroup,
    draw_capacity: u64,
    level_colors: bool,
    /// `?loddebug=` switches (debug; BUGS #68): bit 0 no skirts, 1 skirts tinted magenta, 2 no
    /// per-section culling, 3 no stand-ins.
    lod_debug: u8,
    players: HashMap<u32, PlayerView>,
    /// Your own body, drawn into the shadow maps only (a shadow even in first person).
    own_shadow: Option<PlayerView>,
    /// Your own body drawn in first person from the neck down (characters.rs `own_frame`).
    own_body: Option<PlayerView>,
    /// The first-person arms this frame, if drawn.
    arms: Option<ArmsView>,
    /// The characters' pipelines, meshes and instances (characters.rs).
    characters: characters::CharacterRenderer,
    /// The flames' pipelines and vertices (flames.rs), and the placed light sources' flames this
    /// frame (`set_placed_flames`).
    flames: flames::FlameRenderer,
    placed_flames: Vec<flames::PlacedFlame>,
    /// The portals near the eye whose motes draw this frame (`set_portal_motes`).
    portal_motes: Vec<flames::PortalMotes>,
    /// The flecks on moving water this frame (`Scene::set_flecks`; crate::flecks).
    flecks: Vec<crate::flecks::Fleck>,
    /// The waterfalls near the eye to draw (`Scene::set_falls`; render/waterfalls.rs).
    falls: Vec<dwell_world::falls::Fall>,
    /// The blasts' puffs and flash lights this frame (`Scene::set_blasts`; crate::blasts).
    puffs: Vec<crate::blasts::Puff>,
    flash_lights: Vec<dwell_look::lights::PointLight>,
    outline: Option<V3>,
    /// The outline's box in its cell, and its lines.
    outline_box: ([f32; 3], [f32; 3]),
    /// The outline's turn about its origin (a body's cell; identity for a block).
    outline_quat: [f32; 4],
    outline_mesh: GpuMesh,
    debug: Option<GpuMesh>,
    /// The region tools' boxes, each with its edges (rebuilt only when the boxes change).
    region_boxes: Vec<(RegionBox, GpuMesh)>,
    /// The brush tool's preview (rebuilt only when its version changes): its origin, lines and
    /// ghost.
    brush: Option<BrushDraw>,
    /// The GPU pages every mesh lives in (arena.rs).
    arena: ArenaRef,
    /// The plants' wind scale (block data `wind`; 1 by default, 0 keeps them still).
    plant_wind: f64,
    /// Whether the cutout meshes (ladders, plants) are drawn (the bench's A/B of their cost).
    cutout_shown: bool,
    /// Chunks skip their faces turned away from the camera (`set_facing_cull`).
    facing_cull: bool,
    /// The falling pieces shown this frame (`show_pieces`).
    piece_poses: Vec<(u32, V3, [f32; 4])>,
    eye: V3,
    yaw: f64,
    pitch: f64,
    face: FaceFrame,
    /// The view's roll about its forward axis (radians; the crossing of the midplane, face_flip.rs).
    roll: f64,
    /// The fluid the eye is under (`set_eye_fluid`), for the frame uniform.
    eye_fluid: Option<EyeFluid>,
    /// The tree being chopped leans (`set_tree_lean`; frame.lean_*).
    tree_lean: Option<crate::chop::TreeLean>,
    /// A shaking block (`set_block_shake`; frame.shake_*).
    block_shake: Option<BlockShake>,
    /// The dev `?growth=N` multiple of the far trees' growth day (`set_growth_speed`).
    growth_speed: f64,
    /// The water quality setting (`set_water_quality`).
    water_quality: WaterQuality,
    /// Whether this is a phone (the shell's `prefersTouch`): its own, cheaper reflection tiers
    /// (dwell-look `phone_tiers`).
    phone: bool,
    /// The water's cost-isolation switches (`water::debug_mask`, `?waterdbg=`; 0 in play).
    water_debug: u32,
    /// Debug water (docs/WATER_DEBUG.md): drawn instead of the normal water, and its mesh with
    /// its origin (world m), built from the server's last view.
    water_debug_view: bool,
    water_debug_mesh: Option<(GpuMesh, [f64; 3])>,
    /// `?heightfield=0|1` (a dev tool, docs/DEV_TOOLS.md): forces the near water's GPU heightfield
    /// off or on whatever the tier says; `None` follows the tier (`watertiers.json` `heightfield`).
    heightfield_override: Option<bool>,
    /// `?cards=0|1`: forces the leaf cards on or off (`cards_for`); `None` the tier's.
    cards_override: Option<bool>,
    /// Graphics → Tall grass, percent of cross plants meshed (`plant_percent_of`).
    plant_percent: u8,
    /// Graphics → Far trees: far trees drawn (as impostors, else the LOD sections' tree cells).
    far_trees: bool,
    /// `?impostors=0|1` (a dev switch): 0 draws the far trees as the LOD sections' tree cells
    /// (`lod_trees.rs`) as before the impostors; `None` the impostors.
    impostors_override: Option<bool>,
    /// The far trees' impostors (render/impostors.rs), made when first drawn, and what they are
    /// made from: the scene's module and its frame layout.
    /// The impostors left out of the frame (`__dwell.hideImpostors`, BUGS.md #255): what else
    /// draws a tree where a billboard stands then shows.
    impostors_hidden: bool,
    impostors: Option<impostors::Impostors>,
    impostor_parts: (wgpu::ShaderModule, wgpu::BindGroupLayout),
    /// Graphics → Distant shadows (`lod_shadows::lod_shadows_for`).
    distant_shadows: bool,
    /// The water's flow shown (flow.rs `FLOW_RIPPLES`, `FLOW_FOAM`; the Water flow settings).
    flow_switches: u32,
    /// The water's noise and caustic tiles (water_tiles.rs).
    water_tiles: WaterTiles,
    /// Frames in flight on the GPU (pacing.rs).
    pacer: pacing::FramePacer,
    /// When the renderer started (ms, telemetry's clock): the water's scroll time.
    start_ms: f64,
    exposure: f64,
    /// The day/night cycle's state (the game sets it each frame) and seconds for the stars' twinkle.
    day: DayState,
    day_seconds: f64,
    /// The eye's adaptation to its face (docs/DAY_NIGHT.md §13), stepped once a frame, and when.
    adapt: dwell_look::daynight::EyeAdaptation,
    adapted_a: f64,
    adapt_ms: Option<f64>,
    /// The sky's clouds: the setting, the coverage (the data's, or a weather system's) and their
    /// clock (s).
    clouds: CloudQuality,
    /// The adapter's kind (`clouds_for`): a CPU adapter draws no clouds.
    adapter: wgpu::DeviceType,
    cloud_coverage: f64,
    /// The storms' cover over the eye (LIVING_WORLD.md), used unless the coverage was set by hand.
    storm_cover: Option<f64>,
    cover_by_hand: bool,
    /// The world's radius (m, its size's: `WorldSize::world_radius_m`): the clouds stop at its rim
    /// (`cloud_disc`, BUGS.md #101) and the atmosphere's limb fades out past it (BUGS.md #102).
    world_radius_m: f64,
    /// The view ray's cloud opacity over the data's (`?cloudExtinction=`, a dev A/B knob; 0: the
    /// data's `volume.extinction`).
    cloud_extinction: f64,
    cloud_seconds: f64,
    stats: RenderStats,
}

fn linear(c: u32) -> [f32; 3] {
    hex(c).map(|v| srgb_to_linear(v) as f32)
}

impl Renderer {
    /// A renderer drawing into `format` targets (a canvas's, or an offscreen texture's).
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::with_samples(device, queue, format, SAMPLES)
    }

    /// A renderer with `samples` per pixel (1 or 4, `samples_for`).
    pub fn with_samples(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        crate::telemetry::mark("dwell:create:begin");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dwell"),
            source: wgpu::ShaderSource::Wgsl(shaders::source(samples).into()),
        });
        crate::telemetry::mark("dwell:create:module");
        let frame_entries = [
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
            // Each atlas tile's grid lines (dwell_mesh::tile_grids), written once.
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            // The fluid looks (water.rs), indexed by fluid id.
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(water::FLUID_STRIDE),
                },
                count: None,
            },
        ];
        // The shadow passes' frame (shadows.rs): the uniform (the cascade's matrix as view_proj),
        // the atlas and its sampler, and nothing that reads the maps they draw.
        let shadow_frame_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shadow frame"),
                entries: &frame_entries[..3],
            });
        // The water's tiles (water_tiles.rs), bindings 5–7; the shadow maps (shadows.rs), 8–10;
        // the distant terrain's heightmaps (lod_shadows.rs), 11–13; the dynamic lights (lights.rs),
        // 14; the torch shadows (point_shadows.rs), 15–16.
        let frame_entries: Vec<_> = frame_entries
            .into_iter()
            .chain(WaterTiles::layout_entries())
            .chain(shadows::layout_entries())
            .chain(lod_shadows::layout_entries())
            .chain([lights::layout_entry()])
            .chain(point_shadows::layout_entries())
            .chain(lod_map::layout_entries())
            .chain([flow::layout_entry()])
            .chain([moon::layout_entry()])
            .chain([tree_fade::layout_entry()])
            .collect();
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &frame_entries,
        });
        let impostor_parts = (module.clone(), frame_layout.clone());
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(DRAW_STRIDE),
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("dwell"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        // The composite and the lines also read the scene targets (they draw after the scene
        // passes, into the canvas).
        let scene_layout = frame::scene_layout(&device, samples);
        let overlay_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("overlay"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout), Some(&scene_layout)],
            immediate_size: 0,
        });
        // The water that reads the scene behind it (W3): the under-water copy and the view depth.
        let under_layout = frame::under_layout(&device, samples);
        let water_scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water (scene)"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout), Some(&under_layout)],
            immediate_size: 0,
        });
        let under_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("under"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // One interleaved buffer per mesh (`interleave`): (stride, attributes at their offsets).
        let attrs = |locations: &[(u32, u32)]| -> (u64, Vec<wgpu::VertexAttribute>) {
            let mut offset = 0u64;
            let attributes = locations
                .iter()
                .map(|&(location, n)| {
                    let format = match n {
                        1 => wgpu::VertexFormat::Float32,
                        2 => wgpu::VertexFormat::Float32x2,
                        3 => wgpu::VertexFormat::Float32x3,
                        _ => wgpu::VertexFormat::Float32x4,
                    };
                    let a = wgpu::VertexAttribute {
                        format,
                        offset,
                        shader_location: location,
                    };
                    offset += u64::from(n) * 4;
                    a
                })
                .collect();
            (offset, attributes)
        };
        // The normal (snorm8x4) and the light and flood (unorm8x4) four bytes each (`packed_lit`).
        let mut terrain_attrs = attrs(&[(0, 3), (1, 1), (2, 3), (3, 2), (4, 2), (5, 1)]);
        terrain_attrs.1[1].format = wgpu::VertexFormat::Snorm8x4;
        terrain_attrs.1[4].format = wgpu::VertexFormat::Unorm16x4;
        terrain_attrs.1[5].format = wgpu::VertexFormat::Unorm8x4;
        // The crack overlay (docs/BLOCK_DAMAGE.md §6.3): four unorm bytes.
        terrain_attrs.1.push(wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Unorm8x4,
            offset: terrain_attrs.0,
            shader_location: 6,
        });
        terrain_attrs.0 += 4;
        // The cutout's normal (snorm8x4) and its light, flood and bare (unorm8x4) are four bytes
        // each in one float's slot (`packed_cutout`).
        let mut cutout_attrs = attrs(&[(0, 3), (1, 1), (2, 1), (3, 1), (4, 2), (5, 4), (6, 1)]);
        cutout_attrs.1[1].format = wgpu::VertexFormat::Snorm8x4;
        cutout_attrs.1[2].format = wgpu::VertexFormat::Unorm8x4;
        cutout_attrs.1[3].format = wgpu::VertexFormat::Float16x2;
        cutout_attrs.1[4].format = wgpu::VertexFormat::Unorm16x4;
        cutout_attrs.1[6].format = wgpu::VertexFormat::Unorm8x4;
        let flat_attrs = attrs(&[(0, 3), (1, 3), (2, 3)]);
        let line_attrs = attrs(&[(0, 3), (1, 3), (2, 3), (3, 1)]);
        let ghost_attrs = attrs(&[(0, 3), (1, 3)]);
        let fluid_attrs = attrs(&[(0, 3), (1, 3), (2, 3), (3, 1), (4, 2), (5, 1)]);
        crate::telemetry::mark("dwell:create:layouts");
        let mut pipelines = HashMap::default();
        // Opaque terrain, LOD sections and players; lines (depth-tested or over everything); and
        // fluids, the only see-through draws (blended, both sides, no depth writes).
        let variants = [Kind::Terrain, Kind::Flat, Kind::Line]
            .into_iter()
            .flat_map(|k| [(k, false, false), (k, false, true)])
            .chain([
                (Kind::Fluid, true, false),
                (Kind::Cutout, false, false),
                (Kind::Ghost, false, false),
            ]);
        for (kind, water, no_depth) in variants {
            let line = kind.overlay();
            let cutout = kind == Kind::Cutout;
            let (vs, fs, a) = match kind {
                Kind::Terrain => ("terrain_vs", "terrain_fs", &terrain_attrs),
                Kind::Flat => ("flat_vs", "flat_fs", &flat_attrs),
                Kind::Line if no_depth => ("line_vs", "line_top_fs", &line_attrs),
                Kind::Line => ("line_vs", "line_fs", &line_attrs),
                Kind::Ghost => ("ghost_vs", "ghost_fs", &ghost_attrs),
                Kind::Fluid => ("fluid_vs", "water_fs", &fluid_attrs),
                Kind::Cutout => ("cutout_vs", "cutout_fs", &cutout_attrs),
            };
            let (device, module, layout, overlay_layout, a) = (
                device.clone(),
                module.clone(),
                layout.clone(),
                overlay_layout.clone(),
                a.clone(),
            );
            let pipeline = pipeline::Lazy::new(move || {
                let buffers = [Some(wgpu::VertexBufferLayout {
                    array_stride: a.0,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &a.1,
                })];
                let blend = (water || line).then_some(wgpu::BlendState::ALPHA_BLENDING);
                // The scene's draws write colour and (opaque only) view depth into the frame;
                // lines draw into the canvas over the composite, depth-tested in the shader.
                let scene_targets = [
                    Some(wgpu::ColorTargetState {
                        format: HDR,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: VIEW_DEPTH,
                        blend: None,
                        write_mask: if water {
                            wgpu::ColorWrites::empty()
                        } else {
                            wgpu::ColorWrites::ALL
                        },
                    }),
                ];
                let line_targets = [Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })];
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some(fs),
                        layout: Some(if line { &overlay_layout } else { &layout }),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some(vs),
                            compilation_options: Default::default(),
                            buffers: &buffers,
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(fs),
                            compilation_options: Default::default(),
                            targets: if line { &line_targets } else { &scene_targets },
                        }),
                        primitive: wgpu::PrimitiveState {
                            // Lines are quads too (`line_vs` widens them on screen).
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            front_face: wgpu::FrontFace::Ccw,
                            // Water and cutout faces are seen from both sides; opaque faces are culled
                            // from behind.
                            cull_mode: (!water && !cutout && kind != Kind::Line)
                                .then_some(wgpu::Face::Back),
                            ..Default::default()
                        },
                        depth_stencil: (!line).then(|| wgpu::DepthStencilState {
                            format: DEPTH,
                            depth_write_enabled: Some(!water),
                            depth_compare: Some(if no_depth {
                                wgpu::CompareFunction::Always
                            } else {
                                DEPTH_COMPARE
                            }),
                            stencil: Default::default(),
                            bias: Default::default(),
                        }),
                        multisample: wgpu::MultisampleState {
                            count: if line { 1 } else { samples },
                            ..Default::default()
                        },
                        multiview_mask: None,
                        cache: None,
                    },
                )
            });
            pipelines.insert((kind, water, no_depth), pipeline);
        }
        // The water that reads the scene: drawn in a pass's water half, which attaches the colour
        // and the depth buffer only (the view depth is read, not written). Its output is the whole
        // view through the surface (alpha 1, except seen from below).
        let water_scene_pipeline = {
            let (device, module, water_scene_layout, fluid_attrs) = (
                device.clone(),
                module.clone(),
                water_scene_layout.clone(),
                fluid_attrs.clone(),
            );
            pipeline::Lazy::new(move || {
                let fluid_buffers = [Some(wgpu::VertexBufferLayout {
                    array_stride: fluid_attrs.0,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &fluid_attrs.1,
                })];
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some("water_scene_fs"),
                        layout: Some(&water_scene_layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("fluid_vs"),
                            compilation_options: Default::default(),
                            buffers: &fluid_buffers,
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some("water_scene_fs"),
                            compilation_options: Default::default(),
                            targets: &[Some(wgpu::ColorTargetState {
                                format: HDR,
                                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                        }),
                        primitive: wgpu::PrimitiveState {
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            front_face: wgpu::FrontFace::Ccw,
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: Some(wgpu::DepthStencilState {
                            format: DEPTH,
                            depth_write_enabled: Some(false),
                            depth_compare: Some(DEPTH_COMPARE),
                            stencil: Default::default(),
                            bias: Default::default(),
                        }),
                        multisample: wgpu::MultisampleState {
                            count: samples,
                            ..Default::default()
                        },
                        multiview_mask: None,
                        cache: None,
                    },
                )
            })
        };
        crate::telemetry::mark("dwell:create:scene-pipelines");
        let heightfield = heightfield::HeightfieldGpu::new(
            &device,
            &heightfield::PipelineParts {
                module: &module,
                frame_layout: &frame_layout,
                draw_layout: &draw_layout,
                under_layout: &under_layout,
                hdr: HDR,
                view_depth: VIEW_DEPTH,
                depth: DEPTH,
                depth_compare: DEPTH_COMPARE,
                samples,
            },
        );
        // The shadow passes' casters (shadows.rs): the scene's vertex stages from the light, depth
        // only; a fragment stage only for what keeps some texels (`shadow_pipeline_key`).
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadows"),
            bind_group_layouts: &[Some(&shadow_frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let mut shadow_pipelines = HashMap::default();
        for (kind, fs) in [
            (Kind::Terrain, false),
            (Kind::Terrain, true),
            (Kind::Flat, false),
            (Kind::Flat, true),
            (Kind::Cutout, true),
        ] {
            let (vs, entry, a) = match kind {
                Kind::Terrain => ("terrain_vs", "shadow_terrain_fs", &terrain_attrs),
                Kind::Flat => ("flat_vs", "shadow_flat_fs", &flat_attrs),
                // Its own vertex stage: no leaf card dropped for the camera's side of it (BUGS.md #156).
                _ => ("shadow_cutout_vs", "shadow_cutout_fs", &cutout_attrs),
            };
            // Drawn in full (no fragment stage): the depth-only vertex stage, which reads the
            // position alone.
            let (vs, attributes) = match (kind, fs) {
                (Kind::Terrain, false) => ("shadow_terrain_vs", vec![a.1[0]]),
                (Kind::Flat, false) => ("shadow_flat_vs", vec![a.1[0]]),
                _ => (vs, a.1.clone()),
            };
            let stride = a.0;
            let (device, module, shadow_layout) =
                (device.clone(), module.clone(), shadow_layout.clone());
            let pipeline = pipeline::Lazy::new(move || {
                let buffers = [Some(wgpu::VertexBufferLayout {
                    array_stride: stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })];
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some(if fs { entry } else { vs }),
                        layout: Some(&shadow_layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some(vs),
                            compilation_options: Default::default(),
                            buffers: &buffers,
                        },
                        fragment: fs.then(|| wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(entry),
                            compilation_options: Default::default(),
                            targets: &[],
                        }),
                        // Opaque casters draw the faces toward the light (the light's view keeps the
                        // scene's handedness, so they are its front faces): half the triangles, and a
                        // face's own back never shades it. Plants cast from both sides.
                        primitive: wgpu::PrimitiveState {
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            front_face: wgpu::FrontFace::Ccw,
                            cull_mode: (kind != Kind::Cutout).then_some(wgpu::Face::Back),
                            ..Default::default()
                        },
                        depth_stencil: Some(shadows::caster_depth(&SHADOWS)),
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                    },
                )
            });
            shadow_pipelines.insert((kind, fs), pipeline);
        }
        // The distant shadows' heightmap fills (lod_shadows.rs): the terrain's vertex stages from
        // above, depth only, both sides (whichever is up), no bias (the march has its own).
        let mut height_pipelines = HashMap::default();
        for (kind, fs) in [
            (Kind::Terrain, false),
            (Kind::Flat, false),
            (Kind::Flat, true),
        ] {
            let (vs, entry, a) = match kind {
                Kind::Terrain => ("terrain_vs", "shadow_terrain_fs", &terrain_attrs),
                _ => ("flat_vs", "shadow_flat_fs", &flat_attrs),
            };
            let (device, module, shadow_layout, a) = (
                device.clone(),
                module.clone(),
                shadow_layout.clone(),
                a.clone(),
            );
            let pipeline = pipeline::Lazy::new(move || {
                let buffers = [Some(wgpu::VertexBufferLayout {
                    array_stride: a.0,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &a.1,
                })];
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some("lod shadow heights"),
                        layout: Some(&shadow_layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some(vs),
                            compilation_options: Default::default(),
                            buffers: &buffers,
                        },
                        fragment: fs.then(|| wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(entry),
                            compilation_options: Default::default(),
                            targets: &[],
                        }),
                        primitive: wgpu::PrimitiveState {
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            front_face: wgpu::FrontFace::Ccw,
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: Some(wgpu::DepthStencilState {
                            format: lod_shadows::HEIGHT_DEPTH,
                            depth_write_enabled: Some(true),
                            depth_compare: Some(wgpu::CompareFunction::LessEqual),
                            stencil: Default::default(),
                            bias: Default::default(),
                        }),
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                    },
                )
            });
            height_pipelines.insert((kind, fs), pipeline);
        }
        // Full-screen passes (the composite into the canvas; with the wind on, the composite into
        // the finished image and the motion pass from it, group 3, into the canvas).
        let full_screen = |label: &'static str,
                           layout: &wgpu::PipelineLayout,
                           entry: &'static str,
                           target: wgpu::ColorTargetState| {
            let (device, module, layout) = (device.clone(), module.clone(), layout.clone());
            pipeline::Lazy::new(move || {
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some(label),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("sky_vs"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(entry),
                            compilation_options: Default::default(),
                            targets: &[Some(target)],
                        }),
                        primitive: Default::default(),
                        depth_stencil: None,
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                    },
                )
            })
        };
        let composite_pipeline =
            full_screen("composite", &overlay_layout, "composite_fs", format.into());
        let finished_pipeline = full_screen("finished", &overlay_layout, "finished_fs", HDR.into());
        // The light shafts pass (ADR 0064): the scene's colour and depth (not its own buffer) into
        // the shafts' buffer.
        let scene_read_layout = frame::scene_read_layout(&device, samples);
        let shafts_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("light shafts"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&draw_layout),
                Some(&scene_read_layout),
            ],
            immediate_size: 0,
        });
        let shafts_pipeline = full_screen(
            "light shafts",
            &shafts_layout,
            "shafts_fs",
            frame::SHAFTS.into(),
        );
        // Bloom's passes (WORK_QUEUE item 19): the bright pass over the same scene group.
        let bloom_layout = frame::bloom_layout(&device);
        let bloom_pipelines =
            bloom::BloomPipelines::new(&device, samples, &scene_read_layout, &bloom_layout);
        // The ambient occlusion's passes (docs/SSAO.md): over the view depth, into its buffers.
        let ssao_layout = ssao::layout(&device, samples);
        let ssao_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssao"),
            size: ssao::UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ssao_pipelines = ssao::SsaoPipelines::new(&device, samples, &ssao_layout);
        // The volumetric clouds pass (docs/CLOUDS.md §8.6): the march into the clouds buffer and
        // its distances, at the tier's reduced size, over the last frame's (group 3).
        let cloud_layout = frame::cloud_history_layout(&device);
        let cloud_march_layout = frame::cloud_march_layout(&device);
        let cloud_noise = CloudNoise::new(&device, &CLOUDS);
        cloud_noise.write_neutral_weather(&queue, &CLOUDS);
        let cloud_prev_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud history"),
            size: frame::CLOUD_PREV_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cloud_plume_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud plumes"),
            size: frame::cloud_plume_bytes(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clouds_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clouds"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&draw_layout),
                Some(&scene_read_layout),
                Some(&cloud_march_layout),
            ],
            immediate_size: 0,
        });
        let clouds_pipeline = {
            let (device, module, clouds_layout) =
                (device.clone(), module.clone(), clouds_layout.clone());
            pipeline::Lazy::new(move || {
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some("clouds"),
                        layout: Some(&clouds_layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("sky_vs"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some("clouds_fs"),
                            compilation_options: Default::default(),
                            targets: &[Some(frame::CLOUDS.into()), Some(frame::CLOUD_DIST.into())],
                        }),
                        primitive: Default::default(),
                        depth_stencil: None,
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                    },
                )
            })
        };
        let cloud_resolve_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clouds resolve"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&draw_layout),
                Some(&scene_read_layout),
                Some(&cloud_layout),
            ],
            immediate_size: 0,
        });
        let cloud_resolve_pipeline = {
            let (device, module, layout) =
                (device.clone(), module.clone(), cloud_resolve_layout.clone());
            pipeline::Lazy::new(move || {
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some("clouds resolve"),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("sky_vs"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some("clouds_resolve_fs"),
                            compilation_options: Default::default(),
                            targets: &[Some(frame::CLOUDS.into())],
                        }),
                        primitive: Default::default(),
                        depth_stencil: None,
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                    },
                )
            })
        };
        let finished_layout = frame::finished_layout(&device);
        let motion_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("motion"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&draw_layout),
                Some(&scene_layout),
                Some(&finished_layout),
            ],
            immediate_size: 0,
        });
        let motion_pipeline = full_screen("motion", &motion_layout, "motion_fs", format.into());
        crate::telemetry::mark("dwell:create:passes");
        let timer = GpuTimer::new(&device, &queue);
        let (atlas_view, sampler) = Self::atlas(&device, &queue);
        crate::telemetry::mark("dwell:create:atlas");
        let (tile_grid_buffer, fluid_buffer) = frame_extras(&device, &queue);
        let frame_buffers = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frame"),
                size: FRAME_FLOATS as u64 * 4,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        // The tiles read the near pass's uniform (the time is the frame's).
        let water_tiles = WaterTiles::new(
            &device,
            &module,
            &frame_buffers[1],
            &fluid_buffer,
            &dwell_blocks::FLUIDS,
        );
        let frame_bindings = FrameBindings {
            layout: frame_layout,
            shadow_layout: shadow_frame_layout,
            atlas_view,
            sampler,
            point_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("atlas point"),
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                lod_max_clamp: 0.0,
                ..Default::default()
            }),
            point_mips_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("atlas point mips"),
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            }),
            tile_grid_buffer,
            fluid_buffer,
            light_buffer: lights::buffer(&device),
            flow: flow::FlowGpu::new(&device),
            moon: moon::MoonGpu::new(&device, &queue),
            tree_fade: tree_fade::TreeFadeGpu::new(&device),
        };
        // No maps until the first frame asks for some (`ensure_shadow_maps`): a 1×1 stand-in.
        let shadow_maps = frame_bindings.shadow_maps(&device, (1, 1));
        let lod_maps = frame_bindings.lod_maps(&device, None);
        let point_maps = frame_bindings.point_maps(&device, None);
        let color_map = lod_map::ColorMapGpu::new(&device, false);
        let frame_groups = frame_bindings.groups(
            &device,
            &frame_buffers,
            &water_tiles,
            &shadow_maps,
            &lod_maps,
            &point_maps,
            &color_map,
            None,
        );
        crate::telemetry::mark("dwell:create:bindings");
        let characters = characters::CharacterRenderer::new(
            &device,
            &queue,
            &frame_bindings.layout,
            &frame_bindings.shadow_layout,
            samples,
        );
        let flames = flames::FlameRenderer::new(&device, &frame_bindings.layout, samples, true);
        let (draw_buffer, draw_group) = Self::draw_buffer(&device, &draw_layout, 1024);
        crate::telemetry::mark("dwell:create:characters");
        let arena = Arena::new(device.clone(), queue.clone(), &STRIDES);
        let outline_box = ([0.0; 3], [1.0; 3]);
        let outline_mesh = Self::outline_lines(&arena, outline_box);
        Self {
            device,
            queue,
            format,
            size: (1, 1),
            pixel_ratio: 1.0,
            canvas: (1, 1),
            canvas_ratio: 1.0,
            pixel_art: None,
            pixel_grid: None,
            pixel_shift: [0.0; 2],
            pixel_pass: None,
            upscaler: upscale::Upscaler::Stretch,
            upscale_render: None,
            upscale_sharpness: 1.0,
            upscale_pass: None,
            groups_atlas: None,
            anisotropy: 1,
            groups_anisotropy: 1,
            fxaa: false,
            fxaa_pass: None,
            ink_outline: None,
            magnification: 1.0,
            targets: None,
            samples,
            draw_layout,
            pipelines,
            scene_layout,
            composite_pipeline,
            finished_pipeline,
            motion_pipeline,
            finished_layout,
            finished: None,
            water_scene_pipeline,
            heightfield,
            under_layout,
            under_sampler,
            terrain: RasterTerrain::new(arena.clone()),
            fov: None,
            wind: WindView::default(),
            timer,
            frame_buffers,
            frame_groups,
            frame_bindings,
            shadow_maps,
            shadow_pipelines,
            shadow_quality: ShadowQuality::default(),
            shadow_cache: shadows::Cache::default(),
            shadow_frame: 0,
            lod_maps,
            color_map,
            lod_map: None,
            paint_keys: Default::default(),
            paint_own: 0,
            lod_map_full: false,
            lod_schedule: lod_shadows::Schedule::new(1),
            height_pipelines,
            lod_shadows_off: false,
            point_maps,
            torch_shadow_quality: ShadowQuality::Low,
            torch_cache: Default::default(),
            placed_lights: Vec::new(),
            dry_hulls: Vec::new(),
            weather_ground: None,
            draw_buffer,
            draw_group,
            draw_capacity: 1024,
            level_colors: false,
            lod_debug: 0,
            players: HashMap::default(),
            own_shadow: None,
            own_body: None,
            arms: None,
            characters,
            flames,
            placed_flames: Vec::new(),
            portal_motes: Vec::new(),
            flecks: Vec::new(),
            falls: Vec::new(),
            puffs: Vec::new(),
            flash_lights: Vec::new(),
            outline: None,
            outline_box,
            outline_quat: IDENTITY_QUAT,
            outline_mesh,
            debug: None,
            region_boxes: Vec::new(),
            brush: None,
            arena,
            plant_wind: 1.0,
            cutout_shown: true,
            facing_cull: true,
            piece_poses: Vec::new(),
            eye: [0.0, 6.0, 14.0],
            yaw: 180.0,
            pitch: -20.0,
            face: FaceFrame::A,
            roll: 0.0,
            eye_fluid: None,
            tree_lean: None,
            block_shake: None,
            growth_speed: 1.0,
            water_quality: WaterQuality::default(),
            phone: false,
            water_debug: 0,
            water_debug_view: false,
            water_debug_mesh: None,
            heightfield_override: None,
            cards_override: None,
            plant_percent: 100,
            far_trees: true,
            impostors_override: None,
            impostors_hidden: false,
            impostors: None,
            impostor_parts,
            distant_shadows: true,
            flow_switches: 0,
            water_tiles,
            pacer: pacing::FramePacer::default(),
            start_ms: crate::render_clock::now_ms(),
            exposure: DEFAULT_EXPOSURE,
            day: DayState::default(),
            day_seconds: 0.0,
            adapt: Default::default(),
            adapted_a: 1.0,
            adapt_ms: None,
            clouds: CloudQuality::High,
            shafts: ShaftQuality::High,
            scene_read_layout,
            shafts_pipeline,
            bloom: dwell_look::bloom::BloomQuality::High,
            bloom_layout,
            bloom_pipelines,
            ssao: dwell_look::ssao::SsaoQuality::Off,
            ssao_strength: 1.0,
            ssao_level: dwell_look::ssao::level("normal"),
            ssao_layout,
            ssao_uniform,
            ssao_pipelines,
            cloud_layout,
            cloud_march_layout,
            cloud_noise,
            cloud_resolve_pipeline,
            cloud_near: std::cell::Cell::new(false),
            cloud_prev_buffer,
            cloud_plume_buffer,
            plumes: dwell_look::plumes::PlumeList::new(&CLOUDS),
            clouds_pipeline,
            cloud_prev: std::cell::Cell::new(None),
            cloud_frames: std::cell::Cell::new(0),
            warmup: pipeline::Warmup::default(),
            adapter: wgpu::DeviceType::Other,
            cloud_coverage: CLOUDS.shape.coverage,
            storm_cover: None,
            cover_by_hand: false,
            world_radius_m: dwell_protocol::world::WORLD_RADIUS as f64,
            cloud_extinction: 0.0,
            cloud_seconds: 0.0,
            stats: RenderStats::default(),
        }
    }

    /// Block textures: the texture set's atlas, mipmapped (averaged in linear light), sampled crisp
    /// up close and filtered far away.
    pub(crate) fn atlas(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> (wgpu::TextureView, wgpu::Sampler) {
        let size = dwell_mesh::ATLAS_SIZE as u32;
        let atlas = atlas_levels();
        let levels = atlas.len() as u32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip, (level, s)) in atlas.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: mip as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                level,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * *s as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: *s as u32,
                    height: *s as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        let sampler = device.create_sampler(&atlas_sampler_descriptor(1));
        (texture.create_view(&Default::default()), sampler)
    }

    fn draw_buffer(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        slots: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draws"),
            size: slots * DRAW_STRIDE,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draws"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: None,
                }),
            }],
        });
        (buffer, group)
    }

    /// Resizes the drawing buffer to CSS pixels × device pixel ratio.
    pub fn resize(&mut self, width: u32, height: u32, pixel_ratio: f64) {
        self.canvas = (width.max(1), height.max(1));
        self.canvas_ratio = pixel_ratio;
        self.apply_size();
    }
    /// The frame's size: the canvas's, or with the pixel-art preview on its low-res picture's
    /// (dwell-look `pixel_art::grid`), at that picture's pixels per CSS pixel.
    fn apply_size(&mut self) {
        let grid = self
            .pixel_preset()
            .map(|p| dwell_look::pixel_art::grid(self.canvas, p.height, p.fit));
        let upscaled = self.upscale_size().filter(|_| grid.is_none());
        let (size, ratio) = match (&grid, upscaled) {
            (Some(g), _) => (g.low, self.canvas_ratio / f64::from(g.scale)),
            (None, Some(r)) => (
                r,
                self.canvas_ratio * f64::from(r.1) / f64::from(self.canvas.1),
            ),
            (None, None) => (self.canvas, self.canvas_ratio),
        };
        if size != self.size || grid != self.pixel_grid {
            self.targets = None;
            self.finished = None;
        }
        (self.size, self.pixel_ratio, self.pixel_grid) = (size, ratio, grid);
        if grid.is_none()
            && let Some(p) = &mut self.pixel_pass
        {
            p.release();
        }
        if upscaled.is_none()
            && let Some(p) = &mut self.upscale_pass
        {
            p.release();
        }
    }
    /// Render scale's upscale (render/upscale.rs `sizes`): `upscaler` and the scene's `render`
    /// size, drawn onto the canvas by a pass when the upscaler is one and the size is smaller than
    /// the canvas's (`resize` first); `sharpness` is RCAS's (`upscale::sharpness`).
    pub fn set_upscale(&mut self, upscaler: upscale::Upscaler, render: (u32, u32), sharpness: f32) {
        self.upscaler = upscaler;
        self.upscale_render = Some((render.0.max(1), render.1.max(1)));
        self.upscale_sharpness = sharpness;
        self.apply_size();
    }
    /// The scene's size while a pass upscales it (no CPU adapter: its buffer is its own tier).
    fn upscale_size(&self) -> Option<(u32, u32)> {
        self.upscale_render
            .filter(|r| self.upscaler.is_pass() && !is_cpu(self.adapter) && *r != self.canvas)
    }
    /// The canvas's size (`resize`).
    pub fn canvas_size(&self) -> (u32, u32) {
        self.canvas
    }
    /// The pixel-art preview's preset this frame draws with (`pixel_art_for`), if any.
    fn pixel_preset(&self) -> Option<&'static PixelArtPreset> {
        pixel_art_for(self.adapter, self.pixel_art)
    }
    /// The pixel-art preview's preset by name (`shared/look/pixelart.json`), as `?pixelart=` takes
    /// it; `off` or an unknown name turns it off. True when a preset is on.
    pub fn set_pixel_art(&mut self, name: &str) -> bool {
        self.pixel_art = PIXEL_ART.preset(name);
        self.apply_size();
        self.pixel_art.is_some()
    }
    /// The pixel-art preview from the page's query (`?pixelart=<preset>`); none without it.
    pub fn set_pixel_art_query(&mut self, search: &str) {
        self.pixel_art = dwell_look::pixel_art::preset_from_query(&PIXEL_ART, search);
        self.apply_size();
    }
    /// The pixel-art preview's preset (its name), or none.
    pub fn pixel_art(&self) -> Option<&'static str> {
        self.pixel_art.map(|p| p.name)
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Replaces (or, with `None`, removes) a raster terrain chunk; meshes are chunk-local.
    pub fn set_terrain_chunk(&mut self, coord: ChunkCoord, meshes: Option<&ChunkMeshes>) {
        self.terrain.set_chunk(coord, meshes);
        self.heightfield
            .set(coord, meshes.and_then(|m| m.water.as_ref()));
    }
    /// A falling piece's meshes (docs/FELLING.md §3), their positions relative to its reference
    /// cell's centre, reaching `radius` m from it; `None` removes it. Drawn where `show_pieces`
    /// puts it.
    pub fn set_piece(&mut self, id: u32, meshes: Option<(&[ChunkMeshes], f64)>) {
        self.terrain.pieces.remove(&id);
        let Some((parts, radius)) = meshes else {
            return;
        };
        let arena = &self.terrain.arena;
        let parts = parts
            .iter()
            .map(|m| {
                (
                    GpuMesh::textured(arena, &m.opaque),
                    GpuMesh::cutout(arena, &m.cutout),
                )
            })
            .collect();
        self.terrain
            .pieces
            .insert(id, PieceMeshes { parts, radius });
    }
    /// Where the falling pieces are this frame: id, its reference cell's centre (world m) and its
    /// rotation (a unit quaternion x, y, z, w).
    pub fn show_pieces(&mut self, poses: Vec<(u32, V3, [f32; 4])>) {
        self.piece_poses = poses;
    }
    /// LOD sections' raster meshes (§6.6), in cells from `origin` scaled by `cell_size`. Nothing
    /// shows until `show_lod_sections` lists it.
    pub fn set_lod_section(
        &mut self,
        id: i64,
        origin: V3,
        cell_size: f64,
        meshes: Option<&SectionMeshes>,
    ) {
        self.terrain.set_section(id, origin, cell_size, meshes);
    }
    /// The sections to draw from now on, each with the sides (bit per face) whose skirt shows.
    pub fn show_lod_sections(&mut self, visible: &[(i64, u8, Fade)]) {
        self.terrain.show_sections(visible);
    }
    pub fn show_lod_stand_ins(&mut self, stand_ins: &[StandIn]) {
        self.terrain.show_stand_ins(stand_ins);
    }
    pub fn set_lod_level_colors(&mut self, on: bool) {
        self.level_colors = on;
    }
    /// The `?loddebug=` switches (see `lod_debug`): `noskirts`, `skirts`, `nocull`, `nostandins`,
    /// and `levels` (each section tinted by its level, `LEVEL_TINTS`; as `?lodcolors=1`).
    pub fn set_lod_debug(&mut self, query: &str) {
        let has = |w: &str| query.split(',').any(|q| q == w);
        if has("levels") {
            self.level_colors = true;
        }
        self.lod_debug = u8::from(has("noskirts"))
            | u8::from(has("skirts")) << 1
            | u8::from(has("nocull")) << 2
            | u8::from(has("nostandins")) << 3;
    }
    /// The time of day: the sun, moon and stars, each face's sky and lights (`seconds` drives the
    /// stars' twinkle).
    pub fn set_day(&mut self, day: &DayState, seconds: f64) {
        self.day = *day;
        self.day_seconds = seconds;
    }
    /// The time of day in the eye's air: thinned toward space with its height above sea level on its
    /// own face (docs/DAY_NIGHT.md §15; the ground's sky untouched).
    fn day_in_air(&self) -> DayState {
        self.day.at_eye(
            self.face.y(self.eye[1]) - dwell_world::SEA_LEVEL_M,
            self.eye[0].hypot(self.eye[2]),
            self.world_radius_m,
        )
    }
    /// How far the viewer is toward face A (1) from face B (0), eased across the flip band: what
    /// the eye adapts toward (`adapt_eye`).
    fn viewer_weight_a(&self) -> f64 {
        let band = dwell_protocol::world::FLIP_BAND as f64;
        // face-boundary: a blend across the midplane, between the two faces' looks.
        let over = self.eye[1] - dwell_world::MIDPLANE_M;
        let t = (over / band * 0.5 + 0.5).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
    /// Steps the eye's adaptation to the face it is on to `now_ms` (once a frame): the exposure and
    /// the scene's saturation ease across the midplane instead of switching (docs/DAY_NIGHT.md §13).
    fn adapt_eye(&mut self, now_ms: f64) {
        let dt = self.adapt_ms.map_or(0.0, |last| (now_ms - last) / 1000.0);
        self.adapt_ms = Some(now_ms);
        self.adapted_a = self.adapt.step(self.viewer_weight_a(), dt);
    }
    /// The plants' wind scale (block data `wind`): 1 by default, 0 keeps them still (low effects).
    /// Draws the cutout meshes or not (dev tools: `__dwell.plants`, measuring what they cost).
    /// Whether chunks skip their faces turned away from the camera (`Part::Facing`; off to compare).
    pub fn set_facing_cull(&mut self, on: bool) {
        self.facing_cull = on;
    }
    pub fn set_cutout_shown(&mut self, shown: bool) {
        self.cutout_shown = shown;
    }
    pub fn set_plant_wind(&mut self, scale: f64) {
        self.plant_wind = if scale.is_finite() {
            scale.clamp(0.0, 4.0)
        } else {
            1.0
        };
    }
    /// The adapter the frames draw on (its kind: a CPU adapter draws the cheapest tiers,
    /// `clouds_for` and its neighbours).
    pub fn set_adapter(&mut self, device_type: wgpu::DeviceType) {
        if flames_animated(device_type) != flames_animated(self.adapter) {
            self.flames = flames::FlameRenderer::new(
                &self.device,
                &self.frame_bindings.layout,
                self.samples,
                flames_animated(device_type),
            );
        }
        self.adapter = device_type;
        self.apply_size();
    }
    pub fn adapter(&self) -> wgpu::DeviceType {
        self.adapter
    }
    /// The moon's far-body maps from a world's bake (MOON_WORLD.md §5): written in place, the
    /// adapter's tier choosing whether its normals go too (`moon_normals_for`).
    pub fn set_moon(&mut self, bake: &dwell_worldgen::grids::FarBake) {
        let words = moon::pack(
            bake,
            moon_normals_for(self.adapter),
            dwell_look::daynight::DAY_NIGHT.moon.relief,
        );
        if !self.frame_bindings.moon.write(&self.queue, &words) {
            debug_assert!(
                false,
                "the moon bake ({}²) is bigger than its buffer",
                bake.size
            );
        }
    }
    /// The sun world's far-body maps (docs/proposals/SUN_WORLD.md S-3): its face A's albedo shading the sky's
    /// sun disc, written after the moon's in the same buffer.
    pub fn set_sun(&mut self, bake: &dwell_worldgen::grids::FarBake) {
        let words = moon::pack(bake, false, 1.0);
        if !self.frame_bindings.moon.write_sun(&self.queue, &words) {
            debug_assert!(
                false,
                "the sun bake ({}²) is bigger than its room",
                bake.size
            );
        }
    }
    /// The Anti-aliasing setting's FXAA post pass and the Anisotropic filtering setting
    /// (shared/render/antialias.json), live; the sample count is the renderer's (`with_samples`).
    pub fn set_antialias(&mut self, fxaa: bool, anisotropy: u16) {
        self.fxaa = fxaa;
        self.anisotropy = anisotropy;
    }
    /// The atlas's anisotropy this adapter draws (`anisotropy_for`).
    pub fn anisotropy(&self) -> u16 {
        anisotropy_for(self.adapter, self.anisotropy)
    }
    /// Whether this adapter runs the FXAA pass (`fxaa_for`).
    pub fn fxaa(&self) -> bool {
        fxaa_for(self.adapter, self.fxaa)
    }
    /// The scene's samples per pixel (1 or 4).
    pub fn samples(&self) -> u32 {
        self.samples
    }
    /// The Clouds setting (Off, Low, High).
    pub fn set_clouds(&mut self, quality: CloudQuality) {
        self.clouds = quality;
    }
    /// The volumetric clouds' tier this frame draws (`clouds_for`, then the data's `tiers`); none
    /// for the 2D deck or no clouds.
    fn cloud_tier(&self) -> Option<dwell_look::clouds::VolumeTier> {
        Some(self.clouds_now().volume(&CLOUDS))
            .filter(|t| t.steps > 0)
            .map(|t| t.at(self.cloud_near.get()))
    }
    /// The Clouds setting this frame draws (`clouds_for`): the 2D deck (Low) while a volume tier's
    /// shape noise is still baking (docs/CLOUDS.md §9.4); none off home (the day's `clouds_shown`:
    /// home's deck isn't the moon's sky, MOON_WORLD.md §7.3).
    fn clouds_now(&self) -> CloudQuality {
        if !self.day.clouds_shown {
            return CloudQuality::Off;
        }
        let q = clouds_for(self.adapter, self.clouds);
        if q.volume(&CLOUDS).steps > 0 && !self.cloud_noise.ready() {
            CloudQuality::Low
        } else {
            q
        }
    }
    /// Whether the clouds' shape noise is wanted and not yet asked for: the game then bakes it in
    /// its job workers ([`Self::cloud_noise_slab`]). Asking marks it asked.
    pub fn take_cloud_noise_request(&mut self) -> bool {
        let wanted = clouds_for(self.adapter, self.clouds).volume(&CLOUDS).steps > 0;
        wanted && !std::mem::replace(&mut self.cloud_noise.requested, true)
    }
    /// A baked slab of the clouds' shape noise (`detail`: the detail texture, else the base; slices
    /// `z0..`) into its texture; the volume draws once both are whole.
    pub fn cloud_noise_slab(&mut self, detail: bool, z0: u32, texels: &[u8]) {
        self.cloud_noise.write(&self.queue, detail, z0, texels);
    }
    /// The weather field's next map to bake (docs/CLOUDS.md §11), when a volume tier draws and one
    /// is due (`weather_field::due`); asking marks one out.
    pub fn take_cloud_weather_request(&mut self) -> Option<dwell_look::weather_field::MapAt> {
        if clouds_for(self.adapter, self.clouds).volume(&CLOUDS).steps == 0 {
            return None;
        }
        let n = &mut self.cloud_noise;
        let next = dwell_look::weather_field::due(
            &CLOUDS,
            n.weather_at,
            n.weather_pending,
            self.face.is_b(),
            [self.eye[0], self.eye[2]],
            self.cloud_seconds,
        )?;
        n.weather_pending = true;
        Some(next)
    }
    /// A baked weather map (`None`: the bake failed; the next is asked for at once).
    pub fn cloud_weather_map(&mut self, map: Option<(dwell_look::weather_field::MapAt, &[u8])>) {
        let n = &mut self.cloud_noise;
        n.weather_pending = false;
        if let Some((at, texels)) = map {
            n.write_weather(&self.queue, texels);
            n.weather_at = Some(at);
        }
    }
    /// The clouds pass's uniform (`CloudPrev`) for this frame's camera `view` (right, up, forward,
    /// tangents) and eye, and the tier's history blend: the last frame's camera, the share of the
    /// new frame (1 with no history: the first frame, new buffers, a jump), the frame index and how
    /// far the eye moved. Remembers this frame's for the next.
    fn cloud_prev_uniform(&self, view: [[f32; 4]; 4], blend: f64) -> [[f32; 4]; 5] {
        let eye = self.eye;
        let prev = self.cloud_prev.replace(Some((view, eye)));
        let n = self.cloud_frames.get().wrapping_add(1);
        self.cloud_frames.set(n);
        let mut block = cloud_prev_block(prev, view, eye, blend, n);
        // The pass's divisor: the scene span's footprint per texel (cloud_scene_span).
        block[4][3] = self.cloud_tier().map_or(1, |t| t.divisor) as f32;
        // The view's opacity override (0: the data's; `?cloudExtinction=`).
        block[3][2] = self.cloud_extinction as f32;
        block
    }
    /// The Model detail setting (ADR 0070 §10): every skinned model at `level`
    /// (`dwell_models::DETAIL_LEVELS`).
    pub fn set_model_detail(&mut self, level: usize) {
        self.characters
            .set_model_detail(&self.device, &self.queue, level);
    }
    /// Your first-person arms from the rigid parts instead of the player model (`?fparms=rigid`, a
    /// dev switch; docs/CHARACTERS.md §11.10).
    pub fn set_rigid_arms(&mut self, rigid: bool) {
        self.characters.rigid_arms = rigid;
    }
    /// The Light shafts setting (Off, Low, High; ADR 0064).
    pub fn set_shafts(&mut self, quality: ShaftQuality) {
        self.shafts = quality;
    }
    /// The light shafts' tier this frame draws (`shafts_for`).
    fn shaft_tier(&self) -> Option<ShaftTier> {
        shafts_for(self.adapter, self.shafts).tier()
    }
    /// The Bloom setting (Off, Low, High; WORK_QUEUE item 19).
    pub fn set_bloom(&mut self, quality: dwell_look::bloom::BloomQuality) {
        self.bloom = quality;
    }
    /// Bloom's tier this frame draws (`bloom::bloom_for`: none on a CPU adapter or a phone).
    fn bloom_tier(&self) -> Option<dwell_look::bloom::BloomTier> {
        bloom::bloom_for(self.adapter, self.phone, self.bloom).tier()
    }
    /// The Ambient occlusion setting (Off, Low, High) and its strength (× the data's; docs/SSAO.md).
    pub fn set_ssao(&mut self, quality: dwell_look::ssao::SsaoQuality, strength: f64) {
        self.ssao = quality;
        self.ssao_strength = strength.clamp(0.0, 4.0);
    }
    /// The ambient occlusion's look (`weak`, `normal`, `strong`; owner, 2026-11-15).
    pub fn set_ssao_level(&mut self, name: &str) {
        self.ssao_level = dwell_look::ssao::level(name);
    }
    /// The ambient occlusion's tier this frame draws (`ssao::ssao_for`: none on a CPU adapter or a
    /// phone, nor at strength 0).
    fn ssao_tier(&self) -> Option<dwell_look::ssao::SsaoTier> {
        ssao::ssao_for(self.adapter, self.phone, self.ssao)
            .tier()
            .filter(|_| self.ssao_strength > 0.0)
    }
    /// The eye this frame is drawn from (world m).
    pub fn eye_position(&self) -> [f64; 3] {
        self.eye
    }
    /// The clouds' coverage, 0 (clear) to 1 (overcast): the data's by default; a weather system's
    /// to set.
    /// The deck's coverage now: the storms' over the eye, unless set by hand.
    fn coverage_now(&self) -> f64 {
        match self.storm_cover {
            Some(c) if !self.cover_by_hand => c,
            _ => self.cloud_coverage,
        }
    }

    pub fn set_cloud_coverage(&mut self, coverage: f64) {
        self.cover_by_hand = true;
        self.cloud_coverage = coverage.clamp(0.0, 1.0);
    }
    /// The world's radius (m; its size's, at the join): where the clouds and the limb stop.
    pub fn set_world_radius(&mut self, radius_m: f64) {
        self.world_radius_m = radius_m.max(1.0);
    }
    /// The view ray's cloud opacity (per m at density 1) over the data's `volume.extinction`, for
    /// an A/B of how much a cloud hides the ones behind it (`?cloudExtinction=`; 0 or less: the
    /// data's). The light's path keeps `volume.lightExtinction` whatever this is.
    pub fn set_cloud_extinction(&mut self, extinction: f64) {
        self.cloud_extinction = if extinction.is_finite() {
            extinction.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    /// The clouds' clock (s): world time where there is one, so clients roughly agree.
    pub fn set_cloud_time(&mut self, seconds: f64) {
        self.cloud_seconds = seconds;
    }
    /// The fluid whose drawn surface the eye is under (`dwell_world::fluid::eye_fluid`), or none:
    /// written to the frame uniform, where the composite fogs by it (the W4 stub).
    pub fn set_eye_fluid(&mut self, eye_fluid: Option<EyeFluid>) {
        self.eye_fluid = eye_fluid;
    }
    /// The tree being chopped leans toward its notch (crate::chop `TreeLean`): the terrain's
    /// vertices above its hinge turn with it (shaders.rs `tree_lean`).
    /// The world's growth day: the far trees' impostors drawn at the stage their trees have grown
    /// to (BUGS.md #197).
    pub fn set_growth_day(&mut self, day: f64) {
        let day = day * self.growth_speed;
        if let Some(i) = self.impostors.as_mut() {
            i.set_day(day);
        }
    }

    /// The dev `?growth=N` time-lapse (the local server's trees grow N times as fast): the far
    /// trees' growth day runs as fast.
    pub fn set_growth_speed(&mut self, speed: f64) {
        self.growth_speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            1.0
        };
    }

    /// A block shakes (door, ladder, dynamite hit): its faces scaled out on x and z.
    pub fn set_block_shake(&mut self, shake: Option<BlockShake>) {
        self.block_shake = shake;
    }

    pub fn set_tree_lean(&mut self, lean: Option<crate::chop::TreeLean>) {
        self.tree_lean = lean;
    }
    /// The water quality setting (the settings menu; WATER_RENDERING.md §4).
    pub fn set_water_quality(&mut self, quality: WaterQuality) {
        self.water_quality = quality;
    }
    /// Whether this device is a phone: its reflections draw the phone's tiers (dwell-look
    /// `phone_tiers`, `shared/look/reflections.json` `phone`).
    pub fn set_phone(&mut self, phone: bool) {
        self.phone = phone;
        self.terrain.stage_budget = streaming::StreamingBudgets::get().upload_bytes(phone);
    }
    /// Whether this adapter draws the LOD colour map (not a CPU adapter: the cheapest tier of
    /// everything there).
    pub fn lod_map_supported(&self) -> bool {
        self.adapter != wgpu::DeviceType::Cpu
    }
    /// GPU bytes of the LOD colour map.
    pub fn lod_map_bytes(&self) -> u64 {
        self.color_map.bytes()
    }
    /// The Shadows setting (the settings menu; docs/DAY_NIGHT.md §10).
    pub fn set_shadow_quality(&mut self, quality: ShadowQuality) {
        self.shadow_quality = quality;
    }
    /// The shadows this adapter draws: the setting's, Low at most on a CPU adapter.
    pub fn shadows(&self) -> ShadowQuality {
        shadows::shadows_for(self.adapter, self.shadow_quality)
    }
    /// The maps the setting draws with, made again (with the frame groups that bind them) when
    /// their size or layers change.
    fn ensure_shadow_maps(&mut self) {
        let size = shadows::maps_size(SHADOWS.tier(self.shadows()));
        let lod_tier = self.lod_tier();
        let lod_size = lod_shadows::maps_size(lod_tier.as_ref());
        let torch_tier = self.torch_tier();
        let atlas = self.pixel_preset().map(|p| p.atlas);
        if self.shadow_maps.size == size
            && self.lod_maps.size == lod_size
            && self.lod_map_full == (self.color_map.size > 1)
            && self.point_maps.tier == torch_tier
            && self.groups_atlas == atlas
            && self.groups_anisotropy == self.anisotropy()
        {
            return;
        }
        if self.point_maps.tier != torch_tier {
            self.point_maps = self.frame_bindings.point_maps(&self.device, torch_tier);
            // New maps hold nothing: each light's are drawn again.
            self.torch_cache.clear();
        }
        if self.shadow_maps.size != size {
            self.shadow_maps = self.frame_bindings.shadow_maps(&self.device, size);
            // New maps hold nothing: every cascade is drawn next frame.
            self.shadow_cache.clear();
        }
        if self.lod_maps.size != lod_size {
            self.lod_maps = self
                .frame_bindings
                .lod_maps(&self.device, lod_tier.as_ref());
            // New heightmaps hold nothing: none is shown until its first fill is whole.
            self.lod_schedule = lod_shadows::Schedule::new(lod_tier.map_or(1, |t| t.levels));
        }
        let anisotropy = self.anisotropy();
        if self.groups_anisotropy != anisotropy {
            self.frame_bindings.sampler = self
                .device
                .create_sampler(&atlas_sampler_descriptor(anisotropy));
            self.groups_anisotropy = anisotropy;
        }
        self.frame_groups = self.frame_bindings.groups(
            &self.device,
            &self.frame_buffers,
            &self.water_tiles,
            &self.shadow_maps,
            &self.lod_maps,
            &self.point_maps,
            &self.color_map,
            atlas,
        );
        self.groups_atlas = atlas;
        self.lod_map_full = self.color_map.size > 1;
    }
    /// The Torch shadows setting (docs/LIGHTS.md §4): Off, Low or High; none on a CPU adapter.
    pub fn set_torch_shadows(&mut self, quality: ShadowQuality) {
        self.torch_shadow_quality = quality;
    }
    /// The torch shadows this adapter draws (none on a CPU adapter).
    pub fn torch_shadows(&self) -> ShadowQuality {
        point_shadows::torch_shadows_for(self.adapter, self.torch_shadow_quality)
    }
    fn torch_tier(&self) -> Option<dwell_look::lights::TorchShadowTier> {
        dwell_look::lights::LIGHTS
            .shadows
            .tier(self.torch_shadows())
    }
    /// The placed light sources near the eye this frame (the game's, from
    /// `VoxelWorld::light_sources_near`): drawn as shadowed dynamic lights with Torch shadows on.
    pub fn set_placed_lights(&mut self, lights: Vec<lights::PlacedLight>) {
        self.placed_lights = lights;
    }
    /// The hulls' dry air near the eye this frame (docs/CANNONS.md §12 H3), nearest first.
    pub fn set_dry_hulls(&mut self, hulls: Vec<DryHull>) {
        self.dry_hulls = hulls;
    }
    /// The distant shadows this adapter draws (lod_shadows.rs): the Shadows setting's tier, none on
    /// a CPU adapter or with `?lodshadows=off`.
    fn lod_tier(&self) -> Option<dwell_look::lod_shadows::LodShadowTier> {
        if self.lod_shadows_off {
            return None;
        }
        LOD_SHADOWS
            .tier(lod_shadows::lod_shadows_for(
                self.adapter,
                self.shadows(),
                self.distant_shadows,
            ))
            .copied()
    }
    /// The dev switches in the page's query for the distant shadows: `?lodshadows=off` turns
    /// them off (the bench's `lod-shadows-off`, for their cost).
    pub fn set_lod_shadows_query(&mut self, search: &str) {
        self.lod_shadows_off = search
            .trim_start_matches('?')
            .split('&')
            .any(|kv| kv == "lodshadows=off");
    }

    /// Builds the next few of the pipelines a frame draws (bug #71, pipeline.rs); whether all are
    /// built. Called once a frame before drawing; a frame is drawn only once it is done.
    pub fn warm_pipelines(&mut self) -> bool {
        self.warmup.step(&self.queue, self.warm_set())
    }

    /// The pipelines the warm-up builds, in the order a frame needs them: the scene's, the
    /// composite and the wind's, then the passes the chosen tiers draw (shadows, distant shadows,
    /// clouds, light shafts). A tier that is off is left out: its pipelines are made if it is
    /// switched on, on first use.
    fn warm_set(&self) -> Vec<&pipeline::Lazy> {
        let mut set: Vec<&pipeline::Lazy> = Vec::new();
        let mut scene: Vec<_> = self.pipelines.iter().collect();
        scene.sort_by_key(|(k, _)| **k);
        set.extend(scene.into_iter().map(|(_, p)| p));
        set.push(&self.water_scene_pipeline);
        set.extend([&self.heightfield.blended, &self.heightfield.scene]);
        set.extend(self.characters.pipelines());
        set.extend(self.flames.pipelines());
        set.extend([
            &self.composite_pipeline,
            &self.finished_pipeline,
            &self.motion_pipeline,
        ]);
        if self.shadows() != ShadowQuality::Off {
            let mut casters: Vec<_> = self.shadow_pipelines.iter().collect();
            casters.sort_by_key(|(k, _)| **k);
            set.extend(casters.into_iter().map(|(_, p)| p));
            if !self.lod_shadows_off {
                let mut heights: Vec<_> = self.height_pipelines.iter().collect();
                heights.sort_by_key(|(k, _)| **k);
                set.extend(heights.into_iter().map(|(_, p)| p));
            }
        }
        if self.cloud_tier().is_some() {
            set.push(&self.clouds_pipeline);
            set.push(&self.cloud_resolve_pipeline);
        }
        if self.shaft_tier().is_some() {
            set.push(&self.shafts_pipeline);
        }
        if self.bloom_tier().is_some() {
            set.extend(self.bloom_pipelines.all());
        }
        if self.ssao_tier().is_some() {
            set.extend(self.ssao_pipelines.all());
        }
        set
    }

    /// Whether a frame may be drawn at `now_ms` (pacing.rs): not while `pacing::MAX_IN_FLIGHT`
    /// frames are still on the GPU.
    pub fn ready_to_draw(&mut self, now_ms: f64) -> bool {
        crate::telemetry::add("pacing.in_flight", f64::from(self.pacer.in_flight()));
        self.pacer.ready(now_ms)
    }
    /// The water's cost-isolation switches (a dev tool: `water::debug_mask`).
    /// What of the water's flow to show (flow.rs `FLOW_RIPPLES`, `FLOW_FOAM`; the Water flow
    /// settings). The flow itself comes from the game (`Scene::set_water_flow`).
    pub fn set_flow_switches(&mut self, switches: u32) {
        self.flow_switches = switches;
    }

    pub fn set_water_debug(&mut self, mask: u32) {
        self.water_debug = mask;
    }
    /// Debug water on (the normal water hidden, the debug boxes drawn) or off (docs/WATER_DEBUG.md).
    pub fn set_water_debug_view(&mut self, on: bool) {
        self.water_debug_view = on;
        if !on {
            self.water_debug_mesh = None;
        }
    }
    /// Debug water's latest view from the server, or none.
    pub fn set_water_debug_boxes(&mut self, v: Option<&dwell_protocol::WaterDebug>) {
        self.water_debug_mesh = v.filter(|_| self.water_debug_view).and_then(|v| {
            let f = if v.face_b { FaceFrame::B } else { FaceFrame::A };
            let y = v.boxes.first().map_or(0.0, |b| f64::from(b.floor));
            let origin = f.point([f64::from(v.x0), y, f64::from(v.z0)]);
            let m = water_debug::debug_mesh(v, origin);
            (!m.indices.is_empty()).then(|| {
                (
                    GpuMesh::tris(&self.arena, &m.positions, &m.colours, &m.indices),
                    origin,
                )
            })
        });
    }
    /// Forces the GPU heightfield on or off (`?heightfield=`), or back to the tier's (`None`).
    /// Chunks meshed from then on follow it; set it before the world streams in.
    pub fn set_heightfield_override(&mut self, on: Option<bool>) {
        self.heightfield_override = on;
    }
    /// Forces the leaf cards on or off (`?cards=`), or back to the tier's (`None`). Chunks meshed
    /// from then on follow it; set it before the world streams in.
    pub fn set_cards_override(&mut self, on: Option<bool>) {
        self.cards_override = on;
    }
    /// Graphics → Tall grass (0–1, the share of cross plants meshed) and Far trees (the LOD
    /// sections' trees): chunks and sections meshed from then on follow them.
    pub fn set_terrain_detail(&mut self, tall_grass: f64, far_trees: bool) {
        self.plant_percent = plant_percent_of(tall_grass);
        self.far_trees = far_trees;
    }
    /// `?impostors=0|1`: 0 draws the far trees as the LOD sections' tree cells (as before).
    pub fn set_impostors_override(&mut self, on: Option<bool>) {
        self.impostors_override = on;
    }
    /// The impostors' debug view (`__dwell.impostorDebug`, BUGS.md #106): 0 off, 1 the quads
    /// solid, 2 the silhouettes solid, 3 the albedo unlit; `shade` (ambient, albedo) overrides
    /// `leafShade` for tuning when given.
    pub fn set_impostor_debug(&mut self, mode: u32, shade: Option<[f32; 2]>) {
        if let Some(i) = &mut self.impostors {
            i.debug = mode;
            if let Some(s) = shade {
                i.leaf_shade = s;
            }
        }
    }
    /// The far trees' hand-over now (`impostors.json` `far.tiers` by the Far trees setting):
    /// `None` when the far trees are the LOD sections' (`?impostors=0`).
    fn far_tier(&self) -> Option<dwell_worldgen::impostor::Far> {
        if self.impostors_override == Some(false) {
            return None;
        }
        let c = dwell_worldgen::impostor::Config::get();
        c.far(if self.far_trees { "on" } else { "off" })
    }
    /// The hand-over the frame draws with (BUGS.md #106, `impostors::drawn`): the tier's only once
    /// the impostors are ready about the eye (the atlas baked, the area's instances in); else
    /// `None`: the near crowns draw to the full-detail distance and the LOD sections keep trees.
    fn far_drawn(&self) -> Option<dwell_worldgen::impostor::Far> {
        let i = self.impostors.as_ref()?;
        impostors::drawn(i.far, i.ready(self.face, self.eye))
    }
    /// The frame uniform's `far_trees` (shaders.rs `tree_near_share`, render/tree_fade.rs): the
    /// eye from the tree map's corner, the leaves' reach, 1 once the impostors draw; zeros (the
    /// near trees' leaves to the full-detail distance) before.
    fn far_uniform(&self) -> [f32; 4] {
        match (self.far_drawn(), &self.impostors) {
            (Some(f), Some(i)) if f.impostor => i.fades.uniform(&f, self.face, self.eye),
            _ => [0.0; 4],
        }
    }
    /// This frame's tree states (render/tree_fade.rs) at `now` (s), and the GPU's map when they
    /// changed. A tree is its real leaves only where its chunk's mesh is held and drawn
    /// (`chunk_fade`; BUGS.md #172), its impostor until then.
    fn update_tree_fades(&mut self, now: f64, chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>) {
        let Some(far) = self.far_drawn() else {
            return;
        };
        let (face, eye) = (self.face, self.eye);
        let chunks = &self.terrain.chunks;
        let drawn = |t: &tree_fade::Tree| {
            let c = tree_fade::ground_chunk(face, t);
            chunks.contains_key(&c) && chunk_fade(c).is_some()
        };
        if let Some(i) = self.impostors.as_mut()
            && i.update_fades(now, face, eye, &far, drawn)
        {
            self.frame_bindings
                .tree_fade
                .write(&self.queue, &i.fades.texels);
        }
    }
    /// Leaves the far trees' impostors out of the frame (true) or draws them again (BUGS.md #255:
    /// a tree drawn under its billboard is hidden by it).
    pub fn set_impostors_hidden(&mut self, hidden: bool) {
        self.impostors_hidden = hidden;
    }
    /// The trees within `radius` m of the eye and what of each draws (`__dwell.treeReport`; owner,
    /// 2026-12-03, BUGS.md #255: "create tooling to test when a given tree or its billboard or both
    /// are present at a given distance"), JSON: the far tier's `inM`, `outM`, `toM` and whether
    /// the impostors draw, then per tree (nearest first) its foot, crown and switch distances, near
    /// share, whether its impostor draws (impostors on, its layer baked, its share under 1, within
    /// `toM`), whether its chunk's mesh is in (its real trunk and leaves can draw), how many of its
    /// box's columns it owns, another tree owns or none owns, and `both`: its impostor draws while
    /// its real leaves can (its share over 0 in its own columns, columns none owns within `inM`,
    /// or columns another tree owns while that tree is near: `columns.otherNear`).
    pub fn tree_report(&self, radius: f64) -> String {
        let now = crate::telemetry::now_ms() / 1000.0;
        let Some(far) = self.far_drawn() else {
            return serde_json::json!({ "impostors": false, "trees": [] }).to_string();
        };
        let Some(i) = self.impostors.as_ref() else {
            return serde_json::json!({ "impostors": false, "trees": [] }).to_string();
        };
        let (face, eye) = (self.face, self.eye);
        let rows = i.fades.report(now, face, eye, &far, radius);
        let trees: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                let t = tree_fade::Tree {
                    key: r.key,
                    foot: r.foot,
                    centre_y: 0.0,
                    columns: [0; 4],
                    rows: [0; 2],
                    baked: r.baked,
                };
                let chunk = tree_fade::ground_chunk(face, &t);
                let meshed = self.terrain.chunks.contains_key(&chunk);
                // its trunk's and leaves' runs in the chunks round its foot carry its anchor (the
                // mesher tagged them: they follow its state; untagged, a chunk's logs always draw)
                let tagged = |leaves: bool| {
                    (-1..=1)
                        .flat_map(|dx| {
                            (-1..=2).flat_map(move |dy| (-1..=1).map(move |dz| (dx, dy, dz)))
                        })
                        .filter_map(|(dx, dy, dz)| {
                            self.terrain.chunks.get(&ChunkCoord::new(
                                chunk.x + dx,
                                chunk.y + dy,
                                chunk.z + dz,
                            ))
                        })
                        .any(|c| {
                            let runs = if leaves { &c.tree_leaves } else { &c.tree_logs };
                            runs.iter().any(|(set, _)| set.contains(&r.key))
                        })
                };
                let (logs_tagged, leaves_tagged) = (tagged(false), tagged(true));
                let sample: Vec<[i32; 3]> = self
                    .terrain
                    .chunks
                    .get(&chunk)
                    .map(|c| {
                        c.tree_logs
                            .iter()
                            .chain(&c.tree_leaves)
                            .flat_map(|(set, _)| set.iter().copied())
                            .take(3)
                            .collect()
                    })
                    .unwrap_or_default();
                let within = far.to <= 0.0 || r.crown_m <= far.to;
                let share = if r.share.is_nan() { 0.0 } else { r.share };
                let impostor = r.baked && share < 1.0 && within;
                let real_own = meshed && share > 0.0 && r.owned_texels > 0;
                let real_unowned = meshed && r.unowned_texels > 0 && r.crown_m < far.in_m;
                let real_other = meshed && r.other_near_texels > 0;
                serde_json::json!({
                    "foot": r.foot,
                    "crownM": r.crown_m,
                    "switchM": r.switch_m,
                    "share": r.share,
                    "impostor": impostor,
                    "meshed": meshed,
                    "logsTagged": logs_tagged,
                    "leavesTagged": leaves_tagged,
                    "key": r.key,
                    "chunkTags": sample,
                    "columns": {
                        "own": r.owned_texels,
                        "other": r.other_texels,
                        "otherNear": r.other_near_texels,
                        "none": r.unowned_texels,
                    },
                    "real": real_own || real_unowned,
                    "both": impostor && (real_own || real_unowned || real_other),
                })
            })
            .collect();
        let chunks = self.terrain.chunks.len();
        let tagged_chunks = self
            .terrain
            .chunks
            .values()
            .filter(|c| !c.tree_logs.is_empty() || !c.tree_leaves.is_empty())
            .count();
        serde_json::json!({
            "impostors": true,
            "chunks": chunks,
            "taggedChunks": tagged_chunks,
            "inM": far.in_m,
            "outM": far.out_m,
            "toM": far.to,
            "fadeS": far.fade_s,
            "trees": trees,
        })
        .to_string()
    }
    /// What the far trees' impostors hold now (`__dwell.impostors()`).
    pub fn impostor_status(&self) -> impostors::Status {
        let ready = self.far_drawn().is_some();
        self.impostors
            .as_ref()
            .map_or_else(impostors::Status::default, |i| i.status(ready))
    }
    /// The far trees' impostors when they draw, made on first use (the atlas at this device's
    /// tier: phone, CPU adapter or desktop texels).
    fn impostors_mut(&mut self) -> Option<&mut impostors::Impostors> {
        let far = self.far_tier().filter(|f| f.impostor);
        if far.is_none() {
            if let Some(i) = &mut self.impostors {
                i.far = None;
            }
            return None;
        }
        if self.impostors.is_none() {
            let tier = impostors::tier_for(is_cpu(self.adapter), self.phone);
            self.impostors = Some(impostors::Impostors::new(
                &self.device,
                &self.impostor_parts.0,
                &self.impostor_parts.1,
                &self.draw_layout,
                self.samples,
                tier,
            ));
        }
        let i = self.impostors.as_mut()?;
        i.far = far;
        Some(i)
    }
    /// Graphics → Distant shadows: the distant terrain's sun shadows (`lod_shadows_for`), at
    /// the Shadows setting's tier when on.
    pub fn set_distant_shadows(&mut self, on: bool) {
        self.distant_shadows = on;
    }
    /// The water this adapter draws: the setting's, Low on a CPU adapter (`water_for`).
    fn water(&self) -> WaterQuality {
        water_for(self.adapter, self.water_quality)
    }
    pub fn set_exposure(&mut self, exposure: f64) {
        self.exposure = sanitize_exposure(Some(exposure));
    }
    /// Outlines the targeted block: its cell's minimum corner and the box in the cell (min, max),
    /// or none.
    pub fn set_block_outline(&mut self, cell: Option<V3>, bounds: ([f32; 3], [f32; 3])) {
        self.outline_quat = IDENTITY_QUAT;
        self.outline = cell;
        if cell.is_some() && bounds != self.outline_box {
            self.outline_box = bounds;
            self.outline_mesh = Self::outline_lines(&self.arena, bounds);
        }
    }

    /// Outlines a cell of a moving body (docs/BUILT_BODIES.md §4): the box about `origin`, turned by
    /// `rotation` about it.
    pub fn set_block_outline_turned(
        &mut self,
        origin: Option<V3>,
        bounds: ([f32; 3], [f32; 3]),
        rotation: [f32; 4],
    ) {
        self.set_block_outline(origin, bounds);
        self.outline_quat = rotation;
    }

    /// The outline's twelve edges about a box in the cell, slightly enlarged (2 mm each side).
    fn outline_lines(arena: &ArenaRef, (lo, hi): ([f32; 3], [f32; 3])) -> GpuMesh {
        let edges = geometry::box_edges_about(lo.map(|v| v - 0.002), hi.map(|v| v + 0.002));
        GpuMesh::lines(
            arena,
            &edges
                .iter()
                .map(|p| (*p, [1.0, 1.0, 1.0]))
                .collect::<Vec<_>>(),
        )
    }
    /// The region tools' boxes (§6.5), outlined over the terrain.
    pub fn set_region_boxes(&mut self, boxes: &[RegionBox]) {
        if self.region_boxes.len() == boxes.len()
            && self
                .region_boxes
                .iter()
                .zip(boxes)
                .all(|((a, _), b)| a == b)
        {
            return;
        }
        self.region_boxes = boxes
            .iter()
            .map(|b| {
                let c = hex(b.color).map(|v| v as f32);
                let size = b.size.map(|s| s as f32);
                let pts: Vec<([f32; 3], [f32; 3])> = geometry::box_edges()
                    .into_iter()
                    .map(|p| (std::array::from_fn(|k| p[k] / 1.004 * size[k]), c))
                    .collect();
                (*b, GpuMesh::lines(&self.arena, &pts))
            })
            .collect();
    }
    /// The brush tool's preview (BRUSHES.md §3): the ghost of the cells a stroke would change and
    /// its lines, over the terrain, or none. Uploaded only when its version changes.
    pub fn set_brush_outline(&mut self, outline: Option<&BrushOutline>) {
        if self.brush.as_ref().map(|b| b.version) == outline.map(|o| o.version) {
            return;
        }
        self.brush = outline.map(|o| {
            let c = hex(BRUSH_COLOR).map(|v| v as f32);
            let pts: Vec<([f32; 3], [f32; 3])> = o
                .segments
                .iter()
                .flat_map(|&(a, b)| [(a, c), (b, c)])
                .collect();
            BrushDraw {
                version: o.version,
                origin: o.origin,
                lines: (!pts.is_empty()).then(|| GpuMesh::lines(&self.arena, &pts)),
                ghost: (!o.faces.is_empty()).then(|| GpuMesh::ghost(&self.arena, &o.faces)),
            }
        });
    }
    pub fn set_player(&mut self, id: u32, view: Option<PlayerView>) {
        match view {
            Some(v) => {
                self.players.insert(id, v);
            }
            None => {
                self.players.remove(&id);
            }
        }
    }
    /// Places the camera at `eye`, looking along yaw/pitch (degrees) for `face`; `roll` turns the
    /// view about its forward axis, rolling upright across the midplane.
    /// Your first-person arms this frame, or none (dead, zoomed, hidden).
    pub fn set_arms(&mut self, arms: Option<ArmsView>) {
        self.arms = arms;
    }
    /// Your own body this frame for the shadow maps only (docs/DAY_NIGHT.md §10: a shadow in
    /// first person), or none.
    pub fn set_own_shadow(&mut self, body: Option<PlayerView>) {
        self.own_shadow = body;
    }
    /// Your own body this frame, drawn in first person from the neck down (docs/CHARACTERS.md
    /// §5.1), or none.
    pub fn set_own_body(&mut self, body: Option<PlayerView>) {
        self.own_body = body;
    }
    /// The placed light sources' flames near the eye this frame (flames.rs `placed_flames`).
    pub fn set_placed_flames(&mut self, flames: Vec<flames::PlacedFlame>) {
        self.placed_flames = flames;
    }
    /// The portals near the eye whose motes draw this frame (flames.rs `portals_near`).
    pub fn set_portal_motes(&mut self, portals: Vec<flames::PortalMotes>) {
        self.portal_motes = portals;
    }
    /// The characters drawn last frame and their GPU bytes (telemetry, the bench).
    pub fn character_stats(&self) -> characters::CharacterStats {
        self.characters.stats
    }
    pub fn set_camera(
        &mut self,
        eye: V3,
        yaw_deg: f64,
        pitch_deg: f64,
        face: FaceFrame,
        roll: f64,
    ) {
        (self.eye, self.yaw, self.pitch, self.face, self.roll) =
            (eye, yaw_deg, pitch_deg, face, roll);
    }
    /// The frame's vertical FOV (degrees), as the game chose it for the speed boost and gave the
    /// LOD selection too; `None` draws with the screen's own (`vertical_fov`).
    pub fn set_fov(&mut self, fov_y_deg: Option<f64>) {
        self.fov = fov_y_deg;
    }
    /// The wind for this frame (the composite draws it).
    pub fn set_wind(&mut self, wind: WindView) {
        self.wind = wind;
    }
    /// The spyglass's magnification this frame (1 unzoomed; docs/SPYGLASS.md).
    pub fn set_magnification(&mut self, magnification: f64) {
        self.magnification = magnification;
    }
    /// The ink outline's mode by name (`shared/look/outline.json`; docs/ART_DIRECTION.md §7);
    /// `off` or an unknown name turns it off. True when a mode is on.
    pub fn set_outline(&mut self, name: &str) -> bool {
        self.ink_outline = OUTLINE.mode(name);
        self.ink_outline.is_some()
    }
    /// The ink outline's mode from the page's query (`?outline=<mode>`); none without it.
    pub fn set_outline_query(&mut self, search: &str) {
        self.ink_outline = dwell_look::outline::mode_from_query(&OUTLINE, search);
    }
    /// The ink outline's mode (its name), or none.
    pub fn outline(&self) -> Option<&'static str> {
        self.ink_outline.map(|m| m.name)
    }
    /// A world point in this frame's view (`camera::project`): [x, y] in −1..1 across the view
    /// (+y up) and its depth along the view (≤ 0 behind).
    pub fn project(&self, p: V3) -> V3 {
        let basis = aim(self.yaw, self.pitch, self.face, self.roll);
        let aspect = f64::from(self.canvas.0) / f64::from(self.canvas.1.max(1));
        let tan_y = (self.frame_fov().to_radians() / 2.0).tan();
        camera::project(&basis, self.eye, tan_y, aspect, p)
    }

    /// The camera's eye (world m) as last placed.
    pub fn eye(&self) -> V3 {
        self.eye
    }

    /// The vertical FOV this frame draws with.
    pub fn frame_fov(&self) -> f64 {
        // The pixel-art preview's picture has a margin past the rows it shows (the camera snap's
        // room) and a crop: the rows it shows keep the setting's FOV.
        let shown = self.pixel_grid.map_or(self.canvas, |g| {
            (g.rect[2] - g.rect[0], g.rect[3] - g.rect[1])
        });
        let aspect = f64::from(shown.0) / f64::from(shown.1.max(1));
        let fov = self.fov.unwrap_or_else(|| vertical_fov(aspect));
        match &self.pixel_grid {
            Some(g) => {
                let shown = f64::from(shown.1) / f64::from(g.scale);
                let k = f64::from(g.low.1) / shown;
                (2.0 * ((fov.to_radians() / 2.0).tan() * k).atan()).to_degrees()
            }
            None => fov,
        }
    }
    /// Debug line segments, or `None` to clear.
    pub fn set_debug_lines(&mut self, lines: Option<&[Line]>) {
        self.debug = lines.filter(|l| !l.is_empty()).map(|lines| {
            let pts: Vec<([f32; 3], [f32; 3])> = lines
                .iter()
                .flat_map(|l| {
                    let c = hex(l.color).map(|v| v as f32);
                    let rel = |p: V3| {
                        [
                            (p[0] - self.eye[0]) as f32,
                            (p[1] - self.eye[1]) as f32,
                            (p[2] - self.eye[2]) as f32,
                        ]
                    };
                    [(rel(l.from), c), (rel(l.to), c)]
                })
                .collect();
            GpuMesh::lines(&self.arena, &pts)
        });
    }
    /// Whether the adapter is a CPU (software) one, which draws the cheapest tier of everything.
    pub fn cpu_adapter(&self) -> bool {
        is_cpu(self.adapter)
    }
    pub fn stats(&self) -> RenderStats {
        let pixels = u64::from(self.size.0) * u64::from(self.size.1);
        let per_pixel = frame::bytes_per_pixel(self.samples, self.water().reads_scene());
        RenderStats {
            mesh_bytes: self.terrain.gpu_bytes(),
            screen_bytes: pixels
                * (per_pixel
                    + if self.finished.is_some() {
                        frame::FINISHED_BYTES
                    } else {
                        0
                    }),
            pixel_ratio: self.canvas_ratio,
            ..self.stats
        }
    }

    fn rel(&self, p: V3) -> [f32; 3] {
        [
            (p[0] - self.eye[0]) as f32,
            (p[1] - self.eye[1]) as f32,
            (p[2] - self.eye[2]) as f32,
        ]
    }

    fn frame_uniforms(&self, basis: &Basis, near: f64, far: f64) -> [f32; FRAME_FLOATS] {
        self.frame_uniforms_at(basis, near, far, self.frame_fov())
    }

    /// The frame uniforms with a vertical FOV of their own (the first-person arms').
    fn frame_uniforms_at(
        &self,
        basis: &Basis,
        near: f64,
        far: f64,
        fov: f64,
    ) -> [f32; FRAME_FLOATS] {
        let aspect = f64::from(self.size.0) / f64::from(self.size.1);
        let vp = mul(
            &perspective_reversed(fov, aspect, near, far),
            &view_matrix(basis),
        );
        let mut u = [0.0f32; FRAME_FLOATS];
        let mut i = 0;
        let mut put = |v: &[f32]| {
            u[i..i + v.len()].copy_from_slice(v);
            i += 4 * v.len().div_ceil(4);
        };
        for col in &vp {
            put(col);
        }
        // The pixel-art preview's edge stands in for the ink outline while it is on: one low-res
        // pixel, darkening the fill, on the near side only (`outline_cfg.z`).
        let pixel = self.pixel_preset();
        let edge = pixel.and_then(dwell_look::pixel_art::edge_mode);
        let mut ink = match (pixel, &edge) {
            (Some(_), e) => outline_uniforms(
                &dwell_look::pixel_art::EDGE_INK,
                e.as_ref(),
                self.pixel_ratio,
                self.magnification,
            ),
            (None, _) => outline_uniforms(
                &OUTLINE,
                self.ink_outline,
                self.pixel_ratio,
                self.magnification,
            ),
        };
        if edge.is_some() {
            ink[2][2] = 1.0;
        }
        for v in ink {
            put(&v);
        }
        for v in dwell_look::pixel_art::light_uniforms(pixel) {
            put(&v);
        }
        // The lines' drawing size and width (px; `line_vs`).
        put(&[
            self.size.0 as f32,
            self.size.1 as f32,
            line_width_px(self.pixel_ratio) as f32,
            0.0,
        ]);
        // The light shafts (ADR 0064; dwell-look `shaft_uniforms`).
        let (air, lit) = self.shaft_uniforms(basis, aspect, (fov.to_radians() / 2.0).tan());
        for v in air.iter().chain(lit.iter()) {
            put(v);
        }
        // The clouds' edge round the disc's axis (BUGS.md #101).
        let disc = cloud_disc(&CLOUDS, self.eye, self.world_radius_m);
        put(&disc);
        // The exposure follows the eye's adaptation; the fog is the air's the eye is in (the other
        // face's rides in the day block, for rays that cross the midplane: docs/DAY_NIGHT.md §13).
        let adapted = self.day.viewer(self.adapted_a);
        put(&[
            self.eye[1] as f32,
            self.face.sign_f32(),
            (self.exposure * adapted.exposure) as f32,
            self.day_in_air().fog_density(self.face) as f32,
        ]);
        // The water's scroll time, seconds of render time since the renderer started (the
        // render clock: frozen while the look is paused, render_clock.rs).
        let seconds = (crate::render_clock::now_ms() - self.start_ms) / 1000.0;
        put(&[
            fog_sigma(fog::active().distance_m) as f32,
            fog::active().height_m as f32,
            seconds as f32,
            self.plant_wind as f32,
        ]);
        let f3 = |v: [f64; 3]| [v[0] as f32, v[1] as f32, v[2] as f32];
        put(&f3(basis.right));
        put(&f3(basis.up));
        put(&f3(basis.forward()));
        let tan_y = (fov.to_radians() / 2.0).tan();
        put(&[
            (tan_y * aspect) as f32,
            tan_y as f32,
            self.eye[0].rem_euclid(WIND_PERIOD) as f32,
            self.eye[2].rem_euclid(WIND_PERIOD) as f32,
        ]);
        let mut clouds = cloud_uniforms(
            &CLOUDS,
            self.eye,
            self.face,
            self.cloud_seconds,
            self.clouds_now(),
            self.coverage_now(),
        );
        // No cloud to be in past the rim (BUGS.md #101).
        clouds[2][0] *= rim_cover(disc, [0.0, 0.0]) as f32;
        // Near or in the layer the tier's near steps (BUGS.md #90).
        if let Some(t) = self.cloud_tier() {
            clouds[2][3] = t.steps as f32 + t.light_steps as f32 / 8.0;
        }
        put(&clouds[0]);
        put(&clouds[1]);
        put(&clouds[2]);
        // The other face's deck, for the rays that cross into its air (docs/DAY_NIGHT.md §13).
        let other = cloud_uniforms(
            &CLOUDS,
            self.eye,
            self.face.other(),
            self.cloud_seconds,
            self.clouds_now(),
            self.coverage_now(),
        );
        put(&other[0]);
        put(&other[1]);
        put(&water_uniform(
            self.eye_fluid,
            self.eye[1],
            self.face,
            self.water(),
        ));
        for v in self.wind_uniforms(basis, aspect, tan_y) {
            put(&v);
        }
        // The eye's x and z wrapped for the water's detail (the composite's caustics under it).
        let [wx, wz] = water::wrapped_origin(self.eye);
        // z: the water's cost-isolation switches (`water::debug_mask`; 0 in play).
        // w: the flow's switches (flow.rs: carried ripples, foam streaks).
        put(&[wx, wz, self.water_debug as f32, self.flow_switches as f32]);
        // The water's reflections for its quality, under the Clouds setting (WATER_RENDERING.md §8).
        for v in reflection_uniforms(
            &REFLECTIONS,
            self.water().index(),
            self.clouds.octaves(&CLOUDS),
            self.clouds.self_shadow(&CLOUDS),
            self.phone,
        ) {
            put(&v);
        }
        for v in lean_uniforms(self.tree_lean, self.eye) {
            put(&v);
        }
        for v in shake_uniforms(self.block_shake, self.eye) {
            put(&v);
        }
        put(&self.far_uniform());
        for v in dry_hull_uniforms(&self.dry_hulls, self.eye) {
            put(&v);
        }
        put(&weather_ground_uniforms(
            self.weather_ground.as_ref(),
            self.eye,
            self.face,
        ));
        put(&rain_uniform(
            self.flames.precip.0,
            self.flames.precip.1,
            self.flames.animated,
        ));
        let pixel_angle = 2.0 * tan_y / f64::from(self.size.1.max(1));
        let mut day =
            self.day_in_air()
                .pack(self.face, self.adapted_a, self.day_seconds, pixel_angle);
        if !stars_for(self.adapter) {
            day[DAY_STARS] = 0.0;
        }
        put(&day);
        u
    }

    /// The light shafts' part of the frame block (`frame.shafts*`, `frame.torch_shafts`): the
    /// sun's or the moon's in the air, the sun's under the eye's fluid, and the nearest placed and
    /// held lights' (torches, lamps), by the tier this frame draws.
    fn shaft_uniforms(
        &self,
        basis: &Basis,
        aspect: f64,
        tan_y: f64,
    ) -> ([[f32; 4]; 4], [[f32; 4]; LIGHT_SHAFT_VEC4S]) {
        let under = self
            .eye_fluid
            .filter(|e| self.face.y(self.eye[1]) < self.face.y(e.surface_y))
            .and_then(|e| dwell_blocks::FLUIDS.get(usize::from(e.fluid)))
            .map(|f| dwell_look::shafts::fluid_shafts(f.name));
        let v = self.day.of(self.face);
        let lit = |c: [f64; 3]| {
            let m = c[0].max(c[1]).max(c[2]).max(1e-6);
            c.map(|x| x / m)
        };
        let srgb = |c: u32| {
            let [r, g, b] = [16, 8, 0].map(|s| f64::from((c >> s) & 0xff) / 255.0);
            lit([r, g, b])
        };
        let eye = self.eye;
        let lights: Vec<ShaftLight> = self
            .characters
            .held_lights()
            .iter()
            .map(|h| ShaftLight {
                pos: std::array::from_fn(|k| eye[k] + f64::from(h.rel[k])),
                color: srgb(h.source.color),
                light: h.source.name,
            })
            .chain(self.placed_lights.iter().map(|p| ShaftLight {
                pos: p.pos,
                color: srgb(p.source.color),
                light: p.source.name,
            }))
            .collect();
        let view = ShaftView {
            right: basis.right,
            up: basis.up,
            forward: basis.forward(),
            tan: [tan_y * aspect, tan_y],
            aspect,
            face: self.face,
            sun: self.day.sun,
            moon: self.day.moon,
            sun_color: lit(v.sun_disc),
            moon_color: lit(v.moon_light),
            under,
            eye,
            lights: &lights,
        };
        let tier = self.shaft_tier();
        // Under a fluid only its own shafts (a torch under water is left for later).
        let lit_u = if under.is_some() {
            [[0.0; 4]; LIGHT_SHAFT_VEC4S]
        } else {
            light_shaft_uniforms(tier, &view)
        };
        (shaft_uniforms(tier, &view), lit_u)
    }

    /// Whether this frame's shafts draw anything (the near pass's uniforms: weight and mode).
    fn shafts_drawn(&self) -> bool {
        let basis = aim(self.yaw, self.pitch, self.face, self.roll);
        let aspect = f64::from(self.size.0) / f64::from(self.size.1.max(1));
        let tan_y = (self.frame_fov().to_radians() / 2.0).tan();
        let (u, lit) = self.shaft_uniforms(&basis, aspect, tan_y);
        (u[0][2] > 0.0 && u[0][3] > 0.5) || lit[0][0] > 0.0
    }

    /// The wind's part of the frame block (`wind_*` in shaders.rs): the vanishing point of the
    /// travel in this frame's view, the intensity, and the look from the tunables (dwell-look's
    /// MOTION).
    fn wind_uniforms(&self, basis: &Basis, aspect: f64, tan_y: f64) -> [[f32; 4]; 6] {
        let w = &self.wind;
        let d = w.direction;
        let view_dir = [
            camera::dot(d, basis.right),
            camera::dot(d, basis.up),
            camera::dot(d, basis.forward()),
        ];
        let (point, sign) = vanishing_point(view_dir, tan_y * aspect, tan_y);
        let t = &MOTION.wind;
        let ratio = self.pixel_ratio.max(0.01);
        let f = |v: f64| v as f32;
        [
            [f(point[0]), f(point[1]), f(w.intensity), f(w.time)],
            [f(aspect), f(w.flight), self.size.1 as f32, f(sign)],
            [f(t.color[0]), f(t.color[1]), f(t.color[2]), f(t.opacity)],
            [
                t.streaks as f32,
                t.flight_streaks as f32,
                f(t.length),
                f(t.width_px * ratio),
            ],
            [
                f(t.inner_radius),
                f(t.outer_radius),
                f(t.vignette),
                f(t.flow_speed),
            ],
            [
                if motion_blur_for(self.adapter) && self.pixel_preset().is_none() {
                    f(t.blur)
                } else {
                    0.0
                },
                0.0,
                0.0,
                0.0,
            ],
        ]
    }

    /// The ranges of a chunk's tree runs (`Chunk::tree_logs`, `tree_leaves`: each the trees that
    /// grew it and its indices) to draw: those whose every tree is drawn as itself, not as its
    /// impostor (its fade map share at its anchor, the texel its impostor reads;
    /// `impostors::tree_set_drawn`, BUGS.md #197). A chunk on the other face draws all: no
    /// impostors draw there.
    fn tree_runs_drawn(
        &self,
        coord: ChunkCoord,
        runs: &[(Vec<[i32; 3]>, std::ops::Range<u32>)],
    ) -> Vec<std::ops::Range<u32>> {
        let face = FaceFrame::at_row(coord.y * dwell_world::CHUNK_SIZE);
        let fades = self
            .impostors
            .as_ref()
            .filter(|_| face == self.face)
            .map(|i| &i.fades);
        let far = self.far_drawn();
        runs.iter()
            .filter(|(set, _)| {
                impostors::tree_set_drawn(
                    far,
                    set.iter().map(|a| {
                        fades.map_or(1.0, |f| {
                            f.share_at(f64::from(a[0]) + 0.5, f64::from(a[2]) + 0.5)
                        })
                    }),
                )
            })
            .map(|(_, r)| r.clone())
            .collect()
    }

    /// The draws of one pass: everything whose distance range meets [near, far].
    /// A draw's mesh and the index ranges it draws (a section's surface and its shown skirts).
    fn mesh_of(&self, m: &DrawMesh) -> (&GpuMesh, Vec<std::ops::Range<u32>>) {
        match m {
            DrawMesh::Piece(id, k, part) => {
                let (opaque, cutout) = &self.terrain.pieces[id].parts[*k];
                let m = match part {
                    Part::Cutout
                    | Part::Plants
                    | Part::Leaves
                    | Part::CutoutCards
                    | Part::PlantCards => cutout.as_ref(),
                    _ => opaque.as_ref(),
                }
                .expect("collected");
                (m, vec![m.parts[0].clone()])
            }
            DrawMesh::Chunk(c, part) => {
                let chunk = &self.terrain.chunks[c];
                let m = match part {
                    Part::Opaque | Part::Facing(_) | Part::FacingTrees(_) => chunk.opaque.as_ref(),
                    Part::Water => chunk.water.as_ref(),
                    Part::Cutout
                    | Part::Plants
                    | Part::Leaves
                    | Part::CutoutCards
                    | Part::PlantCards
                    | Part::CutoutTrees
                    | Part::CutoutCardsTrees => chunk.cutout.as_ref(),
                }
                .expect("collected");
                match part {
                    Part::Facing(mask) => (m, facing_draws(&m.parts, *mask)),
                    Part::FacingTrees(mask) => {
                        let mut r = facing_draws(&m.parts, *mask & !TREE_LOGS_BIT);
                        r.extend(self.tree_runs_drawn(*c, &chunk.tree_logs));
                        (m, merge_ranges(r))
                    }
                    Part::CutoutTrees | Part::CutoutCardsTrees => {
                        // The plants (or their cards) as `Part::Cutout`/`CutoutCards`, then the
                        // leaves of the trees drawn as themselves.
                        let mut r = if *part == Part::CutoutTrees {
                            vec![m.part(Part::Plants)]
                        } else {
                            vec![m.parts.get(2).unwrap_or(&m.parts[0]).clone()]
                        };
                        r.extend(self.tree_runs_drawn(*c, &chunk.tree_leaves));
                        (m, merge_ranges(r))
                    }
                    Part::PlantCards | Part::CutoutCards => {
                        let cards = m.parts.get(2).unwrap_or(&m.parts[0]).clone();
                        let mut r = vec![cards];
                        if *part == Part::CutoutCards {
                            r.push(m.part(Part::Leaves));
                        }
                        r.retain(|x| !x.is_empty());
                        (m, r)
                    }
                    _ => (m, vec![m.part(*part)]),
                }
            }
            DrawMesh::Section(id, w, mask) => {
                let s = &self.terrain.sections[id];
                let m = if *w {
                    s.water.as_ref()
                } else {
                    s.opaque.as_ref()
                }
                .expect("collected");
                // Bit 7: the skirts alone (the `skirts` debug tint's second draw).
                let mut r = if mask & 0x80 != 0 {
                    Vec::new()
                } else {
                    vec![m.parts[0].clone()]
                };
                r.extend(
                    (0..6)
                        .filter(|f| mask & (1 << f) != 0)
                        .filter_map(|f| m.parts.get(1 + f).cloned()),
                );
                (m, r)
            }
            DrawMesh::Outline => (&self.outline_mesh, vec![self.outline_mesh.parts[0].clone()]),
            DrawMesh::Region(i) => {
                let m = &self.region_boxes[*i].1;
                (m, vec![m.parts[0].clone()])
            }
            DrawMesh::Brush(ghost) => {
                let b = self.brush.as_ref().expect("collected");
                let m = if *ghost { &b.ghost } else { &b.lines };
                let m = m.as_ref().expect("collected");
                (m, vec![m.parts[0].clone()])
            }
            DrawMesh::Debug => {
                let m = self.debug.as_ref().expect("collected");
                (m, vec![m.parts[0].clone()])
            }
            DrawMesh::WaterDebug => {
                let m = &self.water_debug_mesh.as_ref().expect("collected").0;
                (m, vec![m.parts[0].clone()])
            }
            DrawMesh::Heightfield => unreachable!("drawn from the grid, not the arena"),
        }
    }

    /// The draws of both depth passes (`passes`: each pass's near and far view depth), in one sweep
    /// over the chunks and sections (gathering each pass on its own walked everything twice).
    fn collect(
        &self,
        passes: [(f64, f64); 2],
        chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>,
    ) -> [Vec<DrawItem>; 3] {
        let mut out = Vec::new();
        let plain = [1.0, 1.0, 1.0, 1.0];
        let aspect = f64::from(self.size.0) / f64::from(self.size.1);
        let forward = aim(self.yaw, self.pitch, self.face, self.roll).forward();
        let view = PassView::new(self.eye, forward, self.frame_fov(), aspect);
        // Which passes (bit per pass) a box reaches into.
        let reaches = |origin: V3, size: V3| -> u8 {
            u8::from(view.holds_box(origin, size, passes[0].0, passes[0].1))
                | u8::from(view.holds_box(origin, size, passes[1].0, passes[1].1)) << 1
        };
        // Past the far trees' hand-over a chunk's cutout draws its plants alone, past the
        // plants' fades nothing (`impostors::cutout_draw`).
        let far = self.far_drawn().filter(|f| f.impostor);
        // the water's glides between its steps (`water_glide.rs`): how much of each is left
        let now_ms = crate::telemetry::now_ms();
        for (&coord, c) in &self.terrain.chunks {
            let fade = chunk_fade(coord).filter(|f| !f.is_hidden());
            let passes = if fade.is_some() {
                reaches(c.origin, CHUNK_EXTENT_M)
            } else {
                0
            };
            if passes == 0 {
                continue;
            }
            let fade = fade.map_or(0.0, Fade::shader_value);
            let r = self.rel(c.origin);
            let offset = [r[0], r[1], r[2], 1.0];
            if c.opaque.is_some() {
                // Only the facing groups that can face the eye (the eye from the chunk's corner).
                // With impostors, a listed tree's logs draw while the tree does, not its
                // impostor (`Part::FacingTrees`, BUGS.md #197).
                let logs = far.is_none() || c.tree_logs.is_empty();
                let facing = if self.facing_cull {
                    dwell_mesh::facing_mask(
                        std::array::from_fn(|k| self.eye[k] - c.origin[k]),
                        CHUNK_EXTENT_M,
                        FACING_MARGIN_M,
                    )
                } else {
                    !TREE_LOGS_BIT
                } | if logs { TREE_LOGS_BIT } else { 0 };
                out.push(DrawItem {
                    kind: Kind::Terrain,
                    water: false,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: plain,
                    rotation: NO_ROTATION,
                    quat: IDENTITY_QUAT,
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Chunk(
                        coord,
                        if logs {
                            Part::Facing(facing)
                        } else {
                            Part::FacingTrees(facing)
                        },
                    ),
                });
            }
            // The chunk's nearest point from the eye, for the far trees' hand-over.
            let cutout_part = if far.is_some() {
                let d2: f64 = (0..3)
                    .map(|k| {
                        let lo = f64::from(r[k]);
                        let d = (-lo).clamp(0.0, CHUNK_EXTENT_M[k]) + lo;
                        d * d
                    })
                    .sum();
                match impostors::cutout_draw(far, d2.sqrt() as f32) {
                    // Leaf by leaf with the trees that grew it, where the mesh knows them.
                    impostors::CutoutDraw::All if !c.tree_leaves.is_empty() => {
                        Some(Part::CutoutTrees)
                    }
                    impostors::CutoutDraw::All => Some(Part::Cutout),
                    impostors::CutoutDraw::Plants => Some(Part::Plants),
                    impostors::CutoutDraw::Nothing => None,
                }
            } else {
                Some(Part::Cutout)
            };
            // Wholly past the plants' cards (across the ground, as the shader measures, less a
            // sway's reach): their quads past the first are not drawn (`blades::BILLBOARD_M`).
            let across: f64 = [0, 2]
                .iter()
                .map(|&k| {
                    let lo = f64::from(r[k]);
                    let d = (-lo).clamp(0.0, CHUNK_EXTENT_M[k]) + lo;
                    d * d
                })
                .sum::<f64>()
                .sqrt();
            let cutout_part = if across > f64::from(blades::BILLBOARD_M) + 2.0 {
                cutout_part.map(|p| match p {
                    Part::Cutout => Part::CutoutCards,
                    Part::CutoutTrees => Part::CutoutCardsTrees,
                    Part::Plants => Part::PlantCards,
                    p => p,
                })
            } else {
                cutout_part
            };
            if let Some(part) = cutout_part
                && c.cutout.as_ref().is_some_and(|m| {
                    matches!(part, Part::Cutout | Part::CutoutTrees) || m.drawn(part) > 0
                })
                && self.cutout_shown
            {
                out.push(DrawItem {
                    kind: Kind::Cutout,
                    water: false,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: plain,
                    rotation: NO_ROTATION,
                    quat: IDENTITY_QUAT,
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Chunk(coord, part),
                });
            }
            if c.water.is_some() {
                out.push(DrawItem {
                    kind: Kind::Fluid,
                    water: true,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: plain,
                    rotation: fluid_rotation(c.origin),
                    // a chunk's water: x is how much of its glide is left (`fluid_vs`)
                    quat: [self.terrain.glides.remaining(coord, now_ms), 0.0, 0.0, 1.0],
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Chunk(coord, Part::Water),
                });
            }
            // the `hfnone` cost switch (`?waterdbg=hfnone`) leaves the heightfield out
            if let Some(quat) = self
                .heightfield
                .draw_of(coord)
                .filter(|_| self.water_debug & 131072 == 0)
            {
                out.push(DrawItem {
                    kind: Kind::Fluid,
                    water: true,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: plain,
                    rotation: fluid_rotation(c.origin),
                    quat,
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Heightfield,
                });
            }
        }
        // The falling pieces, each at its pose (docs/FELLING.md §3).
        for &(id, origin, quat) in &self.piece_poses {
            let Some(p) = self.terrain.pieces.get(&id) else {
                continue;
            };
            let r = p.radius;
            let passes = reaches(
                [origin[0] - r, origin[1] - r, origin[2] - r],
                [2.0 * r, 2.0 * r, 2.0 * r],
            );
            if passes == 0 {
                continue;
            }
            let rel = self.rel(origin);
            let offset = [rel[0], rel[1], rel[2], 1.0];
            for (k, (opaque, cutout)) in p.parts.iter().enumerate() {
                for (part, mesh, kind) in [
                    (Part::Opaque, opaque, Kind::Terrain),
                    (Part::Cutout, cutout, Kind::Cutout),
                ] {
                    if mesh.is_none() {
                        continue;
                    }
                    out.push(DrawItem {
                        kind,
                        water: false,
                        no_depth: false,
                        offset,
                        clip: None,
                        fade: 0.0,
                        tint: plain,
                        rotation: NO_ROTATION,
                        quat,
                        page: 0,
                        passes,
                        key: 0,
                        mesh: DrawMesh::Piece(id, k, part),
                    });
                }
            }
        }
        let level_tint = |s: &Section, alpha: f32| {
            let t = if self.level_colors {
                linear(LEVEL_TINTS[s.level.min(LEVEL_TINTS.len() - 1)])
            } else {
                [1.0; 3]
            };
            [t[0], t[1], t[2], alpha]
        };
        for &(id, full_mask, fade) in &self.terrain.shown {
            let Some(s) = self.terrain.sections.get(&id) else {
                continue;
            };
            if fade.is_hidden() {
                continue;
            }
            let fade = fade.shader_value();
            let side = s.cell * 32.0;
            let passes = if self.lod_debug & 4 != 0 {
                3
            } else {
                reaches(s.origin, [side, side * CELL_H, side])
            };
            if passes == 0 {
                continue;
            }
            let mask = if self.lod_debug & 3 != 0 {
                0
            } else {
                full_mask
            };
            let skirt_mask = if self.lod_debug & 2 != 0 {
                full_mask
            } else {
                0
            };
            let r = self.rel(s.origin);
            let offset = [r[0], r[1], r[2], s.cell as f32];
            if s.opaque.is_some() {
                out.push(DrawItem {
                    kind: Kind::Flat,
                    water: false,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: level_tint(s, 1.0),
                    rotation: LOD_ROTATION,
                    quat: IDENTITY_QUAT,
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Section(id, false, mask),
                });
                if skirt_mask != 0 {
                    out.push(DrawItem {
                        kind: Kind::Flat,
                        water: false,
                        no_depth: false,
                        offset,
                        clip: None,
                        fade,
                        tint: [4.0, 0.0, 4.0, 1.0],
                        rotation: LOD_ROTATION,
                        quat: IDENTITY_QUAT,
                        page: 0,
                        passes,
                        key: 0,
                        mesh: DrawMesh::Section(id, false, skirt_mask | 0x80),
                    });
                }
            }
            if s.water.is_some() {
                out.push(DrawItem {
                    kind: Kind::Fluid,
                    water: true,
                    no_depth: false,
                    offset,
                    clip: None,
                    fade,
                    tint: level_tint(s, 1.0),
                    rotation: fluid_rotation(s.origin),
                    quat: IDENTITY_QUAT,
                    page: 0,
                    passes,
                    key: 0,
                    mesh: DrawMesh::Section(id, true, 0),
                });
            }
        }
        // Stand-ins: the source section's surface, clipped to the hole's box (its own skirts off).
        for st in self
            .terrain
            .stand_ins
            .iter()
            .filter(|s| !s.fade.is_hidden() && self.lod_debug & 8 == 0)
            .take(MAX_STAND_INS)
        {
            let passes = 3;
            let Some(s) = self
                .terrain
                .sections
                .get(&st.id)
                .filter(|s| s.opaque.is_some())
            else {
                continue;
            };
            let r = self.rel(s.origin);
            let clip = Some((self.rel(st.lo), self.rel(st.hi)));
            out.push(DrawItem {
                kind: Kind::Flat,
                water: false,
                no_depth: false,
                offset: [r[0], r[1], r[2], s.cell as f32],
                clip,
                fade: st.fade.shader_value(),
                tint: level_tint(s, 1.0),
                rotation: LOD_ROTATION,
                quat: IDENTITY_QUAT,
                page: 0,
                passes,
                key: 0,
                mesh: DrawMesh::Section(st.id, false, 0),
            });
        }
        if let Some(cell) = self.outline.filter(|c| reaches(*c, [2.0; 3]) != 0) {
            let passes = reaches(cell, [2.0; 3]);
            let r = self.rel(cell);
            let c = hex(0x101418).map(|v| v as f32);
            out.push(DrawItem {
                kind: Kind::Line,
                water: false,
                no_depth: false,
                offset: [r[0], r[1], r[2], 1.0],
                clip: None,
                fade: 0.0,
                tint: [c[0], c[1], c[2], 0.8],
                rotation: NO_ROTATION,
                quat: self.outline_quat,
                page: 0,
                passes,
                key: 0,
                mesh: DrawMesh::Outline,
            });
        }
        // The region tools' boxes: over everything, so a box around buried cells still shows.
        for (i, (b, _)) in self.region_boxes.iter().enumerate() {
            let side = b.size.iter().copied().fold(0.0, f64::max);
            let passes = reaches(b.min, [side; 3]);
            if passes == 0 {
                continue;
            }
            let r = self.rel(b.min);
            out.push(DrawItem {
                kind: Kind::Line,
                water: false,
                no_depth: true,
                offset: [r[0], r[1], r[2], 1.0],
                clip: None,
                fade: 0.0,
                tint: [1.0, 1.0, 1.0, 0.9],
                rotation: NO_ROTATION,
                quat: IDENTITY_QUAT,
                page: 0,
                passes,
                key: 0,
                mesh: DrawMesh::Region(i),
            });
        }
        // The brush preview (BRUSHES.md §3): its lines over everything, like the region boxes; its
        // ghost see-through, fainter where the terrain hides it.
        if let Some(b) = &self.brush {
            let side = 2.0 * f64::from(MAX_BRUSH_EXTENT);
            let corner = b.origin.map(|v| v - f64::from(MAX_BRUSH_EXTENT));
            let passes = reaches(corner, [side; 3]);
            if passes != 0 {
                let r = self.rel(b.origin);
                for (ghost, present) in [(true, b.ghost.is_some()), (false, b.lines.is_some())] {
                    if !present {
                        continue;
                    }
                    out.push(DrawItem {
                        kind: if ghost { Kind::Ghost } else { Kind::Line },
                        water: false,
                        no_depth: !ghost,
                        offset: [r[0], r[1], r[2], 1.0],
                        clip: None,
                        fade: 0.0,
                        tint: if ghost {
                            [1.0, 1.0, 1.0, GHOST_ALPHA]
                        } else {
                            [1.0, 1.0, 1.0, 0.95]
                        },
                        rotation: NO_ROTATION,
                        quat: IDENTITY_QUAT,
                        page: 0,
                        passes,
                        key: 0,
                        mesh: DrawMesh::Brush(ghost),
                    });
                }
            }
        }
        // Debug water's boxes (docs/WATER_DEBUG.md): see-through, in both passes.
        if let Some((_, origin)) = &self.water_debug_mesh {
            let r = self.rel(*origin);
            out.push(DrawItem {
                kind: Kind::Ghost,
                water: false,
                no_depth: false,
                offset: [r[0], r[1], r[2], 1.0],
                clip: None,
                fade: 0.0,
                tint: [1.0, 1.0, 1.0, dwell_look::water_debug::WATER_DEBUG.alpha],
                rotation: NO_ROTATION,
                quat: IDENTITY_QUAT,
                page: 0,
                passes: 0b11,
                key: 0,
                mesh: DrawMesh::WaterDebug,
            });
        }
        // Debug lines: in the pass that draws from the near plane.
        let passes = u8::from(passes[0].0 < NEAR_PLANE * 2.0)
            | u8::from(passes[1].0 < NEAR_PLANE * 2.0) << 1;
        if self.debug.is_some() && passes != 0 {
            out.push(DrawItem {
                kind: Kind::Line,
                water: false,
                no_depth: true,
                offset: [0.0, 0.0, 0.0, 1.0],
                clip: None,
                fade: 0.0,
                tint: [1.0, 1.0, 1.0, 1.0],
                rotation: NO_ROTATION,
                quat: IDENTITY_QUAT,
                page: 0,
                passes,
                key: 0,
                mesh: DrawMesh::Debug,
            });
        }
        for d in &mut out {
            if !matches!(d.mesh, DrawMesh::Heightfield) {
                d.page = self.mesh_of(&d.mesh).0.region.page;
            }
            d.key = draw_order(d);
        }
        // One stable sort by a precomputed key (draw_order), then each pass takes its draws in that
        // order. Lines draw once, over the composite (the third list), with the near pass's
        // projection (the outline is in reach, debug lines are near-pass draws).
        out.sort_by_key(|d| d.key);
        let mut split: [Vec<DrawItem>; 3] = [Vec::with_capacity(out.len()), Vec::new(), Vec::new()];
        for d in out {
            if d.kind.overlay() {
                split[2].push(d);
            } else if d.passes == 3 {
                split[1].push(d.clone());
                split[0].push(d);
            } else if d.passes & 1 != 0 {
                split[0].push(d);
            } else {
                split[1].push(d);
            }
        }
        split
    }

    /// The frame's targets, made again when the size changes or the water starts or stops
    /// reading the scene.
    fn ensure_targets(&mut self) {
        // Near or in the cloud layer, a tier marches with its near steps and divisor (BUGS.md #90).
        let eye_h = self.face.y(self.eye[1]) - dwell_protocol::world::SEA_LEVEL_M;
        self.cloud_near.set(dwell_look::clouds::near_layer(
            &CLOUDS.volume,
            eye_h,
            self.cloud_near.get(),
        ));
        // The under-water copy only where the water reads the scene (Medium and High).
        let under = self.water().reads_scene();
        // The shafts' buffer at the tier's size (1 × 1 with none).
        let shafts = self
            .shaft_tier()
            .map_or((1, 1), |t| dwell_look::shafts::buffer_size(self.size, t));
        let clouds = cloud_buffer_size(self.size, self.cloud_tier());
        // Bloom's chain at the tier's size (1 × 1, one level, with none).
        let bloom = self
            .bloom_tier()
            .map_or((1, 1, 1), |t| dwell_look::bloom::chain(self.size, t));
        // The ambient occlusion's buffers at the tier's size (1 × 1 with none).
        let ssao = self
            .ssao_tier()
            .map_or((1, 1), |t| dwell_look::ssao::buffer_size(self.size, t));
        if self.targets.as_ref().is_some_and(|t| {
            t.under.is_some() == under
                && t.shafts_size() == shafts
                && t.clouds_size() == clouds
                && t.bloom.size() == bloom
                && t.ssao.size() == ssao
        }) {
            return;
        }
        // Dropped first: their textures are destroyed before the new ones are made.
        self.targets = None;
        // New buffers start without history.
        self.cloud_prev.set(None);
        self.targets = Some(Targets::new(
            &self.device,
            self.size,
            self.samples,
            &frame::SceneGroups {
                layout: &self.scene_layout,
                read_layout: &self.scene_read_layout,
                sampler: &self.under_sampler,
                shafts,
                clouds,
                cloud_layout: &self.cloud_layout,
                cloud_prev: &self.cloud_prev_buffer,
                cloud_plumes: &self.cloud_plume_buffer,
                cloud_march_layout: &self.cloud_march_layout,
                cloud_noise: (
                    &self.cloud_noise.base.1,
                    &self.cloud_noise.detail.1,
                    &self.cloud_noise.sampler,
                    &self.cloud_noise.weather.1,
                ),
                bloom,
                bloom_layout: &self.bloom_layout,
                ssao,
                ssao_layout: &self.ssao_layout,
                ssao_uniform: &self.ssao_uniform,
            },
            under.then_some((&self.under_layout, &self.under_sampler)),
        ));
    }

    /// Draws one frame into `target` (a canvas texture or an offscreen one, `format`, the size
    /// given to `resize`).
    /// `chunk_visible` says which terrain chunks to draw (the LOD draws instead of the others).
    ///
    /// The terrain's far and near passes (players and water with them) draw into the frame's
    /// targets; then the composite draws them into `target` with the lines over it.
    pub fn render(
        &mut self,
        target: &wgpu::TextureView,
        chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>,
    ) {
        // The pixel-art preview's camera snap: the frame draws from the eye on the low-res grid
        // and the upscale shifts the picture by the remainder (dwell-look `snap_eye`).
        let eye = self.eye;
        self.pixel_shift = [0.0; 2];
        self.adapt_eye(crate::render_clock::now_ms());
        let tiles = self.heightfield.upload(&self.queue);
        crate::telemetry::add("water.tiles", tiles as f64);
        if let (Some(p), Some(g)) = (self.pixel_preset(), self.pixel_grid)
            && p.snap_camera
        {
            let basis = aim(self.yaw, self.pitch, self.face, self.roll);
            let tan_y = (self.frame_fov().to_radians() / 2.0).tan();
            let (snapped, shift) = dwell_look::pixel_art::snap_eye(
                eye,
                basis.right,
                basis.up,
                tan_y,
                g.low.1,
                p.snap_depth_m,
            );
            self.eye = snapped;
            self.pixel_shift = shift;
        }
        self.render_frame(target, chunk_fade);
        self.eye = eye;
    }

    fn render_frame(
        &mut self,
        target: &wgpu::TextureView,
        chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>,
    ) {
        // This frame's slice of the chunk meshes being written (staged.rs), before the draw.
        self.terrain.pump_staged();
        self.ensure_targets();
        // With the pixel-art preview on, the composite and lines draw into its low-res picture and
        // its post pass draws that on the canvas (render/pixel_art.rs).
        let low_view = match self.pixel_grid {
            Some(g) if self.pixel_preset().is_some() => {
                let (device, format) = (self.device.clone(), self.format);
                let pass = self
                    .pixel_pass
                    .get_or_insert_with(|| pixel_art::PixelPass::new(&device, format));
                Some(pass.low(&device, format, g.low).view.clone())
            }
            _ => None,
        };
        // With render scale's upscale pass, they draw into its low-res picture (render/upscale.rs).
        let upscale_view = match self.upscale_size() {
            Some(r) if low_view.is_none() => {
                let (device, format, out) = (self.device.clone(), self.format, self.canvas);
                let pass = self
                    .upscale_pass
                    .get_or_insert_with(|| upscale::UpscalePass::new(&device, format));
                Some(pass.low(&device, format, r, out).view.clone())
            }
            _ => None,
        };
        // With FXAA, they draw into its input picture, which its pass draws onto the upscale's
        // picture or the canvas (render/fxaa.rs).
        let fxaa_view = if self.fxaa() && low_view.is_none() {
            let size = self.upscale_size().unwrap_or(self.canvas);
            let (device, format) = (self.device.clone(), self.format);
            let pass = self
                .fxaa_pass
                .get_or_insert_with(|| fxaa::FxaaPass::new(&device, format));
            Some(pass.input(&device, format, size).view.clone())
        } else {
            None
        };
        let composite_target = low_view
            .as_ref()
            .or(fxaa_view.as_ref())
            .or(upscale_view.as_ref())
            .unwrap_or(target);
        // GPU pass times of earlier frames the GPU has finished; then whether this one is timed.
        if let Some(timer) = &mut self.timer {
            for (name, ms) in timer.collect() {
                crate::telemetry::sample(name, ms);
            }
            timer.begin();
        }
        let collect_start = crate::telemetry::now_ms();
        self.update_tree_fades(collect_start / 1000.0, chunk_fade);
        let basis = aim(self.yaw, self.pitch, self.face, self.roll);
        // Two passes (§6.6): the far one beyond the split (its near plane pushed out with altitude,
        // where nothing is closer), then a depth clear and the near one. Heights are face-local.
        let far_near = far_pass_near(
            self.face.y(self.eye[1]),
            self.drawn_top(),
            self.nearest_piece_m(),
        );
        let passes = [(far_near, FAR_PLANE), (NEAR_PLANE, NEAR_SPLIT)];
        let mut draws = self.collect(passes, chunk_fade);
        if self.water_debug_view {
            // debug water draws the water instead (docs/WATER_DEBUG.md)
            for list in &mut draws {
                list.retain(|d| !d.water);
            }
        }
        let mut near_uniforms = None;
        for (i, (near, far)) in passes.iter().enumerate() {
            let u = self.frame_uniforms(&basis, *near, *far);
            self.queue
                .write_buffer(&self.frame_buffers[i], 0, floats(&u));
            near_uniforms = Some(u);
        }
        // The sun's or moon's shadow maps (shadows.rs): this frame's cascades, their casters, and
        // each cascade's frame (the near pass's, with the cascade's matrix as view_proj).
        self.ensure_shadow_maps();
        // The nearest cascade every frame; a far one only when it must be drawn again, at most
        // `farPerFrame` a frame (`shadows::Cache`): the others are read as kept.
        let shadow_plan = self.shadow_plan();
        let candidates = shadow_plan
            .as_ref()
            .map(|p| self.shadow_candidates(chunk_fade, Some(p.caster.dir)))
            .unwrap_or_default();
        let shadow_frame = shadow_plan.as_ref().map(|p| {
            let moving = moving_casters(
                self.players.values().map(|v| v.feet),
                &self.piece_poses,
                &|id| self.terrain.pieces.get(&id).map(|p| p.radius),
            );
            let eye = self.eye;
            let touched = |c: &shadows::Cascade| {
                moving.iter().any(|&(centre, half)| {
                    c.touches(std::array::from_fn(|k| centre[k] - eye[k]), half)
                })
            };
            let wants = self.shadow_cache.wants(
                &SHADOWS,
                p,
                self.eye,
                self.shadow_frame,
                &touched,
                &mut |i, c| caster_signature(&candidates, c, i, &p.tier),
            );
            self.shadow_cache.schedule(p, &wants, self.eye)
        });
        if let (Some(p), Some(f)) = (&shadow_plan, &shadow_frame) {
            let n = self.shadow_frame;
            self.shadow_cache.drew(p, f, n, &|i| {
                f.cascades[i].map_or(0, |c| caster_signature(&candidates, &c, i, &p.tier))
            });
            self.shadow_frame += 1;
            crate::telemetry::sample("shadow.drawn", f64::from(f.draw.count_ones()));
        } else {
            // No light casts (night between the lights, or Off): nothing kept is current.
            self.shadow_cache.clear();
        }
        let shadow_mask = shadow_frame.as_ref().map_or(0, |f| f.draw);
        self.queue.write_buffer(
            &self.shadow_maps.uniform,
            0,
            floats(&shadows::uniforms(
                &SHADOWS,
                shadow_plan.as_ref().zip(shadow_frame.as_ref()),
            )),
        );
        let casters = shadow_plan
            .as_ref()
            .zip(shadow_frame.as_ref())
            .map(|(p, f)| self.collect_casters(&candidates, p, f))
            .unwrap_or_default();
        if let (Some(f), Some(mut u)) = (&shadow_frame, near_uniforms) {
            for (i, (c, buffer)) in f.cascades.iter().zip(&self.shadow_maps.frames).enumerate() {
                let Some(c) = c.filter(|_| shadow_mask & (1 << i) != 0) else {
                    continue;
                };
                for (k, col) in c.view_proj.iter().enumerate() {
                    u[k * 4..k * 4 + 4].copy_from_slice(col);
                }
                self.queue.write_buffer(buffer, 0, floats(&u));
            }
        }
        // The distant shadows' heightmaps (lod_shadows.rs): while a light casts, this frame's slice
        // of the map being filled (a fill starts when none is under way), drawn from above.
        let lod_tier = shadow_plan.as_ref().and(self.lod_tier());
        let mut lod_batch = None;
        if let Some(t) = &lod_tier {
            let now_s = crate::telemetry::now_ms() / 1000.0;
            let refresh = &LOD_SHADOWS.refresh;
            if let Some(level) = self.lod_schedule.wants(refresh, self.eye, self.face, now_s) {
                let place = lod_shadows::place(t, level, self.eye, self.face);
                let casters = self.collect_heights(&place, level, chunk_fade);
                self.lod_schedule
                    .start(level, place, casters, self.eye, now_s);
            }
            lod_batch = self.lod_schedule.batch(t.fill_ktris, t.fill_draws);
        }
        let heights = lod_batch
            .as_ref()
            .map(|b| self.height_draws(b))
            .unwrap_or_default();
        if let (Some(b), Some(mut u)) = (&lod_batch, near_uniforms) {
            let m = lod_shadows::height_matrix(&LOD_SHADOWS, &b.place, self.eye);
            for (k, col) in m.iter().enumerate() {
                u[k * 4..k * 4 + 4].copy_from_slice(col);
            }
            self.queue.write_buffer(&self.lod_maps.frame, 0, floats(&u));
        }
        {
            let u = lod_map::uniforms(self.lod_map.as_ref(), self.eye);
            self.queue
                .write_buffer(&self.color_map.uniform, 0, floats(&u));
        }
        // The characters: other players' bodies in the scene passes, your arms after them with
        // their own projection (characters.rs).
        // Your own body casts whole (a shadow in first person, `set_own_shadow`) and is drawn
        // from the neck down (`set_own_body`, CHARACTERS.md §5.1).
        let (paint_keys, paint_own) = (&self.paint_keys, self.paint_own);
        let body =
            |seed: u32, v: &PlayerView, cast_only: bool, first_person: bool| characters::BodyDraw {
                feet: v.feet,
                yaw: v.yaw,
                face: v.face,
                look: v.look,
                pose: v.pose,
                held: v.held,
                cast_only,
                first_person,
                light: v.light,
                seed,
                role: v.role,
                paint: if seed == 0 {
                    paint_own
                } else {
                    paint_keys.get(&seed).copied().unwrap_or(0)
                },
            };
        let bodies: Vec<characters::BodyDraw> = self
            .players
            .iter()
            .map(|(id, v)| body(*id, v, false, false))
            .chain(
                self.own_shadow
                    .as_ref()
                    .filter(|_| shadow_plan.is_some())
                    .map(|v| body(0, v, true, false)),
            )
            .chain(self.own_body.as_ref().map(|v| body(0, v, false, true)))
            .collect();
        let arms = self.arms.as_ref();
        self.characters.prepare(
            &self.device,
            &self.queue,
            self.eye,
            &basis,
            &passes,
            shadow_plan.as_ref().map_or(0.0, |p| p.distance),
            &bodies,
            arms,
        );
        // The dynamic lights (docs/LIGHTS.md §3): the held torches and, with Torch shadows on, the
        // placed ones near the eye, nearest first, flickering by the frame's clock; and the torch
        // shadows' maps (§4, point_shadows.rs): the nearest lights that may cast take a slot, and
        // the maps of those new, moved or whose terrain changed are drawn, a budget a frame.
        let seconds = (crate::render_clock::now_ms() - self.start_ms) / 1000.0;
        let torch = self.torch_frame(chunk_fade);
        let (block, drawn) = lights::frame_block(&torch.lights, self.eye, seconds);
        self.queue
            .write_buffer(&self.frame_bindings.light_buffer, 0, floats(&block));
        crate::telemetry::add("lights.drawn", drawn as f64);
        self.queue.write_buffer(
            &self.point_maps.uniform,
            0,
            floats(&point_shadows::uniforms(
                self.point_maps.tier.map_or(1, |t| t.resolution),
                &torch.slots,
            )),
        );
        crate::telemetry::add("torchshadow.drawn", torch.draw.len() as f64);
        if let Some(mut u) = near_uniforms {
            for &(slot, _) in &torch.draw {
                let Some(m) = torch.slots[slot] else { continue };
                for face in 0..point_shadows::FACES {
                    let vp = point_shadows::face_view_proj(m.light, face, m.far);
                    for (k, col) in vp.iter().enumerate() {
                        u[k * 4..k * 4 + 4].copy_from_slice(col);
                    }
                    let layer = slot * point_shadows::FACES + face;
                    self.queue
                        .write_buffer(&self.point_maps.maps.frames[layer], 0, floats(&u));
                }
            }
        }
        // The flames (flames.rs): the placed light sources' and other players' held ones in the
        // scene, your own in the arms view.
        let (others, arms_light) = self.characters.held_flames();
        let scene_flames: Vec<flames::Flame> = self
            .placed_flames
            .iter()
            .filter_map(|p| flames::Flame::placed(p, self.eye))
            .chain(
                others
                    .iter()
                    .filter_map(|h| flames::Flame::held(h, self.eye)),
            )
            .collect();
        let arms_flame = arms_light.and_then(|h| flames::Flame::held(&h, self.eye));
        self.flames.prepare(
            &self.device,
            &self.queue,
            &basis,
            &scene_flames,
            arms_flame,
            &self.portal_motes,
            &self.flecks,
            &self.falls,
            &self.puffs,
            self.eye,
            seconds,
        );
        crate::telemetry::add("blasts.puffs", self.flames.puffs_drawn as f64);
        crate::telemetry::add("flames.drawn", self.flames.drawn as f64);
        crate::telemetry::add("motes.drawn", self.flames.motes_drawn as f64);
        crate::telemetry::add("flecks.drawn", self.flames.flecks_drawn as f64);
        crate::telemetry::add("falls.drawn", self.flames.falls_drawn as f64);
        let arms = self.characters.has_arms();
        if arms {
            let fov = dwell_characters::player()
                .first_person
                .map_or(62.0, |f| f64::from(f.fov));
            let u =
                self.frame_uniforms_at(&basis, characters::ARMS_NEAR, characters::ARMS_FAR, fov);
            self.queue
                .write_buffer(&self.frame_buffers[2], 0, floats(&u));
        }
        // With the arms, the world's last pass keeps its colour and the arms' pass resolves.
        let planned = passes.len() + usize::from(arms);
        // Per-draw uniforms, every pass's in one buffer.
        // The shadow casters' draws follow the scene's.
        let first_caster = draws.iter().map(Vec::len).sum::<usize>() as u64;
        let first_height = first_caster + casters.len() as u64;
        let first_torch = first_height + heights.len() as u64;
        let total = first_torch + torch.casters.len() as u64;
        if total > self.draw_capacity {
            self.draw_capacity = total.next_power_of_two();
            self.draw_buffer.destroy();
            (self.draw_buffer, self.draw_group) =
                Self::draw_buffer(&self.device, &self.draw_layout, self.draw_capacity);
        }
        let mut data = vec![0.0f32; (total * DRAW_STRIDE / 4) as usize];
        for (k, d) in draws
            .iter()
            .flatten()
            .chain(&casters)
            .chain(&heights)
            .chain(&torch.casters)
            .enumerate()
        {
            let at = k * (DRAW_STRIDE / 4) as usize;
            data[at..at + 4].copy_from_slice(&d.offset);
            if let Some((lo, hi)) = d.clip {
                data[at + 4..at + 8].copy_from_slice(&[lo[0], lo[1], lo[2], 1.0]);
                data[at + 8..at + 11].copy_from_slice(&hi);
            }
            data[at + 11] = d.fade;
            data[at + 12..at + 16].copy_from_slice(&d.tint);
            data[at + 16..at + 20].copy_from_slice(&d.rotation);
            data[at + 20..at + 24].copy_from_slice(&d.quat);
        }
        if !data.is_empty() {
            self.queue.write_buffer(&self.draw_buffer, 0, floats(&data));
        }
        // The draws' first slots in the draw buffer: each list follows the one before.
        let first = [
            0,
            draws[0].len() as u64,
            (draws[0].len() + draws[1].len()) as u64,
        ];
        let collect_ms = crate::telemetry::now_ms() - collect_start;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // The water's tiles first: the noise once, and the caustics where the water reads the
        // scene and some is drawn or the eye is under it, every few frames (`frame_caustics`).
        let caustics = self.water_tiles.frame_caustics(
            self.water().draws_caustics()
                && (self.eye_fluid.is_some() || draws.iter().flatten().any(|d| d.water)),
        );
        if self.water_tiles.pending(caustics) {
            let query = self
                .timer
                .as_mut()
                .and_then(|t| t.pass(timing::WATER_TILES));
            self.water_tiles.draw(
                &mut encoder,
                caustics,
                self.timer.as_ref().and_then(|t| t.writes(query)),
            );
        }
        // The far trees' impostors: their uniform, layers and instances for this frame.
        let (device, queue, eye, face) =
            (self.device.clone(), self.queue.clone(), self.eye, self.face);
        if let Some(imp) = self.impostors_mut() {
            imp.prepare(&device, &queue, eye, face);
        }
        let arena = self.arena.borrow();
        let (mut calls, mut triangles) = (0u32, 0u64);
        let mut impostor_triangles = 0u64;
        let scene_passes = passes.len();
        let targets = self.targets.as_ref().expect("ensure_targets made them");
        let t0 = crate::telemetry::now_ms();
        // The shadow maps first: a pass per cascade, timed as one.
        if let Some(plan) = &shadow_plan {
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::SHADOWS));
            let before = triangles;
            self.record_shadows(
                &mut encoder,
                plan,
                shadow_mask,
                &casters,
                first_caster,
                &arena,
                query,
                &mut calls,
                &mut triangles,
            );
            crate::telemetry::sample("shadow.ktris", (triangles - before) as f64 / 1000.0);
        }
        // The torch shadows' maps drawn this frame: six faces a light, timed as one.
        if !torch.draw.is_empty() {
            let query = self
                .timer
                .as_mut()
                .and_then(|t| t.pass(timing::TORCH_SHADOWS));
            self.record_point_shadows(
                &mut encoder,
                &torch,
                first_torch,
                &arena,
                query,
                &mut calls,
                &mut triangles,
            );
        }
        // The distant shadows' heightmap slice, its mips when the fill is whole; then the maps
        // shown (the one just made among them) in the uniform block.
        if let Some(b) = &lod_batch {
            let query = self
                .timer
                .as_mut()
                .and_then(|t| t.pass(timing::LOD_SHADOWS));
            let before = triangles;
            self.record_heights(
                &mut encoder,
                b,
                &heights,
                first_height,
                &arena,
                query,
                &mut calls,
                &mut triangles,
            );
            if b.last {
                self.lod_maps.record_mips(&mut encoder, b.layer);
            }
            crate::telemetry::sample("lodshadow.ktris", (triangles - before) as f64 / 1000.0);
            self.lod_schedule.recorded(b);
        }
        // Then a band of a horizon sweep, when one is due (the heightmap made again, or the light
        // turned).
        if let (Some(t), Some(p)) = (&lod_tier, &shadow_plan) {
            let dir = lod_shadows::light_dir(self.face, &p.caster);
            let sweep = self.lod_schedule.sweep(
                &LOD_SHADOWS.refresh,
                dir,
                self.face,
                t.sweep_rows,
                t.resolution,
            );
            if let Some(b) = sweep {
                let u = lod_shadows::sweep_uniforms(&LOD_SHADOWS, t, &self.lod_schedule, &b);
                let query = self.timer.as_mut().and_then(|t| t.pass(timing::LOD_SWEEP));
                let writes = self.timer.as_ref().and_then(|t| t.writes(query));
                self.lod_maps
                    .record_sweep(&self.queue, &mut encoder, &b, &u, writes);
                self.lod_schedule.swept(&b);
            }
        }
        self.queue.write_buffer(
            &self.lod_maps.uniform,
            0,
            floats(&lod_shadows::uniforms(
                &LOD_SHADOWS,
                lod_tier.as_ref(),
                &self.lod_schedule,
                self.eye,
                self.face,
                shadow_plan.as_ref().map(|p| &p.caster),
            )),
        );
        // With water that reads the scene (W3), a pass with water is split: its opaque half
        // (colour resolved, depth kept), a copy of the colour, then its water half, which samples
        // the copy and the view depth.
        let reads_scene = self.water().reads_scene();
        let names = [timing::FAR, timing::NEAR];
        let water_names = [timing::FAR_WATER, timing::NEAR_WATER];
        for (i, pass_draws) in draws[..scene_passes].iter().enumerate() {
            let query = self.timer.as_mut().and_then(|t| t.pass(names[i]));
            let split = reads_scene
                .then(|| pass_draws.iter().position(|d| d.water))
                .flatten();
            let (ops, water_ops) = match split {
                Some(_) => {
                    let (o, w) = frame::split_pass_ops(i, planned, self.samples);
                    (o, Some(w))
                }
                None => (frame::scene_pass_ops(i, planned, self.samples), None),
            };
            let opaque = &pass_draws[..split.unwrap_or(pass_draws.len())];
            // The characters draw with the opaque draws, before any see-through water.
            let solid = opaque.iter().position(|d| d.water).unwrap_or(opaque.len());
            {
                let mut pass = Self::scene_pass(
                    &mut encoder,
                    targets,
                    i,
                    ops,
                    split.is_some(),
                    self.timer.as_ref().and_then(|t| t.writes(query)),
                );
                pass.set_bind_group(0, &self.frame_groups[i], &[]);
                pass.set_bind_group(1, &self.draw_group, &[]);
                self.record(
                    &mut pass,
                    &opaque[..solid],
                    first[i],
                    &arena,
                    false,
                    &mut calls,
                    &mut triangles,
                );
                if self
                    .characters
                    .draw_bodies(&mut pass, i, &mut calls, &mut triangles)
                {
                    pass.set_bind_group(1, &self.draw_group, &[]);
                }
                // The far trees' impostors, with the opaque draws (render/impostors.rs); none
                // while hidden (`__dwell.hideImpostors`: what else draws a tree there shows).
                if let Some(imp) = self.impostors.as_ref().filter(|_| !self.impostors_hidden) {
                    let n = triangles;
                    imp.draw(&mut pass, &mut calls, &mut triangles);
                    impostor_triangles += triangles - n;
                }
                self.record(
                    &mut pass,
                    &opaque[solid..],
                    first[i] + solid as u64,
                    &arena,
                    false,
                    &mut calls,
                    &mut triangles,
                );
                // The flames in the near pass (flames.rs): drawn now, or with see-through water
                // their mask now and their colour after the water.
                if i + 1 == scene_passes {
                    if split.is_some() {
                        self.flames
                            .draw_mask(&mut pass, flames::Group::Scene, &mut calls);
                    } else {
                        self.flames
                            .draw_colour(&mut pass, flames::Group::Scene, true, &mut calls);
                    }
                }
            }
            let (Some(at), Some(water_ops)) = (split, water_ops) else {
                continue;
            };
            let (copy, under) = targets.under.as_ref().expect("reads_scene targets");
            encoder.copy_texture_to_texture(
                targets.colour.0.as_image_copy(),
                copy.0.as_image_copy(),
                copy.0.size(),
            );
            let query = self.timer.as_mut().and_then(|t| t.pass(water_names[i]));
            let mut pass = Self::water_pass(
                &mut encoder,
                targets,
                water_ops,
                self.timer.as_ref().and_then(|t| t.writes(query)),
            );
            pass.set_bind_group(0, &self.frame_groups[i], &[]);
            pass.set_bind_group(1, &self.draw_group, &[]);
            pass.set_bind_group(2, under, &[]);
            self.record(
                &mut pass,
                &pass_draws[at..],
                first[i] + at as u64,
                &arena,
                true,
                &mut calls,
                &mut triangles,
            );
            if i + 1 == scene_passes {
                self.flames
                    .draw_colour(&mut pass, flames::Group::Scene, false, &mut calls);
            }
        }
        // Your arms over the world: the same targets, the depth buffer cleared (characters.rs
        // `arms_pass`), their own projection.
        if arms {
            let plan = characters::arms_pass(scene_passes, self.samples);
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::ARMS));
            let mut pass = Self::begin_scene_pass(
                &mut encoder,
                targets,
                "arms",
                plan.ops,
                plan.depth,
                false,
                self.timer.as_ref().and_then(|t| t.writes(query)),
            );
            pass.set_bind_group(0, &self.frame_groups[2], &[]);
            self.characters
                .draw_arms(&mut pass, &mut calls, &mut triangles);
            // Your own torch's flame over your arms.
            self.flames
                .draw_colour(&mut pass, flames::Group::Arms, true, &mut calls);
        }
        // The ambient occlusion (docs/SSAO.md) from the finished view depth, multiplied into the
        // scene's resolved colour before anything reads it (the clouds, shafts, bloom, composite).
        if let Some(tier) = self.ssao_tier() {
            let u = ssao::uniforms(
                self.size,
                targets.ssao.size(),
                tier,
                self.frame_fov(),
                self.ssao_strength,
                self.ssao_level,
            );
            self.queue.write_buffer(&self.ssao_uniform, 0, floats(&u));
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::SSAO));
            calls += self.ssao_pipelines.encode(
                &mut encoder,
                &targets.ssao,
                &targets.colour.1,
                self.timer.as_ref().map(|t| (t, query)),
            );
        }
        // The volumetric clouds (docs/CLOUDS.md §8.6) into their reduced buffer, over the last
        // frame's, which then keeps a copy for the next.
        if let Some(tier) = self.cloud_tier() {
            let aspect = f64::from(self.size.0) / f64::from(self.size.1.max(1));
            let tan_y = (self.frame_fov().to_radians() / 2.0).tan();
            let f4 = |v: [f64; 3]| [v[0] as f32, v[1] as f32, v[2] as f32, 0.0];
            let view = [
                f4(basis.right),
                f4(basis.up),
                f4(basis.forward()),
                [(tan_y * aspect) as f32, tan_y as f32, 0.0, 0.0],
            ];
            let block = self.cloud_prev_uniform(view, tier.history_blend);
            self.queue
                .write_buffer(&self.cloud_prev_buffer, 0, floats(block.as_flattened()));
            let mut plumes = self.plumes.pack(
                &CLOUDS,
                self.eye,
                self.face,
                self.cloud_seconds,
                self.clouds_now(),
            );
            // The weather map's corner from the eye (head.zw, docs/CLOUDS.md §11), in f64 here.
            let corner = self.cloud_noise.weather_at.map_or_else(
                || dwell_look::weather_field::corner_for(&CLOUDS, [self.eye[0], self.eye[2]]),
                |m| m.corner,
            );
            plumes[2] = (corner[0] - self.eye[0]) as f32;
            plumes[3] = (corner[1] - self.eye[2]) as f32;
            self.queue
                .write_buffer(&self.cloud_plume_buffer, 0, floats(&plumes));
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::CLOUDS));
            let clear = wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            };
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("clouds"),
                    color_attachments: &[
                        Some(wgpu::RenderPassColorAttachment {
                            view: &targets.cloud_raw.1,
                            depth_slice: None,
                            resolve_target: None,
                            ops: clear,
                        }),
                        Some(wgpu::RenderPassColorAttachment {
                            view: &targets.cloud_dist.1,
                            depth_slice: None,
                            resolve_target: None,
                            ops: clear,
                        }),
                    ],
                    timestamp_writes: self.timer.as_ref().and_then(|t| t.writes(query)),
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.frame_groups[scene_passes - 1], &[]);
                pass.set_bind_group(1, &self.draw_group, &[]);
                pass.set_bind_group(2, &targets.scene_read, &[]);
                pass.set_bind_group(3, &targets.cloud_march_group, &[]);
                pass.set_pipeline(&self.clouds_pipeline);
                pass.draw(0..3, 0..1);
                calls += 1;
            }
            // The resolve (BUGS.md #90): the raw march with the history, clamped to its neighbours.
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("clouds resolve"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.clouds.1,
                        depth_slice: None,
                        resolve_target: None,
                        ops: clear,
                    })],
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.frame_groups[scene_passes - 1], &[]);
                pass.set_bind_group(1, &self.draw_group, &[]);
                pass.set_bind_group(2, &targets.scene_read, &[]);
                pass.set_bind_group(3, &targets.cloud_group, &[]);
                pass.set_pipeline(&self.cloud_resolve_pipeline);
                pass.draw(0..3, 0..1);
                calls += 1;
            }
            encoder.copy_texture_to_texture(
                targets.clouds.0.as_image_copy(),
                targets.cloud_history.0.as_image_copy(),
                targets.clouds.0.size(),
            );
            encoder.copy_texture_to_texture(
                targets.cloud_dist.0.as_image_copy(),
                targets.cloud_dist_history.0.as_image_copy(),
                targets.cloud_dist.0.size(),
            );
        }
        // The light shafts (ADR 0064) into their buffer at the tier's size, from the finished
        // scene, when the frame draws some (the composite reads them).
        if self.shaft_tier().is_some() && self.shafts_drawn() {
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::SHAFTS));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("light shafts"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.shafts.1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.timer.as_ref().and_then(|t| t.writes(query)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_groups[scene_passes - 1], &[]);
            pass.set_bind_group(1, &self.draw_group, &[]);
            pass.set_bind_group(2, &targets.scene_read, &[]);
            pass.set_pipeline(&self.shafts_pipeline);
            pass.draw(0..3, 0..1);
            calls += 1;
        }
        // Bloom (WORK_QUEUE item 19) from the finished scene's self-lit pixels down its chain and
        // back up, when the tier draws it (the composite adds it).
        if self.bloom_tier().is_some() {
            calls += self
                .bloom_pipelines
                .encode(&mut encoder, &targets.scene_read, &targets.bloom);
        }
        let cpu = crate::telemetry::now_ms() - t0 + collect_ms;
        // With the wind on, the composite draws the finished image and the motion pass reads it
        // (docs/MOTION_EFFECTS.md: post effects that sample neighbours read the finished image).
        // No wind pass under the pixel-art preview (its blur and streaks are off).
        let motion = motion_pass(self.wind.intensity) && low_view.is_none();
        if motion && self.finished.is_none() {
            self.finished = Some(frame::Finished::new(
                &self.device,
                self.size,
                &self.finished_layout,
            ));
        }
        if let (true, Some(finished)) = (motion, &self.finished) {
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::COMPOSITE));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("finished"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &finished.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.timer.as_ref().and_then(|t| t.writes(query)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_groups[scene_passes - 1], &[]);
            pass.set_bind_group(1, &self.draw_group, &[]);
            pass.set_pipeline(&self.finished_pipeline);
            pass.set_bind_group(2, &targets.scene, &[]);
            pass.draw(0..3, 0..1);
            calls += 1;
        }
        {
            let name = if motion {
                timing::MOTION
            } else {
                timing::COMPOSITE
            };
            let query = self.timer.as_mut().and_then(|t| t.pass(name));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: composite_target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.timer.as_ref().and_then(|t| t.writes(query)),
                ..Default::default()
            });
            // The composite and lines use the near pass's uniforms.
            pass.set_bind_group(0, &self.frame_groups[scene_passes - 1], &[]);
            pass.set_bind_group(1, &self.draw_group, &[]);
            pass.set_bind_group(2, &targets.scene, &[]);
            if let (true, Some(finished)) = (motion, &self.finished) {
                // The wind over the finished image.
                pass.set_bind_group(3, &finished.group, &[]);
                pass.set_pipeline(&self.motion_pipeline);
            } else {
                pass.set_pipeline(&self.composite_pipeline);
            }
            pass.draw(0..3, 0..1);
            calls += 1;
            self.record(
                &mut pass,
                &draws[scene_passes],
                first[scene_passes],
                &arena,
                false,
                &mut calls,
                &mut triangles,
            );
        }
        drop(arena);
        if let (Some(p), Some(g), Some(pass)) =
            (self.pixel_preset(), self.pixel_grid, &self.pixel_pass)
            && low_view.is_some()
        {
            let u = dwell_look::pixel_art::post_uniforms(&PIXEL_ART, p, &g, self.pixel_shift);
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::PIXEL_ART));
            let writes = self.timer.as_ref().and_then(|t| t.writes(query));
            pass.draw(&self.queue, &mut encoder, target, &u, writes);
            calls += 1;
        }
        if let (Some(_), Some(pass)) = (&fxaa_view, &self.fxaa_pass) {
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::FXAA));
            let writes = self.timer.as_ref().and_then(|t| t.writes(query));
            pass.draw(
                &mut encoder,
                upscale_view.as_ref().unwrap_or(target),
                writes,
            );
            calls += 1;
        }
        if let (Some(_), Some(pass)) = (&upscale_view, &self.upscale_pass) {
            let query = self.timer.as_mut().and_then(|t| t.pass(timing::UPSCALE));
            let writes = self.timer.as_ref().and_then(|t| t.writes(query));
            let kind = self.upscaler;
            pass.draw(
                &self.queue,
                &mut encoder,
                target,
                kind,
                self.upscale_sharpness,
                writes,
            );
            calls += 1;
        }
        if let Some(timer) = &self.timer {
            timer.resolve(&mut encoder);
        }
        self.queue.submit([encoder.finish()]);
        // The time from submit to the GPU's answer (`pacing.done`, ms; docs/DEV_TOOLS.md): when it
        // is a frame or more, the pacer skips draws for a GPU that is not behind.
        let done = self.pacer.submitted();
        let at = crate::telemetry::now_ms();
        self.queue.on_submitted_work_done(move || {
            done();
            crate::telemetry::sample("pacing.done", crate::telemetry::now_ms() - at);
        });
        if let Some(timer) = &mut self.timer {
            timer.submitted();
        }
        crate::telemetry::add("draw.raster", cpu);
        self.stats.calls = calls;
        self.stats.triangles = triangles;
        crate::telemetry::sample("impostor.ktris", impostor_triangles as f64 / 1000.0);
    }

    /// Records `draws` (taking draw-buffer slots from `first_slot`) into a pass; fluids with the
    /// water that reads the scene when `water_scene` (a split pass's water half).
    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        draws: &[DrawItem],
        first_slot: u64,
        arena: &Arena,
        water_scene: bool,
        calls: &mut u32,
        triangles: &mut u64,
    ) {
        let mut bound: Option<(Kind, bool, bool)> = None;
        let mut bound_page: Option<(usize, usize)> = None;
        for (k, d) in draws.iter().enumerate() {
            let instance = (first_slot + k as u64) as u32;
            if matches!(d.mesh, DrawMesh::Heightfield) {
                let hf = &self.heightfield;
                pass.set_pipeline(if water_scene { &hf.scene } else { &hf.blended });
                pass.set_bind_group(heightfield::GROUP, &hf.group, &[]);
                bound = None;
                bound_page = None;
                *triangles += u64::from(heightfield::GRID_VERTICES / 3);
                pass.draw(0..heightfield::GRID_VERTICES, instance..instance + 1);
                *calls += 1;
                continue;
            }
            let (mesh, ranges) = self.mesh_of(&d.mesh);
            // Each WebGPU call crosses from WASM to JS: set only what changes.
            let key = (d.kind, d.water, d.no_depth);
            if bound != Some(key) {
                pass.set_pipeline(if water_scene && d.water {
                    &self.water_scene_pipeline
                } else {
                    &self.pipelines[&key]
                });
                bound = Some(key);
            }
            // A page holds many meshes: bound once for the draws from it in a row.
            let page = (mesh.region.format, mesh.region.page);
            if bound_page != Some(page) {
                let buffer = arena.buffer(page.0, page.1);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint32);
                bound_page = Some(page);
            }
            for r in merge_ranges(ranges) {
                *triangles += u64::from(r.len() as u32 / 3);
                let first = mesh.first_index;
                pass.draw_indexed(
                    first + r.start..first + r.end,
                    mesh.base_vertex,
                    instance..instance + 1,
                );
                *calls += 1;
            }
        }
    }

    /// This frame's shadow plan (shadows.rs): the setting's cascades around this view, from the
    /// light over the viewer's face (in its steps); none when the setting is Off or neither light
    /// is up.
    fn shadow_plan(&mut self) -> Option<shadows::Plan> {
        let caster = dwell_look::shadows::caster(&SHADOWS, &self.day, self.face.sign_f64());
        // The texel grids' anchor: held while the light holds its step (shadows::Cache::anchor).
        let anchor = caster.map_or(self.eye, |c| {
            self.shadow_cache
                .anchor(&SHADOWS, &c, self.day.axis, self.eye)
        });
        shadows::plan(
            &SHADOWS,
            self.shadows(),
            caster,
            self.eye,
            self.day.axis,
            self.magnification,
            anchor,
        )
    }

    /// What may cast into the shadow maps this frame (shadows.rs): chunk terrain and cutout
    /// plants, LOD sections and stand-ins (their skirts as shown), each with its box and an
    /// identity that changes when its mesh, its skirts or whether it is fading change (a kept map
    /// is drawn again when the identities in it change, `caster_signature`). Water casts none.
    ///
    /// With `toward` (the directional light's direction, toward it), chunks cast only their facing
    /// groups that face it (`dwell_mesh::facing_mask_toward`); without it (torches) all of them.
    fn shadow_candidates(
        &self,
        chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>,
        toward: Option<[f64; 3]>,
    ) -> Vec<Candidate> {
        // Every tree's logs cast (the impostors cast none).
        let facing = toward
            .filter(|_| self.facing_cull)
            .map_or(u8::MAX, dwell_mesh::facing_mask_toward)
            | TREE_LOGS_BIT;
        use shadows::CasterKind::Solid;
        let item = |kind, offset, clip, fade, mesh| DrawItem {
            kind,
            water: false,
            no_depth: false,
            offset,
            clip,
            fade,
            tint: [1.0; 4],
            rotation: NO_ROTATION,
            quat: IDENTITY_QUAT,
            mesh,
            page: 0,
            passes: 0,
            key: 0,
        };
        let boxed = |origin: V3, size: V3| -> (V3, V3) {
            let r = self.rel(origin);
            let half = size.map(|s| s * 0.5);
            (std::array::from_fn(|k| f64::from(r[k]) + half[k]), half)
        };
        let mut out = Vec::new();
        let mut push = |d: DrawItem, (centre, half): (V3, V3), tag: u64, kind| {
            let (mesh, _) = self.mesh_of(&d.mesh);
            let id = shadows::mix(tag)
                ^ shadows::mix(
                    (u64::from(mesh.first_index) << 32 | u64::from(mesh.base_vertex as u32))
                        ^ (mesh.region.page as u64) << 56,
                )
                ^ u64::from(d.fade != 0.0) << 1
                ^ u64::from(d.kind == Kind::Cutout);
            out.push(Candidate {
                draw: d,
                kind,
                centre,
                half,
                id,
            });
        };
        for (&coord, c) in &self.terrain.chunks {
            let Some(fade) = chunk_fade(coord).filter(|f| !f.is_hidden()) else {
                continue;
            };
            let b = boxed(c.origin, CHUNK_EXTENT_M);
            let r = self.rel(c.origin);
            let offset = [r[0], r[1], r[2], 1.0];
            let fade = fade.shader_value();
            let tag = shadows::mix(coord.x as u64)
                ^ shadows::mix(coord.y as u64).rotate_left(21)
                ^ shadows::mix(coord.z as u64).rotate_left(42);
            if c.opaque.is_some() {
                let mesh = DrawMesh::Chunk(coord, Part::Facing(facing));
                push(
                    item(Kind::Terrain, offset, None, fade, mesh),
                    b,
                    tag ^ u64::from(facing) << 8,
                    Solid,
                );
            }
            // The plants and the trees' leaves apart: plants cast into the nearest
            // `plantCascades`, leaves into every cascade (BUGS.md #156: past those a crown cast
            // nothing, and its shadow flipped as the camera moved it between cascades).
            if let Some(m) = c.cutout.as_ref().filter(|_| self.cutout_shown) {
                for (part, kind, tag) in [
                    (Part::Plants, shadows::CasterKind::Plants, !tag),
                    (Part::Leaves, shadows::CasterKind::Leaves, !tag ^ 0x1eaf),
                ] {
                    if m.drawn(part) > 0 {
                        let mesh = DrawMesh::Chunk(coord, part);
                        push(item(Kind::Cutout, offset, None, fade, mesh), b, tag, kind);
                    }
                }
            }
        }
        // The falling pieces: moving casters (`piece_shadow_tag`), a kept map holding one drawn
        // again every `refreshFrames` while they move (docs/FELLING.md §3). The grids' coarse
        // meshes (grid_bodies.rs) cast none: under the chunks, or far off.
        for &(id, origin, quat) in &self.piece_poses {
            if crate::grid_bodies::is_grid_body(id) {
                continue;
            }
            let Some(p) = self.terrain.pieces.get(&id) else {
                continue;
            };
            let r = p.radius;
            let b = boxed(
                [origin[0] - r, origin[1] - r, origin[2] - r],
                [2.0 * r, 2.0 * r, 2.0 * r],
            );
            let rel = self.rel(origin);
            let offset = [rel[0], rel[1], rel[2], 1.0];
            for (k, (opaque, _)) in p.parts.iter().enumerate() {
                if opaque.is_none() {
                    continue;
                }
                let mut d = item(
                    Kind::Terrain,
                    offset,
                    None,
                    0.0,
                    DrawMesh::Piece(id, k, Part::Opaque),
                );
                d.quat = quat;
                push(d, b, piece_shadow_tag(id, k), Solid);
            }
        }
        for &(id, mask, fade) in &self.terrain.shown {
            let Some(s) = self
                .terrain
                .sections
                .get(&id)
                .filter(|s| s.opaque.is_some())
            else {
                continue;
            };
            if fade.is_hidden() {
                continue;
            }
            let side = s.cell * 32.0;
            let b = boxed(s.origin, [side, side * CELL_H, side]);
            let r = self.rel(s.origin);
            let offset = [r[0], r[1], r[2], s.cell as f32];
            let mesh = DrawMesh::Section(id, false, mask);
            let tag = shadows::mix(id as u64 ^ 0x5ec7_1000) ^ u64::from(mask) << 8;
            push(
                item(Kind::Flat, offset, None, fade.shader_value(), mesh),
                b,
                tag,
                Solid,
            );
        }
        for st in self
            .terrain
            .stand_ins
            .iter()
            .filter(|s| !s.fade.is_hidden())
            .take(MAX_STAND_INS)
        {
            let Some(s) = self
                .terrain
                .sections
                .get(&st.id)
                .filter(|s| s.opaque.is_some())
            else {
                continue;
            };
            let b = boxed(st.lo, std::array::from_fn(|k| st.hi[k] - st.lo[k]));
            let r = self.rel(s.origin);
            let offset = [r[0], r[1], r[2], s.cell as f32];
            let clip = Some((self.rel(st.lo), self.rel(st.hi)));
            let mesh = DrawMesh::Section(st.id, false, 0);
            let tag = shadows::mix(st.id as u64 ^ 0x57a2_d000)
                ^ shadows::mix(
                    st.lo[0].to_bits()
                        ^ st.lo[1].to_bits().rotate_left(20)
                        ^ st.lo[2].to_bits().rotate_left(40),
                );
            push(
                item(Kind::Flat, offset, clip, st.fade.shader_value(), mesh),
                b,
                tag,
                Solid,
            );
        }
        out
    }

    /// The shadow casters of this frame's drawn cascades (`f.draw`): each candidate with the
    /// cascades it reaches (a bit per cascade in `passes`; plants into the nearest
    /// `plantCascades` only, `shadows::casts`), in the order they are drawn (by pipeline, then page). A draw in an
    /// LOD swap casts with its fade, so the two levels share the map (`shadow_terrain_fs`).
    fn collect_casters(
        &self,
        candidates: &[Candidate],
        plan: &shadows::Plan,
        f: &shadows::Frame,
    ) -> Vec<DrawItem> {
        let mut out: Vec<DrawItem> = candidates
            .iter()
            .filter_map(|c| {
                let passes = f
                    .cascades
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| f.draw & (1 << i) != 0)
                    .fold(0u8, |m, (i, k)| {
                        let reach = k.is_some_and(|k| {
                            casts_into(c, &k, i, &plan.tier) && k.touches(c.centre, c.half)
                        });
                        m | u8::from(reach) << i
                    });
                (passes != 0).then(|| DrawItem {
                    passes,
                    ..c.draw.clone()
                })
            })
            .collect();
        for d in &mut out {
            d.page = self.mesh_of(&d.mesh).0.region.page;
            d.key = (u128::from(d.kind as u8) << 40)
                | (u128::from(u8::from(shadow_fs(d))) << 32)
                | (d.page as u128 & 0xffff_ffff);
        }
        out.sort_by_key(|d| d.key);
        out
    }

    /// The highest face-local top (m) of the terrain shown on the viewer's face: the LOD sections'
    /// and stand-ins' boxes and the chunks' (−∞ with none); `far_pass_near` keeps it in the far pass.
    /// The distance from the eye to the nearest shown piece's bounding sphere (m; ∞ with none,
    /// 0 inside one): `far_pass_near` keeps the far pass's near plane short of it.
    fn nearest_piece_m(&self) -> f64 {
        self.piece_poses
            .iter()
            .filter_map(|&(id, origin, _)| {
                let r = self.terrain.pieces.get(&id)?.radius;
                let d = (0..3)
                    .map(|k| (origin[k] - self.eye[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                Some((d - r).max(0.0))
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn drawn_top(&self) -> f64 {
        let f = self.face;
        let top = |lo: V3, hi: V3| {
            if FaceFrame::at_height((lo[1] + hi[1]) * 0.5) == f {
                f.y(lo[1]).max(f.y(hi[1]))
            } else {
                f64::NEG_INFINITY
            }
        };
        let sections = self.terrain.shown.iter().filter_map(|&(id, _, fade)| {
            let s = self
                .terrain
                .sections
                .get(&id)
                .filter(|_| !fade.is_hidden())?;
            let side = s.cell * 32.0;
            let hi = [
                s.origin[0] + side,
                s.origin[1] + side * CELL_H,
                s.origin[2] + side,
            ];
            Some(top(s.origin, hi))
        });
        let stand_ins = self.terrain.stand_ins.iter().map(|s| top(s.lo, s.hi));
        let chunks = self.terrain.chunks.values().map(|c| {
            let hi = std::array::from_fn(|k| c.origin[k] + CHUNK_EXTENT_M[k]);
            top(c.origin, hi)
        });
        sections
            .chain(stand_ins)
            .chain(chunks)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The casters of a distant-shadow heightmap fill at `place` (lod_shadows.rs): the terrain as
    /// drawn over its square on its face — chunks (the nearest level only: the coarser ones are
    /// read only past it), LOD sections and stand-ins — each with its triangles.
    fn collect_heights(
        &self,
        place: &lod_shadows::Place,
        level: u32,
        chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>,
    ) -> Vec<(lod_shadows::CasterRef, u64)> {
        use lod_shadows::CasterRef;
        let over = |lo: V3, hi: V3| {
            place.touches([lo[0], lo[2]], [hi[0], hi[2]])
                && FaceFrame::at_height((lo[1] + hi[1]) * 0.5) == place.face
        };
        let tris = |m: &GpuMesh| u64::from(m.parts[0].len() as u32 / 3);
        let mut out = Vec::new();
        if level == 0 {
            for (&coord, c) in &self.terrain.chunks {
                let Some(m) = &c.opaque else { continue };
                if chunk_fade(coord).is_none_or(|f| f.is_hidden()) {
                    continue;
                }
                let hi = std::array::from_fn(|k| c.origin[k] + CHUNK_EXTENT_M[k]);
                if over(c.origin, hi) {
                    out.push((CasterRef::Chunk(coord), tris(m)));
                }
            }
        }
        for &(id, _, fade) in &self.terrain.shown {
            if fade.is_hidden() {
                continue;
            }
            let Some(s) = self.terrain.sections.get(&id) else {
                continue;
            };
            let Some(m) = &s.opaque else { continue };
            let side = s.cell * 32.0;
            let hi = [
                s.origin[0] + side,
                s.origin[1] + side * CELL_H,
                s.origin[2] + side,
            ];
            if over(s.origin, hi) {
                out.push((CasterRef::Section(id), tris(m)));
            }
        }
        for st in self
            .terrain
            .stand_ins
            .iter()
            .filter(|s| !s.fade.is_hidden())
            .take(MAX_STAND_INS)
        {
            let Some(m) = self
                .terrain
                .sections
                .get(&st.id)
                .and_then(|s| s.opaque.as_ref())
            else {
                continue;
            };
            if over(st.lo, st.hi) {
                let c = CasterRef::StandIn {
                    id: st.id,
                    lo: st.lo,
                    hi: st.hi,
                };
                out.push((c, tris(m)));
            }
        }
        out
    }

    /// A heightmap slice's draws (those of its casters still held), by pipeline and page.
    fn height_draws(&self, b: &lod_shadows::Batch) -> Vec<DrawItem> {
        use lod_shadows::CasterRef;
        let item = |kind, offset, clip, mesh| DrawItem {
            kind,
            water: false,
            no_depth: false,
            offset,
            clip,
            fade: 0.0,
            tint: [1.0; 4],
            rotation: NO_ROTATION,
            quat: IDENTITY_QUAT,
            mesh,
            page: 0,
            passes: 1,
            key: 0,
        };
        let mut out = Vec::new();
        for c in &b.casters {
            match c {
                CasterRef::Chunk(coord) => {
                    let Some(ch) = self
                        .terrain
                        .chunks
                        .get(coord)
                        .filter(|c| c.opaque.is_some())
                    else {
                        continue;
                    };
                    let r = self.rel(ch.origin);
                    let mesh = DrawMesh::Chunk(*coord, Part::Opaque);
                    out.push(item(Kind::Terrain, [r[0], r[1], r[2], 1.0], None, mesh));
                }
                CasterRef::Section(id) | CasterRef::StandIn { id, .. } => {
                    let Some(s) = self.terrain.sections.get(id).filter(|s| s.opaque.is_some())
                    else {
                        continue;
                    };
                    let r = self.rel(s.origin);
                    let clip = match c {
                        CasterRef::StandIn { lo, hi, .. } => Some((self.rel(*lo), self.rel(*hi))),
                        _ => None,
                    };
                    let mesh = DrawMesh::Section(*id, false, 0);
                    out.push(item(
                        Kind::Flat,
                        [r[0], r[1], r[2], s.cell as f32],
                        clip,
                        mesh,
                    ));
                }
            }
        }
        for d in &mut out {
            d.page = self.mesh_of(&d.mesh).0.region.page;
            d.key = (u128::from(d.kind as u8) << 40)
                | (u128::from(u8::from(d.clip.is_some())) << 32)
                | (d.page as u128 & 0xffff_ffff);
        }
        out.sort_by_key(|d| d.key);
        out
    }

    /// Draws a heightmap slice into its layer (cleared first on the fill's first slice): its
    /// draws from draw-buffer slot `first_slot`, from above (`lod_maps.frame_group`).
    #[allow(clippy::too_many_arguments)]
    fn record_heights(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        batch: &lod_shadows::Batch,
        draws: &[DrawItem],
        first_slot: u64,
        arena: &Arena,
        query: Option<usize>,
        calls: &mut u32,
        triangles: &mut u64,
    ) {
        let timestamp_writes = self.timer.as_ref().and_then(|t| t.writes(query));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lod shadow heights"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.lod_maps.target(batch.layer),
                depth_ops: Some(wgpu::Operations {
                    load: if batch.clear {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            ..Default::default()
        });
        pass.set_bind_group(0, &self.lod_maps.frame_group, &[]);
        pass.set_bind_group(1, &self.draw_group, &[]);
        let mut bound: Option<(Kind, bool)> = None;
        let mut bound_page: Option<(usize, usize)> = None;
        for (k, d) in draws.iter().enumerate() {
            let key = (d.kind, d.clip.is_some());
            if bound != Some(key) {
                pass.set_pipeline(&self.height_pipelines[&key]);
                bound = Some(key);
            }
            let (mesh, ranges) = self.mesh_of(&d.mesh);
            let page = (mesh.region.format, mesh.region.page);
            if bound_page != Some(page) {
                let buffer = arena.buffer(page.0, page.1);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint32);
                bound_page = Some(page);
            }
            let instance = (first_slot + k as u64) as u32;
            // The surface only: the skirts stand under the edges, never over them.
            if let Some(r) = ranges.first() {
                *triangles += u64::from(r.len() as u32 / 3);
                let first = mesh.first_index;
                pass.draw_indexed(
                    first + r.start..first + r.end,
                    mesh.base_vertex,
                    instance..instance + 1,
                );
                *calls += 1;
            }
        }
    }

    /// This frame's dynamic lights and torch shadows (docs/LIGHTS.md §3–4): the lights (held, and
    /// placed with Torch shadows on), each shadowed light's slot (`TorchShadowCache::assign`:
    /// kept until moved or its terrain changes, `redrawsPerFrame` drawn at most), each slot's
    /// map as read this frame, and the casters of the maps drawn now (the chunks' opaque terrain
    /// within each light's radius).
    fn torch_frame(&mut self, chunk_fade: &dyn Fn(ChunkCoord) -> Option<Fade>) -> TorchFrame {
        let shadows_on = self.torch_tier().is_some();
        // With Torch shadows off a placed torch lights by its flood light alone; one riding a
        // body has none, so it is drawn anyway (BUGS.md #212).
        let placed: Vec<lights::PlacedLight> = self
            .placed_lights
            .iter()
            .filter(|p| shadows_on || p.riding)
            .copied()
            .collect();
        // A blast's flash first (crate::blasts): the brightest light while it lasts.
        let mut all = self.flash_lights.clone();
        all.extend(lights::frame_lights(
            self.characters.held_lights(),
            &placed,
            self.eye,
        ));
        all.truncate(dwell_look::lights::LIGHTS.max_lights);
        let slots = if shadows_on {
            self.point_maps.slots()
        } else {
            0
        };
        let want = lights::shadowed(&all, slots);
        if want.is_empty() {
            self.torch_cache.clear();
            return TorchFrame {
                lights: lights::with_slots(all, &[], &[]),
                ..Default::default()
            };
        }
        let candidates: Vec<Candidate> = self
            .shadow_candidates(chunk_fade, None)
            .into_iter()
            .filter(|c| c.draw.kind == Kind::Terrain && c.draw.fade == 0.0)
            .collect();
        let eye = self.eye;
        let rel = |p: V3| -> V3 { std::array::from_fn(|k| p[k] - eye[k]) };
        let reaches = |c: &Candidate, light: V3, r: f64| {
            let d2: f64 = (0..3)
                .map(|k| {
                    ((c.centre[k] - light[k]).abs() - c.half[k])
                        .max(0.0)
                        .powi(2)
                })
                .sum();
            d2 <= r * r
        };
        let wants: Vec<dwell_look::lights::ShadowWant> = want
            .iter()
            .map(|&i| {
                let l = &all[i];
                let at = rel(l.pos);
                dwell_look::lights::ShadowWant {
                    key: l.key(),
                    pos: l.pos,
                    signature: shadows::signature(
                        candidates
                            .iter()
                            .filter(|c| reaches(c, at, l.radius_m))
                            .map(|c| c.id),
                    ),
                }
            })
            .collect();
        let radii: Vec<f64> = want.iter().map(|&i| all[i].radius_m).collect();
        let f = self.torch_cache.assign(
            &wants,
            slots,
            dwell_look::lights::LIGHTS.shadows.redraws_per_frame,
        );
        let maps: Vec<Option<point_shadows::SlotMaps>> = (0..slots)
            .map(|s| {
                let kept = self.torch_cache.slots.get(s).copied().flatten()?;
                let k = f.slot_of.iter().position(|x| *x == Some(s))?;
                Some(point_shadows::SlotMaps {
                    light: rel(kept.pos),
                    far: radii[k],
                })
            })
            .collect();
        let mut casters = Vec::new();
        let mut draw = Vec::new();
        for &slot in &f.draw {
            let Some(m) = maps[slot] else { continue };
            let start = casters.len();
            for c in candidates.iter().filter(|c| reaches(c, m.light, m.far)) {
                let mut d = c.draw.clone();
                d.page = self.mesh_of(&d.mesh).0.region.page;
                d.key = (u128::from(d.kind as u8) << 40)
                    | (u128::from(u8::from(shadow_fs(&d))) << 32)
                    | (d.page as u128 & 0xffff_ffff);
                casters.push(d);
            }
            casters[start..].sort_by_key(|d| d.key);
            draw.push((slot, start..casters.len()));
        }
        TorchFrame {
            lights: lights::with_slots(all, &want, &f.slot_of),
            slots: maps,
            casters,
            draw,
        }
    }

    /// Draws the torch shadows' maps of this frame (`t.draw`): per light six depth passes, one a
    /// face, of the casters within its reach (from draw-buffer slot `first_slot`), timed as one.
    #[allow(clippy::too_many_arguments)]
    fn record_point_shadows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        t: &TorchFrame,
        first_slot: u64,
        arena: &Arena,
        query: Option<usize>,
        calls: &mut u32,
        triangles: &mut u64,
    ) {
        let passes = t.draw.len() * point_shadows::FACES;
        let mut j = 0;
        for (slot, range) in &t.draw {
            for face in 0..point_shadows::FACES {
                let layer = slot * point_shadows::FACES + face;
                let timestamp_writes = self
                    .timer
                    .as_ref()
                    .and_then(|tm| tm.writes_span(query, j == 0, j + 1 == passes));
                j += 1;
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("torch shadow face"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.point_maps.maps.layers[layer],
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes,
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.point_maps.maps.frame_groups[layer], &[]);
                pass.set_bind_group(1, &self.draw_group, &[]);
                let mut bound: Option<(Kind, bool)> = None;
                let mut bound_page: Option<(usize, usize)> = None;
                for k in range.clone() {
                    let d = &t.casters[k];
                    let key = (d.kind, shadow_fs(d));
                    if bound != Some(key) {
                        pass.set_pipeline(&self.shadow_pipelines[&key]);
                        bound = Some(key);
                    }
                    let (mesh, ranges) = self.mesh_of(&d.mesh);
                    let page = (mesh.region.format, mesh.region.page);
                    if bound_page != Some(page) {
                        let buffer = arena.buffer(page.0, page.1);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint32);
                        bound_page = Some(page);
                    }
                    let instance = (first_slot + k as u64) as u32;
                    for r in merge_ranges(ranges) {
                        *triangles += u64::from(r.len() as u32 / 3);
                        let first = mesh.first_index;
                        pass.draw_indexed(
                            first + r.start..first + r.end,
                            mesh.base_vertex,
                            instance..instance + 1,
                        );
                        *calls += 1;
                    }
                }
            }
        }
    }

    /// Draws the shadow maps: a depth pass per cascade (into its layer) of the casters that reach
    /// it (`collect_casters`, from draw-buffer slot `first_slot`) and the characters' bodies, timed
    /// as one (`query`: the first pass's start to the last one's end).
    #[allow(clippy::too_many_arguments)]
    fn record_shadows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &shadows::Plan,
        mask: u8,
        casters: &[DrawItem],
        first_slot: u64,
        arena: &Arena,
        query: Option<usize>,
        calls: &mut u32,
        triangles: &mut u64,
    ) {
        let n = plan.cascades.len().min(self.shadow_maps.layers.len());
        let drawn: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
        for (j, &i) in drawn.iter().enumerate() {
            let timestamp_writes = self
                .timer
                .as_ref()
                .and_then(|t| t.writes_span(query, j == 0, j + 1 == drawn.len()));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow cascade"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_maps.layers[i],
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes,
                ..Default::default()
            });
            pass.set_bind_group(0, &self.shadow_maps.frame_groups[i], &[]);
            pass.set_bind_group(1, &self.draw_group, &[]);
            let mut bound: Option<(Kind, bool)> = None;
            let mut bound_page: Option<(usize, usize)> = None;
            for (k, d) in casters.iter().enumerate() {
                if d.passes & (1 << i) == 0 {
                    continue;
                }
                let key = (d.kind, shadow_fs(d));
                if bound != Some(key) {
                    pass.set_pipeline(&self.shadow_pipelines[&key]);
                    bound = Some(key);
                }
                let (mesh, ranges) = self.mesh_of(&d.mesh);
                let page = (mesh.region.format, mesh.region.page);
                if bound_page != Some(page) {
                    let buffer = arena.buffer(page.0, page.1);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint32);
                    bound_page = Some(page);
                }
                let instance = (first_slot + k as u64) as u32;
                for r in merge_ranges(ranges) {
                    *triangles += u64::from(r.len() as u32 / 3);
                    let first = mesh.first_index;
                    pass.draw_indexed(
                        first + r.start..first + r.end,
                        mesh.base_vertex,
                        instance..instance + 1,
                    );
                    *calls += 1;
                }
            }
            self.characters
                .draw_shadows(&mut pass, i == 0, calls, triangles);
        }
    }

    /// A raster scene pass (or a split pass's opaque half, `keep_depth`) into a side's targets.
    fn scene_pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        targets: &'a Targets,
        i: usize,
        ops: frame::PassOps,
        keep_depth: bool,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
    ) -> wgpu::RenderPass<'a> {
        Self::begin_scene_pass(
            encoder,
            targets,
            if i == 0 { "far" } else { "near" },
            ops,
            wgpu::LoadOp::Clear(DEPTH_CLEAR),
            keep_depth,
            timestamp_writes,
        )
    }

    /// A pass into a side's scene targets: `ops` for the colour and view depth, `depth` for the
    /// depth buffer (every scene pass clears it: each has its own projection).
    fn begin_scene_pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        targets: &'a Targets,
        label: &'static str,
        ops: frame::PassOps,
        depth: wgpu::LoadOp<f32>,
        keep_depth: bool,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
    ) -> wgpu::RenderPass<'a> {
        let clear_or_load = if ops.clear {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        } else {
            wgpu::LoadOp::Load
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: targets.scene_colour(),
                    depth_slice: None,
                    resolve_target: ops.resolve.then_some(&targets.colour.1),
                    ops: wgpu::Operations {
                        load: clear_or_load,
                        store: if ops.store_colour {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.view_depth.1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: clear_or_load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth.1,
                depth_ops: Some(wgpu::Operations {
                    load: depth,
                    store: if keep_depth {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            ..Default::default()
        })
    }

    /// A split scene pass's water half (W3): over its opaque half's colour and depth, reading the
    /// view depth (so not attaching it).
    fn water_pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        targets: &'a Targets,
        ops: frame::PassOps,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
    ) -> wgpu::RenderPass<'a> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("water"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.scene_colour(),
                depth_slice: None,
                resolve_target: ops.resolve.then_some(&targets.colour.1),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: if ops.store_colour {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth.1,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            ..Default::default()
        })
    }

    /// The chunk at a world position (tests and tools).
    pub fn has_chunk_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.terrain.chunks.contains_key(&chunk_of(x, y, z))
    }
}

/// The camera as a pass's culling sees it: where it is, its view axis, and how much farther than
/// its depth a point in the view can be (1 / the cosine of the angle out to a corner of the view).
#[derive(Clone, Copy, Debug)]
struct PassView {
    eye: V3,
    forward: V3,
    stretch: f64,
}

impl PassView {
    fn new(eye: V3, forward: V3, fov_y_deg: f64, aspect: f64) -> Self {
        let tan_y = (fov_y_deg.to_radians() / 2.0).tan();
        let tan_x = tan_y * aspect;
        Self {
            eye,
            forward,
            stretch: (1.0 + tan_x * tan_x + tan_y * tan_y).sqrt(),
        }
    }

    /// Whether the box [origin, origin + size]³ has anything a pass drawing view depths [near, far]
    /// draws. The passes clip by depth along the view axis, not by distance: a box beside the view
    /// can be farther than `far` and still in front of the far plane.
    #[cfg(test)]
    fn holds(&self, origin: V3, size: f64, near: f64, far: f64) -> bool {
        self.holds_box(origin, [size; 3], near, far)
    }

    /// [`Self::holds`] for the box [origin, origin + size] (m), sides per axis.
    fn holds_box(&self, origin: V3, size: V3, near: f64, far: f64) -> bool {
        let (mut d2, mut z_lo, mut z_hi) = (0.0, 0.0, 0.0);
        for (((o, e), f), s) in origin.iter().zip(self.eye).zip(self.forward).zip(size) {
            let lo = o - e;
            let hi = lo + s;
            let d = if lo > 0.0 {
                lo
            } else if hi < 0.0 {
                -hi
            } else {
                0.0
            };
            d2 += d * d;
            let (a, b) = (lo * f, hi * f);
            z_lo += a.min(b);
            z_hi += a.max(b);
        }
        // Nothing in the view at depth ≤ far is farther than far × stretch.
        z_lo <= far && z_hi >= near && d2.sqrt() <= far * self.stretch
    }
}

/// What the frame groups bind besides the frame uniforms: the atlas, the tile grids, the fluids
/// (written once) and, changing with the Shadows setting, the shadow maps.
struct FrameBindings {
    layout: wgpu::BindGroupLayout,
    /// The shadow passes' frame layout (the uniform, the atlas and its sampler).
    shadow_layout: wgpu::BindGroupLayout,
    atlas_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    /// The pixel-art preview's atlas samplers: nearest without mips, nearest within the mip.
    point_sampler: wgpu::Sampler,
    point_mips_sampler: wgpu::Sampler,
    tile_grid_buffer: wgpu::Buffer,
    fluid_buffer: wgpu::Buffer,
    /// The dynamic lights' block (lights.rs), written each frame.
    light_buffer: wgpu::Buffer,
    /// The water's flow around the eye (flow.rs), written when the game's current table changes.
    flow: flow::FlowGpu,
    /// The moon's baked maps (moon.rs), written once a world's bake is done.
    moon: moon::MoonGpu,
    /// The far trees' near/impostor states about the eye (tree_fade.rs), written when they change.
    tree_fade: tree_fade::TreeFadeGpu,
}

impl FrameBindings {
    /// Shadow maps of `(resolution, layers)`.
    fn shadow_maps(&self, device: &wgpu::Device, (res, layers): (u32, u32)) -> shadows::ShadowMaps {
        shadows::ShadowMaps::new(
            device,
            res,
            layers,
            &self.shadow_layout,
            (&self.atlas_view, &self.sampler),
            FRAME_FLOATS as u64 * 4,
        )
    }

    /// The distant shadows' heightmaps for a tier (none: the 1×1 stand-in).
    fn lod_maps(
        &self,
        device: &wgpu::Device,
        tier: Option<&dwell_look::lod_shadows::LodShadowTier>,
    ) -> lod_shadows::LodShadowMaps {
        lod_shadows::LodShadowMaps::new(
            device,
            tier,
            &self.shadow_layout,
            (&self.atlas_view, &self.sampler),
            FRAME_FLOATS as u64 * 4,
        )
    }

    /// The torch shadows' maps for a tier (none: the 1×1 stand-in).
    fn point_maps(
        &self,
        device: &wgpu::Device,
        tier: Option<dwell_look::lights::TorchShadowTier>,
    ) -> point_shadows::PointShadowMaps {
        point_shadows::PointShadowMaps::new(
            device,
            tier,
            &self.shadow_layout,
            (&self.atlas_view, &self.sampler),
            FRAME_FLOATS as u64 * 4,
        )
    }

    /// The frame groups of the far, near and arms passes.
    #[allow(clippy::too_many_arguments)]
    fn groups(
        &self,
        device: &wgpu::Device,
        buffers: &[wgpu::Buffer; 3],
        water_tiles: &WaterTiles,
        maps: &shadows::ShadowMaps,
        lod_maps: &lod_shadows::LodShadowMaps,
        point_maps: &point_shadows::PointShadowMaps,
        color_map: &lod_map::ColorMapGpu,
        atlas: Option<AtlasFilter>,
    ) -> [wgpu::BindGroup; 3] {
        let sampler = match atlas {
            None => &self.sampler,
            Some(AtlasFilter::Point) => &self.point_sampler,
            Some(AtlasFilter::PointMips) => &self.point_mips_sampler,
        };
        std::array::from_fn(|i| {
            let entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffers[i].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.tile_grid_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.fluid_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: lights::BINDING,
                    resource: self.light_buffer.as_entire_binding(),
                },
            ];
            let entries: Vec<_> = entries
                .into_iter()
                .chain(water_tiles.group_entries())
                .chain(maps.group_entries())
                .chain(lod_maps.group_entries())
                .chain(point_maps.group_entries())
                .chain(color_map.group_entries())
                .chain([self.flow.group_entry()])
                .chain([self.moon.group_entry()])
                .chain([self.tree_fade.group_entry()])
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame"),
                layout: &self.layout,
                entries: &entries,
            })
        })
    }
}

/// The frame group's buffers 3 and 4, written once: the tile grids and the fluid looks
/// (generated from the registry, `water::pack_fluids`: fixed per build).
pub(crate) fn frame_extras(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Buffer, wgpu::Buffer) {
    let tile_grids: Vec<f32> = dwell_mesh::tile_grids().into_iter().flatten().collect();
    let tile_grid_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("tile grids"),
        size: tile_grids.len() as u64 * 4,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&tile_grid_buffer, 0, floats(&tile_grids));
    let fluid_data = water::pack_fluids(&dwell_blocks::FLUIDS);
    let fluid_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("fluids"),
        size: (fluid_data.len() * 4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&fluid_buffer, 0, floats(&fluid_data));
    (tile_grid_buffer, fluid_buffer)
}

/// The plants' gust field repeats every this many metres (`WIND_PERIOD` in the shader): the eye's
/// position is passed modulo it.
const WIND_PERIOD: f64 = 1024.0;

/// Floats in the frame uniform block (`Frame` in shaders.rs): a matrix, the outline's and the
/// pixel-art preview's vec4s, 22 more (the lines', the clouds' disc before `eye`, then after `tan` the clouds' three and the other face's deck's
/// two, then the water's, the wind's six, the wrap and the reflections' two) and the day/night
/// cycle's block.
pub(crate) const FRAME_FLOATS: usize = 16
    + dwell_look::outline::OUTLINE_FLOATS
    + dwell_look::pixel_art::LIGHT_FLOATS
    + 27 * 4
    + LEAN_FLOATS
    + dwell_look::shafts::LIGHT_SHAFT_VEC4S * 4
    + DAY_SKY_FLOATS;

/// Floats of the weather's ground (`weather_ground_uniforms`): a vec4, then 37 vec4u of bytes.
pub(crate) const WEATHER_GROUND_FLOATS: usize = 4 + 37 * 4;

/// The frame's weather's ground (shaders.rs `weather_ground_at`): the square's corner from `eye`
/// (m), its side, 1 when it is the eye's face's; then its soil and snow bytes packed four to a u32
/// (as f32 bits). Empty (0s) without one.
pub(crate) fn weather_ground_uniforms(
    g: Option<&dwell_protocol::WeatherGround>,
    eye: [f64; 3],
    face: FaceFrame,
) -> [f32; WEATHER_GROUND_FLOATS] {
    let mut out = [0.0f32; WEATHER_GROUND_FLOATS];
    let Some(g) = g else { return out };
    let cells = usize::from(g.n) * usize::from(g.n);
    if g.face_b != face.is_b()
        || g.soil.len() != cells
        || g.snow.len() != cells
        || 2 * cells > 37 * 16
    {
        return out;
    }
    let cell = 32.0;
    out[0] = (f64::from(g.x0) * cell - eye[0]) as f32;
    out[1] = (f64::from(g.z0) * cell - eye[2]) as f32;
    out[2] = f32::from(g.n);
    out[3] = 1.0;
    let bytes: Vec<u8> = g.soil.iter().chain(&g.snow).copied().collect();
    for (w, chunk) in bytes.chunks(4).enumerate() {
        let mut v = 0u32;
        for (i, b) in chunk.iter().enumerate() {
            v |= u32::from(*b) << (8 * i);
        }
        out[4 + w] = f32::from_bits(v);
    }
    out
}

/// Floats of the tree lean's vec4s (`lean_uniforms`), just before the day/night block.
/// With the far trees' hand-over after them (`far_trees`, render/impostors.rs).
/// And the hulls' dry air (`dry_hull_uniforms`: 4 hulls × 3 vec4s) after them.
/// And the weather's ground (`weather_ground_uniforms`) after them, just before the day/night block.
pub(crate) const LEAN_FLOATS: usize = 7 * 4 + DRY_HULLS * 3 * 4 + WEATHER_GROUND_FLOATS + 4;

/// The raindrops' rings (shaders.rs `rain_ripples`, GROUND_WATER.md), the vec4 after the weather's
/// ground: the drops' schedule (dwell-look `weather::drops`) for rain `rate` (m a second): the share
/// of cycles with a drop (none in snow or on a CPU adapter), a cell (m), a cycle (s) and the cells
/// across the wrap.
pub(crate) fn rain_uniform(rate: f64, snow: bool, animated: bool) -> [f32; 4] {
    use dwell_look::weather::{WEATHER, drop_cell_m, drop_cells, drop_density};
    let w = WEATHER;
    let k = if animated {
        drop_density(&w, rate, snow)
    } else {
        0.0
    };
    [
        k as f32,
        drop_cell_m(&w) as f32,
        w.ripple_life_s as f32,
        drop_cells(&w) as f32,
    ]
}

/// The hulls whose dry air hides the water (the nearest; docs/CANNONS.md §12 H3).
pub const DRY_HULLS: usize = 4;

/// The atlas and its mipmaps, each with its side in texels: down to the level where a tile's gutter
/// is one texel wide. Filtering a smaller level at a tile's edge would reach past the gutter into
/// the neighbouring tiles and the atlas's empty (transparent) space, which a grazing view of
/// distant ground samples: a grey, see-through grid along the block edges.
fn atlas_levels() -> Vec<(Vec<u8>, usize)> {
    let mut levels = vec![(dwell_mesh::build_atlas(), dwell_mesh::ATLAS_SIZE)];
    while let Some(&(ref level, s)) = levels.last()
        && s > dwell_mesh::ATLAS_SIZE / dwell_mesh::GUTTER
    {
        levels.push((downsample(level, s), s / 2));
    }
    preserve_coverage(&mut levels);
    levels
}

/// The alpha a cutout texel must reach to be drawn (the shader's edge, 0.5).
const CUTOUT_EDGE: f64 = 127.5;

/// The share of a tile's texels at mip level (`texels`, `size`) that a cutout draw covers (alpha
/// at least the edge) with the alpha scaled by `scale`.
fn tile_coverage(texels: &[u8], size: usize, tile: usize, scale: f64) -> f64 {
    let k = dwell_mesh::ATLAS_SIZE / size;
    let cell = dwell_mesh::CELL;
    let (x0, y0) = (
        ((tile % dwell_mesh::ATLAS_CELLS) * cell + dwell_mesh::GUTTER) / k,
        ((tile / dwell_mesh::ATLAS_CELLS) * cell + dwell_mesh::GUTTER) / k,
    );
    let n = (dwell_mesh::TILE / k).max(1);
    let mut covered = 0usize;
    for y in y0..y0 + n {
        for x in x0..x0 + n {
            if f64::from(texels[(y * size + x) * 4 + 3]) * scale >= CUTOUT_EDGE {
                covered += 1;
            }
        }
    }
    covered as f64 / (n * n) as f64
}

/// Averaging alpha down the mips thins cutout texels out (a blade a texel wide averages to half
/// alpha and fails the test), so distant grass and ladders would vanish. Each level of a tile with
/// transparent texels has its alpha scaled so the share it covers matches the full-size tile's
/// (the coverage-preserving mipmaps of Castaño, 2010); opaque tiles stay untouched.
fn preserve_coverage(levels: &mut [(Vec<u8>, usize)]) {
    for (tile, name) in dwell_mesh::TILE_ORDER.iter().enumerate() {
        if !dwell_mesh::tile_has_alpha(name) {
            continue;
        }
        let want = tile_coverage(&levels[0].0, levels[0].1, tile, 1.0);
        for (texels, size) in levels.iter_mut().skip(1) {
            // Coverage grows with the scale: the smallest scale that reaches the full-size share
            // (up to 255, which lifts any texel with alpha to full).
            let (mut lo, mut hi) = (0.0f64, 255.0f64);
            for _ in 0..24 {
                let mid = 0.5 * (lo + hi);
                if tile_coverage(texels, *size, tile, mid) >= want {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            // Coverage moves in steps: take whichever side of the step lands nearer, but never the
            // side that empties the tile. At the last levels a tile is 2 × 2 texels whose alphas
            // can be all alike (the painterly ladder's), so the step goes from nothing to all:
            // "nearer" would be nothing, and distant ladders would vanish.
            let below = tile_coverage(texels, *size, tile, lo);
            let above = tile_coverage(texels, *size, tile, hi);
            let empties = below == 0.0 && want > 0.0;
            let scale = if !empties && want - below < above - want {
                lo
            } else {
                hi
            };
            let k = dwell_mesh::ATLAS_SIZE / *size;
            let cell = dwell_mesh::CELL / k;
            let (cx, cy) = (
                (tile % dwell_mesh::ATLAS_CELLS) * cell,
                (tile / dwell_mesh::ATLAS_CELLS) * cell,
            );
            for y in cy..cy + cell {
                for x in cx..cx + cell {
                    let a = &mut texels[(y * *size + x) * 4 + 3];
                    *a = (f64::from(*a) * scale).round().min(255.0) as u8;
                }
            }
        }
    }
}

/// Halves an RGBA8 sRGB image, averaging in linear light.
fn downsample(src: &[u8], size: usize) -> Vec<u8> {
    let half = (size / 2).max(1);
    // Each byte's linear light from a table: the same values as `srgb_to_linear` per texel, without
    // its `powf` for every channel of every texel (it was most of the graphics start's main-thread
    // task on the web: ~40 of ~95 ms on an M1, cold).
    let linear = srgb_linear_table();
    let to_linear = |b: u8| linear[usize::from(b)];
    let to_srgb = |l: f64| {
        let s = if l <= 0.0031308 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    };
    let mut out = vec![0u8; half * half * 4];
    for y in 0..half {
        for x in 0..half {
            for c in 0..4 {
                let at = |dx: usize, dy: usize| {
                    src[((2 * y + dy).min(size - 1) * size + (2 * x + dx).min(size - 1)) * 4 + c]
                };
                let px = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                out[(y * half + x) * 4 + c] = if c == 3 {
                    (px.iter().map(|&p| u32::from(p)).sum::<u32>() / 4) as u8
                } else {
                    to_srgb(px.iter().map(|&p| to_linear(p)).sum::<f64>() / 4.0)
                };
            }
        }
    }
    out
}

/// Each sRGB byte's linear light (`srgb_to_linear(b / 255)`).
fn srgb_linear_table() -> [f64; 256] {
    std::array::from_fn(|b| srgb_to_linear(b as f64 / 255.0))
}

impl TerrainRenderer for Renderer {
    fn set_chunk(&mut self, coord: ChunkCoord, payload: Option<&ChunkMeshes>) {
        self.set_terrain_chunk(coord, payload);
    }
    fn set_section(
        &mut self,
        id: i64,
        origin: V3,
        cell_size: f64,
        payload: Option<&SectionMeshes>,
    ) {
        self.terrain.set_section(id, origin, cell_size, payload);
    }
    fn show_sections(&mut self, visible: &[(i64, u8, Fade)]) {
        self.terrain.show_sections(visible);
    }
    fn show_stand_ins(&mut self, stand_ins: &[StandIn]) {
        self.terrain.show_stand_ins(stand_ins);
    }
    fn clear(&mut self) {
        self.terrain.clear();
    }
    fn gpu_bytes(&self) -> u64 {
        self.terrain.gpu_bytes()
    }
}

impl crate::game::Scene for Renderer {
    fn set_plumes(&mut self, prefix: &str, plumes: Vec<(String, dwell_look::plumes::PlumeSpec)>) {
        self.plumes.remove_prefixed(prefix);
        for (name, p) in plumes {
            // A full list keeps the plumes it has (the dev tools' or another source's).
            let _ = self.plumes.set(&name, p);
        }
    }
    fn draws_cards(&self) -> bool {
        cards_for(self.adapter, self.phone, self.cards_override)
    }
    fn plant_percent(&self) -> u8 {
        self.plant_percent
    }
    fn draws_far_trees(&self) -> bool {
        // Once the impostors draw the far trees the LOD sections mesh only their ground; until
        // they are ready (BUGS.md #106) the sections keep their trees.
        impostors::lod_trees(self.far_trees, self.far_drawn())
    }
    fn far_tree_reach(&mut self) -> Option<f32> {
        self.impostors_mut()
            .and_then(|i| i.far)
            .map(|f| impostors::reach(&f))
    }
    fn impostor_bakes(&mut self) -> Option<(u32, u32)> {
        let i = self.impostors_mut()?;
        if i.requested {
            return None;
        }
        i.requested = true;
        Some((
            dwell_worldgen::impostor::Config::get().layer_count(),
            i.px(),
        ))
    }
    fn impostor_layer(
        &mut self,
        layer: u32,
        centre_y: f32,
        radius: f32,
        albedo: &[u8],
        normal_depth: &[u8],
    ) {
        let queue = self.queue.clone();
        if let Some(i) = self.impostors.as_mut() {
            i.upload_layer(&queue, layer, centre_y, radius, albedo, normal_depth);
        }
    }
    fn far_tree_tile_held(&self, key: (u8, i32, i32)) -> bool {
        self.impostors.as_ref().is_some_and(|i| i.has_tile(&key))
    }
    fn far_tree_tile(&mut self, key: (u8, i32, i32), trees: &[dwell_worldgen::impostor::FarTree]) {
        if let Some(i) = self.impostors.as_mut() {
            let face = if key.0 == 1 {
                FaceFrame::B
            } else {
                FaceFrame::A
            };
            i.set_tile(face, key.1, key.2, trees);
        }
    }
    fn retain_far_tree_tiles(&mut self, keep: &dyn Fn(&(u8, i32, i32)) -> bool) {
        if let Some(i) = self.impostors.as_mut() {
            i.retain_tiles(keep);
        }
    }
    fn upload_budget_bytes(&self) -> u64 {
        streaming::StreamingBudgets::get().upload_bytes(self.phone)
    }
    fn uploads_waiting(&self) -> bool {
        !self.terrain.writes.is_empty()
    }
    fn collision_cells_per_tick(&self) -> usize {
        streaming::StreamingBudgets::get().collision_cells(self.phone)
    }
    fn collision_ahead(&self) -> dwell_physics::terrain::CollisionAhead {
        streaming::StreamingBudgets::get().collision_ahead(self.phone)
    }
    fn draws_heightfield(&self) -> bool {
        heightfield_drawn(self.water().tier().heightfield, self.heightfield_override)
    }
    fn water_tile_raw(&self, coord: ChunkCoord) -> Option<&dwell_mesh::heightfield::WaterTile> {
        self.heightfield.raw(coord)
    }
    fn set_water_tile(
        &mut self,
        coord: ChunkCoord,
        tile: Option<&dwell_mesh::heightfield::WaterTile>,
    ) {
        self.heightfield.set(coord, tile);
    }
    fn set_piece(&mut self, id: u32, meshes: Option<(&[ChunkMeshes], f64)>) {
        Renderer::set_piece(self, id, meshes);
    }
    fn show_pieces(&mut self, poses: Vec<(u32, [f64; 3], [f32; 4])>) {
        Renderer::show_pieces(self, poses);
    }
    fn set_lod_map(&mut self, map: Option<&crate::lod_map::LodMap>) {
        self.lod_map = map.filter(|_| self.lod_map_supported()).cloned();
    }
    fn set_paints(&mut self, looks: &crate::looks::Looks, own_id: u16) {
        // Your own under your id too: at the helm or defeated your whole body is drawn as a
        // player (BUGS.md #260).
        self.paint_keys = looks
            .player_keys(own_id)
            .map(|(id, k)| (u32::from(id), k))
            .collect();
        self.paint_own = looks.own().map_or(0, |(k, _)| *k);
        self.characters.set_paints(
            &self.device,
            &self.queue,
            looks.paints().map(|(k, p)| (*k, p)),
            self.paint_own,
        );
    }
    fn take_cloud_noise_request(&mut self) -> bool {
        Renderer::take_cloud_noise_request(self)
    }
    fn take_cloud_weather_request(&mut self) -> Option<dwell_look::weather_field::MapAt> {
        Renderer::take_cloud_weather_request(self)
    }
    fn cloud_weather_map(&mut self, map: Option<(dwell_look::weather_field::MapAt, &[u8])>) {
        Renderer::cloud_weather_map(self, map);
    }
    fn cloud_noise_slab(&mut self, detail: bool, z0: u32, texels: &[u8]) {
        Renderer::cloud_noise_slab(self, detail, z0, texels);
    }
    fn lod_map_tile(&mut self, ring: usize, rect: crate::lod_map::Rect, rgba: &[u8]) {
        if !self.lod_map_supported() {
            return;
        }
        if self.color_map.size <= 1 {
            // The first strip: the rings' texture, and the frame groups that bind it.
            self.color_map = lod_map::ColorMapGpu::new(&self.device, true);
            self.ensure_shadow_maps();
        }
        self.color_map.write(&self.queue, ring, rect, rgba);
    }
    fn set_player(&mut self, id: u32, view: Option<PlayerView>) {
        Renderer::set_player(self, id, view);
    }
    fn set_creatures(&mut self, creatures: Vec<(crate::creatures::CreatureView, [f32; 2])>) {
        self.characters.creatures = creatures;
    }
    fn set_arms(&mut self, arms: Option<ArmsView>) {
        Renderer::set_arms(self, arms);
    }
    fn set_placed_lights(&mut self, lights: Vec<lights::PlacedLight>) {
        Renderer::set_placed_lights(self, lights);
    }
    fn set_dry_hulls(&mut self, hulls: Vec<DryHull>) {
        Renderer::set_dry_hulls(self, hulls);
    }
    fn set_flecks(&mut self, flecks: Vec<crate::flecks::Fleck>) {
        self.flecks = flecks;
    }
    fn set_falls(&mut self, falls: Vec<dwell_world::falls::Fall>) {
        self.falls = falls;
    }
    fn set_blasts(
        &mut self,
        puffs: Vec<crate::blasts::Puff>,
        lights: Vec<dwell_look::lights::PointLight>,
    ) {
        self.puffs = puffs;
        self.flash_lights = lights;
    }
    fn set_water_flow(&mut self, texels: Vec<i8>) {
        self.frame_bindings.flow.write(&self.queue, &texels);
    }
    fn set_own_shadow(&mut self, body: Option<PlayerView>) {
        Renderer::set_own_shadow(self, body);
    }
    fn set_own_body(&mut self, body: Option<PlayerView>) {
        Renderer::set_own_body(self, body);
    }
    fn set_placed_flames(&mut self, flames: Vec<flames::PlacedFlame>) {
        Renderer::set_placed_flames(self, flames);
    }
    fn set_portal_motes(&mut self, portals: Vec<flames::PortalMotes>) {
        Renderer::set_portal_motes(self, portals);
    }
    fn set_camera(&mut self, eye: V3, yaw_deg: f64, pitch_deg: f64, face: FaceFrame, roll: f64) {
        Renderer::set_camera(self, eye, yaw_deg, pitch_deg, face, roll);
    }
    fn set_eye_fluid(&mut self, eye_fluid: Option<EyeFluid>) {
        Renderer::set_eye_fluid(self, eye_fluid);
    }
    fn set_tree_lean(&mut self, lean: Option<crate::chop::TreeLean>) {
        Renderer::set_tree_lean(self, lean);
    }
    fn set_block_shake(&mut self, shake: Option<BlockShake>) {
        Renderer::set_block_shake(self, shake);
    }
    fn set_growth_day(&mut self, day: f64) {
        Renderer::set_growth_day(self, day);
    }
    fn set_splashes(&mut self, splashes: Vec<([f64; 3], f32)>) {
        self.flames.splashes = splashes;
    }
    fn set_streaks(&mut self, streaks: Vec<[f64; 3]>) {
        self.flames.streaks = streaks;
    }
    fn look_seconds(&self) -> f64 {
        (crate::render_clock::now_ms() - self.start_ms) / 1000.0
    }
    fn set_precip(&mut self, rate: f64, snow: bool) {
        self.flames.precip = (rate, snow);
    }
    fn set_weather_ground(&mut self, g: dwell_protocol::WeatherGround) {
        crate::telemetry::add(
            "weather.ground_wet",
            g.soil.iter().filter(|&&b| b > 0).count() as f64,
        );
        crate::telemetry::add(
            "weather.ground_mm_max",
            f64::from(g.soil.iter().copied().max().unwrap_or(0)),
        );
        self.weather_ground = Some(g);
    }
    fn set_storm_cover(&mut self, cover: Option<f64>) {
        self.storm_cover = cover.map(|c| c.clamp(0.0, 1.0));
    }
    fn set_day(&mut self, day: &DayState, seconds: f64) {
        Renderer::set_day(self, day, seconds);
    }
    fn set_block_outline(&mut self, cell: Option<V3>, bounds: ([f32; 3], [f32; 3])) {
        Renderer::set_block_outline(self, cell, bounds);
    }
    fn set_block_outline_turned(
        &mut self,
        origin: Option<V3>,
        bounds: ([f32; 3], [f32; 3]),
        rotation: [f32; 4],
    ) {
        Renderer::set_block_outline_turned(self, origin, bounds, rotation);
    }
    fn set_region_boxes(&mut self, boxes: &[RegionBox]) {
        Renderer::set_region_boxes(self, boxes);
    }
    fn set_brush_outline(&mut self, outline: Option<&BrushOutline>) {
        Renderer::set_brush_outline(self, outline);
    }
    fn set_debug_lines(&mut self, lines: Option<&[Line]>) {
        Renderer::set_debug_lines(self, lines);
    }
    fn set_water_debug_boxes(&mut self, v: Option<&dwell_protocol::WaterDebug>) {
        Renderer::set_water_debug_boxes(self, v);
    }
    fn set_fov(&mut self, fov_y_deg: Option<f64>) {
        Renderer::set_fov(self, fov_y_deg);
    }
    fn set_wind(&mut self, wind: WindView) {
        Renderer::set_wind(self, wind);
    }
    fn set_magnification(&mut self, magnification: f64) {
        Renderer::set_magnification(self, magnification);
    }
    fn stats(&self) -> RenderStats {
        Renderer::stats(self)
    }
}

#[cfg(test)]
mod tests {

    // face-a-only: packs a square for the eye's own face (other faces' covered below).
    #[test]
    fn the_weather_ground_packs_its_corner_and_bytes_and_only_for_its_face() {
        let g = dwell_protocol::WeatherGround {
            face_b: false,
            x0: 10,
            z0: -2,
            n: 2,
            soil: vec![1, 2, 3, 4],
            snow: vec![5, 6, 7, 8],
        };
        let eye = [330.0, 700.0, -50.0];
        let u = weather_ground_uniforms(Some(&g), eye, FaceFrame::A);
        assert_eq!(&u[..4], &[320.0 - 330.0, -64.0 + 50.0, 2.0, 1.0]);
        assert_eq!(u[4].to_bits(), 0x0403_0201);
        assert_eq!(u[5].to_bits(), 0x0807_0605);
        assert_eq!(
            weather_ground_uniforms(Some(&g), eye, FaceFrame::B)[3],
            0.0,
            "another face's"
        );
        assert_eq!(weather_ground_uniforms(None, eye, FaceFrame::A)[3], 0.0);
    }

    #[test]
    fn a_chunk_draws_its_facing_groups_with_neighbours_merged() {
        // face-a-only: index ranges, no up or down.
        // [0] all, then +X 0..6, −X 6..9, +Y 9..30, −Y none, +Z 30..36, −Z 36..42, other 42..45,
        // and the trees' logs 45..51.
        let parts = vec![
            0..51,
            0..6,
            6..9,
            9..30,
            30..30,
            30..36,
            36..42,
            42..45,
            45..51,
        ];
        // +X, +Y, +Z and the other: +Y and +Z are neighbours (−Y between them is empty).
        assert_eq!(
            super::facing_draws(&parts, 0b101_0101),
            vec![0..6, 9..36, 42..45]
        );
        // With the trees' logs (near the trees): merged onto the other group.
        assert_eq!(
            super::facing_draws(&parts, 0b1101_0101),
            vec![0..6, 9..36, 42..51]
        );
        // Every group but no logs (past the hand-over): all but the logs.
        assert_eq!(super::facing_draws(&parts, 0b0111_1111), vec![0..45]);
        // Everything, or a mesh without groups: one draw of it all.
        assert_eq!(super::facing_draws(&parts, u8::MAX), vec![0..51]);
        assert_eq!(super::facing_draws(&parts[..1], 0b100_0000), vec![0..51]);
    }

    #[test]
    fn interleave_puts_each_vertex_streams_in_order() {
        // face-a-only: vertex layout, no up or down.
        let p = [0.0, 1.0, 2.0, 10.0, 11.0, 12.0];
        let uv = [3.0, 4.0, 13.0, 14.0];
        let l = [5.0, 15.0, 99.0]; // a longer stream: its extra is left out
        assert_eq!(
            super::interleave(&[(&p, 3), (&uv, 2), (&l, 1)]),
            vec![
                0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0
            ]
        );
        assert!(super::interleave(&[]).is_empty());
        assert!(super::interleave(&[(&[], 3)]).is_empty());
    }

    #[test]
    fn the_far_pass_keeps_the_moons_near_mesh_from_home_high_up() {
        // face-a-only: `far_pass_near` takes face-local heights and a distance, no face.
        // BUGS.md #149: from home's grid ~600 km up the moon's orbit, 20 km from its near mesh
        // (a piece, its far disc off inside `farM`), the far pass's near plane sat at
        // 0.8 × (600 km − 1024 m) ≈ 479 km and clipped the whole mesh: the moon drew nothing.
        let eye_y = 600_000.0;
        let nearest = 20_000.0;
        let near = far_pass_near(eye_y, f64::NEG_INFINITY, nearest);
        assert!(
            near < nearest,
            "near plane {near} m clips the moon {nearest} m off"
        );
        assert!(near >= NEAR_SPLIT * 0.95);
        // Inside a piece's sphere (on the moon, its mesh round the eye): the split's.
        assert_eq!(
            far_pass_near(eye_y, f64::NEG_INFINITY, 0.0),
            NEAR_SPLIT * 0.95
        );
        // A piece farther than the altitude changes nothing.
        let far = far_pass_near(5300.0, 600.0, 1.0e9);
        assert!((far - 0.8 * (5300.0 - TERRAIN_TOP_M)).abs() < 1e-9);
    }

    #[test]
    fn the_far_pass_keeps_terrain_drawn_over_the_default_top_from_above_it() {
        // face-a-only: `far_pass_near` takes face-local heights; `drawn_top` maps them through
        // the viewer's FaceFrame.
        // BUGS.md #68: 300 m over the tall peak's ~4400 m rim (sections drawn up to 4608 m) the far
        // pass's near plane sat at 0.8 × (5300 − 1024) = 3421 m, clipping the cone 0.9–2 km away:
        // a hole to the sky round the crater. Red before: the drawn terrain was not considered.
        let near = far_pass_near(5300.0, 4608.0, f64::INFINITY);
        // Nearer than the summit, or the near pass's own (which draws it).
        let summit = 5300.0 - 4608.0;
        assert!(
            near <= f64::max(summit, NEAR_SPLIT * 0.95),
            "near plane {near} m clips the summit"
        );
        // Over the default terrain (nothing drawn above the default top) it still moves out.
        assert!(
            (far_pass_near(5300.0, 600.0, f64::INFINITY) - 0.8 * (5300.0 - TERRAIN_TOP_M)).abs()
                < 1e-9
        );
        assert!(
            (far_pass_near(5300.0, f64::NEG_INFINITY, f64::INFINITY)
                - 0.8 * (5300.0 - TERRAIN_TOP_M))
                .abs()
                < 1e-9
        );
        // From 8 km over that summit: out past the split, short of the summit.
        let high = far_pass_near(12_608.0, 4608.0, f64::INFINITY);
        assert!(high > NEAR_SPLIT && high < 8000.0, "{high}");
        // Near the ground, the split's.
        assert_eq!(
            far_pass_near(300.0, 290.0, f64::INFINITY),
            NEAR_SPLIT * 0.95
        );
    }
    use super::*;

    #[test]
    fn the_heightfield_override_wins_over_the_tier() {
        assert!(!heightfield_drawn(false, None));
        assert!(heightfield_drawn(true, None));
        assert!(heightfield_drawn(false, Some(true)));
        assert!(!heightfield_drawn(true, Some(false)));
    }

    #[test]
    fn loose_items_alone_do_not_redraw_the_far_shadow_cascades() {
        // Owner, 2026-11-08: adventure ran slower than creative. Its loose items (ADR 0066) lie
        // spinning for minutes, and as falling pieces they made every far cascade a moving one,
        // drawn again every `refreshFrames` for as long as any lay anywhere in the world.
        let item = (
            crate::loose_items::ID_BASE | 7,
            [0.0; 3],
            [0.0, 0.0, 0.0, 1.0],
        );
        let body = (42, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        let none = |_: u32| None;
        assert!(moving_casters(std::iter::empty(), &[], &none).is_empty());
        assert!(
            moving_casters(std::iter::empty(), &[item], &none).is_empty(),
            "a loose item is not a moving caster"
        );
        assert_eq!(
            moving_casters(std::iter::empty(), &[item, body], &|_| Some(3.0)),
            vec![([0.0; 3], [3.0; 3])],
            "a falling body is, its box its radius"
        );
        assert_eq!(
            moving_casters([[5.0, 1.0, 2.0]].into_iter(), &[item], &none),
            vec![([5.0, 1.0, 2.0], BODY_CASTER_HALF)],
            "another player is, a box about the feet"
        );
    }

    #[test]
    fn outlines_are_a_constant_number_of_pixels_wide_near_and_far() {
        // Owner, 2026-11-06: outlines scaled by screen size, not world size, so far ones read.
        // Before, lines were 1-device-pixel LineLists (half a CSS pixel on a 2x screen).
        let (w, h, ratio) = (1600.0, 900.0, 2.0);
        let width = line_width_px(ratio);
        assert_eq!(width, LINE_WIDTH_CSS_PX * 2.0);
        assert_eq!(line_width_px(0.25), 1.0, "never under a pixel");
        let proj = camera::perspective_reversed(70.0, w / h, NEAR_PLANE, NEAR_SPLIT);
        let clip = |p: [f64; 3]| -> [f64; 4] {
            std::array::from_fn(|r| {
                (0..4)
                    .map(|k| f64::from(proj[k][r]) * [p[0], p[1], p[2], 1.0][k])
                    .sum()
            })
        };
        let px = |c: [f64; 4]| [c[0] / c[3] * w / 2.0, c[1] / c[3] * h / 2.0];
        for depth in [2.0, 20.0, 250.0] {
            for (from, to) in [([-1.0, 0.3], [1.0, 0.3]), ([0.2, -1.0], [0.5, 1.0])] {
                let a = clip([from[0], from[1], -depth]);
                let b = clip([to[0], to[1], -depth]);
                let (l, r) = (
                    px(line_corner(a, b, 1.0, [w, h], width)),
                    px(line_corner(a, b, -1.0, [w, h], width)),
                );
                let across = (l[0] - r[0]).hypot(l[1] - r[1]);
                assert!((across - width).abs() < 1e-6, "{depth} m: {across} px");
                // Half a width out past the end (a square cap): the corners close a box's edges.
                let (pa, pb) = (px(a), px(b));
                let mid = [(l[0] + r[0]) / 2.0, (l[1] + r[1]) / 2.0];
                let out = (mid[0] - pa[0]).hypot(mid[1] - pa[1]);
                assert!((out - width / 2.0).abs() < 1e-6, "{out}");
                let ab = (pa[0] - pb[0]).hypot(pa[1] - pb[1]);
                assert!((mid[0] - pb[0]).hypot(mid[1] - pb[1]) > ab);
            }
        }
    }

    #[test]
    fn a_line_mesh_is_a_quad_a_segment_with_its_other_ends_and_sides() {
        let c = [1.0, 0.5, 0.0];
        let (v, idx) = line_quads(&[([0.0; 3], c), ([1.0, 2.0, 3.0], c)]);
        assert_eq!(v.len(), 4 * 10, "the Line stride's floats");
        assert_eq!(STRIDES[Kind::Line as usize], 4 * 10);
        assert_eq!(idx, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(&v[6..10], &[1.0, 2.0, 3.0, 1.0], "a's corner names b");
        assert_eq!(&v[26..30], &[0.0, 0.0, 0.0, 1.0], "b's corner names a");
    }

    #[test]
    fn a_falling_pieces_shadow_identity_is_its_id_and_part_not_its_pose() {
        // docs/FELLING.md §3, docs/DEV_TOOLS.md "Blasts and floods (M1 Air)": a moving piece is a
        // moving caster (a kept far cascade refreshed every `refreshFrames`); with its pose in its
        // identity every flying piece redrew a far cascade every frame. Coming and going still
        // changes the identities.
        let a = piece_shadow_tag(4, 0);
        assert_eq!(a, piece_shadow_tag(4, 0));
        assert_ne!(a, piece_shadow_tag(4, 1));
        assert_ne!(a, piece_shadow_tag(5, 0));
    }

    /// Every `Kind` indexes `STRIDES` (the arena's formats) with its own format's stride: a kind
    /// inserted without its stride shifted the later kinds (fluids read the cutout's stride, and
    /// cutout meshes indexed past the end and panicked in `Arena::upload`).
    /// A fluid mesh's vertices carry the flood light (the water in a cave is dark, docs/DAY_NIGHT.md
    /// §11), at the Fluid stride; LOD water, which has none, is lit as open sky.
    #[test]
    fn fluid_vertices_carry_the_flood_light() {
        let p = [0.0f32; 6];
        let n = [0.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        let c = [0.5f32; 6];
        let stride = (STRIDES[Kind::Fluid as usize] / 4) as usize;
        // the flood light, then the glide's rise (render/water_glide.rs) last
        let lit = fluid_vertices(&p, &n, &c, &[0.0, 0.0], &[0.2, 0.0, 0.4, 0.1], &[0.5]);
        assert_eq!(lit.len(), 2 * stride);
        assert_eq!(&lit[stride - 3..stride], &[0.2, 0.0, 0.5]);
        assert_eq!(
            &lit[2 * stride - 3..],
            &[0.4, 0.1, 0.0],
            "a missing rise is none"
        );
        let open = fluid_vertices(&p, &n, &c, &[], &[], &[]);
        assert_eq!(open.len(), 2 * stride);
        assert_eq!(
            &open[stride - 4..stride],
            &[dwell_mesh::NO_FLUID, 1.0, 0.0, 0.0]
        );
    }

    #[test]
    fn halves_and_unorm16s_pack_as_the_gpu_reads_them() {
        // face-a-only: number formats. The 60 fps pass (2026-11-15): a cutout's uv as float16x2,
        // every tile rectangle as unorm16x4.
        for (v, bits) in [
            (0.0f32, 0x0000u32),
            (1.0, 0x3c00),
            (-1.0, 0xbc00),
            (2.5, 0x4100),
            (0.5, 0x3800),
            (3.0 + 1.0 / 1024.0, 0x4201),
            (65504.0, 0x7bff),
            (1e9, 0x7bff),
        ] {
            assert_eq!(super::f16_bits(v), bits, "{v}");
        }
        let b = super::unorm16x2(0.0, 1.0).to_bits();
        assert_eq!((b & 0xffff, b >> 16), (0, 0xffff));
        let b = super::unorm16x2(0.25, 0.75).to_bits();
        assert_eq!((b & 0xffff, b >> 16), (16384, 49151));
    }

    #[test]
    fn every_kind_has_its_own_stride() {
        let ghost = 4 * (3 + 3);
        for (kind, stride) in [
            (Kind::Terrain, 4 * (3 + 1 + 3 + 2 + 2 + 1 + 1)),
            (Kind::Flat, 4 * (3 + 3 + 3)),
            (Kind::Line, 4 * (3 + 3 + 3 + 1)),
            (Kind::Ghost, ghost),
            (Kind::Fluid, 4 * (3 + 3 + 3 + 1 + 2 + 1)),
            (Kind::Cutout, 4 * (3 + 1 + 1 + 1 + 2 + 4 + 1)),
        ] {
            assert_eq!(STRIDES.get(kind as usize), Some(&stride), "{kind:?}");
        }
    }

    /// The terrain and cutout meshes' interleaved vertices are their format's stride (the flood
    /// light's stream was added to the layouts but not to `STRIDES`: meshes were drawn torn).
    #[test]
    fn textured_vertices_are_their_formats_stride() {
        let stone = dwell_blocks::require("dwell:stone[flooded=false]");
        let grass = dwell_blocks::require("dwell:tall_grass");
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        padded[dwell_mesh::padded_index(1, 1, 1)] = stone;
        padded[dwell_mesh::padded_index(1, 2, 1)] = grass;
        let m = dwell_mesh::mesh_chunk(&padded, false).expect("meshed");
        for (kind, mesh) in [(Kind::Terrain, &m.opaque), (Kind::Cutout, &m.cutout)] {
            let count = mesh.positions.len() / 3;
            assert!(count > 0, "{kind:?}");
            let floats = textured_vertices(mesh, kind).len();
            assert_eq!(
                (4 * floats / count) as u64,
                STRIDES[kind as usize],
                "{kind:?}"
            );
        }
    }

    #[test]
    fn cutout_colours_pack_into_bytes_over_a_scale() {
        // WORK_QUEUE item 32: a cutout's colour is unorm8x4, rgb over 1 + 3a (tints can pass 1).
        let unorm = |b: u32| f32::from(b as u8) / 255.0;
        let decode = |f: f32| {
            let bits = f.to_bits();
            let scale = 1.0 + 3.0 * unorm(bits >> 24);
            [0, 1, 2].map(|a| unorm(bits >> (8 * a)) * scale)
        };
        for c in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.31, 0.62, 0.12],
            [1.35, 0.9, 0.4],
            [2.5, 3.9, 0.01],
            [4.0, 4.0, 4.0],
        ] {
            let top = c.iter().fold(0.0f32, |m, v| m.max(*v));
            let step = top.max(1.0) / 255.0;
            let got = decode(scaled_rgb(c));
            for a in 0..3 {
                assert!(
                    (got[a] - c[a]).abs() <= 0.5 * step + 1e-5,
                    "{c:?} channel {a}: {got:?}"
                );
            }
            if top <= 1.0 {
                assert_eq!(scaled_rgb(c).to_bits() >> 24, 0, "no scale within 0–1");
            }
        }
        // Past the range: capped, not wrapped.
        let got = decode(scaled_rgb([9.0, 0.5, 0.0]));
        assert!((got[0] - SCALED_RGB_MAX).abs() < 1e-5 && (got[1] - 0.5).abs() < 0.01);
    }

    #[test]
    fn cutout_tiles_and_fades_are_the_same_at_a_triangles_corners() {
        // both-faces: checks each face's own mesh. `cutout_vs` passes the tile and the plant's fade
        // to the fragments flat (WORK_QUEUE item 32): every triangle's corners must agree.
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        for (name, at) in [
            ("dwell:leaves", (3, 3, 3)),
            ("dwell:leaves", (3, 4, 3)),
            ("dwell:leaves", (4, 4, 3)),
            ("dwell:stone[flooded=false]", (6, 1, 6)),
            ("dwell:tall_grass", (6, 2, 6)),
        ] {
            padded[dwell_mesh::padded_index(at.0, at.1, at.2)] = dwell_blocks::require(name);
        }
        for mirrored in [false, true] {
            let m = dwell_mesh::mesh_chunk(&padded, mirrored)
                .expect("meshed")
                .cutout;
            assert!(!m.indices.is_empty());
            for t in m.indices.chunks_exact(3) {
                let first = t[0] as usize;
                for &k in &t[1..] {
                    let k = k as usize;
                    assert_eq!(m.tiles[4 * k..4 * k + 4], m.tiles[4 * first..4 * first + 4]);
                    assert_eq!(
                        m.plants[4 * k + 2..4 * k + 4],
                        m.plants[4 * first + 2..4 * first + 4]
                    );
                }
            }
        }
    }

    /// The cutout's packed vertex (WORK_QUEUE item 32, 92 → 64 bytes): the normal's direction
    /// as snorm bytes, the colour over its scale and the light, flood light and bare flag as unorm
    /// bytes, each in its float's slot as the pipeline reads them, within one 8-bit step of the
    /// mesher's values; on both faces' meshes (face B's normals mirrored by the mesher before the
    /// packing).
    #[test]
    fn terrain_and_cutout_vertices_pack_normal_and_light_into_bytes() {
        // both-faces: compares each face's packed normals with its own mesh's.
        let leaves = dwell_blocks::require("dwell:leaves");
        let grass = dwell_blocks::require("dwell:tall_grass");
        let stone = dwell_blocks::require("dwell:stone[flooded=false]");
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        padded[dwell_mesh::padded_index(3, 3, 3)] = leaves;
        padded[dwell_mesh::padded_index(3, 4, 3)] = leaves;
        padded[dwell_mesh::padded_index(6, 1, 6)] = stone;
        padded[dwell_mesh::padded_index(6, 2, 6)] = grass;
        for mirrored in [false, true] {
            let m = dwell_mesh::mesh_chunk(&padded, mirrored)
                .expect("meshed")
                .cutout;
            let count = m.positions.len() / 3;
            assert!(count > 0);
            let stride = (STRIDES[Kind::Cutout as usize] / 4) as usize;
            let v = textured_vertices(&m, Kind::Cutout);
            assert_eq!(v.len(), count * stride);
            let snorm = |b: u32| f32::from(b as u8 as i8) / 127.0;
            let unorm = |b: u32| f32::from(b as u8) / 255.0;
            let mut bare = [false; 2];
            for k in 0..count {
                let at = &v[k * stride..(k + 1) * stride];
                assert_eq!(&at[0..3], &m.positions[3 * k..3 * k + 3], "position");
                let n = &m.normals[3 * k..3 * k + 3];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let bits = at[3].to_bits();
                for (a, c) in n.iter().enumerate() {
                    let got = snorm(bits >> (8 * a));
                    assert!((got - c / len).abs() <= 0.5 / 127.0 + 1e-6, "normal {a}");
                }
                assert_eq!(bits >> 24, 0, "w");
                let bits = at[4].to_bits();
                let scale = 1.0 + 3.0 * unorm(bits >> 24);
                for (a, c) in m.colors[3 * k..3 * k + 3].iter().enumerate() {
                    let got = unorm(bits >> (8 * a)) * scale;
                    assert!((got - c).abs() <= 0.5 / 255.0 * scale + 1e-6, "colour {a}");
                }
                // The uv as halves (float16x2), then the tile (unorm16x4) and the plant.
                let half = |h: u32| {
                    let (e, f) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
                    let v = if e == 0 {
                        f / 1024.0 * 2f32.powi(-14)
                    } else {
                        (1.0 + f / 1024.0) * 2f32.powi(e as i32 - 15)
                    };
                    if h & 0x8000 != 0 { -v } else { v }
                };
                assert_eq!(&at[8..12], &m.plants[4 * k..4 * k + 4], "plant");
                let uv = at[5].to_bits();
                for (a, want) in m.uvs[2 * k..2 * k + 2].iter().enumerate() {
                    let got = half(if a == 0 { uv & 0xffff } else { uv >> 16 });
                    assert!((got - want).abs() <= want.abs() / 1024.0 + 1e-4, "uv {a}");
                }
                let bits = at[12].to_bits();
                let want = [
                    m.light[k].clamp(0.0, 1.0),
                    m.flood[2 * k],
                    m.flood[2 * k + 1],
                ];
                for (a, w) in want.iter().enumerate() {
                    assert!(
                        (unorm(bits >> (8 * a)) - w).abs() <= 0.5 / 255.0 + 1e-6,
                        "lit {a}"
                    );
                }
                let b = unorm(bits >> 24);
                assert_eq!(b > 0.5, m.bare[k] > 0.5, "bare");
                bare[usize::from(b > 0.5)] = true;
            }
            assert_eq!(
                bare,
                [true, true],
                "both kinds of cutout (leaves inked, grass bare)"
            );
            // The terrain's: the same normal and light bytes, no bare flag, the crack last.
            let t = dwell_mesh::mesh_chunk(&padded, mirrored)
                .expect("meshed")
                .opaque;
            let stride = (STRIDES[Kind::Terrain as usize] / 4) as usize;
            let v = textured_vertices(&t, Kind::Terrain);
            assert_eq!(v.len(), t.positions.len() / 3 * stride);
            for k in 0..t.positions.len() / 3 {
                let at = &v[k * stride..(k + 1) * stride];
                let n = &t.normals[3 * k..3 * k + 3];
                for (a, c) in n.iter().enumerate() {
                    let got = snorm(at[3].to_bits() >> (8 * a));
                    assert!((got - c).abs() <= 0.5 / 127.0 + 1e-6, "terrain normal {a}");
                }
                // After the tile (unorm16x4: two slots).
                let bits = at[11].to_bits();
                let want = [
                    t.light[k].clamp(0.0, 1.0),
                    t.flood[2 * k],
                    t.flood[2 * k + 1],
                    0.0,
                ];
                for (a, w) in want.iter().enumerate() {
                    assert!(
                        (unorm(bits >> (8 * a)) - w).abs() <= 0.5 / 255.0 + 1e-6,
                        "terrain lit {a}"
                    );
                }
            }
        }
    }

    /// A cracked face's overlay (docs/BLOCK_DAMAGE.md §6.3) reaches the terrain buffer bit for
    /// bit in the vertex's last slot (the pipeline reads it as unorm8x4); a mesh without the stream
    /// fills it with "none" (0).
    #[test]
    fn terrain_vertices_carry_the_crack_bytes() {
        let stone = dwell_blocks::require("dwell:stone");
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        padded[dwell_mesh::padded_index(2, 2, 2)] = stone;
        let view = dwell_protocol::damage::DamageView {
            fraction: 255,
            marks: vec![dwell_protocol::damage::HitMark::at(2, [128, 255, 128])],
        };
        let m = dwell_mesh::mesh_chunk_damaged(
            &padded,
            &[],
            false,
            [0, 0, 0],
            &[],
            None,
            Default::default(),
            &[([2, 2, 2], view)],
        )
        .expect("meshed")
        .opaque;
        let stride = (STRIDES[Kind::Terrain as usize] / 4) as usize;
        let v = textured_vertices(&m, Kind::Terrain);
        assert_eq!(m.cracks.len(), m.positions.len() / 3);
        for (k, &c) in m.cracks.iter().enumerate() {
            assert_ne!(c >> 16 & 0xff, 0, "every face of the cracked cell");
            assert_eq!(v[k * stride + stride - 1].to_bits(), c);
        }
        // A stream short of the vertices (BUGS.md #74) keeps the cracks it has.
        let mut short = m.clone();
        short.cracks.truncate(4);
        let v = textured_vertices(&short, Kind::Terrain);
        for k in 0..m.cracks.len() {
            let want = if k < 4 { m.cracks[k] } else { 0 };
            assert_eq!(v[k * stride + stride - 1].to_bits(), want);
        }
        let plain = dwell_mesh::mesh_chunk(&padded, false)
            .expect("meshed")
            .opaque;
        assert!(plain.cracks.is_empty());
        let v = textured_vertices(&plain, Kind::Terrain);
        assert!(v.chunks_exact(stride).all(|x| x[stride - 1].to_bits() == 0));
    }

    #[test]
    fn the_water_uniform_carries_the_eye_fluid_and_the_water_quality() {
        let a = FaceFrame::A;
        let cpu = WaterQuality::cpu();
        assert_eq!(
            water_uniform(None, 0.0, a, cpu),
            [0.0, 0.0, 0.0, cpu.bits()]
        );
        let medium = WaterQuality::named("medium").unwrap();
        let e = EyeFluid {
            fluid: 0,
            surface_y: -12.125,
            under: true,
        };
        // 2 m under: the whole view under the surface, the cheap path.
        assert_eq!(
            water_uniform(Some(e), -14.125, a, medium),
            [1.0, 0.0, -12.125, medium.bits()]
        );
        // w: the tier's switches (bit 0 reads the scene).
        assert_eq!(water_uniform(None, 0.0, a, medium)[3] as u32 & 1, 1);
    }

    dwell_world::both_faces!(
        fn the_waterline_splits_the_view_only_near_the_surface(f: FaceFrame) {
            // Face-local: the surface at 10.875; the eye 2 m under, 5 cm under, 5 cm over it.
            let surface = f.y(10.875);
            let e = |under: bool| EyeFluid {
                fluid: dwell_blocks::fluid("dwell:water").expect("water"),
                surface_y: surface,
                under,
            };
            let x = |under: bool, eye: f64| {
                water_uniform(Some(e(under)), f.y(eye), f, WaterQuality::cpu())[0]
            };
            assert_eq!(x(true, 8.875), 1.0, "deep: all under");
            assert_eq!(x(true, 10.825), 2.0, "just under: split per pixel");
            assert_eq!(x(false, 10.925), 3.0, "just over: split per pixel");
        }
    );

    #[test]
    fn draw_order_opaque_near_to_far_by_pipeline_then_water_far_to_near_then_lines() {
        let item = |kind: Kind, water: bool, dist: f32, page: usize| DrawItem {
            kind,
            water,
            no_depth: false,
            offset: [dist, 0.0, 0.0, 1.0],
            clip: None,
            fade: 0.0,
            tint: [1.0; 4],
            rotation: NO_ROTATION,
            quat: IDENTITY_QUAT,
            mesh: DrawMesh::Outline,
            page,
            passes: 1,
            key: 0,
        };
        let mut items = [
            item(Kind::Line, false, 1.0, 0),
            item(Kind::Flat, true, 5.0, 0),
            item(Kind::Flat, false, 50.0, 1),
            item(Kind::Terrain, false, 30.0, 0),
            item(Kind::Flat, true, 50.0, 0),
            item(Kind::Flat, false, 20.0, 1),
            item(Kind::Terrain, false, 10.0, 0),
            item(Kind::Flat, false, 90.0, 0),
        ];
        for d in &mut items {
            d.key = draw_order(d);
        }
        items.sort_by_key(|d| d.key);
        let got: Vec<(bool, f32, usize)> = items
            .iter()
            .map(|d| (d.water, d.offset[0], d.page))
            .collect();
        assert_eq!(
            got,
            vec![
                (false, 10.0, 0), // terrain, near to far
                (false, 30.0, 0),
                (false, 90.0, 0), // flat, page 0 then page 1, each near to far
                (false, 20.0, 1),
                (false, 50.0, 1),
                (true, 50.0, 0), // water far to near
                (true, 5.0, 0),
                (false, 1.0, 0), // lines last
            ]
        );
    }

    #[test]
    fn touching_index_ranges_draw_as_one() {
        assert_eq!(
            merge_ranges(vec![0..6, 6..9, 9..9, 12..15, 15..18]),
            vec![0..9, 12..18]
        );
        assert!(merge_ranges(vec![3..3, 5..5]).is_empty());
    }

    #[test]
    fn streams_interleave_vertex_by_vertex() {
        let p = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let uv = [7.0, 8.0, 9.0, 10.0];
        assert_eq!(
            interleave(&[(&p, 3), (&uv, 2)]),
            vec![1.0, 2.0, 3.0, 7.0, 8.0, 4.0, 5.0, 6.0, 9.0, 10.0]
        );
    }

    #[test]
    fn the_tall_grass_and_far_trees_settings_reach_the_meshers() {
        // WORK_QUEUE item 30: Graphics → Tall grass and Far trees (red before them: the renderer
        // had no such switches, every plant and far tree was meshed whatever the settings).
        use crate::game::Scene;
        let mut r = noop_renderer();
        // The impostors aren't ready (nothing baked, BUGS.md #106): the sections keep their trees.
        assert_eq!((r.plant_percent(), r.draws_far_trees()), (100, true));
        r.set_impostors_override(Some(false));
        assert!(
            r.draws_far_trees(),
            "?impostors=0: the sections' tree cells"
        );
        r.set_impostors_override(None);
        r.set_terrain_detail(0.4, false);
        assert_eq!((r.plant_percent(), r.draws_far_trees()), (40, false));
        r.set_terrain_detail(f64::NAN, true);
        assert_eq!(r.plant_percent(), 100);
        assert_eq!(plant_percent_of(-1.0), 0);
        assert_eq!(plant_percent_of(3.0), 100);
    }

    #[test]
    fn the_near_crowns_and_lod_trees_stay_until_the_impostors_are_ready() {
        // face-a-only: the gate's ready/unready switch, not its face crossing (`impostors::ready`
        // keys tiles by the eye's face through `FaceFrame::point`).
        // BUGS.md #106 (red before: with the Far trees tier "on" the frame dropped every leaf past
        // the hand-over and the LOD sections their trees, though no impostor had been baked or
        // placed, so every far tree was a bare trunk).
        use crate::game::Scene;
        let mut r = noop_renderer();
        let reach = r.far_tree_reach().expect("the tier draws impostors");
        assert!(reach > 0.0);
        let unready = |r: &Renderer| {
            (
                r.far_uniform(),
                impostors::cutout_reach(r.far_drawn()),
                r.draws_far_trees(),
            )
        };
        assert_eq!(
            unready(&r),
            ([0.0; 4], None, true),
            "no atlas, no instances: the leaves to the full-detail distance, the LOD's trees kept"
        );
        assert!(!r.impostor_status().ready);
        // Every tile about the eye in, with trees, but the atlas not baked: still not ready.
        let c = dwell_worldgen::impostor::Config::get();
        let far = r.impostors.as_ref().and_then(|i| i.far).expect("on");
        let tree = dwell_worldgen::impostor::FarTree {
            anchor: [0, 100, 0],
            species: 0,
            seed: 1,
            stage: 7,
            stem: [0, 100, 0],
            stem_cells: 4,
            columns: [-4, -4, 4, 4],
            rows: [100, 140],
        };
        let local = r.face.point(r.eye);
        for (i, k) in impostors::tiles_within([local[0], local[2]], impostors::ready_radius(&far)) {
            r.far_tree_tile((u8::from(r.face.is_b()), i, k), &[tree]);
        }
        assert!(unready(&r).2, "instances without the atlas");
        // The atlas baked (every layer at the atlas's size): now the impostors draw them.
        let px = r.impostors.as_ref().unwrap().px();
        let n = c.views.len() as u32;
        let cols = (n as f32).sqrt().ceil() as u32;
        let bytes = vec![0u8; (cols * px * n.div_ceil(cols) * px * 4) as usize];
        for layer in 0..c.layer_count() - 1 {
            r.impostor_layer(layer, 3.0, 4.0, &bytes, &bytes);
        }
        assert!(r.far_drawn().is_none(), "one layer short");
        // A layer of the wrong size is dropped, and said so.
        r.impostor_layer(c.layer_count() - 1, 3.0, 4.0, &bytes[4..], &bytes[4..]);
        assert!(r.far_drawn().is_none());
        assert!(!r.impostor_status().last_error.is_empty());
        r.impostor_layer(c.layer_count() - 1, 3.0, 4.0, &bytes, &bytes);
        assert_eq!(r.far_drawn(), Some(far));
        assert_eq!(r.far_uniform()[3], 1.0);
        assert!(!r.draws_far_trees(), "the impostors draw the far trees");
        let st = r.impostor_status();
        assert!(
            st.ready && st.baked == c.layer_count() && st.instances > 0,
            "{st:?}"
        );
    }

    #[test]
    fn software_adapters_draw_without_multisampling() {
        assert_eq!(samples_for(wgpu::DeviceType::Cpu, SAMPLES), 1);
        // The tier table (shared/look/leaves.json `cards.tiers`): a desktop GPU meshes them; a
        // phone page (owner, 2026-11-11: ~23 fps on an iPhone) and a CPU adapter do not.
        assert!(!cards_for(wgpu::DeviceType::Cpu, false, None));
        assert!(!cards_for(wgpu::DeviceType::Cpu, true, None));
        assert!(cards_for(wgpu::DeviceType::DiscreteGpu, false, None));
        assert!(cards_for(wgpu::DeviceType::IntegratedGpu, false, None));
        assert!(!cards_for(wgpu::DeviceType::IntegratedGpu, true, None));
        // `?cards=` wins over the tier either way.
        assert!(cards_for(wgpu::DeviceType::IntegratedGpu, true, Some(true)));
        assert!(!cards_for(
            wgpu::DeviceType::DiscreteGpu,
            false,
            Some(false)
        ));
        assert_eq!(samples_for(wgpu::DeviceType::DiscreteGpu, SAMPLES), SAMPLES);
        assert_eq!(
            samples_for(wgpu::DeviceType::IntegratedGpu, SAMPLES),
            SAMPLES
        );
    }

    #[test]
    fn a_cpu_adapter_draws_no_clouds() {
        // Main's e2e suite (SwiftShader) slowed until two-client and walking tests timed out once
        // the clouds landed (0.11.10): their noise ran per pixel on the CPU.
        for q in [ShaftQuality::Off, ShaftQuality::Low, ShaftQuality::High] {
            assert_eq!(shafts_for(wgpu::DeviceType::Cpu, q), ShaftQuality::Off);
            assert_eq!(shafts_for(wgpu::DeviceType::DiscreteGpu, q), q);
        }
        for q in [
            CloudQuality::Off,
            CloudQuality::Low,
            CloudQuality::Medium,
            CloudQuality::High,
        ] {
            assert_eq!(clouds_for(wgpu::DeviceType::Cpu, q), CloudQuality::Off);
            assert_eq!(clouds_for(wgpu::DeviceType::DiscreteGpu, q), q);
            assert_eq!(clouds_for(wgpu::DeviceType::IntegratedGpu, q), q);
        }
        // And the renderer on one sends the shader zero octaves (the deck off).
        let mut r = noop_renderer();
        r.set_adapter(wgpu::DeviceType::Cpu);
        r.set_clouds(CloudQuality::High);
        let u = r.frame_uniforms(&aim(0.0, 0.0, FaceFrame::A, 0.0), 1.0, 100.0);
        // The clouds' second vec4 (`cloud_cfg`: coverage, octaves, …) follows `clouds`, after tan.
        // (Then the clouds' third, the other deck's two, the water's, the wind's six, the wrap and
        // the reflections' two.)
        let cfg = FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 8 - 4 - 6 * 4 - 4 - 8 - 4 - 4;
        assert_eq!(u[cfg + 1], 0.0, "no octaves on a CPU adapter");
        r.set_adapter(wgpu::DeviceType::DiscreteGpu);
        let u = r.frame_uniforms(&aim(0.0, 0.0, FaceFrame::A, 0.0), 1.0, 100.0);
        assert!(u[cfg + 1] > 0.0, "the setting's octaves on a GPU");
    }

    #[test]
    fn a_cpu_adapter_draws_the_cheapest_water_and_no_motion_blur() {
        // CI's SwiftShader: with clouds off the two-client and friend-world tests still timed out
        // on slower runners; every per-pixel cost there is the main thread's time.
        let mut r = noop_renderer();
        r.set_water_quality(WaterQuality::default());
        r.set_wind(WindView {
            intensity: 1.0,
            flight: 1.0,
            direction: [0.0, 0.0, 1.0],
            time: 1.0,
        });
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        // After the water's vec4 (w: the tier's switches) come the wind's six (the last's x: the blur),
        // the wrapped eye, the reflections' two and the day sky.
        let water_w = FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 8 - 4 - 6 * 4 - 1;
        let blur = FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 8 - 4 - 4;
        let u = r.frame_uniforms(&basis, 1.0, 100.0);
        assert_eq!(
            u[water_w],
            WaterQuality::default().bits(),
            "the setting's water on a GPU"
        );
        assert!(u[blur] > 0.0, "the edge blur on a GPU");
        r.set_adapter(wgpu::DeviceType::Cpu);
        let u = r.frame_uniforms(&basis, 1.0, 100.0);
        assert_eq!(
            u[water_w],
            WaterQuality::cpu().bits(),
            "the opaque tier on a CPU adapter"
        );
        assert_eq!(u[water_w] as u32 & 1, 0, "no scene copy read there");
        assert_eq!(u[blur], 0.0, "no edge blur on a CPU adapter");
    }

    #[test]
    fn a_cpu_adapter_lights_the_moon_by_its_albedo_alone() {
        assert!(!super::moon_normals_for(wgpu::DeviceType::Cpu));
        for t in [
            wgpu::DeviceType::DiscreteGpu,
            wgpu::DeviceType::IntegratedGpu,
            wgpu::DeviceType::VirtualGpu,
            wgpu::DeviceType::Other,
        ] {
            assert!(super::moon_normals_for(t), "{t:?}");
        }
    }

    #[test]
    fn a_cpu_adapter_draws_no_stars() {
        let mut r = noop_renderer();
        // Midnight: the stars show.
        r.set_day(
            &dwell_look::daynight::DAY_NIGHT.state(0.0, Some(0.0), None),
            1.0,
        );
        let stars = FRAME_FLOATS - DAY_SKY_FLOATS + DAY_STARS;
        let u = r.frame_uniforms(&aim(0.0, 0.0, FaceFrame::A, 0.0), 1.0, 100.0);
        assert!(u[stars] > 0.0, "stars at midnight on a GPU");
        r.set_adapter(wgpu::DeviceType::Cpu);
        let u = r.frame_uniforms(&aim(0.0, 0.0, FaceFrame::A, 0.0), 1.0, 100.0);
        assert_eq!(u[stars], 0.0, "no stars on a CPU adapter");
    }

    #[test]
    fn a_cpu_adapter_draws_a_smaller_buffer() {
        assert_eq!(pixel_ratio_for(wgpu::DeviceType::DiscreteGpu, 2.0), 2.0);
        assert_eq!(pixel_ratio_for(wgpu::DeviceType::Cpu, 1.0), CPU_RESOLUTION);
        assert_eq!(
            pixel_ratio_for(wgpu::DeviceType::Cpu, 2.0),
            2.0 * CPU_RESOLUTION
        );
        // The opaque tier is the CPU adapter's only (owner, 2026-11-07): every chosen tier,
        // Low included, draws it there; a GPU draws what was chosen.
        for name in ["low", "medium", "high"] {
            let q = WaterQuality::named(name).unwrap();
            assert_eq!(water_for(wgpu::DeviceType::Cpu, q), WaterQuality::cpu());
            assert!(!water_for(wgpu::DeviceType::Cpu, q).reads_scene());
            assert_eq!(water_for(wgpu::DeviceType::IntegratedGpu, q), q);
        }
        // Low draws no scene copy on a GPU either (no pass split), but the caustic tile.
        let low = water_for(
            wgpu::DeviceType::IntegratedGpu,
            WaterQuality::named("low").unwrap(),
        );
        assert!(!low.reads_scene() && low.draws_caustics());
    }

    #[test]
    fn mipmaps_average_in_linear_light() {
        // Black and white pixels average to linear mid-grey (sRGB ~188), not 128.
        let src = vec![
            0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ];
        let out = downsample(&src, 2);
        assert_eq!(out.len(), 4);
        assert!((186..=190).contains(&out[0]), "{}", out[0]);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn mipmaps_from_the_linear_table_match_the_curve_exactly() {
        // The table is the start's shortcut, not a new look: every mip of the real atlas comes
        // out byte for byte as it did with `srgb_to_linear` per channel.
        let table = srgb_linear_table();
        for b in 0..=255u8 {
            assert_eq!(
                table[usize::from(b)].to_bits(),
                srgb_to_linear(f64::from(b) / 255.0).to_bits()
            );
        }
        let reference = |src: &[u8], size: usize| -> Vec<u8> {
            let half = (size / 2).max(1);
            let to_srgb = |l: f64| {
                let s = if l <= 0.0031308 {
                    l * 12.92
                } else {
                    1.055 * l.powf(1.0 / 2.4) - 0.055
                };
                (s * 255.0).round().clamp(0.0, 255.0) as u8
            };
            let mut out = vec![0u8; half * half * 4];
            for y in 0..half {
                for x in 0..half {
                    for c in 0..4 {
                        let at = |dx: usize, dy: usize| {
                            src[((2 * y + dy).min(size - 1) * size + (2 * x + dx).min(size - 1))
                                * 4
                                + c]
                        };
                        let px = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                        out[(y * half + x) * 4 + c] = if c == 3 {
                            (px.iter().map(|&p| u32::from(p)).sum::<u32>() / 4) as u8
                        } else {
                            to_srgb(
                                px.iter()
                                    .map(|&p| srgb_to_linear(f64::from(p) / 255.0))
                                    .sum::<f64>()
                                    / 4.0,
                            )
                        };
                    }
                }
            }
            out
        };
        let mut level = dwell_mesh::build_atlas();
        let mut size = dwell_mesh::ATLAS_SIZE;
        while size > 1 {
            let next = downsample(&level, size);
            assert!(next == reference(&level, size), "mip {size} differs");
            level = next;
            size /= 2;
        }
    }

    #[test]
    fn cutout_tiles_keep_their_coverage_down_the_mips() {
        // A cutout tile's share of drawn texels stays the full-size tile's at every level (within a
        // texel's worth at the smallest), so ladders, grass and leaves don't thin out or vanish with
        // distance (the ladder vanished at mip 4, 0.20.6).
        {
            let levels = atlas_levels();
            let mut checked = 0;
            for (tile, name) in dwell_mesh::TILE_ORDER.iter().enumerate() {
                if !dwell_mesh::tile_has_alpha(name) {
                    continue;
                }
                checked += 1;
                let want = tile_coverage(&levels[0].0, levels[0].1, tile, 1.0);
                // The torch's upper tile is only the stick's tip (its flame is the flame effect,
                // docs/LIGHTS.md §6): a few percent of the tile.
                assert!(want > 0.02 && want < 0.95, "{name}: {want}");
                for (level, (texels, size)) in levels.iter().enumerate() {
                    let n = (dwell_mesh::TILE * size / dwell_mesh::ATLAS_SIZE).max(1);
                    let got = tile_coverage(texels, *size, tile, 1.0);
                    // Within the step a regular pattern (rungs) moves in; at the last levels, a
                    // tile of 2 × 2 texels is all or nothing, and must not be nothing.
                    if n >= 8 {
                        assert!(
                            (got - want).abs() <= 0.15,
                            "{name} at mip {level}: {got} vs {want}"
                        );
                    } else if n == 4 {
                        // A feature thinner than a texel of 4 × 4 (the torch's 3½-texel stick,
                        // centred, so it straddles two) takes one or two whole columns.
                        assert!(
                            got > 0.0 && (got - want).abs() <= 0.4,
                            "{name} at mip {level}: {got} vs {want}"
                        );
                    } else {
                        assert!(got > 0.0, "{name} vanishes at mip {level}");
                    }
                }
                // Plain averaging would have lost a sparse tile (the ladder): the unscaled level 2
                // covers much less. A mostly solid tile with scattered holes (the leaves) fills in.
                let plain = downsample(&downsample(&levels[0].0, levels[0].1), levels[0].1 / 2);
                let lost = tile_coverage(&plain, levels[0].1 / 4, tile, 1.0);
                if want < 0.5 {
                    assert!(lost < want, "{name}: plain mips keep {lost} of {want}");
                }
            }
            assert!(checked >= 3, "the ladder, grass and leaves are cutout");
        }
    }

    /// Bilinear filtering of mip level (`texels`, `size`) at atlas coordinates (u, v), as the GPU
    /// samples it (texel centres at half-integers, clamped at the edge), in 0–255 per channel.
    fn bilinear(texels: &[u8], size: usize, u: f64, v: f64) -> [f64; 4] {
        let (x, y) = (u * size as f64 - 0.5, v * size as f64 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let at = |x: f64, y: f64, c: usize| {
            let x = (x.max(0.0) as usize).min(size - 1);
            let y = (y.max(0.0) as usize).min(size - 1);
            f64::from(texels[(y * size + x) * 4 + c])
        };
        std::array::from_fn(|c| {
            let top = at(x0, y0, c) * (1.0 - fx) + at(x0 + 1.0, y0, c) * fx;
            let bottom = at(x0, y0 + 1.0, c) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0, c) * fx;
            top * (1.0 - fy) + bottom * fy
        })
    }

    #[test]
    fn filtering_any_mip_level_at_a_tiles_edge_stays_on_that_tile() {
        // A block's texture is sampled up to its tile's edges (fract(uv)), and the bilinear filter
        // reaches half a texel past the sample: at every level the gutter must cover that, or
        // distant ground picks up the neighbouring tiles and the atlas's empty space along every
        // block edge (the grey, see-through grid near the horizon, playtest 2026-10-14).
        {
            let levels = atlas_levels();
            for (t, name) in dwell_mesh::TILE_ORDER.iter().enumerate() {
                let r = dwell_mesh::tile_rect(name);
                let cell = [
                    (t % dwell_mesh::ATLAS_CELLS) * dwell_mesh::CELL,
                    (t / dwell_mesh::ATLAS_CELLS) * dwell_mesh::CELL,
                ];
                for (level, (texels, size)) in levels.iter().enumerate() {
                    let texel = dwell_mesh::ATLAS_SIZE / size;
                    for (u, v) in [(r.u0, r.v0), (r.u1, r.v0), (r.u0, r.v1), (r.u1, r.v1)] {
                        // The filter's 2 × 2 texels lie in the tile's cell (the tile and its gutter).
                        for (k, w) in [u, v].into_iter().enumerate() {
                            let first = (w * *size as f64 - 0.5).floor();
                            let (lo, hi) = (first as usize * texel, (first as usize + 2) * texel);
                            assert!(
                                first >= 0.0 && lo >= cell[k] && hi <= cell[k] + dwell_mesh::CELL,
                                "{name} at mip {level}: filtering ({u}, {v}) reaches past its cell"
                            );
                        }
                        let got = bilinear(texels, *size, u, v);
                        if !dwell_mesh::tile_has_alpha(name) {
                            assert_eq!(got[3], 255.0, "{name} at mip {level}, ({u}, {v})");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_pass_draws_what_its_depth_range_holds_at_the_edge_of_the_view() {
        // Looking along +z, a box 900 m ahead and 600 m to the side is nearer than the split in
        // view depth (where the near pass draws it and the far pass clips it), though more than the
        // split away in a straight line: it must be in the near pass, or neither pass draws it (the
        // gaps in the ground seen from high up, playtest 2026-10-14).
        let view = PassView::new([0.0; 3], [0.0, 0.0, 1.0], vertical_fov(2.0), 2.0);
        let origin = [600.0, -16.0, 884.0];
        assert!(view.holds(origin, 32.0, NEAR_PLANE, NEAR_SPLIT));
        assert!(!view.holds(origin, 32.0, NEAR_SPLIT * 0.95, FAR_PLANE));
        // Beyond the split in depth: only the far pass.
        let beyond = [600.0, -16.0, 1100.0];
        assert!(!view.holds(beyond, 32.0, NEAR_PLANE, NEAR_SPLIT));
        assert!(view.holds(beyond, 32.0, NEAR_SPLIT * 0.95, FAR_PLANE));
        // Behind the eye, or too far aside to be in the view at all: neither.
        assert!(!view.holds([0.0, 0.0, -100.0], 32.0, NEAR_PLANE, NEAR_SPLIT));
        assert!(!view.holds([5000.0, 0.0, 500.0], 32.0, NEAR_PLANE, NEAR_SPLIT));
    }

    #[test]
    fn the_flames_mask_leaves_the_blast_puffs_out() {
        // With see-through water the flames' mask draws before the water; the puffs never flag
        // the view depth, so drawing them there only rasterised hundreds of big quads to discard
        // (eight charges by a river, docs/DEV_TOOLS.md "Worst-case blasts (M1 Air)").
        let mut r = noop_renderer();
        let basis = camera::Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            back: [0.0, 0.0, 1.0],
        };
        let puff = crate::blasts::Puff {
            at: [0.0, 0.0, -5.0],
            size: 1.0,
            alpha: 0.5,
            kind: crate::blasts::PuffKind::Smoke,
            explosive: 0,
            seed: 1,
        };
        let device = r.device.clone();
        let queue = r.queue.clone();
        r.flames.prepare(
            &device,
            &queue,
            &basis,
            &[],
            None,
            &[],
            &[],
            &[],
            &[puff; 40],
            [0.0; 3],
            0.0,
        );
        assert_eq!(r.flames.puffs_drawn, 40);
        assert!(
            r.flames.has(flames::Group::Scene),
            "the puffs draw in the colour"
        );
        assert!(
            r.flames.mask_range(flames::Group::Scene).is_empty(),
            "and not in the mask"
        );
    }

    /// Bug #71: a renderer compiles almost no pipeline up front (each one held the page's paints
    /// while the GPU process compiled it, ~9 s in all on a cold cache); they are made on first use
    /// or by the warm-up a few a frame, and the warm-up builds what a frame draws.
    #[test]
    fn a_renderer_makes_its_pipelines_lazily_and_warms_them_in_batches() {
        let before = pipeline::created();
        let mut r = noop_renderer();
        let up_front = pipeline::created() - before;
        // The water tiles' two (their noise is drawn once, at the start) are the only ones.
        assert!(up_front <= 2, "{up_front} pipelines made up front");
        let mut steps = 0;
        while !r.warm_pipelines() {
            r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            steps += 1;
            let warmed = pipeline::created() - before - up_front;
            assert!(
                warmed <= steps * pipeline::Warmup::PER_FRAME,
                "{warmed} by step {steps}"
            );
            assert!(steps < 200, "the warm-up ends");
        }
        let warmed = pipeline::created() - before;
        assert!(steps >= 2, "in batches: {steps} steps for {warmed}");
        draws_cleanly(r);
    }

    /// A tier that is off is not warmed: its pipeline is made when it is switched on and drawn.
    #[test]
    fn a_tier_switched_off_is_not_warmed_and_is_made_on_first_use() {
        let mut r = noop_renderer();
        r.set_shafts(ShaftQuality::Off);
        while !r.warm_pipelines() {
            r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        assert!(!r.shafts_pipeline.built(), "light shafts are off");
        assert!(r.composite_pipeline.built(), "the composite is warmed");
        r.set_shafts(ShaftQuality::High);
        let before = pipeline::created();
        let _ = &*r.shafts_pipeline;
        assert!(r.shafts_pipeline.built());
        assert_eq!(pipeline::created() - before, 1, "made once, on first use");
        draws_cleanly(r);
    }

    /// Bloom off (WORK_QUEUE item 19: Low, the phone tier, a CPU adapter) builds none of its
    /// pipelines; switched on, the warm-up takes its three and a frame draws its chain.
    #[test]
    fn bloom_off_builds_no_pipeline_and_on_draws_its_chain() {
        use dwell_look::bloom::BloomQuality;
        let mut r = noop_renderer();
        r.set_bloom(BloomQuality::Off);
        while !r.warm_pipelines() {
            r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        assert!(
            r.bloom_pipelines.all().iter().all(|p| !p.built()),
            "bloom is off"
        );
        let warm_off = r.warm_set().len();
        r.set_bloom(BloomQuality::High);
        if r.bloom_tier().is_some() {
            assert_eq!(
                r.warm_set().len() - warm_off,
                3,
                "the warm-up takes its three"
            );
        }
        draws_cleanly(r);
    }

    /// The ambient occlusion off (docs/SSAO.md: Low, Medium, the phone tier, a CPU adapter, or a
    /// strength of 0) builds none of its pipelines and keeps 1 × 1 buffers; on, it warms its four
    /// and sizes its buffers by the tier (Low half the drawing buffer, High all of it).
    #[test]
    fn ssao_off_builds_no_pipeline_and_on_sizes_its_buffers_by_tier() {
        use dwell_look::ssao::{SsaoQuality, buffer_size};
        let mut r = noop_renderer();
        r.set_ssao(SsaoQuality::Off, 1.0);
        while !r.warm_pipelines() {
            r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        assert!(r.ssao_pipelines.all().iter().all(|p| !p.built()), "off");
        r.ensure_targets();
        assert_eq!(r.targets.as_ref().unwrap().ssao.size(), (1, 1));
        let warm_off = r.warm_set().len();
        r.set_ssao(SsaoQuality::High, 0.0);
        assert!(r.ssao_tier().is_none(), "strength 0 draws none");
        for q in [SsaoQuality::Low, SsaoQuality::High] {
            r.set_ssao(q, 1.0);
            let tier = r.ssao_tier().expect("on a GPU");
            assert_eq!(
                r.warm_set().len() - warm_off,
                4,
                "the warm-up takes its four"
            );
            r.ensure_targets();
            assert_eq!(
                r.targets.as_ref().unwrap().ssao.size(),
                buffer_size(r.size, tier)
            );
        }
        draws_cleanly(r);
    }

    fn noop_renderer() -> Renderer {
        noop_renderer_with(1, wgpu::Features::empty())
    }

    fn noop_renderer_with(samples: u32, features: wgpu::Features) -> Renderer {
        let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor {
            required_features: features,
            ..Default::default()
        });
        Renderer::with_samples(device, queue, wgpu::TextureFormat::Rgba8Unorm, samples)
    }

    /// Whether submitting a pass that binds `b` (a vertex or index buffer) fails because it was
    /// destroyed.
    fn destroyed_on(device: &wgpu::Device, queue: &wgpu::Queue, b: &wgpu::Buffer) -> bool {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..Default::default()
            });
            if b.usage().contains(wgpu::BufferUsages::INDEX) {
                pass.set_index_buffer(b.slice(..), wgpu::IndexFormat::Uint32);
            } else {
                pass.set_vertex_buffer(0, b.slice(..));
            }
        }
        queue.submit([encoder.finish()]);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match std::pin::pin!(scope.pop()).as_mut().poll(&mut cx) {
            std::task::Poll::Ready(e) => e.is_some_and(|e| e.to_string().contains("destroyed")),
            std::task::Poll::Pending => panic!("error scope pending"),
        }
    }

    #[test]
    fn replaced_meshes_free_their_gpu_memory() {
        // Every replaced or removed chunk, section and debug-lines mesh must give its GPU memory
        // back, or memory grows and the frame rate falls over a session (playtest 2026-10-14).
        // Meshes live in arena pages (arena.rs): replacing them over and over reuses the same
        // pages, and removing them all leaves nothing in use.
        let mut r = noop_renderer();
        let outline = r.arena.borrow().used_bytes();
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        for x in -1..=32 {
            for z in -1..=32 {
                padded[dwell_mesh::padded_index(x, 0, z)] = dwell_blocks::require("dwell:stone");
            }
        }
        let meshes = dwell_mesh::mesh_chunk(&padded, false).expect("meshed");
        let quad = FlatMesh {
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            normals: vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            colors: vec![1.0; 9],
            fluids: Vec::new(),
            indices: vec![0, 1, 2],
        };
        let section = SectionMeshes {
            opaque: quad.clone(),
            water: quad,
            skirts: Default::default(),
        };
        let line = Line {
            from: [0.0; 3],
            to: [1.0; 3],
            color: 0xffffff,
        };
        let replace = |r: &mut Renderer| {
            for x in 0..4 {
                r.set_terrain_chunk(ChunkCoord { x, y: 0, z: 0 }, Some(&meshes));
                r.set_lod_section(i64::from(x), [0.0; 3], 2.0, Some(&section));
            }
            r.set_debug_lines(Some(&[line]));
        };
        replace(&mut r);
        let (pages, used) = (r.arena.borrow().page_bytes(), r.arena.borrow().used_bytes());
        for _ in 0..500 {
            replace(&mut r);
        }
        assert_eq!(
            r.arena.borrow().page_bytes(),
            pages,
            "replacing reuses the pages"
        );
        assert_eq!(
            r.arena.borrow().used_bytes(),
            used,
            "replaced meshes are freed"
        );
        for x in 0..4 {
            r.set_terrain_chunk(ChunkCoord { x, y: 0, z: 0 }, None);
            r.set_lod_section(i64::from(x), [0.0; 3], 2.0, None);
        }
        r.set_debug_lines(None);
        assert_eq!(
            r.arena.borrow().used_bytes(),
            outline,
            "only the block outline is left"
        );
        // The pages themselves are destroyed with the renderer (wgpu's WebGPU backend does not
        // destroy a buffer on drop).
        let pages = r.arena.borrow().buffers();
        let (device, queue) = (r.device.clone(), r.queue.clone());
        drop(r);
        for p in &pages {
            assert!(
                destroyed_on(&device, &queue, p),
                "a page outlived the renderer"
            );
        }
    }

    #[test]
    fn frames_draw_cleanly_across_resizes_and_replaced_meshes() {
        // Destroying the old targets, draw uniforms and meshes between frames is valid WebGPU; so
        // is the shared frame (offscreen colour and view depth, the composite, lines over it) with
        // and without MSAA, timed or not.
        for (samples, features) in [
            (1, wgpu::Features::empty()),
            (4, wgpu::Features::empty()),
            (4, wgpu::Features::TIMESTAMP_QUERY),
        ] {
            draws_cleanly(noop_renderer_with(samples, features));
        }
    }

    #[test]
    fn frames_draw_cleanly_with_the_pixel_art_preview() {
        // The low-res picture, the post pass (crop and letterbox) and the point-filtered atlas,
        // across resizes.
        for preset in ["180", "270-raw"] {
            let mut r = noop_renderer_with(4, wgpu::Features::TIMESTAMP_QUERY);
            assert!(r.set_pixel_art(preset));
            draws_cleanly(r);
        }
    }

    #[test]
    fn frames_draw_cleanly_with_fxaa_and_anisotropy() {
        // The FXAA input picture and its pass onto the canvas, or onto the upscale's picture; the
        // atlas sampler made again with anisotropy (every filter linear, or WebGPU refuses it).
        for (samples, upscaled) in [(4, false), (1, false), (4, true)] {
            let mut r = noop_renderer_with(samples, wgpu::Features::TIMESTAMP_QUERY);
            r.resize(64, 64, 1.0);
            if upscaled {
                r.set_upscale(
                    upscale::Upscaler::Sharpen,
                    (40, 40),
                    upscale::sharpness(0.25),
                );
            }
            r.set_antialias(true, 16);
            assert!(r.fxaa());
            assert_eq!(r.anisotropy(), 16);
            draws_cleanly(r);
        }
    }

    #[test]
    fn a_cpu_adapter_draws_no_fxaa_and_no_anisotropy() {
        let mut r = noop_renderer_with(1, wgpu::Features::empty());
        r.set_antialias(true, 16);
        r.set_adapter(wgpu::DeviceType::Cpu);
        assert!(!r.fxaa());
        assert_eq!(r.anisotropy(), 1);
        assert_eq!(samples_for(wgpu::DeviceType::Cpu, 4), 1);
        assert!(!fxaa_for(wgpu::DeviceType::Cpu, true));
        assert_eq!(anisotropy_for(wgpu::DeviceType::Cpu, 8), 1);
    }

    #[test]
    fn the_atlas_sampler_follows_the_anisotropy() {
        // Off: today's crisp sampler (nearest up close, filtered between mips).
        let off = atlas_sampler_descriptor(1);
        assert_eq!(off.anisotropy_clamp, 1);
        assert_eq!(off.mag_filter, wgpu::FilterMode::Nearest);
        assert_eq!(off.min_filter, wgpu::FilterMode::Linear);
        assert_eq!(off.mipmap_filter, wgpu::MipmapFilterMode::Linear);
        // On: every filter linear (WebGPU's rule for maxAnisotropy > 1), clamped to 16.
        for (asked, want) in [(2, 2), (8, 8), (16, 16), (64, 16), (0, 1)] {
            let d = atlas_sampler_descriptor(asked);
            assert_eq!(d.anisotropy_clamp, want, "{asked}");
            if d.anisotropy_clamp > 1 {
                assert_eq!(d.mag_filter, wgpu::FilterMode::Linear);
                assert_eq!(d.min_filter, wgpu::FilterMode::Linear);
                assert_eq!(d.mipmap_filter, wgpu::MipmapFilterMode::Linear);
            } else {
                assert_eq!(d.mag_filter, wgpu::FilterMode::Nearest, "1 keeps nearest");
            }
        }
        assert_eq!(
            anisotropy_for(wgpu::DeviceType::DiscreteGpu, 64),
            MAX_ANISOTROPY
        );
        assert_eq!(anisotropy_for(wgpu::DeviceType::IntegratedGpu, 0), 1);
    }

    #[test]
    fn the_antialias_modes_map_to_webgpu_sample_counts() {
        // shared/render/antialias.json: each mode's samples is one WebGPU allows (1 or 4), and on
        // a GPU the renderer draws exactly that; the default is today's (4×, no FXAA).
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../../shared/render/antialias.json"))
                .expect("antialias.json parses");
        let modes = data["modes"].as_array().expect("modes");
        assert!(!modes.is_empty());
        for m in modes {
            let samples = m["samples"].as_u64().expect("samples") as u32;
            assert!(samples == 1 || samples == 4, "{m}: WebGPU allows 1 or 4");
            assert_eq!(samples_for(wgpu::DeviceType::DiscreteGpu, samples), samples);
            assert_eq!(samples_for(wgpu::DeviceType::Cpu, samples), 1);
            let fxaa = m["fxaa"].as_bool().expect("fxaa");
            assert_eq!(fxaa_for(wgpu::DeviceType::IntegratedGpu, fxaa), fxaa);
        }
        let default = data["default"]["mode"].as_str().expect("default mode");
        let d = modes
            .iter()
            .find(|m| m["id"] == default)
            .expect("default is a mode");
        assert_eq!(
            (d["samples"].as_u64(), d["fxaa"].as_bool()),
            (Some(4), Some(false))
        );
        for a in data["anisotropy"].as_array().expect("anisotropy") {
            let v = a["value"].as_u64().expect("value") as u16;
            assert_eq!(
                anisotropy_for(wgpu::DeviceType::DiscreteGpu, v),
                v,
                "{a}: in [1, 16]"
            );
        }
    }

    #[test]
    fn frames_draw_cleanly_with_an_upscale_pass() {
        // The low-res scene, EASU into the full-size picture and RCAS onto the canvas (or the
        // bilinear pass), timed, across resizes.
        for kind in [upscale::Upscaler::Sharpen, upscale::Upscaler::StretchPass] {
            let mut r = noop_renderer_with(4, wgpu::Features::TIMESTAMP_QUERY);
            r.resize(64, 64, 1.0);
            r.set_upscale(kind, (40, 40), upscale::sharpness(0.25));
            draws_cleanly(r);
        }
    }

    #[test]
    fn an_upscale_pass_draws_the_scene_at_the_render_size() {
        let mut r = noop_renderer_with(1, wgpu::Features::empty());
        r.resize(2560, 1600, 2.0);
        assert_eq!(r.size, (2560, 1600), "off by default");
        r.set_upscale(upscale::Upscaler::Sharpen, (1280, 800), 1.0);
        assert_eq!((r.size, r.canvas_size()), ((1280, 800), (2560, 1600)));
        assert!(
            (r.pixel_ratio - 1.0).abs() < 1e-12,
            "half the pixels per CSS pixel"
        );
        // The browser's stretch: the canvas itself is smaller, no pass.
        r.resize(1280, 800, 1.0);
        r.set_upscale(upscale::Upscaler::Stretch, (1280, 800), 1.0);
        assert_eq!(r.size, (1280, 800));
        assert!(r.upscale_size().is_none());
    }

    #[test]
    fn the_pixel_art_preview_draws_a_low_res_frame_and_is_off_by_default() {
        use dwell_look::pixel_art::{LIGHT_FLOATS, grid};
        let mut r = noop_renderer();
        r.resize(2560, 1440, 2.0);
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        let light =
            |r: &Renderer| r.frame_uniforms(&basis, 1.0, 100.0)[28..28 + LIGHT_FLOATS].to_vec();
        let fov = r.frame_fov();
        assert_eq!(
            (r.pixel_art(), r.size, r.canvas_size()),
            (None, (2560, 1440), (2560, 1440))
        );
        assert_eq!(
            light(&r),
            vec![0.0; LIGHT_FLOATS],
            "off: the light is smooth"
        );
        r.set_pixel_art_query("?local=1&pixelart=270");
        let p = PIXEL_ART.preset("270").unwrap();
        let g = grid((2560, 1440), 270, p.fit);
        assert_eq!(r.pixel_art(), Some("270"));
        assert_eq!(
            r.size, g.low,
            "the frame draws at the low-res picture's size"
        );
        assert_eq!(r.canvas_size(), (2560, 1440), "the canvas stays the canvas");
        assert_eq!(r.pixel_ratio, 2.0 / 5.0);
        assert_eq!(r.stats().pixel_ratio, 2.0, "the canvas's ratio for the HUD");
        // The rows that show keep the screen's FOV (the margin draws a little past it).
        let shown = (r.frame_fov().to_radians() / 2.0).tan() * 1440.0 / 5.0 / f64::from(g.low.1);
        assert!((shown - (fov.to_radians() / 2.0).tan()).abs() < 1e-9);
        assert_eq!(
            light(&r)[..3],
            [p.bands as f32, p.ambient_bands as f32, p.shadow_hue as f32]
        );
        // Its edge stands in for the ink outline: one pixel, black at the darkening, near side.
        r.set_outline("blocks");
        let ink = r.frame_uniforms(&basis, 1.0, 100.0)[16..28].to_vec();
        assert_eq!(ink[0], p.edges as f32);
        assert_eq!(
            (ink[1], ink[4..8].to_vec()),
            (1.0, vec![0.0, 0.0, 0.0, p.edge_darken as f32])
        );
        assert_eq!(ink[10], 1.0);
        // The wind's edge blur is off under it.
        r.set_wind(WindView {
            intensity: 1.0,
            ..Default::default()
        });
        assert_eq!(r.wind_uniforms(&basis, 1.0, 1.0)[5][0], 0.0);
        // A CPU adapter skips it; off turns it off.
        r.set_adapter(wgpu::DeviceType::Cpu);
        assert_eq!(r.size, (2560, 1440));
        r.set_adapter(wgpu::DeviceType::DiscreteGpu);
        assert!(!r.set_pixel_art("off"));
        assert_eq!((r.size, r.pixel_ratio), ((2560, 1440), 2.0));
    }

    fn draws_cleanly(mut r: Renderer) {
        let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let target = r.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut padded = vec![0u16; dwell_mesh::PADDED_VOLUME];
        for x in -1..=32 {
            for z in -1..=32 {
                padded[dwell_mesh::padded_index(x, 0, z)] = dwell_blocks::require("dwell:grass");
                padded[dwell_mesh::padded_index(x, 1, z)] = dwell_blocks::require("dwell:water");
            }
        }
        let meshes = dwell_mesh::mesh_chunk(&padded, false).expect("meshed");
        assert!(!meshes.transparent.indices.is_empty(), "a water surface");
        // Chunk water and a section's water (the fluid pipeline: its fluid ids missing, so drawn as
        // no fluid's), the outline and debug lines (the overlay).
        let quad = FlatMesh {
            positions: vec![0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0],
            normals: vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            colors: vec![1.0; 9],
            fluids: Vec::new(),
            indices: vec![0, 1, 2],
        };
        let section = SectionMeshes {
            opaque: quad.clone(),
            water: quad,
            skirts: Default::default(),
        };
        r.set_lod_section(7, [0.0; 3], 1.0, Some(&section));
        r.show_lod_sections(&[(7, 0, Fade::Full)]);
        r.set_block_outline(Some([16.0, 0.0, 16.0]), ([0.0; 3], [1.0; 3]));
        r.set_debug_lines(Some(&[Line {
            from: [16.0, 1.0, 16.0],
            to: [20.0, 1.0, 20.0],
            color: 0xff0000,
        }]));
        r.set_camera([16.0, 4.0, 16.0], 0.0, -30.0, FaceFrame::A, 0.0);
        // Characters: a body holding the brush, one on face B holding a block, a dead one, and
        // your arms (their own pass).
        let grass = dwell_blocks::require("dwell:grass");
        for (id, feet, face, held) in [
            (1, [16.0, 1.0, 20.0], FaceFrame::A, Held::Brush(grass)),
            (2, [18.0, -3.0, 20.0], FaceFrame::B, Held::Block(grass)),
            (3, [14.0, 1.0, 20.0], FaceFrame::A, Held::Empty),
        ] {
            r.set_player(
                id,
                Some(PlayerView {
                    feet,
                    face,
                    yaw: 30.0,
                    look: dwell_characters::DEFAULT_LOOK,
                    pose: Default::default(),
                    role: "idle",
                    action: None,
                    held,
                    light: [1.0, 0.0],
                }),
            );
        }
        r.set_arms(Some(ArmsView {
            pose: Default::default(),
            held: Held::Block(grass),
            light: [1.0, 0.0],
        }));
        // A boosted FOV and the wind (streaks, vignette, edge blur in the composite) too.
        r.set_fov(Some(85.0));
        r.set_wind(WindView {
            intensity: 0.8,
            flight: 0.5,
            direction: [0.0, 0.0, 1.0],
            time: 1.0,
        });
        for frame in 0..4 {
            r.resize(64, 64, 1.0 + f64::from(frame));
            // Under water on odd frames (the composite's underwater branch), every quality.
            r.set_eye_fluid((frame % 2 == 1).then_some(EyeFluid {
                fluid: 0,
                surface_y: 5.0,
                under: true,
            }));
            r.set_water_quality(water::WaterQuality::from_level(frame as u32));
            for x in 0..=frame {
                r.set_terrain_chunk(ChunkCoord { x, y: 0, z: 0 }, Some(&meshes));
            }
            r.render(&view, &|_| Some(Fade::Full));
            r.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("polled");
        }
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match std::pin::pin!(scope.pop()).as_mut().poll(&mut cx) {
            std::task::Poll::Ready(e) => assert!(e.is_none(), "{e:?}"),
            std::task::Poll::Pending => panic!("error scope pending"),
        }
    }

    #[test]
    fn timed_frames_recycle_their_readback_buffers() {
        // A frame's readback buffer is in use until a later frame reads it (with all of them in
        // use a frame goes untimed rather than wait: `timing::Ring`'s test); frame after frame
        // they are read and reused, so timing keeps going.
        let mut r = noop_renderer_with(4, wgpu::Features::TIMESTAMP_QUERY);
        let target = r.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        r.resize(8, 8, 1.0);
        for frame in 0..4 * timing::RING {
            r.render(&view, &|_| Some(Fade::Full));
            r.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("polled");
            assert!(
                r.timer.as_ref().expect("timed").in_use() < timing::RING,
                "frame {frame}"
            );
        }
        assert!(noop_renderer().timer.is_none(), "no timestamps, no timer");
    }

    #[test]
    fn the_frame_uses_the_fov_the_game_chose() {
        // The projection, the sky's rays and each pass's culling all use the frame's FOV.
        let mut r = noop_renderer();
        r.resize(1600, 900, 1.0);
        assert_eq!(r.frame_fov(), vertical_fov(16.0 / 9.0));
        r.set_fov(Some(80.0));
        assert_eq!(r.frame_fov(), 80.0);
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        let u = r.frame_uniforms(&basis, 1.0, 100.0);
        let f = 1.0 / (80f64.to_radians() / 2.0).tan();
        assert!((f64::from(u[5]) - f).abs() < 1e-5, "projection's y scale");
        // `tan` is the vec4 before the clouds' three, the other deck's two, the water's, the wind's
        // six, the wrap and the reflections' two (then the day's block).
        let tan_y = f64::from(u[FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 15 * 4 - 3]);
        assert!((tan_y - 1.0 / f).abs() < 1e-5, "the sky's rays");
        // The culling's corner stretch widens with the view.
        let aspect = 16.0 / 9.0;
        let narrow = PassView::new([0.0; 3], [0.0, 0.0, 1.0], vertical_fov(aspect), aspect);
        let wide = PassView::new([0.0; 3], [0.0, 0.0, 1.0], 80.0, aspect);
        assert!(wide.stretch > narrow.stretch);
    }

    #[test]
    fn the_volume_clouds_buffer_takes_the_tiers_divisor() {
        // docs/CLOUDS.md §8.6: the march runs at the tier's reduced size, rounded up.
        let tier = |divisor| dwell_look::clouds::VolumeTier {
            steps: 16,
            light_steps: 1,
            divisor,
            history_blend: 0.2,
            plume_steps: 8,
            near_steps: 24,
            near_divisor: 1,
        };
        assert_eq!(cloud_buffer_size((1280, 720), Some(tier(2))), (640, 360));
        assert_eq!(cloud_buffer_size((1281, 721), Some(tier(4))), (321, 181));
        assert_eq!(cloud_buffer_size((1280, 720), None), (1, 1));
        // The shipped tiers: High at half size, Medium at a quarter, Low none (the deck).
        let at = |q: CloudQuality| q.volume(&CLOUDS);
        assert_eq!(at(CloudQuality::High).divisor, 2);
        assert_eq!(at(CloudQuality::Medium).divisor, 4);
        assert_eq!(at(CloudQuality::Low).steps, 0);
        assert!(at(CloudQuality::Medium).steps < at(CloudQuality::High).steps);
    }

    #[test]
    fn the_clouds_history_starts_over_without_a_last_frame_or_after_a_jump() {
        let view = [[1.0, 0.0, 0.0, 0.0]; 4];
        let then = [[0.0, 1.0, 0.0, 0.0]; 4];
        // The first frame: this frame's camera and the new frame only.
        let first = cloud_prev_block(None, view, [0.0; 3], 0.2, 7);
        assert_eq!(first[0], view[0]);
        assert_eq!(first[4], [1.0, 7.0, 0.0, 0.0]);
        // A small move: the last frame's camera and the tier's blend, with the move.
        let next = cloud_prev_block(Some((then, [0.0; 3])), view, [3.0, 4.0, 0.0], 0.2, 8);
        assert_eq!(next[0], then[0]);
        assert_eq!(next[4], [0.2, 8.0, 5.0, 0.0]);
        // A jump (a teleport): the history is dropped.
        let jump = cloud_prev_block(
            Some((then, [0.0; 3])),
            view,
            [CLOUD_HISTORY_JUMP_M + 1.0, 0.0, 0.0],
            0.2,
            9,
        );
        assert_eq!(jump[4][0], 1.0);
    }

    #[test]
    fn the_wind_reaches_the_composite_through_the_frame_block() {
        let mut r = noop_renderer();
        r.resize(1600, 900, 2.0);
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        let wind = |r: &Renderer| {
            r.frame_uniforms(&basis, 1.0, 100.0)[FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 36
                ..FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 12]
                .to_vec()
        };
        assert_eq!(wind(&r)[2], 0.0, "no wind: intensity 0");
        // Falling forward: the vanishing point drops below the centre, the intensity is passed.
        r.set_wind(WindView {
            intensity: 0.5,
            flight: 0.0,
            direction: camera::normalize([0.0, -0.5, 1.0]),
            time: 2.0,
        });
        let w = wind(&r);
        assert!(w[1] < -0.3 && w[0].abs() < 1e-6 && w[2] == 0.5 && w[7] == 1.0);
        // Widths are in CSS pixels: doubled on a 2× screen.
        assert!((f64::from(w[15]) - 2.0 * MOTION.wind.width_px).abs() < 1e-5);
    }

    #[test]
    fn the_ink_outline_reaches_the_composite_through_the_frame_block_and_is_off_by_default() {
        use dwell_look::outline::{EDGE_BLOCK, EDGE_DEPTH, EDGE_NORMAL, tap_px};
        let mut r = noop_renderer();
        r.resize(1600, 900, 2.0);
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        // Right after the matrix: `outline`, `outline_ink`, `outline_cfg`.
        let outline = |r: &Renderer| r.frame_uniforms(&basis, 1.0, 100.0)[16..28].to_vec();
        assert_eq!(r.outline(), None);
        assert_eq!(outline(&r), vec![0.0; 12], "off: the composite skips it");
        r.set_outline_query("?local=1&outline=blocks");
        let m = OUTLINE.mode("blocks").unwrap();
        let u = outline(&r);
        assert_eq!(u[0], (EDGE_DEPTH | EDGE_NORMAL | EDGE_BLOCK) as f32);
        assert_eq!(
            f64::from(u[1]),
            tap_px(m.width_px, 2.0),
            "CSS pixels on a 2x screen"
        );
        assert_eq!(
            (f64::from(u[2]), f64::from(u[3])),
            (m.fade_start_m, m.fade_end_m)
        );
        assert_eq!(
            u[4..8],
            [
                OUTLINE.ink[0] as f32,
                OUTLINE.ink[1] as f32,
                OUTLINE.ink[2] as f32,
                m.strength as f32
            ]
        );
        assert_eq!(
            u[8..10],
            [m.depth_threshold as f32, m.crease_threshold as f32]
        );
        // The spyglass carries the fade out with its magnification.
        r.set_magnification(4.0);
        assert_eq!(f64::from(outline(&r)[3]), m.fade_end_m * 4.0);
        assert!(r.set_outline("silhouette"));
        assert_eq!(outline(&r)[0], EDGE_DEPTH as f32);
        assert!(!r.set_outline("off"));
        assert_eq!(outline(&r), vec![0.0; 12]);
        r.set_outline_query("?outline=unknown");
        assert_eq!(r.outline(), None);
    }

    #[test]
    fn the_reflections_follow_the_water_quality_and_the_clouds_setting() {
        let mut r = noop_renderer();
        r.resize(1280, 720, 1.0);
        let basis = aim(0.0, 0.0, FaceFrame::A, 0.0);
        let refl = |r: &Renderer| {
            r.frame_uniforms(&basis, 1.0, 100.0)[FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS - 8
                ..FRAME_FLOATS - DAY_SKY_FLOATS - LEAN_FLOATS]
                .to_vec()
        };
        r.set_water_quality(WaterQuality::cpu());
        let opaque = refl(&r);
        assert_eq!(
            (opaque[0], opaque[4]),
            (0.0, 0.0),
            "the CPU's tier: the sky alone"
        );
        let low = WaterQuality::named("low").unwrap();
        r.set_water_quality(low);
        assert_eq!(
            refl(&r)[0],
            0.0,
            "Low marches no land (the bank band instead)"
        );
        let medium = WaterQuality::named("medium").unwrap();
        r.set_water_quality(medium);
        let m = refl(&r);
        assert_eq!(m[0], REFLECTIONS.tier(medium.index()).ssr_steps as f32);
        assert!(m[0] > 0.0 && m[4] > 0.0, "Medium reflects land and clouds");
        r.set_clouds(CloudQuality::Off);
        assert_eq!(refl(&r)[4], 0.0, "no clouds in the sky, none reflected");
    }

    #[test]
    fn the_frame_block_matches_the_shader_struct() {
        // mat4x4f + the vec4fs (an `array<vec4f, N>` is N of them) + the `DaySky` block in `Frame`.
        let src = shaders::source(1);
        let body = src
            .split("struct Frame {")
            .nth(1)
            .unwrap()
            .split("};")
            .next()
            .unwrap();
        let arrays: usize = ["array<vec4f, ", "array<vec4u, "]
            .iter()
            .flat_map(|a| body.split(a).skip(1))
            .map(|s| s.split('>').next().unwrap().parse::<usize>().unwrap())
            .sum();
        let fields = body.matches(": vec4f,").count() + arrays;
        assert_eq!(16 + 4 * fields + DAY_SKY_FLOATS, FRAME_FLOATS);
    }
}
