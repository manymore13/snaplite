use directories::{ProjectDirs, UserDirs};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    /// Global shortcut to trigger screenshot (e.g. "Alt+A", "Ctrl+Shift+A", "F1").
    pub hotkey: String,
    /// Optional default directory for saving screenshots.
    pub save_dir: Option<PathBuf>,
    /// Default image format when saving ("png" or "jpg").
    pub default_format: String,
    /// Block size (in physical pixels) for mosaic tool.
    pub mosaic_block_size: u32,
    /// Whether to display the pixel magnifier loupe while selecting.
    pub show_magnifier: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "Alt+A".to_string(),
            save_dir: None,
            default_format: "png".to_string(),
            mosaic_block_size: 12,
            show_magnifier: true,
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        ProjectDirs::from("io", "snaplite", "SnapLite")
            .map(|d| d.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn config_file_path() -> PathBuf {
        Self::config_dir().join("config.toml")
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_file_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(cfg) = toml::from_str::<AppConfig>(&text) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
        let serialized =
            toml::to_string_pretty(self).map_err(|e| format!("Failed to serialize config: {e}"))?;
        let header = "# SnapLite 配置文件\n# 支持在托盘「设置」界面直接修改并实时生效\n\n";
        fs::write(Self::config_file_path(), format!("{header}{serialized}"))
            .map_err(|e| format!("Failed to write config file: {e}"))
    }

    pub fn resolved_save_dir(&self) -> PathBuf {
        if let Some(dir) = &self.save_dir {
            if dir.exists() {
                return dir.clone();
            }
        }
        if let Some(user_dirs) = UserDirs::new() {
            if let Some(pics) = user_dirs.picture_dir() {
                return pics.to_path_buf();
            }
            if let Some(desktop) = user_dirs.desktop_dir() {
                return desktop.to_path_buf();
            }
        }
        PathBuf::from(".")
    }
}

/// Fallback hotkeys tried in order when the configured hotkey is occupied by another app.
pub const FALLBACK_HOTKEYS: [&str; 3] = ["F1", "Ctrl+Alt+A", "Ctrl+Shift+A"];

/// Format a winit key press into a normalized hotkey string (e.g. "Ctrl+Shift+A", "F1").
/// Returns `None` if only modifier keys were pressed or key is unsupported.
pub fn format_hotkey_from_key(
    ctrl: bool,
    alt: bool,
    shift: bool,
    super_key: bool,
    key_name: &str,
) -> Option<String> {
    let upper = key_name.trim().to_ascii_uppercase();
    // Validate that the main key is supported.
    if parse_key_code(&upper).is_err() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    if super_key {
        parts.push("Win");
    }
    // Single alphanumeric keys without modifiers would break typing; require modifier unless F1-F12/PrintScreen.
    let is_fn_or_prtsc = upper.starts_with('F') && upper.len() >= 2
        || upper == "PRINTSCREEN"
        || upper == "PRTSC";
    if parts.is_empty() && !is_fn_or_prtsc {
        return None;
    }
    parts.push(&upper);
    Some(parts.join("+"))
}

pub fn parse_hotkey(spec: &str) -> Result<HotKey, String> {
    let mut modifiers = Modifiers::empty();
    let mut key_code: Option<Code> = None;

    for raw in spec.split('+') {
        let part = raw.trim().to_ascii_uppercase();
        if part.is_empty() {
            continue;
        }
        match part.as_str() {
            "ALT" | "OPTION" => modifiers |= Modifiers::ALT,
            "CTRL" | "CONTROL" => modifiers |= Modifiers::CONTROL,
            "SHIFT" => modifiers |= Modifiers::SHIFT,
            "SUPER" | "META" | "CMD" | "WIN" => modifiers |= Modifiers::SUPER,
            other => {
                if key_code.is_some() {
                    return Err(format!("Duplicate key in hotkey: {spec}"));
                }
                key_code = Some(parse_key_code(other)?);
            }
        }
    }

    let code = key_code.ok_or_else(|| format!("Missing main key in hotkey: {spec}"))?;
    let mods = if modifiers.is_empty() {
        None
    } else {
        Some(modifiers)
    };
    Ok(HotKey::new(mods, code))
}

fn parse_key_code(key: &str) -> Result<Code, String> {
    match key {
        "A" => Ok(Code::KeyA),
        "B" => Ok(Code::KeyB),
        "C" => Ok(Code::KeyC),
        "D" => Ok(Code::KeyD),
        "E" => Ok(Code::KeyE),
        "F" => Ok(Code::KeyF),
        "G" => Ok(Code::KeyG),
        "H" => Ok(Code::KeyH),
        "I" => Ok(Code::KeyI),
        "J" => Ok(Code::KeyJ),
        "K" => Ok(Code::KeyK),
        "L" => Ok(Code::KeyL),
        "M" => Ok(Code::KeyM),
        "N" => Ok(Code::KeyN),
        "O" => Ok(Code::KeyO),
        "P" => Ok(Code::KeyP),
        "Q" => Ok(Code::KeyQ),
        "R" => Ok(Code::KeyR),
        "S" => Ok(Code::KeyS),
        "T" => Ok(Code::KeyT),
        "U" => Ok(Code::KeyU),
        "V" => Ok(Code::KeyV),
        "W" => Ok(Code::KeyW),
        "X" => Ok(Code::KeyX),
        "Y" => Ok(Code::KeyY),
        "Z" => Ok(Code::KeyZ),
        "0" => Ok(Code::Digit0),
        "1" => Ok(Code::Digit1),
        "2" => Ok(Code::Digit2),
        "3" => Ok(Code::Digit3),
        "4" => Ok(Code::Digit4),
        "5" => Ok(Code::Digit5),
        "6" => Ok(Code::Digit6),
        "7" => Ok(Code::Digit7),
        "8" => Ok(Code::Digit8),
        "9" => Ok(Code::Digit9),
        "F1" => Ok(Code::F1),
        "F2" => Ok(Code::F2),
        "F3" => Ok(Code::F3),
        "F4" => Ok(Code::F4),
        "F5" => Ok(Code::F5),
        "F6" => Ok(Code::F6),
        "F7" => Ok(Code::F7),
        "F8" => Ok(Code::F8),
        "F9" => Ok(Code::F9),
        "F10" => Ok(Code::F10),
        "F11" => Ok(Code::F11),
        "F12" => Ok(Code::F12),
        "PRINTSCREEN" | "PRTSC" => Ok(Code::PrintScreen),
        _ => Err(format!("Unsupported key: {key}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_toml() {
        let cfg = AppConfig {
            hotkey: "Ctrl+Shift+A".into(),
            save_dir: Some(PathBuf::from("/tmp")),
            default_format: "jpg".into(),
            mosaic_block_size: 16,
            show_magnifier: false,
        };
        let toml_str = toml::to_string(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn parse_valid_hotkeys() {
        assert!(parse_hotkey("Alt+A").is_ok());
        assert!(parse_hotkey("Ctrl+Shift+S").is_ok());
        assert!(parse_hotkey("F1").is_ok());
        assert!(parse_hotkey("Alt+").is_err());
        assert!(parse_hotkey("UnknownKey").is_err());
        assert_eq!(
            format_hotkey_from_key(true, true, false, false, "a"),
            Some("Ctrl+Alt+A".to_string())
        );
        assert_eq!(format_hotkey_from_key(false, false, false, false, "a"), None);
        assert_eq!(
            format_hotkey_from_key(false, false, false, false, "F1"),
            Some("F1".to_string())
        );
    }
}
