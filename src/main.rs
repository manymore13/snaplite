#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotation;
mod app;
mod capture;
mod config;
mod export;
mod platform;
mod tray;
mod ui;

fn main() {
    let mut start_with_capture = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--capture" | "-c" => start_with_capture = true,
            "--version" | "-V" => {
                println!("snaplite {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            _ => {}
        }
    }

    if let Err(err) = app::run(start_with_capture) {
        eprintln!("SnapLite error: {err}");
        std::process::exit(1);
    }
}
