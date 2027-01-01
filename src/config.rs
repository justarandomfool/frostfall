//! Optional plain-text settings stored in `frostfall.cfg` beside the game
//! executable. Keeping settings outside the binary means the download carries
//! no extra bytes and the file can be edited in any text editor. Every key is
//! optional; missing or malformed values fall back to the built-in defaults.

use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "frostfall.cfg";

/// Commented template written on first interactive run when no config exists.
pub const TEMPLATE: &str = "\
# FROSTFALL settings (frostfall.cfg)
# Lives next to the game executable; edit in any text editor and restart.
# Command-line flags override these values.

# Unlocked frame rate: true renders as fast as the GPU allows (default);
# false syncs to the display refresh rate. Flags: --novsync / --vsync.
unlocked_fps = true

# Night mode: true starts under a moonlit aurora sky; false is the golden
# winter day (default). In game: N toggles. Flags: --night / --day.
night_mode = false
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Render without waiting for display vblank. Default: true.
    pub unlocked_fps: bool,
    /// Start in moonlit night instead of golden day. Default: false.
    pub night_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            unlocked_fps: true,
            night_mode: false,
        }
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" | "enable" | "enabled" => Some(true),
        "false" | "0" | "no" | "off" | "disable" | "disabled" => Some(false),
        _ => None,
    }
}

/// Parse config text. Returns the settings plus human-readable notes for
/// unknown keys or values that could not be understood.
pub fn parse_with_notes(text: &str) -> (Settings, Vec<String>) {
    let mut s = Settings::default();
    let mut notes = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            notes.push(format!("line {}: expected `key = value`", idx + 1));
            continue;
        };
        let key = key.trim().to_ascii_lowercase().replace('-', "_");
        let value = value.trim();
        match key.as_str() {
            "unlocked_fps" => match parse_bool(value) {
                Some(v) => s.unlocked_fps = v,
                None => notes.push(format!(
                    "line {}: unlocked_fps needs true/false, got `{value}`",
                    idx + 1
                )),
            },
            "night_mode" => match parse_bool(value) {
                Some(v) => s.night_mode = v,
                None => notes.push(format!(
                    "line {}: night_mode needs true/false, got `{value}`",
                    idx + 1
                )),
            },
            other => notes.push(format!("line {}: unknown key `{other}`", idx + 1)),
        }
    }
    (s, notes)
}

/// Resolve the config file location: `--noconfig` disables it, `--config`
/// picks an explicit path, otherwise `frostfall.cfg` beside the executable.
pub fn resolve_path(explicit: Option<&str>, no_config: bool) -> Option<PathBuf> {
    if no_config {
        return None;
    }
    if let Some(p) = explicit {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join(FILE_NAME))
}

/// Read settings from `path`. A missing file is created from [`TEMPLATE`] when
/// `write_template` is set (interactive runs only). Any I/O failure is
/// non-fatal: defaults are used and a note is printed.
pub fn load(path: Option<&Path>, write_template: bool) -> Settings {
    let Some(path) = path else {
        return Settings::default();
    };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let (s, notes) = parse_with_notes(&text);
            for n in notes {
                eprintln!("[frostfall] {}: {n}", path.display());
            }
            s
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if write_template {
                match std::fs::write(path, TEMPLATE) {
                    Ok(()) => eprintln!("[frostfall] wrote default settings to {}", path.display()),
                    Err(err) => eprintln!(
                        "[frostfall] no settings file at {} ({err}); using built-in defaults",
                        path.display()
                    ),
                }
            }
            Settings::default()
        }
        Err(e) => {
            eprintln!(
                "[frostfall] could not read {} ({e}); using built-in defaults",
                path.display()
            );
            Settings::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_defaults() {
        let (s, notes) = parse_with_notes(TEMPLATE);
        assert_eq!(s, Settings::default());
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn parses_values_comments_and_notes() {
        let text = "\u{feff}# header\r\nunlocked_fps = false # trailing\r\nnight-mode = YES\r\nbogus = 1\r\nnight_mode = maybe\r\nno equals\r\n";
        let (s, notes) = parse_with_notes(text);
        // The later malformed night_mode keeps the earlier valid value.
        assert!(!s.unlocked_fps);
        assert!(s.night_mode);
        assert_eq!(notes.len(), 3, "{notes:?}");
    }

    #[test]
    fn bool_spellings() {
        for v in ["true", "TRUE", "1", "yes", "on", "enabled"] {
            assert_eq!(parse_bool(v), Some(true), "{v}");
        }
        for v in ["false", "0", "no", "off", "disabled"] {
            assert_eq!(parse_bool(v), Some(false), "{v}");
        }
        assert_eq!(parse_bool("perhaps"), None);
    }

    #[test]
    fn load_writes_template_once_and_reads_values() {
        let dir = std::env::temp_dir().join(format!("frostfall-cfg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        // First run: missing file is created from the template.
        assert_eq!(load(Some(&path), true), Settings::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), TEMPLATE);
        // Existing file is read and never overwritten.
        std::fs::write(&path, "unlocked_fps = no\nnight_mode = on\n").unwrap();
        let s = load(Some(&path), true);
        assert!(!s.unlocked_fps);
        assert!(s.night_mode);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "unlocked_fps = no\nnight_mode = on\n"
        );
        // Headless runs (shots, benchmarks) never write a template.
        let missing = dir.join("missing.cfg");
        assert_eq!(load(Some(&missing), false), Settings::default());
        assert!(!missing.exists());
        // Disabled config (--noconfig) is always defaults.
        assert_eq!(load(None, true), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
