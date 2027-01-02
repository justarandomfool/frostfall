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
    /// Face with a per-vertex colour: the flat normal is shared by every
    /// vertex, so gradients come purely from the interpolated vertex colour.
    fn face_colored(&mut self, points: &[Vec3], colors: &[Vec3], material: f32) {
        if self.mesh.vertices.len() + points.len() > u16::MAX as usize {
            return;
        }
        let n = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let base = self.mesh.vertices.len() as u16;
        for (&p, &color) in points.iter().zip(colors.iter()) {
            self.mesh.vertices.push(Vertex {
                position: p,
                uv: vec2(0.0, 0.9),
                color: [
                    (color.x.clamp(0.0, 1.0) * 255.0) as u8,
                    (color.y.clamp(0.0, 1.0) * 255.0) as u8,
                    (color.z.clamp(0.0, 1.0) * 255.0) as u8,
                    255,
                ],
                normal: vec4(n.x, n.y, n.z, material),
            });
        }
        for i in 1..points.len() - 1 {
            self.mesh
                .indices
                .extend_from_slice(&[base, base + i as u16, base + i as u16 + 1]);
        }
    }
    /// Quad with explicit per-vertex UVs (used by emissive panes, whose shader
    /// reads `v_uv` as a gradient across the glass).
    fn face_uv(&mut self, points: &[Vec3; 4], uvs: &[Vec2; 4], color: Vec3, material: f32) {
        if self.mesh.vertices.len() + 4 > u16::MAX as usize {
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
        for (p, uv) in points.iter().zip(uvs.iter()) {
            self.mesh.vertices.push(Vertex {
                position: *p,
                uv: *uv,
                color: c,
                normal: vec4(n.x, n.y, n.z, material),
            });
        }
        self.mesh
            .indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    /// Axis-aligned box whose front/back and side faces carry 0..1 UVs, for
    /// glowing panes.
    fn box_uv(&mut self, c: Vec3, h: Vec3, col: Vec3, mat: f32) {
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
        let ux = [0.0f32, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0];
        let vy = [0.0f32, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
        let uz = [0.0f32, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let quad = |i0: usize, i1: usize, i2: usize, i3: usize, sideways: bool| {
            let idx = [i0, i1, i2, i3];
            let uv = idx.map(|i| {
                if sideways {
                    vec2(uz[i], vy[i])
                } else {
                    vec2(ux[i], vy[i])
                }
            });
            ([p[i0], p[i1], p[i2], p[i3]], uv)
        };
        for (pts, uv) in [
            quad(0, 3, 2, 1, false),
            quad(4, 5, 6, 7, false),
            quad(0, 4, 7, 3, true),
            quad(1, 2, 6, 5, true),
        ] {
            self.face_uv(&pts, &uv, col, mat);
        }
        let flat = [vec2(0.5, 0.5); 4];
        self.face_uv(&[p[3], p[7], p[6], p[2]], &flat, col, mat);
        self.face_uv(&[p[0], p[1], p[5], p[4]], &flat, col, mat);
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
        self.tube_mat(a, b, ra, rb, col, sides, 2.0);
    }
    #[allow(clippy::too_many_arguments)]
    fn tube_mat(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, col: Vec3, sides: usize, mat: f32) {
        let axis = (b - a).normalize_or_zero();
        if axis == Vec3::ZERO {
            return;
        }
        let u = axis
            .cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y })
            .normalize_or_zero();
        let v = axis.cross(u);
        for i in 0..sides {
            let angle = |j: usize| j as f32 * std::f32::consts::TAU / sides as f32;
            let d = |j| u * angle(j).cos() + v * angle(j).sin();
            let p = d(i);
            let q = d(i + 1);
            self.face(&[a + p * ra, a + q * ra, b + q * rb, b + p * rb], col, mat);
            self.face(&[a, a + q * ra, a + p * ra], col, mat);
            self.face(&[b, b + p * rb, b + q * rb], col, mat);
        }
    }
    /// Tapered tube whose colour blends from `ca` at `a` to `cb` at `b`.
    #[allow(clippy::too_many_arguments)]
    fn tube_grad(
        &mut self,
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        ca: Vec3,
        cb: Vec3,
        sides: usize,
        mat: f32,
    ) {
        let axis = (b - a).normalize_or_zero();
        if axis == Vec3::ZERO {
            return;
        }
        let u = axis
            .cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y })
            .normalize_or_zero();
        let v = axis.cross(u);
        for i in 0..sides {
            let angle = |j: usize| j as f32 * std::f32::consts::TAU / sides as f32;
            let d = |j| u * angle(j).cos() + v * angle(j).sin();
            let p = d(i);
            let q = d(i + 1);
            self.face_colored(
                &[a + p * ra, a + q * ra, b + q * rb, b + p * rb],
                &[ca, ca, cb, cb],
                mat,
            );
            self.face_colored(&[a, a + q * ra, a + p * ra], &[ca, ca, ca], mat);
            self.face_colored(&[b, b + p * rb, b + q * rb], &[cb, cb, cb], mat);
        }
    }
    /// Closed slab: `top` is a quad wound counter-clockwise as seen from
    /// outside, extruded by `drop` to form the opposite face and the four rim
    /// faces, so the volume has an underside and edges and never shows through
    /// when viewed from behind or below.
    fn prism(&mut self, top: &[Vec3; 4], drop: Vec3, top_col: Vec3, bot_col: Vec3, rim: Vec3) {
        let q: [Vec3; 4] = top.map(|p| p + drop);
        self.face(top, top_col, 2.0);
        self.face(&[q[3], q[2], q[1], q[0]], bot_col, 2.0);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.face(&[q[i], q[j], top[j], top[i]], rim, 2.0);
        }
    }
    pub fn campfire(&mut self, time: f32, power: f32) {
        let o = crate::firewood::camp_position();
        let stone = world::srgb(0.37, 0.39, 0.44);
        let ash = world::srgb(0.14, 0.12, 0.12);
        let charred = world::srgb(0.23, 0.15, 0.10);
        for i in 0..12 {
            let a = i as f32 * std::f32::consts::TAU / 12.0;
            let r = vec3(a.cos(), 0.0, a.sin());
            let f = vec3(-a.sin(), 0.0, a.cos());
            let p = o + r * (0.94 + 0.035 * (a * 3.0).sin()) + Vec3::Y * 0.10;
            self.ellipsoid(
                p,
                r,
                f,
                vec3(0.23, 0.15 + 0.025 * (a * 4.0).cos(), 0.24),
                stone,
                2.0,
            );
        }
        self.ellipsoid(
            o + Vec3::Y * 0.025,
            Vec3::X,
            -Vec3::Z,
            vec3(0.78, 0.045, 0.78),
            ash,
            2.0,
        );
        for i in 0..3 {
            let a = i as f32 * 1.05 + 0.35;
            let d = vec3(a.cos(), 0.0, a.sin()) * 0.67;
            let c = o + Vec3::Y * (0.14 + i as f32 * 0.08);
            self.tube(c - d, c + d, 0.105, 0.095, charred, 8);
        }
        if power <= 0.0 {
            return;
        }
        // Glowing embers nestled in the ash bed.
        for i in 0..7 {
            let a = i as f32 * 2.1 + 0.5;
            let rr = 0.15 + 0.10 * ((i * 5) % 3) as f32;
            let p = o + vec3(a.cos() * rr, 0.075, a.sin() * rr);
            let s = 0.030 + 0.012 * ((i * 3) % 3) as f32;
            self.ellipsoid(
                p,
                Vec3::X,
                -Vec3::Z,
                vec3(s, s * 0.65, s),
                vec3(1.0, 0.22, 0.02),
                5.4,
            );
        }
        // Flame tongues: slim, three-segment taper with a deep-orange root
        // grading to a pale gold tip, fanned out so each tongue reads
        // individually instead of melting into one block.
        let deep = vec3(1.0, 0.10, 0.008);
        let orange = vec3(1.0, 0.30, 0.028);
        let amber = vec3(1.0, 0.55, 0.085);
        let pale = vec3(1.0, 0.80, 0.28);
        for i in 0..8 {
            let a = i as f32 * 2.39996 + 0.3;
            let radial = if i == 0 {
                0.0
            } else {
                0.16 + 0.035 * (i % 3) as f32
            };
            let scale = if i == 0 {
                1.35
            } else {
                0.72 + 0.09 * ((i * 7) % 4) as f32
            };
            let base = o + vec3(a.cos() * radial, 0.19, a.sin() * radial);
            let h = (0.52 + 0.26 * (time * 5.1 + i as f32 * 1.9).sin().abs())
                * (0.42 + power * 0.72)
                * scale;
            let sway_x = 0.10 * (time * 3.3 + a).sin() + 0.04 * (time * 4.0 + a).sin();
            let sway_z = 0.06 * (time * 4.0 + a).cos();
            let p1 = base + vec3(sway_x * 0.35, h * 0.42, sway_z * 0.35);
            let p2 = base + vec3(sway_x * 0.75, h * 0.76, sway_z * 0.75);
            let p3 = base + vec3(sway_x, h, sway_z);
            let r = if i == 0 { 0.095 } else { 0.082 };
            self.tube_grad(base, p1, r, r * 0.72, deep, orange, 6, 5.4);
            self.tube_grad(p1, p2, r * 0.72, r * 0.40, orange, amber, 6, 5.4);
            self.tube_grad(p2, p3, r * 0.40, 0.002, amber, pale, 6, 5.4);
        }
        for i in 0..9 {
            let phase = (time * 0.42 + i as f32 * 0.113).fract();
            let a = i as f32 * 2.4 + time * 0.7;
            let p = o + vec3(
                a.cos() * phase * 0.45,
                0.55 + phase * 1.6,
                a.sin() * phase * 0.45,
            );
            let size = 0.024 * (1.0 - phase);
            self.ellipsoid(
                p,
                Vec3::X,
                -Vec3::Z,
                vec3(size, size * 1.7, size),
                vec3(1.0, 0.42, 0.08),
                5.4,
            );
        }
    }

    pub fn firewood(&mut self, x: f32, z: f32, seed: f32) {
        let y = world::ground_height(x, z);
        let a = seed * 2.39996;
        let f = vec3(a.sin(), 0.0, a.cos());
        let r = vec3(f.z, 0.0, -f.x);
        let bark = world::srgb(0.32, 0.21, 0.13);
        let cut = world::srgb(0.75, 0.56, 0.34);
        for (offset, lift, len) in [(-0.12, 0.09, 0.48), (0.12, 0.10, 0.42), (0.0, 0.24, 0.39)] {
            let center = vec3(x, y + lift, z) + r * offset;
            let start = center - f * len;
            let end = center + f * len;
            self.tube(start, end, 0.09, 0.08, bark, 7);
            self.tube(start - f * 0.004, start, 0.065, 0.065, cut, 7);
            self.tube(end, end + f * 0.004, 0.058, 0.058, cut, 7);
        }
    }

    pub fn stump(&mut self, x: f32, z: f32) {
        let y = world::ground_height(x, z);
        let bark = world::srgb(0.30, 0.20, 0.12);
        let cut = world::srgb(0.70, 0.52, 0.32);
        self.tube(
            vec3(x, y - 0.15, z),
            vec3(x, y + 0.42, z),
            0.37,
            0.27,
            bark,
            10,
        );
        self.tube(
            vec3(x, y + 0.42, z),
            vec3(x, y + 0.435, z),
            0.245,
            0.245,
            cut,
            10,
        );
        self.tube(
            vec3(x, y + 0.435, z),
            vec3(x, y + 0.44, z),
            0.10,
            0.10,
            bark,
            10,
        );
    }

    pub fn footprint(&mut self, p: Vec3, yaw: f32, fade: f32) {
        let f = vec3(yaw.sin(), 0.0, -yaw.cos());
        let r = vec3(yaw.cos(), 0.0, yaw.sin());
        // Fresh prints are dark trodden earth showing through the snow; they
        // slowly fill with pale blue-grey slush and finally blend back into
        // the snow so nothing pops out as they age.
        let dirt = world::srgb(0.43, 0.31, 0.18);
        let packed = world::srgb(0.60, 0.60, 0.65);
        let snow = world::srgb(0.88, 0.91, 0.97);
        let col = if fade < 0.40 {
            dirt.lerp(packed, fade / 0.40)
        } else {
            packed.lerp(snow, (fade - 0.40) / 0.60)
        };
        let edge = |i: usize| {
            let a = -(i as f32) * std::f32::consts::TAU / 12.0;
            let q = p + r * (a.cos() * 0.105) + f * (a.sin() * 0.22);
            vec3(q.x, world::ground_height(q.x, q.z) + 0.032, q.z)
        };
        for i in 0..12 {
            self.face(&[p + Vec3::Y * 0.028, edge(i + 1), edge(i)], col, 2.0);
        }
    }
}

/// The log cabin by the lake: the one hand-placed landmark of the valley.
/// The roof is closed (snow top, timber underside, rim boards) and the gables
/// are double-sided, so looking up under the eaves from any side shows solid
/// materials instead of sky.
pub fn cabin() -> Mesh {
    let mut b = Builder::new();
    let wood = world::srgb(0.34, 0.19, 0.10);
    let underside = world::srgb(0.23, 0.15, 0.10);
    let dark = world::srgb(0.16, 0.10, 0.07);
    let snow = world::srgb(0.90, 0.94, 0.99);
    let snow_rim = world::srgb(0.80, 0.86, 0.95);
    let ice = world::srgb(0.42, 0.56, 0.72);
    let x = CABIN_X;
    let z = CABIN_Z;
    let y = world::ground_height(x, z) + 0.12;
    let at = |dx, dy, dz| vec3(x + dx, y + dy, z + dz);
    // Height of the timber roof plane above the cabin origin at offset `dx`.
    let roof_y = |dx: f32| 4.28 - 1.33 * dx.abs() / 2.85;
    b.box_at(
        at(0.0, 0.10, 0.0),
        vec3(2.55, 0.32, 2.15),
        world::srgb(0.30, 0.31, 0.34),
        2.0,
    );
    b.box_at(
        at(-1.20, 0.23, 2.30),
        vec3(0.62, 0.09, 0.22),
        world::srgb(0.34, 0.35, 0.38),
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
    // Staggered log ends sticking out past each corner.
    for i in 0..10 {
        let ly = 0.49 + i as f32 * 0.26;
        let tint = 0.84 + 0.10 * ((i + 1) % 3) as f32;
        for sx in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                if i % 2 == 0 {
                    b.box_at(
                        at(sx * 2.45, ly, sz * 1.90),
                        vec3(0.075, 0.112, 0.115),
                        wood * tint,
                        2.0,
                    );
                } else {
                    b.box_at(
                        at(sx * 2.30, ly, sz * 2.055),
                        vec3(0.115, 0.112, 0.075),
                        wood * tint,
                        2.0,
                    );
                }
            }
        }
    }
    // Gable roof: two thick slabs. Each has a snow-covered top, a timber
    // underside and rim faces around the whole perimeter.
    for side in [-1.0f32, 1.0] {
        let half = 2.42f32;
        let eave = 2.85f32;
        let ridge_top = roof_y(0.0) + 0.14;
        let eave_top = roof_y(eave) + 0.14;
        let top = if side > 0.0 {
            [
                at(0.0, ridge_top, -half),
                at(0.0, ridge_top, half),
                at(side * eave, eave_top, half),
                at(side * eave, eave_top, -half),
            ]
        } else {
            [
                at(0.0, ridge_top, -half),
                at(side * eave, eave_top, -half),
                at(side * eave, eave_top, half),
                at(0.0, ridge_top, half),
            ]
        };
        b.prism(&top, Vec3::Y * -0.20, snow, underside, snow_rim);
        // Snow roll along the outer eave.
        b.box_at(
            at(side * 2.82, 3.04, 0.0),
            vec3(0.11, 0.13, 2.43),
            snow,
            2.0,
        );
        // Rafters showing under the overhang.
        for rz in [-2.16f32, -1.08, 0.0, 1.08, 2.16] {
            b.tube(
                at(side * 0.35, roof_y(0.35) - 0.115, rz),
                at(side * 2.80, roof_y(2.80) - 0.115, rz),
                0.05,
                0.045,
                dark,
                4,
            );
        }
    }
    // Timber bargeboards close the front and back edges of both roof slabs.
    for zs in [-1.0f32, 1.0] {
        let z_in: f32 = zs * 2.42;
        let z_out: f32 = zs * 2.50;
        for side in [-1.0f32, 1.0] {
            let xr = 0.0f32;
            let xe: f32 = side * 2.85;
            let (xmin, xmax) = (xr.min(xe), xr.max(xe));
            let (zmin, zmax) = (z_in.min(z_out), z_in.max(z_out));
            let top = [
                at(xmin, roof_y(xmin) + 0.05, zmin),
                at(xmin, roof_y(xmin) + 0.05, zmax),
                at(xmax, roof_y(xmax) + 0.05, zmax),
                at(xmax, roof_y(xmax) + 0.05, zmin),
            ];
            b.prism(&top, Vec3::Y * -0.25, dark, dark, dark);
        }
    }
    // Snow ridge cap and snow rolls along both eave edges.
    b.tube(
        at(0.0, 4.44, -2.46),
        at(0.0, 4.44, 2.46),
        0.135,
        0.135,
        snow,
        8,
    );
    for zs in [-1.0f32, 1.0] {
        for side in [-1.0f32, 1.0] {
            b.tube(
                at(0.0, 4.37, zs * 2.46),
                at(side * 2.86, 3.07, zs * 2.46),
                0.10,
                0.10,
                snow,
                8,
            );
        }
    }
    // Icicles hanging from the snow-laden eaves, catching the light.
    for zs in [-1.0f32, 1.0] {
        for side in [-1.0f32, 1.0] {
            for i in 0..11 {
                let k = i as f32;
                let t = (k + 0.5) / 11.0;
                let ax = side * (0.25 + t * 2.55);
                let jitter = ((k * 12.9898 + side * 4.7 + zs * 1.9).sin() * 43_758.547)
                    .fract()
                    .abs();
                let len = 0.13 + 0.36 * jitter * jitter;
                let ytop = 4.37 - (4.37 - 3.07) * (ax.abs() / 2.86) - 0.075;
                b.tube_mat(
                    at(ax, ytop, zs * 2.47),
                    at(ax, ytop - len, zs * 2.47),
                    0.023,
                    0.003,
                    ice,
                    4,
                    5.5,
                );
            }
        }
    }
    // Dark gaps between the log courses on the front wall.
    for i in 0..9 {
        b.box_at(
            at(0.0, 0.62 + i as f32 * 0.26, 2.006),
            vec3(2.38, 0.012, 0.015),
            dark,
            2.0,
        );
    }
    // Double-sided gable triangles, filled down to the top log so no sliver
    // of sky can show between wall and roof.
    for dz in [-2.0f32, 2.0] {
        let a = at(-2.4, 2.86, dz);
        let c = at(2.4, 2.86, dz);
        let top = at(0.0, 4.30, dz);
        if dz > 0.0 {
            b.face(&[a, c, top], wood, 2.0);
            b.face(&[top, c, a], underside, 2.0);
        } else {
            b.face(&[c, a, top], wood, 2.0);
            b.face(&[top, a, c], underside, 2.0);
        }
    }
    // Stone chimney with a collar and a snow cap.
    b.box_at(
        at(1.35, 4.10, -0.70),
        vec3(0.28, 0.85, 0.28),
        world::srgb(0.28, 0.27, 0.27),
        2.0,
    );
    b.box_at(
        at(1.35, 4.62, -0.70),
        vec3(0.33, 0.06, 0.33),
        world::srgb(0.23, 0.23, 0.25),
        2.0,
    );
    b.box_at(at(1.35, 4.95, -0.70), vec3(0.37, 0.11, 0.37), snow, 2.0);
    // Door, handle and worn stone step.
    b.box_at(at(-1.20, 1.42, 2.025), vec3(0.49, 1.13, 0.065), dark, 2.0);
    b.box_at(
        at(-0.88, 1.35, 2.12),
        vec3(0.06, 0.06, 0.055),
        vec3(0.42, 0.28, 0.10),
        2.0,
    );
    // Warm windows: timber surround, glowing glass and muntin bars.
    for wx in [0.15f32, 1.50] {
        b.box_at(at(wx, 1.90, 2.06), vec3(0.52, 0.57, 0.07), dark, 2.0);
        b.box_uv(
            at(wx, 1.90, 2.14),
            vec3(0.43, 0.47, 0.025),
            vec3(1.0, 0.54, 0.21),
            5.0,
        );
        b.box_at(at(wx, 1.90, 2.18), vec3(0.025, 0.47, 0.025), dark, 2.0);
        b.box_at(at(wx, 1.90, 2.18), vec3(0.43, 0.025, 0.025), dark, 2.0);
        b.box_at(at(wx, 1.295, 2.13), vec3(0.60, 0.045, 0.12), dark, 2.0);
    }
    // Wall lantern beside the door: warm glowing pane in a timber frame.
    let lx = -1.98;
    b.box_at(at(lx, 2.36, 2.10), vec3(0.035, 0.035, 0.16), dark, 2.0);
    b.box_at(at(lx, 2.26, 2.24), vec3(0.105, 0.028, 0.105), dark, 2.0);
    b.box_at(at(lx, 2.00, 2.24), vec3(0.09, 0.026, 0.09), dark, 2.0);
    b.box_uv(
        at(lx, 2.13, 2.24),
        vec3(0.07, 0.115, 0.07),
        vec3(1.0, 0.62, 0.28),
        5.5,
    );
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
    // Frostfen palette: everything is rime-coated so the mire reads as part of
    // the same snowbound world instead of a warm pocket of autumn marsh.
    let straw = world::srgb(0.80, 0.76, 0.62);
    let reed = world::srgb(0.76, 0.74, 0.68);
    let cattail = world::srgb(0.64, 0.58, 0.55);
    let bog_moss = world::srgb(0.52, 0.60, 0.66);
    let (center_fen, _) = world::fen_sample(x0 + world::TILE * 0.5, z0 + world::TILE * 0.5);
    let attempts = if center_fen > 0.3 { 160 } else { 66 };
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
        // Keep the campfire ring, the cabin and the spawn woodpile clear.
        let fx = x - crate::firewood::CAMP_X;
        let fz = z - crate::firewood::CAMP_Z;
        if fx * fx + fz * fz < 1.9 * 1.9 {
            continue;
        }
        if (x - CABIN_X).abs() < 3.3 && (z - CABIN_Z).abs() < 2.8 {
            continue;
        }
        let px0 = x - (world::SPAWN_X + 1.0);
        let pz0 = z - (world::SPAWN_Z - 3.0);
        if px0 * px0 + pz0 * pz0 < 0.75 * 0.75 {
            continue;
        }
        let (fen, _) = world::fen_sample(x, z);
        let y = world::ground_height(x, z);
        let p = vec3(x, y - 0.03, z);
        if fen >= 0.35 {
            // ---- Frostfen: snow-capped tussocks, frosty sedge, rime reeds
            if world::on_ice(x, z) {
                if r2 >= 0.80 {
                    continue;
                }
                // Sparse frozen reed clusters pushing through the pool ice.
                let stalks = 2 + (r1 * 3.0) as usize;
                for _ in 0..stalks {
                    let a = rng3.range(0.0, std::f32::consts::TAU);
                    let lean = rng3.range(0.05, 0.20);
                    let h = rng3.range(0.65, 1.25);
                    let base = p + vec3(a.cos() * lean, 0.0, a.sin() * lean);
                    let tip = base + vec3(a.cos() * lean * 1.6, h, a.sin() * lean * 1.6);
                    b.tube(base, tip, 0.012, 0.008, reed, 4);
                    if rng3.f32() < 0.55 {
                        // Rime-capped seed head below the whisper-thin tip.
                        let head = tip - vec3(0.0, rng3.range(0.18, 0.28), 0.0);
                        b.tube(head, head + Vec3::Y * 0.17, 0.032, 0.028, cattail, 5);
                        b.tube(
                            head + Vec3::Y * 0.17,
                            head + Vec3::Y * 0.235,
                            0.034,
                            0.016,
                            snow,
                            5,
                        );
                    }
                }
            } else if r2 < 0.62 {
                // Frosted sedge tussock: pale blades rising from a snow skirt.
                let blades = 5 + (r1 * 3.0) as usize;
                let tall = rng3.range(0.26, 0.56);
                b.tube(
                    p - Vec3::Y * 0.05,
                    p + Vec3::Y * 0.075,
                    0.17,
                    0.085,
                    snow,
                    6,
                );
                for j in 0..blades {
                    let a = j as f32 * 1.15 + rng3.range(-0.4, 0.4);
                    let d = vec3(a.cos(), 0.0, a.sin());
                    let bend = rng3.range(0.16, 0.38);
                    let tip = p + d * (bend + 0.12) + Vec3::Y * (tall * rng3.range(0.7, 1.15));
                    let side = vec3(-d.z, 0.0, d.x) * 0.038;
                    let col = if j % 3 == 0 { bog_moss } else { straw };
                    b.face(&[p - side, p + side, tip], col, 2.0);
                    b.face(&[tip, p + side, p - side], col, 2.0);
                }
            } else {
                // Low frost-dusted moss tussock under a rounded snow cap.
                let rad = rng3.range(0.22, 0.42);
                let top_y = rng3.range(0.16, 0.28);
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
                    p + Vec3::Y * (top_y + rng3.range(0.11, 0.18)),
                    rad * 0.68,
                    rad * 0.38,
                    snow,
                    6,
                );
            }
            continue;
        }
        // ---- Snowfield undergrowth (unchanged mix from the valley floor)
        if kind < 0.20 {
            // Low, snow-tipped shrubs with branching stems.
            for j in 0..5 {
                let a = j as f32 * 1.2566 + rng3.f32() * 0.4;
                let tip = p + vec3(a.cos() * 0.36, rng3.range(0.30, 0.62), a.sin() * 0.36);
                b.tube(p, tip, 0.025, 0.008, wood, 4);
                b.box_at(tip, vec3(0.10, 0.075, 0.10), green, 2.0);
                b.box_at(tip + Vec3::Y * 0.065, vec3(0.095, 0.026, 0.095), snow, 2.0);
            }
        } else if kind < 0.225 {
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
        assert_valid(&night_wildlife(12.0));
        let mut fire = Builder::new();
        fire.campfire(12.0, 1.0);
        assert_valid(&fire.mesh);
        let mut ashes = Builder::new();
        ashes.campfire(12.0, 0.0);
        assert_valid(&ashes.mesh);
        assert!(fire.mesh.vertices.len() > ashes.mesh.vertices.len());
        let eye = vec3(0.0, 2.0, 0.0);
        assert_valid(&vapour(1.0, eye, -Vec3::Z, Vec3::X, Vec3::Y, 0.0));
        assert_valid(&vapour(1.0, eye, -Vec3::Z, Vec3::X, Vec3::Y, 1.0));
    }
}

impl Builder {
    /// Smooth-shaded ellipsoid in a local horizontal frame.
    fn ellipsoid(
        &mut self,
        center: Vec3,
        right: Vec3,
        forward: Vec3,
        radii: Vec3,
        col: Vec3,
        mat: f32,
    ) {
        const LAT: usize = 7;
        const LON: usize = 10;
        if self.mesh.vertices.len() + (LAT + 1) * LON > u16::MAX as usize {
            return;
        }
        let xaxis = -right;
        let zaxis = forward;
        let base = self.mesh.vertices.len() as u16;
        let c = [
            (col.x.clamp(0.0, 1.0) * 255.0) as u8,
            (col.y.clamp(0.0, 1.0) * 255.0) as u8,
            (col.z.clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ];
        for j in 0..=LAT {
            let lat = (j as f32 / LAT as f32 - 0.5) * std::f32::consts::PI;
            for i in 0..LON {
                let a = i as f32 * std::f32::consts::TAU / LON as f32;
                let d = vec3(lat.cos() * a.cos(), lat.sin(), lat.cos() * a.sin());
                let p = center
                    + xaxis * (d.x * radii.x)
                    + Vec3::Y * (d.y * radii.y)
                    + zaxis * (d.z * radii.z);
                let n =
                    (xaxis * (d.x / radii.x) + Vec3::Y * (d.y / radii.y) + zaxis * (d.z / radii.z))
                        .normalize_or_zero();
                self.mesh.vertices.push(Vertex {
                    position: p,
                    uv: vec2(0.5, 0.9),
                    color: c,
                    normal: vec4(n.x, n.y, n.z, mat),
                });
            }
        }
        for j in 0..LAT {
            for i in 0..LON {
                let a = base + (j * LON + i) as u16;
                let b = base + (j * LON + (i + 1) % LON) as u16;
                let c = base + ((j + 1) * LON + i) as u16;
                let d = base + ((j + 1) * LON + (i + 1) % LON) as u16;
                self.mesh.indices.extend_from_slice(&[a, c, d, a, d, b]);
            }
        }
    }
    fn deer(&mut self, x: f32, z: f32, yaw: f32, scale: f32, time: f32) {
        let o = vec3(x, world::ground_height(x, z) - 0.03, z);
        let r = vec3(yaw.cos(), 0.0, yaw.sin());
        let f = vec3(yaw.sin(), 0.0, -yaw.cos());
        let p = |x: f32, y: f32, z: f32| o + (r * x + Vec3::Y * y + f * z) * scale;
        let fur = world::srgb(0.48, 0.34, 0.23);
        let flank = world::srgb(0.60, 0.46, 0.32);
        let cream = world::srgb(0.79, 0.70, 0.55);
        let hoof = world::srgb(0.19, 0.15, 0.13);
        self.ellipsoid(
            p(0.0, 1.06, 0.0),
            r,
            f,
            vec3(0.32, 0.40, 0.69) * scale,
            fur,
            2.0,
        );
        self.ellipsoid(
            p(0.0, 1.11, -0.47),
            r,
            f,
            vec3(0.29, 0.33, 0.25) * scale,
            flank,
            2.0,
        );
        self.ellipsoid(
            p(0.0, 1.18, -0.68),
            r,
            f,
            vec3(0.13, 0.17, 0.17) * scale,
            cream,
            2.0,
        );
        for side in [-1.0f32, 1.0] {
            // Pale throat and subtle winter flank markings.
            self.ellipsoid(
                p(side * 0.22, 1.12, 0.42),
                r,
                f,
                vec3(0.12, 0.23, 0.19) * scale,
                cream,
                2.25,
            );
            for j in 0..4 {
                let z = -0.40 + j as f32 * 0.19;
                self.ellipsoid(
                    p(side * 0.285, 1.16 + 0.035 * (j as f32).sin(), z),
                    r,
                    f,
                    vec3(0.035, 0.055, 0.080) * scale,
                    flank,
                    2.25,
                );
            }
        }
        for side in [-1.0f32, 1.0] {
            for front in [-1.0f32, 1.0] {
                let stride = (time * 4.2 + x * 0.3).sin() * side * front;
                let swing = stride * 0.20;
                let lift = stride.max(0.0) * 0.075;
                let hip = p(side * 0.19, 0.96, front * 0.39);
                let knee = p(
                    side * 0.19,
                    0.48 + lift * 0.4,
                    front * 0.42 + swing * 0.5 - if front < 0.0 { 0.10 } else { 0.0 },
                );
                let ankle = p(side * 0.19, 0.10 + lift, front * 0.43 + swing);
                self.tube_mat(hip, knee, 0.105 * scale, 0.058 * scale, fur, 6, 2.25);
                self.tube_mat(knee, ankle, 0.058 * scale, 0.038 * scale, flank, 6, 2.25);
                self.ellipsoid(
                    p(side * 0.19, 0.065 + lift, front * 0.43 + 0.035 + swing),
                    r,
                    f,
                    vec3(0.057, 0.07, 0.10) * scale,
                    hoof,
                    2.0,
                );
            }
        }
        let nod = (time * 0.7 + x).sin() * 0.055;
        let head = p(0.0, 1.66 + nod, 0.60);
        self.tube_mat(
            p(0.0, 1.15, 0.40),
            head,
            0.19 * scale,
            0.13 * scale,
            fur,
            8,
            2.0,
        );
        self.ellipsoid(head, r, f, vec3(0.17, 0.22, 0.29) * scale, flank, 2.25);
        self.ellipsoid(
            head + f * 0.23 * scale - Vec3::Y * 0.07 * scale,
            r,
            f,
            vec3(0.12, 0.12, 0.18) * scale,
            cream,
            2.0,
        );
        self.ellipsoid(
            head + f * 0.37 * scale - Vec3::Y * 0.04 * scale,
            r,
            f,
            vec3(0.08, 0.065, 0.06) * scale,
            hoof,
            2.0,
        );
        for side in [-1.0f32, 1.0] {
            let ear = head + r * side * 0.19 * scale + Vec3::Y * 0.15 * scale - f * 0.07 * scale;
            self.ellipsoid(ear, r, f, vec3(0.12, 0.17, 0.075) * scale, fur, 2.25);
            self.ellipsoid(
                ear + f * 0.055 * scale,
                r,
                f,
                vec3(0.075, 0.11, 0.035) * scale,
                cream,
                2.25,
            );
            let eye = head + r * side * 0.153 * scale + f * 0.10 * scale + Vec3::Y * 0.045 * scale;
            self.ellipsoid(
                eye,
                r,
                f,
                vec3(0.033, 0.042, 0.042) * scale,
                vec3(0.65, 0.50, 0.25),
                6.0,
            );
            if scale > 0.85 {
                let root = head + r * side * 0.10 * scale + Vec3::Y * 0.14 * scale;
                let fork =
                    root + r * side * 0.17 * scale + Vec3::Y * 0.31 * scale - f * 0.10 * scale;
                let tip =
                    fork + r * side * 0.10 * scale + Vec3::Y * 0.28 * scale - f * 0.12 * scale;
                self.tube_mat(root, fork, 0.042 * scale, 0.027 * scale, cream, 5, 2.25);
                self.tube_mat(fork, tip, 0.027 * scale, 0.007 * scale, cream, 5, 2.25);
                self.tube_mat(
                    fork,
                    fork + Vec3::Y * 0.21 * scale + f * 0.09 * scale,
                    0.023 * scale,
                    0.006 * scale,
                    cream,
                    5,
                    2.0,
                );
            }
        }
    }
    fn hare(&mut self, x: f32, z: f32, yaw: f32, time: f32) {
        let hop = (time * 3.2 + x).sin().max(0.0).powi(2) * 0.085;
        let o = vec3(x, world::ground_height(x, z) - 0.025 + hop, z);
        let r = vec3(yaw.cos(), 0.0, yaw.sin());
        let f = vec3(yaw.sin(), 0.0, -yaw.cos());
        let fur = world::srgb(0.77, 0.78, 0.76);
        let white = world::srgb(0.88, 0.89, 0.87);
        self.ellipsoid(o + Vec3::Y * 0.24, r, f, vec3(0.17, 0.22, 0.29), fur, 2.25);
        self.ellipsoid(
            o - f * 0.25 + Vec3::Y * 0.27,
            r,
            f,
            vec3(0.095, 0.10, 0.10),
            white,
            2.0,
        );
        for side in [-1.0f32, 1.0] {
            self.ellipsoid(
                o + r * side * 0.105 - f * 0.13 + Vec3::Y * 0.18,
                r,
                f,
                vec3(0.105, 0.15, 0.17),
                fur,
                2.25,
            );
        }
        let head = o + f * 0.23 + Vec3::Y * 0.39;
        self.ellipsoid(head, r, f, vec3(0.13, 0.14, 0.15), white, 2.25);
        self.ellipsoid(
            head + f * 0.135 - Vec3::Y * 0.035,
            r,
            f,
            vec3(0.052, 0.045, 0.045),
            world::srgb(0.34, 0.25, 0.24),
            2.0,
        );
        for side in [-1.0f32, 1.0] {
            let ear = head + r * side * 0.068 + Vec3::Y * 0.21
                - f * (0.045 + 0.02 * (time * 1.8 + x).sin());
            self.ellipsoid(ear, r, f, vec3(0.047, 0.17, 0.047), fur, 2.25);
            self.ellipsoid(
                ear + Vec3::Y * 0.10,
                r,
                f,
                vec3(0.036, 0.064, 0.038),
                world::srgb(0.28, 0.25, 0.25),
                2.0,
            );
            self.ellipsoid(
                head + r * side * 0.112 + f * 0.06,
                r,
                f,
                vec3(0.025, 0.031, 0.029),
                vec3(0.55, 0.43, 0.23),
                6.0,
            );
            self.ellipsoid(
                o + r * side * 0.11 + f * 0.10 + Vec3::Y * 0.07,
                r,
                f,
                vec3(0.065, 0.06, 0.14),
                white,
                2.0,
            );
        }
    }
}

/// Quiet wildlife near the cabin and meadow at night.
pub fn night_wildlife(time: f32) -> Mesh {
    let mut b = Builder::new();
    // Slow elliptical routes with headings derived from the route tangent.
    let route = |cx: f32, cz: f32, rx: f32, rz: f32, phase: f32| {
        let x = cx + rx * phase.cos();
        let z = cz + rz * phase.sin();
        let dx = -rx * phase.sin();
        let dz = rz * phase.cos();
        (x, z, dx.atan2(-dz))
    };
    for (cx, cz, phase, scale) in [(-7.0, -32.0, 0.0, 1.0), (-9.1, -33.0, 0.7, 0.78)] {
        let (x, z, yaw) = route(cx, cz, 2.8, 2.0, time * 0.16 + phase);
        b.deer(x, z, yaw, scale, time);
    }
    for (cx, cz, phase) in [(8.3, -60.5, 0.0), (1.8, -59.7, 2.0)] {
        let (x, z, yaw) = route(cx, cz, 1.4, 1.0, time * 0.27 + phase);
        b.hare(x, z, yaw, time + phase);
    }
    b.mesh
}
