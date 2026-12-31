//! Every sound in FROSTFALL is synthesised in code at start-up and handed to
//! the audio device as in-memory WAV data: no audio files on disk.
//!
//! - a soft, seamlessly looping winter wind bed
//! - a handful of crunchy snow footsteps
//! - a handful of crisp boot-on-ice footsteps for the frozen lake

use macroquad::audio::{
    PlaySoundParams, Sound, load_sound_from_bytes, play_sound, set_sound_volume,
};

use crate::noise::Rng;

const SR: u32 = 44_100;
const TAU: f32 = std::f32::consts::TAU;

// ---------------------------------------------------------------------------
// WAV encoding
// ---------------------------------------------------------------------------

fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SR.to_le_bytes());
    out.extend_from_slice(&(SR * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Mix a set of samples down so that the loudest peak sits at `peak`.
fn normalize(samples: &mut [f32], peak: f32) {
    let mut p = 1.0e-6f32;
    for &s in samples.iter() {
        p = p.max(s.abs());
    }
    let g = peak / p;
    for s in samples.iter_mut() {
        *s *= g;
    }
}

/// Chamberlin state-variable filter: returns (low, band, high).
struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    fn new() -> Self {
        Svf {
            low: 0.0,
            band: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, fc: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * (fc / SR as f32).clamp(0.001, 0.45)).sin();
        self.low += f * self.band;
        let high = x - self.low - q * self.band;
        self.band += f * high;
        (self.low, self.band, high)
    }
}

// ---------------------------------------------------------------------------
// Wind bed
// ---------------------------------------------------------------------------

/// A 10 second seamless wind loop. The last second is equal-power crossfaded
/// into the head so the wrap-around is inaudible.
fn make_wind() -> Vec<f32> {
    let n = (SR as f32 * 10.0) as usize;
    let fade = (SR as f32 * 1.2) as usize;
    let total = n + fade;
    let mut rng = Rng::new(0x5eed_a11e);
    let mut low = Svf::new();
    let mut mid = Svf::new();
    let mut air = Svf::new();
    let mut howl = Svf::new();
    let mut buf = Vec::with_capacity(total);
    let two_pi = TAU;
    for i in 0..total {
        let t = i as f32 / n as f32 * two_pi; // periodic over the loop length
        let noise = rng.range(-1.0, 1.0);

        // Slow gust shape: two breathing cycles per loop with a little lilt.
        let gust = 0.60 + 0.26 * (t * 2.0 + 0.4).sin() + 0.10 * (t * 3.0 - 1.1).sin();
        let gust2 = 0.55 + 0.30 * (t * 3.0 + 1.3).sin() + 0.12 * (t * 5.0 + 0.2).sin();

        let fc_low = 118.0 + 42.0 * (t * 1.0 + 0.6).sin() + 18.0 * (t * 2.0 + 2.1).sin();
        let (lo, _, _) = low.process(noise, fc_low, 0.9);

        let fc_mid = 420.0 + 150.0 * (t * 2.0 + 1.1).sin() + 55.0 * (t * 5.0 + 0.3).sin();
        let (_, md, _) = mid.process(noise, fc_mid, 1.45);

        let fc_air = 1750.0 + 520.0 * (t * 4.0 + 2.0).sin() + 180.0 * (t * 7.0 + 0.7).sin();
        let (_, ar, _) = air.process(noise, fc_air, 1.9);

        let fc_howl = 640.0 + 240.0 * (t * 3.0 + 0.9).sin();
        let (_, hw, _) = howl.process(noise, fc_howl, 0.32); // narrow, whistly
        let howl_env = (0.5 + 0.5 * (t * 3.0 - 0.8).sin()).powi(4) * 0.9 + 0.10;

        let s = lo * 0.95 * gust
            + md * 0.46 * gust2
            + ar * 0.105 * (0.45 + 0.55 * gust)
            + hw * 0.040 * howl_env;
        buf.push(s * (0.72 + 0.28 * gust));
    }

    let mut out = vec![0.0f32; n];
    for i in 0..fade {
        let a = i as f32 / fade as f32;
        // equal-power crossfade of the loop head with the extra tail material
        out[i] = buf[i] * a.sqrt() + buf[n + i] * (1.0 - a).sqrt();
    }
    out[fade..].copy_from_slice(&buf[fade..n]);
    normalize(&mut out, 0.42);
    out
}

// ---------------------------------------------------------------------------
// Footsteps
// ---------------------------------------------------------------------------

#[inline]
fn smooth_bump(x: f32) -> f32 {
    // compact bell in [-1, 1]
    if x <= -1.0 || x >= 1.0 {
        0.0
    } else {
        (1.0 - x * x).powi(2)
    }
}

/// Soft, crunchy boot-on-snow step: a low scrunch with crackly micro-grains.
fn make_snow_step(seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let dur = rng.range(0.33, 0.42);
    let n = (dur * SR as f32) as usize;
    let mut out = vec![0.0f32; n];

    // Grains of compacted snow (time, half-width, amplitude).
    let grains_count = 4 + rng.usize(6);
    let mut grains: Vec<(f32, f32, f32)> = Vec::with_capacity(grains_count + 1);
    // initial heel contact
    grains.push((0.012, 0.020, 0.95));
    let mut t = 0.040 + rng.range(0.0, 0.020);
    for _ in 0..grains_count {
        grains.push((t, rng.range(0.009, 0.024), rng.range(0.32, 0.80)));
        t += rng.range(0.022, 0.050);
        if t > dur - 0.06 {
            break;
        }
    }

    let mut bp = Svf::new();
    let mut lp = Svf::new();
    let mut hp = Svf::new();
    let slip = rng.range(0.92, 1.10);
    let thump_hz = rng.range(58.0, 78.0);

    for (i, sample) in out.iter_mut().enumerate() {
        let ts = i as f32 / SR as f32;
        let noise = rng.range(-1.0, 1.0);
        // Crunch body: bandpass sweeping down as the foot compacts the snow.
        let fc = (1250.0 * slip + 1350.0 * (-ts * 11.0).exp() + 150.0 * (ts * 34.0).sin()) * 0.85;
        let (_, band, _) = bp.process(noise, fc, 1.35);
        let (lowp, _, _) = lp.process(noise, 380.0 * slip + 160.0 * (-ts * 9.0).exp(), 1.1);
        let (_, _, high) = hp.process(noise, 2600.0, 0.8);

        let mut env = 0.0f32;
        let mut env_hi = 0.0f32;
        for &(gt, gw, ga) in &grains {
            let x = (ts - gt) / gw;
            let b = smooth_bump(x);
            env += b * ga;
            env_hi += b * ga * ga;
        }
        env = env.min(1.35);
        env_hi = env_hi.min(1.2);
        // abrupt little squeaks of cold snow
        let squeak_gate = if (ts * 46.0 + slip * 3.0).sin() > 0.55 {
            1.0
        } else {
            0.0
        };
        let squeak = high * env_hi * squeak_gate * 0.085;

        let thump = (TAU * thump_hz * ts).sin() * (-ts * 42.0).exp() * 0.38;
        // gentle release at the very start and end
        let edge = (ts / 0.002).clamp(0.0, 1.0) * ((dur - ts) / 0.035).clamp(0.0, 1.0);
        *sample = (band * env * 0.92 + lowp * env * 0.58 + squeak + thump) * edge;
    }
    normalize(&mut out, 0.50);
    out
}

/// Crisp boot-on-ice step: glassy tick, short ringing chime and a faint scrape.
fn make_ice_step(seed: u32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let dur = rng.range(0.22, 0.30);
    let n = (dur * SR as f32) as usize;
    let mut out = vec![0.0f32; n];

    let click_fc = rng.range(2300.0, 3200.0);
    let ping_count = 3usize;
    let mut pings: [(f32, f32, f32, f32); 3] = [(0.0, 0.0, 0.0, 0.0); 3]; // freq, amp, decay, start
    for p in pings.iter_mut().take(ping_count) {
        p.0 = rng.range(1750.0, 4600.0);
        p.1 = rng.range(0.16, 0.38);
        p.2 = rng.range(26.0, 52.0);
        p.3 = rng.range(0.0, 0.012);
    }
    let scrape_fc1 = rng.range(2600.0, 3600.0);
    let scrape_fc2 = rng.range(1300.0, 1900.0);
    let scrape_len = rng.range(0.07, 0.12);

    let mut hp = Svf::new();
    let mut sc1 = Svf::new();
    let mut sc2 = Svf::new();
    let thunk_hz = rng.range(95.0, 130.0);

    for (i, sample) in out.iter_mut().enumerate() {
        let ts = i as f32 / SR as f32;
        let noise = rng.range(-1.0, 1.0);
        let (_, _, click) = hp.process(noise, click_fc, 0.55);
        let click_env = (ts / 0.0008).clamp(0.0, 1.0) * (-ts * 150.0).exp();
        let mut s = click * click_env * 0.55;

        for &(freq, amp, decay, start) in pings.iter() {
            let lt = ts - start;
            if lt > 0.0 {
                let e = (lt / 0.0015).clamp(0.0, 1.0) * (-lt * decay).exp();
                // a slightly inharmonic pair gives the ring a glassy, icy edge
                s += (TAU * freq * lt).sin() * e * amp * 0.55;
                s += (TAU * freq * 1.47 * lt + 0.4).sin() * e * e * amp * 0.22;
            }
        }

        // scrape: a short, airy, sliding boot edge
        let se = if ts < scrape_len {
            (ts / 0.012).clamp(0.0, 1.0) * ((scrape_len - ts) / scrape_len).powf(1.6)
        } else {
            0.0
        };
        let (_, n1, _) = sc1.process(noise, scrape_fc1, 1.2);
        let (_, n2, _) = sc2.process(noise, scrape_fc2, 0.9);
        let flutter = 0.75 + 0.25 * (ts * 190.0 + seed as f32).sin();
        s += (n1 * 0.26 + n2 * 0.20) * se * flutter;

        let thunk = (TAU * thunk_hz * ts).sin() * (-ts * 55.0).exp() * 0.22;
        s += thunk;
        let edge = ((dur - ts) / 0.02).clamp(0.0, 1.0);
        *sample = s * edge;
    }
    normalize(&mut out, 0.46);
    out
}

// ---------------------------------------------------------------------------
// Bank / playback
// ---------------------------------------------------------------------------

const WIND_VOLUME: f32 = 0.50;

/// Debug helper: prints peak / RMS / loop seam so the synthesis can be checked
/// without an audio device attached.
fn report_stats(name: &str, pcm: &[f32], looped: bool) {
    let n = pcm.len().max(1);
    let rms = (pcm.iter().map(|s| s * s).sum::<f32>() / n as f32).sqrt();
    let peak = pcm.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
    if looped {
        // sample-to-sample jump across the wrap point, compared with the
        // largest local jump just after it, to confirm the loop has no click
        let w = 16.min(pcm.len() / 4);
        let seam = (pcm[pcm.len() - 1] - pcm[0]).abs();
        let typical = pcm[..w]
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0.0f32, f32::max);
        eprintln!(
            "[audio] {name}: {:.2}s peak={peak:.3} rms={rms:.3} wrap_jump={seam:.4} (local max {typical:.4})",
            pcm.len() as f32 / SR as f32
        );
    } else {
        eprintln!(
            "[audio] {name}: {:.2}s peak={peak:.3} rms={rms:.3}",
            pcm.len() as f32 / SR as f32
        );
    }
}

pub struct AudioBank {
    wind: Sound,
    snow: Vec<Sound>,
    ice: Vec<Sound>,
    pub muted: bool,
    rng: Rng,
}

impl AudioBank {
    /// Synthesise and upload all sounds. Returns None when the audio device or
    /// decoder is unavailable, in which case the game simply runs silent.
    pub async fn load(start_wind: bool) -> Option<AudioBank> {
        let debug = std::env::var_os("FF_DEBUG").is_some();
        let wind_pcm = make_wind();
        if debug {
            report_stats("wind", &wind_pcm, true);
        }
        let wind_bytes = wav_bytes(&wind_pcm);
        drop(wind_pcm);
        let wind = match load_sound_from_bytes(&wind_bytes).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[frostfall] audio disabled (wind): {e:?}");
                return None;
            }
        };
        let mut snow = Vec::new();
        for k in 0..8u32 {
            let pcm = make_snow_step(0x5100 + k * 7919);
            if debug {
                report_stats(&format!("snow{k}"), &pcm, false);
            }
            let bytes = wav_bytes(&pcm);
            match load_sound_from_bytes(&bytes).await {
                Ok(s) => snow.push(s),
                Err(e) => {
                    eprintln!("[frostfall] audio disabled (snow): {e:?}");
                    return None;
                }
            }
        }
        let mut ice = Vec::new();
        for k in 0..6u32 {
            let pcm = make_ice_step(0x1ce0 + k * 6151);
            if debug {
                report_stats(&format!("ice{k}"), &pcm, false);
            }
            let bytes = wav_bytes(&pcm);
            match load_sound_from_bytes(&bytes).await {
                Ok(s) => ice.push(s),
                Err(e) => {
                    eprintln!("[frostfall] audio disabled (ice): {e:?}");
                    return None;
                }
            }
        }
        let bank = AudioBank {
            wind,
            snow,
            ice,
            muted: false,
            rng: Rng::new(0xa0d10),
        };
        if start_wind {
            play_sound(
                &bank.wind,
                PlaySoundParams {
                    looped: true,
                    volume: WIND_VOLUME,
                },
            );
        }
        eprintln!(
            "[frostfall] audio ready: {} procedural sounds ({} snow steps, {} ice steps, wind loop)",
            1 + bank.snow.len() + bank.ice.len(),
            bank.snow.len(),
            bank.ice.len()
        );
        Some(bank)
    }

    /// Flip the mute state; returns the new state (true = muted).
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        set_sound_volume(&self.wind, if self.muted { 0.0 } else { WIND_VOLUME });
        self.muted
    }

    pub fn footstep(&mut self, on_ice: bool) {
        if self.muted {
            return;
        }
        let r = self.rng.f32();
        let (set, jitter) = if on_ice {
            (&self.ice, 0.78f32)
        } else {
            (&self.snow, 0.82f32)
        };
        let idx = (self.rng.next_u32() as usize) % set.len();
        let vol = (0.62 + 0.38 * r) * jitter * 0.86;
        play_sound(
            &set[idx],
            PlaySoundParams {
                looped: false,
                volume: vol,
            },
        );
    }
}
