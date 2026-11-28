#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! GB-CAD (Rust): CAD 2D con il flusso di lavoro di AutoCAD.

mod app;
mod blockpanels;
mod dwg;
mod panels;
mod plotdlg;
mod render;
mod ribbon;
mod view3d;

fn main() -> eframe::Result<()> {
    let file = std::env::args().nth(1);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1400.0, 860.0]).with_min_inner_size([800.0, 500.0]).with_title("GB-CAD"),
        ..Default::default()
    };
    eframe::run_native("GB-CAD", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, file)))))
}
