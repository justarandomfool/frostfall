# FROSTFALL

[![Rust](https://img.shields.io/badge/Rust-2024%20edition-orange?logo=rust)](https://www.rust-lang.org/)
[![macroquad](https://img.shields.io/badge/engine-macroquad%200.4-blue)](https://macroquad.rs/)
[![Assets](https://img.shields.io/badge/runtime%20assets-0%20files%20(pure%20code)-brightgreen)](#why-pure-code)
[![Size](https://img.shields.io/badge/exe%20size-1.34%20MB-informational)](https://github.com/justarandomfool/frostfall/releases/latest)
[![Download](https://img.shields.io/badge/zip%20size-~676%20KB-success)](https://github.com/justarandomfool/frostfall/releases/latest)
[![Made with AI](https://img.shields.io/badge/made%20with-AI-8A2BE2)](#credits--transparency)
[![Release](https://img.shields.io/github/v/release/justarandomfool/frostfall?label=latest)](https://github.com/justarandomfool/frostfall/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20x64%20%7C%20Linux%20ARM64-0078D6?logo=windows)](https://github.com/justarandomfool/frostfall/releases/latest)

A first-person winter firewood hunt through a procedurally generated snow forest
that never ends: a frozen lake, tall snow-laden pines, the Frostfen — a frozen
birch mire of wind-scoured snow, ice-locked pools and hoarfrost birches north of
the cabin — jagged alpine peaks, low-lying volumetric valley fog, soft blue
shadows, a low golden sun, drifting crystal snow, quiet fully synthesised sound,
a campfire to keep burning, and a moonlit aurora night a keypress away.

Built in Rust with [macroquad](https://macroquad.rs). **Every** thing you see and
hear — terrain, lake, mountains, trees, rocks, sky, snowflakes, shaders, the
window icon, and all audio — is generated in pure code at start-up. **There are
no runtime asset files** in the repository or the release binary; optional
settings live in a plain-text `frostfall.cfg` beside the executable.

> **Made with AI:** This game was built using AI coding assistants, directed,
> playtested, and iterated on interactively for visuals, sound, and performance.

---

## Why pure code?

No `.png` textures, no `.obj`/`.glb` models, no `.wav`/`.ogg` audio files, and no
external shader files exist anywhere in this repo. Everything is computed from a
single deterministic seed (`20261230` by default — press `R` in-game for a new
forest, or pass `--seed <N>`):

- **~1.34 MB standalone Windows executable** (statically linked CRT via `+crt-static`)
- **Zero external asset folder** — download `frostfall.exe` and double-click
- **Fast cold start** — the opening vista (61 streamed tiles, ~5,800 trees) builds in ~0.5 s on the target laptop; the rest of the endless world streams in while you walk
- **Settings outside the binary** — the game only writes a small `frostfall.cfg` beside the exe on first interactive run; `--shot` and `--bench` never write anything

The only non-code files are desktop-integration metadata for Linux application
menus (`packaging/linux/`: a `.desktop` launcher, an SVG icon, and an install
script). They are not read by the game.

## Highlights

- **Alpine mountain skyline** — art-directed ridges with snow-capped summits,
  hanging spurs, domain-warped crags, snow-filled gullies and a warm sunlit pass
  over the sunset.
- **Layered snowy pines** — 10-sided smooth-shaded bough whorls with drooping,
  jagged rims, curved snow caps, dark green needle hems, and closed undersides.
- **Volumetric valley fog** — raymarched low-lying mist hugging the lake and
  clearing, lit by warm sun shafts through the shadow map.
- **Cached 2048×2048 soft shadows** — texel-snapped packed-depth shadow map with
  a 12-tap Vogel-disk PCF rotated per pixel, re-rendered only once you have
  walked a few metres from where it was last captured.
- **A place to walk to** — a snow-roofed log cabin across the lake with lit
  windows and drifting chimney smoke, footprints trailing behind you (fresh
  dark earth in the snow that slowly fills back in with slush and snow),
  visible breath in the cold air, and birds wheeling over the clearing.
- **Firewood hunt and campfire** — gather bundled wood from snow-capped piles on
  the snow, or hold `E` beside a tree to chop it down for three logs and leave a
  stump behind. Carry them to the stone-ringed campfire near spawn and hold `E`
  to feed it: each log burns for 20 seconds and the fire grows from embers to a
  bright, flickering blaze that warms the snow around it — a gentle glow by day
  and the heart of the clearing at night. The HUD tracks carried wood, the
  12-log delivery goal, campfire distance and burn status.
- **Roaming night wildlife** — a pair of deer and two hares wander looping
  routes around the meadow, lakeshore and cabin after dark, with animated
  walking legs, pale flank markings and hopping hares.
- **Frostfen** — a frozen birch mire north of the cabin: wind-scoured snow and
  pale frost-rimed bog pockets around ice-locked pools, snow-capped tussocks,
  frosted sedge, and rime-coated reeds and cattails pushing through the ice,
  with some 75 hoarfrost birches (white banded trunks, arching snow-lined
  boughs and silvered twig veils) instead of pines.
- **An endless world** — 84 m tiles are generated on background threads and
  streamed around you (a 7×7-tile view with a prefetch ring), so you can keep
  walking past the mountain ring into rolling forest, wild fens and procedural
  ranges forever. The opening valley is unchanged from v0.4.1.
- **Night mode** — press `N` for an instant switch to a moonlit winter night:
  a full moon, aurora ribbons, stars, moon-cast shadows, blue-lit snow, glowing
  lake and pool ice, and night-tinted snowfall. The day look is untouched.
- **Optional `frostfall.cfg`** — a commented settings file beside the exe with
  `unlocked_fps` and `night_mode`, overridable from the command line. Missing
  or malformed entries fall back to built-in defaults with a console note.
- **Living forest and ice** — pines sway gently in the wind while their shadows
  stay anchored to the cached shadow map, frosted grass, shrubs and a scattering
  of fallen logs break up the snow, and the trees, boulders, undergrowth, cabin
  and lit campfire all reflect in the lake ice.
- **5,000 crystal snowflakes** — camera-wrapped particles drawn crisp after fog
  and post-processing, occluded by trees, terrain and rocks (so flakes never show
  through geometry) and catching warm light near the sun.
- **Procedural audio** — seamless wind loop plus randomised crunchy snow and
  crisp ice footsteps synthesised in memory at 44.1 kHz.
- **Both Full-HD orientations** — native 1920×1080 landscape and 1080×1920
  portrait at real physical pixels (`high_dpi: true`), with an adaptive FOV and
  a HUD that rescales and reflows for tall or narrow windows.
- **Native desktop feel** — Windows builds carry a procedurally drawn window and
  taskbar icon and hide the stray console when launched from Explorer; Linux
  builds ship with an application-menu entry, icon and one-command user install
  (plus a `.deb` package and an ARM64 build).

---

## Changelog

### `v0.5.2` — Current release

- **Firewood hunt:** bundled wood piles sit on the snow across the valley, with
  one laid just ahead of spawn. Press `E` to collect a pile; hold `E` facing a
  tree to chop it down for three logs — the tree disappears, its collider goes
  with it, and a stump remains for the rest of the world's life. The HUD shows
  carried wood, delivered total and the 12-unit goal.
- **Campfire:** a stone-ringed campfire with charred logs sits in a cleared
  glade beside the spawn meadow. Hold `E` there to add your carried wood: every
  unit burns for 20 seconds, up to 12 units set the power scale, and an
  exhausted fire relights as soon as wood is added. The flame is a cluster of
  slim three-segment tongues grading from deep-orange roots to pale gold tips,
  with glowing embers, drifting sparks and a flickering warm light that pools on
  the snow (subtle by day, the main light source at night) and reflects in the
  lake. The fire ring has its own collider, so you stop at the stones.
- **Frostfen in winter white:** the mire is snowbound instead of autumnal — cool
  frost and pale ice-crust ground colours, brighter rime pockets in the shader,
  hoarfrost silver-grey birch twigs with fuller snow ridges, frosted sedge,
  rime-capped cattails and snow-capped moss tussocks. The pool ice is unchanged.
- **Dirt footprints:** tracks now read as trodden earth — fresh prints are warm
  dark dirt, fade through packed blue-grey slush and blend back into the snow
  over about 90 seconds instead of appearing as pale snow blobs.
- **Roaming night wildlife:** deer walk elliptical routes with animated legs,
  pale throat patches and flank markings; hares hop, with haunches, noses and
  cream inner ears.
- **Richer ice reflections:** the reflection pass now also draws full tree
  trunks, tile undergrowth and rock decor, the cabin and the lit campfire.
- **Fewer fallen logs:** snowfield log undergrowth is cut to about a fifth of
  before, leaving a light scattering instead of a field of logs.
- **Plumbing and tests:** tile workers are bound to their own world's epoch (a
  new world never waits on stale workers), campfire and firewood state reset on
  `R`, and unit tests cover the collect → deposit → chop loop, campfire
  clearance, tree harvesting, collider removal and scenery geometry validity.

### `v0.5.1`
- Closed the cabin roof and gables, adding rafters, snow rolls and icicles.
- Added soft bloom, warm cabin lighting, richer night skies and procedural night wildlife.
- Full-resolution rendering is now the default. Sustained frame rates below 58 FPS reduce the 3D render scale gradually, and sustained rates above 72 FPS restore it. The HUD stays sharp.
- Corrected undefined shader operations for more consistent rendering across drivers.

### `v0.5.0`
- **New biome — Frostfen:** a frozen birch mire north of the cabin. A low bowl of
  wind-scoured frost and exposed peat around ice-locked pools (with snow drifts,
  cracks and reeds), frosted sedge tussocks and cattails, and ~75 downy birches
  replacing the pines. Bog ground is blended and shaded per pixel; pool ice joins
  the existing lake ice pass.
- **Endless world:** the handcrafted valley (spawn, lake, cabin, mountain ring)
  keeps its layout, but the terrain is now a grid of 84 m tiles built on worker
  threads and streamed around the player: 7×7 tiles in view, a prefetch ring
  beyond it, up to 9×9 kept in memory. Walking away from the valley reveals
  rolling snowy forest, wild fens with their own pools and birches, and, past
  the ring, endless procedural mountain ranges.
- **Night mode:** press `N` in game (or start with `--night`) to toggle a
  moonlit night: full moon, aurora ribbons, stars, cool blue snow and fog,
  moon-cast shadows, glowing ice reflections, and a night grade. The golden day
  look is byte-for-byte the v0.4.1 palette.
- **Optional config file:** `frostfall.cfg` beside the executable (never
  embedded, so the exe grows only with the new features). Keys:
  `unlocked_fps` (default `true`) and `night_mode` (default `false`); comments,
  BOM, `yes/no/1/0/on/off` spellings and friendly notes for unknown keys or bad
  values. A commented template is written on first interactive run only.
- **Command line:** `--config <path>`, `--noconfig`, `--night`, `--day` (flags
  override the config file); `--pose` accepts an optional fifth `lift` value
  for survey shots; `--shot` / `--bench` never write a config template.
- **Smoother streaming:** tile workers run below normal priority, GPU tile
  uploads and evictions are budgeted to at most one tile each per frame, and
  the shadow map refreshes only when a new tile enters the view. On the MX330,
  20 s scripted walk/sprints from spawn to Frostfen cross six tile boundaries
  at ~114–120 fps average, with the slowest frame around 24 ms (none above
  33 ms).
- **New geometry:** redesigned snow-laden birch (banded white trunk, arching
  boughs, snow ridges, hanging twig strands), plus unit tests covering config
  parsing/loading, tile build determinism, Frostfen pools/ice and world
  streaming.

### `v0.4.1`
- Replaced the sky dome with full-screen view rays so the sky always covers the
  viewport, including at the edges on Linux/Mesa drivers.
- FPS is unlocked by default. Use `--vsync` to synchronize to your display.
- Replaced reversed-edge `smoothstep` calls in several shaders with portable
  equivalents (GLSL ES 1.00 leaves `edge0 >= edge1` undefined).

### `v0.4.0`
- Immutable GPU buffers for static world geometry, cached 2048-square shadows and 80% scene rendering with native-resolution HUD.
- Added a woodland cabin, footprints, birds, breath, chimney smoke, undergrowth, logs, foliage motion and tree reflections on ice.

### `v0.3.0`
- **New mountain skyline:** replaced the polar noise cones with a hand-tuned
  ridge skeleton — a near massif, a distant range and snow-plastered spurs and
  gullies, warped with crags and snow-filled couloirs — for a recognisable
  alpine silhouette from every direction.
- **Snow occlusion:** flakes now read the scene's encoded distance and are
  discarded behind trees, terrain, rocks and the lake instead of showing through.
- **Column-shaped trees fixed:** removed a double-counted ground height in the
  pine generator, so every tree is grounded correctly.
- **`R` now re-rolls the valley hills** as well as the forest (new hill seed per
  press; the lake and mountain range stay put so you keep your bearings).
- **Native desktop packaging:** Windows icon (drawn in code) + console
  auto-hide when double-clicked; Linux `.desktop` launcher, SVG icon,
  `install.sh`, `.deb`, `.rpm`, Arch/CachyOS `.pkg.tar.zst` and **Flatpak**
  (`.flatpak` bundle) packages, plus an **ARM64** Linux build.
- **1080×1920 portrait support:** `--size` now sets a real physical-pixel
  window, FOV widens in portrait so the view is not cropped to a telephoto
  slice, and the HUD scales with the window and stacks its hints when narrow.
- **Sound toast timing:** mute/unmute toast now fades in from the end of its
  window instead of starting abruptly.
- **Linux mouse-look:** verified the raw X11 mouse path (cursor grab + XInput2
  `XI_RawMotion` deltas) in the non-Windows cursor module.

### `v0.2.0`
- **Layered snowy pines:** reworked into 10-sided smooth-shaded bough whorls (5–7 tiers near, 8-sided 4 tiers far) with curved snow caps, jagged drooping rims, dark green needle hems, closed watertight undersides, and zero dotted seams.
- **Softer nearby shadows:** upgraded from 2048×2048 (3×3 PCF) to a **4096×4096** packed-depth shadow map with 12-tap Vogel-disk PCF rotated per pixel.
- **Volumetric valley fog:** added a two-fifths-resolution raymarched mist pass hugging the lake and clearing with warm sun shafts through the shadow map.
- **Better mountains & snowfall:** taller jagged multi-peak silhouettes and **5,000** crystal snowflakes drawn crisp after fog/post.
- **Native 1920×1080 HiDPI:** default window changed to `1920×1080` with `high_dpi: true` plus `--fullscreen`.
- **Linux support:** X11/XWayland x86_64 build with raw mouse-look and a CI tarball.

### `v0.1.0` — First playable release *(removed during privacy scrub)*
- Procedural snow valley, frozen lake, mountains, boulders, and clustered pine forest generated from a single seed with zero asset files.
- Flat-shaded 4-sided pine tiers, 2048×2048 3×3 PCF shadows, analytic height fog, 1,500 soft snow particles, and procedural wind/snow/ice audio.
- Standalone static-CRT Windows executable (`~1.1 MB`, `1,107,456` bytes), 1280×720 default window.
- *Removed from GitHub Releases and git history because the original build and README embedded local file paths.*

---

## System requirements

These are estimated hardware targets for v0.5.2. Actual performance depends on
GPU drivers, resolution and scene complexity.

| | Minimum | Recommended |
| --- | --- | --- |
| OS | Windows 10/11 64-bit or Linux x86_64/ARM64 | Windows 11 64-bit or 64-bit Linux |
| CPU | Intel Core i3-1115G4 or similar | Intel Core i5 or AMD Ryzen 5 or better |
| GPU | Intel UHD integrated graphics or similar, with OpenGL support | NVIDIA GeForce MX330 2 GB or better |
| RAM | 4 GB | 8 GB |
| Storage | 10 MB free for the standalone game | 10 MB free, plus runtime space if using Flatpak |
| Display | 1280×720 | 1920×1080 |

The minimum target is 720p. On the MX330, v0.5.2 averaged 79–88 FPS at
1920×1080 fullscreen in day panoramas and 65–71 FPS at night, with the slowest
scenario being the night campfire glade at 65 FPS average (54 FPS 1% low),
so 60 FPS is comfortable on that class of GPU. On Intel UHD Graphics at
1280×720, a fixed lake view measured 149 FPS in v0.4.1, and v0.5.1 spawn
panoramas measured 113.8 FPS (day) and 97.8 FPS (night) at 720p; the larger
world, bloom and fire geometry since v0.4.1 mean older integrated GPUs may
prefer 720p for a steady 60 FPS.

Linux requires X11 or XWayland, OpenGL and an audio backend such as ALSA or
PipeWire. Flatpak installs its required runtime separately and needs extra disk
space for it. ARM64 performance varies by device.

## Download

Grab the ready-to-play build from the [Releases page](https://github.com/justarandomfool/frostfall/releases/latest):

### Windows 10/11 x64
- **`frostfall.exe`** — single self-contained executable.
  No installer, no asset files, no VC++ redistributable needed.
- **`frostfall-v0.5.2-windows-x64.zip`** — the same exe plus this README (~676 KB).

Double-click `frostfall.exe`, click the window once to capture the mouse, and
walk. The game hides the empty console window automatically when launched from
Explorer and shows its own snow-crystal icon in the taskbar and title bar. Run it
from a terminal (`cmd` / PowerShell) and the console stays attached so you can
see logs and use `--bench` / `--shot`.

### Linux x86_64

Requires X11 or XWayland (the default on most desktops), OpenGL, and
ALSA/PipeWire. Pick the block for your distro — every package installs the
binary, the **Frostfall** application-menu entry and the icon; afterwards
launch **Frostfall** from your menu or run `frostfall`.

**Flatpak (any distro, sandboxed)**
```bash
# one-time: make sure the Flathub remote exists so the Freedesktop runtime can be fetched
flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
# install the bundle from this release and run it
flatpak install --user ./frostfall-0.5.2-x86_64.flatpak
flatpak run io.github.justarandomfool.Frostfall
```
After the first install, **Frostfall** also appears in your application menu
(under its app ID `io.github.justarandomfool.Frostfall`). It needs the
`org.freedesktop.Platform//25.08` runtime, which `flatpak install` pulls from
Flathub automatically.

**Ubuntu / Debian / Linux Mint (`.deb`)**
```bash
sudo apt install ./frostfall_0.5.2_amd64.deb
```

**Fedora / RHEL / Nobara (`.rpm`)**
```bash
# runtime libraries (usually already present on a desktop install)
sudo dnf install libX11 libXi mesa-libGL alsa-lib
# install the downloaded package
sudo dnf install ./frostfall-0.5.2-1.x86_64.rpm
```

**CachyOS / Arch / Manjaro (`.pkg.tar.zst`)**
```bash
# runtime libraries
sudo pacman -S --needed libx11 libxi mesa alsa-lib
# install the downloaded package
sudo pacman -U ./frostfall-0.5.2-1-x86_64.pkg.tar.zst
```

**Any distro, no root (portable tarball + `install.sh`)**
```bash
curl -LO https://github.com/justarandomfool/frostfall/releases/latest/download/frostfall-linux-x86_64.tar.gz
mkdir -p frostfall && tar -xzf frostfall-linux-x86_64.tar.gz -C frostfall
./frostfall/install.sh          # installs to ~/.local, adds menu entry + icon
```

Or run `./frostfall/frostfall` straight from the extracted folder without
installing anything. `./frostfall/install.sh --uninstall` removes the user
install again; `PREFIX=/usr/local sudo ./frostfall/install.sh` installs
system-wide. The tarball layout is `frostfall`, `install.sh`,
`frostfall.desktop`, `frostfall.svg`, `README.md`, `LICENSE`. From a clone you
can also `cargo install --path .`.

**Release files:** `frostfall_0.5.2_amd64.deb`, `frostfall-0.5.2-1.x86_64.rpm`,
`frostfall-0.5.2-1-x86_64.pkg.tar.zst`, `frostfall-0.5.2-x86_64.flatpak`,
`frostfall-linux-x86_64.tar.gz`.

### Linux ARM64 (Raspberry Pi 4/5 64-bit, ARM laptops/servers, Asahi Linux)
- **`frostfall-linux-aarch64.tar.gz`** — same layout as the x86_64 tarball
  (`frostfall`, `install.sh`, `frostfall.desktop`, `frostfall.svg`, README,
  LICENSE). Extract and run `./install.sh`, or copy `frostfall` anywhere.

### Linux notes
- The window uses the X11 backend (works natively on X11 desktops and through
  XWayland on Wayland desktops).
- Mouse-look uses XInput2 raw motion while the cursor is grabbed; press `Esc`
  to release the cursor and click to resume.
- If your distro is unusual and `./frostfall` reports a missing shared library,
  install `libx11-6`, `libxi6`, `libgl1`/`mesa-libGL` and `libasound2`/`alsa-lib`
  (see *Building from source* for the `-dev` packages).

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

The compiled executable lands at `target\release\frostfall.exe` (Windows) or
`target/release/frostfall` (Linux).

The Windows release binary is about **1.34 MB** (1,410,048 bytes) and statically
links the C runtime (`.cargo/config.toml` sets `+crt-static`), so it is a single
standalone file. Settings, if you use them, live in `frostfall.cfg` beside it.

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
| `E` | Collect nearby firewood; hold to chop a tree or add wood to the campfire |
| `M` | Mute / unmute sound |
| `N` | Toggle night / day (moonlit aurora night with blue snow and moon shadows) |
| `Esc` | Pause and release the mouse; click to continue |
| `F3` | Toggle FPS counter |
| `F11` | Toggle fullscreen |
| `R` | Grow a new forest at the spawn point (new seed; also re-rolls the valley hills) |

Collect firewood from piles on the snow or hold `E` near a tree to harvest three units. Bring it to the campfire near spawn and hold `E` to add your carried wood. Deliver 12 units to complete the goal. Each unit burns for 20 seconds. An exhausted fire goes out and adding wood relights it. Harvested trees leave stumps and do not regrow in the current world. Press `R` to start a new world and reset progress. Deer and hares roam at night.

Walk down the open meadow from the clearing to reach the frozen lake. Footsteps
change from crunchy snow to crisp ice once you step onto it. Head north past the
cabin to find **Frostfen**: follow the frosted birches and snow-scoured hollow
to its ice-locked pools, then keep going — the forest, wild fens and mountain
ranges continue in every direction.

---

## Benchmark (60 fps target)

### v0.5.2 on the target laptop (MX330, 1080p fullscreen)

- **CPU:** 11th Gen Intel Core i3-1115G4 (2 cores / 4 threads)
- **GPU:** NVIDIA GeForce MX330, 2 GB (OpenGL renderer: `NVIDIA GeForce MX330/PCIe/SSE2`)
- **OS:** Windows 11
- **Display:** 1920 x 1080 fullscreen (`--fullscreen`), `high_dpi: true`
- **Build:** `cargo build --release` (opt-level 3, fat LTO, panic abort, stripped), vsync off, no config file (`--noconfig`), full quality

| Scenario | Resolution | Avg FPS | 1% low FPS | Median frame | 99th pct frame | Slowest frame |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Forest walk + sound (12 s) | 1920 x 1080 | **85.6** | 69 | 11.49 ms | 14.56 ms | 26.72 ms |
| Spawn 360-degree panorama (11.5 s) | 1920 x 1080 | **86.5** | 69 | 11.45 ms | 14.45 ms | 15.92 ms |
| Frozen lake 360-degree panorama (11.5 s) | 1920 x 1080 | **88.3** | 73 | 11.21 ms | 13.73 ms | 14.70 ms |
| Frostfen hub 360-degree panorama (11.5 s) | 1920 x 1080 | **79.4** | 65 | 12.57 ms | 15.32 ms | 16.03 ms |
| Spawn 360-degree panorama at night (11.5 s) | 1920 x 1080 | **70.8** | 60 | 14.05 ms | 16.57 ms | 18.26 ms |
| Campfire glade 360-degree panorama, day (11.5 s) | 1920 x 1080 | **81.3** | 66 | 12.19 ms | 15.11 ms | 17.05 ms |
| Campfire glade 360-degree panorama, night (11.5 s) — **slowest view** | 1920 x 1080 | **65.0** | 54 | 15.24 ms | 18.57 ms | 20.64 ms |
| Spawn / Frostfen / campfire night panoramas, 720p | 1279 x 720 | **161.4 / 155.5 / 130.8** | 119 / 120 / 106 | 6.20 / 6.45 / 7.63 ms | 8.42 / 8.35 / 9.43 ms | 9.65 / 9.60 / 9.97 ms |

Every 1080p scenario averages above 60 FPS; the scripted 12 s walk with sound
stays under 27 ms on its slowest frame (no frame above 33 ms). `--vsync` holds
**60.0 FPS** average. Interactive play can lower the 3D render scale after
sustained rates below 58 FPS; benchmarks keep full quality. Portrait 1080 x 1920
has the same pixel count as 1920 x 1080. The extra streamed tiles, bloom pass,
fire geometry and denser reflections since v0.5.0 account for the lower figures
compared with that release.

### Earlier measurements (v0.5.1 and v0.5.0)

- **Intel UHD Graphics (v0.5.1, 6 s spawn panoramas):** 113.8 FPS day and 97.8
  FPS night at 1280x720; the night panorama at 1920x1050 averaged 52.4 FPS.
  Earlier, a fixed lake view at 1280x720 measured 149 FPS in v0.4.1 (46.7 FPS in
  v0.3.0). Older integrated GPUs may prefer 720p for a steady 60 FPS.
- **MX330 (v0.5.0, 1920x1080 fullscreen, vsync off):** forest walk 119.9 FPS
  average (89 FPS 1% low), spawn 115.9 (91), frozen lake 109.3 (88), Frostfen
  hub 103.8 (90), night 102.8 (89); 1280x720 panoramas measured 221.9–222.3 FPS.

Reproduce with `bench.ps1` (or run `target\release\frostfall.exe` with the flags
shown below):

```powershell
powershell -ExecutionPolicy Bypass -File .\bench.ps1

# or individually (add --fullscreen for the 1080p rows above):
.\target\release\frostfall.exe --bench 12 --sound --noconfig
.\target\release\frostfall.exe --bench 10 --vsync --noconfig
.\target\release\frostfall.exe --bench 11.5 --pose "-3,-22,0,1" --spin --noconfig
.\target\release\frostfall.exe --bench 11.5 --pose "-22,-42,0,0" --spin --noconfig
.\target\release\frostfall.exe --bench 11.5 --pose "22,-130,185,-4" --spin --noconfig
.\target\release\frostfall.exe --bench 11.5 --night --pose "-3,-22,0,1" --spin --noconfig
.\target\release\frostfall.exe --bench 11.5 --pose "-1,-20,32,-10" --spin --noconfig
.\target\release\frostfall.exe --bench 11.5 --night --pose "-1,-20,32,-10" --spin --noconfig
```

`--bench` runs with vsync off (unless `--vsync` is given), never writes a config
file, and prints avg / p50 / p95 / p99 / max, ~1% low, slow-frame counts and the
OpenGL renderer name. Add `--fullscreen` to force 1920 x 1080 on a 150% DPI
display; the 720p rows used `--size 1280x720`.

---

## What is in the world

- **Terrain** - the world is a grid of 84 m tiles (2 m grid, 42 x 42 cells each)
  generated from the seed and streamed around the player. Tiles carry analytic
  normals, baked vertex ambient occlusion in concave dips, wind-shaped albedo
  and, in fens, a bog weight blended into the ground shading. The opening
  valley keeps the v0.4.1 shape: a rolling snow valley with a bowl carved for
  the frozen lake and a clearing for the cabin. Pressing `R` reseeds the
  rolling hills and forest (not the lake or the hub mountains).
- **Mountains** - an art-directed ridge skeleton rather than plain noise: a near
  massif and a far range crest, each built from overlapping ridge segments with
  sagging saddles (`(1 - d/w)^q` profiles), plus snow-plastered spurs that run
  from the crests down to the forest floor. The hub ring reaches ~2.9 km; beyond
  it, endless procedural ranges rise from the tile terrain. Domain warping,
  ridged crags and gully "teeth" break up the faces, the shader puts rock on
  steep or low slopes and snow on gentler ground, and the ridge angles leave an
  open pass toward the low sun.
- **Frozen lake** - an irregular ellipse of snow-dusted ice with procedural
  cracks, Fresnel sky reflection, warm sun glints and snow drifts around the
  shore. It sits below the bank and is fully walkable; your footsteps become ice
  steps on the ice sheet.
- **Frostfen** - a frozen birch mire north of the cabin: a low bowl of
  wind-scoured snow and pale frost-rimed bog pockets around ice-locked pools
  (with snow drifts, cracks and rime-coated reeds), snow-capped moss tussocks,
  frosted sedge, and around 75 hoarfrost birches. Birches have banded white
  trunks, arching snow-lined boughs and silvered twig veils. Pool ice shares the
  lake ice pass but disables the lake's snow-bank ring. Farther from the hub the
  same biome recurs as smaller wild fens scattered through the endless forest.
- **Pines and birches** - the opening valley holds roughly 870-890 pines placed
  with clustered fractal density (about 5,800 trees across the 61 streamed tiles
  at spawn). Near LOD trees use 10-sided smooth-shaded bough whorls (5-7 tiers
  by height) with curved snow caps, jagged drooping rims, dark green needle
  hems, closed watertight undersides, and a 6-sided trunk; far LOD trees use
  8-sided 4-tier whorls. Each tile merges its trees into a 2 x 2 set of
  regional meshes switched by camera distance. Trunks collide with the player.
- **Boulders** - noise-displaced icospheres with snow on their upward faces,
  scattered through the forest and along the lakeshore.
- **Firewood and campfire** - bundled wood piles sit on a deterministic 6 m
  grid across the valley (kept clear of ice, mire water, the campfire glade,
  the cabin, trees and boulders), with one pile always laid just ahead of
  spawn. A stone-ringed campfire with charred logs sits in a cleared glade
  beside the spawn meadow. Each unit of firewood burns for 20 seconds, up to 12
  units of power; the fire relights when wood is added. The flame is built from
  slim three-segment tongues with a vertex-colour gradient from deep orange to
  pale gold, glowing embers, drifting sparks and a flickering warm point light
  that falls off across the snow. Chopped trees vanish from their region mesh
  and colliders and leave a stump for the life of the world.
- **Night mode** - `N` (or `--night`, or `night_mode = true`) swaps the golden
  day for a moonlit night: a full moon, aurora ribbons, stars, cool blue-lit
  snow and fog, moon-cast shadows, glowing lake and pool ice, and night-tinted
  snowfall. The day palette and sky are unchanged.
- **Lighting** - low warm sun, cool sky/ground ambient, wrap lighting, snow and
  ice sparkle, soft 12-tap Vogel-disk PCF shadows from a 2048 x 2048 packed-depth
  shadow map that follows the player and snaps to texels, plus low-lying
  volumetric valley fog with warm sun shafts. At night the moon takes over as
  the shadow-casting light and shadow strength eases slightly. A lit campfire
  adds a flickering warm point light with inverse-square falloff, gentle by day
  and the dominant light source at night; the cabin's windows and lantern add a
  steady warm pool of their own.
- **Sky** - deep blue zenith, rose/lavender horizon fading to amber at the sun,
  sun disc and halo, slow procedural cirrus; at night, a star field, full moon
  with halo and drifting aurora bands in the north.
- **Snow** - 5000 camera-wrapped flakes simulated on the CPU as camera-facing
  soft crystal particles drawn after fog/post that catch warm light toward the
  sun. Each flake is depth-tested against the opaque scene, so snow behind a
  tree, rock or ridge disappears instead of ghosting through it.
- **Post** - soft quarter-resolution bloom (bright-pass, two separable blur
  iterations) added back over an FXAA-style edge blend, cool-shadow /
  warm-highlight split tone, a touch of contrast and saturation, vignette and
  fine grain after ACES tone mapping.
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

1. **Shadow pass** - scene geometry into a 2048 x 2048 RGBA8 render target,
   packing depth into four bytes with a white clear.
2. **Reflection pass** (only while the lake is in view) - a mirrored camera
   renders trees and trunks, undergrowth and rock decor, the cabin and the lit
   campfire into the lake-reflection target; the ice shader blends it by
   Fresnel.
3. **Scene pass** - full-screen sky (view rays, no depth) and opaque world are
   drawn into an offscreen scene target with its own depth buffer, encoding ray
   distance in alpha; campfire, piles, stumps, footprints, wildlife and birds
   share the world pipeline.
4. **Volumetric fog pass** - two-fifths-resolution raymarch through the valley
   mist layer with shadow-map lookups for sun shafts.
5. **Bloom pass** - the scene target is bright-passed and downsampled to a
   quarter-resolution buffer, then blurred with two separable iterations.
6. **Post pass** - fullscreen triangle pair composites the fog buffer with a
   tent filter and the bloom buffer, applies final grading to the backbuffer,
   then renders falling snowflakes (discarding flakes whose distance is behind
   the opaque scene) and the 2D HUD on top.

The HUD is laid out for a 1280 x 700 logical reference and scaled by the short
edge of the window; in square or portrait windows the vertical FOV widens (up to
90 degrees) to keep at least a 70-degree horizontal view.

### Settings file (`frostfall.cfg`)

Optional plain-text settings live in `frostfall.cfg` **beside the executable**
(not embedded in it, so the download stays small). On the first interactive run
the game writes a commented template and reads it on every later start. Delete
the file to return to defaults. `--shot` and `--bench` never create or modify it.

```ini
# Unlocked frame rate: true renders as fast as the GPU allows (default);
# false syncs to the display refresh rate. Flags: --novsync / --vsync.
unlocked_fps = true

# Night mode: true starts under a moonlit aurora sky; false is the golden
# winter day (default). In game: N toggles. Flags: --night / --day.
night_mode = false
```

- Keys are case-insensitive and `-` / `_` are interchangeable.
- Values accept `true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off`,
  `enable(d)`/`disable(d)`.
- `#` starts a comment; blank lines and a UTF-8 BOM are fine.
- Unknown keys or bad values are reported on the console and skipped; the rest
  of the file still applies.
- Precedence for frame pacing: `--novsync` > `--vsync` > `unlocked_fps`.
- Precedence for lighting: `--night` / `--day` > `night_mode`.
- `--config <path>` reads another file; `--noconfig` ignores the file entirely.

### Command line (development / benchmarks)

```
frostfall.exe [options]

--shot <file.png>        render a few frames, save a screenshot and exit
--frames <N>             frames to simulate before the screenshot (default 24)
--pose x,z,yaw_deg,pitch_deg[,lift]   place the camera (used by --shot and --bench)
--seed <N>               world seed (default 20261230)
--time <seconds>         offset for procedural animation time
--size <WxH>             physical-pixel window size (e.g. 1920x1080, 1080x1920)
--fullscreen             start in fullscreen mode
--novsync                disable vsync (default; overrides config)
--vsync                  enable vsync (overrides config)
--night                  start at night (overrides config)
--day                    start in daylight (overrides config)
--config <path>          read settings from <path> instead of frostfall.cfg
--noconfig               ignore any config file
--nohud                  hide the HUD
--bench <seconds>        walk benchmark; disables vsync unless --vsync is given
--spin                   with --bench and --pose: hold position and turn 360+
--sound                  start the sound bank and footsteps during --bench
```

Examples:

```powershell
.\target\release\frostfall.exe --shot hero.png --frames 10
.\target\release\frostfall.exe --shot lake.png --pose "-4,-24,-28,-4"
.\target\release\frostfall.exe --shot fen.png --pose "22,-130,185,-4"
.\target\release\frostfall.exe --shot fen_air.png --pose "20,-100,180,-22,38"
.\target\release\frostfall.exe --shot night.png --night
.\target\release\frostfall.exe --shot portrait.png --size 540x960
.\target\release\frostfall.exe --shot fullhd.png --fullscreen
.\target\release\frostfall.exe --bench 11.5 --pose "-22,-42,0,0" --spin
```

`--size` is interpreted in physical pixels and is applied when the window is
created (no DPI-scaled resize). A 1080 x 1920 window needs a display that can
fit it or `--fullscreen` on a portrait monitor; `--fullscreen --shot` captures
the real fullscreen framebuffer (e.g. 1920 x 1080 on a 1080p display). The
optional fifth `--pose` value lifts the camera that many metres above the
ground (used for overview shots; walking is unaffected). Without a pose,
`--bench` walks forward and strafes toward Frostfen across several tile
boundaries.

Set `FF_DEBUG=1` to print peak/RMS/loop-seam statistics for the synthesised audio.

---

## Project layout

```
.cargo/config.toml          static C runtime for a standalone release exe (Windows)
Cargo.toml                  macroquad (audio feature), windows-sys (native desktop helpers)
bench.ps1                   release build + the eight benchmark runs
src/main.rs                 window config, CLI, day/night look, renderer, player, HUD, main loop
src/config.rs               optional frostfall.cfg template, parser and loader
src/firewood.rs             firewood hunt state: pile placement, targets, carrying, fuel and fire power
src/world.rs                seeded 84 m tile streaming + workers, terrain, lake, Frostfen, mountains, trees/LOD, harvesting, rocks, collisions
src/gpu.rs                  streamed GPU tile buffers, world/shadow pipelines and draw passes
src/scenery.rs              per-tile undergrowth, cabin, campfire, wood piles, stumps, footprints, chimney smoke, birds, night wildlife, breath, vapour
src/shaders.rs              all GLSL (world, shadow, sky, snow, fog, bloom, post) embedded as Rust strings
src/snow.rs                 falling-snow particle system
src/audio.rs                WAV synthesis and playback (wind, snow steps, ice steps)
src/noise.rs                CPU value/fractal/ridged noise and a small deterministic RNG
packaging/linux/            frostfall.desktop, frostfall.svg, install.sh (menu entry + user install)
packaging/flatpak/          Flatpak manifest + AppStream metainfo (io.github.justarandomfool.Frostfall)
.github/workflows/          Linux x64 (.tar.gz/.deb/.rpm/.pkg.tar.zst), Flatpak and ARM64 builds
```

The only runtime dependencies are the Rust standard library and the crates
listed in `Cargo.toml`. `Cargo.lock` is committed for reproducible builds.

---

## Credits & transparency

- **Made with AI:** Built collaboratively with AI coding assistants (code
  generation, procedural shaders, audio synthesis, and benchmarking), guided by
  human direction, visual feedback, and playtesting.
- **No external assets:** 100% of the geometry, shaders, textures, icons and
  audio are generated by code in this repository.
- **Engine:** [macroquad](https://macroquad.rs) (`0.4.16`) on Rust (2024 edition).

## License

Licensed under the [MIT License](LICENSE) — open source, free to use, modify,
and share, and provided **"as is" without warranty or liability**.
