#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod app;
mod config;
mod log;
mod word;

#[cfg(windows)]
fn main() {
    use platform_win::sys;
    use platform_win::window::{self, Window};

    sys::set_dpi_aware();
    if !sys::single_instance("Local\\Mismari.SingleInstance") {
        // Already running: bring its floating icon back instead.
        if let Some(w) = Window::find(app::MAIN_CLASS) {
            w.post(app::MSG_SHOW_BUBBLE, 0, 0);
        }
        return;
    }
    let paths = config::Paths { dir: sys::app_data_dir(app::APP_NAME) };
    if let Err(e) = app::start(paths) {
        sys::message_box("Mismari", &format!("Mismari couldn't start:\n\n{e}"));
        return;
    }
    window::run();
    app::stop();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Mismari runs on Windows only.");
}
