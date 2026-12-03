//! Sottoposto PDF: la pagina scelta diventa un'immagine in scala (come in GB-CAD JavaScript, che
//! usava pdf.js). La pagina la disegna `gbcad_plot::pdfin` (Rust puro): non serve installare niente.

use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

/// (pagine, larghezza e altezza della pagina `page` in mm).
pub fn info(pdf: &Path, page: Option<u32>) -> Result<(u32, f64, f64), String> {
    let bytes = std::fs::read(pdf).map_err(|e| e.to_string())?;
    let sizes = gbcad_plot::pdfin::page_sizes(&bytes)?;
    let (w, h) = sizes.get(page.unwrap_or(1).saturating_sub(1) as usize).copied().unwrap_or(sizes[0]);
    Ok((sizes.len() as u32, w, h))
}

/// Disegna la pagina in un PNG accanto al PDF (o nella cartella temporanea), lato maggiore `px`.
pub fn render(pdf: &Path, page: u32, px: u32) -> Result<PathBuf, String> {
    let bytes = std::fs::read(pdf).map_err(|e| e.to_string())?;
    let (png, _, _) = gbcad_plot::pdfin::render_png(&bytes, page as usize, px)?;
    let stem = pdf.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pdf".into());
    let name = format!("{stem}-pag{page}.png");
    let mut last = String::new();
    for dir in [pdf.parent().map(Path::to_path_buf).unwrap_or_default(), std::env::temp_dir()] {
        let out = dir.join(&name);
        match std::fs::write(&out, &png) {
            Ok(()) => return Ok(out),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// Le linee della pagina per lo snap: in memoria, e in un SVG accanto all'immagine per le volte dopo.
pub fn write_vectors(pdf: &Path, page: u32, png: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(pdf).map_err(|e| e.to_string())?;
    let segs = gbcad_plot::pdfin::page_segments(&bytes, page as usize)?;
    let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1000 1000\">\n");
    for (a, b) in &segs {
        svg.push_str(&format!("<line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\"/>\n", a.x * 1000.0, (1.0 - a.y) * 1000.0, b.x * 1000.0, (1.0 - b.y) * 1000.0));
    }
    svg.push_str("</svg>\n");
    let _ = std::fs::write(png.with_extension("svg"), svg);
    let n = segs.len();
    gbcad_core::underlay::register(&png.to_string_lossy(), segs);
    Ok(n)
}

pub fn load_vectors(svg: &Path, key: Option<&str>) -> usize {
    let Ok(text) = std::fs::read_to_string(svg) else { return 0 };
    let segs = gbcad_core::underlay::svg_segments(&text);
    let n = segs.len();
    let key = key.map(str::to_string).unwrap_or_else(|| svg.with_extension("png").to_string_lossy().to_string());
    gbcad_core::underlay::register(&key, segs);
    n
}

/// La finestra "Inserisci PDF": pagina e qualità.
pub struct PdfDlg {
    pub path: PathBuf,
    pub pages: u32,
    pub page: u32,
    pub quality: u32,
    pub err: Option<String>,
    /// PDFIMPORT: le linee diventano oggetti invece di un'immagine sottoposta
    pub import: bool,
}

impl PdfDlg {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let (pages, _, _) = info(&path, None)?;
        Ok(PdfDlg { path, pages, page: 1, quality: 4096, err: None, import: false })
    }

    /// Some(true) = inserisci, Some(false) = annulla.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut res = None;
        egui::Window::new(if self.import { "Importa PDF" } else { "Inserisci PDF" }).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(RichText::new(self.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).strong());
            egui::Grid::new("pdfg").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label(format!("Pagina (da 1 a {})", self.pages));
                ui.add(egui::DragValue::new(&mut self.page).range(1..=self.pages.max(1)));
                ui.end_row();
                if self.import {
                    return;
                }
                ui.label("Qualità dell'immagine");
                egui::ComboBox::from_id_salt("pdfq").selected_text(match self.quality {
                    2048 => "Bassa (veloce)",
                    6144 => "Alta (file più pesante)",
                    _ => "Media",
                }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.quality, 2048, "Bassa (veloce)");
                    ui.selectable_value(&mut self.quality, 4096, "Media");
                    ui.selectable_value(&mut self.quality, 6144, "Alta (file più pesante)");
                });
                ui.end_row();
            });
            ui.label(RichText::new(if self.import { "Le linee e i riempimenti della pagina diventano oggetti, in mm.\nPoi si sceglie il punto in basso a sinistra, la scala e la rotazione." } else { "La pagina si inserisce come immagine in scala reale (mm).\nPoi si sceglie il punto in basso a sinistra." }).weak());
            if let Some(e) = &self.err {
                ui.colored_label(egui::Color32::from_rgb(240, 120, 110), e);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("  OK  ").clicked() {
                    res = Some(true);
                }
                if ui.button("Annulla").clicked() {
                    res = Some(false);
                }
            });
        });
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_pdf_in_immagine() {
        let dir = std::env::temp_dir().join(format!("gbcad-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("prova.pdf");
        let mut doc = gbcad_core::Document::new();
        doc.add(gbcad_core::Geom::line(gbcad_core::p2(0.0, 0.0), gbcad_core::p2(100.0, 50.0)));
        let s = gbcad_plot::PlotSettings { paper_w: 297.0, paper_h: 210.0, ..Default::default() };
        std::fs::write(&pdf, gbcad_plot::write_pdf(&gbcad_plot::plot(&doc, &s))).unwrap();
        let (n, w, h) = info(&pdf, Some(1)).unwrap();
        assert_eq!(n, 1);
        assert!((w - 297.0).abs() < 0.5 && (h - 210.0).abs() < 0.5, "{w} x {h}");
        let png = render(&pdf, 1, 1024).unwrap();
        let (pw, ph) = image::image_dimensions(&png).unwrap();
        assert_eq!(pw.max(ph), 1024);
        // le linee del PDF per lo snap: la diagonale 0,0-100,50 del disegno c'è
        let n = write_vectors(&pdf, 1, &png).unwrap();
        assert!(n >= 1);
        let segs = gbcad_core::underlay::get(&png.to_string_lossy()).unwrap();
        let slope = segs.iter().map(|(a, b)| ((b.y - a.y) * h) / ((b.x - a.x) * w)).any(|s| (s - 0.5).abs() < 0.01);
        assert!(slope, "{segs:?}");
        // l'SVG accanto all'immagine si rilegge (riapertura del disegno)
        gbcad_core::underlay::register(&png.to_string_lossy(), vec![]);
        assert_eq!(load_vectors(&png.with_extension("svg"), None), n);
        let again = gbcad_core::underlay::get(&png.to_string_lossy()).unwrap();
        assert!(again.iter().zip(segs.iter()).all(|(a, b)| a.0.dist(b.0) < 1e-3 && a.1.dist(b.1) < 1e-3));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
