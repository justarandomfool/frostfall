//! Procedural world generation: streamed terrain tiles, frozen lake and fen
//! pools, mountains, snowy pines and birches, rocks and colliders. Everything
//! is built from noise and a seed on demand; no assets.

use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use crate::noise::*;

/// Distinguishes the rolling valley-floor hills between regenerated forests.
/// 0 keeps the default hills; the lake and mountain ring are unaffected.
static HILL_SEED: AtomicU32 = AtomicU32::new(0);
/// World seed for tiles and biome details.
static WORLD_SEED: AtomicU32 = AtomicU32::new(20_261_230);
/// Bumped on every rebuild so stray worker results are ignored.
static EPOCH: AtomicU64 = AtomicU64::new(1);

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

/// Streaming world tile side in metres. Tiles align to world coordinates so
/// every tile (terrain, forest regions, rocks, scenery) can be built on its
/// own from the seed and the tile coordinate, in any order.
pub const TILE: f32 = 84.0;
/// Forest region side (two regions fit in one tile).
pub const REGION: f32 = 42.0;
const CHUNK_STEP: f32 = 2.0;
const CHUNK_CELLS: usize = 42; // 42 * 2.0 = 84m
/// Tiles loaded in every direction around the player's current tile (7x7).
pub const VIEW_TILES: i32 = 3;

/// The player wakes on the meadow path overlooking the frozen lake.
pub const SPAWN_X: f32 = -3.0;
pub const SPAWN_Z: f32 = -22.0;

/// Frostfen: a frozen birch mire north of the cabin.
pub const FEN_CX: f32 = 20.0;
pub const FEN_CZ: f32 = -138.0;
pub const FEN_RX: f32 = 60.0;
pub const FEN_RZ: f32 = 58.0;
/// Hub fen water table (ice surface of its pools).
pub const FEN_Y: f32 = -1.10;

/// Raw vertex/index data that can be built on a worker thread and uploaded to
/// the GPU later. (macroquad's `Mesh` is not guaranteed to be `Send`.)
#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

impl MeshData {
    pub fn into_mesh(self) -> Mesh {
        Mesh {
            vertices: self.vertices,
            indices: self.indices,
            texture: None,
        }
    }
}

#[inline]
pub fn tile_of(x: f32, z: f32) -> (i32, i32) {
    ((x / TILE).floor() as i32, (z / TILE).floor() as i32)
}

#[inline]
pub fn tile_seed(tx: i32, tz: i32, seed: u32) -> u32 {
    let h = (tx as u32)
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add((tz as u32).wrapping_mul(0x85eb_ca6b));
    hash_u32(h ^ hash_u32(seed.wrapping_add(0x2545_f491)))
}

#[inline]
fn seed_shift(seed: u32) -> f32 {
    (seed % 97) as f32 * 3.17 - 150.0
}

#[inline]
fn set_world_seed(seed: u32) {
    WORLD_SEED.store(seed, Relaxed);
    HILL_SEED.store(seed ^ 20_261_230, Relaxed);
}

#[inline]
pub fn world_seed() -> u32 {
    WORLD_SEED.load(Relaxed)
}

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

/// Large-scale valley elevation (no medium hills). Also the base of the
/// wild-fen water table.
fn big_height(x: f32, z: f32) -> f32 {
    let s = HILL_SEED.load(Relaxed);
    let big = fbm2(
        x * 0.011 + 13.1,
        z * 0.011 + 4.7,
        4,
        2.0,
        0.5,
        11u32.wrapping_add(s),
    );
    let r = (x * x + z * z).sqrt();
    big * 4.0 + smoothstep(94.0, 215.0, r) * 7.5
}

/// Rolling snow valley floor, before biomes, the lake and the mountains.
pub fn base_height(x: f32, z: f32) -> f32 {
    let s = HILL_SEED.load(Relaxed);
    let med = fbm2(
        x * 0.042 + 3.0,
        z * 0.042 + 9.0,
        3,
        2.0,
        0.5,
        23u32.wrapping_add(s),
    );
    big_height(x, z) + med * 0.75
}

// ---------------------------------------------------------------------------
// Frostfen biome
// ---------------------------------------------------------------------------

/// Hub portion of the Frostfen (0..1): an organic ellipse of frozen mire that
/// begins just north of the cabin clearing.
pub fn hub_fen(x: f32, z: f32) -> f32 {
    let dx = (x - FEN_CX) / FEN_RX;
    let dz = (z - FEN_CZ) / FEN_RZ;
    let e = (dx * dx + dz * dz).sqrt();
    let wob = 0.16 * value_noise2(x * 0.030 + 1.3, z * 0.030 - 2.1, 0xF3A0)
        + 0.07 * value_noise2(x * 0.085 - 4.0, z * 0.085 + 6.0, 0xF3A3);
    (1.0 - smoothstep(0.70, 1.00, e + wob)).clamp(0.0, 1.0)
}

/// Wild fens: broad lowland patches scattered across the endless world.
fn wild_fen(x: f32, z: f32) -> f32 {
    let n = fbm2(x * 0.0040 + 17.3, z * 0.0040 - 8.1, 3, 2.0, 0.5, 0xF3B0);
    let w = value_noise2(x * 0.026 + 2.0, z * 0.026 + 5.0, 0xF3B4) * 0.07;
    smoothstep(0.08, 0.22, n + w)
}

/// Fen weight and its hub component at this point: the hub Frostfen plus wild
/// fens scattered across the endless world beyond the valley.
pub fn fen_sample(x: f32, z: f32) -> (f32, f32) {
    let hub = hub_fen(x, z);
    let r = (x * x + z * z).sqrt();
    if r < 260.0 {
        return (hub, hub);
    }
    let wild = wild_fen(x, z) * smoothstep(260.0, 430.0, r);
    (hub.max(wild), hub)
}

/// 0..1 fen biome weight: the hub Frostfen plus wild fens beyond the valley.
pub fn fen_amount(x: f32, z: f32) -> f32 {
    fen_sample(x, z).0
}

/// Water table from the hub weight: fixed for the hub mire, and following the
/// lowland elevation for wild fens.
fn fen_water_from(hub: f32, x: f32, z: f32) -> f32 {
    let wild = big_height(x, z) - 1.25;
    let hb = smoothstep(0.15, 0.70, hub);
    wild + (FEN_Y - wild) * hb
}

/// 0..1 pool depth field inside fens (0 = dry bog or outside fen).
fn fen_pool_from(fen: f32, x: f32, z: f32) -> f32 {
    if fen < 0.40 {
        return 0.0;
    }
    let gate = smoothstep(0.42, 0.85, fen);
    let pn = fbm2(x * 0.036 + 7.1, z * 0.036 - 3.3, 2, 2.0, 0.5, 0xF3C0);
    let w = value_noise2(x * 0.11 - 2.0, z * 0.11 + 4.0, 0xF3C4) * 0.05;
    smoothstep(0.10, 0.40, pn + w) * gate
}

/// Fen bog surface after pool carving, as a blend target for [`height`].
#[inline]
fn fen_bog_from(fen: f32, x: f32, z: f32, water: f32) -> f32 {
    let hum = fbm2(x * 0.085 + 3.0, z * 0.085 - 7.0, 2, 2.0, 0.5, 0xF3C1) * 0.26
        + value_noise2(x * 0.31, z * 0.31, 0xF3C2) * 0.07;
    // Low peat bank: the bog rises gently from the water table so pool shores
    // slope into the ice instead of ending in a flat ledge.
    let ground = (water + 0.22 + hum).max(water + 0.06);
    let pool = fen_pool_from(fen, x, z);
    let carve = smoothstep(0.04, 1.0, pool);
    ground + ((water - 0.42) - ground) * carve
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

/// Procedural mountain ranges for the endless world beyond the handcrafted
/// valley: domain-warped ridged crests gated by a slow range mask so broad
/// open valleys wind between the massifs.
fn wild_mountains(x: f32, z: f32) -> f32 {
    let wx = x + 120.0 * value_noise2(x * 0.0017 + 3.0, z * 0.0017 - 7.0, 501);
    let wz = z + 120.0 * value_noise2(x * 0.0017 - 5.0, z * 0.0017 + 4.0, 509);
    let range = fbm2(wx * 0.00095 + 1.3, wz * 0.00095 - 2.1, 3, 2.0, 0.5, 521);
    let mask = smoothstep(-0.06, 0.30, range);
    if mask <= 0.0 {
        return 0.0;
    }
    let crest = ridged2(wx * 0.0021 + 0.7, wz * 0.0021 + 4.1, 4, 2.08, 0.5, 531);
    let spires = ridged2(x * 0.0068 - 2.0, z * 0.0068 + 6.0, 3, 2.15, 0.5, 541);
    let foothill = fbm2(x * 0.0075 + 2.0, z * 0.0075 - 1.0, 3, 2.0, 0.5, 551);
    let crag = (spires - 0.45).max(0.0) * 78.0 * smoothstep(0.25, 0.8, crest);
    let h = crest.powf(1.45) * 320.0 + crag + foothill * 6.0;
    mask * h
}

/// Full terrain height (valley, fens, lake basin, mountains). Defined for
/// every world coordinate so the landscape can continue forever.
pub fn height(x: f32, z: f32) -> f32 {
    let mut h = base_height(x, z);
    let (fen, hub) = fen_sample(x, z);
    if fen > 0.001 {
        let water = fen_water_from(hub, x, z);
        let bog = fen_bog_from(fen, x, z, water);
        h += (bog - h) * smoothstep(0.0, 1.0, fen);
    }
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
        // The handcrafted ring frames the valley; further out it hands over to
        // the endless procedural ranges.
        let ring_fade = 1.0 - smoothstep(2250.0, 2980.0, r);
        if r <= 3000.0 && ring_fade > 0.0 {
            h += mountains(x, z, r) * ring_fade;
        }
        let wild_fade = smoothstep(2200.0, 3050.0, r);
        if wild_fade > 0.0 {
            h += wild_mountains(x, z) * wild_fade;
        }
    }
    h
}

/// Height the player walks on (lake and fen pool ice count as ground).
pub fn ground_height(x: f32, z: f32) -> f32 {
    let h = height(x, z);
    if lake_e(x, z) < 0.985 && h < LAKE_Y {
        return LAKE_Y;
    }
    let (fen, hub) = fen_sample(x, z);
    if fen >= 0.40 && fen_pool_from(fen, x, z) > 0.0 {
        let water = fen_water_from(hub, x, z);
        if h < water {
            return water;
        }
    }
    h
}

pub fn on_ice(x: f32, z: f32) -> bool {
    if lake_e(x, z) < 0.86 && ground_height(x, z) <= LAKE_Y + 0.01 {
        return true;
    }
    let (fen, hub) = fen_sample(x, z);
    if fen >= 0.40 && fen_pool_from(fen, x, z) > 0.0 {
        let water = fen_water_from(hub, x, z);
        return height(x, z) < water - 0.02;
    }
    false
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

/// Frostfen ground: wind-scoured snow over frozen bog, pale blue ice crust and
/// frosted sedge stubble. Kept to low frequencies so the 2 m terrain grid
/// blends smoothly and the mire reads as part of the snowbound valley; the
/// fine detail comes from the fragment shader.
fn fen_albedo(x: f32, z: f32) -> Vec3 {
    let n = fbm2(x * 0.036 + 1.0, z * 0.036 + 5.0, 2, 2.0, 0.5, 0xF3D0);
    let fine = value_noise2(x * 0.145 - 3.0, z * 0.145 + 8.0, 0xF3D2);
    let crust = srgb(0.64, 0.72, 0.84);
    let snow = srgb(0.88, 0.91, 0.97);
    let sedge = srgb(0.79, 0.79, 0.78);
    let base = crust.lerp(snow, smoothstep(0.10, 0.62, n));
    base.lerp(sedge, smoothstep(0.30, 0.85, fine) * 0.35)
}

/// How strongly the fen bog colour takes over from snow at a fen weight.
#[inline]
fn fen_weight_from(fen: f32) -> f32 {
    smoothstep(0.04, 0.55, fen)
}

/// Ground vertex colour from a precomputed fen weight.
fn ground_albedo_fen(x: f32, z: f32, fen: f32) -> Vec3 {
    let shift = seed_shift(world_seed());
    let snow = snow_albedo(x + shift, z - shift);
    let t = fen_weight_from(fen);
    if t <= 0.001 {
        return snow;
    }
    snow.lerp(fen_albedo(x, z), t)
}

/// Indexed upward-facing triangle helper.
fn push_tri_up(idx: &mut Vec<u16>, a: u16, b: u16, c: u16) {
    idx.push(a);
    idx.push(b);
    idx.push(c);
}

#[derive(Clone, Copy)]
pub struct TreeSpan {
    pub x: f32,
    pub z: f32,
    near: (usize, usize, usize),
    far: (usize, usize, usize),
}

pub struct RegionData {
    pub center: Vec3,
    pub radius: f32,
    pub near: Vec<MeshData>,
    pub far: Vec<MeshData>,
    pub trees: Vec<TreeSpan>,
}

#[derive(Clone, Copy)]
pub struct Collider {
    pub x: f32,
    pub z: f32,
    pub r: f32,
}

/// Everything one 84 m world tile contributes to the scene. Built on a worker
/// thread from the seed and the tile coordinate alone, then uploaded to the GPU
/// on the main thread.
pub struct TileData {
    pub terrain: Vec<(MeshData, Vec3, f32)>,
    pub regions: Vec<RegionData>,
    /// Boulders and undergrowth (material 2).
    pub decor: MeshData,
    pub decor_center: Vec3,
    pub decor_radius: f32,
    /// Frozen lake sheet (hub tile) and fen pool ice.
    pub ice: MeshData,
    pub ice_center: Vec3,
    pub ice_radius: f32,
    pub colliders: Vec<Collider>,
    pub tree_count: usize,
}

// ---------------------------------------------------------------------------
// Terrain and ice
// ---------------------------------------------------------------------------

/// Terrain vertices, heat-baked normals and AO for one tile (single 84 m
/// chunk), plus the ice sheet covering the fen pools inside it (and the hub
/// lake ellipse when this is the lake's tile).
fn build_terrain_tile(
    tx: i32,
    tz: i32,
    seed: u32,
) -> (Vec<(MeshData, Vec3, f32)>, MeshData, Vec3, f32) {
    let _ = seed;
    let x0 = tx as f32 * TILE;
    let z0 = tz as f32 * TILE;
    let n = CHUNK_CELLS + 1;
    let mut verts = Vec::with_capacity(n * n);
    let mut idx = Vec::with_capacity(CHUNK_CELLS * CHUNK_CELLS * 6);
    let mut hv = vec![0.0f32; n * n];
    let mut ice_y = vec![f32::NAN; n * n];
    let mut ymin = f32::MAX;
    let mut ymax = f32::MIN;
    for j in 0..n {
        for i in 0..n {
            let x = x0 + i as f32 * CHUNK_STEP;
            let z = z0 + j as f32 * CHUNK_STEP;
            let y = height(x, z);
            hv[j * n + i] = y;
            ymin = ymin.min(y);
            ymax = ymax.max(y);
            let nrm = terrain_normal(x, z);
            let ao = terrain_ao(x, z);
            let (fen, hub) = fen_sample(x, z);
            let albedo = ground_albedo_fen(x, z, fen);
            verts.push(Vertex {
                position: vec3(x, y, z),
                // uv.x carries the fen weight: 0 = snow, 1 = exposed bog.
                uv: vec2(fen_weight_from(fen), ao),
                color: col8(albedo),
                normal: vec4(nrm.x, nrm.y, nrm.z, 0.0),
            });
            if fen >= 0.40 && fen_pool_from(fen, x, z) > 0.0 {
                let water = fen_water_from(hub, x, z);
                if y < water - 0.015 {
                    ice_y[j * n + i] = water;
                }
            }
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
    let radius = (half * half * 2.0 + (ymax - ymin) * 0.5 * (ymax - ymin) * 0.5).sqrt() + 0.5;
    let terrain = vec![(
        MeshData {
            vertices: verts,
            indices: idx,
        },
        vec3(mid_x, mid_y, mid_z),
        radius,
    )];

    // Ice sheet for fen pools: a quad per grid cell that touches submerged
    // ground. Fully submerged corners sit on the water table, bank corners
    // ride just above the terrain so the ice tucks into the shore.
    let mut iv: Vec<Vertex> = Vec::new();
    let mut ii: Vec<u16> = Vec::new();
    let ice_vert = |x: f32, y: f32, z: f32| Vertex {
        position: vec3(x, y, z),
        uv: vec2(1.0, 1.0),
        color: col8(vec3(0.1, 0.2, 0.3)),
        normal: vec4(0.0, 1.0, 0.0, 4.0),
    };
    for j in 0..CHUNK_CELLS {
        for i in 0..CHUNK_CELLS {
            let cs = [
                j * n + i,
                j * n + i + 1,
                (j + 1) * n + i,
                (j + 1) * n + i + 1,
            ];
            if !cs.iter().any(|&c| ice_y[c].is_finite()) {
                continue;
            }
            if iv.len() + 4 > u16::MAX as usize {
                continue;
            }
            let base = iv.len() as u16;
            // Bank corners tuck just under the water plane so the ice sheet
            // meets the sloping shore along the terrain line instead of
            // spreading a pale wedge across the bog.
            let mut w_ref = 0.0f32;
            let mut w_n = 0usize;
            for &c in &cs {
                if ice_y[c].is_finite() {
                    w_ref += ice_y[c];
                    w_n += 1;
                }
            }
            w_ref /= w_n.max(1) as f32;
            for &c in &cs {
                let ci = (c % n) as f32;
                let cj = (c / n) as f32;
                let x = x0 + ci * CHUNK_STEP;
                let z = z0 + cj * CHUNK_STEP;
                let y = if ice_y[c].is_finite() {
                    ice_y[c]
                } else {
                    w_ref - 0.025
                };
                iv.push(ice_vert(x, y, z));
            }
            push_tri_up(&mut ii, base, base + 3, base + 1);
            push_tri_up(&mut ii, base, base + 2, base + 3);
        }
    }
    if (tx, tz) == tile_of(LAKE_CX, LAKE_CZ) {
        append_lake_ice(&mut iv, &mut ii);
    }
    let ice = MeshData {
        vertices: iv,
        indices: ii,
    };
    let ice_center = vec3(mid_x, mid_y, mid_z);
    let ice_radius =
        (half * half * 2.0 + ((ymax - ymin) * 0.5 + 4.0) * ((ymax - ymin) * 0.5 + 4.0)).sqrt()
            + 6.0;
    (terrain, ice, ice_center, ice_radius)
}

// ---------------------------------------------------------------------------
// Far mountains
// ---------------------------------------------------------------------------

fn build_mountains(seed_shift: f32) -> MeshData {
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
    MeshData {
        vertices: verts,
        indices: idx,
    }
}

// ---------------------------------------------------------------------------
// Ice sheet
// ---------------------------------------------------------------------------

/// Appends the smooth elliptical sheet of the hub frozen lake to an ice mesh.
fn append_lake_ice(verts: &mut Vec<Vertex>, idx: &mut Vec<u16>) {
    const RINGS: usize = 7;
    const SEGS: usize = 44;
    let base = verts.len() as u16;
    let mk = |x: f32, z: f32| Vertex {
        position: vec3(x, LAKE_Y, z),
        uv: vec2(0.0, 1.0),
        color: col8(vec3(0.1, 0.2, 0.3)),
        normal: vec4(0.0, 1.0, 0.0, 4.0),
    };
    verts.push(mk(LAKE_CX, LAKE_CZ));
    for i in 1..=RINGS {
        let rr = i as f32 / RINGS as f32 * 0.985;
        for k in 0..SEGS {
            let a = k as f32 / SEGS as f32 * TAU;
            let x = LAKE_CX + LAKE_RX * rr * a.cos();
            let z = LAKE_CZ + LAKE_RZ * rr * a.sin();
            verts.push(mk(x, z));
        }
    }
    // center fan (upward winding: center, k+1, k)
    for k in 0..SEGS {
        let k1 = ((k + 1) % SEGS) as u16;
        push_tri_up(idx, base, base + 1 + k1, base + 1 + k as u16);
    }
    for i in 1..RINGS {
        let inner = base + 1 + ((i - 1) * SEGS) as u16;
        let outer = base + 1 + (i * SEGS) as u16;
        for k in 0..SEGS {
            let k1 = ((k + 1) % SEGS) as u16;
            let k = k as u16;
            push_tri_up(idx, inner + k, inner + k1, outer + k1);
            push_tri_up(idx, inner + k, outer + k1, outer + k);
        }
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
    meshes: Vec<MeshData>,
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
        self.meshes.push(MeshData {
            vertices: std::mem::take(&mut self.verts),
            indices: std::mem::take(&mut self.idx),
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

    fn finish(mut self) -> Vec<MeshData> {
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

    // Keep trunks in both LODs so they also appear in lake reflections.
    {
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

fn open_clearing(x: f32, z: f32) -> bool {
    if x * x + z * z < 8.0 * 8.0 {
        return false;
    }
    let cdx = x - crate::scenery::CABIN_X;
    let cdz = z - crate::scenery::CABIN_Z;
    if cdx * cdx + cdz * cdz < 7.2 * 7.2 {
        return false;
    }
    let sdx = x - SPAWN_X;
    let sdz = z - SPAWN_Z;
    if sdx * sdx + sdz * sdz < 7.5 * 7.5 {
        return false;
    }
    // Keep the campfire and its sitting ring free of trees and boulders.
    let cfx = x - crate::firewood::CAMP_X;
    let cfz = z - crate::firewood::CAMP_Z;
    if cfx * cfx + cfz * cfz < 4.8 * 4.8 {
        return false;
    }
    if lake_e(x, z) < 1.20 {
        return false;
    }
    true
}

fn tree_density(x: f32, z: f32) -> f32 {
    if !open_clearing(x, z) {
        return 0.0;
    }
    let dn = fbm2(x * 0.017 + 21.0, z * 0.017 + 7.0, 3, 2.0, 0.5, 71);
    let mut d = smoothstep(-0.26, 0.30, dn) * 0.62 + 0.035;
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
    // Pines thin out in the fens, where birches take over.
    let (fen, _) = fen_sample(x, z);
    if fen > 0.001 {
        d *= 1.0 - 0.88 * smoothstep(0.20, 0.70, fen);
    }
    d
}

/// Birch density: birches grow in clumps across fens (hub and wild).
fn birch_density(x: f32, z: f32) -> f32 {
    if !open_clearing(x, z) {
        return 0.0;
    }
    let (fen, _) = fen_sample(x, z);
    if fen < 0.18 {
        return 0.0;
    }
    if fen_pool_from(fen, x, z) > 0.004 {
        return 0.0; // dry bog only
    }
    let dn = fbm2(x * 0.048 + 3.0, z * 0.048 - 8.0, 2, 2.0, 0.5, 73);
    let clump = smoothstep(-0.18, 0.42, dn);
    smoothstep(0.18, 0.72, fen) * (0.14 + 0.48 * clump)
}

/// True where a fen pool (not merely wet bog) is underfoot.
pub fn on_mire_water(x: f32, z: f32) -> bool {
    let (fen, hub) = fen_sample(x, z);
    if fen < 0.40 {
        return false;
    }
    let pool = fen_pool_from(fen, x, z);
    pool > 0.005 && height(x, z) < fen_water_from(hub, x, z) + 0.04
}

/// Slim tapered twig/limb prism between two points (open ends; the trunk and
/// snow ridge hide them).
fn birch_stick(tb: &mut TreeMesh, a: Vec3, b: Vec3, ra: f32, rb: f32, col: Vec3, sides: usize) {
    let axis = (b - a).normalize_or_zero();
    if axis == Vec3::ZERO {
        return;
    }
    let u = axis
        .cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y })
        .normalize_or_zero();
    let v = axis.cross(u);
    let mut ring_a = Vec::with_capacity(sides);
    let mut ring_b = Vec::with_capacity(sides);
    for k in 0..sides {
        let ang = k as f32 / sides as f32 * TAU;
        let d = u * ang.cos() + v * ang.sin();
        ring_a.push(tb.vert(
            TV {
                p: a + d * ra,
                n: d,
                c: col,
                uv: vec2(0.0, 0.74),
            },
            2.0,
        ));
        ring_b.push(tb.vert(
            TV {
                p: b + d * rb,
                n: d,
                c: col * 1.08,
                uv: vec2(0.0, 0.80),
            },
            2.0,
        ));
    }
    for k in 0..sides {
        let k1 = (k + 1) % sides;
        tb.tri(ring_a[k], ring_a[k1], ring_b[k1]);
        tb.tri(ring_a[k], ring_b[k1], ring_b[k]);
    }
}

/// A soft ridge of snow resting on the inner, rising part of a birch bough.
/// Three cross-sections share vertices; the two slopes give a rounded white
/// spine that reads as snow lining the branch.
#[allow(clippy::too_many_arguments)]
fn birch_snow_ridge(tb: &mut TreeMesh, pts: &[Vec3], widths: &[f32], heights: &[f32], snow_k: f32) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mut base_l = Vec::with_capacity(n);
    let mut base_r = Vec::with_capacity(n);
    let mut top = Vec::with_capacity(n);
    for i in 0..n {
        let along = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).normalize_or_zero();
        let side = along.cross(Vec3::Y).normalize_or_zero();
        let side = if side == Vec3::ZERO { Vec3::X } else { side };
        let w = widths[i];
        let h = heights[i];
        base_l.push(tb.vert(
            TV {
                p: pts[i] - side * w + Vec3::Y * 0.005,
                n: (-side + Vec3::Y).normalize(),
                c: Vec3::splat(0.9),
                uv: vec2(snow_k * 0.94, 0.90),
            },
            1.0,
        ));
        base_r.push(tb.vert(
            TV {
                p: pts[i] + side * w + Vec3::Y * 0.005,
                n: (side + Vec3::Y).normalize(),
                c: Vec3::splat(0.9),
                uv: vec2(snow_k * 0.94, 0.90),
            },
            1.0,
        ));
        top.push(tb.vert(
            TV {
                p: pts[i] + Vec3::Y * h,
                n: Vec3::Y,
                c: Vec3::splat(0.9),
                uv: vec2(snow_k, 0.96),
            },
            1.0,
        ));
    }
    for i in 0..n - 1 {
        // Left slope: base_l -> top -> base_l, and the right slope mirrored.
        tb.tri(base_l[i], top[i], top[i + 1]);
        tb.tri(base_l[i], top[i + 1], base_l[i + 1]);
        tb.tri(top[i], base_r[i], base_r[i + 1]);
        tb.tri(top[i], base_r[i + 1], top[i + 1]);
    }
}

/// A snow-laden downy birch for the fens: a slender white trunk banded with
/// dark lenticels, carrying a loose crown of arching brown boughs. Each bough
/// rises from the trunk in a smooth arc, bends over and droops at the tip. Its
/// inner half is lined with a slim ridge of snow, while fine bare twigs hang
/// from the outer half as a soft brown veil, so the crown reads as airy and
/// feathery rather than as stacked white cones.
fn build_birch(tb: &mut TreeMesh, origin: Vec3, seed: u32, far: bool) {
    let mut rng = Rng::new(seed);
    let height = rng.range(7.0, 11.4);
    let lean_a = rng.range(0.0, TAU);
    let lean = rng.range(0.015, 0.07);
    let lean_vec = vec3(lean_a.cos() * lean, 0.0, lean_a.sin() * lean);
    tb.ensure(1900, 5600);
    let bark_white = srgb(0.92, 0.91, 0.89);
    let bark_dark = srgb(0.21, 0.20, 0.22);
    // Hoarfrost coats the boughs and twigs so the crown reads silver-white
    // against the snowy fen instead of warm autumn brown.
    let twig = srgb(0.50, 0.47, 0.50) * rng.range(0.90, 1.06);
    let twig_deep = twig * 0.72;
    let rime = srgb(0.83, 0.85, 0.92);

    let axis_at = |t: f32| -> Vec3 {
        // Gentle S-curve lean: the trunk bows out more as it rises.
        origin
            + vec3(0.0, -0.35 + (height + 0.35) * t * 0.94, 0.0)
            + lean_vec * (height * t * t * 0.55)
    };

    // Trunk: stacked rings, white bark broken by dark lenticel bands.
    let sides = if far { 4 } else { 6 };
    let rings = if far { 5 } else { 10 };
    let mut prev: Vec<u16> = Vec::with_capacity(sides);
    for r in 0..rings {
        let f = r as f32 / (rings - 1) as f32;
        let c = axis_at(f * 0.94);
        let taper = 1.0 - 0.78 * f.powf(0.9);
        let rad = (0.125 + 0.055 * (height / 9.0)) * taper + 0.012;
        let dark_band = if far {
            r == 1
        } else {
            // Irregular dark bands: old birch bark peels into black scars.
            r == 2 || r == 5 || (r == 7 && rng.f32() < 0.55)
        };
        let col = if dark_band {
            bark_dark
        } else {
            bark_white * rng.range(0.92, 1.04)
        };
        let mut ring = Vec::with_capacity(sides);
        for k in 0..sides {
            let a = k as f32 / sides as f32 * TAU + r as f32 * 0.37;
            let (ca, sa) = (a.cos(), a.sin());
            let nrm = vec3(ca, 0.06, sa).normalize();
            ring.push(tb.vert(
                TV {
                    p: c + vec3(ca * rad, 0.0, sa * rad),
                    n: nrm,
                    c: col * if r == 0 { 0.76 } else { 1.0 },
                    uv: vec2(0.0, 0.84),
                },
                2.0,
            ));
        }
        if r > 0 {
            for k in 0..sides {
                let k1 = (k + 1) % sides;
                tb.tri(prev[k], prev[k1], ring[k1]);
                tb.tri(prev[k], ring[k1], ring[k]);
            }
        }
        prev = ring;
    }

    // Crown: loose whorls of arching, tip-drooping boughs spiralling up the
    // upper trunk. Lower boughs are longest and droop the most; the top
    // narrows into a slender leader.
    let tiers = if far { 5 } else { 9 };
    let snow_k = rng.range(0.83, 0.91);
    let max_len = height * rng.range(0.150, 0.185);
    let crown_base = 0.36;
    let mut ang = rng.f32() * TAU;
    for i in 0..tiers {
        let f = i as f32 / (tiers - 1) as f32;
        let t = crown_base + (0.935 - crown_base) * f;
        let axis = axis_at(t);
        // Envelope: longest around the lower third of the crown, tapering to
        // a narrow leader. Never zero so the top keeps a little tuft.
        let env = (0.42 + 0.58 * smoothstep(0.0, 0.28, f)) * (1.0 - 0.82 * f.powf(1.2));
        for b in 0..2 {
            ang += 2.399_963 + rng.range(-0.35, 0.35);
            let a = if b == 0 {
                ang
            } else {
                ang + std::f32::consts::PI * rng.range(0.85, 1.15)
            };
            let dir = vec3(a.cos(), 0.0, a.sin());
            let side0 = dir.cross(Vec3::Y).normalize_or_zero();
            let side0 = if side0 == Vec3::ZERO { Vec3::X } else { side0 };
            let len = max_len * env * rng.range(0.80, 1.18) + 0.22;
            // Arc shape: `rise` lifts the bough out of the trunk, `sag` bends
            // it over; both shrink/grow so upper boughs stay swept upward.
            let rise = 0.34 + 0.20 * f;
            let sag = (0.50 - 0.44 * f) * rng.range(0.85, 1.15);
            let sway = rng.range(-0.10, 0.10);
            let p0 = axis + dir * 0.03;
            let arc = |u: f32| -> Vec3 {
                p0 + dir * (len * u)
                    + side0 * (sway * len * u * u)
                    + Vec3::Y * (len * (rise * (2.0 * u - u * u) - sag * u * u))
            };

            // Woody bough, following the arc.
            if far {
                birch_stick(tb, arc(0.0), arc(0.5), 0.032, 0.018, twig_deep, 3);
                birch_stick(tb, arc(0.5), arc(1.0), 0.018, 0.007, twig, 3);
            } else {
                let radii = [0.036, 0.026, 0.016, 0.006];
                let us = [0.0, 0.32, 0.64, 1.0];
                for j in 0..3 {
                    let col = twig_deep.lerp(twig, j as f32 / 2.6);
                    birch_stick(
                        tb,
                        arc(us[j]),
                        arc(us[j + 1]),
                        radii[j],
                        radii[j + 1],
                        col,
                        4,
                    );
                }
            }

            // Snow lining the inner, rising part of the bough.
            let w_scale = rng.range(0.85, 1.15);
            let ridge_pts: Vec<Vec3>;
            let ridge_w: Vec<f32>;
            let ridge_h: Vec<f32>;
            if far {
                ridge_pts = vec![arc(0.06) + Vec3::Y * 0.02, arc(0.64) + Vec3::Y * 0.02];
                ridge_w = vec![0.125 * w_scale, 0.050 * w_scale];
                ridge_h = vec![0.09 * w_scale, 0.042 * w_scale];
            } else {
                ridge_pts = vec![
                    arc(0.06) + Vec3::Y * 0.02,
                    arc(0.36) + Vec3::Y * 0.04,
                    arc(0.68) + Vec3::Y * 0.02,
                ];
                ridge_w = vec![0.15 * w_scale, 0.105 * w_scale, 0.052 * w_scale];
                ridge_h = vec![0.11 * w_scale, 0.085 * w_scale, 0.044 * w_scale];
            }
            birch_snow_ridge(tb, &ridge_pts, &ridge_w, &ridge_h, snow_k);

            // Bare drooping twig veil: fine rime-coated strands hanging from
            // the outer half of the bough and past its tip.
            let strands = if far { 1 } else { 3 };
            for k in 0..strands {
                let u = if k == 0 { 1.0 } else { rng.range(0.52, 0.98) };
                let root = arc(u);
                let sw = rng.range(0.030, 0.052);
                let s_off = rng.range(-0.55, 0.55);
                let mut sdir = (side0 * s_off + dir * rng.range(-0.25, 0.30)).normalize_or_zero();
                if sdir == Vec3::ZERO {
                    sdir = side0;
                }
                let strand_tip = root
                    + dir * rng.range(0.08, 0.30)
                    + side0 * rng.range(-0.34, 0.34)
                    + Vec3::Y * (-rng.range(0.34, 0.72) * (0.72 + 0.28 * len));
                let sv = root - sdir * sw;
                let ev = root + sdir * sw;
                let nrm = (ev - sv).cross(strand_tip - sv).normalize_or_zero();
                let col = if k % 2 == 0 {
                    rime
                } else {
                    rime.lerp(twig, 0.35)
                };
                let v0 = tb.vert(
                    TV {
                        p: sv,
                        n: nrm,
                        c: col,
                        uv: vec2(0.02, 0.70),
                    },
                    2.0,
                );
                let v1 = tb.vert(
                    TV {
                        p: ev,
                        n: nrm,
                        c: col,
                        uv: vec2(0.02, 0.70),
                    },
                    2.0,
                );
                let v2 = tb.vert(
                    TV {
                        p: strand_tip,
                        n: nrm,
                        c: col * 0.86,
                        uv: vec2(0.02, 0.60),
                    },
                    2.0,
                );
                tb.tri(v0, v1, v2);
                tb.tri(v0, v2, v1);
            }
        }
    }

    // Slender leader twigs poking above the crown tip.
    let top = axis_at(0.965);
    let leader = if far { 2 } else { 3 };
    for j in 0..leader {
        let a = j as f32 * 2.1 + rng.f32() * 1.4;
        let base = top + vec3(0.0, rng.range(-0.25, 0.05), 0.0);
        let dir = vec3(a.cos(), 0.0, a.sin());
        let tip = base + dir * rng.range(0.30, 0.62) + Vec3::Y * rng.range(0.55, 1.05);
        let side = dir.cross(Vec3::Y).normalize_or_zero() * 0.035;
        let nrm = (dir * 0.3 + Vec3::Y).normalize();
        let v0 = tb.vert(
            TV {
                p: base - side,
                n: nrm,
                c: rime,
                uv: vec2(0.02, 0.72),
            },
            2.0,
        );
        let v1 = tb.vert(
            TV {
                p: base + side,
                n: nrm,
                c: rime,
                uv: vec2(0.02, 0.72),
            },
            2.0,
        );
        let v2 = tb.vert(
            TV {
                p: tip,
                n: nrm,
                c: rime.lerp(twig, 0.55),
                uv: vec2(0.02, 0.62),
            },
            2.0,
        );
        tb.tri(v0, v1, v2);
        tb.tri(v0, v2, v1);
    }
}

/// Spacing of the global tree grid. Cells are anchored to world coordinates so
/// every tile owns exactly the trees whose jittered centres fall inside it.
const TREE_STEP: f32 = 4.8;

fn build_forest_tile(tx: i32, tz: i32, seed: u32) -> (Vec<RegionData>, Vec<Collider>, usize) {
    let x0 = tx as f32 * TILE;
    let z0 = tz as f32 * TILE;
    let x1 = x0 + TILE;
    let z1 = z0 + TILE;
    // 2x2 forest regions per tile (42 m cells).
    let mut buckets: [Vec<(f32, f32, u32, bool)>; 4] =
        [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut colliders = Vec::new();
    let mut count = 0usize;
    let gx0 = (x0 / TREE_STEP).floor() as i32;
    let gx1 = (x1 / TREE_STEP).ceil() as i32;
    let gz0 = (z0 / TREE_STEP).floor() as i32;
    let gz1 = (z1 / TREE_STEP).ceil() as i32;
    for gz in gz0..gz1 {
        for gx in gx0..gx1 {
            let mut rng = Rng::new(tile_seed(gx, gz, seed) ^ 0x51ed_270b);
            let jx = rng.range(0.45, TREE_STEP - 0.45);
            let jz = rng.range(0.45, TREE_STEP - 0.45);
            let pine_roll = rng.f32();
            let birch_roll = rng.f32();
            let tree_seed = rng.next_u32();
            let x = gx as f32 * TREE_STEP + jx;
            let z = gz as f32 * TREE_STEP + jz;
            if x < x0 || x >= x1 || z < z0 || z >= z1 {
                continue;
            }
            let pine = pine_roll < tree_density(x, z);
            let birch = !pine && birch_roll < birch_density(x, z);
            if !pine && !birch {
                continue;
            }
            if on_mire_water(x, z) {
                continue;
            }
            let bx = (((x - x0) / REGION) as i32).clamp(0, 1) as usize;
            let bz = (((z - z0) / REGION) as i32).clamp(0, 1) as usize;
            buckets[bz * 2 + bx].push((x, z, tree_seed, pine));
            count += 1;
            if pine {
                let mut trng = Rng::new(tree_seed);
                let p = tree_params(&mut trng, false);
                let tr = 0.026 * p.height;
                colliders.push(Collider {
                    x,
                    z,
                    r: tr * 1.6 + 0.16,
                });
            } else {
                colliders.push(Collider { x, z, r: 0.34 });
            }
        }
    }

    let half_cell = REGION * 0.5;
    let mut regions = Vec::with_capacity(4);
    for bz in 0..2 {
        for bx in 0..2 {
            let list = &buckets[bz * 2 + bx];
            let cx0 = x0 + bx as f32 * REGION;
            let cz0 = z0 + bz as f32 * REGION;
            let mut ymin = f32::MAX;
            let mut ymax = f32::MIN;
            for &(x, z, _, _) in list {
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
            let mut trees = Vec::with_capacity(list.len());
            for &(x, z, tree_seed, pine) in list {
                let y = height(x, z) - 0.25;
                let n_before = (near_b.meshes.len(), near_b.verts.len());
                let f_before = (far_b.meshes.len(), far_b.verts.len());
                let origin = vec3(x, y, z);
                if pine {
                    build_tree(&mut near_b, origin, tree_seed, false);
                    build_tree(&mut far_b, origin, tree_seed, true);
                } else {
                    build_birch(&mut near_b, origin, tree_seed, false);
                    build_birch(&mut far_b, origin, tree_seed, true);
                }
                let span = |b: &TreeMesh, before: (usize, usize)| {
                    let mesh = b.meshes.len();
                    let start = if mesh == before.0 { before.1 } else { 0 };
                    (mesh, start, b.verts.len())
                };
                trees.push(TreeSpan {
                    x,
                    z,
                    near: span(&near_b, n_before),
                    far: span(&far_b, f_before),
                });
            }
            regions.push(RegionData {
                center: vec3(cx0 + half_cell, cy, cz0 + half_cell),
                radius,
                near: near_b.finish(),
                far: far_b.finish(),
                trees,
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
    let mut mid_map: HashMap<(usize, usize), usize> = HashMap::new();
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

fn build_rocks_tile(tx: i32, tz: i32, seed: u32) -> (MeshData, Vec<Collider>) {
    let x0 = tx as f32 * TILE;
    let z0 = tz as f32 * TILE;
    let x1 = x0 + TILE;
    let z1 = z0 + TILE;
    let (ico_v, ico_f) = icosphere();
    let mut centers: Vec<(f32, f32, f32, u32)> = Vec::new();
    // The nine shore boulders of the hub lake come from the original fixed
    // seed; each tile picks up those whose centre falls inside it.
    let mut lake_rng = Rng::new(seed.wrapping_mul(104729).wrapping_add(5));
    for i in 0..9 {
        let a = (i as f32 / 9.0) * TAU + lake_rng.range(-0.25, 0.25);
        let e = lake_rng.range(1.04, 1.24);
        let x = LAKE_CX + LAKE_RX * e * a.cos();
        let z = LAKE_CZ + LAKE_RZ * e * a.sin();
        let size = lake_rng.range(0.45, 0.95);
        if x >= x0 && x < x1 && z >= z0 && z < z1 {
            centers.push((x, z, size, seed.wrapping_add(i as u32 * 37 + 101)));
        }
    }
    // Scattered forest boulders, deterministic per tile.
    let mut rng = Rng::new(tile_seed(tx, tz, seed) ^ 0x00b0_d1e5);
    for _ in 0..7 {
        let x = rng.range(x0 + 2.0, x1 - 2.0);
        let z = rng.range(z0 + 2.0, z1 - 2.0);
        let size = rng.range(0.45, 1.25);
        let rseed = rng.next_u32();
        if lake_e(x, z) < 1.25 || fen_amount(x, z) > 0.2 || on_mire_water(x, z) {
            continue;
        }
        if !open_clearing(x, z) || tree_density(x, z) <= 0.22 {
            continue;
        }
        centers.push((x, z, size, rseed));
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
            colliders.push(Collider {
                x: cx,
                z: cz,
                r: size + 0.18,
            });
        }
    }
    (
        MeshData {
            vertices: verts,
            indices: idx,
        },
        colliders,
    )
}

fn bounds_of(m: &MeshData) -> (Vec3, f32) {
    if m.vertices.is_empty() {
        return (Vec3::ZERO, 0.0);
    }
    let mut mn = vec3(f32::MAX, f32::MAX, f32::MAX);
    let mut mx = vec3(f32::MIN, f32::MIN, f32::MIN);
    for v in &m.vertices {
        mn = mn.min(v.position);
        mx = mx.max(v.position);
    }
    ((mn + mx) * 0.5, (mx - mn).length() * 0.5 + 0.5)
}

/// Build one whole world tile from the seed and tile coordinates alone. Runs on
/// a worker thread.
pub fn build_tile(tx: i32, tz: i32, seed: u32) -> TileData {
    let (terrain, ice, ice_center, ice_radius) = build_terrain_tile(tx, tz, seed);
    let (regions, mut colliders, tree_count) = build_forest_tile(tx, tz, seed);
    let (rocks, rock_cols) = build_rocks_tile(tx, tz, seed);
    colliders.extend(rock_cols);
    let mut decor_mesh = rocks.into_mesh();
    crate::scenery::append_undergrowth(&mut decor_mesh, tx, tz, seed);
    let decor = MeshData {
        vertices: std::mem::take(&mut decor_mesh.vertices),
        indices: std::mem::take(&mut decor_mesh.indices),
    };
    let (decor_center, decor_radius) = bounds_of(&decor);
    TileData {
        terrain,
        regions,
        decor,
        decor_center,
        decor_radius,
        ice,
        ice_center,
        ice_radius,
        colliders,
        tree_count,
    }
}

// ---------------------------------------------------------------------------
// Streaming world
// ---------------------------------------------------------------------------

/// Tiles built around the player's tile: the view shows `VIEW_TILES`, the
/// workers keep a one-tile ready ring beyond it and built tiles are kept in
/// memory out to `KEEP_TILES` so walking back and forth never rebuilds.
const PREFETCH_TILES: i32 = 4;
const KEEP_TILES: i32 = 4;

struct TileJob {
    epoch: u64,
    tx: i32,
    tz: i32,
    seed: u32,
}

struct TileDone {
    epoch: u64,
    tx: i32,
    tz: i32,
    data: TileData,
}

#[inline]
fn cheb(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Tile worker bound to the world epoch it was spawned for: jobs tagged with
/// any other epoch are stale and skipped. Each world owns its workers, so
/// building a new world (regen, or parallel test worlds) can never strand an
/// older world's queue waiting for a reply.
fn spawn_worker(epoch: u64, job_rx: Arc<Mutex<Receiver<TileJob>>>, done_tx: Sender<TileDone>) {
    let _ = std::thread::Builder::new()
        .name("frostfall-tile".to_owned())
        .spawn(move || {
            // Background tile builders must never starve the render thread:
            // drop below normal priority so the frame loop preempts them the
            // moment it wakes up.
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                };
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            loop {
                let job = {
                    let guard = match job_rx.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    match guard.recv() {
                        Ok(j) => j,
                        Err(_) => break,
                    }
                };
                if job.epoch != epoch {
                    continue;
                }
                let data = build_tile(job.tx, job.tz, job.seed);
                if done_tx
                    .send(TileDone {
                        epoch: job.epoch,
                        tx: job.tx,
                        tz: job.tz,
                        data,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
}

pub struct World {
    pub tiles: HashMap<(i32, i32), TileData>,
    pub center: (i32, i32),
    /// Colliders of every tile within two tiles of the player, so the player
    /// only ever tests nearby trees, boulders and the cabin.
    pub colliders: Vec<Collider>,
    pub spawn: Vec3,
    pub seed: u32,
    pub mountains: MeshData,
    pub tree_count: usize,
    pub built_tiles: usize,
    job_tx: Sender<TileJob>,
    done_rx: Receiver<TileDone>,
    pending: HashSet<(i32, i32)>,
    epoch: u64,
    harvested: HashSet<(u32, u32)>,
}

fn hide_tree(region: &mut RegionData, tree: TreeSpan) {
    let root = vec3(tree.x, ground_height(tree.x, tree.z) - 2.0, tree.z);
    for (meshes, (mesh, start, end)) in [(&mut region.near, tree.near), (&mut region.far, tree.far)]
    {
        if let Some(data) = meshes.get_mut(mesh) {
            for vertex in &mut data.vertices[start..end] {
                vertex.position = root;
            }
        }
    }
}

impl World {
    pub fn nearby_trees(&self, p: Vec3) -> Vec<Vec2> {
        let mut trees = Vec::new();
        for tile in self.tiles.values() {
            for region in &tile.regions {
                if region.center.distance(p) > region.radius + 5.0 {
                    continue;
                }
                for t in &region.trees {
                    let key = (t.x.to_bits(), t.z.to_bits());
                    if !self.harvested.contains(&key)
                        && vec2(t.x - p.x, t.z - p.z).length_squared() < 16.0
                    {
                        trees.push(vec2(t.x, t.z));
                    }
                }
            }
        }
        trees
    }

    pub fn harvest_tree(&mut self, p: Vec2) -> Option<(i32, i32)> {
        let key = (p.x.to_bits(), p.y.to_bits());
        if self.harvested.contains(&key) {
            return None;
        }
        for (&tile_key, tile) in &mut self.tiles {
            for region in &mut tile.regions {
                if let Some(tree) = region
                    .trees
                    .iter()
                    .copied()
                    .find(|t| t.x == p.x && t.z == p.y)
                {
                    hide_tree(region, tree);
                    tile.colliders
                        .retain(|c| (c.x.to_bits(), c.z.to_bits()) != key);
                    self.colliders
                        .retain(|c| (c.x.to_bits(), c.z.to_bits()) != key);
                    self.harvested.insert(key);
                    return Some(tile_key);
                }
            }
        }
        None
    }

    pub fn harvested_near(&self, p: Vec3, radius: f32) -> Vec<Vec2> {
        self.harvested
            .iter()
            .filter_map(|&(x, z)| {
                let q = vec2(f32::from_bits(x), f32::from_bits(z));
                (q.distance_squared(vec2(p.x, p.z)) < radius * radius).then_some(q)
            })
            .collect()
    }

    pub fn build(seed: u32) -> World {
        set_world_seed(seed);
        let (job_tx, job_rx) = channel::<TileJob>();
        let (done_tx, done_rx) = channel::<TileDone>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let epoch = EPOCH.fetch_add(1, Relaxed) + 1;
        let workers = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 4))
            .unwrap_or(2);
        for _ in 0..workers {
            spawn_worker(epoch, Arc::clone(&job_rx), done_tx.clone());
        }
        drop(done_tx);
        let spawn = vec3(SPAWN_X, ground_height(SPAWN_X, SPAWN_Z) + 1.70, SPAWN_Z);
        let center = tile_of(SPAWN_X, SPAWN_Z);
        let mountains = build_mountains(seed_shift(seed) * 0.18);
        let mut w = World {
            tiles: HashMap::new(),
            center,
            colliders: Vec::new(),
            spawn,
            seed,
            mountains,
            tree_count: 0,
            built_tiles: 0,
            job_tx,
            done_rx,
            pending: HashSet::new(),
            harvested: HashSet::new(),
            epoch,
        };
        w.request_around(center, PREFETCH_TILES);
        w.settle();
        w
    }

    fn request_around(&mut self, center: (i32, i32), radius: i32) {
        let mut want: Vec<(i32, i32, i32)> = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let k = (center.0 + dx, center.1 + dz);
                if self.tiles.contains_key(&k) || self.pending.contains(&k) {
                    continue;
                }
                want.push((dx * dx + dz * dz, k.0, k.1));
            }
        }
        want.sort_unstable();
        for (_, tx, tz) in want {
            if self
                .job_tx
                .send(TileJob {
                    epoch: self.epoch,
                    tx,
                    tz,
                    seed: self.seed,
                })
                .is_ok()
            {
                self.pending.insert((tx, tz));
            }
        }
    }

    fn ingest(&mut self, done: TileDone) -> bool {
        if done.epoch != self.epoch {
            return false;
        }
        let key = (done.tx, done.tz);
        self.pending.remove(&key);
        let dist = cheb(key, self.center);
        if dist > KEEP_TILES {
            return false;
        }
        let visible = dist <= VIEW_TILES;
        self.built_tiles += 1;
        self.tree_count += done.data.tree_count;
        let mut data = done.data;
        for region in &mut data.regions {
            for tree in region.trees.clone() {
                if self
                    .harvested
                    .contains(&(tree.x.to_bits(), tree.z.to_bits()))
                {
                    hide_tree(region, tree);
                }
            }
        }
        data.colliders
            .retain(|c| !self.harvested.contains(&(c.x.to_bits(), c.z.to_bits())));
        self.tiles.insert(key, data);
        visible
    }

    fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Ok(done) = self.done_rx.try_recv() {
            changed |= self.ingest(done);
        }
        changed
    }

    fn missing_within(&self, center: (i32, i32), radius: i32) -> bool {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if !self.tiles.contains_key(&(center.0 + dx, center.1 + dz)) {
                    return true;
                }
            }
        }
        false
    }

    fn block_until(&mut self, center: (i32, i32), radius: i32) {
        while self.missing_within(center, radius) {
            if self.pending.is_empty() {
                self.request_around(center, radius.max(PREFETCH_TILES));
                if self.pending.is_empty() {
                    break;
                }
            }
            match self.done_rx.recv() {
                Ok(done) => {
                    self.ingest(done);
                }
                Err(_) => break,
            }
        }
        self.rebuild_colliders();
    }

    /// Block until every tile within `VIEW_TILES` of the current centre has
    /// arrived (used after spawning and after teleports / regens).
    pub fn settle(&mut self) {
        let c = self.center;
        self.block_until(c, VIEW_TILES);
    }

    fn rebuild_colliders(&mut self) {
        self.colliders.clear();
        for dx in [-1.5f32, 0.0, 1.5] {
            self.colliders.push(Collider {
                x: crate::scenery::CABIN_X + dx,
                z: crate::scenery::CABIN_Z,
                r: 2.0,
            });
        }
        // The campfire ring: stops at the stones rather than walking through
        // the flames (interaction range still reaches over the ring).
        self.colliders.push(Collider {
            x: crate::firewood::CAMP_X,
            z: crate::firewood::CAMP_Z,
            r: 1.02,
        });
        let c = self.center;
        for dz in -2..=2 {
            for dx in -2..=2 {
                if let Some(t) = self.tiles.get(&(c.0 + dx, c.1 + dz)) {
                    self.colliders.extend_from_slice(&t.colliders);
                }
            }
        }
    }

    /// True when `key` is within the drawn view radius of the current centre.
    pub fn in_view(&self, key: (i32, i32)) -> bool {
        cheb(key, self.center) <= VIEW_TILES
    }

    /// Jump the streamed world to a new location (e.g. `--pose`): evict tiles
    /// far from the new centre, queue its rings and wait until the visible
    /// view is complete so the next frame has ground underfoot and horizon.
    pub fn teleport(&mut self, x: f32, z: f32) {
        let c = tile_of(x, z);
        if c == self.center && !self.missing_within(c, VIEW_TILES) {
            return;
        }
        self.center = c;
        self.tiles.retain(|k, _| cheb(*k, c) <= KEEP_TILES);
        self.request_around(c, PREFETCH_TILES);
        self.block_until(c, VIEW_TILES);
    }

    /// Per-frame streaming tick: ingest finished tiles, queue new rings when the
    /// player's tile changes and evict tiles left far behind. Returns true when
    /// the set of tiles inside the view radius may have changed.
    pub fn update(&mut self, center: (i32, i32)) -> bool {
        let mut changed = self.drain();
        if center != self.center {
            self.center = center;
            self.request_around(center, PREFETCH_TILES);
            self.tiles.retain(|k, _| cheb(*k, center) <= KEEP_TILES);
            // A teleport (e.g. --pose) may land where nothing has been built
            // yet: block for the nearest ring so there is ground underfoot.
            if self.missing_within(center, 1) {
                self.block_until(center, 1);
            }
            self.rebuild_colliders();
            changed = true;
        }
        changed
    }
}

/// Directional shadow matrix for an arbitrary light direction (the sun by
/// day, the moon at night), snapping the focus to shadow-map texels so the
/// map can be cached while the player walks.
pub fn light_view_proj_from(focus: Vec3, half: f32, shadow_size: f32, sun: Vec3) -> Mat4 {
    let sun = sun.normalize();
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

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u32 = 20_261_230;

    fn assert_mesh_valid(m: &MeshData) {
        assert!(!m.vertices.is_empty());
        assert!(!m.indices.is_empty());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        assert!(m.vertices.iter().all(|v| {
            v.position.is_finite()
                && v.normal.is_finite()
                && v.uv.x.is_finite()
                && v.uv.y.is_finite()
        }));
    }

    fn same_mesh(a: &MeshData, b: &MeshData) -> bool {
        a.indices == b.indices
            && a.vertices.len() == b.vertices.len()
            && a.vertices.iter().zip(&b.vertices).all(|(p, q)| {
                p.position == q.position
                    && p.uv == q.uv
                    && p.color == q.color
                    && p.normal == q.normal
            })
    }

    #[test]
    fn tiles_build_deterministically() {
        set_world_seed(SEED);
        // A pure snowfield tile, the spawn tile by the lake, and the hub fen.
        for key in [(0, 0), (-1, -1), (0, -2)] {
            let a = build_tile(key.0, key.1, SEED);
            let b = build_tile(key.0, key.1, SEED);
            assert_eq!(a.tree_count, b.tree_count);
            assert!(a.tree_count > 0, "tile {key:?} has no trees");
            assert_eq!(a.regions.len(), b.regions.len());
            assert!(!a.regions.is_empty());
            assert_eq!(a.colliders.len(), b.colliders.len());
            assert_eq!(a.terrain.len(), 1);
            assert!(same_mesh(&a.terrain[0].0, &b.terrain[0].0));
            assert!(same_mesh(&a.decor, &b.decor));
            assert!(same_mesh(&a.ice, &b.ice));
            assert_mesh_valid(&a.terrain[0].0);
            if !a.decor.vertices.is_empty() {
                assert_mesh_valid(&a.decor);
            }
            if !a.ice.vertices.is_empty() {
                assert_mesh_valid(&a.ice);
            }
            for (ra, rb) in a.regions.iter().zip(&b.regions) {
                assert_eq!(ra.center, rb.center);
                assert_eq!(ra.near.len(), rb.near.len());
                assert_eq!(ra.far.len(), rb.far.len());
                for (near, far) in ra.near.iter().zip(&ra.far) {
                    assert_mesh_valid(near);
                    assert_mesh_valid(far);
                }
                for (ma, mb) in ra.near.iter().zip(&rb.near) {
                    assert!(same_mesh(ma, mb));
                }
                for (ma, mb) in ra.far.iter().zip(&rb.far) {
                    assert!(same_mesh(ma, mb));
                }
            }
        }
    }

    #[test]
    fn frostfen_hub_has_bog_pools_and_ice() {
        set_world_seed(SEED);
        // The hub mire sits north of the cabin; the lake meadow stays clear.
        assert!(fen_amount(FEN_CX, FEN_CZ) > 0.8);
        assert!(fen_amount(FEN_CX, -160.0) > 0.8);
        assert!(fen_amount(SPAWN_X, SPAWN_Z) < 0.01);
        assert!(fen_amount(LAKE_CX, LAKE_CZ) < 0.01);

        // Pool ice: submerged fen ground, walkable as ice at the water table.
        let mut ice_pts = 0;
        let mut x = -20.0f32;
        while x <= 60.0 {
            let mut z = -190.0f32;
            while z <= -90.0 {
                if on_ice(x, z) {
                    ice_pts += 1;
                    let (_fen, hub) = fen_sample(x, z);
                    let water = fen_water_from(hub, x, z);
                    assert!(height(x, z) < water - 0.02);
                    assert!((ground_height(x, z) - water).abs() < 1e-4);
                }
                z += 2.0;
            }
            x += 2.0;
        }
        assert!(ice_pts > 40, "only {ice_pts} pool ice samples in the hub");

        // The hub tile carries pool ice in its streamed mesh and bog weight in
        // its terrain vertex uv.x.
        let tile = build_tile(0, -2, SEED);
        assert!(!tile.ice.indices.is_empty());
        assert!(tile.ice_radius > 0.0);
        let ground = &tile.terrain[0].0;
        let bog = ground.vertices.iter().filter(|v| v.uv.x > 0.7).count();
        assert!(
            bog > ground.vertices.len() / 5,
            "bog verts {bog} of {}",
            ground.vertices.len()
        );
        let snowy = ground
            .vertices
            .iter()
            .find(|v| v.uv.x < 0.05)
            .expect("snow vertex");
        let boggy = ground
            .vertices
            .iter()
            .find(|v| v.uv.x > 0.95)
            .expect("bog vertex");
        assert!(boggy.color[2] < snowy.color[2]);
    }

    #[test]
    fn streamed_world_covers_view_and_evicts_far_tiles() {
        let mut w = World::build(SEED);
        let c0 = tile_of(SPAWN_X, SPAWN_Z);
        assert_eq!(w.center, c0);
        for dz in -VIEW_TILES..=VIEW_TILES {
            for dx in -VIEW_TILES..=VIEW_TILES {
                assert!(w.tiles.contains_key(&(c0.0 + dx, c0.1 + dz)));
            }
        }
        let keep_side = ((2 * KEEP_TILES + 1) * (2 * KEEP_TILES + 1)) as usize;
        assert!(w.tiles.len() <= keep_side);
        assert!(w.built_tiles >= 49);
        assert!(!w.colliders.is_empty());
        assert!((w.spawn.y - ground_height(SPAWN_X, SPAWN_Z) - 1.70).abs() < 1e-4);

        // Jump far away: the view follows and the old valley tiles are evicted.
        let (gx, gz) = (600.0f32, 600.0f32);
        let c1 = tile_of(gx, gz);
        w.teleport(gx, gz);
        assert_eq!(w.center, c1);
        for dz in -VIEW_TILES..=VIEW_TILES {
            for dx in -VIEW_TILES..=VIEW_TILES {
                assert!(w.tiles.contains_key(&(c1.0 + dx, c1.1 + dz)));
            }
        }
        assert!(!w.tiles.contains_key(&c0));
        assert!(w.tiles.len() <= keep_side);
        assert!(w.tiles.keys().all(|k| cheb(*k, c1) <= KEEP_TILES));
        assert!(!w.colliders.is_empty());

        // A frame tick inside the same tile changes nothing; stepping into the
        // next tile brings the view along and keeps the near ring loaded.
        assert!(!w.update(c1));
        let c2 = (c1.0 + 1, c1.1);
        assert!(w.update(c2));
        assert_eq!(w.center, c2);
        assert!(!w.missing_within(c2, 1));
        assert!(w.tiles.keys().all(|k| cheb(*k, c2) <= KEEP_TILES));
        w.settle();
        assert!(w.tiles.keys().all(|k| cheb(*k, c2) <= KEEP_TILES));
    }

    #[test]
    fn campfire_clearing_collider_and_tree_harvest() {
        let mut w = World::build(SEED);
        // The campfire ring has its own collider and nothing spawns inside
        // the cleared ring around it.
        assert!(
            w.colliders
                .iter()
                .any(|c| { c.x == crate::firewood::CAMP_X && c.z == crate::firewood::CAMP_Z })
        );
        for tile in w.tiles.values() {
            for region in &tile.regions {
                for t in &region.trees {
                    let dx = t.x - crate::firewood::CAMP_X;
                    let dz = t.z - crate::firewood::CAMP_Z;
                    assert!(
                        dx * dx + dz * dz >= 4.8 * 4.8,
                        "tree inside the camp clearing at ({}, {})",
                        t.x,
                        t.z
                    );
                }
            }
        }
        // Chopping a tree hides it, drops its collider and leaves a stump; a
        // second chop at the same spot is a no-op.
        let center = w.center;
        let mut found = None;
        'ring: for dz in -2..=2 {
            for dx in -2..=2 {
                let key = (center.0 + dx, center.1 + dz);
                if let Some(tile) = w.tiles.get(&key) {
                    for region in &tile.regions {
                        if let Some(t) = region.trees.first() {
                            found = Some((key, vec2(t.x, t.z)));
                            break 'ring;
                        }
                    }
                }
            }
        }
        let (tile_key, tree) = found.expect("a tree in the collider ring");
        let probe = vec3(tree.x, ground_height(tree.x, tree.y) + 1.7, tree.y);
        assert!(w.nearby_trees(probe).contains(&tree));
        let has_tree_collider = |cols: &[Collider]| {
            cols.iter()
                .any(|c| c.x.to_bits() == tree.x.to_bits() && c.z.to_bits() == tree.y.to_bits())
        };
        assert!(has_tree_collider(&w.colliders));
        assert!(has_tree_collider(&w.tiles[&tile_key].colliders));
        let col_before = w.colliders.len();
        let tile_before = w.tiles[&tile_key].colliders.len();
        let key = w.harvest_tree(tree).expect("harvest returns the tile");
        assert_eq!(key, tile_key);
        assert!(w.tiles.contains_key(&key));
        assert!(w.harvest_tree(tree).is_none());
        assert!(!w.nearby_trees(probe).contains(&tree));
        assert!(w.harvested_near(probe, 100.0).contains(&tree));
        assert_eq!(w.colliders.len(), col_before - 1);
        assert_eq!(w.tiles[&key].colliders.len(), tile_before - 1);
        assert!(!has_tree_collider(&w.colliders));
        assert!(!has_tree_collider(&w.tiles[&key].colliders));
    }
}
