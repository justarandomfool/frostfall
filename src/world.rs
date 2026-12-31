//! Procedural world generation: terrain, frozen lake, mountains, snowy pines,
//! rocks. Everything is built at start-up from noise and a seed; no assets.

use macroquad::prelude::*;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::noise::*;

/// Distinguishes the rolling valley-floor hills between regenerated forests.
/// 0 keeps the default hills; the lake and mountain ring are unaffected.
static HILL_SEED: AtomicU32 = AtomicU32::new(0);

/// Direction *towards* the sun (not normalised on purpose: helper normalises).
pub const SUN_RAW: Vec3 = Vec3::new(0.345, 0.180, -0.920);

pub fn sun_dir() -> Vec3 {
    SUN_RAW.normalize()
}

// Frozen lake (ellipse in XZ at height LAKE_Y).
pub const LAKE_CX: f32 = -22.0;
pub const LAKE_CZ: f32 = -42.0;
pub const LAKE_RX: f32 = 18.0;
pub const LAKE_RZ: f32 = 12.5;
pub const LAKE_Y: f32 = -2.25;

pub const TERRAIN_HALF: f32 = 168.0;
pub const TERRAIN_CHUNKS: usize = 4;
const CHUNK_STEP: f32 = 2.0;
const CHUNK_CELLS: usize = 42; // 42 * 2.0 = 84m

pub const PLAY_RADIUS: f32 = 86.0;

/// The player wakes on the meadow path overlooking the frozen lake.
pub const SPAWN_X: f32 = -3.0;
pub const SPAWN_Z: f32 = -22.0;

#[inline]
fn srgb_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn srgb(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(srgb_channel(r), srgb_channel(g), srgb_channel(b))
}

#[inline]
fn col8(c: Vec3) -> [u8; 4] {
    [
        (c.x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (c.y.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (c.z.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        255,
    ]
}

#[inline]
pub fn lake_e(x: f32, z: f32) -> f32 {
    let dx = (x - LAKE_CX) / LAKE_RX;
    let dz = (z - LAKE_CZ) / LAKE_RZ;
    (dx * dx + dz * dz).sqrt()
}

/// Rolling snow valley floor, before the lake is carved and the mountains rise.
pub fn base_height(x: f32, z: f32) -> f32 {
    let s = HILL_SEED.load(Relaxed);
    let big = fbm2(
        x * 0.011 + 13.1,
        z * 0.011 + 4.7,
        4,
        2.0,
        0.5,
        11u32.wrapping_add(s),
    );
    let med = fbm2(
        x * 0.042 + 3.0,
        z * 0.042 + 9.0,
        3,
        2.0,
        0.5,
        23u32.wrapping_add(s),
    );
    let mut h = big * 4.0 + med * 0.75;
    let r = (x * x + z * z).sqrt();
    h += smoothstep(94.0, 215.0, r) * 7.5;
    h
}

/// One piece of the mountain ridge skeleton: a crest or spur running between
/// two ground points, with its height and half-width at each end. Height falls
/// off smoothly across the ridge (sharp along the crest, flattening into the
/// valley); ridges blend by maximum, so overlapping pieces meet in cols,
/// forked summits and V-shaped bowls instead of reading as separate cones.
struct Ridge {
    ax: f32,
    az: f32,
    ex: f32,
    ez: f32,
    inv_len2: f32,
    ha: f32,
    hb: f32,
    wa: f32,
    wb: f32,
    q: f32,
    sag: f32,
}

impl Ridge {
    #[allow(clippy::too_many_arguments)]
    fn between(
        a: (f32, f32),
        b: (f32, f32),
        ha: f32,
        hb: f32,
        wa: f32,
        wb: f32,
        q: f32,
        sag: f32,
    ) -> Self {
        let (ax, az) = polar(a.0, a.1);
        let (bx, bz) = polar(b.0, b.1);
        let ex = bx - ax;
        let ez = bz - az;
        let len2 = (ex * ex + ez * ez).max(1e-3);
        Self {
            ax,
            az,
            ex,
            ez,
            inv_len2: 1.0 / len2,
            ha,
            hb,
            wa,
            wb,
            q,
            sag,
        }
    }

    #[inline]
    fn eval(&self, x: f32, z: f32) -> f32 {
        let px = x - self.ax;
        let pz = z - self.az;
        let t = ((px * self.ex + pz * self.ez) * self.inv_len2).clamp(0.0, 1.0);
        let dx = px - self.ex * t;
        let dz = pz - self.ez * t;
        let w = self.wa + (self.wb - self.wa) * t;
        let d2 = dx * dx + dz * dz;
        if d2 >= w * w {
            return 0.0;
        }
        let hr = self.ha + (self.hb - self.ha) * t - self.sag * (PI * t).sin();
        if hr <= 0.0 {
            return 0.0;
        }
        hr * (1.0 - d2.sqrt() / w).powf(self.q)
    }
}

/// Azimuth (degrees: 0 = -Z, positive toward +X) and radius to XZ.
fn polar(deg: f32, r: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (r * a.sin(), -r * a.cos())
}

#[derive(Clone, Copy)]
struct CrestNode {
    deg: f32,
    r: f32,
    h: f32,
    w: f32,
}

/// Build the full ridge skeleton once: a near chain of rocky horns and broad
/// cols framing the valley, a taller hazy chain behind it, and sharp spurs
/// (aretes) forking off the near summits down toward the forest.
fn ridge_skeleton() -> &'static [Ridge] {
    use std::sync::OnceLock;
    static SKELETON: OnceLock<Vec<Ridge>> = OnceLock::new();
    SKELETON.get_or_init(|| {
        // Near crest (deg, radius, height, half-width). The sun pass sits
        // between 10 and 48 degrees and is left open.
        let near: [CrestNode; 25] = [
            CrestNode {
                deg: 48.0,
                r: 830.0,
                h: 165.0,
                w: 250.0,
            },
            CrestNode {
                deg: 58.0,
                r: 715.0,
                h: 315.0,
                w: 185.0,
            },
            CrestNode {
                deg: 68.0,
                r: 765.0,
                h: 230.0,
                w: 250.0,
            },
            CrestNode {
                deg: 82.0,
                r: 735.0,
                h: 305.0,
                w: 190.0,
            },
            CrestNode {
                deg: 96.0,
                r: 785.0,
                h: 215.0,
                w: 250.0,
            },
            CrestNode {
                deg: 110.0,
                r: 755.0,
                h: 285.0,
                w: 195.0,
            },
            CrestNode {
                deg: 128.0,
                r: 805.0,
                h: 205.0,
                w: 255.0,
            },
            CrestNode {
                deg: 144.0,
                r: 775.0,
                h: 280.0,
                w: 195.0,
            },
            CrestNode {
                deg: 160.0,
                r: 825.0,
                h: 195.0,
                w: 255.0,
            },
            CrestNode {
                deg: 174.0,
                r: 765.0,
                h: 295.0,
                w: 185.0,
            },
            CrestNode {
                deg: 190.0,
                r: 795.0,
                h: 225.0,
                w: 250.0,
            },
            CrestNode {
                deg: 208.0,
                r: 775.0,
                h: 275.0,
                w: 200.0,
            },
            CrestNode {
                deg: 226.0,
                r: 835.0,
                h: 185.0,
                w: 255.0,
            },
            CrestNode {
                deg: 242.0,
                r: 755.0,
                h: 285.0,
                w: 190.0,
            },
            CrestNode {
                deg: 256.0,
                r: 805.0,
                h: 205.0,
                w: 250.0,
            },
            CrestNode {
                deg: 270.0,
                r: 725.0,
                h: 295.0,
                w: 185.0,
            },
            CrestNode {
                deg: 284.0,
                r: 785.0,
                h: 195.0,
                w: 250.0,
            },
            CrestNode {
                deg: 298.0,
                r: 735.0,
                h: 275.0,
                w: 195.0,
            },
            CrestNode {
                deg: 310.0,
                r: 775.0,
                h: 180.0,
                w: 250.0,
            },
            CrestNode {
                deg: 322.0,
                r: 675.0,
                h: 325.0,
                w: 180.0,
            },
            CrestNode {
                deg: 330.0,
                r: 715.0,
                h: 270.0,
                w: 195.0,
            },
            CrestNode {
                deg: 341.0,
                r: 755.0,
                h: 185.0,
                w: 250.0,
            },
            CrestNode {
                deg: 352.0,
                r: 685.0,
                h: 300.0,
                w: 180.0,
            },
            CrestNode {
                deg: 361.0,
                r: 725.0,
                h: 230.0,
                w: 230.0,
            },
            CrestNode {
                deg: 370.0,
                r: 815.0,
                h: 150.0,
                w: 235.0,
            },
        ];
        // Far crest: taller, broader massifs that show above the near cols and
        // through the sun pass. The chain closes on itself around the back.
        let far: [CrestNode; 28] = [
            CrestNode {
                deg: 18.0,
                r: 2250.0,
                h: 190.0,
                w: 520.0,
            },
            CrestNode {
                deg: 30.0,
                r: 2140.0,
                h: 245.0,
                w: 540.0,
            },
            CrestNode {
                deg: 42.0,
                r: 1960.0,
                h: 380.0,
                w: 580.0,
            },
            CrestNode {
                deg: 54.0,
                r: 1830.0,
                h: 555.0,
                w: 470.0,
            },
            CrestNode {
                deg: 66.0,
                r: 1900.0,
                h: 465.0,
                w: 540.0,
            },
            CrestNode {
                deg: 78.0,
                r: 1850.0,
                h: 590.0,
                w: 480.0,
            },
            CrestNode {
                deg: 92.0,
                r: 1980.0,
                h: 435.0,
                w: 560.0,
            },
            CrestNode {
                deg: 106.0,
                r: 1860.0,
                h: 560.0,
                w: 480.0,
            },
            CrestNode {
                deg: 120.0,
                r: 1960.0,
                h: 445.0,
                w: 560.0,
            },
            CrestNode {
                deg: 136.0,
                r: 1860.0,
                h: 580.0,
                w: 480.0,
            },
            CrestNode {
                deg: 152.0,
                r: 2000.0,
                h: 465.0,
                w: 560.0,
            },
            CrestNode {
                deg: 168.0,
                r: 1880.0,
                h: 550.0,
                w: 490.0,
            },
            CrestNode {
                deg: 184.0,
                r: 1960.0,
                h: 475.0,
                w: 560.0,
            },
            CrestNode {
                deg: 200.0,
                r: 1870.0,
                h: 575.0,
                w: 480.0,
            },
            CrestNode {
                deg: 216.0,
                r: 1980.0,
                h: 455.0,
                w: 560.0,
            },
            CrestNode {
                deg: 232.0,
                r: 1880.0,
                h: 565.0,
                w: 490.0,
            },
            CrestNode {
                deg: 250.0,
                r: 1960.0,
                h: 440.0,
                w: 560.0,
            },
            CrestNode {
                deg: 266.0,
                r: 1850.0,
                h: 580.0,
                w: 480.0,
            },
            CrestNode {
                deg: 282.0,
                r: 1900.0,
                h: 530.0,
                w: 510.0,
            },
            CrestNode {
                deg: 298.0,
                r: 1830.0,
                h: 610.0,
                w: 450.0,
            },
            CrestNode {
                deg: 314.0,
                r: 1930.0,
                h: 510.0,
                w: 540.0,
            },
            CrestNode {
                deg: 328.0,
                r: 1850.0,
                h: 595.0,
                w: 465.0,
            },
            CrestNode {
                deg: 340.0,
                r: 1960.0,
                h: 440.0,
                w: 560.0,
            },
            CrestNode {
                deg: 350.0,
                r: 1900.0,
                h: 570.0,
                w: 470.0,
            },
            CrestNode {
                deg: 358.0,
                r: 2010.0,
                h: 425.0,
                w: 560.0,
            },
            CrestNode {
                deg: 366.0,
                r: 2110.0,
                h: 320.0,
                w: 560.0,
            },
            CrestNode {
                deg: 372.0,
                r: 2200.0,
                h: 225.0,
                w: 540.0,
            },
            CrestNode {
                deg: 378.0,
                r: 2250.0,
                h: 190.0,
                w: 520.0,
            },
        ];
        let mut out: Vec<Ridge> = Vec::with_capacity(100);
        fn add_chain(out: &mut Vec<Ridge>, nodes: &[CrestNode], q: f32) {
            for pair in nodes.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let sag = (0.085 * a.h.min(b.h)).min(28.0);
                out.push(Ridge::between(
                    (a.deg, a.r),
                    (b.deg, b.r),
                    a.h,
                    b.h,
                    a.w,
                    b.w,
                    q,
                    sag,
                ));
            }
        }
        add_chain(&mut out, &near, 1.36);
        let near_count = out.len();
        add_chain(&mut out, &far, 1.24);

        // Spurs forking off the near crest down toward the valley. Their tops
        // are welded to the crest height so they read as one continuous wall.
        let spurs: [(f32, f32, f32, f32, f32); 26] = [
            (58.0, 715.0, 50.0, 470.0, 170.0),
            (58.0, 715.0, 67.0, 490.0, 160.0),
            (82.0, 735.0, 74.0, 490.0, 160.0),
            (82.0, 735.0, 91.0, 500.0, 160.0),
            (110.0, 755.0, 102.0, 505.0, 165.0),
            (110.0, 755.0, 119.0, 520.0, 165.0),
            (144.0, 775.0, 136.0, 525.0, 170.0),
            (144.0, 775.0, 153.0, 540.0, 170.0),
            (174.0, 765.0, 166.0, 520.0, 170.0),
            (174.0, 765.0, 183.0, 535.0, 170.0),
            (208.0, 775.0, 200.0, 525.0, 165.0),
            (208.0, 775.0, 217.0, 540.0, 165.0),
            (242.0, 755.0, 234.0, 510.0, 165.0),
            (242.0, 755.0, 251.0, 525.0, 165.0),
            (270.0, 725.0, 262.0, 490.0, 165.0),
            (270.0, 725.0, 279.0, 505.0, 165.0),
            (298.0, 735.0, 290.0, 495.0, 160.0),
            (298.0, 735.0, 306.0, 510.0, 160.0),
            (322.0, 675.0, 314.0, 450.0, 165.0),
            (322.0, 675.0, 331.0, 470.0, 165.0),
            (330.0, 715.0, 338.0, 490.0, 155.0),
            (352.0, 685.0, 344.0, 460.0, 165.0),
            (352.0, 685.0, 360.0, 470.0, 160.0),
            (361.0, 725.0, 369.0, 510.0, 155.0),
            (48.0, 830.0, 41.0, 560.0, 150.0),
            (370.0, 815.0, 377.0, 560.0, 150.0),
        ];
        for &(at, rt, ab, rb, wb) in spurs.iter() {
            let (tx, tz) = polar(at, rt);
            let mut crest = 0.0f32;
            for rd in &out[..near_count] {
                let v = rd.eval(tx, tz);
                if v > crest {
                    crest = v;
                }
            }
            let ha = crest * 0.97;
            let wt = 70.0 + 0.34 * ha;
            out.push(Ridge::between(
                (at, rt),
                (ab, rb),
                ha,
                0.0,
                wt,
                wb,
                1.24,
                0.0,
            ));
        }
        out
    })
}

/// The distant mountain ring. A saddle is left open toward the sun so the low
/// sun can hang in the pass, and the range is built from a ridge skeleton
/// (crests + forked spurs) warped and broken up with ridged noise.
fn mountains(x: f32, z: f32, r: f32) -> f32 {
    if !(250.0..=3000.0).contains(&r) {
        return 0.0;
    }
    // Gentle domain warp bends crests and spurs so nothing reads as a ring.
    let wx = x + 38.0 * value_noise2(x * 0.0031 + 1.7, z * 0.0031 - 4.2, 401);
    let wz = z + 38.0 * value_noise2(x * 0.0031 - 6.3, z * 0.0031 + 2.9, 409);
    let mut m = 0.0f32;
    for rd in ridge_skeleton() {
        let v = rd.eval(wx, wz);
        if v > m {
            m = v;
        }
    }
    if m > 0.0 {
        // Crags and small teeth roughen the faces and saw the skyline; they
        // fade out toward the valley floor so the snow aprons stay smooth.
        let crag = ridged2(wx * 0.0058 - 3.7, wz * 0.0058 + 8.2, 3, 2.12, 0.5, 211);
        let teeth = ridged2(x * 0.0165 + 2.0, z * 0.0165 - 6.0, 2, 2.2, 0.5, 251);
        let rough = (crag - 0.5) * 0.24 + (teeth - 0.5) * 0.10;
        m *= 1.0 + rough * smoothstep(25.0, 150.0, m);
    }
    m
}

/// Full terrain height (valley, lake basin, mountains).
pub fn height(x: f32, z: f32) -> f32 {
    let mut h = base_height(x, z);
    let e = lake_e(x, z);
    if e < 1.75 {
        let blend = 1.0 - smoothstep(1.05, 1.75, e);
        let bank = LAKE_Y + 0.05 + 0.95 * smoothstep(0.90, 1.40, e);
        let depth = 3.2 * (1.0 - smoothstep(0.30, 0.93, e));
        let target = bank - depth;
        h = h * (1.0 - blend) + target * blend;
    }
    let drift = smoothstep(0.9, 1.4, e);
    h += value_noise2(x * 0.19, z * 0.19, 31) * 0.16 * drift;
    let r = (x * x + z * z).sqrt();
    if r > 130.0 {
        h += mountains(x, z, r);
    }
    h
}

/// Height the player walks on (ice counts as ground over the lake).
pub fn ground_height(x: f32, z: f32) -> f32 {
    let h = height(x, z);
    if lake_e(x, z) < 0.985 {
        h.max(LAKE_Y)
    } else {
        h
    }
}

pub fn on_ice(x: f32, z: f32) -> bool {
    lake_e(x, z) < 0.86 && ground_height(x, z) <= LAKE_Y + 0.01
}

fn terrain_normal(x: f32, z: f32) -> Vec3 {
    let e = 1.25;
    let hx = height(x + e, z) - height(x - e, z);
    let hz = height(x, z + e) - height(x, z - e);
    Vec3::new(-hx, 2.0 * e, -hz).normalize()
}

fn terrain_ao(x: f32, z: f32) -> f32 {
    let h0 = height(x, z);
    let e1 = 1.8;
    let lap1 =
        height(x + e1, z) + height(x - e1, z) + height(x, z + e1) + height(x, z - e1) - 4.0 * h0;
    let e2 = 5.0;
    let lap2 =
        height(x + e2, z) + height(x - e2, z) + height(x, z + e2) + height(x, z - e2) - 4.0 * h0;
    let ao = 1.0 - (lap1 * 1.1).max(0.0) - (lap2 * 0.12).max(0.0);
    ao.clamp(0.50, 1.0)
}

fn snow_albedo(x: f32, z: f32) -> Vec3 {
    let n = fbm2(x * 0.055 + 4.0, z * 0.055 + 9.0, 3, 2.0, 0.5, 41);
    let t = smoothstep(-0.45, 0.55, n);
    let cool = srgb(0.74, 0.82, 0.95);
    let bright = srgb(0.92, 0.93, 0.99);
    cool.lerp(bright, t)
}

/// Indexed upward-facing triangle helper.
fn push_tri_up(idx: &mut Vec<u16>, a: u16, b: u16, c: u16) {
    idx.push(a);
    idx.push(b);
    idx.push(c);
}

pub struct Region {
    pub center: Vec3,
    pub radius: f32,
    pub near: Vec<Mesh>,
    pub far: Vec<Mesh>,
}

pub struct Collider {
    pub x: f32,
    pub z: f32,
    pub r: f32,
}

pub struct World {
    pub terrain: Vec<(Mesh, Vec3, f32)>,
    pub regions: Vec<Region>,
    pub mountains: Mesh,
    pub ice: Mesh,
    pub rocks: Mesh,
    pub colliders: Vec<Collider>,
    pub spawn: Vec3,
    pub tree_count: usize,
}

// ---------------------------------------------------------------------------
// Terrain
// ---------------------------------------------------------------------------

fn build_terrain(seed_shift: f32) -> Vec<(Mesh, Vec3, f32)> {
    let mut chunks = Vec::with_capacity(TERRAIN_CHUNKS * TERRAIN_CHUNKS);
    let n = CHUNK_CELLS + 1;
    for cz in 0..TERRAIN_CHUNKS {
        for cx in 0..TERRAIN_CHUNKS {
            let x0 = -TERRAIN_HALF + cx as f32 * CHUNK_CELLS as f32 * CHUNK_STEP;
            let z0 = -TERRAIN_HALF + cz as f32 * CHUNK_CELLS as f32 * CHUNK_STEP;
            let mut verts = Vec::with_capacity(n * n);
            let mut idx = Vec::with_capacity(CHUNK_CELLS * CHUNK_CELLS * 6);
            let mut ymin = f32::MAX;
            let mut ymax = f32::MIN;
            for j in 0..n {
                for i in 0..n {
                    let x = x0 + i as f32 * CHUNK_STEP;
                    let z = z0 + j as f32 * CHUNK_STEP;
                    let y = height(x, z);
                    ymin = ymin.min(y);
                    ymax = ymax.max(y);
                    let nrm = terrain_normal(x, z);
                    let ao = terrain_ao(x, z);
                    let albedo = snow_albedo(x + seed_shift, z - seed_shift);
                    verts.push(Vertex {
                        position: vec3(x, y, z),
                        uv: vec2(1.0, ao),
                        color: col8(albedo),
                        normal: vec4(nrm.x, nrm.y, nrm.z, 0.0),
                    });
                }
            }
            for j in 0..CHUNK_CELLS {
                for i in 0..CHUNK_CELLS {
                    let a = (j * n + i) as u16;
                    let b = a + 1;
                    let c = (j * n + i + n) as u16;
                    let d = c + 1;
                    // A=(i,j), B=(i+1,j), C=(i,j+1), D=(i+1,j+1) -> CCW up
                    push_tri_up(&mut idx, a, d, b);
                    push_tri_up(&mut idx, a, c, d);
                }
            }
            let mid_x = x0 + CHUNK_CELLS as f32 * CHUNK_STEP * 0.5;
            let mid_z = z0 + CHUNK_CELLS as f32 * CHUNK_STEP * 0.5;
            let mid_y = (ymin + ymax) * 0.5;
            let half = CHUNK_CELLS as f32 * CHUNK_STEP * 0.5;
            let radius =
                (half * half * 2.0 + (ymax - ymin) * 0.5 * (ymax - ymin) * 0.5).sqrt() + 0.5;
            chunks.push((
                Mesh {
                    vertices: verts,
                    indices: idx,
                    texture: None,
                },
                vec3(mid_x, mid_y, mid_z),
                radius,
            ));
        }
    }
    chunks
}

// ---------------------------------------------------------------------------
// Far mountains
// ---------------------------------------------------------------------------

fn build_mountains(seed_shift: f32) -> Mesh {
    const RINGS: usize = 112;
    const SEGS: usize = 288;
    const R0: f32 = 138.0;
    const R1: f32 = 2920.0;
    const NV: usize = (RINGS + 1) * SEGS;
    let mut pts = vec![Vec3::ZERO; NV];
    for i in 0..=RINGS {
        let t = i as f32 / RINGS as f32;
        let r = R0 + (R1 - R0) * t.powf(1.9);
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * TAU;
            let x = r * a.cos() + seed_shift;
            let z = r * a.sin() - seed_shift;
            let mut y = height(x, z);
            let m = x.abs().max(z.abs());
            if m < 170.0 {
                y -= 0.5 * (1.0 - smoothstep(162.0, 170.0, m));
            }
            pts[i * SEGS + k] = vec3(x, y, z);
        }
    }
    let mut verts = Vec::with_capacity(NV);
    for i in 0..=RINGS {
        let t = i as f32 / RINGS as f32;
        let r = R0 + (R1 - R0) * t.powf(1.9);
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * TAU;
            let p = pts[i * SEGS + k];
            let (x, y, z) = (p.x, p.y, p.z);
            let kp = (k + 1) % SEGS;
            let km = (k + SEGS - 1) % SEGS;
            let ip = (i + 1).min(RINGS);
            let im = i.saturating_sub(1);
            let du = pts[i * SEGS + kp] - pts[i * SEGS + km];
            let dv = pts[ip * SEGS + k] - pts[im * SEGS + k];
            let mut nrm = du.cross(dv).normalize_or_zero();
            if nrm.y < 0.0 {
                nrm = -nrm;
            }
            if nrm.length_squared() < 0.5 {
                nrm = Vec3::Y;
            }
            let slope = 1.0 - nrm.y;
            let rn = fbm2(x * 0.007 + 1.0, z * 0.007 + 2.0, 3, 2.0, 0.5, 57);
            let streak = ridged2(x * 0.016 + 4.0, z * 0.016 - 3.0, 2, 2.1, 0.5, 83);
            let low = 1.0 - smoothstep(20.0, 260.0, y);
            let snow = (1.0
                - smoothstep(
                    0.18,
                    0.48,
                    slope + 0.08 * rn + 0.10 * (streak - 0.5) + 0.06 * low,
                ))
            .clamp(0.0, 1.0);
            // Bare rock colour goes in the vertex stream; the snow/rock split
            // is refined per pixel in the mountain shader.
            let rock = srgb(0.23, 0.215, 0.225).lerp(srgb(0.14, 0.145, 0.17), streak);
            let ao = (0.60 + 0.40 * snow + 0.06 * rn).clamp(0.42, 1.0);
            let _ = (a, r);
            verts.push(Vertex {
                position: p,
                uv: vec2(snow, ao),
                color: col8(rock),
                normal: vec4(nrm.x, nrm.y, nrm.z, 3.0),
            });
        }
    }
    let mut idx = Vec::with_capacity(RINGS * SEGS * 6);
    for i in 0..RINGS {
        for k in 0..SEGS {
            let k1 = (k + 1) % SEGS;
            let a = (i * SEGS + k) as u16;
            let d = (i * SEGS + k1) as u16;
            let b = ((i + 1) * SEGS + k) as u16;
            let c = ((i + 1) * SEGS + k1) as u16;
            push_tri_up(&mut idx, a, d, c);
            push_tri_up(&mut idx, a, c, b);
        }
    }
    Mesh {
        vertices: verts,
        indices: idx,
        texture: None,
    }
}

// ---------------------------------------------------------------------------
// Ice sheet
// ---------------------------------------------------------------------------

fn build_ice() -> Mesh {
    const RINGS: usize = 7;
    const SEGS: usize = 44;
    let mut verts = Vec::with_capacity(1 + RINGS * SEGS);
    let mut idx = Vec::with_capacity(SEGS * 3 + RINGS * SEGS * 6);
    verts.push(Vertex {
        position: vec3(LAKE_CX, LAKE_Y, LAKE_CZ),
        uv: vec2(0.0, 1.0),
        color: col8(vec3(0.1, 0.2, 0.3)),
        normal: vec4(0.0, 1.0, 0.0, 4.0),
    });
    for i in 1..=RINGS {
        let rr = i as f32 / RINGS as f32 * 0.985;
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * TAU;
            let x = LAKE_CX + LAKE_RX * rr * a.cos();
            let z = LAKE_CZ + LAKE_RZ * rr * a.sin();
            verts.push(Vertex {
                position: vec3(x, LAKE_Y, z),
                uv: vec2(0.0, 1.0),
                color: col8(vec3(0.1, 0.2, 0.3)),
                normal: vec4(0.0, 1.0, 0.0, 4.0),
            });
        }
    }
    // center fan (upward winding: center, k+1, k)
    for k in 0..SEGS {
        let k1 = (k + 1) % SEGS;
        push_tri_up(&mut idx, 0, (1 + k1) as u16, (1 + k) as u16);
    }
    for i in 1..RINGS {
        let inner = 1 + (i - 1) * SEGS;
        let outer = 1 + i * SEGS;
        for k in 0..SEGS {
            let k1 = (k + 1) % SEGS;
            let a = (inner + k) as u16;
            let d = (inner + k1) as u16;
            let b = (outer + k) as u16;
            let c = (outer + k1) as u16;
            push_tri_up(&mut idx, a, d, c);
            push_tri_up(&mut idx, a, c, b);
        }
    }
    Mesh {
        vertices: verts,
        indices: idx,
        texture: None,
    }
}

/// A single vertex for the smooth-shaded tree meshes: position, outward
/// normal, linear base colour, and (snow mask, ambient occlusion) in `uv`.
#[derive(Clone, Copy)]
struct TV {
    p: Vec3,
    n: Vec3,
    c: Vec3,
    uv: Vec2,
}

/// Indexed mesh builder for the trees. Foliage is smooth-shaded, so ring
/// vertices are shared between neighbouring triangles: that keeps the vertex
/// stream tiny compared with unshared triangles (which matters a lot, since
/// macroquad re-uploads every vertex each frame).
struct TreeMesh {
    verts: Vec<Vertex>,
    idx: Vec<u16>,
    meshes: Vec<Mesh>,
    max_verts: usize,
    max_idx: usize,
}

impl TreeMesh {
    fn new() -> Self {
        TreeMesh {
            verts: Vec::new(),
            idx: Vec::new(),
            meshes: Vec::new(),
            max_verts: 58_000,
            max_idx: 240_000,
        }
    }

    /// Make room for one whole tree before any of its indices are emitted.
    #[inline]
    fn ensure(&mut self, nv: usize, ni: usize) {
        if self.verts.len() + nv > self.max_verts || self.idx.len() + ni > self.max_idx {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.verts.is_empty() {
            return;
        }
        self.meshes.push(Mesh {
            vertices: std::mem::take(&mut self.verts),
            indices: std::mem::take(&mut self.idx),
            texture: None,
        });
    }

    #[inline]
    fn vert(&mut self, v: TV, mat: f32) -> u16 {
        let i = self.verts.len() as u16;
        self.verts.push(Vertex {
            position: v.p,
            uv: v.uv,
            color: col8(v.c),
            normal: vec4(v.n.x, v.n.y, v.n.z, mat),
        });
        i
    }

    #[inline]
    fn tri(&mut self, a: u16, b: u16, c: u16) {
        self.idx.push(a);
        self.idx.push(b);
        self.idx.push(c);
    }

    fn finish(mut self) -> Vec<Mesh> {
        self.flush();
        self.meshes
    }
}

// ---------------------------------------------------------------------------
// Trees
// ---------------------------------------------------------------------------

struct TreeParams {
    height: f32,
    radius: f32,
    tiers: usize,
    segs: usize,
    snowiness: f32,
    tint: Vec3,
    leaf: Vec3,
}

fn tree_params(rng: &mut Rng, far: bool) -> TreeParams {
    let big = rng.f32() < 0.12;
    let height = if big {
        rng.range(11.5, 14.6)
    } else {
        rng.range(5.8, 11.0)
    };
    let radius = height * rng.range(0.215, 0.295);
    // Full, dense whorls of boughs. Near trees are 10-sided with 5-7 soft,
    // layered snow caps; far LOD keeps the silhouette with four cheaper tiers.
    let tiers = if far {
        4
    } else if height > 10.2 {
        7
    } else if height > 7.6 {
        6
    } else {
        5
    };
    let segs = if far { 8 } else { 10 };
    let snowiness = rng.range(0.86, 1.0);
    let g = rng.range(0.85, 1.20);
    let leaf = Vec3::new(0.036 * g, 0.132 * g * rng.range(0.88, 1.15), 0.042 * g);
    let tint = Vec3::new(
        rng.range(0.90, 1.08),
        rng.range(0.94, 1.06),
        rng.range(0.92, 1.08),
    );
    TreeParams {
        height,
        radius,
        tiers,
        segs,
        snowiness,
        tint,
        leaf,
    }
}

/// Radius of the snow cap of the tier just below at angle `a` and height `y`.
#[allow(clippy::too_many_arguments)]
fn lower_cap_r(
    n: usize,
    have_prev: bool,
    prev_apex: f32,
    prev_rot: f32,
    prev_rsnow: &[f32],
    prev_depth: &[f32],
    a: f32,
    y: f32,
) -> f32 {
    if !have_prev {
        return -1.0;
    }
    // Locate the lower tier's two rim vertices bracketing angle `a`.
    let mut rel = (a - prev_rot).rem_euclid(TAU) / TAU * n as f32;
    if rel >= n as f32 {
        rel -= n as f32;
    }
    let j0 = rel.floor() as usize % n;
    let fr = rel - rel.floor();
    let j1 = (j0 + 1) % n;
    let mut rr = [0.0f32; 2];
    for (slot, &j) in [j0, j1].iter().enumerate() {
        let u = ((prev_apex - y) / prev_depth[j]).clamp(0.0, 1.0);
        rr[slot] = prev_rsnow[j] * u.powf(0.86);
    }
    rr[0] + (rr[1] - rr[0]) * fr
}

/// A snow-laden pine built from stacked, smoothly shaded bough whorls.
///
/// Each tier has three joined shells:
///  * a curved, bell-shaped snow cap (smooth analytic normals) ending in a
///    jagged, drooping rim — ten vertices per tier in near LOD, shaped by a
///    five-lobed wave plus a smaller three-lobed one so branch tips and notches
///    alternate irregularly; the lobe phase rotates from tier to tier;
///  * a dark-green needle hem that runs from the snow cap's edge down and out
///    to the drooping needle tips, so needles fringe every snowy tier;
///  * a shallow dark-green underside fan closing the hem ring from below. It
///    shares the needle-tip positions (watertight, no slit to peek through) and
///    never overlaps the snow cap, so nothing can z-fight into dotted seams.
///
/// Every rim is also kept a few centimetres outside the snow cap of the tier
/// below it, so a tier can never graze the surface underneath: each rim steps
/// cleanly out over the snow below it, with its green hem hanging free.
///
/// Vertex data: `uv.x` is the smooth snow amount (1 across the cap, near 0 on
/// the hem and underside), `uv.y` is baked ambient occlusion, and the vertex
/// colour is the dark green needle colour that the foliage shader blends snow
/// over.
fn build_tree(tb: &mut TreeMesh, origin: Vec3, seed: u32, far: bool) {
    let mut rng = Rng::new(seed);
    let p = tree_params(&mut rng, far);
    let leaf = p.leaf * p.tint;
    let leaf_under = leaf * 0.80;
    let leaf_deep = leaf * 0.50;
    // Reserve enough indices/vertices for the largest tree before emitting any.
    tb.ensure(640, 2400);

    // Trunk (near LOD only; its top disappears inside the lowest boughs).
    if !far {
        let sides = 6usize;
        let tr = (0.022 + 0.006 * rng.f32()) * p.height;
        let top_y = p.height * 0.50;
        let bark = srgb(0.20, 0.155, 0.13) * (0.82 + 0.36 * rng.f32());
        let ao = 0.74;
        let mut base = [0u16; 6];
        let mut top = [0u16; 6];
        for k in 0..sides {
            let a = (k as f32 / sides as f32) * TAU + 0.3;
            let (ca, sa) = (a.cos(), a.sin());
            let nrm = vec3(ca, 0.0, sa);
            let v = |p: Vec3, nrm: Vec3| TV {
                p,
                n: nrm,
                c: bark,
                uv: Vec2::new(0.0, ao),
            };
            base[k] = tb.vert(v(origin + vec3(ca * tr, -0.5, sa * tr), nrm), 2.0);
            top[k] = tb.vert(
                v(origin + vec3(ca * tr * 0.55, top_y, sa * tr * 0.55), nrm),
                2.0,
            );
        }
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            tb.tri(base[k], top[k1], base[k1]);
            tb.tri(base[k], top[k], top[k1]);
        }
    }

    let n = p.segs;
    // Ring profile levels of the snow cap, from apex (0) to cap edge (1).
    let us: &[f32] = if far { &[0.55, 1.0] } else { &[0.48, 1.0] };

    let mut ang = vec![0.0f32; n]; // angle of each rim vertex
    let mut r_tip = vec![0.0f32; n]; // outer needle-tip radius
    let mut y_tip = vec![0.0f32; n]; // outer needle-tip height (drooping)
    let mut r_snow = vec![0.0f32; n]; // snow-cap edge radius
    let mut y_snow = vec![0.0f32; n]; // snow-cap edge height
    let mut snow_k = vec![0.0f32; n]; // snow amount at the cap edge
    let mut hem_k = vec![0.0f32; n]; // snow amount on the needle hem
    let mut ring_id: Vec<Vec<u16>> = Vec::with_capacity(us.len());

    // Profile of the tier built just below, used to keep every rim clearly
    // outside the snow surface underneath it.
    let mut have_prev = false;
    let mut prev_apex = 0.0f32;
    let mut prev_rot = 0.0f32;
    let mut prev_rsnow = vec![0.0f32; n];
    let mut prev_depth = vec![0.0f32; n];

    for i in 0..p.tiers {
        let f = if p.tiers > 1 {
            i as f32 / (p.tiers - 1) as f32
        } else {
            0.0
        };
        let apex_y = origin.y + p.height * (0.32 + 0.68 * ((i + 1) as f32 / p.tiers as f32));
        // Deep skirts below a gently rising apex: the tier above always
        // overlaps the one below, leaving a thick white snow band over a thin
        // green needle fringe.
        let th = p.height * (0.30 - 0.12 * f) * (0.92 + 0.16 * rng.f32());
        let rim_y = apex_y - th;
        // Tapering envelope: broad lower skirts stepping in toward a slim tip.
        let r_tier = (p.radius * (1.0 - 0.93 * f.powf(0.86)) + 0.10) * rng.range(0.95, 1.05);
        let snow_tier = (p.snowiness * (0.88 + 0.12 * f)).clamp(0.0, 1.0);
        let ph1 = rng.f32() * TAU;
        let ph2 = rng.f32() * TAU;
        let ph3 = rng.f32() * TAU;
        let rot = rng.f32() * TAU;
        // The top tier is nearly all snow, with only a thread of green hem.
        let hem_fade = 1.0 - 0.55 * f.powf(2.0);

        // --- jagged, drooping rim: five bough lobes + a three-lobe warp ---
        for k in 0..n {
            let alpha = (k as f32 / n as f32) * TAU;
            let wave = (alpha * 5.0 + 0.85 * (alpha * 2.0 + ph1).sin() + ph2).cos()
                + 0.30 * (alpha * 3.0 + ph3).cos();
            let tip = (0.5 + 0.5 * wave / 1.30).clamp(0.0, 1.0); // 0 notch .. 1 tip
            ang[k] = alpha + rot;
            let r_raw = r_tier * (0.84 + 0.28 * tip) * rng.range(0.92, 1.08);
            let droop = th * (0.02 + 0.10 * tip) * rng.range(0.80, 1.20);
            y_tip[k] = rim_y - droop;
            // Snow cap edge: inside the needle tips, higher where the bough
            // droops lowest, so a green hem shows all along the tier.
            let mut rs = r_raw * (0.945 - 0.085 * tip + 0.015 * rng.range(-1.0, 1.0));
            let ys = y_tip[k] + th * (0.030 + 0.050 * tip) * rng.range(0.85, 1.15);
            // Step the cap rim cleanly outside the tier below's snow surface.
            let clear = lower_cap_r(
                n,
                have_prev,
                prev_apex,
                prev_rot,
                &prev_rsnow,
                &prev_depth,
                ang[k],
                ys,
            );
            if clear > 0.0 {
                rs = rs.max(clear + 0.065);
            }
            r_snow[k] = rs.min(r_raw * 0.975);
            y_snow[k] = ys;
            // And hang the needle tips outside that same surface as well.
            let clear_tip = lower_cap_r(
                n,
                have_prev,
                prev_apex,
                prev_rot,
                &prev_rsnow,
                &prev_depth,
                ang[k],
                y_tip[k],
            );
            r_tip[k] = if clear_tip > 0.0 {
                r_raw.max(clear_tip + 0.075)
            } else {
                r_raw
            };
            snow_k[k] =
                (snow_tier * (0.94 - 0.10 * tip) + 0.03 * rng.range(-1.0, 1.0)).clamp(0.66, 1.0);
            hem_k[k] = (snow_tier * (0.05 + 0.09 * (1.0 - tip)) * hem_fade * rng.range(0.85, 1.15))
                .clamp(0.0, 0.18);
        }

        // --- curved snow cap: apex -> ring -> snow edge ---
        // Profile: radius(u) = r_snow * u^0.86, drop(u) = depth * u^1.22, which
        // gives a softly rounded shoulder; its slope yields smooth normals.
        ring_id.clear();
        for (ri, &u) in us.iter().enumerate() {
            let last = ri == us.len() - 1;
            let mut id_ring = Vec::with_capacity(n);
            for k in 0..n {
                let a = ang[k];
                let (ca, sa) = (a.cos(), a.sin());
                let depth = apex_y - y_snow[k];
                let (pos, snow, ao) = if last {
                    (
                        vec3(
                            origin.x + ca * r_snow[k],
                            y_snow[k],
                            origin.z + sa * r_snow[k],
                        ),
                        snow_k[k],
                        1.0,
                    )
                } else {
                    let rk = r_snow[k] * u.powf(0.86);
                    let yk = apex_y - depth * u.powf(1.22);
                    (
                        vec3(origin.x + ca * rk, yk, origin.z + sa * rk),
                        1.0,
                        0.84 + 0.16 * u,
                    )
                };
                let base_sl = (depth * 1.22 / (r_snow[k] * 0.86)).min(3.0);
                let sl = if last {
                    base_sl
                } else {
                    base_sl * u.powf(0.36)
                };
                let tv = TV {
                    p: pos,
                    n: vec3(ca * sl, 1.0, sa * sl).normalize(),
                    c: leaf,
                    uv: vec2(snow, ao),
                };
                id_ring.push(tb.vert(tv, 1.0));
            }
            ring_id.push(id_ring);
        }
        let apex_id = tb.vert(
            TV {
                p: vec3(origin.x, apex_y, origin.z),
                n: Vec3::Y,
                c: leaf,
                uv: vec2(1.0, 0.80),
            },
            1.0,
        );

        for k in 0..n {
            let k1 = (k + 1) % n;
            tb.tri(apex_id, ring_id[0][k1], ring_id[0][k]);
            for r in 0..ring_id.len() - 1 {
                let (inner, outer) = (&ring_id[r], &ring_id[r + 1]);
                // CCW seen from above
                tb.tri(inner[k], outer[k1], outer[k]);
                tb.tri(inner[k], inner[k1], outer[k1]);
            }
        }

        // --- dark green needle hem: snow edge -> drooping branch tips ---
        // The hem reuses the snow cap's edge vertices (watertight join) and
        // lets the snow mask fall from the cap edge to near 0 at the needle
        // tips, so the snow fades softly into the green fringe below it.
        let snow_edge_id = &ring_id[ring_id.len() - 1];
        let mut hem_out = vec![0u16; n];
        for k in 0..n {
            let a = ang[k];
            let (ca, sa) = (a.cos(), a.sin());
            let dr = (r_tip[k] - r_snow[k]).max(0.03);
            let sl = ((y_snow[k] - y_tip[k]) / dr).clamp(0.25, 1.9);
            hem_out[k] = tb.vert(
                TV {
                    p: vec3(origin.x + ca * r_tip[k], y_tip[k], origin.z + sa * r_tip[k]),
                    n: vec3(ca * sl, 1.0, sa * sl).normalize(),
                    c: leaf_under,
                    uv: vec2(hem_k[k], 0.82),
                },
                1.0,
            );
        }
        for k in 0..n {
            let k1 = (k + 1) % n;
            // outward face of the hem, CCW seen from outside/above
            tb.tri(snow_edge_id[k], hem_out[k1], hem_out[k]);
            tb.tri(snow_edge_id[k], snow_edge_id[k1], hem_out[k1]);
        }

        // --- dark green underside: closes the hem ring from below ---
        // Outer ring shares the exact needle-tip positions of the hem, so the
        // two join watertight with no slit to peek through, and there is no
        // coincident surface that could z-fight into dotted seams.
        let y_c = rim_y + th * 0.07;
        let center_id = tb.vert(
            TV {
                p: vec3(origin.x, y_c, origin.z),
                n: -Vec3::Y,
                c: leaf_deep,
                uv: vec2(0.0, 0.50),
            },
            1.0,
        );
        let mut under = vec![0u16; n];
        for k in 0..n {
            let a = ang[k];
            let (ca, sa) = (a.cos(), a.sin());
            let r_u = r_tip[k];
            let y_u = y_tip[k];
            let slope = ((y_c - y_u) / r_u).max(0.0);
            under[k] = tb.vert(
                TV {
                    p: vec3(origin.x + ca * r_u, y_u, origin.z + sa * r_u),
                    n: vec3(-ca * slope, -1.0, -sa * slope).normalize(),
                    c: leaf_under,
                    uv: vec2(0.0, 0.62),
                },
                1.0,
            );
        }
        for k in 0..n {
            let k1 = (k + 1) % n;
            // CCW seen from below
            tb.tri(under[k], under[k1], center_id);
        }

        // Remember this tier's snow surface for the next tier up.
        have_prev = true;
        prev_apex = apex_y;
        prev_rot = rot;
        for k in 0..n {
            prev_rsnow[k] = r_snow[k];
            prev_depth[k] = (apex_y - y_snow[k]).max(0.05);
        }
    }
}

fn tree_density(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    if r < 8.0 {
        return 0.0;
    }
    let cabin_dx = x - crate::scenery::CABIN_X;
    let cabin_dz = z - crate::scenery::CABIN_Z;
    if cabin_dx * cabin_dx + cabin_dz * cabin_dz < 7.0 * 7.0 {
        return 0.0;
    }
    let dsx = x - SPAWN_X;
    let dsz = z - SPAWN_Z;
    if dsx * dsx + dsz * dsz < 7.5 * 7.5 {
        return 0.0;
    }
    if lake_e(x, z) < 1.20 {
        return 0.0;
    }
    let dn = fbm2(x * 0.017 + 21.0, z * 0.017 + 7.0, 3, 2.0, 0.5, 71);
    let mut d = smoothstep(-0.26, 0.30, dn) * 0.62 + 0.035;
    d *= 1.0 - smoothstep(136.0, 162.0, r);
    // keep the opening view along the sun corridor fairly clear
    let lz = -z;
    if z > -52.0 && z < 4.0 {
        let center = 1.5 + 0.16 * lz.max(0.0);
        let half = 4.2 + 0.075 * lz.max(0.0);
        if (x - center).abs() < half {
            d *= 0.10;
        }
    }
    // keep the near shore of the lake open so the ice reads from the start
    let dxl = (x - LAKE_CX) / LAKE_RX;
    let dzl = (z - LAKE_CZ) / LAKE_RZ;
    if dzl > 0.0 && dxl.abs() < 1.05 + 0.2 * dzl && dzl < 1.9 {
        d *= 0.16;
    }
    // A winding open snow meadow leads from the spawn clearing down to the
    // south shore, so the frozen lake is visible from the first step.
    let ax = 0.5;
    let az = -4.0;
    let bx = -10.5;
    let bz = -31.5;
    let abx = bx - ax;
    let abz = bz - az;
    let t = (((x - ax) * abx + (z - az) * abz) / (abx * abx + abz * abz)).clamp(0.0, 1.0);
    let px = ax + abx * t;
    let pz = az + abz * t;
    let dd = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
    let corridor = 1.0 - smoothstep(4.6, 8.4, dd);
    d *= 1.0 - 0.92 * corridor;
    // a small open apron right at the shore
    let dl = ((x + 10.5) * (x + 10.5) + (z + 31.5) * (z + 31.5)).sqrt();
    d *= 0.10 + 0.90 * smoothstep(5.0, 12.0, dl);
    d
}

/// Forest regions form an `REGION_GRID x REGION_GRID` grid of `REGION_CELL`
/// metre squares (42 m here). Finer cells mean the near/far LOD choice, the
/// frustum cull and the shadow casters are decided per small group of trees:
/// a handful of trees at the edge of a cell keep their full detail without
/// dragging every distant tree in an 84 m quarter of the valley up with them.
const REGION_GRID: i32 = 8;
const REGION_CELL: f32 = 2.0 * TERRAIN_HALF / REGION_GRID as f32;

fn build_forest(seed: u32) -> (Vec<Region>, Vec<Collider>, usize) {
    const RSTEP: f32 = 4.8;
    let grid = (REGION_GRID * REGION_GRID) as usize;
    let mut buckets: Vec<Vec<(f32, f32, u32)>> = vec![Vec::new(); grid];
    let mut rng = Rng::new(seed.wrapping_mul(7919).wrapping_add(17));
    let n = ((2.0 * (TERRAIN_HALF - 3.0)) / RSTEP).floor() as i32;
    let mut count = 0usize;
    let mut colliders = Vec::new();
    for gz in 0..n {
        for gx in 0..n {
            let bx = -TERRAIN_HALF + 3.0 + gx as f32 * RSTEP;
            let bz = -TERRAIN_HALF + 3.0 + gz as f32 * RSTEP;
            let x = bx + rng.range(0.5, RSTEP - 0.5);
            let z = bz + rng.range(0.5, RSTEP - 0.5);
            let accept_roll = rng.f32();
            let seed_roll = rng.next_u32();
            let d = tree_density(x, z);
            if accept_roll >= d {
                continue;
            }
            let cx = ((x + TERRAIN_HALF) / REGION_CELL).floor() as i32;
            let cz = ((z + TERRAIN_HALF) / REGION_CELL).floor() as i32;
            if !(0..REGION_GRID).contains(&cx) || !(0..REGION_GRID).contains(&cz) {
                continue;
            }
            buckets[(cz * REGION_GRID + cx) as usize].push((x, z, seed_roll));
            count += 1;
            let r = (x * x + z * z).sqrt();
            if r < 112.0 {
                let mut trng = Rng::new(seed_roll);
                let p = tree_params(&mut trng, false);
                let tr = (0.022 + 0.004) * p.height;
                colliders.push(Collider {
                    x,
                    z,
                    r: tr * 1.6 + 0.16,
                });
            }
        }
    }

    let half_cell = REGION_CELL * 0.5;
    let mut regions = Vec::with_capacity(grid);
    for cz in 0..REGION_GRID {
        for cx in 0..REGION_GRID {
            let list = &buckets[(cz * REGION_GRID + cx) as usize];
            let x0 = -TERRAIN_HALF + cx as f32 * REGION_CELL;
            let z0 = -TERRAIN_HALF + cz as f32 * REGION_CELL;
            let mut ymin = f32::MAX;
            let mut ymax = f32::MIN;
            for &(x, z, _) in list {
                let h = height(x, z);
                ymin = ymin.min(h);
                ymax = ymax.max(h);
            }
            if list.is_empty() {
                ymin = 0.0;
                ymax = 0.0;
            }
            // Tight bounding sphere around the cell and its trees (crowns can
            // reach ~12 m above the highest ground in the cell).
            let cy = (ymin + ymax) * 0.5 + 3.0;
            let vy = ((ymax - ymin) * 0.5 + 12.0).max(0.0);
            let radius = (half_cell * half_cell * 2.0 + vy * vy).sqrt() + 3.0;
            let mut near_b = TreeMesh::new();
            let mut far_b = TreeMesh::new();
            for &(x, z, seed_roll) in list {
                let y = height(x, z) - 0.25;
                let origin = vec3(x, y, z);
                build_tree(&mut near_b, origin, seed_roll, false);
                build_tree(&mut far_b, origin, seed_roll, true);
            }
            let center = vec3(x0 + half_cell, cy, z0 + half_cell);
            regions.push(Region {
                center,
                radius,
                near: near_b.finish(),
                far: far_b.finish(),
            });
        }
    }
    (regions, colliders, count)
}

// ---------------------------------------------------------------------------
// Rocks
// ---------------------------------------------------------------------------

fn icosphere() -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let t = (1.0 + 5f32.sqrt()) * 0.5;
    let mut verts = vec![
        vec3(-1.0, t, 0.0),
        vec3(1.0, t, 0.0),
        vec3(-1.0, -t, 0.0),
        vec3(1.0, -t, 0.0),
        vec3(0.0, -1.0, t),
        vec3(0.0, 1.0, t),
        vec3(0.0, -1.0, -t),
        vec3(0.0, 1.0, -t),
        vec3(t, 0.0, -1.0),
        vec3(t, 0.0, 1.0),
        vec3(-t, 0.0, -1.0),
        vec3(-t, 0.0, 1.0),
    ];
    for v in &mut verts {
        *v = v.normalize();
    }
    let faces = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    // one subdivision
    let mut mid_map: std::collections::HashMap<(usize, usize), usize> =
        std::collections::HashMap::new();
    let mut new_faces = Vec::with_capacity(80);
    let mut midpoint = |a: usize, b: usize, verts: &mut Vec<Vec3>| -> usize {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&i) = mid_map.get(&key) {
            return i;
        }
        let m = ((verts[a] + verts[b]) * 0.5).normalize();
        verts.push(m);
        let i = verts.len() - 1;
        mid_map.insert(key, i);
        i
    };
    for f in &faces {
        let a = f[0];
        let b = f[1];
        let c = f[2];
        let ab = midpoint(a, b, &mut verts);
        let bc = midpoint(b, c, &mut verts);
        let ca = midpoint(c, a, &mut verts);
        new_faces.push([a, ab, ca]);
        new_faces.push([b, bc, ab]);
        new_faces.push([c, ca, bc]);
        new_faces.push([ab, bc, ca]);
    }
    (verts, new_faces)
}

fn build_rocks(seed: u32, tree_density_ok: &dyn Fn(f32, f32) -> bool) -> (Mesh, Vec<Collider>) {
    let (ico_v, ico_f) = icosphere();
    let mut rng = Rng::new(seed.wrapping_mul(104729).wrapping_add(5));
    let mut centers: Vec<(f32, f32, f32, u32)> = Vec::new();
    // boulders along the lake shore
    for i in 0..9 {
        let a = (i as f32 / 9.0) * TAU + rng.range(-0.25, 0.25);
        let e = rng.range(1.04, 1.24);
        let x = LAKE_CX + LAKE_RX * e * a.cos();
        let z = LAKE_CZ + LAKE_RZ * e * a.sin();
        centers.push((
            x,
            z,
            rng.range(0.45, 0.95),
            seed.wrapping_add(i as u32 * 37 + 101),
        ));
    }
    // scattered forest boulders
    let mut tries = 0;
    while centers.len() < 48 && tries < 2000 {
        tries += 1;
        let a = rng.range(0.0, TAU);
        let r = 9.0 + 140.0 * rng.f32().sqrt();
        let x = r * a.cos();
        let z = r * a.sin();
        if lake_e(x, z) < 1.25 || !tree_density_ok(x, z) {
            continue;
        }
        centers.push((x, z, rng.range(0.45, 1.25), rng.next_u32()));
    }

    let mut verts: Vec<Vertex> = Vec::with_capacity(centers.len() * ico_v.len());
    let mut idx: Vec<u16> = Vec::with_capacity(centers.len() * ico_f.len() * 3);
    let mut colliders = Vec::new();
    let nv = ico_v.len();
    for &(cx, cz, size, rseed) in &centers {
        let gy = height(cx, cz);
        let mut rr = Rng::new(rseed);
        let sx = size * rr.range(0.85, 1.35);
        let sy = size * rr.range(0.60, 0.95);
        let sz = size * rr.range(0.85, 1.30);
        let base = verts.len() as u16;
        let mut local = Vec::with_capacity(nv);
        for v in &ico_v {
            let d = 1.0
                + 0.24
                    * value_noise2(
                        v.x * 1.7 + rseed as f32 * 0.013,
                        v.z * 1.7 + v.y * 1.3,
                        rseed & 0xffff,
                    )
                + 0.10
                    * value_noise2(
                        v.x * 3.6 + 5.0,
                        v.y * 3.1 - v.z * 2.7,
                        (rseed >> 7) & 0xffff,
                    );
            local.push(vec3(v.x * sx * d, v.y * sy * d, v.z * sz * d));
        }
        // smooth normals from displaced faces
        let mut norms = vec![Vec3::ZERO; nv];
        for f in &ico_f {
            let p0 = local[f[0]];
            let p1 = local[f[1]];
            let p2 = local[f[2]];
            let fnrm = (p1 - p0).cross(p2 - p0);
            norms[f[0]] += fnrm;
            norms[f[1]] += fnrm;
            norms[f[2]] += fnrm;
        }
        let rock_col = srgb(0.22, 0.22, 0.26) * rr.range(0.8, 1.1);
        let snow_col = srgb(0.90, 0.92, 0.98);
        for i in 0..nv {
            let nrm = norms[i].normalize_or_zero();
            let lp = local[i];
            let wx = cx + lp.x;
            let wy = gy + sy * 0.30 + lp.y;
            let wz = cz + lp.z;
            let rn = value_noise2(wx * 2.3 + wy, wz * 2.3 - wy, rseed & 0xffff) * 0.20;
            let snow = smoothstep(0.18, 0.62, nrm.y + rn);
            let albedo = rock_col.lerp(snow_col, snow);
            let ao = 0.70 + 0.30 * smoothstep(-0.25, 0.55, nrm.y);
            verts.push(Vertex {
                position: vec3(wx, wy, wz),
                uv: vec2(snow, ao),
                color: col8(albedo),
                normal: vec4(nrm.x, nrm.y, nrm.z, 2.0),
            });
        }
        for f in &ico_f {
            idx.push(base + f[0] as u16);
            idx.push(base + f[1] as u16);
            idx.push(base + f[2] as u16);
        }
        if size > 0.5 {
            let r = (cx * cx + cz * cz).sqrt();
            if r < 112.0 {
                colliders.push(Collider {
                    x: cx,
                    z: cz,
                    r: size * 1.0 + 0.18,
                });
            }
        }
    }
    (
        Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        },
        colliders,
    )
}

// ---------------------------------------------------------------------------

impl World {
    pub fn build(seed: u32) -> World {
        HILL_SEED.store(seed ^ 20_261_230, Relaxed);
        let shift = (seed % 97) as f32 * 3.17 - 150.0;
        let terrain = build_terrain(shift);
        let mountains = build_mountains(shift * 0.18);
        let ice = build_ice();
        let (regions, mut colliders, tree_count) = build_forest(seed);
        let (rocks, rock_cols) = build_rocks(seed, &|x, z| {
            // scatter boulders where trees could also grow, away from the spawn lane
            tree_density(x, z) > 0.22
        });
        colliders.extend(rock_cols);
        for dx in [-1.5, 0.0, 1.5] {
            colliders.push(Collider {
                x: crate::scenery::CABIN_X + dx,
                z: crate::scenery::CABIN_Z,
                r: 2.0,
            });
        }
        let spawn = vec3(SPAWN_X, ground_height(SPAWN_X, SPAWN_Z) + 1.70, SPAWN_Z);
        World {
            terrain,
            regions,
            mountains,
            ice,
            rocks,
            colliders,
            spawn,
            tree_count,
        }
    }
}

/// Directional shadow matrix that follows `focus` and snaps to texels.
pub fn light_view_proj(focus: Vec3, half: f32, shadow_size: f32) -> Mat4 {
    let sun = sun_dir();
    let up = Vec3::Y;
    let f = -sun;
    let r = f.cross(up).normalize();
    let u = r.cross(f).normalize();
    let texel = 2.0 * half / shadow_size;
    let cx = (focus.dot(r) / texel).round() * texel;
    let cy = (focus.dot(u) / texel).round() * texel;
    let cz = focus.dot(sun);
    let snapped = r * cx + u * cy + sun * cz;
    let eye = snapped + sun * 170.0;
    let view = Mat4::look_at_rh(eye, snapped, up);
    let proj = Mat4::orthographic_rh_gl(-half, half, -half, half, 1.0, 360.0);
    proj * view
}

/// Sphere vs. view-cone visibility test.
pub fn sphere_visible(center: Vec3, radius: f32, cam: Vec3, fwd: Vec3, cos_half: f32) -> bool {
    let d = center - cam;
    let dist2 = d.length_squared();
    if dist2 <= radius * radius {
        return true;
    }
    let dist = dist2.sqrt();
    let cosang = d.dot(fwd) / dist;
    let sin_a = (radius / dist).min(1.0);
    let cos_a = (1.0 - sin_a * sin_a).max(0.0).sqrt();
    let sin_h = (1.0 - cos_half * cos_half).max(0.0).sqrt();
    cosang > cos_half * cos_a - sin_h * sin_a - 0.03
}
