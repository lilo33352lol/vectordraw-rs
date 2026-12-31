#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod ffi;
mod fonts;
mod io;
mod plugins;

use app::VectorDrawApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("VectorDraw RS — C++ & Rust Vector Editor")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "VectorDraw RS",
        options,
        Box::new(|cc| Ok(Box::new(VectorDrawApp::new(cc)))),
    )
}
