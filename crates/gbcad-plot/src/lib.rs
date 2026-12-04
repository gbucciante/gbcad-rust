//! Stampa: il disegno (modello adattato al foglio, oppure un layout con le sue finestre) diventa un
//! elenco di primitive in millimetri sul foglio, che si scrive in PDF vettoriale o in SVG.
//! Come in AutoCAD: il colore 7 si stampa nero, gli spessori di linea si rispettano, la stampa
//! "monochrome" rende tutto nero, le finestre ritagliano il modello.

use gbcad_core::modify;
use gbcad_core::*;

pub mod ctb;
pub mod pdfin;
mod pdf;
mod svg;

pub use ctb::{Pen, PenTable};
pub use pdf::{write_pdf, write_pdf_pages};
pub use svg::write_svg;

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// spezzata: punti in mm, colore, spessore in mm
    Stroke { pts: Vec<P2>, rgb: [u8; 3], width: f64 },
    /// riempimento pari/dispari di uno o più contorni
    Fill { loops: Vec<Vec<P2>>, rgb: [u8; 3] },
    /// testo: inizio della linea di base, altezza, rotazione, fattore di larghezza
    Text { p: P2, height: f64, rot: f64, wf: f64, text: String, rgb: [u8; 3] },
    /// inizio e fine di un ritaglio rettangolare (finestre dei layout)
    /// ritaglio rettangolare, o sul poligono `poly` se non è vuoto (finestre sagomate)
    ClipBegin { min: P2, max: P2, poly: Vec<P2> },
    ClipEnd,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Area {
    /// lo spazio modello adattato al foglio (Estensioni)
    ModelExtents,
    /// una finestra del modello (Finestra), ritagliata
    ModelWindow(BBox),
    /// quello che si vede sullo schermo (Visualizza), ritagliato
    ModelDisplay(BBox),
    /// un layout, con le sue finestre
    Layout(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlotSettings {
    pub area: Area,
    /// foglio in mm (per i layout si usa quello del layout)
    pub paper_w: f64,
    pub paper_h: f64,
    /// scala del modello (unità di disegno per mm di carta); None = adatta al foglio
    pub scale: Option<f64>,
    pub monochrome: bool,
    pub lineweights: bool,
    pub margin: f64,
    /// tabella degli stili di stampa (CTB/PCP): colore e spessore di stampa per colore ACI
    pub pens: Option<PenTable>,
    /// spostamento dell'origine di stampa in mm; None = centra la stampa
    pub offset: Option<P2>,
    /// stampa capovolta (ruotata di 180°)
    pub upside_down: bool,
}

impl Default for PlotSettings {
    fn default() -> Self {
        PlotSettings { area: Area::ModelExtents, paper_w: 420.0, paper_h: 297.0, scale: None, monochrome: false, lineweights: true, margin: 10.0, pens: None, offset: None, upside_down: false }
    }
}

pub struct Sheet {
    pub w: f64,
    pub h: f64,
    pub prims: Vec<Prim>,
}

fn plot_rgb(doc: &Document, e: &Entity, s: &PlotSettings) -> [u8; 3] {
    if s.monochrome {
        return [0, 0, 0];
    }
    let c = doc.rgb_of(e);
    // il bianco/nero (colore 7) si stampa nero, come il colore "foreground" di AutoCAD
    let c = if c == [255, 255, 255] { [0, 0, 0] } else { c };
    match &s.pens {
        Some(t) => t.apply_rgb_style(doc.aci_of(e), plot_style(doc, e), c),
        None => c,
    }
}

/// Lo stile di stampa denominato di un oggetto: quello del suo layer.
fn plot_style<'a>(doc: &'a Document, e: &Entity) -> &'a str {
    doc.entity_layer(e).map(|l| l.plot_style.as_str()).unwrap_or("Normal")
}

fn plot_width(doc: &Document, e: &Entity, s: &PlotSettings) -> f64 {
    let w = if s.lineweights { doc.lineweight_mm(e) } else { 0.18 };
    match &s.pens {
        Some(t) => t.apply_width_style(doc.aci_of(e), plot_style(doc, e), w),
        None => w,
    }
}

/// Aggiunge le primitive di un'entità, trasformata dalla matrice `m` (disegno → mm sul foglio).
fn add_entity(out: &mut Vec<Prim>, doc: &Document, e: &Entity, m: &Affine, s: &PlotSettings, lt_k: f64) {
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    for f in flat {
        if !doc.is_visible(&f) || doc.entity_layer(&f).map(|l| !l.plot).unwrap_or(false) {
            continue;
        }
        let rgb = plot_rgb(doc, &f, s);
        let width = plot_width(doc, &f, s);
        match &f.geom {
            Geom::Viewport { .. } => {}
            Geom::MText { .. } => {
                if let Some(parts) = modify::explode(doc, &f) {
                    for p in parts {
                        add_entity(out, doc, &p, m, s, lt_k);
                    }
                }
            }
            g @ Geom::Text { value, width_factor, .. } => {
                let tg = g.transformed(m);
                if let (Geom::Text { height, rot, .. }, Some(fr)) = (&tg, tess::text_frame(&tg)) {
                    out.push(Prim::Text { p: fr[0], height: *height, rot: *rot, wf: *width_factor, text: value.clone(), rgb });
                }
            }
            Geom::Solid { pts } => {
                let q: Vec<P2> = [pts[0], pts[1], pts[3], pts[2]].iter().map(|p| m.apply(*p)).collect();
                out.push(Prim::Fill { loops: vec![q], rgb });
            }
            Geom::Wipeout { pts, frame } => {
                let q: Vec<P2> = pts.iter().map(|p| m.apply(*p)).collect();
                out.push(Prim::Fill { loops: vec![q.clone()], rgb: [255, 255, 255] });
                if *frame {
                    let mut c = q.clone();
                    if let Some(f0) = q.first() {
                        c.push(*f0);
                    }
                    out.push(Prim::Stroke { pts: c, rgb, width });
                }
            }
            g @ Geom::Hatch { grad: Some(_), .. } => {
                // sfumatura: righe sottili perpendicolari alla direzione, a pezzi di 1 mm col loro colore
                let tg = g.transformed(m);
                if let Geom::Hatch { loops, grad: Some(gr), .. } = &tg {
                    let polys = hatch::loop_polys(loops, 0.02);
                    let bb = hatch::loops_bbox(&polys);
                    let step = 0.25;
                    let lines = vec![PatLine { angle: gr.angle + std::f64::consts::FRAC_PI_2, base: P2::ZERO, offset: P2::polar(step, gr.angle + std::f64::consts::PI), dashes: vec![] }];
                    let c1 = doc.rgb_of(&f);
                    if let Some(segs) = hatch::hatch_segments(&polys, &lines, 0.05, 200_000) {
                        for (a, b) in segs {
                            let n = (((b - a).len() / 1.0).ceil() as usize).max(1);
                            for k in 0..n {
                                let (s0, s1) = (a + (b - a) * (k as f64 / n as f64), a + (b - a) * ((k + 1) as f64 / n as f64));
                                out.push(Prim::Stroke { pts: vec![s0, s1], rgb: gr.color_at(c1, (s0 + s1) * 0.5, bb.min, bb.max), width: step * 1.3 });
                            }
                        }
                    }
                }
            }
            g @ Geom::Hatch { .. } => {
                let tg = g.transformed(m);
                if let Geom::Hatch { loops, solid, lines, .. } = &tg {
                    let polys = hatch::loop_polys(loops, 0.02);
                    if *solid {
                        out.push(Prim::Fill { loops: polys, rgb });
                    } else if let Some(segs) = hatch::hatch_segments(&polys, lines, 0.1, 50_000) {
                        for (a, b) in segs {
                            out.push(Prim::Stroke { pts: vec![a, b], rgb, width: width.min(0.25) });
                        }
                    }
                }
            }
            g => {
                let pattern: Vec<f64> = doc.pattern_of(&f).iter().map(|v| v * lt_k).collect();
                let k = m.scale_factor();
                let wide = matches!(g, Geom::Polyline { width, .. } if *width > 0.0);
                let pw = if let Geom::Polyline { width: pw, .. } = g { pw * k } else { 0.0 };
                for pl in tess::tessellate(g, 0.02 / k.max(1e-12)) {
                    let pts: Vec<P2> = pl.iter().map(|p| m.apply(*p)).collect();
                    for piece in pattern::apply_pattern(&pts, &pattern, 0.3) {
                        if piece.len() >= 2 {
                            out.push(Prim::Stroke { pts: piece, rgb, width: if wide { pw.max(width) } else { width } });
                        }
                    }
                }
            }
        }
    }
}

/// Prepara il foglio da stampare.
pub fn plot(doc: &Document, s: &PlotSettings) -> Sheet {
    let mut prims = Vec::new();
    match s.area {
        Area::ModelExtents | Area::ModelWindow(_) | Area::ModelDisplay(_) => {
            let clip = match &s.area {
                Area::ModelWindow(b) | Area::ModelDisplay(b) => Some(*b),
                _ => None,
            };
            let bb = clip.unwrap_or_else(|| doc.extents(Space::Model));
            let (w, h) = (s.paper_w, s.paper_h);
            if bb.is_empty() {
                return Sheet { w, h, prims };
            }
            let aw = (w - 2.0 * s.margin).max(1.0);
            let ah = (h - 2.0 * s.margin).max(1.0);
            // mm di carta per unità di disegno
            let k = match s.scale {
                Some(sc) if sc > 0.0 => 1.0 / sc,
                _ => (aw / bb.width().max(1e-9)).min(ah / bb.height().max(1e-9)),
            };
            // centrata, oppure con l'angolo in basso a sinistra dell'area nel punto di offset
            let m = match s.offset {
                None => Affine::translate(p2(w / 2.0, h / 2.0)).then_pre(Affine::scale(k, k)).then_pre(Affine::translate(-bb.center())),
                Some(o) => Affine::translate(o + p2(s.margin, s.margin)).then_pre(Affine::scale(k, k)).then_pre(Affine::translate(-bb.min)),
            };
            let m = if s.upside_down { Affine::translate(p2(w, h)).then_pre(Affine::rotate(std::f64::consts::PI)).then_pre(m) } else { m };
            if let Some(c) = clip {
                let (a, b) = (m.apply(c.min), m.apply(c.max));
                prims.push(Prim::ClipBegin { min: p2(a.x.min(b.x), a.y.min(b.y)), max: p2(a.x.max(b.x), a.y.max(b.y)), poly: vec![] });
            }
            for e in &doc.model {
                add_entity(&mut prims, doc, e, &m, s, k * doc.header.ltscale.max(1e-9) / doc.header.ltscale.max(1e-9));
            }
            if clip.is_some() {
                prims.push(Prim::ClipEnd);
            }
            Sheet { w, h, prims }
        }
        Area::Layout(i) => {
            let Some(l) = doc.layouts.get(i) else { return Sheet { w: s.paper_w, h: s.paper_h, prims } };
            let id = Affine::IDENTITY;
            for e in &l.entities {
                if let Geom::Viewport { c, w, h, view_c, view_h, on } = &e.geom {
                    if !*on || *view_h <= 0.0 {
                        continue;
                    }
                    let k = h / view_h;
                    let m = Affine::translate(*c).then_pre(Affine::scale(k, k)).then_pre(Affine::translate(-*view_c));
                    let shape = doc.vp_clip_pts(e);
                    prims.push(Prim::ClipBegin { min: *c - p2(w / 2.0, h / 2.0), max: *c + p2(w / 2.0, h / 2.0), poly: shape.clone().unwrap_or_default() });
                    // PSLTSCALE = 1: i tratteggi delle linee hanno la stessa lunghezza sul foglio
                    let frozen = doc.vp_frozen.get(&e.id);
                    doc.anno_vp.set(Some(view_h / h));
                    for me in &doc.model {
                        if frozen.is_some_and(|f| f.iter().any(|n| n.eq_ignore_ascii_case(&me.props.layer))) {
                            continue;
                        }
                        add_entity(&mut prims, doc, me, &m, s, 1.0);
                    }
                    doc.anno_vp.set(None);
                    prims.push(Prim::ClipEnd);
                    // il bordo della finestra, se il suo layer si stampa
                    let lay = doc.entity_layer(e);
                    if lay.map(|l| l.plot && l.visible()).unwrap_or(true) {
                        let (a, b) = (*c - p2(w / 2.0, h / 2.0), *c + p2(w / 2.0, h / 2.0));
                        let pts = match shape {
                            Some(mut p) => {
                                p.push(p[0]);
                                p
                            }
                            None => vec![a, p2(b.x, a.y), b, p2(a.x, b.y), a],
                        };
                        prims.push(Prim::Stroke { pts, rgb: plot_rgb(doc, e, s), width: if s.lineweights { doc.lineweight_mm(e) } else { 0.18 } });
                    }
                } else {
                    add_entity(&mut prims, doc, e, &id, s, 1.0);
                }
            }
            if s.upside_down {
                let r = Affine::translate(p2(l.paper_w, l.paper_h)).then_pre(Affine::rotate(std::f64::consts::PI));
                for p in &mut prims {
                    transform_prim(p, &r);
                }
            }
            Sheet { w: l.paper_w, h: l.paper_h, prims }
        }
    }
}

/// Trasforma una primitiva già sul foglio (per la stampa capovolta dei layout).
fn transform_prim(p: &mut Prim, m: &Affine) {
    match p {
        Prim::Stroke { pts, .. } => pts.iter_mut().for_each(|q| *q = m.apply(*q)),
        Prim::Fill { loops, .. } => loops.iter_mut().flatten().for_each(|q| *q = m.apply(*q)),
        Prim::Text { p, rot, .. } => {
            *p = m.apply(*p);
            *rot += std::f64::consts::PI;
        }
        Prim::ClipBegin { min, max, poly } => {
            let (a, b) = (m.apply(*min), m.apply(*max));
            *min = p2(a.x.min(b.x), a.y.min(b.y));
            *max = p2(a.x.max(b.x), a.y.max(b.y));
            poly.iter_mut().for_each(|q| *q = m.apply(*q));
        }
        Prim::ClipEnd => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabella_di_stampa_colore_e_spessore() {
        let mut d = Document::new();
        d.add_with(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 0.0) }, Props { color: Color::Aci(1), ..Default::default() });
        d.add_with(Geom::Line { a: p2(0.0, 10.0), b: p2(100.0, 10.0) }, Props { color: Color::Rgb(0, 200, 0), ..Default::default() });
        let strokes = |s: &PlotSettings| -> Vec<([u8; 3], f64)> {
            plot(&d, s).prims.iter().filter_map(|p| if let Prim::Stroke { rgb, width, .. } = p { Some((*rgb, *width)) } else { None }).collect()
        };
        let mut t = PenTable::monochrome();
        t.pens[1].as_mut().unwrap().width = Some(0.7);
        let s = PlotSettings { pens: Some(t), ..Default::default() };
        let v = strokes(&s);
        assert_eq!(v[0], ([0, 0, 0], 0.7));
        // i colori RGB non hanno un indice ACI: restano come sono
        assert_eq!(v[1].0, [0, 200, 0]);
    }

    #[test]
    fn finestra_offset_capovolta_e_stili_denominati() {
        let mut d = Document::new();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 0.0) });
        d.add(Geom::Line { a: p2(500.0, 500.0), b: p2(600.0, 500.0) });
        let win = BBox::from_pts(p2(-10.0, -10.0), p2(110.0, 10.0));
        let s = PlotSettings { area: Area::ModelWindow(win), scale: Some(1.0), offset: Some(p2(0.0, 0.0)), ..Default::default() };
        let sh = plot(&d, &s);
        assert!(matches!(sh.prims.first(), Some(Prim::ClipBegin { .. })));
        let first = sh.prims.iter().find_map(|p| if let Prim::Stroke { pts, .. } = p { Some(pts.clone()) } else { None }).unwrap();
        // l'angolo della finestra nell'origine (più il margine di 10)
        assert!(first[0].dist(p2(20.0, 20.0)) < 1e-9, "{first:?}");
        let sh = plot(&d, &PlotSettings { upside_down: true, ..s.clone() });
        let first = sh.prims.iter().find_map(|p| if let Prim::Stroke { pts, .. } = p { Some(pts.clone()) } else { None }).unwrap();
        assert!(first[0].dist(p2(400.0, 277.0)) < 1e-9, "{first:?}");
        // STB: lo stile del layer
        d.ensure_layer("MURI").plot_style = "Spesso".into();
        d.add_with(Geom::Line { a: p2(0.0, 5.0), b: p2(100.0, 5.0) }, Props { layer: "MURI".into(), ..Default::default() });
        let mut t = PenTable::new_stb("x.stb");
        t.named_pens.push(("Spesso".into(), Pen { width: Some(0.7), ..Default::default() }));
        let sh = plot(&d, &PlotSettings { pens: Some(t), ..s });
        let w: Vec<f64> = sh.prims.iter().filter_map(|p| if let Prim::Stroke { width, .. } = p { Some(*width) } else { None }).collect();
        assert!(w.contains(&0.7) && w.iter().filter(|x| **x == 0.7).count() == 1, "{w:?}");
    }

    #[test]
    fn plot_model_and_layout_to_pdf_and_svg() {
        let mut d = Document::new();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(1000.0, 500.0) });
        d.add(Geom::text(p2(10.0, 10.0), 50.0, "Pianta 1:100 Ø ±"));
        d.add(hatch::make_hatch(vec![vec![Vertex { p: p2(0.0, 0.0), bulge: 0.0 }, Vertex { p: p2(200.0, 0.0), bulge: 0.0 }, Vertex { p: p2(200.0, 200.0), bulge: 0.0 }]], "SOLID", 1.0, 0.0));
        let sh = plot(&d, &PlotSettings::default());
        assert!(sh.prims.iter().any(|p| matches!(p, Prim::Text { .. })));
        assert!(sh.prims.iter().any(|p| matches!(p, Prim::Fill { .. })));
        // tutto dentro il foglio coi margini
        for p in &sh.prims {
            if let Prim::Stroke { pts, .. } = p {
                for q in pts {
                    assert!(q.x >= 9.9 && q.x <= 410.1 && q.y >= 9.9 && q.y <= 287.1, "{q:?}");
                }
            }
        }
        let pdf = write_pdf(&sh);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let svg = write_svg(&sh);
        assert!(svg.contains("<svg") && svg.contains("Pianta"));
        // layout con finestra in scala
        d.space = Space::Layout(0);
        d.add(Geom::Viewport { c: p2(200.0, 150.0), w: 300.0, h: 200.0, view_c: p2(500.0, 250.0), view_h: 2000.0, on: true });
        let sh = plot(&d, &PlotSettings { area: Area::Layout(0), ..Default::default() });
        assert!(sh.prims.iter().any(|p| matches!(p, Prim::ClipBegin { .. })));
        assert_eq!(sh.w, 420.0);
    }
}
