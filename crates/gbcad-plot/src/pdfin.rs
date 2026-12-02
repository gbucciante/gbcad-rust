//! Lettura dei PDF per i sottoposti (INSERISCIPDF) e per PDFIMPORT, in Rust puro con `hayro`:
//! le dimensioni delle pagine, l'immagine di una pagina e le sue linee vettoriali in mm.

use gbcad_core::geom::{p2, P2};
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, SoftMask,
};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{self, PathEl};

const MM_PER_PT: f64 = 25.4 / 72.0;

fn open(bytes: &[u8]) -> Result<Pdf, String> {
    Pdf::new(bytes.to_vec()).map_err(|e| match format!("{e:?}") {
        s if s.contains("ncrypt") => "il PDF è protetto da password".to_string(),
        s => format!("PDF non leggibile ({s})"),
    })
}

/// Le dimensioni di ogni pagina, in mm (come si vede: rotazione e ritaglio compresi).
pub fn page_sizes(bytes: &[u8]) -> Result<Vec<(f64, f64)>, String> {
    let pdf = open(bytes)?;
    let v: Vec<(f64, f64)> = pdf.pages().iter().map(|p| {
        let (w, h) = p.render_dimensions();
        (w as f64 * MM_PER_PT, h as f64 * MM_PER_PT)
    }).collect();
    if v.is_empty() {
        return Err("il PDF non ha pagine".into());
    }
    Ok(v)
}

/// L'immagine PNG della pagina `page` (da 1), col lato maggiore di `max_px` pixel, su fondo bianco.
/// Restituisce (png, larghezza, altezza).
pub fn render_png(bytes: &[u8], page: usize, max_px: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let pdf = open(bytes)?;
    let pages = pdf.pages();
    let pg = pages.get(page.wrapping_sub(1)).ok_or_else(|| format!("la pagina {page} non esiste"))?;
    let (w, h) = pg.render_dimensions();
    // +0.5: le dimensioni si troncano, così il lato maggiore è proprio max_px
    let k = ((max_px.clamp(64, 16000) as f32 + 0.5) / w.max(h).max(1.0)).min(65000.0 / w.max(h).max(1.0));
    let cache = hayro::RenderCache::new();
    let pm = hayro::render(pg, &cache, &InterpreterSettings::default(), &hayro::RenderSettings::default(), &hayro::PixmapSettings { x_scale: k, y_scale: k, bg_color: hayro::vello_cpu::color::palette::css::WHITE });
    let (pw, ph) = (pm.width() as u32, pm.height() as u32);
    let png = pm.into_png().map_err(|e| e.to_string())?;
    Ok((png, pw, ph))
}

pub use gbcad_core::underlay::VPath;

struct Collect {
    h: f64,
    out: Vec<VPath>,
}

impl Collect {
    fn add(&mut self, path: &kurbo::BezPath, props: &DrawProps<'_>, mode: &DrawMode) {
        let (stroke, fill, lw) = match mode {
            DrawMode::Fill(_) => (false, true, 0.0),
            DrawMode::Stroke(s) => (true, false, s.line_width as f64),
            DrawMode::FillAndStroke(_, s) => (true, true, s.line_width as f64),
            DrawMode::Invisible => return,
        };
        let t = props.transform;
        let rgb = match &props.paint {
            Paint::Color(c) => {
                let v = c.to_rgba().to_rgba8();
                [v[0], v[1], v[2]]
            }
            Paint::Pattern(_) => [128, 128, 128],
        };
        let mut parts: Vec<(Vec<P2>, bool)> = vec![];
        let h = self.h;
        let pt = |q: kurbo::Point| {
            let q = t * q;
            p2(q.x * MM_PER_PT, (h - q.y) * MM_PER_PT)
        };
        let mut flat = kurbo::BezPath::new();
        kurbo::flatten(path.iter(), 0.05, |el| flat.push(el));
        for el in flat.iter() {
            match el {
                PathEl::MoveTo(q) => parts.push((vec![pt(q)], false)),
                PathEl::LineTo(q) => {
                    if parts.is_empty() {
                        parts.push((vec![], false));
                    }
                    let last = parts.last_mut().unwrap();
                    let q = pt(q);
                    if last.0.last().is_none_or(|l| l.dist(q) > 1e-9) {
                        last.0.push(q);
                    }
                }
                PathEl::ClosePath => {
                    if let Some(l) = parts.last_mut() {
                        l.1 = true;
                    }
                }
                _ => {}
            }
        }
        parts.retain(|p| p.0.len() >= 2);
        if parts.is_empty() {
            return;
        }
        // lo spessore nel sistema della pagina: la media dei fattori di scala
        let [a, b, c, d, _, _] = t.as_coeffs();
        let k = ((a * a + b * b).sqrt() + (c * c + d * d).sqrt()) / 2.0;
        self.out.push(VPath { parts, stroke, fill, rgb, width: lw * k * MM_PER_PT });
    }
}

impl<'a> Device<'a> for Collect {
    fn draw_path(&mut self, path: &kurbo::BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.add(path, &props, mode);
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// I tracciati vettoriali della pagina `page` (da 1), in mm, origine in basso a sinistra.
pub fn page_paths(bytes: &[u8], page: usize) -> Result<Vec<VPath>, String> {
    let pdf = open(bytes)?;
    let pages = pdf.pages();
    let pg = pages.get(page.wrapping_sub(1)).ok_or_else(|| format!("la pagina {page} non esiste"))?;
    let (_, h) = pg.render_dimensions();
    let transform = pg.initial_transform(true).to_kurbo();
    let (w, hh) = pg.render_dimensions();
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(transform, kurbo::Rect::new(0.0, 0.0, w as f64, hh as f64), &cache, pg.xref(), InterpreterSettings::default());
    let mut dev = Collect { h: h as f64, out: vec![] };
    interpret_page(pg, &mut ctx, &mut dev);
    Ok(dev.out)
}

/// I segmenti della pagina in coordinate normalizzate (0..1, origine in basso a sinistra), per lo
/// snap sui sottoposti PDF.
pub fn page_segments(bytes: &[u8], page: usize) -> Result<Vec<(P2, P2)>, String> {
    let sizes = page_sizes(bytes)?;
    let (w, h) = sizes.get(page.wrapping_sub(1)).copied().ok_or("pagina inesistente")?;
    let mut out = vec![];
    for p in page_paths(bytes, page)? {
        for (pts, closed) in &p.parts {
            let n = |q: P2| p2(q.x / w, q.y / h);
            for s in pts.windows(2) {
                out.push((n(s[0]), n(s[1])));
            }
            if *closed && pts.len() > 2 {
                out.push((n(*pts.last().unwrap()), n(pts[0])));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gbcad_core::*;

    #[test]
    fn rilegge_il_pdf_stampato() {
        let mut d = Document::new();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(400.0, 0.0) });
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(0.0, 277.0) });
        d.add(Geom::Circle { c: p2(200.0, 140.0), r: 50.0 });
        let s = crate::PlotSettings { scale: Some(1.0), ..Default::default() };
        let pdf = crate::write_pdf(&crate::plot(&d, &s));
        let sizes = page_sizes(&pdf).unwrap();
        assert!((sizes[0].0 - 420.0).abs() < 0.1 && (sizes[0].1 - 297.0).abs() < 0.1, "{sizes:?}");
        let paths = page_paths(&pdf, 1).unwrap();
        // la linea orizzontale: 400 mm a scala 1:1, in basso a 10 mm dal bordo
        let horiz = paths.iter().flat_map(|p| p.parts.iter()).any(|(pts, _)| pts.len() == 2 && (pts[0].dist(pts[1]) - 400.0).abs() < 0.1 && (pts[0].y - 10.0).abs() < 0.2);
        assert!(horiz, "{:?}", paths.iter().map(|p| &p.parts).collect::<Vec<_>>());
        assert!(paths.iter().all(|p| p.stroke && p.rgb == [0, 0, 0]));
        let segs = page_segments(&pdf, 1).unwrap();
        assert!(segs.len() > 20);
        assert!(segs.iter().all(|(a, b)| (0.0..=1.0).contains(&a.x) && (0.0..=1.0).contains(&b.y)));
        let (png, w, h) = render_png(&pdf, 1, 1000).unwrap();
        assert!(png.starts_with(b"\x89PNG") && w == 1000 && (h as i32 - 707).abs() <= 1, "{w}x{h}");
        assert!(render_png(&pdf, 2, 100).is_err());
        assert!(page_sizes(b"non un pdf").is_err());
    }
}

/// Prova su un PDF vero: `GBCAD_PDF=file.pdf cargo test -p gbcad-plot pdf_esterno -- --ignored --nocapture`
#[test]
#[ignore]
fn pdf_esterno() {
    let path = std::env::var("GBCAD_PDF").unwrap();
    let b = std::fs::read(&path).unwrap();
    let sizes = page_sizes(&b).unwrap();
    let t = std::time::Instant::now();
    let paths = page_paths(&b, 1).unwrap();
    let (png, w, h) = render_png(&b, 1, 2048).unwrap();
    std::fs::write(format!("{path}.png"), png).unwrap();
    eprintln!("{} pagine, prima {:?} mm, {} tracciati, png {w}x{h}, {:?}", sizes.len(), sizes[0], paths.len(), t.elapsed());
}
