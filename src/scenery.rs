//! Procedural landmarks and small forest details.
use crate::{noise::Rng, world};
use macroquad::prelude::*;

pub const CABIN_X: f32 = 5.0;
pub const CABIN_Z: f32 = -65.0;

pub struct Builder {
    pub mesh: Mesh,
}
impl Builder {
    pub fn new() -> Self {
        Self {
            mesh: Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                texture: None,
            },
        }
    }
    fn face(&mut self, points: &[Vec3], color: Vec3, material: f32) {
        if self.mesh.vertices.len() + points.len() > u16::MAX as usize {
            return;
        }
        let n = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let base = self.mesh.vertices.len() as u16;
        let c = [
            (color.x.clamp(0.0, 1.0) * 255.0) as u8,
            (color.y.clamp(0.0, 1.0) * 255.0) as u8,
            (color.z.clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ];
        for &p in points {
            self.mesh.vertices.push(Vertex {
                position: p,
                uv: vec2(0.0, 0.9),
                color: c,
                normal: vec4(n.x, n.y, n.z, material),
            });
        }
        for i in 1..points.len() - 1 {
            self.mesh
                .indices
                .extend_from_slice(&[base, base + i as u16, base + i as u16 + 1]);
        }
    }
    fn box_at(&mut self, c: Vec3, h: Vec3, col: Vec3, mat: f32) {
        let p = [
            c + vec3(-h.x, -h.y, -h.z),
            c + vec3(h.x, -h.y, -h.z),
            c + vec3(h.x, h.y, -h.z),
            c + vec3(-h.x, h.y, -h.z),
            c + vec3(-h.x, -h.y, h.z),
            c + vec3(h.x, -h.y, h.z),
            c + vec3(h.x, h.y, h.z),
            c + vec3(-h.x, h.y, h.z),
        ];
        for f in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
            [3, 7, 6, 2],
            [0, 1, 5, 4],
        ] {
            self.face(&[p[f[0]], p[f[1]], p[f[2]], p[f[3]]], col, mat);
        }
    }
    fn tube(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, col: Vec3, sides: usize) {
        let axis = (b - a).normalize_or_zero();
        let u = axis
            .cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y })
            .normalize_or_zero();
        let v = axis.cross(u);
        for i in 0..sides {
            let angle = |j: usize| j as f32 * std::f32::consts::TAU / sides as f32;
            let d = |j| u * angle(j).cos() + v * angle(j).sin();
            let p = d(i);
            let q = d(i + 1);
            self.face(&[a + p * ra, a + q * ra, b + q * rb, b + p * rb], col, 2.0);
            self.face(&[a, a + q * ra, a + p * ra], col, 2.0);
            self.face(&[b, b + p * rb, b + q * rb], col, 2.0);
        }
    }
    pub fn footprint(&mut self, p: Vec3, yaw: f32, fade: f32) {
        let f = vec3(yaw.sin(), 0.0, -yaw.cos());
        let r = vec3(yaw.cos(), 0.0, yaw.sin());
        let col = world::srgb(0.61 + 0.20 * fade, 0.69 + 0.16 * fade, 0.80 + 0.11 * fade);
        let edge = |i: usize| {
            let a = -(i as f32) * std::f32::consts::TAU / 12.0;
            let q = p + r * (a.cos() * 0.105) + f * (a.sin() * 0.22);
            vec3(q.x, world::ground_height(q.x, q.z) + 0.035, q.z)
        };
        for i in 0..12 {
            self.face(&[p + Vec3::Y * 0.025, edge(i + 1), edge(i)], col, 2.0);
        }
    }
}

/// The log cabin by the lake: the one hand-placed landmark of the valley.
pub fn cabin() -> Mesh {
    let mut b = Builder::new();
    let wood = world::srgb(0.34, 0.19, 0.10);
    let dark = world::srgb(0.16, 0.10, 0.07);
    let snow = world::srgb(0.88, 0.92, 0.98);
    let x = CABIN_X;
    let z = CABIN_Z;
    let y = world::ground_height(x, z) + 0.12;
    let at = |dx, dy, dz| vec3(x + dx, y + dy, z + dz);
    b.box_at(
        at(0.0, 0.10, 0.0),
        vec3(2.55, 0.32, 2.15),
        world::srgb(0.30, 0.31, 0.34),
        2.0,
    );
    for i in 0..10 {
        b.box_at(
            at(0.0, 0.49 + i as f32 * 0.26, 0.0),
            vec3(2.4, 0.135, 2.0),
            wood * (0.88 + 0.10 * (i % 3) as f32),
            2.0,
        );
    }
    // Gable roof, with a thick layer of snow over each slope.
    for side in [-1.0f32, 1.0] {
        let a = at(0.0, 4.28, -2.42);
        let c = at(0.0, 4.28, 2.42);
        let d = at(side * 2.85, 2.95, 2.42);
        let e = at(side * 2.85, 2.95, -2.42);
        let pts = if side > 0.0 {
            [a, c, d, e]
        } else {
            [a, e, d, c]
        };
        b.face(&pts, dark, 2.0);
        let pts = pts.map(|p| p + Vec3::Y * 0.14);
        b.face(&pts, snow, 2.0);
        b.box_at(
            at(side * 2.78, 2.99, 0.0),
            vec3(0.09, 0.15, 2.42),
            snow,
            2.0,
        );
    }
    // Snow along the front eaves makes the roof readable from the path.
    for side in [-1.0f32, 1.0] {
        b.tube(
            at(0.0, 4.35, 2.44),
            at(side * 2.85, 3.05, 2.44),
            0.10,
            0.10,
            snow,
            8,
        );
    }
    for i in 0..9 {
        b.box_at(
            at(0.0, 0.62 + i as f32 * 0.26, 2.006),
            vec3(2.38, 0.012, 0.015),
            dark,
            2.0,
        );
    }
    for dz in [-2.0f32, 2.0] {
        let a = at(-2.4, 3.0, dz);
        let c = at(2.4, 3.0, dz);
        let top = at(0.0, 4.18, dz);
        if dz > 0.0 {
            b.face(&[a, c, top], wood, 2.0);
        } else {
            b.face(&[c, a, top], wood, 2.0);
        }
    }
    b.box_at(
        at(1.35, 4.10, -0.70),
        vec3(0.28, 0.85, 0.28),
        world::srgb(0.28, 0.27, 0.27),
        2.0,
    );
    b.box_at(at(1.35, 4.94, -0.70), vec3(0.36, 0.10, 0.36), snow, 2.0);
    b.box_at(at(-1.20, 1.42, 2.025), vec3(0.49, 1.13, 0.065), dark, 2.0);
    b.box_at(
        at(-0.88, 1.35, 2.12),
        vec3(0.06, 0.06, 0.055),
        vec3(0.42, 0.28, 0.10),
        2.0,
    );
    for wx in [0.15f32, 1.50] {
        b.box_at(at(wx, 1.90, 2.06), vec3(0.52, 0.57, 0.07), dark, 2.0);
        b.box_at(
            at(wx, 1.90, 2.14),
            vec3(0.43, 0.47, 0.025),
            vec3(1.0, 0.46, 0.13),
            5.0,
        );
        b.box_at(at(wx, 1.90, 2.18), vec3(0.025, 0.47, 0.025), dark, 2.0);
        b.box_at(at(wx, 1.90, 2.18), vec3(0.43, 0.025, 0.025), dark, 2.0);
    }
    b.mesh
}

/// Append one tile's worth of undergrowth (snowfield grasses, shrubs, fallen
/// logs, or fen reeds and bog grass) to `mesh`. Deterministic from the tile
/// coordinate and the world seed, so workers can build tiles independently.
pub fn append_undergrowth(mesh: &mut Mesh, tx: i32, tz: i32, seed: u32) {
    let base = mesh.vertices.len();
    if base > u16::MAX as usize {
        return;
    }
    let mut b = Builder::new();
    add_undergrowth(&mut b, tx, tz, seed);
    if base + b.mesh.vertices.len() > u16::MAX as usize {
        return;
    }
    mesh.vertices.extend_from_slice(&b.mesh.vertices);
    mesh.indices
        .extend(b.mesh.indices.iter().map(|&i| i + base as u16));
}

#[cfg(test)]
pub fn undergrowth(tx: i32, tz: i32, seed: u32) -> Mesh {
    let mut m = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    append_undergrowth(&mut m, tx, tz, seed);
    m
}

fn add_undergrowth(b: &mut Builder, tx: i32, tz: i32, seed: u32) {
    let x0 = tx as f32 * world::TILE;
    let z0 = tz as f32 * world::TILE;
    let mut rng = Rng::new(world::tile_seed(tx, tz, seed) ^ 0x5ca7_7e12);
    let wood = world::srgb(0.34, 0.19, 0.10);
    let grass = world::srgb(0.45, 0.37, 0.22);
    let green = world::srgb(0.19, 0.28, 0.22);
    let snow = world::srgb(0.88, 0.92, 0.98);
    let straw = world::srgb(0.62, 0.52, 0.30);
    let reed = world::srgb(0.50, 0.42, 0.25);
    let cattail = world::srgb(0.28, 0.19, 0.11);
    let bog_moss = world::srgb(0.33, 0.36, 0.28);
    let (center_fen, _) = world::fen_sample(x0 + world::TILE * 0.5, z0 + world::TILE * 0.5);
    let attempts = if center_fen > 0.3 { 170 } else { 66 };
    for _ in 0..attempts {
        let x = rng.range(x0 + 0.6, x0 + world::TILE - 0.6);
        let z = rng.range(z0 + 0.6, z0 + world::TILE - 0.6);
        let kind = rng.f32();
        let r1 = rng.f32();
        let r2 = rng.f32();
        let mut rng3 = Rng::new(rng.next_u32());
        if world::lake_e(x, z) < 1.25 {
            continue;
        }
        let (fen, _) = world::fen_sample(x, z);
        let y = world::ground_height(x, z);
        let p = vec3(x, y - 0.03, z);
        if fen >= 0.35 {
            // ---- Frostfen: reeds through the ice, sedge tufts, mossy tussocks
            if world::on_ice(x, z) {
                if r2 >= 0.84 {
                    continue;
                }
                // Cattail / reed clusters pushing through the pool ice.
                let stalks = 3 + (r1 * 4.0) as usize;
                for _ in 0..stalks {
                    let a = rng3.range(0.0, std::f32::consts::TAU);
                    let lean = rng3.range(0.05, 0.22);
                    let h = rng3.range(0.75, 1.45);
                    let base = p + vec3(a.cos() * lean, 0.0, a.sin() * lean);
                    let tip = base + vec3(a.cos() * lean * 1.6, h, a.sin() * lean * 1.6);
                    b.tube(base, tip, 0.012, 0.008, reed, 4);
                    if rng3.f32() < 0.55 {
                        // Brown velvet cattail head below the whisper-thin tip.
                        let head = tip - vec3(0.0, rng3.range(0.20, 0.32), 0.0);
                        b.tube(head, head + Vec3::Y * 0.20, 0.036, 0.032, cattail, 5);
                    }
                }
            } else if r2 < 0.72 {
                // Frosted sedge tussock: a fan of tall straw / moss blades.
                let blades = 6 + (r1 * 4.0) as usize;
                let tall = rng3.range(0.32, 0.68);
                for j in 0..blades {
                    let a = j as f32 * 1.15 + rng3.range(-0.4, 0.4);
                    let d = vec3(a.cos(), 0.0, a.sin());
                    let bend = rng3.range(0.18, 0.42);
                    let tip = p + d * (bend + 0.12) + Vec3::Y * (tall * rng3.range(0.7, 1.15));
                    let side = vec3(-d.z, 0.0, d.x) * 0.042;
                    let col = if j % 3 == 0 { bog_moss } else { straw };
                    b.face(&[p - side, p + side, tip], col, 2.0);
                    b.face(&[tip, p + side, p - side], col, 2.0);
                }
            } else {
                // Low mossy bog tussock with a rounded snow cap resting on it.
                let rad = rng3.range(0.22, 0.42);
                let top_y = rng3.range(0.18, 0.32);
                b.tube(
                    p - Vec3::Y * 0.08,
                    p + Vec3::Y * top_y,
                    rad,
                    rad * 0.54,
                    bog_moss,
                    6,
                );
                b.tube(
                    p + Vec3::Y * (top_y - 0.04),
                    p + Vec3::Y * (top_y + rng3.range(0.10, 0.17)),
                    rad * 0.66,
                    rad * 0.36,
                    snow,
                    6,
                );
            }
            continue;
        }
        // ---- Snowfield undergrowth (unchanged mix from the valley floor)
        if kind < 0.18 {
            // Low, snow-tipped shrubs with branching stems.
            for j in 0..5 {
                let a = j as f32 * 1.2566 + rng3.f32() * 0.4;
                let tip = p + vec3(a.cos() * 0.36, rng3.range(0.30, 0.62), a.sin() * 0.36);
                b.tube(p, tip, 0.025, 0.008, wood, 4);
                b.box_at(tip, vec3(0.10, 0.075, 0.10), green, 2.0);
                b.box_at(tip + Vec3::Y * 0.065, vec3(0.095, 0.026, 0.095), snow, 2.0);
            }
        } else if kind < 0.30 {
            let dir = vec3(rng3.range(-1.0, 1.0), 0.0, rng3.range(-1.0, 1.0)).normalize_or_zero();
            let end = p + dir * rng3.range(1.3, 2.8);
            let end = vec3(end.x, world::ground_height(end.x, end.z) + 0.10, end.z);
            b.tube(p + Vec3::Y * 0.10, end, 0.14, 0.09, wood, 7);
            b.tube(
                (p + end) * 0.5,
                (p + end) * 0.5 + vec3(0.22, 0.32, 0.12),
                0.05,
                0.01,
                wood,
                5,
            );
        } else {
            for j in 0..5 {
                let a = j as f32 * 1.2566 + rng3.f32();
                let d = vec3(a.cos(), 0.0, a.sin());
                let tip = p + d * rng3.range(0.12, 0.30) + Vec3::Y * rng3.range(0.22, 0.55);
                let side = vec3(-d.z, 0.0, d.x) * 0.025;
                let col = if j % 3 == 0 { green } else { grass };
                b.face(&[p - side, p + side, tip], col, 2.0);
                b.face(&[tip, p + side, p - side], col, 2.0);
            }
        }
    }
}

pub fn birds(time: f32) -> Mesh {
    let mut b = Builder::new();
    let col = world::srgb(0.19, 0.20, 0.23);
    for i in 0..4 {
        let t = time * 0.11 + i as f32 * 0.13;
        let p = vec3(
            32.0 * t.cos() - 4.0,
            12.0 + i as f32 * 0.8 + 2.0 * (t * 1.7).sin(),
            -54.0 + 17.0 * t.sin(),
        );
        let right = vec3(t.cos(), 0.0, t.sin()).normalize_or_zero();
        let flap = (time * 5.5 + i as f32).sin() * 0.18;
        for s in [-1.0f32, 1.0] {
            let root = p;
            let mid = p + right * s * 0.24 + Vec3::Y * flap;
            let tip = p + right * s * 0.52 + Vec3::Y * (flap * 0.7) + vec3(0.0, 0.0, 0.10);
            let back = p + vec3(0.0, 0.0, 0.13);
            b.face(&[root, mid, back], col, 2.0);
            b.face(&[mid, tip, back], col, 2.0);
            b.face(&[back, mid, root], col, 2.0);
            b.face(&[back, tip, mid], col, 2.0);
        }
    }
    b.mesh
}

fn puff(mesh: &mut Mesh, p: Vec3, right: Vec3, up: Vec3, radius: f32, alpha: f32, rgb: [u8; 3]) {
    if mesh.vertices.len() > 65000 {
        return;
    }
    let base = mesh.vertices.len() as u16;
    let c = [
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    ];
    for (x, y, u, v) in [
        (-1.0, -1.0, 0.0, 0.0),
        (1.0, -1.0, 1.0, 0.0),
        (1.0, 1.0, 1.0, 1.0),
        (-1.0, 1.0, 0.0, 1.0),
    ] {
        mesh.vertices.push(Vertex {
            position: p + (right * x + up * y) * radius,
            uv: vec2(u, v),
            color: c,
            normal: Vec4::ZERO,
        });
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}
fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let f = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    [f(0), f(1), f(2)]
}

/// Chimney smoke and the player's breath. `night` (0 day, 1 night) dims the
/// puffs to moonlit blue-grey.
pub fn vapour(time: f32, eye: Vec3, forward: Vec3, right: Vec3, up: Vec3, night: f32) -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let smoke = mix_rgb([200, 208, 220], [88, 102, 134], night);
    let breath = mix_rgb([220, 228, 240], [100, 114, 146], night);
    let glow = 1.0 - 0.22 * night.clamp(0.0, 1.0);
    let x = CABIN_X + 1.35;
    let z = CABIN_Z - 0.70;
    let y = world::ground_height(CABIN_X, CABIN_Z) + 5.18;
    for i in 0..22 {
        let t = (time * 0.14 + i as f32 / 22.0).fract();
        let p = vec3(
            x + t * t * 4.5 + (time * 0.7 + i as f32).sin() * t * 0.38,
            y + t * 7.0,
            z + t * 1.5,
        );
        let a = (std::f32::consts::PI * t).sin() * 0.19 * glow;
        puff(&mut mesh, p, right, up, 0.12 + t * 0.95, a, smoke);
    }
    // A short exhale every few seconds, carried away by the wind.
    for i in 0..9 {
        let t = (time * 0.48 + i as f32 / 9.0).fract();
        let a = (std::f32::consts::PI * t).sin().powi(2) * 0.055 * glow;
        let p = eye + forward * (0.32 + t * 0.90) - up * (0.20 + t * 0.08)
            + right * (t * t * 0.19 + (i as f32 * 2.4).sin() * t * 0.12);
        puff(&mut mesh, p, right, up, 0.035 + t * 0.16, a, breath);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_valid(mesh: &Mesh) {
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.position.is_finite() && v.normal.is_finite())
        );
    }

    #[test]
    fn generated_scenery_has_valid_geometry() {
        let cabin = cabin();
        assert!(!cabin.indices.is_empty());
        assert_valid(&cabin);
        // A snowfield tile and a Frostfen tile both produce valid undergrowth.
        let meadow = undergrowth(0, 0, 20261230);
        let fen = undergrowth(0, -2, 20261230);
        assert!(!meadow.indices.is_empty());
        assert!(!fen.indices.is_empty());
        assert_valid(&meadow);
        assert_valid(&fen);
        assert_valid(&birds(12.0));
        let eye = vec3(0.0, 2.0, 0.0);
        assert_valid(&vapour(1.0, eye, -Vec3::Z, Vec3::X, Vec3::Y, 0.0));
        assert_valid(&vapour(1.0, eye, -Vec3::Z, Vec3::X, Vec3::Y, 1.0));
    }
}
