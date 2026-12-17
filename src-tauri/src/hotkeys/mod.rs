#[cfg(target_os = "linux")]
mod cinnamon;
#[cfg(target_os = "linux")]
pub(crate) mod x11;

use tauri::AppHandle;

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

pub fn setup(app: &AppHandle) -> Result<(), String> {
    crate::ipc::start(app.clone())?;

    #[cfg(target_os = "linux")]
    {
        if cinnamon::register()? {
            // The menu guard injects Escape through X11. Cinnamon's own
            // keybindings already work on Wayland, and that X11 path cannot
            // see the Wayland menu.
            if !crate::focus_target::session_is_wayland() {
                x11::start_menu_guard();
            }
            return Ok(());
        }
        return x11::setup(app);
    }

    #[cfg(not(target_os = "linux"))]
    {
        setup_tauri_shortcuts(app)
    }
}

#[cfg(not(target_os = "linux"))]
fn setup_tauri_shortcuts(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    let app_handle = app.clone();
    app.global_shortcut()
        .on_shortcut("Super+V", move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = crate::windows::show_clipboard_panel(
                    &app_handle,
                    crate::windows::ClipboardTab::History,
                );
            }
        })
        .map_err(|e| e.to_string())?;

    let app_handle = app.clone();
    app.global_shortcut()
        .on_shortcut("Super+;", move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let state = app_handle.state::<crate::commands::AppState>();
                if crate::settings::emoji_enabled(&state.settings) {
                    let _ = crate::windows::show_clipboard_panel(
                        &app_handle,
                        crate::windows::ClipboardTab::Emoji,
                    );
                }
            }
        })
        .map_err(|e| e.to_string())?;

    let app_handle = app.clone();
    app.global_shortcut()
        .on_shortcut("Super+Shift+S", move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = crate::windows::show_snip_toolbar(&app_handle);
            }
        })
        .map_err(|e| e.to_string())?;

    Ok(())
}