use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub emoji_tab_enabled: bool,
    /// Offline emoji art: "google", "fluent", or "system".
    #[serde(default = "default_emoji_style")]
    pub emoji_style: String,
    /// Most recently used emoji, newest first. At most six.
    #[serde(default)]
    pub recent_emoji: Vec<String>,
    /// Distance from the right and bottom screen edges. Empty until the panel is dragged.
    #[serde(default)]
    pub panel_margin_right: Option<i32>,
    #[serde(default)]
    pub panel_margin_bottom: Option<i32>,
}

fn default_true() -> bool {
    true
}

fn default_emoji_style() -> String {
    "google".to_string()
}

pub fn normalize_emoji_style(style: &str) -> String {
    match style {
        "fluent" | "system" => style.to_string(),
        _ => "google".to_string(),
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            emoji_tab_enabled: true,
            emoji_style: default_emoji_style(),
            recent_emoji: Vec::new(),
            panel_margin_right: None,
            panel_margin_bottom: None,
        }
    }
}

pub fn remember_panel_position(settings: &Arc<Mutex<AppSettings>>, right: i32, bottom: i32) {
    let Ok(mut guard) = settings.lock() else {
        return;
    };
    guard.panel_margin_right = Some(right.max(0));
    guard.panel_margin_bottom = Some(bottom.max(0));
    let _ = save(&guard);
}

pub fn remember_emoji(settings: &Arc<Mutex<AppSettings>>, ch: &str) {
    let Ok(mut guard) = settings.lock() else {
        return;
    };
    guard.recent_emoji.retain(|item| item != ch);
    guard.recent_emoji.insert(0, ch.to_string());
    guard.recent_emoji.truncate(6);
    let _ = save(&guard);
}

pub fn settings_path() -> PathBuf {
    settings_path_in(
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("clipnpaste"),
    )
}

pub fn settings_path_in(data_dir: PathBuf) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn load() -> AppSettings {
    load_from(&settings_path())
}

pub fn load_from(path: &std::path::Path) -> AppSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save(settings: &AppSettings) -> Result<(), String> {
    save_to(&settings_path(), settings)
}

pub fn save_to(path: &std::path::Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn emoji_enabled(settings: &Arc<Mutex<AppSettings>>) -> bool {
    settings
        .lock()
        .map(|current| current.emoji_tab_enabled)
        .unwrap_or(true)
}

pub fn get_locked(settings: &Arc<Mutex<AppSettings>>) -> AppSettings {
    settings
        .lock()
        .map(|current| current.clone())
        .unwrap_or_default()
}

pub fn open_keyboard_shortcuts() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if is_cinnamon() {
            return spawn_settings("cinnamon-settings", &["keyboard", "--tab", "shortcuts"]);
        }
        if command_exists("gnome-control-center") {
            return spawn_settings("gnome-control-center", &["keyboard"]);
        }
        return Err(
            "Keyboard shortcut settings are only available on Cinnamon or GNOME desktops."
                .to_string(),
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        Err("Keyboard shortcut settings are only available on Linux.".to_string())
    }
}

/// Project homepage (GitHub). Opened only via this fixed URL from Settings.
pub const PROJECT_PAGE_URL: &str = "https://github.com/LinkofHyrule89/ClipnPaste";

pub fn open_project_page() -> Result<(), String> {
    open_url(PROJECT_PAGE_URL)
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if command_exists("xdg-open") {
            Command::new("xdg-open")
                .arg(url)
                .spawn()
                .map_err(|e| format!("failed to open browser: {e}"))?;
            return Ok(());
        }
        return Err("xdg-open not found; cannot open the project page.".into());
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = url;
        Err("Opening the project page is only supported on Linux.".into())
    }
}

#[cfg(target_os = "linux")]
fn is_cinnamon() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|desktop| desktop.to_ascii_lowercase().contains("cinnamon"))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn command_exists(command: &str) -> bool {
    Command::new("which")
        .arg(command)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn spawn_settings(command: &str, args: &[&str]) -> Result<(), String> {
    Command::new(command)
        .args(args)
        .spawn()
        .map_err(|e| format!("failed to open keyboard settings: {e}"))?;
    Ok(())
}

pub fn init_settings() -> Arc<Mutex<AppSettings>> {
    Arc::new(Mutex::new(load()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path_in(dir.path().to_path_buf());
        let settings = load_from(&path);
        assert!(settings.emoji_tab_enabled);
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_path_in(dir.path().to_path_buf());
        let original = AppSettings {
            emoji_tab_enabled: false,
            emoji_style: "fluent".to_string(),
            recent_emoji: vec!["😀".to_string()],
            panel_margin_right: Some(40),
            panel_margin_bottom: Some(80),
        };
        save_to(&path, &original).unwrap();
        let loaded = load_from(&path);
        assert!(!loaded.emoji_tab_enabled);
        assert_eq!(loaded.emoji_style, "fluent");
        assert_eq!(loaded.recent_emoji, vec!["😀".to_string()]);
        assert_eq!(loaded.panel_margin_right, Some(40));
        assert_eq!(loaded.panel_margin_bottom, Some(80));
    }

    #[test]
    fn serde_defaults_partial_json() {
        let partial = r#"{"emojiTabEnabled":false}"#;
        let settings: AppSettings = serde_json::from_str(partial).unwrap();
        assert!(!settings.emoji_tab_enabled);
        assert_eq!(settings.emoji_style, "google");
    }

    #[test]
    fn keeps_emoji_style_and_ignores_gif() {
        let partial = r#"{"emojiTabEnabled":true,"gifTabEnabled":false,"emojiStyle":"fluent"}"#;
        let settings: AppSettings = serde_json::from_str(partial).unwrap();
        assert!(settings.emoji_tab_enabled);
        assert_eq!(settings.emoji_style, "fluent");
    }
}