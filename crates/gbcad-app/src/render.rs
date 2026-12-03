//! Disegno delle entità sul canvas di egui: tipi di linea, spessori, testi ruotati, pieni,
//! evidenziazione della selezione, marcatori di snap, griglia, icona UCS.

use eframe::egui::{self, epaint, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use gbcad_core::snap::SnapKind;
use gbcad_core::*;

/// Vista: centro (in coordinate del disegno) e scala (pixel per unità).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub c: P2,
    pub s: f64,
}

impl Default for View {
    fn default() -> Self {
        View { c: P2::new(210.0, 148.5), s: 2.0 }
    }
}

impl View {
    /// Affine schermo ← disegno (con l'asse Y rovesciato).
    pub fn to_screen(&self, rect: Rect) -> Affine {
        let rc = rect.center();
        Affine::translate(P2::new(rc.x as f64, rc.y as f64)).then_pre(Affine::scale(self.s, -self.s)).then_pre(Affine::translate(-self.c))
    }
    pub fn to_world(&self, rect: Rect, p: Pos2) -> P2 {
        let rc = rect.center();
        P2::new(self.c.x + (p.x - rc.x) as f64 / self.s, self.c.y - (p.y - rc.y) as f64 / self.s)
    }
    pub fn fit(&mut self, bb: &BBox, rect: Rect) {
        if bb.is_empty() {
            return;
        }
        let w = bb.width().max(1e-9);
        let h = bb.height().max(1e-9);
        let s = ((rect.width() as f64 * 0.92) / w).min((rect.height() as f64 * 0.92) / h);
        if s.is_finite() && s > 0.0 {
            self.s = s.clamp(1e-9, 1e9);
            self.c = bb.center();
        }
    }
    pub fn zoom_at(&mut self, rect: Rect, at: Pos2, factor: f64) {
        let w = self.to_world(rect, at);
        self.s = (self.s * factor).clamp(1e-9, 1e9);
        let w2 = self.to_world(rect, at);
        self.c = self.c + (w - w2);
    }
}

#[inline]
pub fn pos(m: &Affine, p: P2) -> Pos2 {
    let q = m.apply(p);
    Pos2::new(q.x as f32, q.y as f32)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub struct Style {
    pub paper_white: bool,
    pub lwt: bool,
}

/// Colore visibile: il bianco/nero (ACI 7) si adatta allo sfondo come in AutoCAD.
pub fn display_color(c: [u8; 3], paper_white: bool) -> Color32 {
    if paper_white && c[0] > 240 && c[1] > 240 && c[2] > 240 {
        Color32::BLACK
    } else {
        rgb(c)
    }
}

/// Disegna un'entità (con tutti i blocchi esplosi) con l'affine schermo←disegno `m`.
pub fn draw_entity(p: &Painter, doc: &Document, e: &Entity, m: &Affine, st: &Style, over: Option<(Color32, f32)>) {
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    let k = m.scale_factor().max(1e-12);
    let tol = 0.35 / k;
    for f in &flat {
        if !doc.is_visible(f) {
            continue;
        }
        let col = over.map(|o| o.0).unwrap_or_else(|| display_color(doc.rgb_of(f), st.paper_white));
        let w = match over {
            Some(o) => o.1,
            None if st.lwt => ((doc.lineweight_mm(f) * 3.78) as f32).max(1.0),
            None => 1.0,
        };
        let stroke = Stroke::new(w, col);
        match &f.geom {
            g @ (Geom::Text { .. } | Geom::MText { .. }) => draw_text(p, g, m, col),
            Geom::Solid { pts } => {
                let poly: Vec<Pos2> = [pts[0], pts[1], pts[3], pts[2]].iter().map(|q| pos(m, *q)).collect();
                p.add(Shape::convex_polygon(poly, col, Stroke::new(1.0_f32, col)));
            }
            Geom::XLine { p: q, dir, ray } => {
                // si taglia sul riquadro della vista, in coordinate dello schermo
                let r = p.clip_rect().expand(4.0);
                let s = m.apply(*q);
                let d = m.apply_vec(*dir);
                let (mut t0, mut t1) = (if *ray { 0.0 } else { f64::NEG_INFINITY }, f64::INFINITY);
                for (o, dd, lo, hi) in [(s.x, d.x, r.min.x as f64, r.max.x as f64), (s.y, d.y, r.min.y as f64, r.max.y as f64)] {
                    if dd.abs() < 1e-12 {
                        if o < lo || o > hi {
                            t1 = f64::NEG_INFINITY;
                        }
                    } else {
                        let (a, b) = ((lo - o) / dd, (hi - o) / dd);
                        t0 = t0.max(a.min(b));
                        t1 = t1.min(a.max(b));
                    }
                }
                if t1 > t0 {
                    let (u, v) = (s + d * t0, s + d * t1);
                    p.line_segment([Pos2::new(u.x as f32, u.y as f32), Pos2::new(v.x as f32, v.y as f32)], stroke);
                }
            }
            Geom::Point { p: q, .. } => {
                let s = pos(m, *q);
                p.circle_filled(s, 1.5, col);
            }
            Geom::Viewport { .. } => {}
            Geom::Hatch { grad: Some(_), .. } if over.is_none() => draw_hatch_gradient(p, &f.geom, m, doc.rgb_of(f), st.paper_white),
            Geom::Hatch { .. } => draw_hatch(p, &f.geom, m, col, over.is_some()),
            Geom::Wipeout { pts, frame } => {
                if over.is_none() {
                    let bg = if st.paper_white { Color32::WHITE } else { BG_MODEL };
                    let loops = vec![pts.iter().map(|q| Vertex { p: *q, bulge: 0.0 }).collect::<Vec<_>>()];
                    let h = Geom::Hatch { loops, pattern: "SOLID".into(), scale: 1.0, angle: 0.0, solid: true, lines: vec![], grad: None };
                    draw_hatch(p, &h, m, bg, false);
                }
                if *frame || over.is_some() {
                    let mut v: Vec<Pos2> = pts.iter().map(|q| pos(m, *q)).collect();
                    if let Some(f0) = v.first().copied() {
                        v.push(f0);
                    }
                    p.add(Shape::line(v, stroke));
                }
            }
            g => {
                let pattern = if over.is_some() { vec![] } else { doc.pattern_of(f) };
                for pl in tess::tessellate(g, tol) {
                    let pieces = pattern::apply_pattern(&pl, &pattern, 4.0 / k);
                    for piece in pieces {
                        if piece.len() < 2 {
                            continue;
                        }
                        let pts: Vec<Pos2> = piece.iter().map(|q| pos(m, *q)).collect();
                        p.add(Shape::line(pts, stroke));
                    }
                }
                if let Geom::Polyline { width, .. } = g {
                    if *width > 0.0 && over.is_none() {
                        let ww = (*width * k) as f32;
                        for pl in tess::tessellate(g, tol) {
                            let pts: Vec<Pos2> = pl.iter().map(|q| pos(m, *q)).collect();
                            p.add(Shape::line(pts, Stroke::new(ww.max(1.0), col)));
                        }
                    }
                }
            }
        }
    }
}

/// Oggetti selezionati durante un comando: tratteggiati, come in AutoCAD («Selezionare oggetti»).
/// Testi, riempimenti e punti restano evidenziati pieni.
pub fn draw_entity_dashed(p: &Painter, doc: &Document, e: &Entity, m: &Affine, col: Color32, w: f32, bg: Color32) {
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    let k = m.scale_factor().max(1e-12);
    let tol = 0.35 / k;
    let stroke = Stroke::new(w, col);
    for f in &flat {
        if !doc.is_visible(f) {
            continue;
        }
        match &f.geom {
            Geom::Text { .. } | Geom::MText { .. } | Geom::Solid { .. } | Geom::Point { .. } | Geom::Hatch { .. } | Geom::Wipeout { .. } | Geom::Viewport { .. } => {
                draw_entity(p, doc, f, m, &Style { paper_white: false, lwt: false }, Some((col, w)));
            }
            g => {
                for pl in tess::tessellate(g, tol) {
                    if pl.len() < 2 {
                        continue;
                    }
                    let pts: Vec<Pos2> = pl.iter().map(|q| pos(m, *q)).collect();
                    // prima si copre l'oggetto con il colore dello sfondo, così i vuoti del tratteggio si vedono
                    p.add(Shape::line(pts.clone(), Stroke::new(w + 1.5, bg)));
                    p.extend(Shape::dashed_line(&pts, stroke, 8.0, 5.0));
                }
            }
        }
    }
}

/// Tratteggio: si calcola direttamente in pixel (il contorno trasformato sullo schermo); il pieno
/// è un tratteggio orizzontale con passo di un pixel, così le isole funzionano senza triangolare.
fn draw_hatch(p: &Painter, g: &Geom, m: &Affine, col: Color32, highlight: bool) {
    let sg = g.transformed(m);
    let Geom::Hatch { loops, solid, lines, .. } = &sg else { return };
    let polys = gbcad_core::hatch::loop_polys(loops, 0.4);
    let bb = gbcad_core::hatch::loops_bbox(&polys);
    let clip = p.clip_rect();
    if bb.is_empty() || bb.max.x < clip.min.x as f64 || bb.min.x > clip.max.x as f64 || bb.max.y < clip.min.y as f64 || bb.min.y > clip.max.y as f64 {
        return;
    }
    let boundary = |p: &Painter, c: Color32| {
        for l in &polys {
            let mut pts: Vec<Pos2> = l.iter().map(|q| Pos2::new(q.x as f32, q.y as f32)).collect();
            pts.push(pts[0]);
            p.add(Shape::line(pts, Stroke::new(1.0_f32, c)));
        }
    };
    if highlight {
        boundary(p, col);
        return;
    }
    let segs = if *solid {
        let fill = vec![gbcad_core::PatLine { angle: 0.0, base: gbcad_core::p2(0.0, 0.5), offset: gbcad_core::p2(0.0, 1.0), dashes: vec![] }];
        gbcad_core::hatch::hatch_segments(&polys, &fill, 0.5, 6000)
    } else {
        gbcad_core::hatch::hatch_segments(&polys, lines, 0.8, 4000)
    };
    match segs {
        Some(s) => {
            let w = if *solid { 1.3_f32 } else { 1.0_f32 };
            for (a, b) in s {
                p.line_segment([Pos2::new(a.x as f32, a.y as f32), Pos2::new(b.x as f32, b.y as f32)], Stroke::new(w, col));
            }
        }
        // troppo fitto a questo zoom: solo il contorno, come AutoCAD
        None => boundary(p, col),
    }
}

/// Colore di fondo dello spazio modello (le coperture lo usano per nascondere).
pub const BG_MODEL: Color32 = Color32::from_rgb(33, 40, 48);

/// Tratteggio sfumato: righe orizzontali di un pixel divise in pezzi, ciascuno col suo colore.
fn draw_hatch_gradient(p: &Painter, g: &Geom, m: &Affine, c1: [u8; 3], paper_white: bool) {
    let sg = g.transformed(m);
    let Geom::Hatch { loops, grad: Some(gr), .. } = &sg else { return };
    let polys = gbcad_core::hatch::loop_polys(loops, 0.4);
    let bb = gbcad_core::hatch::loops_bbox(&polys);
    let clip = p.clip_rect();
    if bb.is_empty() || bb.max.x < clip.min.x as f64 || bb.min.x > clip.max.x as f64 || bb.max.y < clip.min.y as f64 || bb.min.y > clip.max.y as f64 {
        return;
    }
    let fill = vec![gbcad_core::PatLine { angle: 0.0, base: gbcad_core::p2(0.0, 0.5), offset: gbcad_core::p2(0.0, 1.0), dashes: vec![] }];
    let Some(segs) = gbcad_core::hatch::hatch_segments(&polys, &fill, 0.5, 6000) else { return };
    let _ = paper_white;
    for (a, b) in segs {
        let n = (((b - a).len() / 6.0).ceil() as usize).max(1);
        for k in 0..n {
            let (s0, s1) = (a + (b - a) * (k as f64 / n as f64), a + (b - a) * ((k + 1) as f64 / n as f64));
            let c = gr.color_at(c1, (s0 + s1) * 0.5, bb.min, bb.max);
            p.line_segment([Pos2::new(s0.x as f32, s0.y as f32), Pos2::new(s1.x as f32 + 0.5, s1.y as f32)], Stroke::new(1.3_f32, Color32::from_rgb(c[0], c[1], c[2])));
        }
    }
}

fn draw_text(p: &Painter, g: &Geom, m: &Affine, col: Color32) {
    let k = m.scale_factor();
    let (lines, height, rot, frame) = match g {
        Geom::Text { value, height, rot, .. } => (vec![value.clone()], *height, *rot, tess::text_frame(g).unwrap()),
        Geom::MText { value, height, rot, .. } => (value.split("\\P").map(|s| s.to_string()).collect(), *height, *rot, tess::text_frame(g).unwrap()),
        _ => return,
    };
    let hpx = height * k;
    if hpx < 2.0 {
        // troppo piccolo: si disegna il riquadro, come fa AutoCAD con i testi minuscoli
        if hpx > 0.3 {
            let pts: Vec<Pos2> = [frame[0], frame[1]].iter().map(|q| pos(m, *q)).collect();
            p.add(Shape::line(pts, Stroke::new(1.0_f32, col.gamma_multiply(0.6))));
        }
        return;
    }
    if hpx > 4000.0 {
        return;
    }
    let size = (hpx / 0.72) as f32;
    let up = P2::polar(1.0, rot).perp();
    let line_h = if lines.len() > 1 { height * 1.66 } else { 0.0 };
    // il riquadro parte dal basso: la prima riga sta in cima
    let top = frame[3];
    for (i, l) in lines.iter().enumerate() {
        let base_top = top - up * (line_h * i as f64);
        // l'em del font supera l'altezza delle maiuscole: si alza un poco il riquadro
        let anchor = base_top + up * (height * 0.28);
        let galley = p.layout_no_wrap(l.clone(), FontId::proportional(size), col);
        let mut ts = epaint::TextShape::new(pos(m, anchor), galley, col);
        ts.angle = -(rot as f32);
        p.add(ts);
    }
}

/// Griglia a punti adattiva (come la griglia di AutoCAD a quadretti chiari).
/// Griglia allineata all'UCS (origine e rotazione).
pub fn draw_grid(p: &Painter, rect: Rect, view: &View, spacing: f64, dark: bool, origin: P2, angle: f64) {
    let mut s = spacing.max(1e-9);
    while s * view.s < 12.0 {
        s *= 5.0;
    }
    while s * view.s > 120.0 {
        s /= 5.0;
    }
    let (sn, cs) = angle.sin_cos();
    let to_ucs = |q: P2| {
        let d = q - origin;
        P2::new(d.x * cs + d.y * sn, -d.x * sn + d.y * cs)
    };
    let to_w = |q: P2| origin + P2::new(q.x * cs - q.y * sn, q.x * sn + q.y * cs);
    let mut bb = gbcad_core::BBox::EMPTY;
    for c in [rect.left_bottom(), rect.right_top(), rect.left_top(), rect.right_bottom()] {
        bb.add(to_ucs(view.to_world(rect, c)));
    }
    let x0 = (bb.min.x / s).floor() as i64;
    let x1 = (bb.max.x / s).ceil() as i64;
    let y0 = (bb.min.y / s).floor() as i64;
    let y1 = (bb.max.y / s).ceil() as i64;
    if (x1 - x0) * (y1 - y0) > 40_000 {
        return;
    }
    let m = view.to_screen(rect);
    let minor = if dark { Color32::from_rgb(46, 54, 66) } else { Color32::from_rgb(225, 225, 225) };
    let major = if dark { Color32::from_rgb(60, 70, 86) } else { Color32::from_rgb(200, 200, 200) };
    let clip = p.with_clip_rect(rect);
    let ui = UCS_ICON.with(|c| c.get());
    let (ax_y, ax_x) = if ui.axes { (ui.y, ui.x) } else { (Color32::from_rgb(70, 110, 70), Color32::from_rgb(120, 70, 70)) };
    for i in x0..=x1 {
        let a = pos(&m, to_w(P2::new(i as f64 * s, bb.min.y)));
        let b = pos(&m, to_w(P2::new(i as f64 * s, bb.max.y)));
        clip.line_segment([a, b], Stroke::new(1.0_f32, if i == 0 { ax_y } else if i % 5 == 0 { major } else { minor }));
    }
    for j in y0..=y1 {
        let a = pos(&m, to_w(P2::new(bb.min.x, j as f64 * s)));
        let b = pos(&m, to_w(P2::new(bb.max.x, j as f64 * s)));
        clip.line_segment([a, b], Stroke::new(1.0_f32, if j == 0 { ax_x } else if j % 5 == 0 { major } else { minor }));
    }
}

thread_local! {
    /// Come disegnare l'icona e gli assi dell'UCS (dalle Opzioni).
    pub static UCS_ICON: std::cell::Cell<crate::prefs::UcsIcon> = std::cell::Cell::new(crate::prefs::UcsIcon::default());
}

/// Icona dell'UCS, ruotata come l'UCS; il quadratino all'origine degli assi indica che è attivo
/// l'UCS globale (WCS), come in AutoCAD. `origin`: posizione sullo schermo dell'origine dell'UCS.
pub fn draw_ucs_icon(p: &Painter, rect: Rect, angle: f64, world: bool) {
    draw_ucs_icon_at(p, rect, angle, world, None);
}

pub fn draw_ucs_icon_at(p: &Painter, rect: Rect, angle: f64, world: bool, origin: Option<Pos2>) {
    let st = UCS_ICON.with(|c| c.get());
    draw_ucs_icon_with(p, rect, angle, world, &st, origin);
}

pub fn draw_ucs_icon_with(p: &Painter, rect: Rect, angle: f64, world: bool, st: &crate::prefs::UcsIcon, origin: Option<Pos2>) {
    use crate::prefs::{UcsShow, UcsStyle};
    if st.show == UcsShow::Never || (st.show == UcsShow::NotWorld && world) {
        return;
    }
    let len = st.size;
    let off = (len * 0.6 + 18.0).max(40.0);
    let corner = Pos2::new(rect.left() + off, rect.bottom() - off);
    let margin = len * 0.4;
    let o = match origin {
        Some(o) if st.at_origin && rect.shrink(margin + len).contains(o) => o,
        _ => if rect.width() < 200.0 { rect.center() - egui::vec2(len * 0.4, -len * 0.4) } else { corner },
    };
    let (red, green) = (st.x, st.y);
    let (s, c) = (angle as f32).sin_cos();
    let vx = egui::vec2(c, -s) * len;
    let vy = egui::vec2(-s, -c) * len;
    let w = (len / 18.0).clamp(1.0, 3.0);
    match st.style {
        UcsStyle::Arrows => {
            p.arrow(o, vx, Stroke::new(w, red));
            p.arrow(o, vy, Stroke::new(w, green));
        }
        UcsStyle::Simple => {
            p.line_segment([o, o + vx], Stroke::new(w, red));
            p.line_segment([o, o + vy], Stroke::new(w, green));
        }
        UcsStyle::Classic => {
            // squadra: due bracci con la punta a freccia aperta e il riquadro all'angolo
            let g = Color32::from_gray(210);
            p.line_segment([o, o + vx], Stroke::new(w, red));
            p.line_segment([o, o + vy], Stroke::new(w, green));
            for (v, col) in [(vx, red), (vy, green)] {
                let n = egui::vec2(-v.y, v.x) * 0.12;
                let tip = o + v;
                p.line_segment([tip, tip - v * 0.22 + n], Stroke::new(w, col));
                p.line_segment([tip, tip - v * 0.22 - n], Stroke::new(w, col));
            }
            let k = 0.28;
            p.add(Shape::closed_line(vec![o, o + vx * k, o + (vx + vy) * k, o + vy * k], Stroke::new(1.0_f32, g)));
        }
    }
    if st.labels {
        let fs = (len / 3.0).clamp(9.0, 22.0);
        p.text(o + vx * 1.22, egui::Align2::CENTER_CENTER, "X", FontId::proportional(fs), red);
        p.text(o + vy * 1.22, egui::Align2::CENTER_CENTER, "Y", FontId::proportional(fs), green);
    }
    if world && st.style != UcsStyle::Classic {
        let q = (len * 0.22).max(6.0);
        p.rect_stroke(Rect::from_center_size(o + (vx + vy) * 0.12, egui::vec2(q, q)), 0.0, Stroke::new(1.5_f32, Color32::from_gray(200)));
    }
}

/// Marcatori di snap con le forme di AutoCAD.
pub fn draw_snap_marker(p: &Painter, at: Pos2, kind: SnapKind) {
    let c = Color32::from_rgb(255, 210, 0);
    let s = Stroke::new(2.0_f32, c);
    let r = 6.0;
    match kind {
        SnapKind::End => {
            p.rect_stroke(Rect::from_center_size(at, egui::vec2(2.0 * r, 2.0 * r)), 0.0, s);
        }
        SnapKind::Mid => {
            let pts = vec![at + egui::vec2(0.0, -r), at + egui::vec2(r, r * 0.8), at + egui::vec2(-r, r * 0.8)];
            p.add(Shape::closed_line(pts, s));
        }
        SnapKind::Center => {
            p.circle_stroke(at, r, s);
        }
        SnapKind::Quadrant => {
            let pts = vec![at + egui::vec2(0.0, -r), at + egui::vec2(r, 0.0), at + egui::vec2(0.0, r), at + egui::vec2(-r, 0.0)];
            p.add(Shape::closed_line(pts, s));
        }
        SnapKind::Intersection => {
            p.line_segment([at + egui::vec2(-r, -r), at + egui::vec2(r, r)], s);
            p.line_segment([at + egui::vec2(-r, r), at + egui::vec2(r, -r)], s);
        }
        SnapKind::Perpendicular => {
            p.line_segment([at + egui::vec2(-r, r), at + egui::vec2(r, r)], s);
            p.line_segment([at + egui::vec2(-r, r), at + egui::vec2(-r, -r)], s);
            p.line_segment([at + egui::vec2(-r, 0.0), at + egui::vec2(0.0, 0.0)], s);
            p.line_segment([at + egui::vec2(0.0, 0.0), at + egui::vec2(0.0, r)], s);
        }
        SnapKind::Tangent => {
            p.circle_stroke(at, r * 0.8, s);
            p.line_segment([at + egui::vec2(-r, -r), at + egui::vec2(r, -r)], s);
        }
        SnapKind::Nearest => {
            let pts = vec![at + egui::vec2(-r, -r), at + egui::vec2(r, -r), at + egui::vec2(-r, r), at + egui::vec2(r, r)];
            p.add(Shape::closed_line(pts, s));
        }
        SnapKind::Node => {
            p.circle_stroke(at, r, s);
            p.line_segment([at + egui::vec2(-r, -r), at + egui::vec2(r, r)], s);
            p.line_segment([at + egui::vec2(-r, r), at + egui::vec2(r, -r)], s);
        }
        SnapKind::Insertion => {
            p.rect_stroke(Rect::from_min_size(at + egui::vec2(-r, -r), egui::vec2(r, r)), 0.0, s);
            p.rect_stroke(Rect::from_min_size(at, egui::vec2(r, r)), 0.0, s);
        }
        SnapKind::GeoCenter => {
            let pts: Vec<Pos2> = (0..5).map(|k| at + egui::Vec2::angled(-std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0) * r).collect();
            p.add(Shape::closed_line(pts, s));
            p.circle_filled(at, 1.5, c);
        }
        SnapKind::Extension => {
            for k in [-1.0_f32, 0.0, 1.0] {
                p.circle_filled(at + egui::vec2(k * r * 0.8, 0.0), 1.6, c);
            }
        }
        SnapKind::Parallel => {
            p.line_segment([at + egui::vec2(-r, r * 0.6), at + egui::vec2(-r * 0.2, -r)], s);
            p.line_segment([at + egui::vec2(r * 0.2, r), at + egui::vec2(r, -r * 0.6)], s);
        }
    }
}

/// Linea tratteggiata in pixel (per le finestre di selezione "interseca").
pub fn dashed_line(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    p.extend(Shape::dashed_line(&[a, b], stroke, 6.0, 4.0));
}

pub fn dashed_rect(p: &Painter, r: Rect, stroke: Stroke) {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    for w in pts.windows(2) {
        p.extend(Shape::dashed_line(&[w[0], w[1]], stroke, 6.0, 4.0));
    }
}

/// Barre dei vincoli geometrici: icone grigie accanto agli oggetti vincolati, come in AutoCAD.
pub fn draw_constraint_bars(p: &Painter, doc: &Document, m: &Affine) {
    use gbcad_core::constraint::{bar_anchor, ConKind};
    use std::collections::HashMap;
    // per ogni punto di ancoraggio (arrotondato in pixel) l'elenco delle icone
    let mut bars: HashMap<(i32, i32), (Pos2, Vec<ConKind>)> = HashMap::new();
    draw_dim_constraints(p, doc, m);
    for c in doc.constraints.iter().filter(|c| !c.kind.dimensional()) {
        for r in c.refs() {
            let Some(e) = doc.get(r.ent) else { continue };
            let Some(a) = bar_anchor(&e.geom, r) else { continue };
            let sp = pos(m, a) + egui::vec2(0.0, 14.0);
            let key = ((sp.x / 4.0) as i32, (sp.y / 4.0) as i32);
            let entry = bars.entry(key).or_insert((sp, vec![]));
            entry.1.push(c.kind);
        }
    }
    let s = 14.0;
    for (_, (sp, kinds)) in bars {
        let w = kinds.len() as f32 * (s + 2.0) + 2.0;
        let r0 = Rect::from_min_size(sp - egui::vec2(w / 2.0, s / 2.0 + 2.0), egui::vec2(w, s + 4.0));
        p.rect_filled(r0, 2.0, Color32::from_rgb(70, 74, 82));
        p.rect_stroke(r0, 2.0, Stroke::new(1.0_f32, Color32::from_gray(140)));
        for (i, k) in kinds.iter().enumerate() {
            let c = r0.min + egui::vec2(2.0 + i as f32 * (s + 2.0) + s / 2.0, 2.0 + s / 2.0);
            constraint_icon(p, c, s * 0.42, *k);
        }
    }
}

fn constraint_icon(p: &Painter, c: Pos2, h: f32, k: gbcad_core::constraint::ConKind) {
    use gbcad_core::constraint::ConKind::*;
    let st = Stroke::new(1.5_f32, Color32::from_gray(235));
    let v = |x: f32, y: f32| c + egui::vec2(x * h, y * h);
    match k {
        Horizontal => {
            p.line_segment([v(-1.0, 0.0), v(1.0, 0.0)], st);
            p.line_segment([v(-1.0, -0.5), v(-1.0, 0.5)], st);
            p.line_segment([v(1.0, -0.5), v(1.0, 0.5)], st);
        }
        Vertical => {
            p.line_segment([v(0.0, -1.0), v(0.0, 1.0)], st);
            p.line_segment([v(-0.5, -1.0), v(0.5, -1.0)], st);
            p.line_segment([v(-0.5, 1.0), v(0.5, 1.0)], st);
        }
        Parallel => {
            p.line_segment([v(-0.9, 0.7), v(-0.1, -0.9)], st);
            p.line_segment([v(0.1, 0.9), v(0.9, -0.7)], st);
        }
        Perpendicular => {
            p.line_segment([v(-0.9, 0.8), v(0.9, 0.8)], st);
            p.line_segment([v(0.0, 0.8), v(0.0, -0.9)], st);
        }
        Coincident => {
            p.rect_filled(Rect::from_center_size(c, egui::vec2(h * 0.9, h * 0.9)), 0.0, Color32::from_rgb(120, 200, 255));
        }
        Fix => {
            p.rect_filled(Rect::from_min_max(v(-0.7, -0.1), v(0.7, 0.9)), 1.0, Color32::from_rgb(240, 200, 90));
            p.circle_stroke(v(0.0, -0.3), h * 0.45, Stroke::new(1.5_f32, Color32::from_rgb(240, 200, 90)));
        }
        Equal => {
            p.line_segment([v(-0.8, -0.35), v(0.8, -0.35)], st);
            p.line_segment([v(-0.8, 0.35), v(0.8, 0.35)], st);
        }
        Concentric => {
            p.circle_stroke(c, h * 0.9, st);
            p.circle_stroke(c, h * 0.4, st);
        }
        Tangent => {
            p.circle_stroke(v(0.0, 0.25), h * 0.6, st);
            p.line_segment([v(-1.0, -0.4), v(1.0, -0.4)], st);
        }
        Collinear => {
            p.line_segment([v(-1.0, 0.6), v(1.0, -0.6)], st);
            p.circle_filled(v(-0.5, 0.3), 1.8, Color32::from_gray(235));
            p.circle_filled(v(0.5, -0.3), 1.8, Color32::from_gray(235));
        }
        Symmetric => {
            p.line_segment([v(0.0, -1.0), v(0.0, 1.0)], Stroke::new(1.0_f32, Color32::from_gray(180)));
            p.line_segment([v(-0.9, -0.6), v(-0.3, 0.6)], st);
            p.line_segment([v(0.9, -0.6), v(0.3, 0.6)], st);
        }
        Distance | DistH | DistV | Angle | Radius | Diameter => {
            p.text(c, egui::Align2::CENTER_CENTER, "d", FontId::proportional(h * 2.0), Color32::from_gray(235));
        }
    }
}

/// Vincoli dimensionali: una quota azzurra con nome e valore (d1=50), come in AutoCAD.
fn draw_dim_constraints(p: &Painter, doc: &Document, m: &Affine) {
    use gbcad_core::constraint::{points, ConKind};
    let col = Color32::from_rgb(90, 170, 255);
    let st = Stroke::new(1.0_f32, col);
    for c in doc.constraints.iter().filter(|c| c.kind.dimensional()) {
        let pt = |r: &gbcad_core::constraint::Ref| doc.get(r.ent).and_then(|e| points(&e.geom).get(r.vtx.unwrap_or(0)).copied());
        let label = format!("{}={}", c.name, match c.kind {
            ConKind::Angle => format!("{:.1}°", c.value.unwrap_or(0.0).to_degrees()),
            ConKind::Radius => format!("R{}", trim_num(c.value.unwrap_or(0.0))),
            ConKind::Diameter => format!("Ø{}", trim_num(c.value.unwrap_or(0.0))),
            _ => trim_num(c.value.unwrap_or(0.0)),
        });
        let (a, b, at) = match c.kind {
            ConKind::Distance | ConKind::DistH | ConKind::DistV => {
                let (Some(pa), Some(pb)) = (pt(&c.a), c.b.as_ref().and_then(pt)) else { continue };
                let (sa, sb) = (pos(m, pa), pos(m, pb));
                // linea di quota spostata di 18 px
                let (qa, qb) = match c.kind {
                    ConKind::DistH => {
                        let y = sa.y.max(sb.y) + 44.0;
                        (Pos2::new(sa.x, y), Pos2::new(sb.x, y))
                    }
                    ConKind::DistV => {
                        let x = sa.x.max(sb.x) + 30.0;
                        (Pos2::new(x, sa.y), Pos2::new(x, sb.y))
                    }
                    _ => {
                        let d = sb - sa;
                        let n = egui::vec2(d.y, -d.x).normalized() * 18.0;
                        (sa + n, sb + n)
                    }
                };
                p.line_segment([sa, qa], Stroke::new(0.8_f32, col));
                p.line_segment([sb, qb], Stroke::new(0.8_f32, col));
                (qa, qb, qa + (qb - qa) * 0.5)
            }
            ConKind::Radius | ConKind::Diameter => {
                let Some(Geom::Circle { c: cc, r } | Geom::Arc { c: cc, r, .. }) = doc.get(c.a.ent).map(|e| &e.geom) else { continue };
                let (sa, sb) = (pos(m, *cc), pos(m, *cc + P2::polar(*r, 0.8)));
                (sa, sb, sa + (sb - sa) * 0.6)
            }
            ConKind::Angle => {
                // l'etichetta fra i due lati
                let anchor = |r: &gbcad_core::constraint::Ref| doc.get(r.ent).and_then(|e| gbcad_core::constraint::bar_anchor(&e.geom, r));
                let (Some(qa), Some(qb)) = (anchor(&c.a), c.b.as_ref().and_then(anchor)) else { continue };
                let s = pos(m, qa.lerp(qb, 0.5));
                (s, s, s + egui::vec2(0.0, -16.0))
            }
            _ => continue,
        };
        if a != b {
            p.line_segment([a, b], st);
            for (x, y) in [(a, b), (b, a)] {
                let d = (y - x).normalized() * 7.0;
                let n = egui::vec2(-d.y, d.x) * 0.35;
                p.add(Shape::convex_polygon(vec![x, x + d + n, x + d - n], col, Stroke::NONE));
            }
        }
        let g = p.layout_no_wrap(label, FontId::proportional(12.0), col);
        let r = Rect::from_center_size(at + egui::vec2(0.0, -8.0), g.size() + egui::vec2(6.0, 2.0));
        p.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(20, 26, 34, 220));
        p.galley(r.min + egui::vec2(3.0, 1.0), g, col);
    }
}

fn trim_num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

/// Maniglia di un parametro dinamico: freccia doppia per gli allungamenti e le serie,
/// freccia di ribaltamento, triangolo in giù per gli stati di visibilità.
pub fn draw_dyn_grip(p: &Painter, c: Pos2, kind: char, col: Color32) {
    use egui::vec2;
    let s = 7.0;
    let st = Stroke::new(1.0_f32, Color32::from_gray(20));
    let tri = |pts: Vec<Pos2>| {
        p.add(egui::Shape::convex_polygon(pts, col, st));
    };
    match kind {
        'Q' => {
            p.rect_filled(egui::Rect::from_center_size(c, vec2(s * 1.2, s * 1.2)), 0.0, col);
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(s * 1.2, s * 1.2)), 0.0, st);
        }
        'R' => {
            p.circle_filled(c, s * 0.75, col);
            p.circle_stroke(c, s * 0.75, st);
        }
        'X' | 'A' | 'L' => {
            tri(vec![c + vec2(-s, -s * 0.8), c + vec2(s, 0.0), c + vec2(-s, s * 0.8)]);
            if kind == 'A' {
                tri(vec![c + vec2(-s * 0.8, s), c + vec2(0.0, -s), c + vec2(s * 0.8, s)]);
            }
        }
        'Y' => tri(vec![c + vec2(-s * 0.8, s), c + vec2(0.0, -s), c + vec2(s * 0.8, s)]),
        'F' | 'G' => {
            tri(vec![c + vec2(-s, 0.0), c + vec2(-s * 0.2, -s), c + vec2(-s * 0.2, s)]);
            tri(vec![c + vec2(s, 0.0), c + vec2(s * 0.2, -s), c + vec2(s * 0.2, s)]);
        }
        _ => tri(vec![c + vec2(-s, -s * 0.6), c + vec2(s, -s * 0.6), c + vec2(0.0, s * 0.8)]),
    }
}

/// Copre con il colore del foglio la parte del rettangolo `vr` fuori dal poligono (finestre di
/// layout sagomate): egui ritaglia solo a rettangoli, così il contenuto resta dentro la sagoma.
pub fn mask_outside(painter: &egui::Painter, vr: egui::Rect, poly: &[egui::Pos2], col: Color32) {
    if poly.len() < 3 {
        return;
    }
    let mut prev: Option<(Vec<(f32, f32)>, f32)> = None;
    let flush = |iv: &[(f32, f32)], y0: f32, y1: f32| {
        for (a, b) in iv {
            if b - a > 0.0 {
                painter.rect_filled(egui::Rect::from_min_max(egui::pos2(*a, y0), egui::pos2(*b, y1)), 0.0, col);
            }
        }
    };
    let (top, bottom) = (vr.top().floor(), vr.bottom().ceil());
    let mut y = top;
    while y < bottom {
        let yc = y + 0.5;
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.y > yc) != (b.y > yc) {
                xs.push(a.x + (yc - a.y) / (b.y - a.y) * (b.x - a.x));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        // intervalli fuori dal poligono, dentro il rettangolo
        let mut out = Vec::new();
        let mut x = vr.left();
        for c in xs.chunks(2) {
            if c.len() == 2 {
                out.push((x, c[0].clamp(vr.left(), vr.right())));
                x = c[1].clamp(vr.left(), vr.right());
            }
        }
        out.push((x, vr.right()));
        match &mut prev {
            Some((iv, _)) if iv.iter().zip(out.iter()).all(|(p, q)| (p.0 - q.0).abs() < 0.5 && (p.1 - q.1).abs() < 0.5) && iv.len() == out.len() => {}
            _ => {
                if let Some((iv, y0)) = prev.take() {
                    flush(&iv, y0, y);
                }
                prev = Some((out, y));
            }
        }
        y += 1.0;
    }
    if let Some((iv, y0)) = prev {
        flush(&iv, y0, bottom);
    }
}

/// Nell'editor di blocchi: i parametri in azzurro con il loro nome e, sotto, le azioni
/// col fulmine giallo, come le tavolozze di creazione blocchi di AutoCAD.
pub fn draw_block_params(p: &Painter, m: &Affine, d: &gbcad_core::dynblock::DynDef) {
    use gbcad_core::dynblock::ParamKind;
    use egui::vec2;
    let cy = Color32::from_rgb(60, 200, 255);
    let yl = Color32::from_rgb(250, 200, 60);
    let st = Stroke::new(1.0_f32, cy);
    let f = FontId::proportional(11.0);
    let sq = |q: Pos2| p.rect_filled(egui::Rect::from_center_size(q, vec2(6.0, 6.0)), 0.0, cy);
    for prm in &d.params {
        let lab_at: Pos2 = match &prm.kind {
            ParamKind::Linear { p1, p2 } | ParamKind::Polar { p1, p2 } => {
                let (a, b) = (pos(m, *p1), pos(m, *p2));
                dashed_line(p, a, b, st);
                sq(a);
                draw_dyn_grip(p, b, 'L', cy);
                let mid = a + (b - a) * 0.5;
                mid + vec2(0.0, -6.0)
            }
            ParamKind::XY { p1, p2 } => {
                let (a, b) = (pos(m, *p1), pos(m, *p2));
                let r = egui::Rect::from_two_pos(a, b);
                for (u, v) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                    dashed_line(p, u, v, st);
                }
                sq(a);
                sq(b);
                r.center_top() + vec2(0.0, -6.0)
            }
            ParamKind::Point { p: q } => {
                let a = pos(m, *q);
                sq(a);
                a + vec2(6.0, -6.0)
            }
            ParamKind::Rotation { c, r, a0 } => {
                let a = pos(m, *c);
                let b = pos(m, *c + P2::polar(*r, *a0));
                let rr = (b - a).length();
                let n = 48;
                for k in (0..n).step_by(2) {
                    let t0 = k as f32 / n as f32 * std::f32::consts::TAU;
                    let t1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
                    p.line_segment([a + vec2(t0.cos(), t0.sin()) * rr, a + vec2(t1.cos(), t1.sin()) * rr], st);
                }
                dashed_line(p, a, b, st);
                sq(a);
                p.circle_filled(b, 4.0, cy);
                b + vec2(6.0, -6.0)
            }
            ParamKind::Flip { a, b } => {
                let (u, v) = (pos(m, *a), pos(m, *b));
                p.line_segment([u, v], st);
                draw_dyn_grip(p, u + (v - u) * 0.5, 'F', cy);
                v + vec2(4.0, -4.0)
            }
            ParamKind::Visibility { p: q } | ParamKind::Lookup { p: q } | ParamKind::Base { p: q } => {
                let a = pos(m, *q);
                match prm.kind {
                    ParamKind::Base { .. } => {
                        sq(a);
                    }
                    _ => draw_dyn_grip(p, a, 'S', cy),
                }
                a + vec2(9.0, -6.0)
            }
        };
        let g = p.text(lab_at, egui::Align2::CENTER_BOTTOM, &prm.name, f.clone(), cy);
        // le azioni legate al parametro
        let mut y = g.top() - 2.0;
        for a in d.actions.iter().filter(|a| a.param.eq_ignore_ascii_case(&prm.name)) {
            let r = p.text(egui::pos2(g.center().x + 5.0, y), egui::Align2::CENTER_BOTTOM, &a.name, f.clone(), yl);
            // il fulmine delle azioni
            let o = r.left_center() + vec2(-9.0, 0.0);
            p.add(egui::Shape::convex_polygon(vec![o + vec2(2.0, -6.0), o + vec2(-2.0, 1.0), o + vec2(1.0, 1.0)], yl, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(vec![o + vec2(1.0, -1.0), o + vec2(-1.0, -1.0), o + vec2(-2.0, 6.0)], yl, Stroke::NONE));
            y = r.top() - 1.0;
            if let Some(fr) = a.frame {
                let (u, v) = (pos(m, fr.min), pos(m, fr.max));
                let r = egui::Rect::from_two_pos(u, v);
                for (s0, s1) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                    dashed_line(p, s0, s1, Stroke::new(1.0_f32, yl));
                }
            }
        }
    }
}
