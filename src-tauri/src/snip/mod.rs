mod capture_wayland;
pub mod capture_x11;

pub use capture_x11::{CaptureResult, WindowInfo};

pub fn list_windows() -> Result<Vec<WindowInfo>, capture_x11::CaptureError> {
    if crate::focus_target::session_is_wayland() {
        capture_wayland::list_windows()
    } else {
        capture_x11::list_windows()
    }
}

pub fn capture_fullscreen() -> Result<CaptureResult, capture_x11::CaptureError> {
    if crate::focus_target::session_is_wayland() {
        capture_wayland::capture_fullscreen()
    } else {
        capture_x11::capture_fullscreen()
    }
}

pub fn capture_window(window_id: u32) -> Result<CaptureResult, capture_x11::CaptureError> {
    if crate::focus_target::session_is_wayland() {
        capture_wayland::capture_window(window_id)
    } else {
        capture_x11::capture_window(window_id)
    }
}

pub fn capture_region(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<CaptureResult, capture_x11::CaptureError> {
    if crate::focus_target::session_is_wayland() {
        capture_wayland::capture_region(x, y, width, height)
    } else {
        capture_x11::capture_region(x, y, width, height)
    }
}