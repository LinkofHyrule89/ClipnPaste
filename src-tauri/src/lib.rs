mod clipboard;
mod db;
pub mod focus_target;
mod hotkeys;
mod ipc;
mod native;
mod paths;
mod settings;

pub fn run_native() {
    native::run();
}
