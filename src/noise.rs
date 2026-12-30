//! Deterministic procedural noise and a tiny RNG. Everything in the world is
//! derived from these functions and a seed.

pub const TAU: f32 = std::f32::consts::TAU;
pub const PI: f32 = std::f32::consts::PI;

#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Hash of a 2D integer lattice point, uniform in [0, 1).
#[inline]
pub fn hash2(ix: i32, iz: i32, seed: u32) -> f32 {
    let h = hash_u32(
        (ix as u32).wrapping_mul(0x27d4_eb2d)
            ^ (iz as u32).wrapping_mul(0x1656_67b1)
            ^ seed.wrapping_mul(0x9e37_79b9),
    );
    (h & 0x00ff_ffff) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
pub fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Smooth value noise in [-1, 1].
pub fn value_noise2(x: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor();
    let iz = z.floor();
    let fx = x - ix;
    let fz = z - iz;
    let ix = ix as i32;
    let iz = iz as i32;
    let u = fade(fx);
    let v = fade(fz);
    let a = hash2(ix, iz, seed);
    let b = hash2(ix + 1, iz, seed);
    let c = hash2(ix, iz + 1, seed);
    let d = hash2(ix + 1, iz + 1, seed);
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    (top + (bot - top) * v) * 2.0 - 1.0
}

/// Fractal brownian motion of value noise, roughly in [-1, 1].
pub fn fbm2(x: f32, z: f32, octaves: u32, lacunarity: f32, gain: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut px = x;
    let mut pz = z;
    for o in 0..octaves {
        sum += amp * value_noise2(px, pz, seed.wrapping_add(o * 131));
        norm += amp;
        let nx = px * lacunarity + 13.7;
        let nz = pz * lacunarity - 7.3;
        px = nx;
        pz = nz;
        amp *= gain;
    }
    sum / norm
}

/// Ridged multifractal noise in [0, 1]; sharp crests, good for mountains.
pub fn ridged2(x: f32, z: f32, octaves: u32, lacunarity: f32, gain: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut px = x;
    let mut pz = z;
    for o in 0..octaves {
        let n = value_noise2(px, pz, seed.wrapping_add(o * 197));
        let r = 1.0 - n.abs();
        let r = r * r;
        sum += amp * r;
        norm += amp;
        // rotate a little between octaves to hide the lattice
        let nx = px * lacunarity * 0.80 - pz * lacunarity * 0.60 + 5.1;
        let nz = px * lacunarity * 0.60 + pz * lacunarity * 0.80 - 3.7;
        px = nx;
        pz = nz;
        amp *= gain;
    }
    sum / norm
}

#[inline]
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn wrap_angle(a: f32) -> f32 {
    let mut x = a;
    while x > PI {
        x -= TAU;
    }
    while x < -PI {
        x += TAU;
    }
    x
}

/// Small deterministic xorshift RNG.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(hash_u32(seed ^ 0xa511_e9b3).max(1))
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    #[inline]
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    #[inline]
    pub fn usize(&mut self, n: usize) -> usize {
        (self.next_u32() as usize) % n
    }
}
