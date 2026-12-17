//! Screen capture through Cinnamon's Wayland screenshot service.
//!
//! `org.cinnamon.Screenshot.ScreenshotArea` expects logical pixels and
//! multiplies them by `global.ui_scale`. The snip overlay sends physical
//! pixels, so region captures divide by the monitor scale first.

use std::process::{Command, Stdio};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::ImageEncoder;

use super::capture_x11::{CaptureError, CaptureResult, WindowInfo};

const HELPER: &str = r#"
import json, os, sys, tempfile
import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

def proxy(name, path, iface):
    return Gio.DBusProxy.new_for_bus_sync(
        Gio.BusType.SESSION, Gio.DBusProxyFlags.NONE, None, name, path, iface, None)

def window_list():
    p = proxy("org.cinnamon.Muffin.Debug", "/org/cinnamon/Muffin/Debug", "org.cinnamon.Muffin.Debug")
    data = p.call_sync("ListWindows", None, Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
    return data

def cmd_list():
    out = []
    for w in window_list():
        if not w.get("mapped") or w.get("hidden"):
            continue
        if int(w.get("window-type") or 0) != 0:
            continue
        title = w.get("title") or ""
        app = w.get("app-name") or w.get("wm-class") or ""
        blob = (app + " " + title).lower()
        if "clipnpaste" in blob:
            continue
        if not title and not app:
            continue
        wid = int(w.get("id") or 0)
        if wid <= 0 or wid > 0xFFFFFFFF:
            continue
        out.append({"id": wid, "title": title, "appName": app})
    print(json.dumps(out))

def cmd_scale():
    scales = []
    for w in window_list():
        if w.get("mapped"):
            scales.append(float(w.get("monitor-scale") or 1))
    scale = int(round(max(scales))) if scales else 1
    print(max(scale, 1))

def cmd_shot(kind, args):
    p = proxy("org.cinnamon.Screenshot", "/org/cinnamon/Screenshot", "org.cinnamon.Screenshot")
    fd, path = tempfile.mkstemp(prefix="clipnpaste-", suffix=".png")
    os.close(fd)
    if kind == "fullscreen":
        method, params = "Screenshot", GLib.Variant("(bsb)", (False, path, False))
    elif kind == "window":
        method, params = "ScreenshotWindowById", GLib.Variant("(tbbsb)", (int(args[0]), True, False, path, False))
    elif kind == "area":
        x, y, w, h = (int(args[0]), int(args[1]), int(args[2]), int(args[3]))
        method, params = "ScreenshotArea", GLib.Variant("(iiiibsb)", (x, y, w, h, False, path, False))
    else:
        sys.exit(2)
    result = p.call_sync(method, params, Gio.DBusCallFlags.NONE, 20000, None).unpack()
    if not result or not result[0]:
        sys.exit(1)
    print(result[1] or path)

op = sys.argv[1]
if op == "list":
    cmd_list()
elif op == "scale":
    cmd_scale()
elif op == "shot":
    cmd_shot(sys.argv[2], sys.argv[3:])
else:
    sys.exit(2)
"#;

pub fn ui_scale() -> i32 {
    helper(&["scale"])
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .filter(|scale| *scale >= 1)
        .unwrap_or(1)
}

pub fn list_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    let text = helper(&["list"])?;
    let raw: Vec<WindowRecord> =
        serde_json::from_str(&text).map_err(|e| CaptureError::Message(e.to_string()))?;
    let mut result = raw
        .into_iter()
        .map(|window| WindowInfo {
            id: window.id,
            title: window.title,
            app_name: window.app_name,
        })
        .collect::<Vec<_>>();
    result.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(result)
}

pub fn capture_fullscreen() -> Result<CaptureResult, CaptureError> {
    let path = helper(&["shot", "fullscreen"])?;
    load_png(path.trim())
}

pub fn capture_window(window_id: u32) -> Result<CaptureResult, CaptureError> {
    let path = helper(&["shot", "window", &window_id.to_string()])?;
    load_png(path.trim())
}

pub fn capture_region(x: i32, y: i32, width: u32, height: u32) -> Result<CaptureResult, CaptureError> {
    let scale = ui_scale();
    let (x, y, width, height) = to_logical(x, y, width, height, scale);
    let path = helper(&[
        "shot",
        "area",
        &x.to_string(),
        &y.to_string(),
        &width.to_string(),
        &height.to_string(),
    ])?;
    load_png(path.trim())
}

pub fn to_logical(x: i32, y: i32, width: u32, height: u32, scale: i32) -> (i32, i32, u32, u32) {
    if scale <= 1 {
        return (x, y, width.max(1), height.max(1));
    }
    let scale = scale as i32;
    let x = x.div_euclid(scale);
    let y = y.div_euclid(scale);
    let width = ((width as i32).div_euclid(scale)).max(1) as u32;
    let height = ((height as i32).div_euclid(scale)).max(1) as u32;
    (x, y, width, height)
}

#[derive(serde::Deserialize)]
struct WindowRecord {
    id: u32,
    title: String,
    #[serde(rename = "appName")]
    app_name: String,
}

fn helper(args: &[&str]) -> Result<String, CaptureError> {
    let mut child = Command::new("python3")
        .arg("-c")
        .arg(HELPER)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CaptureError::Message(format!("python3 unavailable: {e}")))?;
    let _ = child.stdin.take();
    let output = child
        .wait_with_output()
        .map_err(|e| CaptureError::Message(e.to_string()))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(CaptureError::Message(if err.is_empty() {
            "Cinnamon screenshot call failed".into()
        } else {
            err
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn load_png(path: &str) -> Result<CaptureResult, CaptureError> {
    let image = image::open(path)
        .map_err(|e| CaptureError::Message(e.to_string()))?
        .to_rgba8();
    let _ = std::fs::remove_file(path);
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err(CaptureError::Message("Empty capture".into()));
    }
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| CaptureError::Message(e.to_string()))?;
    Ok(CaptureResult {
        png_base64: STANDARD.encode(png_bytes),
        width,
        height,
        saved_path: None,
    })
}

#[cfg(test)]
mod tests {
    use super::to_logical;

    #[test]
    fn logical_coords_divide_by_integer_scale() {
        assert_eq!(to_logical(200, 100, 40, 20, 2), (100, 50, 20, 10));
        assert_eq!(to_logical(5, 5, 3, 1, 1), (5, 5, 3, 1));
    }
}
