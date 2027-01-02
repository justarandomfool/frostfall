//! Immutable GPU buffers for world geometry. Dynamic effects still use macroquad.
use crate::{Look, shaders, world};
use macroquad::miniquad as mq;
use macroquad::prelude::*;
use std::collections::HashMap;

struct GpuMesh {
    vertices: mq::BufferId,
    indices: mq::BufferId,
    count: i32,
}
impl GpuMesh {
    fn upload(ctx: &mut dyn mq::RenderingBackend, vertices: &[Vertex], indices: &[u16]) -> Self {
        Self {
            vertices: ctx.new_buffer(
                mq::BufferType::VertexBuffer,
                mq::BufferUsage::Immutable,
                mq::BufferSource::slice(vertices),
            ),
            indices: ctx.new_buffer(
                mq::BufferType::IndexBuffer,
                mq::BufferUsage::Immutable,
                mq::BufferSource::slice(indices),
            ),
            count: indices.len() as i32,
        }
    }
    fn upload_mesh(ctx: &mut dyn mq::RenderingBackend, mesh: &Mesh) -> Self {
        Self::upload(ctx, &mesh.vertices, &mesh.indices)
    }
    fn upload_data(ctx: &mut dyn mq::RenderingBackend, data: &world::MeshData) -> Self {
        Self::upload(ctx, &data.vertices, &data.indices)
    }
    fn draw(&self, ctx: &mut dyn mq::RenderingBackend, images: &[mq::TextureId]) {
        if self.count == 0 {
            return;
        }
        let bindings = mq::Bindings {
            vertex_buffers: vec![self.vertices],
            index_buffer: self.indices,
            images: images.to_vec(),
        };
        ctx.apply_bindings(&bindings);
        ctx.draw(0, self.count, 1);
    }
    fn destroy(&self, ctx: &mut dyn mq::RenderingBackend) {
        ctx.delete_buffer(self.vertices);
        ctx.delete_buffer(self.indices);
    }
}

struct GpuRegion {
    center: Vec3,
    radius: f32,
    near: Vec<GpuMesh>,
    far: Vec<GpuMesh>,
}

/// GPU buffers of one streamed world tile.
struct GpuTile {
    terrain: Vec<(GpuMesh, Vec3, f32)>,
    regions: Vec<GpuRegion>,
    decor: GpuMesh,
    decor_center: Vec3,
    decor_radius: f32,
    ice: GpuMesh,
    ice_center: Vec3,
    ice_radius: f32,
}

impl GpuTile {
    fn upload(ctx: &mut dyn mq::RenderingBackend, t: &world::TileData) -> Self {
        GpuTile {
            terrain: t
                .terrain
                .iter()
                .map(|(m, c, r)| (GpuMesh::upload_data(ctx, m), *c, *r))
                .collect(),
            regions: t
                .regions
                .iter()
                .map(|r| GpuRegion {
                    center: r.center,
                    radius: r.radius,
                    near: r
                        .near
                        .iter()
                        .map(|m| GpuMesh::upload_data(ctx, m))
                        .collect(),
                    far: r.far.iter().map(|m| GpuMesh::upload_data(ctx, m)).collect(),
                })
                .collect(),
            decor: GpuMesh::upload_data(ctx, &t.decor),
            decor_center: t.decor_center,
            decor_radius: t.decor_radius,
            ice: GpuMesh::upload_data(ctx, &t.ice),
            ice_center: t.ice_center,
            ice_radius: t.ice_radius,
        }
    }
    fn destroy(&self, ctx: &mut dyn mq::RenderingBackend) {
        for (m, _, _) in &self.terrain {
            m.destroy(ctx);
        }
        for r in &self.regions {
            for m in r.near.iter().chain(&r.far) {
                m.destroy(ctx);
            }
        }
        self.decor.destroy(ctx);
        self.ice.destroy(ctx);
    }
}

fn meta(uniforms: &[(&str, mq::UniformType)], images: &[&str]) -> mq::ShaderMeta {
    mq::ShaderMeta {
        uniforms: mq::UniformBlockLayout {
            uniforms: uniforms
                .iter()
                .map(|(n, t)| mq::UniformDesc::new(n, *t))
                .collect(),
        },
        images: images.iter().map(|s| s.to_string()).collect(),
    }
}

/// Tile uploads and evictions done per frame; keeping these small spreads the
/// cost of a tile-boundary crossing (one row of tiles each way) over several
/// frames so no single frame stalls.
const SYNC_ADDS: usize = 1;
const SYNC_REMOVES: usize = 1;

pub struct GpuWorld {
    world_pipeline: mq::Pipeline,
    shadow_pipeline: mq::Pipeline,
    world_shader: mq::ShaderId,
    shadow_shader: mq::ShaderId,
    tiles: HashMap<(i32, i32), GpuTile>,
    mountains: GpuMesh,
    scenery: GpuMesh,
}

impl GpuWorld {
    pub fn new(w: &world::World) -> Self {
        use mq::UniformType::*;
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        let world_shader = ctx
            .new_shader(
                mq::ShaderSource::Glsl {
                    vertex: shaders::WORLD_VERTEX,
                    fragment: shaders::WORLD_FRAGMENT,
                },
                meta(
                    &[
                        ("Projection", Mat4),
                        ("Model", Mat4),
                        ("u_time", Float1),
                        ("u_cam_pos", Float3),
                        ("u_sun_dir", Float3),
                        ("u_sun_col", Float3),
                        ("u_sky_amb", Float3),
                        ("u_ground_amb", Float3),
                        ("u_fog_cool", Float3),
                        ("u_fog_warm", Float3),
                        ("u_fog_density", Float1),
                        ("u_fog_falloff", Float1),
                        ("u_exposure", Float1),
                        ("u_night", Float1),
                        ("u_light_vp", Mat4),
                        ("u_shadow_texel", Float2),
                        ("u_shadow_strength", Float1),
                        ("u_warm_pos", Float3),
                        ("u_warm_col", Float3),
                        ("u_reflect_vp", Mat4),
                        ("u_reflect_enabled", Float1),
                        ("u_fire_pos", Float3),
                        ("u_fire_power", Float1),
                    ],
                    &["u_shadow_map", "u_reflection"],
                ),
            )
            .expect("world GPU shader");
        let shadow_shader = ctx
            .new_shader(
                mq::ShaderSource::Glsl {
                    vertex: shaders::SHADOW_VERTEX,
                    fragment: shaders::SHADOW_FRAGMENT,
                },
                meta(&[("Model", Mat4), ("u_light_vp", Mat4)], &[]),
            )
            .expect("shadow GPU shader");
        let layout = [mq::BufferLayout {
            stride: std::mem::size_of::<Vertex>() as i32,
            ..Default::default()
        }];
        let attrs = [
            mq::VertexAttribute::new("position", mq::VertexFormat::Float3),
            mq::VertexAttribute::new("texcoord", mq::VertexFormat::Float2),
            mq::VertexAttribute::new("color0", mq::VertexFormat::Byte4),
            mq::VertexAttribute::new("normal", mq::VertexFormat::Float4),
        ];
        let opaque = mq::PipelineParams {
            depth_write: true,
            depth_test: mq::Comparison::LessOrEqual,
            cull_face: mq::CullFace::Back,
            ..Default::default()
        };
        let world_pipeline = ctx.new_pipeline(&layout, &attrs, world_shader, opaque);
        let shadow_pipeline = ctx.new_pipeline(&layout, &[attrs[0].clone()], shadow_shader, opaque);
        let mountains = GpuMesh::upload_data(ctx, &w.mountains);
        let cabin = crate::scenery::cabin();
        let scenery = GpuMesh::upload_mesh(ctx, &cabin);
        let mut g = Self {
            world_pipeline,
            shadow_pipeline,
            world_shader,
            shadow_shader,
            tiles: HashMap::new(),
            mountains,
            scenery,
        };
        g.sync_all(w);
        g
    }

    /// Bring the uploaded tiles in line with the world, doing only a small
    /// amount of work per call so that crossing a tile boundary (which evicts
    /// a row of old tiles and admits a row of new ones) never stalls a frame on
    /// a burst of GL uploads and deletes. Call every frame; returns true when a
    /// tile was uploaded (the shadow map then needs refreshing).
    pub fn sync(&mut self, w: &world::World) -> bool {
        self.sync_budget(w, SYNC_ADDS, SYNC_REMOVES)
    }

    /// Complete every pending upload and removal immediately (startup and
    /// teleports).
    pub fn sync_all(&mut self, w: &world::World) {
        {
            let mut gl = unsafe { macroquad::window::get_internal_gl() };
            gl.flush();
        }
        self.sync_budget(w, usize::MAX, usize::MAX);
    }

    /// `sync` runs at the top of the frame, after `next_frame` has already
    /// submitted the previous frame, so the buffer calls below can go straight
    /// to the context without another flush.
    fn sync_budget(&mut self, w: &world::World, add_budget: usize, remove_budget: usize) -> bool {
        let mut add: Vec<(i32, i32)> = Vec::new();
        for &k in w.tiles.keys() {
            if w.in_view(k) && !self.tiles.contains_key(&k) {
                add.push(k);
            }
        }
        let mut remove: Vec<(i32, i32)> = self
            .tiles
            .keys()
            .copied()
            .filter(|k| !w.in_view(*k) || !w.tiles.contains_key(k))
            .collect();
        if add.is_empty() && remove.is_empty() {
            return false;
        }
        add.sort_unstable();
        remove.sort_unstable();
        let gl = unsafe { macroquad::window::get_internal_gl() };
        let ctx = &mut *gl.quad_context;
        for k in remove.into_iter().take(remove_budget) {
            if let Some(t) = self.tiles.remove(&k) {
                t.destroy(ctx);
            }
        }
        let mut added = false;
        for k in add.into_iter().take(add_budget) {
            if let Some(td) = w.tiles.get(&k) {
                self.tiles.insert(k, GpuTile::upload(ctx, td));
                added = true;
            }
        }
        added
    }

    pub fn invalidate(&mut self, key: (i32, i32)) {
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        if let Some(tile) = self.tiles.remove(&key) {
            tile.destroy(&mut *gl.quad_context);
        }
    }

    pub fn destroy(&self) {
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        for t in self.tiles.values() {
            t.destroy(ctx);
        }
        for m in [&self.mountains, &self.scenery] {
            m.destroy(ctx);
        }
        ctx.delete_pipeline(self.world_pipeline);
        ctx.delete_pipeline(self.shadow_pipeline);
        ctx.delete_shader(self.world_shader);
        ctx.delete_shader(self.shadow_shader);
    }

    pub fn shadow(&self, rt: mq::RenderPass, focus: Vec3, vp: Mat4) {
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        ctx.begin_pass(Some(rt), mq::PassAction::Nothing);
        ctx.apply_pipeline(&self.shadow_pipeline);
        let mut u = Vec::with_capacity(32);
        u.extend_from_slice(&Mat4::IDENTITY.to_cols_array());
        u.extend_from_slice(&vp.to_cols_array());
        ctx.apply_uniforms_from_bytes(u.as_ptr().cast(), u.len() * 4);
        for tile in self.tiles.values() {
            for (m, center, radius) in &tile.terrain {
                if center.distance(focus) < 52.0 * 1.35 + radius + 4.0 {
                    m.draw(ctx, &[]);
                }
            }
            for r in &tile.regions {
                let d = r.center.distance(focus);
                if d > 52.0 * 1.45 + r.radius + 12.0 {
                    continue;
                }
                for m in if d - r.radius < 24.0 { &r.near } else { &r.far } {
                    m.draw(ctx, &[]);
                }
            }
            if tile.decor_center.distance(focus) < 52.0 * 1.45 + tile.decor_radius + 6.0 {
                tile.decor.draw(ctx, &[]);
            }
        }
        self.scenery.draw(ctx, &[]);
        ctx.end_render_pass();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene(
        &self,
        rt: mq::RenderPass,
        projection: Mat4,
        eye: Vec3,
        fwd: Vec3,
        cos_half: f32,
        look: &Look,
        time: f32,
        light_vp: Mat4,
        shadow_texel: f32,
        reflect_vp: Mat4,
        reflect: bool,
        shadow: mq::TextureId,
        reflection: mq::TextureId,
        reflection_only: bool,
        fire_power: f32,
    ) {
        let mut u = Vec::with_capacity(100);
        u.extend_from_slice(&projection.to_cols_array());
        u.extend_from_slice(&Mat4::IDENTITY.to_cols_array());
        u.push(time);
        for v in [
            eye,
            look.sun,
            look.sun_col,
            look.sky_amb,
            look.ground_amb,
            look.fog_cool,
            look.fog_warm,
        ] {
            u.extend_from_slice(&v.to_array());
        }
        u.extend_from_slice(&[
            look.fog_density,
            look.fog_falloff,
            look.exposure,
            look.night,
        ]);
        u.extend_from_slice(&light_vp.to_cols_array());
        u.extend_from_slice(&[shadow_texel, shadow_texel, 0.94 - 0.18 * look.night]);
        let warm_pos = vec3(
            crate::scenery::CABIN_X + 0.55,
            world::ground_height(crate::scenery::CABIN_X, crate::scenery::CABIN_Z) + 2.05,
            crate::scenery::CABIN_Z + 3.10,
        );
        let warm = 5.5 * look.night;
        u.extend_from_slice(&warm_pos.to_array());
        u.extend_from_slice(&[warm, warm * 0.50, warm * 0.20]);
        u.extend_from_slice(&reflect_vp.to_cols_array());
        u.push(if reflect { 1.0 } else { 0.0 });
        u.extend_from_slice(&(crate::firewood::camp_position() + Vec3::Y * 0.65).to_array());
        u.push(fire_power);
        let images = [shadow, reflection];
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        ctx.begin_pass(Some(rt), mq::PassAction::Nothing);
        ctx.apply_pipeline(&self.world_pipeline);
        ctx.apply_uniforms_from_bytes(u.as_ptr().cast(), u.len() * 4);
        let lake = vec3(world::LAKE_CX, world::LAKE_Y, world::LAKE_CZ);
        if reflection_only {
            self.scenery.draw(ctx, &images);
            for tile in self.tiles.values() {
                if tile.decor_center.distance(lake) < 85.0 + tile.decor_radius {
                    tile.decor.draw(ctx, &images);
                }
                for r in &tile.regions {
                    if r.center.distance(lake) < 85.0 + r.radius {
                        for m in &r.far {
                            m.draw(ctx, &images);
                        }
                    }
                }
            }
        } else {
            // The far range goes down first so streamed tiles win depth ties
            // where both represent the same mountains up close.
            self.mountains.draw(ctx, &images);
            for tile in self.tiles.values() {
                if world::sphere_visible(tile.decor_center, tile.decor_radius, eye, fwd, cos_half) {
                    tile.decor.draw(ctx, &images);
                }
                for r in &tile.regions {
                    if !world::sphere_visible(r.center, r.radius, eye, fwd, cos_half) {
                        continue;
                    }
                    for m in if r.center.distance(eye) - r.radius < 58.0 {
                        &r.near
                    } else {
                        &r.far
                    } {
                        m.draw(ctx, &images);
                    }
                }
                if tile.ice.count > 0
                    && world::sphere_visible(tile.ice_center, tile.ice_radius, eye, fwd, cos_half)
                {
                    tile.ice.draw(ctx, &images);
                }
                for (m, center, radius) in &tile.terrain {
                    if world::sphere_visible(*center, *radius, eye, fwd, cos_half) {
                        m.draw(ctx, &images);
                    }
                }
            }
            self.scenery.draw(ctx, &images);
        }
        ctx.end_render_pass();
    }
}
