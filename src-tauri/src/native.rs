//! GTK 3 clipboard window. No webview. Super+V still arrives through the
//! Cinnamon shortcut and the local socket.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use gtk::glib::translate::ToGlibPtr;
use gtk::glib::{self, ControlFlow};
use gtk::prelude::*;
use serde::Deserialize;

use crate::clipboard::monitor;
use crate::clipboard::types::{ClipItemSummary, ClipItemType};
use crate::db::Database;
use crate::focus_target::{self, FocusTargetStore, PasteMode};
use crate::ipc::{self, IpcCommand};
use crate::settings::{self, AppSettings};
const CSS: &str = r#"
window.clipnpaste {
  background-color: #1c1c1e;
  color: #f4f4f5;
}
window.clip-panel {
  background-color: transparent;
}
box.clip-shell {
  background-color: #1c1c1e;
  border-radius: 16px;
  border: 1px solid rgba(255, 255, 255, 0.10);
}
window.clipnpaste label, window.clipnpaste button {
  color: #f4f4f5;
}
window.clipnpaste button {
  background: transparent;
  border: none;
  outline: none;
  box-shadow: none;
  padding: 2px 4px;
  min-width: 16px;
  min-height: 16px;
}
window.clipnpaste button:focus,
window.clipnpaste button:hover {
  outline: none;
  border: none;
  box-shadow: none;
}
window.clipnpaste button:hover {
  background: rgba(255, 255, 255, 0.08);
}
.clip-title {
  font-weight: 700;
  font-size: 18px;
}
.clip-shortcut {
  color: rgba(244, 244, 245, 0.45);
  font-size: 12px;
}
box.clip-tabs {
  border-bottom: 1px solid rgba(255, 255, 255, 0.12);
}
window.clipnpaste button.clip-tab {
  color: rgba(244, 244, 245, 0.78);
  font-size: 14px;
  font-weight: 600;
  border-radius: 8px 8px 0 0;
  padding: 10px 16px;
  margin-bottom: -1px;
  border-bottom: 3px solid transparent;
  background-color: transparent;
}
window.clipnpaste button.clip-tab:hover {
  color: #ffffff;
  background-color: rgba(255, 255, 255, 0.06);
  border-bottom: 3px solid rgba(255, 255, 255, 0.28);
}
window.clipnpaste button.clip-tab.current,
window.clipnpaste button.clip-tab.current:hover,
window.clipnpaste button.clip-tab.current:focus {
  color: #ffffff;
  background-color: rgba(59, 130, 246, 0.16);
  border-bottom: 3px solid #3b82f6;
}
button.clip-quiet {
  color: rgba(244, 244, 245, 0.7);
}
window.clipnpaste button.clip-clear {
  background-color: rgba(255, 255, 255, 0.10);
  border-radius: 8px;
  padding: 4px 12px;
  margin-top: 0;
  margin-right: 8px;
  margin-bottom: 6px;
}
window.clipnpaste button.clip-clear:hover {
  background-color: rgba(255, 255, 255, 0.18);
}
.clip-text {
  font-size: 14px;
}
window.clipnpaste button.clip-emoji {
  font-size: 22px;
  padding: 1px;
  min-width: 28px;
  min-height: 28px;
}
separator.clip-rule {
  background-color: rgba(255, 255, 255, 0.12);
  min-height: 1px;
  margin-top: 8px;
}
list { background: transparent; }
list row {
  background-color: rgba(255, 255, 255, 0.045);
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 12px;
  margin: 6px 10px;
  padding: 8px 6px;
}
list row:hover {
  background-color: rgba(255, 255, 255, 0.11);
  border-color: rgba(255, 255, 255, 0.18);
}
list row.pinned {
  background-color: #0c4a63;
  border-color: rgba(56, 189, 248, 0.45);
}
list row.pinned:hover {
  background-color: #0e5874;
  border-color: rgba(125, 211, 252, 0.7);
}
window.clipnpaste scrolledwindow,
window.clipnpaste scrolledwindow:focus,
window.clipnpaste viewport,
window.clipnpaste viewport:focus,
window.clipnpaste flowbox,
window.clipnpaste flowbox:focus {
  outline: none;
  outline-width: 0;
  outline-offset: 0;
  border: none;
  border-style: none;
  box-shadow: none;
  background-image: none;
}
window.clipnpaste undershoot,
window.clipnpaste overshoot,
window.clipnpaste scrolledwindow undershoot,
window.clipnpaste scrolledwindow overshoot {
  background: none;
  background-image: none;
  border: none;
  border-style: none;
  box-shadow: none;
  min-height: 0;
  min-width: 0;
}
window.clipnpaste scrollbar {
  background: transparent;
  border: none;
  box-shadow: none;
  min-width: 8px;
  min-height: 8px;
}
window.clipnpaste scrollbar trough {
  background: transparent;
  border: none;
}
window.clipnpaste scrollbar slider {
  background: rgba(255, 255, 255, 0.28);
  border: none;
  border-radius: 4px;
  min-width: 6px;
  min-height: 24px;
}
"#;

struct Ui {
    db: Arc<Mutex<Database>>,
    settings: Arc<Mutex<AppSettings>>,
    focus: FocusTargetStore,
    settings_open: Rc<Cell<bool>>,
    window: gtk::ApplicationWindow,
    stack: gtk::Stack,
    history: gtk::ListBox,
    history_tab: gtk::Button,
    emoji_tab: gtk::Button,
    emoji_box: gtk::FlowBox,
    emoji: RefCell<Vec<Emoji>>,
    emoji_query: RefCell<String>,
}

#[derive(Clone, Deserialize)]
struct Emoji {
    #[serde(rename = "char")]
    ch: String,
    name: String,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    id: String,
    #[serde(default)]
    packs: EmojiPacks,
}

#[derive(Clone, Default, Deserialize)]
struct EmojiPacks {
    google: Option<bool>,
    fluent: Option<bool>,
}

#[derive(Deserialize)]
struct EmojiFile {
    emoji: Vec<Emoji>,
}

pub fn run() {
    gtk::init().expect("GTK init");
    gtk::Window::set_default_icon_name("edit-paste");
    let app = gtk::Application::builder()
        .application_id("com.matt.clipnpaste")
        .build();
    app.connect_startup(|app| {
        let ui = build(app);
        let (history_tx, history_rx) = glib::MainContext::channel(glib::Priority::DEFAULT);
        monitor::set_history_sender(history_tx);
        history_rx.attach(None, {
            let ui = ui.clone();
            move |_| {
                ui.reload_history();
                ControlFlow::Continue
            }
        });
        let _monitor = monitor::ClipboardMonitor::start_local(ui.db.clone());
        let (ipc_tx, ipc_rx) = glib::MainContext::channel(glib::Priority::DEFAULT);
        ipc_rx.attach(None, {
            let ui = ui.clone();
            move |cmd| {
                ui.handle(cmd);
                ControlFlow::Continue
            }
        });
        let grab_tx = ipc_tx.clone();
        if let Err(err) = ipc::start_with(move |cmd| {
            let _ = ipc_tx.send(cmd);
        }) {
            eprintln!("ClipnPaste IPC: {err}");
        }
        if let Err(err) = crate::hotkeys::register_cinnamon() {
            eprintln!("ClipnPaste shortcuts: {err}");
        }
        if let Err(err) = crate::hotkeys::spawn_grabs(move |action| {
            use crate::hotkeys::x11::HotkeyAction;
            let cmd = match action {
                HotkeyAction::Clipboard => IpcCommand::Clipboard,
                HotkeyAction::Emoji => IpcCommand::Emoji,
                HotkeyAction::Snip => IpcCommand::Snip,
            };
            let _ = grab_tx.send(cmd);
        }) {
            eprintln!("ClipnPaste key grab: {err}");
        }
        // Keep the process after the panel hides. The guard must not drop.
        std::mem::forget(app.hold());
    });
    app.connect_activate(|_| {});
    app.run();
}

fn build(app: &gtk::Application) -> Rc<Ui> {
    if let Some(screen) = gtk::gdk::Screen::default() {
        let provider = gtk::CssProvider::new();
        if provider.load_from_data(CSS.as_bytes()).is_ok() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    }

    let window = gtk::ApplicationWindow::new(app);
    window.set_title("ClipnPaste");
    window.set_icon_name(Some("edit-paste"));
    window.set_decorated(false);
    window.set_skip_taskbar_hint(true);
    window.set_skip_pager_hint(true);
    window.set_type_hint(gtk::gdk::WindowTypeHint::Utility);
    window.set_default_size(360, 460);
    window.set_resizable(false);
    window.style_context().add_class("clipnpaste");
    window.style_context().add_class("clip-panel");
    window.set_app_paintable(true);
    if let Some(screen) = gtk::gdk::Screen::default() {
        if let Some(visual) = screen.rgba_visual() {
            window.set_visual(Some(&visual));
        }
    }
    window.connect_delete_event(|window, _| {
        window.hide();
        glib::Propagation::Stop
    });

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.style_context().add_class("clip-shell");
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    header.set_margin_start(14);
    header.set_margin_end(8);
    header.set_margin_top(12);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = gtk::Label::new(Some("Clipboard"));
    title.style_context().add_class("clip-title");
    title.set_xalign(0.0);
    let shortcut = gtk::Label::new(Some("Super+V"));
    shortcut.style_context().add_class("clip-shortcut");
    shortcut.set_xalign(0.0);
    titles.pack_start(&title, false, false, 0);
    titles.pack_start(&shortcut, false, false, 0);
    header.pack_start(&titles, true, true, 0);
    let settings_btn = icon_button("emblem-system-symbolic", "Settings");
    let drag: Rc<Cell<Option<(f64, f64, i32, i32)>>> = Rc::new(Cell::new(None));
    window.add_events(
        gtk::gdk::EventMask::BUTTON_PRESS_MASK
            | gtk::gdk::EventMask::BUTTON_RELEASE_MASK
            | gtk::gdk::EventMask::BUTTON1_MOTION_MASK
            | gtk::gdk::EventMask::POINTER_MOTION_MASK,
    );
    let header_drag = header.clone();
    window.connect_button_press_event({
        let window = window.clone();
        let drag = drag.clone();
        move |_, event| {
            if event.button() != 1 || !pointer_in_header(&header_drag, event.position()) {
                return glib::Propagation::Proceed;
            }
            if layer_shell_active() {
                let (right, bottom) = layer_margins(&window);
                let (x, y) = pointer_screen().unwrap_or((event.root().0 as i32, event.root().1 as i32));
                drag.set(Some((x as f64, y as f64, right, bottom)));
                window.grab_add();
            } else {
                window.begin_move_drag(
                    event.button() as i32,
                    event.root().0 as i32,
                    event.root().1 as i32,
                    event.time(),
                );
            }
            glib::Propagation::Stop
        }
    });
    let drag_queued = Rc::new(Cell::new(false));
    window.connect_motion_notify_event({
        let drag = drag.clone();
        let drag_queued = drag_queued.clone();
        move |window, _event| {
            let Some((sx, sy, right0, bottom0)) = drag.get() else {
                return glib::Propagation::Proceed;
            };
            if drag_queued.get() {
                return glib::Propagation::Stop;
            }
            drag_queued.set(true);
            let window = window.clone();
            let drag_queued = drag_queued.clone();
            glib::idle_add_local(move || {
                drag_queued.set(false);
                let Some((x, y)) = pointer_screen() else {
                    return ControlFlow::Break;
                };
                let right = (right0 as f64 - (x as f64 - sx)).round().max(0.0) as i32;
                let bottom = (bottom0 as f64 - (y as f64 - sy)).round().max(0.0) as i32;
                set_layer_margins(&window, right, bottom);
                ControlFlow::Break
            });
            glib::Propagation::Stop
        }
    });
    window.connect_button_release_event({
        let drag = drag.clone();
        move |window, event| {
            if event.button() == 1 && drag.replace(None).is_some() {
                window.grab_remove();
            }
            glib::Propagation::Proceed
        }
    });
    let close_btn = icon_button("window-close-symbolic", "Close");
    header.pack_end(&close_btn, false, false, 0);
    header.pack_end(&settings_btn, false, false, 0);

    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.style_context().add_class("clip-tabs");
    tabs.set_margin_start(8);
    tabs.set_margin_top(8);
    let history_btn = gtk::Button::with_label("History");
    let emoji_btn = gtk::Button::with_label("Emoji");
    for button in [&history_btn, &emoji_btn] {
        button.style_context().add_class("clip-tab");
        tabs.pack_start(button, false, false, 0);
    }
    history_btn.style_context().add_class("current");
    let clear_btn = gtk::Button::with_label("Clear all");
    clear_btn.style_context().add_class("clip-clear");
    clear_btn.set_valign(gtk::Align::Center);
    tabs.pack_end(&clear_btn, false, false, 0);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    let history = gtk::ListBox::new();
    history.set_selection_mode(gtk::SelectionMode::None);
    let history_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let history_scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    history_scroll.set_vexpand(true);
    history_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    history_scroll.set_overlay_scrolling(false);
    history_scroll.set_kinetic_scrolling(false);
    history_scroll.set_shadow_type(gtk::ShadowType::None);
    history_scroll.set_can_focus(false);
    history_scroll.add(&history);
    history_page.pack_start(&history_scroll, true, true, 0);

    let emoji_page = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let emoji_search = gtk::SearchEntry::new();
    emoji_search.set_placeholder_text(Some("Search emoji"));
    emoji_search.set_margin_start(8);
    emoji_search.set_margin_end(8);
    emoji_search.set_margin_top(8);
    let emoji_box = gtk::FlowBox::new();
    emoji_box.set_max_children_per_line(8);
    emoji_box.set_selection_mode(gtk::SelectionMode::None);
    let emoji_scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    emoji_scroll.set_vexpand(true);
    emoji_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    emoji_scroll.set_overlay_scrolling(false);
    emoji_scroll.set_kinetic_scrolling(false);
    emoji_scroll.set_shadow_type(gtk::ShadowType::None);
    emoji_scroll.set_can_focus(false);
    emoji_scroll.add(&emoji_box);
    emoji_page.pack_start(&emoji_search, false, false, 0);
    emoji_page.pack_start(&emoji_scroll, true, true, 0);

    stack.add_named(&history_page, "history");
    stack.add_named(&emoji_page, "emoji");
    root.pack_start(&header, false, false, 0);
    root.pack_start(&rule(), false, false, 0);
    root.pack_start(&tabs, false, false, 0);
    root.pack_start(&stack, true, true, 0);
    window.add(&root);

    let ui = Rc::new(Ui {
        db: Arc::new(Mutex::new(Database::open().expect("history database"))),
        settings: settings::init_settings(),
        focus: focus_target::new_store(),
        settings_open: Rc::new(Cell::new(false)),
        window: window.clone(),
        stack: stack.clone(),
        history: history.clone(),
        history_tab: history_btn.clone(),
        emoji_tab: emoji_btn.clone(),
        emoji_box: emoji_box.clone(),
        emoji: RefCell::new(Vec::new()),
        emoji_query: RefCell::new(String::new()),
    });

    {
        let ui = ui.clone();
        history_btn.connect_clicked(move |_| ui.show_tab("history"));
    }
    {
        let ui = ui.clone();
        emoji_btn.connect_clicked(move |_| ui.show_tab("emoji"));
    }
    {
        let ui = ui.clone();
        settings_btn.connect_clicked(move |_| Ui::open_settings(&ui));
    }
    {
        let window = window.clone();
        close_btn.connect_clicked(move |_| window.hide());
    }
    {
        let ui = ui.clone();
        clear_btn.connect_clicked(move |_| ui.clear_unpinned());
    }
    {
        let ui = ui.clone();
        history.connect_row_activated(move |_, row| {
            if let Some(id) = row.widget_name().strip_prefix("id-") {
                ui.paste_id(id);
            }
        });
    }
    {
        let ui = ui.clone();
        emoji_search.connect_search_changed(move |entry| ui.fill_emoji(&entry.text()));
    }
    let focused = Rc::new(Cell::new(false));
    window.connect_focus_in_event({
        let focused = focused.clone();
        move |_, _| {
            focused.set(true);
            glib::Propagation::Proceed
        }
    });
    window.connect_focus_out_event({
        let ui = ui.clone();
        let focused = focused.clone();
        move |window, _| {
            let keep_open = std::env::var_os("CLIPNPASTE_KEEP_OPEN").is_some();
            if !keep_open && focused.get() && !ui.settings_open.get() && drag.get().is_none() {
                focused.set(false);
                window.hide();
            }
            glib::Propagation::Proceed
        }
    });
    install_tray(app, &window);
    window.connect_key_press_event(|window, event| {
        if event.keyval() == gtk::gdk::keys::constants::Escape {
            window.hide();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });

    glib::idle_add_local({
        let ui = ui.clone();
        move || {
            ui.load_emoji();
            ui.reload_history();
            ui.apply_tab_visibility();
            if std::env::var_os("CLIPNPASTE_SELFTEST").is_some() {
                eprintln!("clipnpaste selftest scheduled");
                run_paste_selftest(&ui);
            }
            ControlFlow::Break
        }
    });
    ui
}

impl Ui {
    fn handle(self: &Rc<Self>, cmd: IpcCommand) {
        focus_target::load_into_store(&self.focus);
        match cmd {
            IpcCommand::Clipboard => self.show_tab("history"),
            IpcCommand::Emoji => {
                if settings::emoji_enabled(&self.settings) {
                    self.show_tab("emoji");
                }
            }
            IpcCommand::Settings => self.open_settings(),
            IpcCommand::Snip => {
                let _ = std::process::Command::new("cinnamon-screenshot").spawn();
            }
        }
    }

    fn show_tab(&self, name: &str) {
        if name == "emoji" && !settings::emoji_enabled(&self.settings) {
            return;
        }
        for (tab, tab_name) in [
            (&self.history_tab, "history"),
            (&self.emoji_tab, "emoji"),
        ] {
            if tab_name == name {
                tab.style_context().add_class("current");
            } else {
                tab.style_context().remove_class("current");
            }
        }
        self.stack.set_visible_child_name(name);
        self.reload_history();
        place_bottom_right(&self.window);
        self.window.show_all();
        self.apply_tab_visibility();
        self.window.present();
    }

    fn apply_tab_visibility(&self) {
        let emoji = settings::emoji_enabled(&self.settings);
        self.emoji_tab.set_visible(emoji);
        if self.stack.visible_child_name().as_deref() == Some("emoji") && !emoji {
            self.stack.set_visible_child_name("history");
            self.history_tab.style_context().add_class("current");
            self.emoji_tab.style_context().remove_class("current");
        }
    }

    fn reload_history(&self) {
        let items = self
            .db
            .lock()
            .ok()
            .and_then(|db| db.list_summaries().ok())
            .unwrap_or_default();
        refill_history(&self.db, &self.history);
        let _ = items;
    }

    fn clear_unpinned(&self) {
        if let Ok(db) = self.db.lock() {
            let _ = db.clear_unpinned();
        }
        monitor::mark_live_clipboard_as_seen();
        self.reload_history();
    }
}

fn refill_history(db: &Arc<Mutex<Database>>, history: &gtk::ListBox) {
    let items = db
        .lock()
        .ok()
        .and_then(|db| db.list_summaries().ok())
        .unwrap_or_default();
    for child in history.children() {
        history.remove(&child);
    }
    for item in items {
        history.add(&make_history_row(db.clone(), history.clone(), &item));
    }
    history.show_all();
}

fn make_history_row(
    db: Arc<Mutex<Database>>,
    history: gtk::ListBox,
    item: &ClipItemSummary,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("id-{}", item.id));
    if item.pinned {
        row.style_context().add_class("pinned");
    }
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_top(6);
    box_.set_margin_bottom(6);
    box_.set_margin_start(8);
    box_.set_margin_end(8);
        if item.item_type == ClipItemType::Image {
            if let Some(pixbuf) = pixbuf_from_preview(&item.preview) {
                let image = gtk::Image::from_pixbuf(Some(&pixbuf));
                box_.pack_start(&image, false, false, 0);
            } else {
                let label = gtk::Label::new(Some("Image"));
                label.set_xalign(0.0);
                box_.pack_start(&label, true, true, 0);
            }
        } else {
            let label = gtk::Label::new(Some(&item.preview));
            label.set_xalign(0.0);
            label.set_yalign(0.0);
            label.set_line_wrap(true);
            label.set_max_width_chars(36);
            label.style_context().add_class("clip-text");
            box_.pack_start(&label, true, true, 0);
        }
        let edit = icon_button("document-edit-symbolic", "Edit");
        let pin = emoji_button(
            if item.pinned { "📌" } else { "📍" },
            if item.pinned { "Unpin" } else { "Pin" },
        );
        let delete = icon_button("user-trash-symbolic", "Delete");
        {
            let db = db.clone();
            let history = history.clone();
            let id = item.id.clone();
            let pinned = item.pinned;
            pin.connect_clicked(move |_| {
                if let Ok(guard) = db.lock() {
                    let _ = guard.set_pinned(&id, !pinned);
                }
                refill_history(&db, &history);
            });
        }
        {
            let db = db.clone();
            let history = history.clone();
            let id = item.id.clone();
            delete.connect_clicked(move |_| {
                if let Ok(guard) = db.lock() {
                    let _ = guard.delete_item(&id);
                }
                monitor::mark_live_clipboard_as_seen();
                refill_history(&db, &history);
            });
        }
        box_.pack_end(&pin, false, false, 0);
        box_.pack_end(&delete, false, false, 0);
        box_.pack_end(&edit, false, false, 0);
        row.add(&box_);
        row
}

impl Ui {
    fn paste_id(&self, id: &str) {
        let item = self
            .db
            .lock()
            .ok()
            .and_then(|db| db.promote_item(id).ok().flatten());
        let Some(item) = item else {
            return;
        };
        if monitor::write_item_to_clipboard(item.item_type, &item.content).is_err() {
            return;
        }
        self.window.hide();
        focus_target::paste_after_hide(&self.focus, PasteMode::ClipboardPaste, None);
    }

    fn open_settings(self: &Rc<Self>) {
        let dialog = gtk::Window::new(gtk::WindowType::Toplevel);
        dialog.set_transient_for(Some(&self.window));
        dialog.set_modal(true);
        dialog.set_skip_taskbar_hint(true);
        self.settings_open.set(true);
        dialog.set_title("ClipnPaste settings");
        dialog.set_default_size(360, 360);
        dialog.style_context().add_class("clipnpaste");
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
        box_.set_margin_top(12);
        box_.set_margin_bottom(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);
        let current = settings::get_locked(&self.settings);
        let emoji = gtk::CheckButton::with_label("Show emoji tab");
        emoji.set_active(current.emoji_tab_enabled);
        let style_label = gtk::Label::new(Some("Emoji style"));
        style_label.set_xalign(0.0);
        let style = gtk::ComboBoxText::new();
        style.append(Some("google"), "Google");
        style.append(Some("fluent"), "Fluent");
        style.append(Some("system"), "System");
        let current_style = settings::normalize_emoji_style(&current.emoji_style);
        style.set_active_id(Some(&current_style));
        let shortcuts = gtk::Button::with_label("Keyboard shortcuts…");
        shortcuts.connect_clicked(|_| {
            let _ = settings::open_keyboard_shortcuts();
        });
        let about = gtk::Label::new(Some(
            "Native GTK build. Emoji pastes the character. The drawing editor is not in this build yet.",
        ));
        about.set_line_wrap(true);
        box_.pack_start(&emoji, false, false, 0);
        box_.pack_start(&style_label, false, false, 0);
        box_.pack_start(&style, false, false, 0);
        box_.pack_start(&shortcuts, false, false, 0);
        box_.pack_start(&about, false, false, 0);
        dialog.add(&box_);
        let settings = self.settings.clone();
        let emoji_btn = emoji.clone();
        let style_box = style.clone();
        let settings_open = self.settings_open.clone();
        let emoji_tab = self.emoji_tab.clone();
        let ui = Rc::clone(self);
        dialog.connect_hide(move |_| settings_open.set(false));
        dialog.connect_delete_event(move |_, _| {
            if let Ok(mut guard) = settings.lock() {
                guard.emoji_tab_enabled = emoji_btn.is_active();
                guard.emoji_style = settings::normalize_emoji_style(
                    &style_box.active_id().unwrap_or_else(|| "google".into()),
                );
                let _ = settings::save(&guard);
                emoji_tab.set_visible(guard.emoji_tab_enabled);
            }
            let query = ui.emoji_query.borrow().clone();
            ui.fill_emoji(&query);
            glib::Propagation::Proceed
        });
        dialog.show_all();
    }

    fn load_emoji(&self) {
        let Some(path) = emoji_index_path() else {
            return;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return;
        };
        let Ok(file) = serde_json::from_str::<EmojiFile>(&text) else {
            return;
        };
        *self.emoji.borrow_mut() = file.emoji;
        self.fill_emoji("");
    }

    fn fill_emoji(&self, query: &str) {
        self.emoji_query.replace(query.to_string());
        for child in self.emoji_box.children() {
            self.emoji_box.remove(&child);
        }
        let style = settings::get_locked(&self.settings).emoji_style;
        let style = settings::normalize_emoji_style(&style);
        let q = query.trim().to_lowercase();
        let mut shown = 0;
        for emoji in self.emoji.borrow().iter() {
            if shown >= 160 {
                break;
            }
            if !q.is_empty()
                && !emoji.name.to_lowercase().contains(&q)
                && !emoji.keywords.iter().any(|word| word.contains(&q))
            {
                continue;
            }
            let button = gtk::Button::new();
            button.style_context().add_class("clip-emoji");
            button.set_tooltip_text(Some(&emoji.name));
            if let Some(image) = emoji_image(&style, emoji) {
                button.set_image(Some(&image));
                button.set_always_show_image(true);
            } else {
                button.set_label(&emoji.ch);
            }
            let ch = emoji.ch.clone();
            let focus = self.focus.clone();
            let window = self.window.clone();
            button.connect_clicked(move |_| {
                if monitor::write_text(&ch).is_ok() {
                    window.hide();
                    focus_target::paste_after_hide(&focus, PasteMode::ClipboardPaste, None);
                }
            });
            self.emoji_box.insert(&button, -1);
            shown += 1;
        }
        self.emoji_box.show_all();
    }
}

fn run_paste_selftest(ui: &Ui) {
    let entry = gtk::Entry::new();
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_title("clipnpaste-paste-test");
    win.set_default_size(420, 80);
    win.add(&entry);
    win.show_all();
    win.present();
    let panel = ui.window.clone();
    let focus = ui.focus.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(400), move || {
        panel.show_all();
        panel.present();
        let panel = panel.clone();
        let focus = focus.clone();
        let entry = entry.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(350), move || {
            let _ = monitor::write_text("CLIPNPASTE_TEXT_OK 😀");
            panel.hide();
            focus_target::paste_after_hide(&focus, PasteMode::ClipboardPaste, None);
            let entry = entry.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(800), move || {
                let pasted = entry.text().to_string();
                let _ = std::fs::write(
                    "/tmp/clipnpaste-paste-test.txt",
                    format!("pasted={pasted:?}\n"),
                );
                eprintln!("clipnpaste selftest pasted={pasted:?}");
                ControlFlow::Break
            });
            ControlFlow::Break
        });
        ControlFlow::Break
    });
}

fn pointer_screen() -> Option<(i32, i32)> {
    let display = gtk::gdk::Display::default()?;
    let seat = display.default_seat()?;
    let pointer = seat.pointer()?;
    let (_screen, x, y) = pointer.position();
    Some((x, y))
}

fn pointer_in_header(header: &gtk::Box, (x, y): (f64, f64)) -> bool {
    let area = header.allocation();
    let top = area.y() as f64;
    let bottom = (area.y() + area.height()) as f64;
    if y < top || y > bottom || x < area.x() as f64 || x > (area.x() + area.width()) as f64 {
        return false;
    }
    // Leave the settings and close buttons clickable.
    let on_button = Cell::new(false);
    header.foreach(|widget| {
        let button = widget.allocation();
        let inside = x >= button.x() as f64
            && x <= (button.x() + button.width()) as f64
            && y >= button.y() as f64
            && y <= (button.y() + button.height()) as f64;
        if inside && widget.downcast_ref::<gtk::Button>().is_some() {
            on_button.set(true);
        }
    });
    !on_button.get()
}

fn rule() -> gtk::Separator {
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    line.style_context().add_class("clip-rule");
    line
}

fn emoji_button(glyph: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label(glyph);
    button.set_relief(gtk::ReliefStyle::None);
    button.set_can_focus(false);
    button.set_tooltip_text(Some(tooltip));
    button.set_valign(gtk::Align::Start);
    button
}

fn icon_button(icon_name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(Some(icon_name), gtk::IconSize::Menu);
    button.set_can_focus(false);
    button.set_relief(gtk::ReliefStyle::None);
    button.set_tooltip_text(Some(tooltip));
    button.set_valign(gtk::Align::Start);
    button
}

fn install_tray(app: &gtk::Application, window: &gtk::ApplicationWindow) {
    let mut menu = gtk::Menu::new();
    let show = gtk::MenuItem::with_label("Show clipboard");
    let panel = window.clone();
    show.connect_activate(move |_| {
        place_bottom_right(&panel);
        panel.show_all();
        panel.present();
    });
    let quit = gtk::MenuItem::with_label("Quit");
    let app = app.clone();
    quit.connect_activate(move |_| app.quit());
    menu.append(&show);
    menu.append(&quit);
    menu.show_all();
    let mut indicator = libappindicator::AppIndicator::new("clipnpaste", "edit-paste");
    indicator.set_status(libappindicator::AppIndicatorStatus::Active);
    indicator.set_menu(&mut menu);
    // The indicator keeps raw pointers to the menu. Both must outlive the process.
    std::mem::forget(menu);
    std::mem::forget(indicator);
}

fn place_bottom_right(window: &gtk::ApplicationWindow) {
    window.resize(360, 460);
    if anchor_bottom_right(window) {
        return;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let Some(monitor) = display.primary_monitor().or_else(|| display.monitor(0)) else {
        return;
    };
    let area = gtk::gdk::prelude::MonitorExt::workarea(&monitor);
    let width = 360;
    let height = 460;
    let x = area.x() + area.width() - width - 16;
    let y = area.y() + area.height() - height - 12;
    window.move_(x, y);
}

const EDGE_RIGHT: i32 = 1;
const EDGE_BOTTOM: i32 = 3;

struct LayerApi {
    _lib: libloading::Library,
    ready: AtomicBool,
    is_supported: unsafe extern "C" fn() -> i32,
    init: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow),
    set_layer: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32),
    set_anchor: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32, i32),
    set_margin: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32, i32),
    get_margin: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32) -> i32,
    set_zone: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32),
    set_keyboard: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, i32),
}

unsafe impl Send for LayerApi {}
unsafe impl Sync for LayerApi {}

fn layer_api() -> Option<&'static LayerApi> {
    static API: OnceLock<Option<LayerApi>> = OnceLock::new();
    API.get_or_init(|| {
        let lib = unsafe { libloading::Library::new("libgtk-layer-shell.so.0").ok()? };
        unsafe {
            Some(LayerApi {
                is_supported: *lib
                    .get::<unsafe extern "C" fn() -> i32>(b"gtk_layer_is_supported\0")
                    .ok()?,
                init: *lib
                    .get::<unsafe extern "C" fn(*mut gtk::ffi::GtkWindow)>(
                        b"gtk_layer_init_for_window\0",
                    )
                    .ok()?,
                set_layer: *lib
                    .get(b"gtk_layer_set_layer\0")
                    .ok()?,
                set_anchor: *lib.get(b"gtk_layer_set_anchor\0").ok()?,
                set_margin: *lib.get(b"gtk_layer_set_margin\0").ok()?,
                get_margin: *lib.get(b"gtk_layer_get_margin\0").ok()?,
                set_zone: *lib.get(b"gtk_layer_set_exclusive_zone\0").ok()?,
                set_keyboard: *lib.get(b"gtk_layer_set_keyboard_mode\0").ok()?,
                ready: AtomicBool::new(false),
                _lib: lib,
            })
        }
    })
    .as_ref()
}

fn layer_shell_active() -> bool {
    layer_api().is_some_and(|api| api.ready.load(Ordering::SeqCst))
}

fn anchor_bottom_right(window: &gtk::ApplicationWindow) -> bool {
    let Some(api) = layer_api() else {
        return false;
    };
    let raw = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    unsafe {
        if (api.is_supported)() == 0 {
            return false;
        }
        if !api.ready.swap(true, Ordering::SeqCst) {
            (api.init)(raw);
            (api.set_layer)(raw, 3);
            (api.set_anchor)(raw, 0, 0);
            (api.set_anchor)(raw, 2, 0);
            (api.set_anchor)(raw, EDGE_RIGHT, 1);
            (api.set_anchor)(raw, EDGE_BOTTOM, 1);
            (api.set_zone)(raw, 0);
            (api.set_keyboard)(raw, 2);
        }
        (api.set_margin)(raw, EDGE_RIGHT, 16);
        (api.set_margin)(raw, EDGE_BOTTOM, 12);
    }
    true
}

fn layer_margins(window: &gtk::ApplicationWindow) -> (i32, i32) {
    let Some(api) = layer_api() else {
        return (16, 12);
    };
    let raw = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    unsafe { ((api.get_margin)(raw, EDGE_RIGHT), (api.get_margin)(raw, EDGE_BOTTOM)) }
}

fn set_layer_margins(window: &gtk::ApplicationWindow, right: i32, bottom: i32) {
    let Some(api) = layer_api() else {
        return;
    };
    let raw = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    unsafe {
        (api.set_margin)(raw, EDGE_RIGHT, right);
        (api.set_margin)(raw, EDGE_BOTTOM, bottom);
    }
}

fn pixbuf_from_preview(preview: &str) -> Option<gdk_pixbuf::Pixbuf> {
    use base64::Engine;
    let payload = preview
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(preview);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    let loader = gdk_pixbuf::PixbufLoader::new();
    loader.write(&bytes).ok()?;
    loader.close().ok()?;
    let pixbuf = loader.pixbuf()?;
    let max_w = 250.0;
    let max_h = 96.0;
    let scale = (max_w / pixbuf.width() as f64)
        .min(max_h / pixbuf.height() as f64)
        .min(1.0);
    if scale < 1.0 {
        return pixbuf.scale_simple(
            (pixbuf.width() as f64 * scale) as i32,
            (pixbuf.height() as f64 * scale) as i32,
            gdk_pixbuf::InterpType::Bilinear,
        );
    }
    Some(pixbuf)
}

fn history_row(item: &ClipItemSummary) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("id-{}", item.id));
    let mut text = item.preview.clone();
    if item.pinned {
        text = format!("pin {text}");
    }
    if item.item_type == ClipItemType::Image {
        text = format!("image {text}");
    }
    let label = gtk::Label::new(Some(&text));
    label.set_xalign(0.0);
    label.set_line_wrap(true);
    label.set_max_width_chars(42);
    label.style_context().add_class("clip-row");
    row.add(&label);
    row
}

fn emoji_image(style: &str, emoji: &Emoji) -> Option<gtk::Image> {
    if style == "system" || emoji.id.is_empty() {
        return None;
    }
    let order = if style == "fluent" {
        ["fluent", "google"]
    } else {
        ["google", "fluent"]
    };
    for candidate in order {
        let allowed = match candidate {
            "google" => emoji.packs.google != Some(false),
            "fluent" => emoji.packs.fluent != Some(false),
            _ => false,
        };
        if !allowed {
            continue;
        }
        let Some(path) = emoji_art_path(candidate, &emoji.id) else {
            continue;
        };
        let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 28, 28, true).ok()?;
        return Some(gtk::Image::from_pixbuf(Some(&pixbuf)));
    }
    None
}

fn emoji_art_path(style: &str, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.svg");
    let roots = [
        PathBuf::from("/usr/share/clipnpaste/emoji"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/emoji"),
    ];
    roots.into_iter().find_map(|root| {
        let path = root.join(style).join(&name);
        path.is_file().then_some(path)
    })
}

fn emoji_index_path() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/usr/share/clipnpaste/emoji-index.json"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/emoji-index.json"),
    ];
    paths.into_iter().find(|path| path.is_file())
}
