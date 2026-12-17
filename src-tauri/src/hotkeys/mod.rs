#[cfg(target_os = "linux")]
mod cinnamon;
#[cfg(target_os = "linux")]
pub(crate) mod x11;

/// Register Super+V, Super+;, and Super+Shift+S with Cinnamon. No webview.
pub fn register_cinnamon() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if cinnamon::register()? {
            return Ok(());
        }
        return Err("Cinnamon keybindings are unavailable".into());
    }
    #[cfg(not(target_os = "linux"))]
    Err("Cinnamon keybindings are Linux-only".into())
}

pub(crate) fn spawn_grabs(on_action: impl Fn(x11::HotkeyAction) + Send + 'static) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        return x11::spawn_grabs(on_action);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = on_action;
        Err("X11 hotkeys are Linux-only".into())
    }
}

