//! FROSTFALL — a procedural winter walk.
//!
//! Everything on screen (terrain, frozen lake, mountains, snowy pines, rocks,
//! sky, snowflakes, shaders) is generated from code at start-up. No asset files.

mod audio;
mod config;
mod firewood;
mod gpu;
mod noise;
mod scenery;
mod shaders;
mod snow;
mod world;

use macroquad::conf::Conf as MqConf;
use macroquad::miniquad::{
    BlendFactor, BlendState, BlendValue, Comparison, CullFace, Equation, PipelineParams,
    ShaderSource, UniformDesc, UniformType,
};
use macroquad::prelude::*;
use std::f32::consts::TAU;

// ---------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Cli {
    shot: Option<String>,
    frames: u32,
    bench: Option<f32>,
    novsync: bool,
    pose: Option<[f32; 5]>,
    seed: Option<u32>,
    fixed_time: Option<f32>,
    hide_hud: bool,
    spin: bool,
    vsync: bool,
    sound: bool,
    size: Option<(f32, f32)>,
    fullscreen: bool,
    config: Option<String>,
    noconfig: bool,
    night: Option<bool>,
}

impl Cli {
    fn from_env() -> Cli {
        let mut c = Cli {
            frames: 24,
            ..Default::default()
        };
        let args: Vec<String> = std::env::args().collect();
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--shot" => {
                    i += 1;
                    c.shot = args.get(i).cloned();
                }
                "--frames" => {
                    i += 1;
                    c.frames = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(24);
                }
                "--bench" => {
                    i += 1;
                    c.bench = args.get(i).and_then(|s| s.parse().ok()).or(Some(10.0));
                }
                "--novsync" => c.novsync = true,
                "--night" => c.night = Some(true),
                "--day" => c.night = Some(false),
                "--config" => {
                    i += 1;
                    c.config = args.get(i).cloned();
                }
                "--noconfig" => c.noconfig = true,
                "--pose" => {
                    i += 1;
                    let v: Vec<f32> = args
                        .get(i)
                        .map(|s| s.split(',').filter_map(|t| t.trim().parse().ok()).collect())
                        .unwrap_or_default();
                    if v.len() >= 4 {
                        // Optional fifth value lifts the eye above the ground
                        // (handy for survey shots of the endless landscape).
                        c.pose = Some([v[0], v[1], v[2], v[3], v.get(4).copied().unwrap_or(0.0)]);
                    }
                }
                "--seed" => {
                    i += 1;
                    c.seed = args.get(i).and_then(|s| s.parse().ok());
                }
                "--time" => {
                    i += 1;
                    c.fixed_time = args.get(i).and_then(|s| s.parse().ok());
                }
                "--nohud" => c.hide_hud = true,
                "--spin" => c.spin = true,
                "--vsync" => c.vsync = true,
                "--sound" => c.sound = true,
                "--fullscreen" => c.fullscreen = true,
                "--size" => {
                    i += 1;
                    let v: Vec<f32> = args
                        .get(i)
                        .map(|s| s.split('x').filter_map(|t| t.trim().parse().ok()).collect())
                        .unwrap_or_default();
                    if v.len() >= 2 {
                        c.size = Some((v[0], v[1]));
                    }
                }
                _ => {}
            }
            i += 1;
        }
        c
    }
}

/// Command line plus the settings file, resolved once and shared between
/// `window_conf()` and `main()` (macroquad invokes both).
struct Startup {
    cli: Cli,
    unlocked_fps: bool,
    night_mode: bool,
}

fn startup() -> &'static Startup {
    static STARTUP: std::sync::OnceLock<Startup> = std::sync::OnceLock::new();
    STARTUP.get_or_init(|| {
        let cli = Cli::from_env();
        let headless = cli.shot.is_some() || cli.bench.is_some();
        let path = config::resolve_path(cli.config.as_deref(), cli.noconfig);
        let cfg = config::load(path.as_deref(), !headless);
        // Flags override the config file; unlocked is the built-in default.
        let unlocked_fps = if cli.novsync {
            true
        } else if cli.vsync {
            false
        } else {
            cfg.unlocked_fps
        };
        let night_mode = cli.night.unwrap_or(cfg.night_mode);
        Startup {
            cli,
            unlocked_fps,
            night_mode,
        }
    })
}

fn window_conf() -> MqConf {
    let cli = &startup().cli;
    let novsync = startup().unlocked_fps;
    let (ww, wh) = cli
        .size
        .map(|(w, h)| (w.max(64.0) as i32, h.max(64.0) as i32))
        .unwrap_or((1920, 1080));
    let mq = miniquad::conf::Conf {
        window_title: "FROSTFALL".to_owned(),
        window_width: ww,
        window_height: wh,
        fullscreen: cli.fullscreen,
        window_resizable: true,
        high_dpi: true,
        sample_count: 1,
        platform: miniquad::conf::Platform {
            swap_interval: if novsync { Some(0) } else { Some(1) },
            ..Default::default()
        },
        ..Default::default()
    };
    MqConf {
        miniquad_conf: mq,
        default_filter_mode: FilterMode::Linear,
        // Keep the batch vertex count below 65536 so u16 index offsets are safe.
        draw_call_vertex_capacity: 58000,
        draw_call_index_capacity: 300000,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Native cursor helper for mouse-look (recentres the cursor every frame)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod winmouse {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, SetCursorPos};

    fn client_center() -> Option<POINT> {
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetClientRect(hwnd, &mut rc) == 0 {
                return None;
            }
            let mut c = POINT {
                x: (rc.right - rc.left) / 2,
                y: (rc.bottom - rc.top) / 2,
            };
            if ClientToScreen(hwnd, &mut c) == 0 {
                return None;
            }
            Some(c)
        }
    }

    pub fn park_cursor() {
        if let Some(c) = client_center() {
            unsafe {
                SetCursorPos(c.x, c.y);
            }
        }
    }

    /// Returns cursor offset from the client-area centre in physical pixels and
    /// recentres the cursor.
    pub fn read_and_recenter() -> (f32, f32) {
        let Some(c) = client_center() else {
            return (0.0, 0.0);
        };
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut p) == 0 {
                return (0.0, 0.0);
            }
            let dx = (p.x - c.x) as f32;
            let dy = (p.y - c.y) as f32;
            if dx != 0.0 || dy != 0.0 {
                SetCursorPos(c.x, c.y);
            }
            (dx, dy)
        }
    }
}

#[cfg(not(windows))]
mod winmouse {
    use macroquad::prelude::*;

    pub fn park_cursor() {}

    pub fn read_and_recenter() -> (f32, f32) {
        // macroquad accumulates X11 raw_mouse_motion into mouse_position while
        // the cursor is grabbed, and mouse_delta_position() returns
        // (last - current) in local [-1, 1] space. Convert back to pixel deltas
        // with the same sign convention as the Windows cursor path.
        let d = mouse_delta_position();
        (-d.x * screen_width() * 0.5, -d.y * screen_height() * 0.5)
    }
}

/// Native desktop integration (Windows): hide the auto-created console when the
/// exe is double-clicked and give the window a procedural icon.
#[cfg(windows)]
mod windesk {
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows_sys::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, ICONINFO, SW_HIDE, SendMessageW, ShowWindow, WM_SETICON,
    };

    /// A console-subsystem exe started from Explorer gets a fresh console of its
    /// own. Hide it when we are the only process attached so only the game window
    /// shows; keep it when launched from an existing terminal (bench / shot logs).
    pub fn hide_owned_console() {
        unsafe {
            let mut pids = [0u32; 4];
            let n = GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32);
            if n == 1 {
                let hwnd = GetConsoleWindow();
                if !hwnd.is_null() {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }

    /// Renders the icon into a 32-bit bottom-up BGRA DIB with straight alpha.
    fn icon_dib(size: i32) -> Vec<u8> {
        let n = size as f32;
        let mut px = vec![0u8; (size * size * 4) as usize];
        let arm_dirs: Vec<(f32, f32)> = (0..6)
            .map(|k| {
                let a = k as f32 * std::f32::consts::PI / 3.0 - std::f32::consts::FRAC_PI_2;
                (a.cos(), a.sin())
            })
            .collect();
        for y in 0..size {
            for x in 0..size {
                // y-down normalised coordinates, -1..1
                let fx = (x as f32 + 0.5) / n * 2.0 - 1.0;
                let fy = (y as f32 + 0.5) / n * 2.0 - 1.0;
                let r = (fx * fx + fy * fy).sqrt();
                // Rounded-square silhouette (superellipse) so it reads as an app tile.
                let sq = (fx.abs().powi(4) + fy.abs().powi(4)).powf(0.25);
                let alpha = ((0.90 - sq) * n * 0.5).clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                // deep-night blue at the top to dusky mauve at the bottom
                let t = (fy * 0.5 + 0.5).clamp(0.0, 1.0);
                let mut c = [0.11 + 0.23 * t, 0.14 + 0.13 * t, 0.34 + 0.20 * t];
                // low warm sun glow, lower right (in y-down space)
                let ds = ((fx - 0.40).powi(2) + (fy - 0.36).powi(2)).sqrt();
                let sun = (1.0 - ds / 0.62).clamp(0.0, 1.0);
                let sun = sun * sun;
                c[0] += 0.95 * sun;
                c[1] += 0.55 * sun;
                c[2] += 0.22 * sun;

                // six-armed snow crystal with two pairs of side twigs per arm
                let mut crystal = 0.0f32;
                for (dx, dy) in &arm_dirs {
                    let along = fx * dx + fy * dy;
                    let perp = (-fx * dy + fy * dx).abs();
                    if along > 0.02 && along < 0.82 {
                        let thick = 0.050 * (1.0 - 0.45 * along) + 0.018;
                        crystal = crystal.max(((thick - perp) * n * 0.7).clamp(0.0, 1.0));
                    }
                    for (branch, reach) in [(0.30f32, 0.22f32), (0.50f32, 0.17f32)] {
                        let ba = along - branch;
                        if ba > 0.0 && ba < reach {
                            let d = (perp - ba * 0.95).abs();
                            let thick = 0.036 * (1.0 - ba / reach) + 0.012;
                            crystal = crystal.max(((thick - d) * n * 0.7).clamp(0.0, 1.0));
                        }
                    }
                }
                // bright core
                let core = ((0.10 - r) * n * 0.8).clamp(0.0, 1.0);
                crystal = crystal.max(core);

                let cr = 0.94 * crystal + c[0] * (1.0 - crystal);
                let cg = 0.97 * crystal + c[1] * (1.0 - crystal);
                let cb = 1.00 * crystal + c[2] * (1.0 - crystal);
                // bottom-up rows: flip y when storing
                let row = size - 1 - y;
                let o = ((row * size + x) * 4) as usize;
                px[o] = (cb.clamp(0.0, 1.0) * alpha * 255.0) as u8;
                px[o + 1] = (cg.clamp(0.0, 1.0) * alpha * 255.0) as u8;
                px[o + 2] = (cr.clamp(0.0, 1.0) * alpha * 255.0) as u8;
                px[o + 3] = (alpha * 255.0) as u8;
            }
        }
        px
    }

    pub fn set_window_icon() {
        let hwnd = unsafe { GetActiveWindow() };
        if hwnd.is_null() {
            return;
        }
        const SZ: i32 = 64;
        let dib = icon_dib(SZ);
        let mask = vec![0u8; (SZ * SZ / 8) as usize];
        unsafe {
            let color = CreateBitmap(SZ, SZ, 1, 32, dib.as_ptr() as _);
            let hbm_mask = CreateBitmap(SZ, SZ, 1, 1, mask.as_ptr() as _);
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(color as _);
            DeleteObject(hbm_mask as _);
            if !icon.is_null() {
                // ICON_SMALL = 0, ICON_BIG = 1
                SendMessageW(hwnd, WM_SETICON, 0, icon as isize);
                SendMessageW(hwnd, WM_SETICON, 1, icon as isize);
            }
        }
    }
}

/// Name of the OpenGL renderer the window ended up on (useful in benchmarks).
#[cfg(windows)]
fn gl_renderer_name() -> String {
    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn glGetString(name: u32) -> *const i8;
    }
    unsafe {
        let p = glGetString(0x1F01);
        if p.is_null() {
            "unknown".to_owned()
        } else {
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

#[cfg(not(windows))]
fn gl_renderer_name() -> String {
    "unknown".to_owned()
}

// ---------------------------------------------------------------------------
// Look & render setup
// ---------------------------------------------------------------------------

struct Look {
    sun: Vec3,
    sun_col: Vec3,
    sky_amb: Vec3,
    ground_amb: Vec3,
    fog_cool: Vec3,
    fog_warm: Vec3,
    fog_density: f32,
    fog_falloff: f32,
    fog_volume: f32,
    exposure: f32,
    /// 0 = golden day, 1 = moonlit night (drives shader branches).
    night: f32,
}

impl Look {
    fn day() -> Look {
        Look {
            sun: world::sun_dir(),
            sun_col: vec3(2.45, 1.36, 0.68),
            sky_amb: vec3(0.125, 0.215, 0.46),
            ground_amb: vec3(0.155, 0.19, 0.29),
            fog_cool: vec3(0.29, 0.37, 0.62),
            fog_warm: vec3(1.05, 0.55, 0.27),
            fog_density: 0.0021,
            fog_falloff: 1.0 / 75.0,
            fog_volume: 0.070,
            exposure: 0.92,
            night: 0.0,
        }
    }

    /// Direction towards the moon: ahead and to the right of the spawn view,
    /// about 25 degrees above the northern horizon.
    fn moon_dir() -> Vec3 {
        vec3(0.30, 0.42, -0.86).normalize()
    }

    /// Moonlit polar night: silver-blue light, cold ambient, heavier mist.
    fn night_look() -> Look {
        Look {
            sun: Look::moon_dir(),
            sun_col: vec3(0.50, 0.60, 0.88) * 0.42,
            sky_amb: vec3(0.032, 0.048, 0.088),
            ground_amb: vec3(0.018, 0.025, 0.040),
            fog_cool: vec3(0.028, 0.048, 0.100),
            fog_warm: vec3(0.13, 0.18, 0.33),
            fog_density: 0.0024,
            fog_falloff: 1.0 / 75.0,
            fog_volume: 0.090,
            exposure: 1.0,
            night: 1.0,
        }
    }

    fn for_mode(night: bool) -> Look {
        if night {
            Look::night_look()
        } else {
            Look::day()
        }
    }
}

struct Renderer {
    world_mat: Material,
    sky_mat: Material,
    snow_mat: Material,
    mist_mat: Material,
    fog_mat: Material,
    post_mat: Material,
    bloom_mat: Material,
    bloom_blur_mat: Material,
    post_mesh: Mesh,
    shadow_rt: RenderTarget,
    scene_rt: RenderTarget,
    reflection_rt: RenderTarget,
    fog_rt: RenderTarget,
    bloom_a: RenderTarget,
    bloom_b: RenderTarget,
    scene_size: (u32, u32),
    full_size: (u32, u32),
    fog_size: (u32, u32),
    bloom_size: (u32, u32),
    render_scale: f32,
    quality_seconds: f32,
    quality_frames: u32,
    quality_fast_seconds: f32,
    shadow_dim: f32,
    shadow_vp: Mat4,
    shadow_focus: Vec3,
    shadow_valid: bool,
}

fn make_material(
    vertex: &str,
    fragment: &str,
    pipeline: PipelineParams,
    uniforms: Vec<(&str, UniformType)>,
    textures: &[&str],
) -> Material {
    let params = MaterialParams {
        pipeline_params: pipeline,
        uniforms: uniforms
            .into_iter()
            .map(|(n, t)| UniformDesc::new(n, t))
            .collect(),
        textures: textures.iter().map(|s| s.to_string()).collect(),
    };
    load_material(ShaderSource::Glsl { vertex, fragment }, params)
        .unwrap_or_else(|e| panic!("shader error: {e:?}"))
}

fn build_post_mesh() -> Mesh {
    let mk = |x: f32, y: f32, u: f32, v: f32| Vertex {
        position: vec3(x, y, 0.0),
        uv: vec2(u, v),
        color: [255, 255, 255, 255],
        normal: vec4(0.0, 0.0, 1.0, 0.0),
    };
    Mesh {
        vertices: vec![
            mk(-1.0, -1.0, 0.0, 0.0),
            mk(1.0, -1.0, 1.0, 0.0),
            mk(1.0, 1.0, 1.0, 1.0),
            mk(-1.0, 1.0, 0.0, 1.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    }
}

impl Renderer {
    fn new() -> Renderer {
        let opaque = PipelineParams {
            depth_write: true,
            depth_test: Comparison::LessOrEqual,
            cull_face: CullFace::Back,
            ..Default::default()
        };
        let sky_pipeline = PipelineParams {
            depth_write: false,
            depth_test: Comparison::Always,
            cull_face: CullFace::Nothing,
            ..Default::default()
        };
        let snow_pipeline = PipelineParams {
            depth_write: false,
            depth_test: Comparison::Always,
            cull_face: CullFace::Nothing,
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };
        let post_pipeline = PipelineParams {
            depth_write: false,
            depth_test: Comparison::Always,
            cull_face: CullFace::Nothing,
            ..Default::default()
        };

        let world_mat = make_material(
            shaders::WORLD_VERTEX,
            shaders::WORLD_FRAGMENT,
            opaque,
            vec![
                ("u_cam_pos", UniformType::Float3),
                ("u_sun_dir", UniformType::Float3),
                ("u_sun_col", UniformType::Float3),
                ("u_sky_amb", UniformType::Float3),
                ("u_ground_amb", UniformType::Float3),
                ("u_fog_cool", UniformType::Float3),
                ("u_fog_warm", UniformType::Float3),
                ("u_fog_density", UniformType::Float1),
                ("u_fog_falloff", UniformType::Float1),
                ("u_time", UniformType::Float1),
                ("u_exposure", UniformType::Float1),
                ("u_night", UniformType::Float1),
                ("u_light_vp", UniformType::Mat4),
                ("u_shadow_texel", UniformType::Float2),
                ("u_shadow_strength", UniformType::Float1),
                ("u_warm_pos", UniformType::Float3),
                ("u_warm_col", UniformType::Float3),
                ("u_reflect_vp", UniformType::Mat4),
                ("u_reflect_enabled", UniformType::Float1),
                ("u_fire_pos", UniformType::Float3),
                ("u_fire_power", UniformType::Float1),
            ],
            &["u_shadow_map", "u_reflection"],
        );
        let sky_mat = make_material(
            shaders::SKY_VERTEX,
            shaders::SKY_FRAGMENT,
            sky_pipeline,
            vec![
                ("u_cam_right", UniformType::Float3),
                ("u_cam_up", UniformType::Float3),
                ("u_cam_fwd", UniformType::Float3),
                ("u_tan_half_fov", UniformType::Float1),
                ("u_aspect", UniformType::Float1),
                ("u_sun_dir", UniformType::Float3),
                ("u_fog_cool", UniformType::Float3),
                ("u_fog_warm", UniformType::Float3),
                ("u_time", UniformType::Float1),
                ("u_exposure", UniformType::Float1),
                ("u_night", UniformType::Float1),
            ],
            &[],
        );
        let snow_mat = make_material(
            shaders::SNOW_VERTEX,
            shaders::SNOW_FRAGMENT,
            snow_pipeline,
            vec![
                ("u_cam_pos", UniformType::Float3),
                ("u_texel", UniformType::Float2),
            ],
            &["u_scene"],
        );
        let mist_mat = make_material(
            shaders::MIST_VERTEX,
            shaders::MIST_FRAGMENT,
            snow_pipeline,
            vec![
                ("u_cam_pos", UniformType::Float3),
                ("u_texel", UniformType::Float2),
            ],
            &["u_scene"],
        );
        let fog_mat = make_material(
            shaders::POST_VERTEX,
            shaders::FOG_FRAGMENT,
            post_pipeline,
            vec![
                ("u_cam_pos", UniformType::Float3),
                ("u_cam_right", UniformType::Float3),
                ("u_cam_up", UniformType::Float3),
                ("u_cam_fwd", UniformType::Float3),
                ("u_tan_half_fov", UniformType::Float1),
                ("u_aspect", UniformType::Float1),
                ("u_sun_dir", UniformType::Float3),
                ("u_fog_cool", UniformType::Float3),
                ("u_fog_warm", UniformType::Float3),
                ("u_fog_density", UniformType::Float1),
                ("u_time", UniformType::Float1),
                ("u_exposure", UniformType::Float1),
                ("u_light_vp", UniformType::Mat4),
            ],
            &["u_scene", "u_shadow_map"],
        );
        let post_mat = make_material(
            shaders::POST_VERTEX,
            shaders::POST_FRAGMENT,
            post_pipeline,
            vec![
                ("u_texel", UniformType::Float2),
                ("u_fog_texel", UniformType::Float2),
                ("u_bloom_texel", UniformType::Float2),
                ("u_bloom_amt", UniformType::Float1),
                ("u_time", UniformType::Float1),
                ("u_night", UniformType::Float1),
            ],
            &["u_scene", "u_fog", "u_bloom"],
        );
        let bloom_mat = make_material(
            shaders::POST_VERTEX,
            shaders::BLOOM_PREFILTER_FRAGMENT,
            post_pipeline,
            vec![
                ("u_texel", UniformType::Float2),
                ("u_threshold", UniformType::Float1),
            ],
            &["u_scene"],
        );
        let bloom_blur_mat = make_material(
            shaders::POST_VERTEX,
            shaders::BLOOM_BLUR_FRAGMENT,
            post_pipeline,
            vec![("u_dir", UniformType::Float2)],
            &["u_image"],
        );

        // Packed-depth shadow map (2048^2) with a rotated 12-tap PCF disk: the
        // soft penumbra hides the coarser texel grid while costing a quarter of
        // the fill and memory of 4096^2.
        let shadow_dim = 2048.0;
        let shadow_rt = render_target_ex(
            2048,
            2048,
            RenderTargetParams {
                sample_count: 1,
                depth: true,
            },
        );
        shadow_rt.texture.set_filter(FilterMode::Nearest);
        let (pw, ph) = miniquad::window::screen_size();
        let (sw, sh) = ((pw as u32).max(16), (ph as u32).max(16));
        let (w, h) = scene_dims(sw, sh, 1.0);
        let scene_rt = make_scene_rt(w, h);
        let (fw, fh) = fog_dims(sw, sh);
        let fog_rt = make_fog_rt(fw, fh);
        let (bw, bh) = bloom_dims(sw, sh);
        let bloom_a = make_bloom_rt(bw, bh);
        let bloom_b = make_bloom_rt(bw, bh);

        eprintln!("[frostfall] OpenGL renderer: {}", gl_renderer_name());
        Renderer {
            world_mat,
            sky_mat,
            snow_mat,
            mist_mat,
            fog_mat,
            post_mat,
            bloom_mat,
            bloom_blur_mat,
            post_mesh: build_post_mesh(),
            shadow_rt,
            scene_rt,
            reflection_rt: make_scene_rt((w / 3).max(16), (h / 3).max(16)),
            fog_rt,
            bloom_a,
            bloom_b,
            scene_size: (w, h),
            full_size: (sw, sh),
            fog_size: (fw, fh),
            bloom_size: (bw, bh),
            render_scale: 1.0,
            quality_seconds: 0.0,
            quality_frames: 0,
            quality_fast_seconds: 0.0,
            shadow_dim,
            shadow_vp: Mat4::IDENTITY,
            shadow_focus: Vec3::ZERO,
            shadow_valid: false,
        }
    }

    // Adjust only after sustained frame-rate changes. Separate thresholds
    // prevent repeated render-target allocations near the 60 FPS boundary.
    fn adapt_quality(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 || dt > 0.5 {
            return;
        }
        self.quality_seconds += dt;
        self.quality_frames += 1;
        if self.quality_seconds < 2.0 {
            return;
        }
        let fps = self.quality_frames as f32 / self.quality_seconds;
        if fps < 58.0 {
            self.render_scale = (self.render_scale - 0.15).max(0.55);
            self.quality_fast_seconds = 0.0;
        } else if fps > 72.0 {
            self.quality_fast_seconds += self.quality_seconds;
            if self.quality_fast_seconds >= 8.0 {
                self.render_scale = (self.render_scale + 0.15).min(1.0);
                self.quality_fast_seconds = 0.0;
            }
        } else {
            self.quality_fast_seconds = 0.0;
        }
        self.quality_seconds = 0.0;
        self.quality_frames = 0;
    }

    /// The scene target follows the adaptive scale while fog and bloom use
    /// their own fixed fractions of the physical backbuffer.
    fn ensure_scene_size(&mut self, sw: u32, sh: u32) {
        if self.full_size == (sw, sh) && self.scene_size == scene_dims(sw, sh, self.render_scale) {
            return;
        }
        self.full_size = (sw, sh);
        let (w, h) = scene_dims(sw, sh, self.render_scale);
        if self.scene_size != (w, h) {
            self.scene_rt = make_scene_rt(w, h);
            self.reflection_rt = make_scene_rt((w / 3).max(16), (h / 3).max(16));
            self.scene_size = (w, h);
        }
        let (fw, fh) = fog_dims(sw, sh);
        if self.fog_size != (fw, fh) {
            self.fog_rt = make_fog_rt(fw, fh);
            self.fog_size = (fw, fh);
        }
        let (bw, bh) = bloom_dims(sw, sh);
        if self.bloom_size != (bw, bh) {
            self.bloom_a = make_bloom_rt(bw, bh);
            self.bloom_b = make_bloom_rt(bw, bh);
            self.bloom_size = (bw, bh);
        }
    }
}

fn scene_dims(w: u32, h: u32, scale: f32) -> (u32, u32) {
    (
        ((w as f32 * scale).round() as u32).max(16),
        ((h as f32 * scale).round() as u32).max(16),
    )
}

/// The fog buffer runs at two-fifths of the full backbuffer resolution: the
/// march is smooth and low frequency, and the post pass widens it back out
/// with a tent filter.
fn fog_dims(w: u32, h: u32) -> (u32, u32) {
    (((w * 2) / 5).max(8), ((h * 2) / 5).max(8))
}

fn make_scene_rt(w: u32, h: u32) -> RenderTarget {
    let rt = render_target_ex(
        w,
        h,
        RenderTargetParams {
            sample_count: 1,
            depth: true,
        },
    );
    rt.texture.set_filter(FilterMode::Linear);
    rt
}

/// Low-resolution target for the volumetric fog buffer: RGB holds fog colour,
/// alpha holds opacity.
/// Blur buffer for the bloom halo runs at a quarter of the backbuffer in each
/// axis: broad soft glows need no more resolution and it stays nearly free
/// even at 1080p.
fn bloom_dims(w: u32, h: u32) -> (u32, u32) {
    ((w / 4).max(16), (h / 4).max(16))
}

fn make_fog_rt(w: u32, h: u32) -> RenderTarget {
    let rt = render_target_ex(
        w.max(8),
        h.max(8),
        RenderTargetParams {
            sample_count: 1,
            depth: false,
        },
    );
    rt.texture.set_filter(FilterMode::Linear);
    rt
}

fn make_bloom_rt(w: u32, h: u32) -> RenderTarget {
    let rt = render_target_ex(
        w.max(8),
        h.max(8),
        RenderTargetParams {
            sample_count: 1,
            depth: false,
        },
    );
    rt.texture.set_filter(FilterMode::Linear);
    rt
}

// ---------------------------------------------------------------------------
// Player
// ---------------------------------------------------------------------------

struct Player {
    pos: Vec3, // feet position
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    bob_phase: f32,
    bob: f32,
    horizon_speed: f32,
    /// Extra eye height in metres, set only by the `--pose` developer option.
    pose_lift: f32,
}

struct MoveInput {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    sprint: bool,
}

impl Player {
    fn from_world(w: &world::World) -> Player {
        Player {
            pos: vec3(w.spawn.x, w.spawn.y - 1.70, w.spawn.z),
            vel: Vec3::ZERO,
            yaw: -0.30,
            pitch: 0.005,
            bob_phase: 0.0,
            bob: 0.0,
            horizon_speed: 0.0,
            pose_lift: 0.0,
        }
    }

    fn reset(&mut self, w: &world::World) {
        self.pos = vec3(w.spawn.x, w.spawn.y - 1.70, w.spawn.z);
        self.vel = Vec3::ZERO;
        self.yaw = -0.30;
        self.pitch = 0.005;
        self.bob_phase = 0.0;
        self.bob = 0.0;
    }

    fn dir(&self) -> Vec3 {
        let cp = self.pitch.cos();
        vec3(self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp)
    }

    fn right(&self) -> Vec3 {
        vec3(self.yaw.cos(), 0.0, self.yaw.sin())
    }

    fn eye(&self) -> Vec3 {
        let bob_y = (self.bob_phase * 2.0).sin() * 0.042 * self.bob;
        let sway = self.bob_phase.sin() * 0.022 * self.bob;
        self.pos + vec3(0.0, 1.70 + self.pose_lift + bob_y, 0.0) + self.right() * sway
    }

    /// Returns true when a footfall happens on this tick (for footsteps).
    fn update(&mut self, w: &world::World, input: &MoveInput, dt: f32) -> bool {
        let fwd = vec3(self.yaw.sin(), 0.0, -self.yaw.cos());
        let right = vec3(self.yaw.cos(), 0.0, self.yaw.sin());
        let mut wish = Vec3::ZERO;
        if input.forward {
            wish += fwd;
        }
        if input.back {
            wish -= fwd;
        }
        if input.right {
            wish += right;
        }
        if input.left {
            wish -= right;
        }
        let wish = wish.normalize_or_zero();
        let max_speed = if input.sprint { 7.0 } else { 4.0 };
        let target = wish * max_speed;
        let accel = if wish.length_squared() > 0.0 {
            26.0
        } else {
            20.0
        };
        let cur = vec3(self.vel.x, 0.0, self.vel.z);
        let dv = target - cur;
        let dv_len = dv.length();
        let max_step = accel * dt;
        let new_h = if dv_len > max_step {
            cur + dv / dv_len * max_step
        } else {
            target
        };

        let mut nx = self.pos.x + new_h.x * dt;
        let mut nz = self.pos.z + new_h.z * dt;

        for c in &w.colliders {
            let dx = nx - c.x;
            let dz = nz - c.z;
            let rr = c.r + 0.36;
            let d2 = dx * dx + dz * dz;
            if d2 < rr * rr && d2 > 1.0e-6 {
                let d = d2.sqrt();
                let push = rr - d;
                nx += dx / d * push;
                nz += dz / d * push;
            }
        }
        if dt > 1.0e-5 {
            self.vel.x = (nx - self.pos.x) / dt;
            self.vel.z = (nz - self.pos.z) / dt;
        }
        self.pos.x = nx;
        self.pos.z = nz;
        let gy = world::ground_height(nx, nz);
        let k = 1.0 - (-16.0 * dt).exp();
        self.pos.y += (gy - self.pos.y) * k;

        self.horizon_speed = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        let moving = (self.horizon_speed / 3.4).clamp(0.0, 1.25);
        let prev_phase = self.bob_phase;
        self.bob_phase += dt * self.horizon_speed * 1.9;
        self.bob += (moving.min(1.0) - self.bob) * (1.0 - (-8.0 * dt).exp());
        // footfall each pi radians of bob phase
        (prev_phase / std::f32::consts::PI).floor()
            != (self.bob_phase / std::f32::consts::PI).floor()
            && self.horizon_speed > 0.8
    }
}

// ---------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------

struct Game {
    r: Renderer,
    world: world::World,
    snow: snow::SnowSystem,
    gpu: gpu::GpuWorld,
    footprints: Vec<(Vec3, f32, f32)>,
    firewood: firewood::State,
    left_step: bool,
    player: Player,
    look: Look,
    night: bool,
    seed: u32,
    time: f32,
    shader_time: f32,
    snow_dt: f32,
    paused: bool,
    captured: bool,
    just_captured: bool,
    fullscreen: bool,
    hint_time: f32,
    hide_hud: bool,
    audio: Option<audio::AudioBank>,
    toast_time: f32,
    toast_label: &'static str,
    show_fps: bool,
}

impl Game {
    fn new(seed: u32, hide_hud: bool, night: bool) -> Game {
        let t0 = std::time::Instant::now();
        let w = world::World::build(seed);
        eprintln!(
            "[frostfall] world seed {} built in {:.0} ms: {} tiles, {} trees, {} colliders",
            seed,
            t0.elapsed().as_secs_f32() * 1000.0,
            w.tiles.len(),
            w.tree_count,
            w.colliders.len()
        );
        let player = Player::from_world(&w);
        let r = Renderer::new();
        let gpu = gpu::GpuWorld::new(&w);
        Game {
            r,
            gpu,
            snow: snow::SnowSystem::new(seed),
            footprints: Vec::new(),
            firewood: firewood::State::new(),
            left_step: false,
            world: w,
            player,
            look: Look::for_mode(night),
            night,
            seed,
            time: 0.0,
            shader_time: 0.0,
            snow_dt: 1.0 / 60.0,
            paused: false,
            captured: false,
            just_captured: false,
            fullscreen: false,
            hint_time: 0.0,
            hide_hud,
            audio: None,
            toast_time: 0.0,
            toast_label: "",
            show_fps: false,
        }
    }

    /// Current toast label (sound and day/night toggles share the top-centre
    /// toast).
    fn toast(&mut self, label: &'static str) {
        self.toast_label = label;
        self.toast_time = 2.0;
    }

    fn toggle_night(&mut self) {
        self.night = !self.night;
        self.look = Look::for_mode(self.night);
        self.r.shadow_valid = false;
        self.toast(if self.night { "NIGHT" } else { "DAY" });
    }

    fn regen(&mut self) {
        let new_seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223) ^ 0x9e37_79b9;
        let t0 = std::time::Instant::now();
        let w = world::World::build(new_seed);
        eprintln!(
            "[frostfall] world seed {} built in {:.0} ms: {} trees, {} tiles",
            new_seed,
            t0.elapsed().as_secs_f32() * 1000.0,
            w.tree_count,
            w.tiles.len()
        );
        self.gpu.destroy();
        self.gpu = gpu::GpuWorld::new(&w);
        self.world = w;
        self.snow = snow::SnowSystem::new(new_seed);
        self.footprints.clear();
        self.firewood = firewood::State::new();
        self.player.reset(&self.world);
        self.seed = new_seed;
        self.r.shadow_valid = false;
    }

    fn record_step(&mut self) {
        let side = if self.left_step { -0.13 } else { 0.13 };
        self.left_step = !self.left_step;
        let p = self.player.pos + self.player.right() * side;
        if !world::on_ice(p.x, p.z) {
            self.footprints.push((p, self.player.yaw, self.time));
            if self.footprints.len() > 96 {
                self.footprints.remove(0);
            }
        }
    }

    fn capture_mouse(&mut self) {
        set_cursor_grab(true);
        show_mouse(false);
        winmouse::park_cursor();
        self.captured = true;
        self.just_captured = true;
        self.paused = false;
    }

    fn release_mouse(&mut self) {
        self.firewood.reset_interaction();
        set_cursor_grab(false);
        show_mouse(true);
        self.captured = false;
        self.paused = true;
    }

    fn apply_look(&mut self, dx: f32, dy: f32) {
        const SENS: f32 = 0.0023;
        let dx = dx.clamp(-160.0, 160.0);
        let dy = dy.clamp(-160.0, 160.0);
        self.player.yaw += dx * SENS;
        self.player.pitch = (self.player.pitch - dy * SENS).clamp(-1.35, 1.35);
        if self.player.yaw > std::f32::consts::PI {
            self.player.yaw -= TAU;
        } else if self.player.yaw < -std::f32::consts::PI {
            self.player.yaw += TAU;
        }
    }

    // -----------------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------------

    fn render_scene(&mut self) {
        let (pw, ph) = miniquad::window::screen_size();
        let sw = (pw as u32).max(16);
        let sh = (ph as u32).max(16);
        self.r.ensure_scene_size(sw, sh);
        // Size of the (scaled) 3D scene target; the backbuffer is sw x sh.
        let (rw, rh) = self.r.scene_size;

        let sun = self.look.sun;
        let eye = self.player.eye();
        let fwd = self.player.dir();
        let st = self.shader_time;

        // ---------------- Shadow map pass ----------------
        // The light matrix follows the player's position (not the view
        // direction), so turning on the spot never invalidates it, and the
        // 2048^2 packed-depth map is only re-rendered once the player has
        // walked a few metres away from where it was last captured. Between
        // redraws the whole shadow pass is skipped.
        let shadow_half = 52.0;
        let focus = vec3(
            self.player.pos.x,
            world::ground_height(self.player.pos.x, self.player.pos.z) + 2.0,
            self.player.pos.z,
        );
        let moved = vec2(
            focus.x - self.r.shadow_focus.x,
            focus.z - self.r.shadow_focus.z,
        )
        .length();
        if !self.r.shadow_valid || moved > 2.5 {
            let light_vp =
                world::light_view_proj_from(focus, shadow_half, self.r.shadow_dim, self.look.sun);
            self.r.shadow_vp = light_vp;
            self.r.shadow_focus = focus;
            self.r.shadow_valid = true;

            let shadow_cam = Camera3D {
                position: Vec3::ZERO,
                target: vec3(0.0, 0.0, -1.0),
                up: Vec3::Y,
                fovy: 1.0,
                projection: Projection::Orthographics,
                render_target: Some(self.r.shadow_rt.clone()),
                aspect: Some(1.0),
                z_near: 1.0,
                z_far: 400.0,
                ..Default::default()
            };
            set_camera(&shadow_cam);
            clear_background(WHITE);
            self.gpu.shadow(
                self.r.shadow_rt.render_pass.raw_miniquad_id(),
                focus,
                light_vp,
            );
        }
        let light_vp = self.r.shadow_vp;

        // ---------------- Main scene into RT ----------------
        // Vertical FOV: 60 degrees in landscape. Square and portrait windows
        // widen it (to keep a horizontal FOV of at least 70 degrees) up to 90
        // degrees, so a 9:16 display frames the valley instead of telephoto-cropping it.
        let aspect = rw as f32 / rh as f32;
        let min_h_fov = 70f32.to_radians();
        let fovy_portrait = 2.0 * ((min_h_fov * 0.5).tan() / aspect.max(0.05)).atan();
        let fovy = fovy_portrait
            .clamp(60f32.to_radians(), 90f32.to_radians())
            .max(60f32.to_radians());
        // Set shared world uniforms before either the reflection or scene pass.
        let wm = &self.r.world_mat;
        wm.set_uniform("u_cam_pos", eye);
        wm.set_uniform("u_sun_dir", sun);
        wm.set_uniform("u_sun_col", self.look.sun_col);
        wm.set_uniform("u_sky_amb", self.look.sky_amb);
        wm.set_uniform("u_ground_amb", self.look.ground_amb);
        wm.set_uniform("u_fog_cool", self.look.fog_cool);
        wm.set_uniform("u_fog_warm", self.look.fog_warm);
        wm.set_uniform("u_fog_density", self.look.fog_density);
        wm.set_uniform("u_fog_falloff", self.look.fog_falloff);
        wm.set_uniform("u_time", st);
        wm.set_uniform("u_exposure", self.look.exposure);
        wm.set_uniform("u_night", self.look.night);
        wm.set_uniform("u_light_vp", light_vp);
        wm.set_uniform(
            "u_shadow_texel",
            vec2(1.0 / self.r.shadow_dim, 1.0 / self.r.shadow_dim),
        );
        wm.set_uniform("u_shadow_strength", 0.94 - 0.18 * self.look.night);
        let warm_pos = vec3(
            scenery::CABIN_X + 0.55,
            world::ground_height(scenery::CABIN_X, scenery::CABIN_Z) + 2.05,
            scenery::CABIN_Z + 3.10,
        );
        let warm = 5.5 * self.look.night;
        wm.set_uniform("u_warm_pos", warm_pos);
        wm.set_uniform("u_warm_col", vec3(1.0, 0.50, 0.20) * warm);
        let fire_pos = firewood::camp_position() + Vec3::Y * 0.65;
        let fire_power = self.firewood.fire_power();
        wm.set_uniform("u_fire_pos", fire_pos);
        wm.set_uniform("u_fire_power", fire_power);
        wm.set_texture("u_shadow_map", self.r.shadow_rt.texture.clone());
        gl_use_material(&self.r.world_mat);

        let lake_c = vec3(world::LAKE_CX, world::LAKE_Y, world::LAKE_CZ);
        let reflect = eye.distance(lake_c) < 75.0
            && world::sphere_visible(
                lake_c,
                26.0,
                eye,
                fwd,
                (fovy * 0.5).tan().mul_add(aspect, 0.0).atan().cos(),
            );
        let mirror = |p: Vec3| vec3(p.x, 2.0 * world::LAKE_Y - p.y, p.z);
        let reflection_cam = Camera3D {
            position: mirror(eye),
            target: mirror(eye + fwd),
            up: -Vec3::Y,
            fovy,
            projection: Projection::Perspective,
            render_target: Some(self.r.reflection_rt.clone()),
            aspect: Some(aspect),
            z_near: 0.12,
            z_far: 4200.0,
            ..Default::default()
        };
        wm.set_uniform(
            "u_reflect_vp",
            macroquad::camera::Camera::matrix(&reflection_cam),
        );
        wm.set_uniform("u_reflect_enabled", if reflect { 1.0f32 } else { 0.0f32 });
        if reflect {
            set_camera(&reflection_cam);
            clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
            // Reflect nearby trees, trunks, cabin and ground details.
            // The ice shader fills empty pixels with the procedural sky.
            let shadow = self.r.shadow_rt.texture.raw_miniquad_id();
            self.gpu.scene(
                self.r.reflection_rt.render_pass.raw_miniquad_id(),
                macroquad::camera::Camera::matrix(&reflection_cam),
                eye,
                fwd,
                0.0,
                &self.look,
                st,
                light_vp,
                1.0 / self.r.shadow_dim,
                macroquad::camera::Camera::matrix(&reflection_cam),
                false,
                shadow,
                shadow,
                true,
                fire_power,
            );
            gl_use_material(&self.r.world_mat);
            if eye.distance(firewood::camp_position()) < 100.0 {
                let mut fire = scenery::Builder::new();
                fire.campfire(st, fire_power);
                draw_mesh(&fire.mesh);
            }
            set_default_camera();
            gl_use_default_material();
        }
        wm.set_texture("u_reflection", self.r.reflection_rt.texture.clone());
        let scene_cam = Camera3D {
            position: eye,
            target: eye + fwd,
            up: Vec3::Y,
            fovy,
            projection: Projection::Perspective,
            render_target: Some(self.r.scene_rt.clone()),
            aspect: Some(aspect),
            z_near: 0.12,
            z_far: 4200.0,
            ..Default::default()
        };
        set_camera(&scene_cam);
        clear_background(Color::new(0.10, 0.13, 0.22, 1.0));

        // Full-screen sky rays avoid dome clipping and driver-dependent
        // coverage at the edge of the viewport.
        let cam_right = fwd.cross(Vec3::Y).normalize_or_zero();
        let cam_up = cam_right.cross(fwd).normalize_or_zero();
        let tan_half_fov = (fovy * 0.5).tan();
        self.r.sky_mat.set_uniform("u_cam_right", cam_right);
        self.r.sky_mat.set_uniform("u_cam_up", cam_up);
        self.r.sky_mat.set_uniform("u_cam_fwd", fwd);
        self.r.sky_mat.set_uniform("u_tan_half_fov", tan_half_fov);
        self.r.sky_mat.set_uniform("u_aspect", aspect);
        self.r.sky_mat.set_uniform("u_sun_dir", sun);
        self.r.sky_mat.set_uniform("u_fog_cool", self.look.fog_cool);
        self.r.sky_mat.set_uniform("u_fog_warm", self.look.fog_warm);
        self.r.sky_mat.set_uniform("u_time", st);
        self.r.sky_mat.set_uniform("u_exposure", self.look.exposure);
        self.r.sky_mat.set_uniform("u_night", self.look.night);
        gl_use_material(&self.r.sky_mat);
        draw_mesh(&self.r.post_mesh);

        let hfov_half = (fovy * 0.5).tan().mul_add(aspect, 0.0).atan();
        let cos_half = hfov_half.cos();
        let shadow = self.r.shadow_rt.texture.raw_miniquad_id();
        let reflection = self.r.reflection_rt.texture.raw_miniquad_id();
        self.gpu.scene(
            self.r.scene_rt.render_pass.raw_miniquad_id(),
            macroquad::camera::Camera::matrix(&scene_cam),
            eye,
            fwd,
            cos_half,
            &self.look,
            st,
            light_vp,
            1.0 / self.r.shadow_dim,
            macroquad::camera::Camera::matrix(&reflection_cam),
            reflect,
            shadow,
            reflection,
            false,
            fire_power,
        );
        gl_use_material(&self.r.world_mat);
        if eye.distance(lake_c) < 240.0 {
            let birds = scenery::birds(st);
            draw_mesh(&birds);
        }
        if self.look.night > 0.1 && eye.distance(lake_c) < 100.0 {
            let wildlife = scenery::night_wildlife(st);
            draw_mesh(&wildlife);
        }
        let mut supplies = scenery::Builder::new();
        if eye.distance(firewood::camp_position()) < 100.0 {
            supplies.campfire(st, self.firewood.fire_power());
        }
        for ((ix, iz), pos) in
            self.firewood
                .ground_near(eye, self.seed, 22.0, &self.world.colliders)
        {
            supplies.firewood(
                pos.x,
                pos.y,
                (ix as f32 * 0.73 + iz as f32 * 1.31).rem_euclid(TAU),
            );
        }
        for pos in self.world.harvested_near(eye, 65.0) {
            supplies.stump(pos.x, pos.y);
        }
        if !supplies.mesh.indices.is_empty() {
            draw_mesh(&supplies.mesh);
        }
        let mut tracks = scenery::Builder::new();
        for &(p, yaw, born) in &self.footprints {
            let age = (self.time - born) / 90.0;
            if age < 1.0 {
                tracks.footprint(p, yaw, age.clamp(0.0, 1.0));
            }
        }
        if !tracks.mesh.indices.is_empty() {
            draw_mesh(&tracks.mesh);
        }

        // flush the opaque 3D pass
        set_default_camera();
        gl_use_default_material();

        // ---------------- Bloom (quarter resolution) ----------------
        // Bright-pass and downsample the scene, blur it with two separable
        // iterations, then let the post pass add it back as a soft halo.
        {
            let (bw, bh) = self.r.bloom_size;
            let cam_a = Camera2D {
                render_target: Some(self.r.bloom_a.clone()),
                ..Default::default()
            };
            let cam_b = Camera2D {
                render_target: Some(self.r.bloom_b.clone()),
                ..Default::default()
            };
            set_camera(&cam_a);
            let bm = &self.r.bloom_mat;
            bm.set_texture("u_scene", self.r.scene_rt.texture.clone());
            bm.set_uniform("u_texel", vec2(1.0 / rw as f32, 1.0 / rh as f32));
            bm.set_uniform("u_threshold", 0.70 - 0.08 * self.look.night);
            gl_use_material(bm);
            draw_mesh(&self.r.post_mesh);
            let blur = &self.r.bloom_blur_mat;
            let hdir = vec2(1.0 / bw as f32, 0.0);
            let vdir = vec2(0.0, 1.0 / bh as f32);
            for _ in 0..2 {
                set_camera(&cam_b);
                blur.set_texture("u_image", self.r.bloom_a.texture.clone());
                blur.set_uniform("u_dir", hdir);
                gl_use_material(blur);
                draw_mesh(&self.r.post_mesh);
                set_camera(&cam_a);
                blur.set_texture("u_image", self.r.bloom_b.texture.clone());
                blur.set_uniform("u_dir", vdir);
                gl_use_material(blur);
                draw_mesh(&self.r.post_mesh);
            }
            set_default_camera();
            gl_use_default_material();
        }

        // ---------------- Volumetric fog (half resolution) ----------------
        // The scene's alpha channel holds the encoded distance of every opaque
        // pixel; the fog shader marches the low mist layer up to that distance,
        // lighting each sample with a shadow-map lookup for soft sun shafts.
        let fog_cam = Camera2D {
            render_target: Some(self.r.fog_rt.clone()),
            ..Default::default()
        };
        set_camera(&fog_cam);
        {
            let fm = &self.r.fog_mat;
            fm.set_texture("u_scene", self.r.scene_rt.texture.clone());
            fm.set_texture("u_shadow_map", self.r.shadow_rt.texture.clone());
            fm.set_uniform("u_cam_pos", eye);
            fm.set_uniform("u_cam_right", cam_right);
            fm.set_uniform("u_cam_up", cam_up);
            fm.set_uniform("u_cam_fwd", fwd);
            fm.set_uniform("u_tan_half_fov", tan_half_fov);
            fm.set_uniform("u_aspect", aspect);
            fm.set_uniform("u_sun_dir", sun);
            fm.set_uniform("u_fog_cool", self.look.fog_cool);
            fm.set_uniform("u_fog_warm", self.look.fog_warm);
            fm.set_uniform("u_fog_density", self.look.fog_volume);
            fm.set_uniform("u_time", st);
            fm.set_uniform("u_exposure", self.look.exposure);
            fm.set_uniform("u_light_vp", light_vp);
            gl_use_material(fm);
            draw_mesh(&self.r.post_mesh);
        }
        set_default_camera();
        gl_use_default_material();

        // ---------------- Post processing to the backbuffer ----------------
        self.r
            .post_mat
            .set_texture("u_scene", self.r.scene_rt.texture.clone());
        self.r
            .post_mat
            .set_texture("u_fog", self.r.fog_rt.texture.clone());
        // FXAA taps are in scene-target texels (the scene target is upscaled to
        // the backbuffer by this same pass).
        self.r
            .post_mat
            .set_uniform("u_texel", vec2(1.0 / rw as f32, 1.0 / rh as f32));
        self.r.post_mat.set_uniform(
            "u_fog_texel",
            vec2(
                1.0 / self.r.fog_size.0 as f32,
                1.0 / self.r.fog_size.1 as f32,
            ),
        );
        self.r
            .post_mat
            .set_texture("u_bloom", self.r.bloom_a.texture.clone());
        self.r.post_mat.set_uniform(
            "u_bloom_texel",
            vec2(
                1.0 / self.r.bloom_size.0 as f32,
                1.0 / self.r.bloom_size.1 as f32,
            ),
        );
        self.r
            .post_mat
            .set_uniform("u_bloom_amt", 0.55 + 0.35 * self.look.night);
        self.r.post_mat.set_uniform("u_time", st);
        self.r.post_mat.set_uniform("u_night", self.look.night);
        gl_use_material(&self.r.post_mat);
        draw_mesh(&self.r.post_mesh);
        gl_use_default_material();

        // ---------------- Falling snow (final overlay) ----------------
        // Drawn after fog and post so the flakes stay crisp in front of the
        // mist and never disturb the scene's depth-in-alpha channel.
        let snow_mesh = self.snow.update_and_build(
            eye,
            cam_right,
            cam_up,
            fwd,
            sun,
            st,
            self.snow_dt,
            1.0,
            tan_half_fov,
            self.look.night,
        );
        let snow_cam = Camera3D {
            position: eye,
            target: eye + fwd,
            up: Vec3::Y,
            fovy,
            projection: Projection::Perspective,
            render_target: None,
            aspect: Some(aspect),
            z_near: 0.12,
            z_far: 4200.0,
            ..Default::default()
        };
        set_camera(&snow_cam);
        self.r.snow_mat.set_uniform("u_cam_pos", eye);
        self.r
            .snow_mat
            .set_uniform("u_texel", vec2(1.0 / sw as f32, 1.0 / sh as f32));
        self.r
            .snow_mat
            .set_texture("u_scene", self.r.scene_rt.texture.clone());
        gl_use_material(&self.r.snow_mat);
        draw_mesh(snow_mesh);
        let vapour = scenery::vapour(st, eye, fwd, cam_right, cam_up, self.look.night);
        self.r.mist_mat.set_uniform("u_cam_pos", eye);
        self.r
            .mist_mat
            .set_uniform("u_texel", vec2(1.0 / sw as f32, 1.0 / sh as f32));
        self.r
            .mist_mat
            .set_texture("u_scene", self.r.scene_rt.texture.clone());
        gl_use_material(&self.r.mist_mat);
        draw_mesh(&vapour);
        set_default_camera();
        gl_use_default_material();
    }

    fn draw_text_shadow(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        draw_text_ex(
            text,
            x + 1.5,
            y + 1.5,
            TextParams {
                font_size: size,
                color: Color::new(0.01, 0.02, 0.06, color.a * 0.6),
                ..Default::default()
            },
        );
        draw_text_ex(
            text,
            x,
            y,
            TextParams {
                font_size: size,
                color,
                ..Default::default()
            },
        );
    }

    fn draw_spaced(&self, text: &str, x: f32, y: f32, size: u16, spacing: f32, color: Color) {
        let mut cx = x;
        for ch in text.chars() {
            let s = ch.to_string();
            self.draw_text_shadow(&s, cx, y, size, color);
            cx += measure_text(&s, None, size, 1.0).width + spacing;
        }
    }

    fn draw_hud(&self, sw: f32, sh: f32) {
        if self.hide_hud {
            return;
        }
        // Logical pixels. The HUD is laid out against a 1280x700 reference and
        // scaled by the short edge, so 1920x1080 landscape, 1080x1920 portrait
        // and smaller windows all keep the same proportions and readable sizes.
        let s = (sw.min(sh) / 700.0).clamp(0.55, 2.6);
        let px = |v: f32| (v * s).round().max(6.0) as u16;
        let margin = 30.0 * s;

        // title
        self.draw_spaced(
            "FROSTFALL",
            margin,
            46.0 * s,
            px(22.0),
            5.5 * s,
            Color::new(0.96, 0.97, 1.0, 0.90),
        );

        let goal = format!(
            "Firewood  {}   Delivered  {}/{}{}",
            self.firewood.count,
            self.firewood.delivered,
            firewood::GOAL,
            if self.firewood.delivered >= firewood::GOAL {
                "  -  Goal complete"
            } else {
                ""
            }
        );
        self.draw_text_shadow(
            &goal,
            margin,
            73.0 * s,
            px(18.0),
            Color::new(0.98, 0.84, 0.63, 0.95),
        );
        let camp = firewood::camp_position();
        let distance = vec2(camp.x - self.player.pos.x, camp.z - self.player.pos.z).length();
        let status = format!(
            "Campfire  {:.0}m  |  {}",
            distance,
            if self.firewood.fuel > 0.0 {
                "Burning"
            } else {
                "Burned out"
            }
        );
        self.draw_text_shadow(
            &status,
            margin,
            97.0 * s,
            px(16.0),
            Color::new(0.92, 0.88, 0.80, 0.9),
        );
        if !self.paused
            && let Some(target) = self.firewood.target
        {
            let label = match target.kind {
                firewood::Kind::Ground(..) => "E  Collect firewood",
                firewood::Kind::Tree(..) => "Hold E  Chop tree",
                firewood::Kind::Campfire if self.firewood.count == 0 => "Campfire  Bring firewood",
                firewood::Kind::Campfire => "Hold E  Add firewood",
            };
            let size = px(21.0);
            let width = measure_text(label, None, size, 1.0).width;
            self.draw_text_shadow(
                label,
                (sw - width) * 0.5,
                sh * 0.60,
                size,
                Color::new(1.0, 0.94, 0.82, 1.0),
            );
            if self.firewood.progress > 0.0 {
                let w = 140.0 * s;
                let x = (sw - w) * 0.5;
                let y = sh * 0.60 + 8.0 * s;
                draw_rectangle(x, y, w, 4.0 * s, Color::new(0.08, 0.10, 0.15, 0.8));
                draw_rectangle(
                    x,
                    y,
                    w * (self.firewood.progress / target.duration()).clamp(0.0, 1.0),
                    4.0 * s,
                    Color::new(0.95, 0.72, 0.40, 1.0),
                );
            }
        }
        if self.show_fps {
            let label = format!("{:.0} fps", get_fps());
            let w = measure_text(&label, None, px(18.0), 1.0).width;
            self.draw_text_shadow(
                &label,
                sw - w - 28.0 * s,
                42.0 * s,
                px(18.0),
                Color::new(0.94, 0.96, 1.0, 0.82),
            );
        }

        // controls hint fades after a while
        let t = self.hint_time;
        let fade = if self.paused {
            1.0
        } else {
            1.0 - ((t - 13.0) / 2.5).clamp(0.0, 1.0)
        };
        if fade > 0.01 {
            let a = fade * 0.85;
            let col = Color::new(0.93, 0.95, 1.0, a);
            let col2 = Color::new(0.93, 0.95, 1.0, a * 0.78);
            let sound_state = match &self.audio {
                Some(b) if !b.muted => "sound: on",
                Some(_) => "sound: off",
                None => "sound: n/a",
            };
            let line1 = "WASD  walk    Shift  stride    Mouse  look".to_string();
            let line2 = format!("M  {sound_state}    N  night/day    Esc  pause    F3  fps");
            let line3 = "E  collect / chop    F11  fullscreen    R  new forest".to_string();
            let wide2 = format!("{line2}    {line3}");
            let size = px(19.0);
            let gap = 25.0 * s;
            let avail = sw - margin * 2.0;
            if measure_text(&wide2, None, size, 1.0).width <= avail {
                // two-line layout (landscape and most portrait windows)
                let y0 = sh - 62.0 * s;
                self.draw_text_shadow(&line1, margin, y0, size, col);
                self.draw_text_shadow(&wide2, margin, y0 + gap, size, col2);
            } else {
                // three-line stack for narrow windows
                let y0 = sh - 62.0 * s - gap;
                self.draw_text_shadow(&line1, margin, y0, size, col);
                self.draw_text_shadow(&line2, margin, y0 + gap, size, col2);
                self.draw_text_shadow(&line3, margin, y0 + 2.0 * gap, size, col2);
            }
        }

        // mode / sound toggle toast (top centre)
        if self.toast_time > 0.0 {
            let t = self.toast_time;
            let fade_in = ((2.0 - t) / 0.35).clamp(0.0, 1.0);
            let fade_out = (t / 0.6).clamp(0.0, 1.0);
            let a = fade_in.min(fade_out);
            if a > 0.01 {
                let label = self.toast_label;
                let mut total = 0.0;
                let size = px(20.0);
                let spacing = 4.0 * s;
                for ch in label.chars() {
                    total += measure_text(ch.to_string(), None, size, 1.0).width + spacing;
                }
                total -= spacing;
                self.draw_spaced(
                    label,
                    sw * 0.5 - total * 0.5,
                    48.0 * s,
                    size,
                    spacing,
                    Color::new(0.96, 0.97, 1.0, a * 0.92),
                );
            }
        }

        if self.paused {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.015, 0.025, 0.06, 0.55));
            let cx = sw * 0.5;
            let cy = sh * 0.5;
            let title = "PAUSED";
            let size = px(40.0);
            let spacing = 10.0 * s;
            let mut total = 0.0;
            for ch in title.chars() {
                total += measure_text(ch.to_string(), None, size, 1.0).width + spacing;
            }
            total -= spacing;
            self.draw_spaced(
                title,
                cx - total * 0.5,
                cy - 30.0 * s,
                size,
                spacing,
                Color::new(0.97, 0.98, 1.0, 0.95),
            );
            let sub = "Click to step back into the snow";
            let sub_size = px(22.0);
            let dim = measure_text(sub, None, sub_size, 1.0);
            self.draw_text_shadow(
                sub,
                cx - dim.width * 0.5,
                cy + 12.0 * s,
                sub_size,
                Color::new(0.90, 0.93, 1.0, 0.86),
            );
            let sub2 = "R  grow a new forest";
            let sub2_size = px(17.0);
            let dim2 = measure_text(sub2, None, sub2_size, 1.0);
            self.draw_text_shadow(
                sub2,
                cx - dim2.width * 0.5,
                cy + 42.0 * s,
                sub2_size,
                Color::new(0.80, 0.86, 1.0, 0.6),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Main loop
// ---------------------------------------------------------------------------

#[macroquad::main(window_conf)]
async fn main() {
    #[cfg(windows)]
    windesk::hide_owned_console();
    let st = startup();
    let cli = st.cli.clone();
    let seed = cli.seed.unwrap_or(20_261_230);
    let mut game = Game::new(seed, cli.hide_hud, st.night_mode);
    game.hide_hud = cli.hide_hud;
    #[cfg(windows)]
    windesk::set_window_icon();

    let headless_mode = cli.shot.is_some() || cli.bench.is_some();

    // Synthesised sounds are uploaded once; the wind loop starts immediately in
    // interactive mode (or in benchmark mode with --sound) and footstep variants
    // are played as the player steps.
    game.audio = audio::AudioBank::load(!headless_mode || cli.sound).await;

    // initial pose override
    if let Some([x, z, yaw_deg, pitch_deg, lift]) = cli.pose {
        game.player.pos.x = x;
        game.player.pos.z = z;
        game.player.pos.y = world::ground_height(x, z);
        game.player.pose_lift = lift;
        game.player.yaw = yaw_deg.to_radians();
        game.player.pitch = pitch_deg.to_radians();
        // Stream the world to the requested spot before the first frame.
        game.world.teleport(x, z);
        game.gpu.sync_all(&game.world);
        game.r.shadow_valid = false;
    }

    if !headless_mode {
        game.capture_mouse();
    } else {
        show_mouse(false);
    }
    if cli.fullscreen {
        game.fullscreen = true;
    }
    // NOTE: `--size WxH` is applied in `window_conf()` as physical pixels; the
    // window is already created at that size, so no DPI-scaled resize here.

    let mut frame_idx: u32 = 0;
    let mut bench_times: Vec<f32> = Vec::new();
    let mut bench_elapsed = 0.0f32;
    let bench_warmup = 1.5f32;
    let bench_pose = cli.pose;
    let bench_spin = cli.spin;
    let mut bench_over20 = 0usize;
    let mut bench_over33 = 0usize;

    const FIXED_DT: f32 = 1.0 / 60.0;

    loop {
        let raw_dt = get_frame_time() as f32;
        let dt = if headless_mode {
            FIXED_DT
        } else {
            raw_dt.clamp(0.0005, 0.05)
        };

        // -------- time --------
        game.time += dt;
        game.shader_time = match cli.fixed_time {
            Some(t) => t + game.time,
            None => game.time,
        };
        game.snow_dt = dt;
        if !game.paused {
            game.firewood.burn(dt);
        }
        if game.toast_time > 0.0 {
            game.toast_time = (game.toast_time - dt).max(0.0);
        }

        let sw = screen_width();
        let sh = screen_height();

        // -------- input & simulation --------
        if headless_mode {
            if cli.bench.is_some() {
                if let Some([_, _, yaw0, pitch0, _]) = bench_pose {
                    // Hold the requested pose; optionally spin slowly to cover
                    // every direction from this vantage point.
                    if bench_spin {
                        game.player.yaw = yaw0.to_radians() + game.time * 0.55;
                    }
                    game.player.pitch = pitch0.to_radians();
                } else {
                    // scripted stroll: walk forward while sweeping the view left/right
                    let t = game.time;
                    game.player.yaw = 0.02 + (t * 0.42).sin() * 1.05;
                    game.player.pitch = 0.05 + (t * 0.31).cos() * 0.05;
                    let input = MoveInput {
                        forward: true,
                        back: false,
                        left: false,
                        right: false,
                        sprint: false,
                    };
                    let stepped = game.player.update(&game.world, &input, dt);
                    if stepped {
                        game.record_step();
                    }
                    if stepped && cli.sound {
                        let ice = world::on_ice(game.player.pos.x, game.player.pos.z);
                        if let Some(bank) = game.audio.as_mut() {
                            bank.footstep(ice);
                        }
                    }
                }
            }
        } else {
            game.hint_time += dt;
            if is_key_pressed(KeyCode::Escape) {
                if game.paused {
                    game.capture_mouse();
                } else {
                    game.release_mouse();
                }
            }
            if is_key_pressed(KeyCode::F11) {
                game.fullscreen = !game.fullscreen;
                set_fullscreen(game.fullscreen);
            }
            if is_key_pressed(KeyCode::F3) {
                game.show_fps = !game.show_fps;
            }
            if is_key_pressed(KeyCode::R) {
                game.regen();
                if !game.captured {
                    game.paused = true;
                }
            }
            if is_key_pressed(KeyCode::M)
                && let Some(bank) = game.audio.as_mut()
            {
                let muted = bank.toggle_mute();
                game.toast(if muted { "SOUND OFF" } else { "SOUND ON" });
            }
            if is_key_pressed(KeyCode::N) {
                game.toggle_night();
            }
            if game.paused {
                if is_mouse_button_pressed(MouseButton::Left) && game.hint_time > 0.2 {
                    game.capture_mouse();
                }
            } else if game.captured {
                if game.just_captured {
                    game.just_captured = false;
                } else {
                    let (dx, dy) = winmouse::read_and_recenter();
                    game.apply_look(dx, dy);
                }
                let input = MoveInput {
                    forward: is_key_down(KeyCode::W) || is_key_down(KeyCode::Up),
                    back: is_key_down(KeyCode::S) || is_key_down(KeyCode::Down),
                    left: is_key_down(KeyCode::A) || is_key_down(KeyCode::Left),
                    right: is_key_down(KeyCode::D) || is_key_down(KeyCode::Right),
                    sprint: is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift),
                };
                if let Some(target) = game.firewood.update(
                    &game.world,
                    game.player.pos,
                    game.player.dir(),
                    is_key_down(KeyCode::E),
                    dt,
                ) {
                    if target.kind == firewood::Kind::Campfire {
                        let previous = game.firewood.delivered;
                        let amount = game.firewood.deposit();
                        if previous < firewood::GOAL && game.firewood.delivered >= firewood::GOAL {
                            game.toast("FIREWOOD GOAL COMPLETE");
                        } else if amount > 0 {
                            game.toast("CAMPFIRE REFUELED");
                        }
                    }
                    let amount = match target.kind {
                        firewood::Kind::Campfire => 0,
                        firewood::Kind::Ground(..) => 1,
                        firewood::Kind::Tree(..) => {
                            if let Some(key) = game.world.harvest_tree(target.pos) {
                                game.gpu.invalidate(key);
                                game.r.shadow_valid = false;
                                3
                            } else {
                                0
                            }
                        }
                    };
                    game.firewood.count = game.firewood.count.saturating_add(amount);
                    if amount > 0 {
                        game.toast(if amount == 3 {
                            "FIREWOOD +3"
                        } else {
                            "FIREWOOD +1"
                        });
                    }
                }
                let stepped = game.player.update(&game.world, &input, dt);
                if stepped {
                    game.record_step();
                }
                if stepped {
                    let ice = world::on_ice(game.player.pos.x, game.player.pos.z);
                    if let Some(bank) = game.audio.as_mut() {
                        bank.footstep(ice);
                    }
                }
            }
        }

        // -------- stream world tiles around the player --------
        let tile = world::tile_of(game.player.pos.x, game.player.pos.z);
        game.world.update(tile);
        // Upload/evict a small slice of tiles each frame; a new tile in view
        // means the shadow map needs refreshing too.
        if game.gpu.sync(&game.world) {
            game.r.shadow_valid = false;
        }

        // -------- render --------
        // Benchmarks and screenshots retain full quality for reproducibility.
        if !headless_mode && game.time > 3.0 {
            game.r.adapt_quality(raw_dt);
        }
        game.render_scene();
        if !cli.hide_hud {
            set_default_camera();
            game.draw_hud(sw, sh);
        }

        // -------- screenshot / bench --------
        frame_idx += 1;
        if let Some(path) = &cli.shot
            && frame_idx >= cli.frames
        {
            let img = get_screen_data();
            img.export_png(path);
            println!("saved screenshot {} ({}x{})", path, img.width, img.height);
            std::process::exit(0);
        }
        if let Some(dur) = cli.bench {
            if game.time > bench_warmup && raw_dt > 0.0 {
                bench_times.push(raw_dt);
                bench_elapsed += raw_dt;
                if raw_dt > 0.020 {
                    bench_over20 += 1;
                }
                if raw_dt > 1.0 / 30.0 {
                    bench_over33 += 1;
                }
            }
            if bench_elapsed >= dur {
                let mut ts = bench_times.clone();
                ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let n = ts.len().max(1);
                let sum: f32 = ts.iter().sum();
                let avg_fps = n as f32 / sum.max(1e-6);
                let pct = |p: f32| ts[((n as f32 - 1.0) * p).round() as usize];
                let p50 = pct(0.50) * 1000.0;
                let p95 = pct(0.95) * 1000.0;
                let p99 = pct(0.99) * 1000.0;
                let max_ms = ts[n - 1] * 1000.0;
                let (pw, ph) = miniquad::window::screen_size();
                println!(
                    "BENCH seed={} gpu=\"{}\" res={}x{} frames={} dur={:.1}s avg_fps={:.1} p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms (~{:.0} fps 1% low) over20ms={} over33ms={} end=({:.1},{:.1}) yaw={:.2}",
                    seed,
                    gl_renderer_name(),
                    pw as u32,
                    ph as u32,
                    n,
                    bench_elapsed,
                    avg_fps,
                    p50,
                    p95,
                    p99,
                    max_ms,
                    1000.0 / p99.max(0.001),
                    bench_over20,
                    bench_over33,
                    game.player.pos.x,
                    game.player.pos.z,
                    game.player.yaw
                );
                std::process::exit(0);
            }
        }

        next_frame().await;
    }
}
