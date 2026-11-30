//! Sottoposto PDF: la pagina scelta diventa un'immagine in scala (come in GB-CAD JavaScript, che
//! usava pdf.js). Il rendering lo fanno `pdfinfo` e `pdftoppm` di Poppler, in un processo a parte
//! come gli strumenti LibreDWG: GBCAD_POPPLER, poi `poppler/bin` accanto al programma, poi il PATH.

use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::process::Command;

fn search_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(d) = std::env::var_os("GBCAD_POPPLER").map(PathBuf::from) {
        v.push(d.join("bin"));
        v.push(d.join("Library").join("bin"));
        v.push(d);
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        v.push(exe_dir.join("poppler").join("bin"));
        v.push(exe_dir.join("poppler").join("Library").join("bin"));
        v.push(exe_dir.join("poppler"));
        v.push(exe_dir);
    }
    if let Some(path) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&path));
    }
    v
}

fn which(name: &str) -> Option<PathBuf> {
    search_dirs().into_iter().flat_map(|d| ["", ".exe"].map(|e| d.join(format!("{name}{e}")))).find(|p| p.is_file())
}

const MISSING: &str = "Per inserire un PDF servono pdfinfo e pdftoppm (Poppler): mettili nella cartella «poppler» accanto a GB-CAD, oppure indica la loro cartella con la variabile GBCAD_POPPLER.";

/// Numero di pagine e dimensione (mm) di ogni pagina richiesta.
pub fn info(pdf: &Path, page: Option<u32>) -> Result<(u32, f64, f64), String> {
    let exe = which("pdfinfo").ok_or(MISSING)?;
    let mut c = Command::new(exe);
    if let Some(p) = page {
        c.args(["-f", &p.to_string(), "-l", &p.to_string()]);
    }
    let out = c.arg(pdf).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("file non leggibile").to_string());
    }
    let mut pages = 0;
    let (mut w, mut h) = (0.0, 0.0);
    for l in text.lines() {
        if let Some(r) = l.strip_prefix("Pages:") {
            pages = r.trim().parse().unwrap_or(0);
        }
        // "Page size:      595.276 x 841.89 pts (A4)" o "Page    3 size: ..."
        if l.starts_with("Page") && l.contains("size:") {
            let r = l.split("size:").nth(1).unwrap_or("");
            let n: Vec<f64> = r.split_whitespace().filter_map(|t| t.parse().ok()).collect();
            if n.len() >= 2 {
                (w, h) = (n[0] * 25.4 / 72.0, n[1] * 25.4 / 72.0);
            }
        }
    }
    if pages == 0 {
        return Err("il PDF non ha pagine".into());
    }
    Ok((pages, w, h))
}

/// Disegna la pagina in un PNG (lato lungo `px`) e restituisce il percorso dell'immagine.
pub fn render(pdf: &Path, page: u32, px: u32) -> Result<PathBuf, String> {
    let exe = which("pdftoppm").ok_or(MISSING)?;
    let stem = pdf.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pdf".into());
    let name = format!("{stem}-pag{page}");
    // accanto al PDF, così il disegno lo ritrova; se la cartella non è scrivibile, nella cartella temporanea
    let dirs = [pdf.parent().map(Path::to_path_buf).unwrap_or_default(), std::env::temp_dir()];
    let mut last = String::new();
    for dir in dirs {
        let prefix = dir.join(&name);
        let out = Command::new(&exe)
            .args(["-f", &page.to_string(), "-l", &page.to_string(), "-png", "-singlefile", "-scale-to", &px.to_string()])
            .arg(pdf)
            .arg(&prefix)
            .output()
            .map_err(|e| e.to_string())?;
        let png = prefix.with_extension("png");
        if out.status.success() && png.is_file() {
            return Ok(png);
        }
        last = String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("rendering non riuscito").to_string();
    }
    Err(last)
}

/// Le linee vettoriali della pagina, per lo snap: un SVG accanto al PNG (stesso nome), scritto da
/// `pdftocairo -svg`. Senza pdftocairo lo snap resta sui soli angoli dell'immagine.
pub fn write_vectors(pdf: &Path, page: u32, png: &Path) -> Result<usize, String> {
    let exe = which("pdftocairo").ok_or("pdftocairo (Poppler) non trovato: niente snap sulle linee del PDF")?;
    let svg = png.with_extension("svg");
    let out = Command::new(exe).args(["-svg", "-f", &page.to_string(), "-l", &page.to_string()]).arg(pdf).arg(&svg).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("conversione SVG non riuscita").to_string());
    }
    Ok(load_vectors(&svg, None))
}

/// Legge l'SVG accanto all'immagine e collega le sue linee all'immagine (chiave = percorso nel disegno).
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
}

impl PdfDlg {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let (pages, _, _) = info(&path, None)?;
        Ok(PdfDlg { path, pages, page: 1, quality: 4096, err: None })
    }

    /// Some(true) = inserisci, Some(false) = annulla.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut res = None;
        egui::Window::new("Inserisci PDF").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(RichText::new(self.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).strong());
            egui::Grid::new("pdfg").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label(format!("Pagina (da 1 a {})", self.pages));
                ui.add(egui::DragValue::new(&mut self.page).range(1..=self.pages.max(1)));
                ui.end_row();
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
            ui.label(RichText::new("La pagina si inserisce come immagine in scala reale (mm).\nPoi si sceglie il punto in basso a sinistra.").weak());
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

    /// Si esegue solo dove Poppler è installato.
    #[test]
    fn pagina_pdf_in_immagine() {
        if which("pdftoppm").is_none() || which("pdfinfo").is_none() {
            return;
        }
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
        if which("pdftocairo").is_some() {
            let n = write_vectors(&pdf, 1, &png).unwrap();
            assert!(n >= 1);
            let segs = gbcad_core::underlay::get(&png.to_string_lossy()).unwrap();
            let slope = segs.iter().map(|(a, b)| ((b.y - a.y) * h) / ((b.x - a.x) * w)).any(|s| (s - 0.5).abs() < 0.01);
            assert!(slope, "{segs:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
