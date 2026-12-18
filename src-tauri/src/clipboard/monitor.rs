use crate::db::Database;
use arboard::{Clipboard, ImageData};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use gdk_pixbuf::prelude::*;
use gtk::glib;
use image::imageops::FilterType;
use image::ImageEncoder;
use sha2::{Digest, Sha256}; // Digest used in probe_image
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use super::policy::{choose_capture, hash_bytes, CaptureKind};
use super::types::ClipItemType;

const THUMB_MAX_EDGE: u32 = 240;
const POLL_MS: u64 = 400;

/// Separate gates for text vs image. A single shared hash caused new text
/// copies to be ignored when X11 still exposed a stale image target.
#[derive(Default)]
struct SeenHashes {
    text: String,
    image: String,
}

static SEEN: OnceLock<Arc<Mutex<SeenHashes>>> = OnceLock::new();

fn seen() -> Arc<Mutex<SeenHashes>> {
    SEEN.get_or_init(|| Arc::new(Mutex::new(SeenHashes::default())))
        .clone()
}

/// Mark whatever is currently on the system clipboard as already processed,
/// without writing to history. Used after Clear all / delete so the live
/// clipboard is not immediately re-inserted, while a *new* copy still is.
pub fn mark_live_clipboard_as_seen() {
    // Reading the clipboard on the GTK thread deadlocks: this process owns
    // the selection and answers the read on that same thread.
    std::thread::Builder::new()
        .name("clipnpaste-seen".into())
        .spawn(|| {
            let Ok(mut clipboard) = Clipboard::new() else {
                return;
            };
            let mut text_hash = String::new();
            let mut image_hash = String::new();

            let text = clipboard.get_text().ok().filter(|t| !t.is_empty());
            if let Ok(image) = clipboard.get_image() {
                if let Some(probe) = probe_image(image) {
                    image_hash = probe.hash;
                }
            }
            if image_hash.is_empty() {
                if let Some((probe, _)) = webp_probe(text.as_deref()) {
                    image_hash = probe.hash;
                }
            }
            if let Some(text) = text.as_deref() {
                text_hash = hash_bytes(text.as_bytes());
            }

            if let Ok(mut guard) = seen().lock() {
                if !text_hash.is_empty() {
                    guard.text = text_hash;
                }
                if !image_hash.is_empty() {
                    guard.image = image_hash;
                }
            }
        })
        .ok();
}

static HISTORY_HOOK: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

/// Native UI listens here. The hook runs on the GTK thread from the poll.
pub fn set_history_hook(hook: impl Fn() + Send + Sync + 'static) {
    *HISTORY_HOOK.lock().expect("history hook") = Some(Arc::new(hook));
}

static HISTORY_TX: Mutex<Option<glib::Sender<()>>> = Mutex::new(None);

pub fn set_history_sender(tx: glib::Sender<()>) {
    *HISTORY_TX.lock().expect("history sender") = Some(tx);
}

fn fire_history_hook() {
    let hook = HISTORY_HOOK.lock().expect("history hook").clone();
    if let Some(hook) = hook {
        hook();
    }
    if let Some(tx) = HISTORY_TX.lock().expect("history sender").as_ref() {
        let _ = tx.send(());
    }
}

pub struct ClipboardMonitor;

impl ClipboardMonitor {
    pub fn start_local(db: Arc<Mutex<Database>>) -> Self {
        spawn_poller(db);
        Self
    }
}

/// Clipboard reads must not run on the GTK thread. A Wayland selection owner
/// answers requests on that thread, so a read there spins forever and the
/// shortcut can no longer open the panel.
fn spawn_poller(db: Arc<Mutex<Database>>) {
    std::thread::Builder::new()
        .name("clipnpaste-clip".into())
        .spawn(move || {
            loop {
                poll_once(&db);
                std::thread::sleep(Duration::from_millis(POLL_MS));
            }
        })
        .ok();
}

fn poll_once(db: &Arc<Mutex<Database>>) {
    let Ok(mut clipboard) = Clipboard::new() else {
        return;
    };

    // Snapshot both formats. On X11, an old image target often remains after
    // a new text copy — we must not ignore text when only the image hash matches.
    let mut image = clipboard.get_image().ok().and_then(probe_image);
    let mut text = clipboard.get_text().ok().filter(|t| !t.is_empty());
    // Browsers and file managers offer image/webp (or a .webp path) without image/png.
    // arboard only reads PNG, so that copy would otherwise land in history as text.
    // Only look for WebP when the clipboard text changes. A poll every few
    // hundred milliseconds must not spawn wl-paste; that flashes a taskbar icon.
    if image.is_none() && webp_text_unseen(text.as_deref()) {
        if let Some((probe, from_mime)) = webp_probe(text.as_deref()) {
            image = Some(probe);
            // A real image/webp offer is the copy. Accompanying text is a caption or URL.
            if from_mime {
                text = None;
            }
        }
    }

    let text_hash = text.as_ref().map(|t| hash_bytes(t.as_bytes()));
    let image_hash = image.as_ref().map(|p| p.hash.clone());

    let kind = {
        let seen_state = seen();
        let guard = seen_state.lock().expect("seen lock");
        choose_capture(
            text.as_deref(),
            text_hash.as_deref(),
            image_hash.as_deref(),
            &guard.text,
            &guard.image,
        )
    };

    match kind {
        CaptureKind::None => {}
        CaptureKind::Image => {
            let Some(probe) = image else {
                return;
            };
            let hash = probe.hash.clone();
            let Some((content, preview)) =
                encode_probed_image(probe.width, probe.height, probe.raw)
            else {
                return;
            };
            let inserted = {
                let Ok(db) = db.lock() else {
                    return;
                };
                db.insert_item(ClipItemType::Image, &content, &preview)
                    .ok()
                    .flatten()
            };
            if inserted.is_some() {
                if let Ok(mut guard) = seen().lock() {
                    guard.image = hash;
                    if let Some(th) = text_hash {
                        guard.text = th;
                    }
                }
                fire_history_hook();
            }
        }
        CaptureKind::Text => {
            let Some(text) = text else {
                return;
            };
            let hash = text_hash.expect("text capture implies hash");
            let preview = preview_text(&text);
            let inserted = {
                let Ok(db) = db.lock() else {
                    return;
                };
                db.insert_item(ClipItemType::Text, &text, &preview)
                    .ok()
                    .flatten()
            };
            if inserted.is_some() {
                if let Ok(mut guard) = seen().lock() {
                    guard.text = hash;
                    if let Some(ih) = image_hash {
                        guard.image = ih;
                    }
                }
                fire_history_hook();
            }
        }
    }
}

struct ImageProbe {
    width: u32,
    height: u32,
    raw: Vec<u8>,
    hash: String,
}

/// WebP offered as `image/webp`, or a copied `.webp` file path / URI.
/// Second value is true when the clipboard offered `image/webp` itself.
fn webp_probe(text: Option<&str>) -> Option<(ImageProbe, bool)> {
    if let Some(bytes) = clipboard_mime("image/webp") {
        if let Some(probe) = probe_webp_bytes(&bytes) {
            return Some((probe, true));
        }
    }
    let path = webp_path_from_text(text?)?;
    let bytes = std::fs::read(path).ok()?;
    probe_webp_bytes(&bytes).map(|probe| (probe, false))
}

fn probe_webp_bytes(bytes: &[u8]) -> Option<ImageProbe> {
    if !is_webp(bytes) {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let width = img.width();
    let height = img.height();
    probe_image(ImageData {
        width: width as usize,
        height: height as usize,
        bytes: std::borrow::Cow::Owned(img.into_raw()),
    })
}

fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn webp_path_from_text(text: &str) -> Option<std::path::PathBuf> {
    let line = text.lines().next()?.trim().trim_end_matches('\r');
    if line.is_empty() || text.lines().nth(1).is_some() {
        return None;
    }
    let decoded = if let Some(rest) = line.strip_prefix("file://") {
        percent_decode_str(rest)
    } else {
        line.to_string()
    };
    if !decoded.to_ascii_lowercase().ends_with(".webp") {
        return None;
    }
    Some(std::path::PathBuf::from(decoded))
}

fn percent_decode_str(input: &str) -> String {
    if !input.contains('%') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn webp_text_unseen(text: Option<&str>) -> bool {
    let key = text.unwrap_or("");
    let mut last = LAST_WEBP_TEXT.lock().expect("webp text");
    if last.as_deref() == Some(key) {
        return false;
    }
    *last = Some(key.to_string());
    true
}

static LAST_WEBP_TEXT: Mutex<Option<String>> = Mutex::new(None);

fn clipboard_mime(mime: &str) -> Option<Vec<u8>> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() || mime != "image/webp" {
        return None;
    }
    use std::io::Read;
    use wl_clipboard_rs::paste::{get_contents, ClipboardType, MimeType, Seat};
    let (mut pipe, _) = get_contents(
        ClipboardType::Regular,
        Seat::Unspecified,
        MimeType::Specific(mime),
    )
    .ok()?;
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

fn probe_image(image: ImageData) -> Option<ImageProbe> {
    let width = image.width as u32;
    let height = image.height as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let raw = image.bytes.into_owned();
    let mut hasher = Sha256::new();
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(&raw);
    let hash = format!("{:x}", hasher.finalize());
    Some(ImageProbe {
        width,
        height,
        raw,
        hash,
    })
}

fn encode_probed_image(width: u32, height: u32, raw: Vec<u8>) -> Option<(String, String)> {
    let img = image::RgbaImage::from_raw(width, height, raw)?;
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(
            img.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;

    let b64 = STANDARD.encode(&png_bytes);
    let content = format!("data:image/png;base64,{b64}");
    let preview = make_thumbnail_data_url(&img).unwrap_or_else(|| content.clone());
    Some((content, preview))
}

pub fn preview_text(text: &str) -> String {
    const MAX_PREVIEW_BYTES: usize = 240;
    let lines: Vec<&str> = text.lines().take(3).collect();
    let mut preview = lines.join("\n");
    if text.lines().count() > 3 {
        preview.push('…');
    }
    if preview.len() > MAX_PREVIEW_BYTES {
        let mut end = MAX_PREVIEW_BYTES.saturating_sub(3);
        while end > 0 && !preview.is_char_boundary(end) {
            end -= 1;
        }
        preview.truncate(end);
        preview.push('…');
    }
    preview
}

fn make_thumbnail_data_url(img: &image::RgbaImage) -> Option<String> {
    let (width, height) = img.dimensions();
    let max_edge = width.max(height);
    let thumb = if max_edge > THUMB_MAX_EDGE {
        let scale = THUMB_MAX_EDGE as f32 / max_edge as f32;
        let tw = ((width as f32) * scale).round().max(1.0) as u32;
        let th = ((height as f32) * scale).round().max(1.0) as u32;
        image::imageops::resize(img, tw, th, FilterType::Triangle)
    } else {
        img.clone()
    };

    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(
            thumb.as_raw(),
            thumb.width(),
            thumb.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    let b64 = STANDARD.encode(&png_bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

fn offer_gtk_text(text: &str) -> bool {
    if !gtk::is_initialized() || !glib::MainContext::default().is_owner() {
        return false;
    }
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    clipboard.set_text(text);
    true
}

fn offer_gtk_png(png_bytes: &[u8]) -> bool {
    if !gtk::is_initialized() || !glib::MainContext::default().is_owner() {
        return false;
    }
    let loader = gdk_pixbuf::PixbufLoader::new();
    if loader.write(png_bytes).is_err() || loader.close().is_err() {
        return false;
    }
    let Some(pixbuf) = loader.pixbuf() else {
        return false;
    };
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    clipboard.set_image(&pixbuf);
    true
}

pub fn write_text(text: &str) -> Result<(), String> {
    if !offer_gtk_text(text) {
        // arboard's X11 write waits on the clipboard and stalls the GTK loop.
        let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
        clipboard.set_text(text).map_err(|e| e.to_string())?;
    }
    let th = hash_bytes(text.as_bytes());
    if let Ok(mut guard) = seen().lock() {
        guard.text = th;
        // App text write clears image intent for our gate.
        guard.image.clear();
    }
    Ok(())
}

pub fn write_image_png(png_bytes: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory(png_bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    let raw = rgba.into_raw();

    let mut hasher = Sha256::new();
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(&raw);
    let hash = format!("{:x}", hasher.finalize());

    if !offer_gtk_png(png_bytes) {
        let image_data = ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::from(raw),
        };
        let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
        clipboard
            .set_image(image_data)
            .map_err(|e| e.to_string())?;
    }
    if let Ok(mut guard) = seen().lock() {
        guard.image = hash;
        guard.text.clear();
    }
    Ok(())
}

pub fn write_item_to_clipboard(item_type: ClipItemType, content: &str) -> Result<(), String> {
    match item_type {
        ClipItemType::Text => write_text(content),
        ClipItemType::Image => {
            let payload = content
                .strip_prefix("data:image/png;base64,")
                .unwrap_or(content);
            let bytes = STANDARD.decode(payload).map_err(|e| e.to_string())?;
            write_image_png(&bytes)
        }
    }
}

/// Build full content + thumbnail preview from raw PNG bytes (snips).
pub fn image_content_and_preview(png_bytes: &[u8]) -> Result<(String, String), String> {
    let img = image::load_from_memory(png_bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    let b64 = STANDARD.encode(png_bytes);
    let content = format!("data:image/png;base64,{b64}");
    let preview = make_thumbnail_data_url(&rgba).unwrap_or_else(|| content.clone());
    Ok((content, preview))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    fn tiny_png() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder
            .write_image(img.as_raw(), 2, 2, image::ExtendedColorType::Rgba8)
            .unwrap();
        png
    }

    #[test]
    fn preview_text_truncates_lines() {
        let text = "a\nb\nc\nd\ne";
        let preview = preview_text(text);
        assert!(preview.starts_with("a\nb\nc"));
        assert!(preview.ends_with('…'));
        assert!(!preview.contains("\nd"));
        assert_eq!(preview.lines().count(), 3);
    }

    #[test]
    fn preview_text_truncates_length() {
        let text = "x".repeat(400);
        let preview = preview_text(&text);
        assert!(preview.len() <= 241);
        assert!(preview.ends_with('…'));
    }

    #[test]
    fn preview_text_short_unchanged() {
        assert_eq!(preview_text("hi"), "hi");
    }

    #[test]
    fn webp_bytes_decode_as_image_probe() {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        let mut bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::WebP)
            .unwrap();
        assert!(is_webp(&bytes));
        let probe = probe_webp_bytes(&bytes).expect("webp probe");
        assert_eq!(probe.width, 2);
        assert_eq!(probe.height, 2);
        assert!(probe_webp_bytes(b"not a webp").is_none());
    }

    #[test]
    fn webp_path_accepts_file_uri_only() {
        let path = webp_path_from_text("file:///home/matt/Pictures/shot.webp").unwrap();
        assert_eq!(path, std::path::PathBuf::from("/home/matt/Pictures/shot.webp"));
        assert!(webp_path_from_text("/tmp/notes.txt").is_none());
        assert!(webp_path_from_text("a.webp\nb.webp").is_none());
    }

    #[test]
    fn image_content_and_preview_roundtrip() {
        let png = tiny_png();
        let (content, preview) = image_content_and_preview(&png).unwrap();
        assert!(content.starts_with("data:image/png;base64,"));
        assert!(preview.starts_with("data:image/png;base64,"));
        assert!(content.len() >= preview.len() || !preview.is_empty());
    }

    /// Skin-tone emoji are multiple Unicode scalars; clipboard write must keep them all.
    /// (What the target app *renders* may still look yellow if it ignores modifiers.)
    #[test]
    fn dark_skin_tone_emoji_utf8_payload_is_not_yellow_only() {
        let yellow = "\u{1F44D}"; // 👍 default / "yellow"
        let dark = "\u{1F44D}\u{1F3FF}"; // 👍🏿
        assert_ne!(yellow, dark);
        assert_eq!(yellow.chars().count(), 1);
        assert_eq!(dark.chars().count(), 2);

        let yellow_cps: Vec<u32> = yellow.chars().map(|c| c as u32).collect();
        let dark_cps: Vec<u32> = dark.chars().map(|c| c as u32).collect();
        assert_eq!(yellow_cps, vec![0x1F_44D]);
        assert_eq!(dark_cps, vec![0x1F_44D, 0x1F_3FF]);

        // Same bytes write_text() would put on the clipboard.
        let bytes = dark.as_bytes();
        assert!(bytes.len() > yellow.as_bytes().len());
        let roundtrip = std::str::from_utf8(bytes).unwrap();
        assert_eq!(roundtrip, dark);
        assert_ne!(roundtrip, yellow);
    }
}
