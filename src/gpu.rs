//! Immutable GPU buffers for world geometry. Dynamic effects still use macroquad.
use crate::{Look, shaders, world};
use macroquad::miniquad as mq;
use macroquad::prelude::*;

struct GpuMesh {
    vertices: mq::BufferId,
    indices: mq::BufferId,
    count: i32,
}
impl GpuMesh {
    fn upload(ctx: &mut dyn mq::RenderingBackend, mesh: &Mesh) -> Self {
        Self {
            vertices: ctx.new_buffer(
                mq::BufferType::VertexBuffer,
                mq::BufferUsage::Immutable,
                mq::BufferSource::slice(&mesh.vertices),
            ),
            indices: ctx.new_buffer(
                mq::BufferType::IndexBuffer,
                mq::BufferUsage::Immutable,
                mq::BufferSource::slice(&mesh.indices),
            ),
            count: mesh.indices.len() as i32,
        }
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
pub struct GpuWorld {
    world_pipeline: mq::Pipeline,
    shadow_pipeline: mq::Pipeline,
    world_shader: mq::ShaderId,
    shadow_shader: mq::ShaderId,
    terrain: Vec<GpuMesh>,
    regions: Vec<(Vec<GpuMesh>, Vec<GpuMesh>)>,
    rocks: GpuMesh,
    ice: GpuMesh,
    mountains: GpuMesh,
    scenery: GpuMesh,
}
impl GpuWorld {
    pub fn new(w: &world::World, scenery: &Mesh) -> Self {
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
                        ("u_light_vp", Mat4),
                        ("u_shadow_texel", Float2),
                        ("u_shadow_strength", Float1),
                        ("u_reflect_vp", Mat4),
                        ("u_reflect_enabled", Float1),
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
        Self {
            world_pipeline,
            shadow_pipeline,
            world_shader,
            shadow_shader,
            terrain: w
                .terrain
                .iter()
                .map(|(m, _, _)| GpuMesh::upload(ctx, m))
                .collect(),
            regions: w
                .regions
                .iter()
                .map(|r| {
                    (
                        r.near.iter().map(|m| GpuMesh::upload(ctx, m)).collect(),
                        r.far.iter().map(|m| GpuMesh::upload(ctx, m)).collect(),
                    )
                })
                .collect(),
            rocks: GpuMesh::upload(ctx, &w.rocks),
            ice: GpuMesh::upload(ctx, &w.ice),
            mountains: GpuMesh::upload(ctx, &w.mountains),
            scenery: GpuMesh::upload(ctx, scenery),
        }
    }
    pub fn destroy(&self) {
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        for m in &self.terrain {
            m.destroy(ctx);
        }
        for (near, far) in &self.regions {
            for m in near.iter().chain(far) {
                m.destroy(ctx);
            }
        }
        for m in [&self.rocks, &self.ice, &self.mountains, &self.scenery] {
            m.destroy(ctx);
        }
        ctx.delete_pipeline(self.world_pipeline);
        ctx.delete_pipeline(self.shadow_pipeline);
        ctx.delete_shader(self.world_shader);
        ctx.delete_shader(self.shadow_shader);
    }
    pub fn shadow(&self, rt: mq::RenderPass, w: &world::World, focus: Vec3, vp: Mat4) {
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        ctx.begin_pass(Some(rt), mq::PassAction::Nothing);
        ctx.apply_pipeline(&self.shadow_pipeline);
        let mut u = Vec::with_capacity(32);
        u.extend_from_slice(&Mat4::IDENTITY.to_cols_array());
        u.extend_from_slice(&vp.to_cols_array());
        ctx.apply_uniforms_from_bytes(u.as_ptr().cast(), u.len() * 4);
        for (m, (_, center, radius)) in self.terrain.iter().zip(&w.terrain) {
            if center.distance(focus) < 52.0 * 1.35 + radius + 4.0 {
                m.draw(ctx, &[]);
            }
        }
        for ((near, far), r) in self.regions.iter().zip(&w.regions) {
            let d = r.center.distance(focus);
            if d > 52.0 * 1.45 + r.radius + 12.0 {
                continue;
            }
            for m in if d - r.radius < 24.0 { near } else { far } {
                m.draw(ctx, &[]);
            }
        }
        self.rocks.draw(ctx, &[]);
        self.scenery.draw(ctx, &[]);
        ctx.end_render_pass();
    }
    #[allow(clippy::too_many_arguments)]
    pub fn scene(
        &self,
        rt: mq::RenderPass,
        w: &world::World,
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
        u.extend_from_slice(&[look.fog_density, look.fog_falloff, look.exposure]);
        u.extend_from_slice(&light_vp.to_cols_array());
        u.extend_from_slice(&[shadow_texel, shadow_texel, 0.94]);
        u.extend_from_slice(&reflect_vp.to_cols_array());
        u.push(if reflect { 1.0 } else { 0.0 });
        let images = [shadow, reflection];
        let mut gl = unsafe { macroquad::window::get_internal_gl() };
        gl.flush();
        let ctx = &mut *gl.quad_context;
        ctx.begin_pass(Some(rt), mq::PassAction::Nothing);
        ctx.apply_pipeline(&self.world_pipeline);
        ctx.apply_uniforms_from_bytes(u.as_ptr().cast(), u.len() * 4);
        let lake = vec3(world::LAKE_CX, world::LAKE_Y, world::LAKE_CZ);
        if reflection_only {
            for ((_, far), r) in self.regions.iter().zip(&w.regions) {
                if r.center.distance(lake) < 85.0 + r.radius {
                    for m in far {
                        m.draw(ctx, &images);
                    }
                }
            }
        } else {
            self.rocks.draw(ctx, &images);
            for ((near, far), r) in self.regions.iter().zip(&w.regions) {
                if !world::sphere_visible(r.center, r.radius, eye, fwd, cos_half) {
                    continue;
                }
                for m in if r.center.distance(eye) - r.radius < 58.0 {
                    near
                } else {
                    far
                } {
                    m.draw(ctx, &images);
                }
            }
            if world::sphere_visible(lake, 25.0, eye, fwd, cos_half) {
                self.ice.draw(ctx, &images);
            }
            for (m, (_, center, radius)) in self.terrain.iter().zip(&w.terrain) {
                if world::sphere_visible(*center, *radius, eye, fwd, cos_half) {
                    m.draw(ctx, &images);
                }
            }
            self.scenery.draw(ctx, &images);
            self.mountains.draw(ctx, &images);
        }
        ctx.end_render_pass();
    }
}
