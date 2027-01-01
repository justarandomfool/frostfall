//! Falling snow: a CPU-simulated swarm of flakes in a box that wraps around
//! the camera, rebuilt into camera-facing billboards every frame. Three looks
//! share one batch: tiny soft discs, six-armed crystals and out-of-focus bokeh
//! near the lens, with a fraction of the flakes smeared along their fall.
//!
//! Flakes are spawned densely around the camera rather than spread evenly
//! through the whole box, so there is always plenty of drifting snow both
//! close to the lens and out in the trees. The mesh's vertex buffers are kept
//! between frames to avoid per-frame allocation.

use macroquad::prelude::*;

use crate::noise::Rng;

const COUNT: usize = 5000;

/// How far above the camera the snow volume is centred. With a 10.5 m half
/// height the box reaches from ~1.3 m below the player's feet to ~18 m above
/// eye level, so nearly every simulated flake is in the air instead of being
/// wasted underground (the old camera-centred box put over a third below you).
const Y_OFF: f32 = 7.5;

pub struct SnowSystem {
    pos: Vec<Vec3>,
    fall: Vec<f32>,
    size: Vec<f32>,
    phase: Vec<f32>,
    bright: Vec<f32>,
    streak: Vec<f32>,
    crystal: Vec<f32>,
    seed: Vec<f32>,
    half: Vec3,
    mesh: Mesh,
}

#[inline]
fn wrap(v: f32, half: f32) -> f32 {
    let s = half * 2.0;
    let mut x = (v + half) % s;
    if x < 0.0 {
        x += s;
    }
    x - half
}

#[inline]
fn signed_pow(v: f32, exp: f32) -> f32 {
    v.signum() * v.abs().powf(exp)
}

impl SnowSystem {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed ^ 0x51f0_9a3c);
        let half = vec3(22.0, 10.5, 22.0);
        let mut pos = Vec::with_capacity(COUNT);
        let mut fall = Vec::with_capacity(COUNT);
        let mut size = Vec::with_capacity(COUNT);
        let mut phase = Vec::with_capacity(COUNT);
        let mut bright = Vec::with_capacity(COUNT);
        let mut streak = Vec::with_capacity(COUNT);
        let mut crystal = Vec::with_capacity(COUNT);
        let mut flake_seed = Vec::with_capacity(COUNT);
        for _ in 0..COUNT {
            // Cluster horizontally toward the camera: about half of the flakes
            // start within a third of the box radius, where the eye can see
            // detail, while the rest fill out the deeper air.
            let x = half.x * signed_pow(rng.range(-1.0, 1.0), 1.8);
            let z = half.z * signed_pow(rng.range(-1.0, 1.0), 1.8);
            let y = rng.range(-half.y, half.y);
            pos.push(vec3(x, y, z));
            fall.push(0.52 + 0.95 * rng.f32());
            // Most flakes are small; a few larger ones carry the crystals.
            let s = 0.015 + 0.056 * rng.f32().powf(2.2);
            size.push(s);
            phase.push(rng.range(0.0, std::f32::consts::TAU));
            bright.push(rng.f32());
            streak.push(rng.f32());
            crystal.push(if s > 0.031 && rng.f32() < 0.62 {
                1.0
            } else {
                0.0
            });
            flake_seed.push(rng.f32());
        }
        SnowSystem {
            pos,
            fall,
            size,
            phase,
            bright,
            streak,
            crystal,
            seed: flake_seed,
            half,
            mesh: Mesh {
                vertices: Vec::with_capacity(COUNT * 4),
                indices: Vec::with_capacity(COUNT * 6),
                texture: None,
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_and_build(
        &mut self,
        cam: Vec3,
        right: Vec3,
        up: Vec3,
        fwd: Vec3,
        sun: Vec3,
        time: f32,
        dt: f32,
        wind_gain: f32,
        tan_half_fov: f32,
        night: f32,
    ) -> &Mesh {
        self.mesh.vertices.clear();
        self.mesh.indices.clear();
        // Slow gust fronts ride through the storm, so the whole snowfall leans
        // and relaxes together instead of drifting at a constant speed.
        let gust = 0.80 + 0.26 * (time * 0.23).sin() + 0.14 * (time * 0.57 + 1.3).sin();
        let gust_z = 0.82 + 0.22 * (time * 0.19 + 2.0).cos();
        let wind = vec3(
            ((0.92 + 0.30 * (time * 0.31).cos()) * gust + 0.16 * (time * 0.71).sin()) * wind_gain,
            0.0,
            ((0.40 + 0.22 * (time * 0.27).sin()) * gust_z) * wind_gain,
        );
        // Daylight flakes are sun-warmed cream against cool blue; at night the
        // whole snowfall turns to dim moonlit blue-silver.
        let night = night.clamp(0.0, 1.0);
        let warm = vec3(1.0, 0.86, 0.66).lerp(vec3(0.62, 0.72, 0.96), night);
        let cool = vec3(0.90, 0.94, 1.0).lerp(vec3(0.46, 0.56, 0.82), night);
        let dim = 1.0 - 0.20 * night;
        // Pixels per unit of angular size, for sizing the dendrite arms.
        let px_scale = (screen_height() * 0.5) / tan_half_fov.clamp(0.1, 1.5);
        for i in 0..COUNT {
            let ph = self.phase[i];
            // Each flake flutters on its own little orbit around the wind,
            // giving the fall a sideways swirl instead of straight verticals.
            let sp = 0.75 + 0.5 * self.bright[i];
            let sx =
                (time * 0.90 * sp + ph * 1.7).sin() * 0.42 + (time * 2.10 + ph * 3.1).sin() * 0.14;
            let sz =
                (time * 0.72 * sp + ph * 2.3).cos() * 0.42 + (time * 1.70 + ph * 2.7).cos() * 0.14;
            let v = vec3(wind.x + sx, -self.fall[i], wind.z + sz);
            let mut p = self.pos[i] + v * dt;
            let rel = p - cam;
            // Wrap around a volume centred Y_OFF above the eye. `w` is the
            // flake position relative to the camera.
            let w = vec3(
                wrap(rel.x, self.half.x),
                wrap(rel.y - Y_OFF, self.half.y) + Y_OFF,
                wrap(rel.z, self.half.z),
            );
            p = cam + w;
            self.pos[i] = p;

            // Skip what is behind the view and far outside the widened frustum.
            let forward = w.dot(fwd);
            if forward < -1.5 {
                continue;
            }
            let dist = w.length();
            if dist > self.half.x * 1.25 {
                continue;
            }
            let near = (1.0 - (dist / 13.0).clamp(0.0, 1.0)).powf(1.5);
            let mut sz = self.size[i] * (1.0 + 0.62 * near);
            // Cap the apparent size so a flake passing the lens becomes a
            // modest bokeh disc, never a screen-filling blob.
            sz = sz.min(0.023 * dist + 0.005);
            let fade_near = ((dist - 0.45) / 1.1).clamp(0.0, 1.0);
            let fade_far = 1.0 - ((dist - 12.0) / 10.0).clamp(0.0, 1.0);
            if fade_near <= 0.0 || fade_far <= 0.0 {
                continue;
            }
            let bokeh = (1.0 - dist / 3.1).clamp(0.0, 1.0).powf(1.2);
            let dir = if dist > 1e-4 { w / dist } else { fwd };
            let toward_sun = dir.dot(sun).max(0.0);
            let twinkle = 0.84 + 0.16 * (time * 3.1 + ph * 5.0).sin();
            let glow = 0.74 + 0.46 * toward_sun * toward_sun;
            let crystal = self.crystal[i];
            let alpha = (0.44 + 0.44 * self.bright[i])
                * (0.86 + 0.14 * crystal)
                * twinkle
                * glow
                * fade_near
                * fade_far
                * (1.0 - 0.30 * bokeh)
                * dim;
            if alpha < 0.012 {
                continue;
            }
            let c = cool.lerp(warm, (toward_sun.powf(1.5) * 0.88).clamp(0.0, 1.0));
            let col = [
                (c.x.clamp(0.0, 1.0) * 255.0) as u8,
                (c.y.clamp(0.0, 1.0) * 255.0) as u8,
                (c.z.clamp(0.0, 1.0) * 255.0) as u8,
                (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            ];
            // A few flakes caught in gusts smear into short teardrops along
            // their screen-space velocity; the rest stay round.
            let stretchy = self.streak[i] > 0.88 && bokeh < 0.3 && crystal < 0.5;
            let (rx, ux, hx, hy) = if stretchy {
                let vx = v.dot(right);
                let vy = v.dot(up);
                let vm = (vx * vx + vy * vy).sqrt().max(0.001);
                let ax = vx / vm;
                let ay = vy / vm;
                let along = right * ax + up * ay;
                let across = right * (-ay) + up * ax;
                (along, across, sz * (1.25 + 0.55 * vm), sz * 0.62)
            } else {
                (right, up, sz, sz)
            };
            // Apparent radius of the billboard in pixels: the shader uses it to
            // keep crystal arms a consistent, resolvable width instead of
            // turning tiny flakes into fuzzy asterisks.
            let px = sz / dist.max(0.05) * px_scale;
            let shape = if stretchy || bokeh > 0.3 {
                0.0
            } else {
                crystal
            };
            let n = vec4(self.seed[i], bokeh, shape, px.min(64.0));
            let base = self.mesh.vertices.len() as u16;
            self.mesh.vertices.push(Vertex {
                position: p - rx * hx - ux * hy,
                uv: vec2(0.0, 0.0),
                color: col,
                normal: n,
            });
            self.mesh.vertices.push(Vertex {
                position: p + rx * hx - ux * hy,
                uv: vec2(1.0, 0.0),
                color: col,
                normal: n,
            });
            self.mesh.vertices.push(Vertex {
                position: p + rx * hx + ux * hy,
                uv: vec2(1.0, 1.0),
                color: col,
                normal: n,
            });
            self.mesh.vertices.push(Vertex {
                position: p - rx * hx + ux * hy,
                uv: vec2(0.0, 1.0),
                color: col,
                normal: n,
            });
            self.mesh.indices.extend_from_slice(&[
                base,
                base + 1,
                base + 2,
                base,
                base + 2,
                base + 3,
            ]);
        }
        &self.mesh
    }
}
