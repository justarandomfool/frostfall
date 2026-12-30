# FROSTFALL

[![Rust](https://img.shields.io/badge/Rust-2024%20edition-orange?logo=rust)](https://www.rust-lang.org/)
[![macroquad](https://img.shields.io/badge/engine-macroquad%200.4-blue)](https://macroquad.rs/)
[![Assets](https://img.shields.io/badge/assets-0%20files%20(pure%20code)-brightgreen)](#why-pure-code)
[![Size](https://img.shields.io/badge/exe%20size-1.08%20MB-informational)](https://github.com/justarandomfool/frostfall/releases/latest)
[![Download](https://img.shields.io/badge/zip%20size-543%20KB-success)](https://github.com/justarandomfool/frostfall/releases/latest)
[![Made with AI](https://img.shields.io/badge/made%20with-AI-8A2BE2)](#credits--transparency)
[![Release](https://img.shields.io/github/v/release/justarandomfool/frostfall?label=latest)](https://github.com/justarandomfool/frostfall/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078D6?logo=windows)](https://github.com/justarandomfool/frostfall/releases/latest)

A first-person winter walk through a procedurally generated snow forest: a frozen
lake, tall snow-laden pines, jagged mountain peaks, low-lying volumetric valley
fog, soft blue shadows, a low golden sun, drifting crystal snow and quiet,
fully synthesised sound.

Built in Rust with [macroquad](https://macroquad.rs). **Every** thing you see and
hear — terrain, lake, mountains, trees, rocks, sky, snowflakes, shaders, and all
audio — is generated in pure code at start-up. **There are zero asset files** in
the repository or the release binary.

> **Made with AI:** This game was built using AI coding assistants, directed,
> playtested, and iterated on interactively for visuals, sound, and performance.

---

## Why pure code?

No `.png` textures, no `.obj`/`.glb` models, no `.wav`/`.ogg` audio files, and no
external shader files exist anywhere in this repo. Everything is computed from a
single deterministic seed (`20261230` by default — press `R` in-game for a new
forest, or pass `--seed <N>`):

- **1.08 MB standalone Windows executable** (`1,132,032` bytes, statically linked CRT via `+crt-static`) — **543.4 KB** zipped (`556,437` bytes)
- **Zero external asset folder** — download `frostfall.exe` and double-click
- **Fast cold start** — the entire world builds in ~0.3 s and synthesises 15 WAV buffers in memory

## Highlights

- **Layered snowy pines** — 10-sided smooth-shaded bough whorls with drooping,
  jagged rims, curved snow caps, dark green needle hems, and closed undersides.
- **Volumetric valley fog** — raymarched low-lying mist hugging the lake and
  clearing, lit by warm sun shafts through the shadow map.
- **Dynamic 4096×4096 soft shadows** — texel-snapped packed-depth shadow map with
  12-tap Vogel-disk PCF rotated per pixel.
- **Jagged mountain horizon** — polar ridged-fractal peak ring framing the sunset
  over a mountain pass.
- **5,000 crystal snowflakes** — camera-wrapped particles drawn crisp after fog
  and post-processing, catching warm light near the sun.
- **Procedural audio** — seamless wind loop plus randomised crunchy snow and
  crisp ice footsteps synthesised in memory at 44.1 kHz.
- **Native 1920×1080 HiDPI** — crisp full-HD rendering with `high_dpi: true`
  (toggle fullscreen anytime with `F11`).

---

## Changelog

### `v0.2.0` — Current release
- **Layered snowy pines:** reworked into 10-sided smooth-shaded bough whorls (5–7 tiers near, 8-sided 4 tiers far) with curved snow caps, jagged drooping rims, dark green needle hems, closed watertight undersides, and zero dotted seams.
- **Softer nearby shadows:** upgraded from 2048×2048 (3×3 PCF) to a **4096×4096** packed-depth shadow map with 12-tap Vogel-disk PCF rotated per pixel.
- **Volumetric valley fog:** added a two-fifths-resolution raymarched mist pass hugging the lake and clearing with warm sun shafts through the shadow map.
- **Better mountains & snowfall:** taller jagged multi-peak silhouettes and **5,000** crystal snowflakes drawn crisp after fog/post.
- **Native 1920×1080 HiDPI:** default window changed to `1920×1080` with `high_dpi: true` (crisp native pixels instead of DPI-scaled `1280×720`) plus `--fullscreen`.
- **Size:** `1.08 MB` (`1,132,032` bytes) standalone exe / `543.4 KB` (`556,437` bytes) zipped.

### `v0.1.0` — First playable release *(removed during privacy scrub)*
- Procedural snow valley, frozen lake, mountains, boulders, and clustered pine forest generated from a single seed with zero asset files.
- Flat-shaded 4-sided pine tiers, 2048×2048 3×3 PCF shadows, analytic height fog, 1,500 soft snow particles, and procedural wind/snow/ice audio.
- Standalone static-CRT Windows executable (`~1.1 MB`, `1,107,456` bytes), 1280×720 default window.
- *Removed from GitHub Releases and git history because the original build and README embedded local file paths.*

---

## Download

Grab the ready-to-play build from the [Releases page](https://github.com/justarandomfool/frostfall/releases/latest):

- **`frostfall.exe`** - single self-contained Windows 10/11 x64 file (**1.08 MB** / `1,132,032` bytes).
  No installer, no asset files, no VC++ redistributable needed.
- **`frostfall-v0.2.0-windows-x64.zip`** - the same exe plus this README (**543.4 KB** / `556,437` bytes).
- **`frostfall-linux-x86_64.tar.gz`** *(Linux — Ubuntu, Fedora, CachyOS/Arch, etc.)* - native x86_64 binary built against Ubuntu's glibc for broad distro compatibility. Extract and run `./frostfall` (uses X11/XWayland, OpenGL, and ALSA/PipeWire; on Wayland desktops, XWayland works out of the box).

Unzip (or just download the exe), double-click, click the window once to capture
the mouse, and walk.

## Building from source

To build and run from source:

```powershell
# Windows
git clone https://github.com/justarandomfool/frostfall.git
cd frostfall
cargo run --release
```

```bash
# Linux — Ubuntu / Debian
sudo apt install libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev pkg-config

# Linux — Fedora
sudo dnf install libX11-devel libXi-devel mesa-libGL-devel alsa-lib-devel pkgconf-pkg-config

# Linux — CachyOS / Arch
sudo pacman -S libx11 libxi mesa alsa-lib pkgconf

git clone https://github.com/justarandomfool/frostfall.git
cd frostfall
cargo run --release
```

The compiled executable lands at `target\release\frostfall.exe`.

The release binary is about **1.1 MB** and statically links the C runtime
(`.cargo/config.toml` sets `+crt-static`), so it is a single standalone file.

> **Laptop with two GPUs?** On hybrid laptops Windows may start the game on the
> integrated GPU. This project was benchmarked on the NVIDIA GeForce MX330 after
> setting `frostfall.exe` to **High performance** in
> *Settings > System > Display > Graphics*. The game prints the OpenGL renderer
> it is using to stderr at start-up. If you rebuild/copy the exe somewhere else,
> add that new path to the same Windows graphics setting.

### Controls

| Input | Action |
| --- | --- |
| `W A S D` / arrow keys | Walk |
| Mouse | Look around |
| `Shift` | Stride (faster walk) |
| `M` | Mute / unmute sound |
| `Esc` | Pause and release the mouse; click to continue |
| `F3` | Toggle FPS counter |
| `F11` | Toggle fullscreen |
| `R` | Grow a new forest (new seed) |

Walk down the open meadow from the clearing to reach the frozen lake. Footsteps
change from crunchy snow to crisp ice once you step onto it.

---

## Benchmark (60 fps target)

Measured on the target laptop:

- **CPU:** 11th Gen Intel Core i3-1115G4 (2 cores / 4 threads)
- **GPU:** NVIDIA GeForce MX330, 2 GB (OpenGL renderer: `NVIDIA GeForce MX330/PCIe/SSE2`)
- **OS:** Windows 11
- **Resolution:** Native HiDPI 1920 x 1080 default (`high_dpi: true`; 1920 x 1050 windowed on a 1080p display at 150% DPI scaling, 1920 x 1080 in fullscreen with `F11` / `--fullscreen`)
- **Build:** `cargo build --release` (opt-level 3, fat LTO, panic abort, stripped)

| Scenario | Resolution | Avg FPS | 1% low FPS | Median frame | 99th pct frame | Frames >= 33 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Forest walk + sound (8 s, fullscreen) | 1920 x 1080 | **55.7** | 49 | 17.89 ms | 20.21 ms | 0 |
| On the frozen lake, 360-degree panorama (6 s, fullscreen) - **worst view** | 1920 x 1080 | **50.6** | 46 | 19.78 ms | 21.68 ms | 1 |
| Forest walk + sound (6 s, windowed) | 1920 x 1050 | **55.7** | 47 | 17.92 ms | 21.29 ms | 0 |
| Spawn 360-degree panorama (6 s, scaled 1280 x 701) | 1280 x 701 | **74.5** | 61 | 13.44 ms | 16.38 ms | 0 |
| Lake 360-degree panorama (6 s, scaled 1280 x 701) | 1280 x 701 | **71.6** | 60 | 13.97 ms | 16.75 ms | 0 |

The MX330 renders native **1920 x 1080** at ~56 fps walking (~51 fps worst-case
lake spin) and holds well above 60 fps at 1280 x 701. Faster GPUs lock to 60 fps
at 1080p easily.

Reproduce with `bench.ps1` (or run `target\release\frostfall.exe` with the flags
shown below):

```powershell
powershell -ExecutionPolicy Bypass -File .\bench.ps1

# or individually:
.\target\release\frostfall.exe --bench 12 --sound
.\target\release\frostfall.exe --bench 10 --vsync
.\target\release\frostfall.exe --bench 11.5 --pose "-3,-22,0,1" --spin
.\target\release\frostfall.exe --bench 11.5 --pose "-22,-42,0,0" --spin
```

`--bench` disables vsync and prints avg / p50 / p95 / p99 / max, ~1% low,
slow-frame counts and the OpenGL renderer name; `--vsync` keeps display pacing
on so you can see the real 60 fps lock.

---

## What is in the world

- **Terrain** - a 336 m square rolling snow valley (2 m grid, 4 x 4 chunks) with
  analytic normals, baked vertex ambient occlusion in the concave dips, and
  wind-shaped albedo variation. A bowl is carved out for the frozen lake.
- **Mountains** - a polar mesh ring reaching 2.7 km with ridged fractal peaks,
  rock faces on steep or low slopes, snow on gentler ground, and a saddle toward
  the sun so the low light hangs over a pass.
- **Frozen lake** - an irregular ellipse of snow-dusted ice with procedural
  cracks, Fresnel sky reflection, warm sun glints and snow drifts around the
  shore. It sits below the bank and is fully walkable; your footsteps become ice
  steps on the ice sheet.
- **Pines** - around 870-890 trees per seed, placed with clustered fractal
  density. Near LOD trees use 10-sided smooth-shaded bough whorls (5-7 tiers by
  height) with curved snow caps, jagged drooping rims, dark green needle hems,
  closed watertight undersides, and a 6-sided trunk. Far LOD trees use 8-sided
  4-tier whorls. Trees are merged into 16 regional meshes and switched by camera
  distance. Trunks collide with the player.
- **Boulders** - noise-displaced icospheres with snow on their upward faces,
  scattered through the forest and along the lakeshore.
- **Lighting** - low warm sun, cool sky/ground ambient, wrap lighting,
  snow and ice sparkle, soft 12-tap Vogel-disk PCF shadows from a 4096 x 4096
  packed-depth shadow map that follows the player and snaps to texels, plus
  low-lying volumetric valley fog with warm sun shafts.
- **Sky** - deep blue zenith, rose/lavender horizon fading to amber at the sun,
  sun disc and halo, slow procedural cirrus.
- **Snow** - 5000 camera-wrapped flakes simulated on the CPU as camera-facing
  soft crystal particles drawn after fog/post that catch warm light toward the
  sun.
- **Post** - compact FXAA-style edge blend, cool-shadow / warm-highlight split
  tone, a touch of contrast and saturation, vignette and fine grain after ACES
  tone mapping.
- **Sound** - generated and uploaded as in-memory WAV at startup, quiet by
  default:
  - a 10 second seamless wind loop built from filtered noise bands with slow
    gusts and a faint howl,
  - 8 crunchy snow footsteps (band-swept noise, compacted-snow grains, low
    thump, tiny squeaks),
  - 6 ice footsteps (glassy ticks, inharmonic pings and a short scrape).
  Each step picks a random variant and slightly random volume. `M` fades the
  sound off/on (wind is silenced and footsteps skipped while muted). If no audio
  device is available the game runs silently.

### Rendering pipeline

1. **Shadow pass** - scene geometry into a 4096 x 4096 RGBA8 render target,
   packing depth into four bytes with a white clear.
2. **Scene pass** - sky sphere (depth test off) and opaque world are drawn into
   an offscreen scene target with its own depth buffer, encoding ray distance in
   alpha.
3. **Volumetric fog pass** - two-fifths-resolution raymarch through the valley
   mist layer with shadow-map lookups for sun shafts.
4. **Post pass** - fullscreen triangle pair composites the fog buffer with a
   tent filter, applies final grading to the backbuffer, then renders falling
   snowflakes and the 2D HUD on top.

### Command line (development / benchmarks)

```
frostfall.exe [options]

--shot <file.png>        render a few frames, save a screenshot and exit
--frames <N>             frames to simulate before the screenshot (default 24)
--pose x,z,yaw_deg,pitch_deg   place the camera (used by --shot and --bench)
--seed <N>               world seed (default 20261230)
--time <seconds>         offset for procedural animation time
--size <WxH>             request a window size
--fullscreen             start in fullscreen mode
--novsync                disable vsync in normal play
--nohud                  hide the HUD
--bench <seconds>        walk benchmark; disables vsync unless --vsync is given
--spin                   with --bench and --pose: hold position and turn 360+
--vsync                  keep vsync on during --bench
--sound                  start the sound bank and footsteps during --bench
```

Examples:

```powershell
.\target\release\frostfall.exe --shot hero.png --frames 10
.\target\release\frostfall.exe --shot lake.png --pose "-4,-24,-28,-4"
.\target\release\frostfall.exe --bench 11.5 --pose "-22,-42,0,0" --spin
```

Set `FF_DEBUG=1` to print peak/RMS/loop-seam statistics for the synthesised audio.

---

## Project layout

```
.cargo/config.toml  static C runtime for a standalone release exe
Cargo.toml        macroquad (audio feature), windows-sys (mouse recentring), release profile
bench.ps1         release build + the four benchmark runs
src/main.rs       window config, CLI, renderer, player, movement, HUD, main loop
src/world.rs      terrain, lake, mountains, trees/LOD, rocks, collisions, spawn
src/shaders.rs    all GLSL (world, shadow, sky, snow, fog, post) embedded as Rust strings
src/snow.rs       falling-snow particle system
src/audio.rs      WAV synthesis and playback (wind, snow steps, ice steps)
src/noise.rs      CPU value/fractal/ridged noise and a small deterministic RNG
```

The only runtime dependencies are the Rust standard library and the crates
listed in `Cargo.toml`. `Cargo.lock` is committed for reproducible builds.

---

## Credits & transparency

- **Made with AI:** Built collaboratively with AI coding assistants (code
  generation, procedural shaders, audio synthesis, and benchmarking), guided by
  human direction, visual feedback, and playtesting.
- **No external assets:** 100% of the geometry, shaders, textures, and audio are
  generated by code in this repository at runtime.
- **Engine:** [macroquad](https://macroquad.rs) (`0.4.16`) on Rust (2024 edition).

## License

Licensed under the [MIT License](LICENSE) — open source, free to use, modify,
and share, and provided **"as is" without warranty or liability**.
