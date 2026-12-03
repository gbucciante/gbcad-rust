#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! GB-CAD (Rust): CAD 2D con il flusso di lavoro di AutoCAD.

mod app;
mod blockpanels;
mod display;
mod dwg;
mod options;
mod prefs;
mod recover;
mod pdfunder;
mod panels;
mod plotdlg;
mod render;
mod ribbon;
mod screens;
mod settings;
mod toolbars;
mod vbaui;
mod view3d;

/// Istante di avvio del programma (per misurare quanto ci mette ad aprirsi, GBCAD_BENCH).
pub static AVVIO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn main() -> eframe::Result<()> {
    AVVIO.get_or_init(std::time::Instant::now);
    let args: Vec<String> = std::env::args().collect();
    // conversione DWG in un processo figlio (vedi dwg.rs)
    if let Some(code) = dwg::child_main(&args) {
        std::process::exit(code);
    }
    let file = args.get(1).cloned();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1400.0, 860.0]).with_min_inner_size([800.0, 500.0]).with_title("GB-CAD").with_icon(app::icon()),
        ..Default::default()
    };
    eframe::run_native("GB-CAD", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, file)))))
}

/// Scelta di un file da aprire. GBCAD_PICK (un percorso) salta la finestra: serve alle prove
/// automatiche dell'interfaccia, dove la finestra di sistema non c'è.
pub fn pick_file(d: rfd::FileDialog) -> Option<std::path::PathBuf> {
    match std::env::var_os("GBCAD_PICK") {
        Some(p) if !p.is_empty() => Some(p.into()),
        _ => d.pick_file(),
    }
}

/// Come pick_file, per la finestra «Salva con nome» (GBCAD_SAVE nelle prove).
pub fn save_file(d: rfd::FileDialog) -> Option<std::path::PathBuf> {
    match std::env::var_os("GBCAD_SAVE") {
        Some(p) if !p.is_empty() => Some(p.into()),
        _ => d.save_file(),
    }
}
