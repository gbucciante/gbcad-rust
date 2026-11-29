//! Scrittura DXF R12 (AC1009): il formato che apre qualsiasi programma CAD.

use crate::text::encode_dxf_text;
use gbcad_core::geom::deg;
use gbcad_core::*;
use std::fmt::Write;

struct W {
    s: String,
}

impl W {
    fn p(&mut self, code: i32, v: impl std::fmt::Display) {
        let _ = write!(self.s, "{:>3}\r\n{}\r\n", code, v);
    }
    fn f(&mut self, code: i32, v: f64) {
        let v = if v.abs() < 1e-12 { 0.0 } else { v };
        let mut t = format!("{:.10}", v);
        if t.contains('.') {
            while t.ends_with('0') {
                t.pop();
            }
            if t.ends_with('.') {
                t.push('0');
            }
        }
        self.p(code, t);
    }
    fn pt(&mut self, code: i32, p: P2) {
        self.ptz(code, p, 0.0);
    }
    fn ptz(&mut self, code: i32, p: P2, z: f64) {
        self.f(code, p.x);
        self.f(code + 10, p.y);
        self.f(code + 20, z);
    }
    fn common(&mut self, kind: &str, e: &Props, paper: bool) {
        self.p(0, kind);
        self.p(8, layer_name(&e.layer));
        if let Some(lt) = &e.linetype {
            self.p(6, lt);
        }
        match e.color {
            Color::ByLayer => {}
            c => self.p(62, c.to_aci_code()),
        }
        if paper {
            self.p(67, 1);
        }
    }
}

fn layer_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_-$".contains(c) {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if t.is_empty() {
        "0".into()
    } else {
        t
    }
}

/// Scrive il documento in DXF R12. Spline ed ellissi diventano polilinee, le quote e i testi
/// multilinea vengono esplosi (R12 non li conosce come li conosce AutoCAD 2000+).
pub fn write_dxf_r12(doc: &Document) -> String {
    let prepared = crate::for_export(doc);
    let doc = &prepared;
    let mut w = W {
        s: String::with_capacity(1 << 16),
    };
    let bb = doc.extents(Space::Model);
    let (mn, mx) = if bb.is_empty() {
        (P2::ZERO, P2::new(420.0, 297.0))
    } else {
        (bb.min, bb.max)
    };
    w.p(999, "GB-CAD (Rust)");
    w.p(0, "SECTION");
    w.p(2, "HEADER");
    w.p(9, "$ACADVER");
    w.p(1, "AC1009");
    w.p(9, "$INSBASE");
    w.pt(10, P2::ZERO);
    w.p(9, "$EXTMIN");
    w.pt(10, mn);
    w.p(9, "$EXTMAX");
    w.pt(10, mx);
    w.p(9, "$LTSCALE");
    w.f(40, doc.header.ltscale);
    w.p(9, "$TEXTSIZE");
    w.f(40, doc.header.textsize);
    w.p(9, "$CLAYER");
    w.p(8, layer_name(&doc.current_layer));
    w.p(9, "$PDMODE");
    w.p(70, doc.header.pdmode);
    w.p(0, "ENDSEC");

    w.p(0, "SECTION");
    w.p(2, "TABLES");
    // tipi di linea
    w.p(0, "TABLE");
    w.p(2, "LTYPE");
    w.p(70, doc.linetypes.len());
    for lt in &doc.linetypes {
        w.p(0, "LTYPE");
        w.p(2, &lt.name);
        w.p(70, 0);
        w.p(3, encode_dxf_text(&lt.description));
        w.p(72, 65);
        w.p(73, lt.pattern.len());
        w.f(40, lt.total());
        for v in &lt.pattern {
            w.f(49, *v);
        }
    }
    w.p(0, "ENDTAB");
    // livelli
    w.p(0, "TABLE");
    w.p(2, "LAYER");
    w.p(70, doc.layers.len());
    for l in &doc.layers {
        w.p(0, "LAYER");
        w.p(2, layer_name(&l.name));
        w.p(70, (l.frozen as i32) | ((l.locked as i32) << 2));
        let c = match l.color {
            Color::Aci(i) => i as i32,
            c => c.to_aci_code().clamp(1, 255),
        };
        w.p(62, if l.on { c } else { -c });
        w.p(6, &l.linetype);
    }
    w.p(0, "ENDTAB");
    // stile di testo
    w.p(0, "TABLE");
    w.p(2, "STYLE");
    w.p(70, 1);
    w.p(0, "STYLE");
    w.p(2, "STANDARD");
    w.p(70, 0);
    w.f(40, 0.0);
    w.f(41, 1.0);
    w.f(50, 0.0);
    w.p(71, 0);
    w.f(42, 2.5);
    w.p(3, "txt");
    w.p(4, "");
    w.p(0, "ENDTAB");
    w.p(0, "ENDSEC");

    w.p(0, "SECTION");
    w.p(2, "BLOCKS");
    for b in doc.blocks.values() {
        if b.name.starts_with('*')
            && !b.name.to_ascii_uppercase().starts_with("*D")
            && !b.name.to_ascii_uppercase().starts_with("*U")
        {
            continue;
        }
        w.p(0, "BLOCK");
        w.p(8, "0");
        w.p(2, &b.name);
        w.p(
            70,
            if b.name.starts_with('*') {
                1
            } else if b.xref.is_some() {
                4
            } else {
                0
            },
        );
        w.pt(10, b.base);
        w.p(3, &b.name);
        if let Some(x) = &b.xref {
            w.p(1, x);
        }
        for e in &b.entities {
            write_entity(&mut w, doc, e, false);
        }
        w.p(0, "ENDBLK");
        w.p(8, "0");
    }
    w.p(0, "ENDSEC");

    w.p(0, "SECTION");
    w.p(2, "ENTITIES");
    for e in &doc.model {
        write_entity(&mut w, doc, e, false);
    }
    for e in doc
        .layouts
        .first()
        .map(|l| l.entities.as_slice())
        .unwrap_or(&[])
    {
        if !matches!(e.geom, Geom::Viewport { .. }) {
            write_entity(&mut w, doc, e, true);
        }
    }
    w.p(0, "ENDSEC");
    w.p(0, "EOF");
    w.s
}

fn write_entity(w: &mut W, doc: &Document, e: &Entity, paper: bool) {
    let pr = &e.props;
    match &e.geom {
        Geom::Line { a, b } => {
            w.common("LINE", pr, paper);
            w.ptz(10, *a, pr.z_at(0));
            w.ptz(11, *b, pr.z_at(1));
        }
        Geom::Circle { c, r } => {
            w.common("CIRCLE", pr, paper);
            w.ptz(10, *c, pr.elev);
            w.f(40, *r);
        }
        Geom::Arc { c, r, a0, a1 } => {
            w.common("ARC", pr, paper);
            w.ptz(10, *c, pr.elev);
            w.f(40, *r);
            w.f(50, deg(geom::norm_ang(*a0)));
            w.f(51, deg(geom::norm_ang(*a1)));
        }
        Geom::Point { p, z } => {
            w.common("POINT", pr, paper);
            w.f(10, p.x);
            w.f(20, p.y);
            w.f(30, *z);
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            w.common("POLYLINE", pr, paper);
            w.p(66, 1);
            let d3 = pr.is_3d();
            w.ptz(10, P2::ZERO, if d3 { 0.0 } else { pr.z_at(0) });
            w.p(70, if *closed { 1 } else { 0 } | if d3 { 8 } else { 0 });
            if *width > 0.0 {
                w.f(40, *width);
                w.f(41, *width);
            }
            for (i, v) in verts.iter().enumerate() {
                w.common("VERTEX", pr, paper);
                w.ptz(10, v.p, if d3 { pr.z_at(i) } else { 0.0 });
                if d3 {
                    w.p(70, 32);
                } else if v.bulge != 0.0 {
                    w.f(42, v.bulge);
                }
            }
            w.common("SEQEND", pr, paper);
        }
        Geom::Ellipse { .. } | Geom::Spline { .. } => {
            for pl in tess::tessellate(&e.geom, 0.01) {
                let g = Geom::polyline(&pl, false);
                write_entity(
                    w,
                    doc,
                    &Entity {
                        id: 0,
                        props: pr.clone(),
                        geom: g,
                    },
                    paper,
                );
            }
        }
        Geom::Text {
            p,
            align_pt,
            height,
            rot,
            value,
            h,
            v,
            width_factor,
            ..
        } => {
            w.common("TEXT", pr, paper);
            w.ptz(10, *p, pr.elev);
            w.f(40, *height);
            w.p(1, encode_dxf_text(value));
            if rot.abs() > 1e-12 {
                w.f(50, deg(*rot));
            }
            if (*width_factor - 1.0).abs() > 1e-9 {
                w.f(41, *width_factor);
            }
            let hj = match h {
                HAlign::Left => 0,
                HAlign::Center => 1,
                HAlign::Right => 2,
            };
            let vj = match v {
                VAlign::Baseline => 0,
                VAlign::Bottom => 1,
                VAlign::Middle => 2,
                VAlign::Top => 3,
            };
            if hj != 0 || vj != 0 {
                w.p(72, hj);
                w.pt(11, align_pt.unwrap_or(*p));
                w.p(73, vj);
            }
        }
        Geom::MText { .. }
        | Geom::Dim { .. }
        | Geom::Hatch { .. }
        | Geom::Region { .. }
        | Geom::Leader { .. }
        | Geom::Table { .. }
        | Geom::Wipeout { .. } => {
            if let Some(parts) = modify::explode(doc, e) {
                for s in parts {
                    write_entity(w, doc, &s, paper);
                }
            }
        }
        Geom::Insert { dynv: Some(_), .. } => {
            // blocco dinamico: in R12 l'istanza si scrive esplosa
            if let Some(parts) = modify::explode(doc, e) {
                for s in parts {
                    write_entity(w, doc, &s, paper);
                }
            }
        }
        Geom::Insert {
            name,
            p,
            sx,
            sy,
            rot,
            ..
        } => {
            let atts = doc.insert_attribs(&e.geom);
            w.common("INSERT", pr, paper);
            if !atts.is_empty() {
                w.p(66, 1);
            }
            w.p(2, name);
            w.pt(10, *p);
            if (*sx - 1.0).abs() > 1e-12 {
                w.f(41, *sx);
            }
            if (*sy - 1.0).abs() > 1e-12 {
                w.f(42, *sy);
            }
            if rot.abs() > 1e-12 {
                w.f(50, deg(*rot));
            }
            if !atts.is_empty() {
                for (tag, t) in &atts {
                    let Geom::Text {
                        p,
                        height,
                        rot,
                        value,
                        ..
                    } = t
                    else {
                        continue;
                    };
                    w.common("ATTRIB", pr, paper);
                    w.pt(10, *p);
                    w.f(40, *height);
                    w.p(1, encode_dxf_text(value));
                    w.p(2, tag);
                    w.p(70, 0);
                    if rot.abs() > 1e-12 {
                        w.f(50, deg(*rot));
                    }
                }
                w.common("SEQEND", pr, paper);
            }
        }
        Geom::AttDef {
            p,
            height,
            rot,
            tag,
            prompt,
            value,
            ..
        } => {
            w.common("ATTDEF", pr, paper);
            w.pt(10, *p);
            w.f(40, *height);
            w.p(1, encode_dxf_text(value));
            w.p(3, prompt);
            w.p(2, tag);
            w.p(70, 0);
            if rot.abs() > 1e-12 {
                w.f(50, deg(*rot));
            }
        }
        Geom::Solid3d { mesh } => {
            let faces = mesh.polyface();
            w.common("POLYLINE", pr, paper);
            w.p(66, 1);
            w.ptz(10, P2::ZERO, 0.0);
            w.p(70, 64);
            w.p(71, mesh.pts.len());
            w.p(72, faces.len());
            for q in &mesh.pts {
                w.common("VERTEX", pr, paper);
                w.f(10, q[0]);
                w.f(20, q[1]);
                w.f(30, q[2]);
                w.p(70, 192);
            }
            for f in &faces {
                w.common("VERTEX", pr, paper);
                w.ptz(10, P2::ZERO, 0.0);
                w.p(70, 128);
                for (k, i) in f.iter().enumerate() {
                    if *i != 0 {
                        w.p(71 + k as i32, *i);
                    }
                }
            }
            w.common("SEQEND", pr, paper);
        }
        Geom::Surface { pts, tris, .. } => {
            for t in tris {
                w.common("3DFACE", pr, paper);
                for (k, i) in [t[0], t[1], t[2], t[2]].into_iter().enumerate() {
                    let c = pts[i as usize];
                    w.f(10 + k as i32, c[0]);
                    w.f(20 + k as i32, c[1]);
                    w.f(30 + k as i32, c[2]);
                }
            }
        }
        Geom::Image { .. } => {
            if let Some(fr) = tess::image_frame(&e.geom) {
                write_entity(
                    w,
                    doc,
                    &Entity {
                        id: 0,
                        props: pr.clone(),
                        geom: Geom::polyline(&fr[..4], true),
                    },
                    paper,
                );
            }
        }
        Geom::Solid { pts } => {
            w.common("SOLID", pr, paper);
            w.pt(10, pts[0]);
            w.pt(11, pts[1]);
            w.pt(12, pts[2]);
            w.pt(13, pts[3]);
        }
        Geom::Viewport { .. } => {}
    }
}
