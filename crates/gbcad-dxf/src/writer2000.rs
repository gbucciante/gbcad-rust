//! Scrittura DXF 2000 (AC1015) con handle, proprietari, BLOCK_RECORD, LAYOUT e dizionari:
//! la struttura che AutoCAD si aspetta. Polilinee leggere, colori veri (420), spessori (370),
//! quote vere con il loro blocco anonimo *D, tratteggi, spline, finestre dei layout.

use crate::text::encode_dxf_text;
use gbcad_core::dim::{ArrowKind, DimStyle};
use gbcad_core::geom::{deg, norm_ang};
use gbcad_core::*;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

struct W {
    s: String,
    next: u64,
}

impl W {
    fn h(&mut self) -> String {
        let v = self.next;
        self.next += 1;
        format!("{v:X}")
    }
    fn p(&mut self, code: i32, v: impl std::fmt::Display) {
        let _ = write!(self.s, "{:>3}\r\n{}\r\n", code, v);
    }
    fn f(&mut self, code: i32, v: f64) {
        let v = if v.abs() < 1e-12 || !v.is_finite() {
            0.0
        } else {
            v
        };
        let mut t = format!("{:.12}", v);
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
    fn pt2(&mut self, code: i32, p: P2) {
        self.f(code, p.x);
        self.f(code + 10, p.y);
    }
    fn pt(&mut self, code: i32, p: P2) {
        self.pt2(code, p);
        self.f(code + 20, 0.0);
    }
    /// Punto con la sua quota.
    fn ptz(&mut self, code: i32, p: P2, z: f64) {
        self.pt2(code, p);
        self.f(code + 20, z);
    }
    fn text(&mut self, code: i32, s: &str) {
        self.p(code, encode_dxf_text(s));
    }
}

/// Nome valido per una tabella (livelli, stili): via i caratteri vietati da AutoCAD.
fn sym(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if "<>/\\\":;?*|=`".contains(c) || (c as u32) < 32 {
                '_'
            } else {
                c
            }
        })
        .collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "0".into()
    } else {
        t
    }
}

fn lt_name(s: &str) -> String {
    match s.to_ascii_uppercase().as_str() {
        "CONTINUOUS" => "Continuous".into(),
        "BYLAYER" => "ByLayer".into(),
        "BYBLOCK" => "ByBlock".into(),
        _ => sym(s),
    }
}

fn rgb_code(c: Color) -> Option<i32> {
    match c {
        Color::Rgb(r, g, b) => Some(((r as i32) << 16) | ((g as i32) << 8) | b as i32),
        _ => None,
    }
}

/// Le quote vengono scritte col loro blocco anonimo, preparato prima delle tabelle.
struct DimBlock {
    name: String,
    rec: String,
    parts: Vec<Geom>,
    /// Blocchi dinamici: le entità dell'istanza (con le loro proprietà) e il punto base.
    ents: Vec<Entity>,
    base: P2,
}

struct Ctx<'a> {
    doc: &'a Document,
    layer_ph: String,
    style_h: HashMap<String, String>,
    arrow_rec: HashMap<&'static str, String>,
    dim_blocks: HashMap<usize, DimBlock>,
    block_rec: HashMap<String, String>,
    /// percorso dell'immagine → handle del suo IMAGEDEF
    image_defs: HashMap<String, String>,
    /// (reattore, immagine, IMAGEDEF) di ogni IMAGE scritta
    image_reactors: std::cell::RefCell<Vec<(String, String, String)>>,
}

fn key(e: &Entity) -> usize {
    e as *const Entity as usize
}

/// Scrive il documento in DXF 2000 (AC1015).
pub fn write_dxf_2000(doc: &Document) -> String {
    let prepared = crate::for_export(doc);
    let doc = &prepared;
    let mut w = W {
        s: String::with_capacity(1 << 18),
        next: 0x20,
    };
    // handle fissi
    let t_vport = "8".to_string();
    let t_ltype = "5".to_string();
    let t_layer = "2".to_string();
    let t_style = "3".to_string();
    let t_view = "6".to_string();
    let t_ucs = "7".to_string();
    let t_appid = "9".to_string();
    let t_dimstyle = "A".to_string();
    let t_brec = "1".to_string();
    let d_root = "C".to_string();
    let d_group = "D".to_string();
    let d_layout = "1A".to_string();
    let d_mline = "17".to_string();
    let d_pstyle = "E".to_string();
    let ph_normal = "F".to_string();
    let d_plotset = "19".to_string();
    let mline_std = "18".to_string();

    // handle dei record
    let rec_model = w.h();
    let lay_model = w.h();
    let mut paper_recs = Vec::new();
    for _ in 0..doc.layouts.len().max(1) {
        paper_recs.push((w.h(), w.h()));
    }
    let mut style_h = HashMap::new();
    for ts in &doc.text_styles {
        style_h.insert(ts.name.to_ascii_uppercase(), w.h());
    }
    if !style_h.contains_key("STANDARD") {
        style_h.insert("STANDARD".into(), w.h());
    }
    let mut block_rec = HashMap::new();
    for b in doc.blocks.values() {
        if is_layout_block(&b.name) {
            continue;
        }
        block_rec.insert(b.name.clone(), w.h());
    }
    // frecce usate dagli stili
    let mut arrow_rec = HashMap::new();
    for ds in &doc.dim_styles {
        let n = ds.arrow.block_name();
        if !n.is_empty() && !arrow_rec.contains_key(n) {
            arrow_rec.insert(n, w.h());
        }
    }
    // blocchi anonimi delle quote
    let mut used: BTreeSet<String> = doc.blocks.keys().map(|k| k.to_ascii_uppercase()).collect();
    let mut dn = 1;
    let mut dim_blocks = HashMap::new();
    let mut all: Vec<&Entity> = doc.model.iter().collect();
    for l in &doc.layouts {
        all.extend(l.entities.iter());
    }
    for b in doc.blocks.values() {
        all.extend(b.entities.iter());
    }
    for e in all {
        if let Geom::Dim { .. } | Geom::Leader { .. } | Geom::Table { .. } = e.geom {
            let is_dim = matches!(e.geom, Geom::Dim { .. });
            let name = loop {
                let n = format!("*{}{dn}", if is_dim { "D" } else { "U" });
                dn += 1;
                if !used.contains(&n) {
                    used.insert(n.clone());
                    break n;
                }
            };
            let parts = if is_dim {
                doc.dim_parts(&e.geom)
            } else {
                gbcad_core::annot::parts(&e.geom)
            };
            dim_blocks.insert(
                key(e),
                DimBlock {
                    name,
                    rec: w.h(),
                    parts,
                    ents: vec![],
                    base: P2::ZERO,
                },
            );
        }
        // istanze di blocchi dinamici: come AutoCAD, un blocco anonimo con la forma dell'istanza
        if let Geom::Insert {
            name: bn,
            dynv: Some(i),
            ..
        } = &e.geom
        {
            if let Some(b) = doc.blocks.get(bn) {
                if let Some(d) = &b.dynamic {
                    let name = loop {
                        let n = format!("*U{dn}");
                        dn += 1;
                        if !used.contains(&n) {
                            used.insert(n.clone());
                            break n;
                        }
                    };
                    dim_blocks.insert(
                        key(e),
                        DimBlock {
                            name,
                            rec: w.h(),
                            parts: vec![],
                            ents: d.apply(&b.entities, i),
                            base: b.base,
                        },
                    );
                }
            }
        }
    }
    // immagini raster: un IMAGEDEF per file, nel dizionario ACAD_IMAGE_DICT
    let mut image_defs: HashMap<String, String> = HashMap::new();
    {
        let mut paths: BTreeSet<String> = BTreeSet::new();
        let all = doc
            .model
            .iter()
            .chain(doc.layouts.iter().flat_map(|l| l.entities.iter()))
            .chain(doc.blocks.values().flat_map(|b| b.entities.iter()));
        for e in all {
            if let Geom::Image { path, .. } = &e.geom {
                paths.insert(path.clone());
            }
        }
        for p in paths {
            image_defs.insert(p, w.h());
        }
    }
    let (d_images, raster_vars) = if image_defs.is_empty() {
        (String::new(), String::new())
    } else {
        (w.h(), w.h())
    };
    let ctx = Ctx {
        doc,
        layer_ph: ph_normal.clone(),
        style_h,
        arrow_rec,
        dim_blocks,
        block_rec,
        image_defs,
        image_reactors: Default::default(),
    };

    let mut body = W {
        s: String::with_capacity(1 << 18),
        next: w.next,
    };

    /* ---------- CLASSES ---------- */
    body.p(0, "SECTION");
    body.p(2, "CLASSES");
    for (a, b) in [
        ("ACDBDICTIONARYWDFLT", "AcDbDictionaryWithDefault"),
        ("ACDBPLACEHOLDER", "AcDbPlaceHolder"),
        ("LAYOUT", "AcDbLayout"),
    ] {
        body.p(0, "CLASS");
        body.p(1, a);
        body.p(2, b);
        body.p(3, "ObjectDBX Classes");
        body.p(90, 0);
        body.p(280, 0);
        body.p(281, 0);
    }
    if !ctx.image_defs.is_empty() {
        // le classi delle immagini raster, come le scrive AutoCAD
        for (a, b, flags, ent) in [
            ("IMAGE", "AcDbRasterImage", 127, 1),
            ("IMAGEDEF", "AcDbRasterImageDef", 0, 0),
            ("IMAGEDEF_REACTOR", "AcDbRasterImageDefReactor", 1, 0),
            ("RASTERVARIABLES", "AcDbRasterVariables", 0, 0),
        ] {
            body.p(0, "CLASS");
            body.p(1, a);
            body.p(2, b);
            body.p(3, "ISM");
            body.p(90, flags);
            body.p(280, 0);
            body.p(281, ent);
        }
    }
    body.p(0, "ENDSEC");

    /* ---------- TABLES ---------- */
    body.p(0, "SECTION");
    body.p(2, "TABLES");
    let table = |b: &mut W, name: &str, h: &str, n: usize| {
        b.p(0, "TABLE");
        b.p(2, name);
        b.p(5, h);
        b.p(330, 0);
        b.p(100, "AcDbSymbolTable");
        b.p(70, n);
    };
    let rec = |b: &mut W, kind: &str, h: &str, owner: &str, sub: &str| {
        b.p(0, kind);
        b.p(if kind == "DIMSTYLE" { 105 } else { 5 }, h);
        b.p(330, owner);
        b.p(100, "AcDbSymbolTableRecord");
        b.p(100, sub);
    };
    // VPORT: una *Active per ogni finestra affiancata del modello, la corrente per prima
    let bb = doc.extents(Space::Model);
    let (vc, vhgt) = if bb.is_empty() {
        (p2(210.0, 148.5), 297.0)
    } else {
        (
            bb.center(),
            bb.height().max(bb.width() / 1.6).max(1.0) * 1.1,
        )
    };
    let tiles: Vec<Tile> = if doc.tiles.len() > 1 {
        let a = doc.tile_active.min(doc.tiles.len() - 1);
        std::iter::once(doc.tiles[a])
            .chain(
                doc.tiles
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != a)
                    .map(|(_, t)| *t),
            )
            .collect()
    } else {
        vec![Tile {
            ll: P2::ZERO,
            ur: p2(1.0, 1.0),
            c: vc,
            h: vhgt,
        }]
    };
    table(&mut body, "VPORT", &t_vport, tiles.len());
    for t in &tiles {
        let vh = body.h();
        rec(&mut body, "VPORT", &vh, &t_vport, "AcDbViewportTableRecord");
        let (c, h) = if t.h > 0.0 { (t.c, t.h) } else { (vc, vhgt) };
        body.p(2, "*Active");
        body.p(70, 0);
        body.pt2(10, t.ll);
        body.pt2(11, t.ur);
        body.pt2(12, c);
        body.pt2(13, P2::ZERO);
        body.pt2(14, p2(10.0, 10.0));
        body.pt2(15, p2(10.0, 10.0));
        body.pt(16, P2::ZERO);
        body.f(36, 1.0);
        body.pt(17, P2::ZERO);
        body.f(40, h);
        body.f(41, 1.6 * (t.ur.x - t.ll.x) / (t.ur.y - t.ll.y).max(1e-9));
        body.f(42, 50.0);
        body.f(43, 0.0);
        body.f(44, 0.0);
        body.f(50, 0.0);
        body.f(51, 0.0);
        for (c, v) in [
            (71, 0),
            (72, 1000),
            (73, 1),
            (74, 3),
            (75, 0),
            (76, 0),
            (77, 0),
            (78, 0),
            (281, 0),
            (65, 1),
        ] {
            body.p(c, v);
        }
    }
    body.p(0, "ENDTAB");

    // LTYPE
    let lts: Vec<&Linetype> = doc
        .linetypes
        .iter()
        .filter(|l| !l.name.eq_ignore_ascii_case("CONTINUOUS"))
        .collect();
    table(&mut body, "LTYPE", &t_ltype, lts.len() + 3);
    for n in ["ByBlock", "ByLayer", "Continuous"] {
        let h = body.h();
        rec(&mut body, "LTYPE", &h, &t_ltype, "AcDbLinetypeTableRecord");
        body.p(2, n);
        body.p(70, 0);
        body.p(3, if n == "Continuous" { "Solid line" } else { "" });
        body.p(72, 65);
        body.p(73, 0);
        body.f(40, 0.0);
    }
    for lt in &lts {
        let h = body.h();
        rec(&mut body, "LTYPE", &h, &t_ltype, "AcDbLinetypeTableRecord");
        body.p(2, lt_name(&lt.name));
        body.p(70, 0);
        body.text(3, &lt.description);
        body.p(72, 65);
        body.p(73, lt.pattern.len());
        body.f(40, lt.total());
        for v in &lt.pattern {
            body.f(49, *v);
            body.p(74, 0);
        }
    }
    body.p(0, "ENDTAB");

    // LAYER
    table(&mut body, "LAYER", &t_layer, doc.layers.len());
    for l in &doc.layers {
        let h = body.h();
        rec(&mut body, "LAYER", &h, &t_layer, "AcDbLayerTableRecord");
        body.p(2, sym(&l.name));
        body.p(70, (l.frozen as i32) | ((l.locked as i32) << 2));
        let c = match l.color {
            Color::Aci(i) => (i as i32).clamp(1, 255),
            c => c.to_aci_code().clamp(1, 255),
        };
        body.p(62, if l.on { c } else { -c });
        if let Some(tc) = rgb_code(l.color) {
            body.p(420, tc);
        }
        body.p(6, lt_name(&l.linetype));
        if !l.plot {
            body.p(290, 0);
        }
        body.p(370, l.lineweight.to_code());
        body.p(390, &ctx.layer_ph);
    }
    body.p(0, "ENDTAB");

    // STYLE
    let mut styles: Vec<TextStyle> = doc.text_styles.clone();
    if !styles
        .iter()
        .any(|s| s.name.eq_ignore_ascii_case("Standard"))
    {
        styles.insert(0, TextStyle::new("Standard", "arial.ttf"));
    }
    table(&mut body, "STYLE", &t_style, styles.len());
    for s in &styles {
        let h = ctx.style_h[&s.name.to_ascii_uppercase()].clone();
        rec(&mut body, "STYLE", &h, &t_style, "AcDbTextStyleTableRecord");
        body.p(2, sym(&s.name));
        body.p(70, 0);
        body.f(40, s.height);
        body.f(41, s.width_factor);
        body.f(50, s.oblique);
        body.p(71, 0);
        body.f(42, 2.5);
        body.p(
            3,
            if s.font.is_empty() {
                "arial.ttf"
            } else {
                &s.font
            },
        );
        body.p(4, "");
    }
    body.p(0, "ENDTAB");

    // VIEW, UCS
    table(&mut body, "VIEW", &t_view, 0);
    body.p(0, "ENDTAB");
    table(&mut body, "UCS", &t_ucs, 0);
    body.p(0, "ENDTAB");

    // APPID
    table(&mut body, "APPID", &t_appid, 4);
    let h = body.h();
    rec(&mut body, "APPID", &h, &t_appid, "AcDbRegAppTableRecord");
    body.p(2, "ACAD");
    body.p(70, 0);
    let h = body.h();
    rec(&mut body, "APPID", &h, &t_appid, "AcDbRegAppTableRecord");
    body.p(2, "GBCAD");
    body.p(70, 0);
    let h = body.h();
    rec(&mut body, "APPID", &h, &t_appid, "AcDbRegAppTableRecord");
    body.p(2, "GBCAD_ANNO");
    body.p(70, 0);
    let h = body.h();
    rec(&mut body, "APPID", &h, &t_appid, "AcDbRegAppTableRecord");
    body.p(2, "GBCAD_CON");
    body.p(70, 0);
    body.p(0, "ENDTAB");

    // DIMSTYLE
    body.p(0, "TABLE");
    body.p(2, "DIMSTYLE");
    body.p(5, &t_dimstyle);
    body.p(330, 0);
    body.p(100, "AcDbSymbolTable");
    body.p(70, doc.dim_styles.len());
    body.p(100, "AcDbDimStyleTable");
    for ds in &doc.dim_styles {
        let h = body.h();
        rec(
            &mut body,
            "DIMSTYLE",
            &h,
            &t_dimstyle,
            "AcDbDimStyleTableRecord",
        );
        write_dimstyle(&mut body, &ctx, ds);
    }
    body.p(0, "ENDTAB");

    // BLOCK_RECORD
    let n_rec =
        1 + paper_recs.len() + ctx.block_rec.len() + ctx.arrow_rec.len() + ctx.dim_blocks.len();
    table(&mut body, "BLOCK_RECORD", &t_brec, n_rec);
    let brec = |b: &mut W, h: &str, name: &str, layout: &str| {
        b.p(0, "BLOCK_RECORD");
        b.p(5, h);
        b.p(330, "1");
        b.p(100, "AcDbSymbolTableRecord");
        b.p(100, "AcDbBlockTableRecord");
        b.p(2, name);
        b.p(340, layout);
    };
    brec(&mut body, &rec_model, "*Model_Space", &lay_model);
    for (i, (r, l)) in paper_recs.iter().enumerate() {
        brec(&mut body, r, &paper_block_name(i), l);
    }
    for (name, h) in sorted(&ctx.block_rec) {
        brec(&mut body, h, &sym_block(name), "0");
    }
    for (name, h) in sorted_static(&ctx.arrow_rec) {
        brec(&mut body, h, name, "0");
    }
    let mut dbs: Vec<&DimBlock> = ctx.dim_blocks.values().collect();
    dbs.sort_by_key(|d| d.name[2..].parse::<u64>().unwrap_or(0));
    for d in &dbs {
        brec(&mut body, &d.rec, &d.name, "0");
    }
    body.p(0, "ENDTAB");
    body.p(0, "ENDSEC");

    /* ---------- BLOCKS ---------- */
    body.p(0, "SECTION");
    body.p(2, "BLOCKS");
    let begin =
        |b: &mut W, rec: &str, name: &str, base: P2, flags: i32, paper: bool, path: &str| {
            let h = b.h();
            b.p(0, "BLOCK");
            b.p(5, h);
            b.p(330, rec);
            b.p(100, "AcDbEntity");
            if paper {
                b.p(67, 1);
            }
            b.p(8, "0");
            b.p(100, "AcDbBlockBegin");
            b.p(2, name);
            b.p(70, flags);
            b.pt(10, base);
            b.p(3, name);
            b.p(1, path);
        };
    let end = |b: &mut W, rec: &str, paper: bool| {
        let h = b.h();
        b.p(0, "ENDBLK");
        b.p(5, h);
        b.p(330, rec);
        b.p(100, "AcDbEntity");
        if paper {
            b.p(67, 1);
        }
        b.p(8, "0");
        b.p(100, "AcDbBlockEnd");
    };
    begin(
        &mut body,
        &rec_model,
        "*Model_Space",
        P2::ZERO,
        0,
        false,
        "",
    );
    end(&mut body, &rec_model, false);
    for (i, (r, _)) in paper_recs.iter().enumerate() {
        begin(&mut body, r, &paper_block_name(i), P2::ZERO, 0, true, "");
        if i > 0 {
            // i layout non attivi hanno le loro entità nel blocco
            if let Some(l) = doc.layouts.get(i) {
                write_layout_ents(&mut body, &ctx, l, r, true);
            }
        }
        end(&mut body, r, true);
    }
    for (name, h) in sorted(&ctx.block_rec) {
        let b = &doc.blocks[name];
        let anon = name.starts_with('*');
        begin(
            &mut body,
            h,
            &sym_block(name),
            b.base,
            if anon {
                1
            } else if b.xref.is_some() {
                4
            } else {
                0
            },
            false,
            b.xref.as_deref().unwrap_or(""),
        );
        if let Some(d) = &b.dynamic {
            // blocco dinamico: i parametri nei dati estesi GBCAD della definizione
            body.p(1001, "GBCAD");
            body.p(1000, "DYN");
            for t in gbcad_core::dynblock::encode_def(d) {
                body.p(1000, t);
            }
        }
        for e in &b.entities {
            write_entity(&mut body, &ctx, e, h, false);
        }
        end(&mut body, h, false);
    }
    for (name, h) in sorted_static(&ctx.arrow_rec) {
        begin(&mut body, h, name, P2::ZERO, 0, false, "");
        for g in arrow_block_geoms(ArrowKind::from_block(name)) {
            let e = Entity {
                id: 0,
                props: byblock_props(),
                geom: g,
            };
            write_entity(&mut body, &ctx, &e, h, false);
        }
        end(&mut body, h, false);
    }
    for d in &dbs {
        begin(&mut body, &d.rec, &d.name, d.base, 1, false, "");
        for e in &d.ents {
            write_entity(&mut body, &ctx, e, &d.rec, false);
        }
        for g in &d.parts {
            let e = Entity {
                id: 0,
                props: byblock_props(),
                geom: g.clone(),
            };
            write_entity(&mut body, &ctx, &e, &d.rec, false);
        }
        end(&mut body, &d.rec, false);
    }
    body.p(0, "ENDSEC");

    /* ---------- ENTITIES ---------- */
    body.p(0, "SECTION");
    body.p(2, "ENTITIES");
    for e in &doc.model {
        write_entity(&mut body, &ctx, e, &rec_model, false);
    }
    if let Some(l) = doc.layouts.first() {
        write_layout_ents(&mut body, &ctx, l, &paper_recs[0].0, true);
    }
    body.p(0, "ENDSEC");

    /* ---------- OBJECTS ---------- */
    body.p(0, "SECTION");
    body.p(2, "OBJECTS");
    let dict = |b: &mut W, h: &str, owner: &str, items: &[(String, String)]| {
        b.p(0, "DICTIONARY");
        b.p(5, h);
        b.p(330, owner);
        b.p(100, "AcDbDictionary");
        b.p(281, 1);
        for (k, v) in items {
            b.p(3, k);
            b.p(350, v);
        }
    };
    dict(
        &mut body,
        &d_root,
        "0",
        &[
            ("ACAD_GROUP".into(), d_group.clone()),
            ("ACAD_LAYOUT".into(), d_layout.clone()),
            ("ACAD_MLINESTYLE".into(), d_mline.clone()),
            ("ACAD_PLOTSETTINGS".into(), d_plotset.clone()),
            ("ACAD_PLOTSTYLENAME".into(), d_pstyle.clone()),
        ]
        .into_iter()
        .chain((!d_images.is_empty()).then(|| ("ACAD_IMAGE_DICT".to_string(), d_images.clone())))
        .chain(
            (!raster_vars.is_empty()).then(|| ("ACAD_IMAGE_VARS".to_string(), raster_vars.clone())),
        )
        .collect::<Vec<_>>(),
    );
    if !d_images.is_empty() {
        // un nome per ogni file (il nome del file senza estensione, reso unico)
        let mut names: Vec<(String, String)> = vec![];
        let mut defs: Vec<(&String, &String)> = ctx.image_defs.iter().collect();
        defs.sort();
        for (path, h) in &defs {
            let stem = std::path::Path::new(path.as_str())
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "immagine".into());
            let mut n = sym(&stem);
            let mut k = 1;
            while names.iter().any(|x| x.0.eq_ignore_ascii_case(&n)) {
                k += 1;
                n = format!("{}_{k}", sym(&stem));
            }
            names.push((n, (*h).clone()));
        }
        dict(&mut body, &d_images, &d_root, &names);
        let reactors = ctx.image_reactors.borrow();
        for (path, h) in &defs {
            body.p(0, "IMAGEDEF");
            body.p(5, h.as_str());
            body.p(102, "{ACAD_REACTORS");
            body.p(330, &d_images);
            for (r, _, d) in reactors.iter() {
                if d == *h {
                    body.p(330, r);
                }
            }
            body.p(102, "}");
            body.p(330, &d_images);
            body.p(100, "AcDbRasterImageDef");
            body.p(90, 0);
            body.p(1, path.as_str());
            let (pw, ph) = crate::imgsize::image_px(path).unwrap_or((1000, 1000));
            body.f(10, pw as f64);
            body.f(20, ph as f64);
            body.f(11, 1.0);
            body.f(21, 1.0);
            body.p(280, 1);
            body.p(281, 0);
        }
        for (r, img, _) in reactors.iter() {
            body.p(0, "IMAGEDEF_REACTOR");
            body.p(5, r);
            body.p(330, img);
            body.p(100, "AcDbRasterImageDefReactor");
            body.p(90, 2);
            body.p(330, img);
        }
        body.p(0, "RASTERVARIABLES");
        body.p(5, &raster_vars);
        body.p(330, &d_root);
        body.p(100, "AcDbRasterVariables");
        body.p(90, 0);
        body.p(70, 0);
        body.p(71, 1);
        body.p(72, 0);
    }
    dict(&mut body, &d_group, &d_root, &[]);
    let mut lays = vec![("Model".to_string(), lay_model.clone())];
    for (i, (_, l)) in paper_recs.iter().enumerate() {
        lays.push((
            doc.layouts
                .get(i)
                .map(|x| sym(&x.name))
                .unwrap_or_else(|| "Layout1".into()),
            l.clone(),
        ));
    }
    dict(&mut body, &d_layout, &d_root, &lays);
    dict(
        &mut body,
        &d_mline,
        &d_root,
        &[("Standard".into(), mline_std.clone())],
    );
    dict(&mut body, &d_plotset, &d_root, &[]);
    body.p(0, "ACDBDICTIONARYWDFLT");
    body.p(5, &d_pstyle);
    body.p(330, &d_root);
    body.p(100, "AcDbDictionary");
    body.p(281, 1);
    body.p(3, "Normal");
    body.p(350, &ph_normal);
    body.p(100, "AcDbDictionaryWithDefault");
    body.p(340, &ph_normal);
    body.p(0, "ACDBPLACEHOLDER");
    body.p(5, &ph_normal);
    body.p(330, &d_pstyle);
    body.p(0, "MLINESTYLE");
    body.p(5, &mline_std);
    body.p(330, &d_mline);
    body.p(100, "AcDbMlineStyle");
    body.p(2, "Standard");
    body.p(70, 0);
    body.p(3, "");
    body.p(62, 256);
    body.f(51, 90.0);
    body.f(52, 90.0);
    body.p(71, 2);
    body.f(49, 0.5);
    body.p(62, 256);
    body.p(6, "BYLAYER");
    body.f(49, -0.5);
    body.p(62, 256);
    body.p(6, "BYLAYER");
    write_layout_obj(
        &mut body, &lay_model, &d_layout, &rec_model, "Model", 0, 420.0, 297.0, true, &bb,
    );
    for (i, (r, l)) in paper_recs.iter().enumerate() {
        let (name, pw, ph) = doc
            .layouts
            .get(i)
            .map(|x| (sym(&x.name), x.paper_w, x.paper_h))
            .unwrap_or(("Layout1".into(), 420.0, 297.0));
        write_layout_obj(
            &mut body,
            l,
            &d_layout,
            r,
            &name,
            i + 1,
            pw,
            ph,
            false,
            &BBox::EMPTY,
        );
    }
    body.p(0, "ENDSEC");
    body.p(0, "EOF");

    /* ---------- HEADER (alla fine, per conoscere $HANDSEED) ---------- */
    let mut hd = W {
        s: String::new(),
        next: 0,
    };
    hd.p(999, "GB-CAD (Rust)");
    hd.p(0, "SECTION");
    hd.p(2, "HEADER");
    let var = |h: &mut W, n: &str| h.p(9, n);
    var(&mut hd, "$ACADVER");
    hd.p(1, "AC1015");
    var(&mut hd, "$ACADMAINTVER");
    hd.p(70, 6);
    var(&mut hd, "$DWGCODEPAGE");
    hd.p(3, "ANSI_1252");
    var(&mut hd, "$INSBASE");
    hd.pt(10, P2::ZERO);
    let (mn, mx) = if bb.is_empty() {
        (P2::ZERO, p2(420.0, 297.0))
    } else {
        (bb.min, bb.max)
    };
    var(&mut hd, "$EXTMIN");
    hd.pt(10, mn);
    var(&mut hd, "$EXTMAX");
    hd.pt(10, mx);
    var(&mut hd, "$LIMMIN");
    hd.pt2(10, P2::ZERO);
    var(&mut hd, "$LIMMAX");
    hd.pt2(10, p2(420.0, 297.0));
    var(&mut hd, "$LTSCALE");
    hd.f(40, doc.header.ltscale);
    var(&mut hd, "$TEXTSIZE");
    hd.f(40, doc.header.textsize);
    // scala di annotazione: $CANNOSCALE non esiste nell'intestazione DXF, si usa una variabile utente
    var(&mut hd, "$USERR5");
    hd.f(40, doc.anno_scale);
    var(&mut hd, "$TEXTSTYLE");
    hd.p(7, sym(&doc.current_text_style));
    var(&mut hd, "$CLAYER");
    hd.p(8, sym(&doc.current_layer));
    var(&mut hd, "$CELTYPE");
    hd.p(
        6,
        doc.current_linetype
            .as_deref()
            .map(lt_name)
            .unwrap_or_else(|| "ByLayer".into()),
    );
    var(&mut hd, "$CECOLOR");
    hd.p(62, doc.current_color.to_aci_code());
    var(&mut hd, "$CELWEIGHT");
    hd.p(370, doc.current_lineweight.to_code());
    var(&mut hd, "$DIMSTYLE");
    hd.p(2, sym(&doc.current_dim_style));
    let cur = doc.dim_style(&doc.current_dim_style);
    var(&mut hd, "$DIMTXT");
    hd.f(40, cur.txt);
    var(&mut hd, "$DIMASZ");
    hd.f(40, cur.asz);
    var(&mut hd, "$DIMSCALE");
    hd.f(40, cur.scale);
    var(&mut hd, "$DIMDEC");
    hd.p(70, cur.dec);
    var(&mut hd, "$LUNITS");
    hd.p(70, 2);
    var(&mut hd, "$LUPREC");
    hd.p(70, doc.header.luprec);
    var(&mut hd, "$MEASUREMENT");
    hd.p(70, 1);
    var(&mut hd, "$INSUNITS");
    hd.p(70, doc.header.insunits);
    var(&mut hd, "$PDMODE");
    hd.p(70, doc.header.pdmode);
    var(&mut hd, "$PDSIZE");
    hd.f(40, doc.header.pdsize);
    var(&mut hd, "$TILEMODE");
    hd.p(70, 1);
    var(&mut hd, "$LWDISPLAY");
    hd.p(290, 0);
    var(&mut hd, "$PSTYLEMODE");
    hd.p(290, 1);
    var(&mut hd, "$HANDSEED");
    hd.p(5, format!("{:X}", body.next + 1));
    hd.p(0, "ENDSEC");
    hd.s + &body.s
}

fn sorted(m: &HashMap<String, String>) -> Vec<(&String, &String)> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort();
    v
}
fn sorted_static<'a>(m: &'a HashMap<&'static str, String>) -> Vec<(&'static str, &'a String)> {
    let mut v: Vec<_> = m.iter().map(|(k, v)| (*k, v)).collect();
    v.sort();
    v
}

fn is_layout_block(n: &str) -> bool {
    let u = n.to_ascii_uppercase();
    u.starts_with("*MODEL_SPACE") || u.starts_with("*PAPER_SPACE")
}

fn paper_block_name(i: usize) -> String {
    if i == 0 {
        "*Paper_Space".into()
    } else {
        format!("*Paper_Space{}", i - 1)
    }
}

fn sym_block(n: &str) -> String {
    if n.starts_with('*') {
        n.to_string()
    } else {
        sym(n)
    }
}

fn byblock_props() -> Props {
    Props {
        layer: "0".into(),
        color: Color::ByBlock,
        linetype: Some("ByBlock".into()),
        lineweight: LineWeight::ByBlock,
        ltscale: 1.0,
        annotative: false,
        elev: 0.0,
        zs: Vec::new(),
    }
}

/// Le frecce non piene, come blocchi di dimensione 1 (scalati da DIMASZ).
fn arrow_block_geoms(k: ArrowKind) -> Vec<Geom> {
    match k {
        ArrowKind::Tick => vec![Geom::Polyline {
            verts: vec![
                Vertex {
                    p: p2(-0.5, -0.5),
                    bulge: 0.0,
                },
                Vertex {
                    p: p2(0.5, 0.5),
                    bulge: 0.0,
                },
            ],
            closed: false,
            width: 0.15,
        }],
        ArrowKind::Dot => vec![Geom::Polyline {
            verts: vec![
                Vertex {
                    p: p2(-0.25, 0.0),
                    bulge: 1.0,
                },
                Vertex {
                    p: p2(0.25, 0.0),
                    bulge: 1.0,
                },
            ],
            closed: true,
            width: 0.5,
        }],
        ArrowKind::Open => vec![Geom::polyline(
            &[p2(-1.0, 1.0 / 6.0), P2::ZERO, p2(-1.0, -1.0 / 6.0)],
            false,
        )],
        ArrowKind::Closed => vec![],
    }
}

fn write_dimstyle(b: &mut W, ctx: &Ctx, ds: &DimStyle) {
    b.p(2, sym(&ds.name));
    b.p(70, 0);
    b.p(3, &ds.post);
    b.p(4, "");
    b.f(40, ds.scale);
    b.f(41, ds.asz);
    b.f(42, ds.exo);
    b.f(43, 3.75);
    b.f(44, ds.exe);
    b.f(140, ds.txt);
    b.f(141, 2.5);
    b.f(144, ds.lfac);
    b.f(147, ds.gap);
    b.p(73, 0);
    b.p(74, 0);
    b.p(77, 1);
    b.p(78, 8);
    b.p(172, 1);
    b.p(179, ds.adec);
    b.p(271, ds.dec);
    b.p(278, ds.dsep as u32);
    b.p(279, 0);
    b.p(280, 0);
    b.p(289, 3);
    if let Some(h) = ctx
        .style_h
        .get(&ds.text_style.to_ascii_uppercase())
        .or_else(|| ctx.style_h.get("STANDARD"))
    {
        b.p(340, h);
    }
    let an = ds.arrow.block_name();
    if let Some(h) = ctx.arrow_rec.get(an) {
        b.p(173, 0);
        b.p(342, h);
    }
    b.p(371, -2);
    b.p(372, -2);
}

#[allow(clippy::too_many_arguments)]
fn write_layout_obj(
    b: &mut W,
    h: &str,
    owner: &str,
    rec: &str,
    name: &str,
    order: usize,
    pw: f64,
    ph: f64,
    model: bool,
    bb: &BBox,
) {
    b.p(0, "LAYOUT");
    b.p(5, h);
    b.p(330, owner);
    b.p(100, "AcDbPlotSettings");
    b.p(1, "");
    b.p(2, "none_device");
    b.p(
        4,
        if (pw - 420.0).abs() < 1.0 && (ph - 297.0).abs() < 1.0 {
            "ISO_A3_(420.00_x_297.00_MM)"
        } else {
            ""
        },
    );
    b.p(6, "");
    for c in [40, 41, 42, 43] {
        b.f(c, 0.0);
    }
    b.f(44, pw);
    b.f(45, ph);
    for c in [46, 47, 48, 49, 140, 141] {
        b.f(c, 0.0);
    }
    b.f(142, 1.0);
    b.f(143, 1.0);
    b.p(70, if model { 1024 } else { 0 });
    b.p(72, 1);
    b.p(73, 0);
    b.p(74, 5);
    b.p(7, "");
    b.p(75, 16);
    b.p(76, 0);
    b.p(77, 2);
    b.p(78, 300);
    b.f(147, 1.0);
    b.f(148, 0.0);
    b.f(149, 0.0);
    b.p(100, "AcDbLayout");
    b.p(1, name);
    b.p(70, 1);
    b.p(71, order);
    b.pt2(10, P2::ZERO);
    b.pt2(11, p2(pw, ph));
    b.pt(12, P2::ZERO);
    let (mn, mx) = if bb.is_empty() {
        (p2(1e20, 1e20), p2(-1e20, -1e20))
    } else {
        (bb.min, bb.max)
    };
    b.f(14, mn.x);
    b.f(24, mn.y);
    b.f(34, if bb.is_empty() { 1e20 } else { 0.0 });
    b.f(15, mx.x);
    b.f(25, mx.y);
    b.f(35, if bb.is_empty() { -1e20 } else { 0.0 });
    b.f(146, 0.0);
    b.pt(13, P2::ZERO);
    b.pt(16, p2(1.0, 0.0));
    b.pt(17, p2(0.0, 1.0));
    b.p(76, 1);
    b.p(330, rec);
}

fn write_layout_ents(b: &mut W, ctx: &Ctx, l: &Layout, owner: &str, paper: bool) {
    let vps: Vec<&Entity> = l
        .entities
        .iter()
        .filter(|e| matches!(e.geom, Geom::Viewport { .. }))
        .collect();
    if !vps.is_empty() {
        // la finestra principale (id 1) che rappresenta il foglio
        let c = p2(l.paper_w / 2.0, l.paper_h / 2.0);
        let main = Entity {
            id: 0,
            props: Props {
                layer: "0".into(),
                ..Props::default()
            },
            geom: Geom::Viewport {
                c,
                w: l.paper_w * 1.05,
                h: l.paper_h * 1.05,
                view_c: c,
                view_h: l.paper_h * 1.05,
                on: true,
            },
        };
        write_viewport(b, &main, owner, 1, 1);
    }
    let mut id = 2;
    for e in &l.entities {
        if let Geom::Viewport { .. } = e.geom {
            write_viewport(b, e, owner, id, id as i32);
            id += 1;
        } else {
            write_entity(b, ctx, e, owner, paper);
        }
    }
}

fn common(b: &mut W, kind: &str, pr: &Props, owner: &str, paper: bool) {
    let h = b.h();
    b.p(0, kind);
    b.p(5, h);
    b.p(330, owner);
    b.p(100, "AcDbEntity");
    if paper {
        b.p(67, 1);
    }
    b.p(8, sym(&pr.layer));
    if let Some(lt) = &pr.linetype {
        if !lt.eq_ignore_ascii_case("BYLAYER") {
            b.p(6, lt_name(lt));
        }
    }
    match pr.color {
        Color::ByLayer => {}
        c => b.p(62, c.to_aci_code()),
    }
    if let Some(tc) = rgb_code(pr.color) {
        b.p(420, tc);
    }
    let lw = pr.lineweight.to_code();
    if lw != -1 {
        b.p(370, lw);
    }
    if (pr.ltscale - 1.0).abs() > 1e-12 {
        b.f(48, pr.ltscale);
    }
}

fn write_viewport(b: &mut W, e: &Entity, owner: &str, id: usize, status: i32) {
    let Geom::Viewport {
        c,
        w,
        h,
        view_c,
        view_h,
        on,
    } = &e.geom
    else {
        return;
    };
    common(b, "VIEWPORT", &e.props, owner, true);
    b.p(100, "AcDbViewport");
    b.pt(10, *c);
    b.f(40, *w);
    b.f(41, *h);
    b.p(68, if *on { status } else { -status.abs() });
    b.p(69, id);
    b.pt2(12, *view_c);
    b.pt2(13, P2::ZERO);
    b.pt2(14, p2(10.0, 10.0));
    b.pt2(15, p2(10.0, 10.0));
    b.pt(16, P2::ZERO);
    b.f(36, 1.0);
    b.pt(17, P2::ZERO);
    b.f(42, 50.0);
    b.f(43, 0.0);
    b.f(44, 0.0);
    b.f(45, *view_h);
    b.f(50, 0.0);
    b.f(51, 0.0);
    b.p(72, 100);
    b.p(90, 32864);
    b.p(1, "");
    b.p(281, 0);
    b.p(71, 1);
    b.p(74, 0);
    b.pt(110, P2::ZERO);
    b.pt(111, p2(1.0, 0.0));
    b.pt(112, p2(0.0, 1.0));
    b.p(79, 0);
    b.f(146, 0.0);
}

fn write_entity(b: &mut W, ctx: &Ctx, e: &Entity, owner: &str, paper: bool) {
    write_entity_body(b, ctx, e, owner, paper);
    // oggetti annotativi: un segno nei dati estesi (dopo l'ultimo codice dell'entità)
    if e.props.annotative
        && matches!(
            e.geom,
            Geom::Text { .. }
                | Geom::MText { .. }
                | Geom::Dim { .. }
                | Geom::Leader { .. }
                | Geom::Table { .. }
        )
    {
        b.p(1001, "GBCAD_ANNO");
        b.p(1070, 1);
    }
    // vincoli: l'oggetto porta il suo numero e i vincoli di cui è il primo riferimento
    let cons = &ctx.doc.constraints;
    if e.id != 0
        && cons.iter().any(|c| c.refs().any(|r| r.ent == e.id))
        && matches!(
            e.geom,
            Geom::Line { .. }
                | Geom::Polyline { .. }
                | Geom::Circle { .. }
                | Geom::Arc { .. }
                | Geom::Point { .. }
        )
    {
        b.p(1001, "GBCAD_CON");
        b.p(1071, e.id);
        for c in cons.iter().filter(|c| c.a.ent == e.id) {
            b.p(1002, "{");
            b.p(1000, c.kind.key());
            for r in [Some(c.a), c.b, c.c] {
                match r {
                    Some(r) => {
                        b.p(1071, r.ent);
                        b.p(1070, r.seg as i32);
                        b.p(1070, r.vtx.map(|v| v as i32).unwrap_or(-1));
                    }
                    None => {
                        b.p(1071, 0);
                        b.p(1070, 0);
                        b.p(1070, -1);
                    }
                }
            }
            if let Some(v) = c.value {
                b.f(1040, v);
            }
            if !c.name.is_empty() {
                b.p(1000, &c.name);
            }
            b.p(1002, "}");
        }
    }
}

fn write_entity_body(b: &mut W, ctx: &Ctx, e: &Entity, owner: &str, paper: bool) {
    let pr = &e.props;
    match &e.geom {
        Geom::Line { a, b: q } => {
            common(b, "LINE", pr, owner, paper);
            b.p(100, "AcDbLine");
            b.ptz(10, *a, pr.z_at(0));
            b.ptz(11, *q, pr.z_at(1));
        }
        Geom::Circle { c, r } => {
            common(b, "CIRCLE", pr, owner, paper);
            b.p(100, "AcDbCircle");
            b.ptz(10, *c, pr.elev);
            b.f(40, *r);
        }
        Geom::Arc { c, r, a0, a1 } => {
            common(b, "ARC", pr, owner, paper);
            b.p(100, "AcDbCircle");
            b.ptz(10, *c, pr.elev);
            b.f(40, *r);
            b.p(100, "AcDbArc");
            b.f(50, deg(norm_ang(*a0)));
            b.f(51, deg(norm_ang(*a1)));
        }
        Geom::Point { p, z } => {
            common(b, "POINT", pr, owner, paper);
            b.p(100, "AcDbPoint");
            b.pt2(10, *p);
            b.f(30, *z);
        }
        Geom::Polyline { verts, closed, .. } if pr.is_3d() => {
            // quote diverse sui vertici: polilinea 3D, come le linee di rottura dei rilievi
            common(b, "POLYLINE", pr, owner, paper);
            let ph = b.next - 1;
            b.p(100, "AcDb3dPolyline");
            b.p(66, 1);
            b.ptz(10, P2::ZERO, 0.0);
            b.p(70, 8 | if *closed { 1 } else { 0 });
            let owner_v = format!("{ph:X}");
            for (i, v) in verts.iter().enumerate() {
                common(b, "VERTEX", pr, &owner_v, paper);
                b.p(100, "AcDbVertex");
                b.p(100, "AcDb3dPolylineVertex");
                b.ptz(10, v.p, pr.z_at(i));
                b.p(70, 32);
            }
            common(b, "SEQEND", pr, &owner_v, paper);
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            common(b, "LWPOLYLINE", pr, owner, paper);
            b.p(100, "AcDbPolyline");
            b.p(90, verts.len());
            b.p(70, if *closed { 1 } else { 0 } | 128);
            if *width > 0.0 {
                b.f(43, *width);
            }
            let z = pr.z_at(0);
            if z != 0.0 {
                b.f(38, z);
            }
            for v in verts {
                b.pt2(10, v.p);
                if v.bulge != 0.0 {
                    b.f(42, v.bulge);
                }
            }
        }
        Geom::Region { loops } => {
            // una REGIONE vera richiede dati ACIS: si salva come polilinee chiuse (una per contorno)
            for l in loops {
                common(b, "LWPOLYLINE", pr, owner, paper);
                b.p(100, "AcDbPolyline");
                b.p(90, l.len());
                b.p(70, 1 | 128);
                for v in l {
                    b.pt2(10, v.p);
                    if v.bulge != 0.0 {
                        b.f(42, v.bulge);
                    }
                }
            }
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            common(b, "ELLIPSE", pr, owner, paper);
            b.p(100, "AcDbEllipse");
            b.pt(10, *c);
            b.pt(11, *major);
            b.f(40, ratio.clamp(1e-6, 1.0));
            b.f(41, *t0);
            b.f(42, *t1);
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => write_spline(b, pr, owner, paper, *degree, ctrl, knots, fit, *closed),
        Geom::Text {
            p,
            align_pt,
            height,
            rot,
            value,
            style,
            h,
            v,
            width_factor,
        } => {
            common(b, "TEXT", pr, owner, paper);
            b.p(100, "AcDbText");
            b.ptz(10, *p, pr.elev);
            b.f(40, *height);
            b.text(1, value);
            if rot.abs() > 1e-12 {
                b.f(50, deg(norm_ang(*rot)));
            }
            if (*width_factor - 1.0).abs() > 1e-9 {
                b.f(41, *width_factor);
            }
            b.p(7, sym(style));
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
                b.p(72, hj);
                b.ptz(11, align_pt.unwrap_or(*p), pr.elev);
            }
            b.p(100, "AcDbText");
            if vj != 0 {
                b.p(73, vj);
            }
        }
        Geom::MText {
            p,
            height,
            width,
            rot,
            value,
            style,
            attach,
        } => {
            common(b, "MTEXT", pr, owner, paper);
            b.p(100, "AcDbMText");
            b.ptz(10, *p, pr.elev);
            b.f(40, *height);
            b.f(41, *width);
            b.p(71, *attach);
            b.p(72, 1);
            // \P per gli a capo; il testo lungo va in pezzi da 250 caratteri (codice 3, poi 1)
            let enc: String = value
                .split('\n')
                .map(encode_dxf_text)
                .collect::<Vec<_>>()
                .join("\\P");
            let chars: Vec<char> = enc.chars().collect();
            let mut chunks: Vec<String> = chars.chunks(250).map(|c| c.iter().collect()).collect();
            if chunks.is_empty() {
                chunks.push(String::new());
            }
            let last = chunks.pop().unwrap();
            for c in chunks {
                b.p(3, c);
            }
            b.p(1, last);
            b.p(7, sym(style));
            b.pt(11, P2::polar(1.0, *rot));
        }
        Geom::Insert {
            name,
            p,
            sx,
            sy,
            rot,
            ..
        } => {
            let atts = ctx.doc.insert_attribs(&e.geom);
            common(b, "INSERT", pr, owner, paper);
            b.p(100, "AcDbBlockReference");
            if !atts.is_empty() {
                b.p(66, 1);
            }
            match ctx.dim_blocks.get(&key(e)) {
                Some(db) => b.p(2, &db.name),
                None => b.p(2, sym_block(name)),
            }
            b.ptz(10, *p, pr.elev);
            b.f(41, *sx);
            b.f(42, *sy);
            b.f(43, 1.0);
            b.f(50, deg(norm_ang(*rot)));
            if let Geom::Insert { dynv: Some(i), .. } = &e.geom {
                b.p(1001, "GBCAD");
                b.p(1000, "DYNI");
                b.p(1000, i.encode());
                b.p(1000, name);
            }
            if !atts.is_empty() {
                for (tag, t) in &atts {
                    let Geom::Text {
                        p,
                        height,
                        rot,
                        value,
                        style,
                        ..
                    } = t
                    else {
                        continue;
                    };
                    common(b, "ATTRIB", pr, owner, paper);
                    b.p(100, "AcDbText");
                    b.pt(10, *p);
                    b.f(40, *height);
                    b.text(1, value);
                    b.f(50, deg(norm_ang(*rot)));
                    b.p(7, sym(style));
                    b.p(100, "AcDbAttribute");
                    b.p(2, sym(tag));
                    b.p(70, 0);
                }
                common(b, "SEQEND", pr, owner, paper);
            }
        }
        Geom::AttDef {
            p,
            height,
            rot,
            tag,
            prompt,
            value,
            style,
        } => {
            common(b, "ATTDEF", pr, owner, paper);
            b.p(100, "AcDbText");
            b.pt(10, *p);
            b.f(40, *height);
            b.text(1, value);
            b.f(50, deg(norm_ang(*rot)));
            b.p(7, sym(style));
            b.p(100, "AcDbAttributeDefinition");
            b.text(3, prompt);
            b.p(2, sym(tag));
            b.p(70, 0);
        }
        Geom::Solid3d { mesh } => {
            // mesh polifaccia: AutoCAD la apre come mesh e la converte in solido con CONVTOSOLID
            let faces = mesh.polyface();
            common(b, "POLYLINE", pr, owner, paper);
            let ph = b.next - 1;
            b.p(100, "AcDbPolyFaceMesh");
            b.p(66, 1);
            b.ptz(10, P2::ZERO, 0.0);
            b.p(70, 64);
            b.p(71, mesh.pts.len());
            b.p(72, faces.len());
            let owner_v = format!("{ph:X}");
            for q in &mesh.pts {
                common(b, "VERTEX", pr, &owner_v, paper);
                b.p(100, "AcDbVertex");
                b.p(100, "AcDbPolyFaceMeshVertex");
                b.f(10, q[0]);
                b.f(20, q[1]);
                b.f(30, q[2]);
                b.p(70, 192);
            }
            for f in &faces {
                common(b, "VERTEX", pr, &owner_v, paper);
                b.p(100, "AcDbFaceRecord");
                b.ptz(10, P2::ZERO, 0.0);
                b.p(70, 128);
                for (k, i) in f.iter().enumerate() {
                    if *i != 0 {
                        b.p(71 + k as i32, *i);
                    }
                }
            }
            common(b, "SEQEND", pr, &owner_v, paper);
        }
        Geom::Surface { pts, tris, .. } => {
            for t in tris {
                common(b, "3DFACE", pr, owner, paper);
                b.p(100, "AcDbFace");
                let q = |i: u32| pts[i as usize];
                for (k, i) in [t[0], t[1], t[2], t[2]].into_iter().enumerate() {
                    let c = q(i);
                    b.f(10 + k as i32, c[0]);
                    b.f(20 + k as i32, c[1]);
                    b.f(30 + k as i32, c[2]);
                }
            }
        }
        Geom::Image { path, p, w, h, rot } if ctx.image_defs.contains_key(path) => {
            // immagine raster vera: IMAGE che rimanda al suo IMAGEDEF
            let def = ctx.image_defs[path].clone();
            let (pw, ph) = crate::imgsize::image_px(path)
                .unwrap_or_else(|| (1000, ((1000.0 * h / w.max(1e-9)).round() as u32).max(1)));
            common(b, "IMAGE", pr, owner, paper);
            let hi = format!("{:X}", b.next - 1);
            let react = b.h();
            b.p(100, "AcDbRasterImage");
            b.p(90, 0);
            b.f(10, p.x);
            b.f(20, p.y);
            b.f(30, 0.0);
            let u = P2::polar(w / pw as f64, *rot);
            let v = P2::polar(h / ph as f64, rot + std::f64::consts::FRAC_PI_2);
            b.f(11, u.x);
            b.f(21, u.y);
            b.f(31, 0.0);
            b.f(12, v.x);
            b.f(22, v.y);
            b.f(32, 0.0);
            b.p(13, pw);
            b.p(23, ph);
            b.p(340, &def);
            b.p(70, 3);
            b.p(280, 0);
            b.p(281, 50);
            b.p(282, 50);
            b.p(283, 0);
            b.p(360, &react);
            b.p(71, 1);
            b.p(91, 2);
            b.f(14, -0.5);
            b.f(24, -0.5);
            b.f(14, pw as f64 - 0.5);
            b.f(24, ph as f64 - 0.5);
            ctx.image_reactors.borrow_mut().push((react, hi, def));
        }
        Geom::Image { path, .. } => {
            // cornice dell'immagine; il file collegato va nei dati estesi GBCAD
            let Some(fr) = gbcad_core::tess::image_frame(&e.geom) else {
                return;
            };
            common(b, "LWPOLYLINE", pr, owner, paper);
            b.p(100, "AcDbPolyline");
            b.p(90, 4);
            b.p(70, 1 | 128);
            for q in &fr[..4] {
                b.pt2(10, *q);
            }
            b.p(1001, "GBCAD");
            b.p(1000, "IMAGE");
            b.p(1000, path);
        }
        Geom::Solid { pts } => {
            common(b, "SOLID", pr, owner, paper);
            b.p(100, "AcDbTrace");
            b.pt(10, pts[0]);
            b.pt(11, pts[1]);
            b.pt(12, pts[2]);
            b.pt(13, pts[3]);
        }
        Geom::Dim {
            kind,
            p1,
            p2: q2,
            dim_pt,
            text,
            style,
            ..
        } => {
            let Some(db) = ctx.dim_blocks.get(&key(e)) else {
                return;
            };
            common(b, "DIMENSION", pr, owner, paper);
            b.p(100, "AcDbDimension");
            b.p(2, &db.name);
            let text_mid = db
                .parts
                .iter()
                .find_map(|g| match g {
                    Geom::Text { p, align_pt, .. } => Some(align_pt.unwrap_or(*p)),
                    _ => None,
                })
                .unwrap_or(*dim_pt);
            let (ty, def) = match kind {
                DimKind::Rotated(_) => (0, *dim_pt),
                DimKind::Aligned => (1, *dim_pt),
                DimKind::Angular(_) => (5, *dim_pt),
                DimKind::Diameter => (3, *p1 * 2.0 - *q2),
                DimKind::Radius => (4, *p1),
            };
            b.pt(10, def);
            b.pt(11, text_mid);
            b.p(70, ty | 32);
            b.p(71, 5);
            b.text(1, if text.is_empty() { "<>" } else { text });
            b.p(3, sym(&ctx.doc.dim_style(style).name));
            match kind {
                DimKind::Rotated(a) => {
                    b.p(100, "AcDbAlignedDimension");
                    b.pt(13, *p1);
                    b.pt(14, *q2);
                    b.f(50, deg(norm_ang(*a)));
                    b.p(100, "AcDbRotatedDimension");
                }
                DimKind::Aligned => {
                    b.p(100, "AcDbAlignedDimension");
                    b.pt(13, *p1);
                    b.pt(14, *q2);
                }
                DimKind::Angular(v) => {
                    b.p(100, "AcDb3PointAngularDimension");
                    b.pt(13, *p1);
                    b.pt(14, *q2);
                    b.pt(15, *v);
                    b.pt(16, P2::ZERO);
                }
                DimKind::Diameter => {
                    b.p(100, "AcDbDiametricDimension");
                    b.pt(15, *q2);
                    b.f(40, 0.0);
                }
                DimKind::Radius => {
                    b.p(100, "AcDbRadialDimension");
                    b.pt(15, *q2);
                    b.f(40, 0.0);
                }
            }
        }
        Geom::Leader {
            pts,
            text,
            height,
            style,
            arrow,
        } => {
            // blocco anonimo con le parti, più i dati estesi per riaprirla come direttrice
            let Some(db) = ctx.dim_blocks.get(&key(e)) else {
                return;
            };
            common(b, "INSERT", pr, owner, paper);
            b.p(100, "AcDbBlockReference");
            b.p(2, &db.name);
            b.pt(10, P2::ZERO);
            b.p(1001, "GBCAD");
            b.p(1000, "LEADER");
            b.p(1000, style);
            b.f(1040, *height);
            b.f(1040, *arrow);
            for q in pts {
                b.f(1010, q.x);
                b.f(1020, q.y);
                b.f(1030, 0.0);
            }
            for chunk in xd_chunks(text) {
                b.p(1000, chunk);
            }
        }
        Geom::Table {
            p,
            cols,
            rows,
            cells,
            height,
            style,
        } => {
            let Some(db) = ctx.dim_blocks.get(&key(e)) else {
                return;
            };
            common(b, "INSERT", pr, owner, paper);
            b.p(100, "AcDbBlockReference");
            b.p(2, &db.name);
            b.pt(10, P2::ZERO);
            b.p(1001, "GBCAD");
            b.p(1000, "TABLE");
            b.p(1000, style);
            b.f(1040, *height);
            b.f(1010, p.x);
            b.f(1020, p.y);
            b.f(1030, 0.0);
            b.p(1070, cols.len() as i32);
            b.p(1070, rows.len() as i32);
            for c in cols.iter().chain(rows.iter()) {
                b.f(1041, *c);
            }
            for c in cells {
                // ogni cella: un 1002 { con i pezzi del testo }
                b.p(1002, "{");
                for chunk in xd_chunks(c) {
                    b.p(1000, chunk);
                }
                b.p(1002, "}");
            }
        }
        Geom::Wipeout { pts, frame } => {
            common(b, "LWPOLYLINE", pr, owner, paper);
            b.p(100, "AcDbPolyline");
            b.p(90, pts.len());
            b.p(70, 1 | 128);
            for q in pts {
                b.pt2(10, *q);
            }
            b.p(1001, "GBCAD");
            b.p(1000, "WIPEOUT");
            b.p(1070, *frame as i32);
        }
        Geom::Hatch {
            loops,
            pattern,
            scale,
            angle,
            solid,
            lines,
            grad,
        } => {
            let solid = &(*solid || grad.is_some());
            common(b, "HATCH", pr, owner, paper);
            b.p(100, "AcDbHatch");
            b.pt(10, P2::ZERO);
            b.f(210, 0.0);
            b.f(220, 0.0);
            b.f(230, 1.0);
            b.p(2, if *solid { "SOLID" } else { pattern.as_str() });
            b.p(70, if *solid { 1 } else { 0 });
            b.p(71, 0);
            let good: Vec<&Vec<Vertex>> = loops.iter().filter(|l| l.len() >= 2).collect();
            b.p(91, good.len());
            for (i, l) in good.iter().enumerate() {
                b.p(92, if i == 0 { 3 } else { 2 });
                let bul = l.iter().any(|v| v.bulge != 0.0);
                b.p(72, bul as i32);
                b.p(73, 1);
                b.p(93, l.len());
                for v in l.iter() {
                    b.pt2(10, v.p);
                    if bul {
                        b.f(42, v.bulge);
                    }
                }
                b.p(97, 0);
            }
            b.p(75, 0);
            b.p(76, 1);
            if !*solid {
                b.f(52, deg(norm_ang(*angle)));
                b.f(41, *scale);
                b.p(77, 0);
                b.p(78, lines.len());
                for l in lines {
                    b.f(53, deg(norm_ang(l.angle)));
                    b.f(43, l.base.x);
                    b.f(44, l.base.y);
                    b.f(45, l.offset.x);
                    b.f(46, l.offset.y);
                    b.p(79, l.dashes.len());
                    for d in &l.dashes {
                        b.f(49, *d);
                    }
                }
            }
            b.p(98, 0);
            if let Some(g) = grad {
                b.p(450, 1);
                b.p(451, 0);
                b.p(452, g.c2.is_none() as i32);
                b.p(453, 2);
                b.f(460, g.angle);
                b.f(461, if g.centered { 0.0 } else { 1.0 });
                b.f(462, g.tint);
                let c1 = ctx.doc.rgb_of(e);
                for (k, c) in [Some(c1), g.c2].into_iter().enumerate() {
                    let c = c.unwrap_or(c1);
                    b.f(463, k as f64);
                    b.p(63, gbcad_core::color::nearest_aci(c) as i32);
                    b.p(
                        421,
                        ((c[0] as i32) << 16) | ((c[1] as i32) << 8) | c[2] as i32,
                    );
                }
                b.p(470, &g.name);
            }
        }
        Geom::Viewport { .. } => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn write_spline(
    b: &mut W,
    pr: &Props,
    owner: &str,
    paper: bool,
    degree: u32,
    ctrl: &[P2],
    knots: &[f64],
    fit: &[P2],
    closed: bool,
) {
    let (deg_, ctrl, knots): (u32, Vec<P2>, Vec<f64>) = if ctrl.len() >= 2 {
        let d = degree.clamp(1, (ctrl.len() - 1) as u32);
        let k = if knots.len() == ctrl.len() + d as usize + 1 {
            knots.to_vec()
        } else {
            clamped_knots(ctrl.len(), d)
        };
        (d, ctrl.to_vec(), k)
    } else if fit.len() >= 2 {
        // solo punti di passaggio: la stessa curva che si vede (Catmull-Rom) in tratti di Bézier cubici
        let (c, k) = catmull_to_bezier(fit, closed);
        (3, c, k)
    } else {
        return;
    };
    common(b, "SPLINE", pr, owner, paper);
    b.p(100, "AcDbSpline");
    b.f(210, 0.0);
    b.f(220, 0.0);
    b.f(230, 1.0);
    b.p(70, 8 | if closed { 1 } else { 0 });
    b.p(71, deg_);
    b.p(72, knots.len());
    b.p(73, ctrl.len());
    b.p(74, 0);
    b.f(42, 1e-10);
    b.f(43, 1e-10);
    for k in &knots {
        b.f(40, *k);
    }
    for c in &ctrl {
        b.pt(10, *c);
    }
}

fn clamped_knots(n: usize, d: u32) -> Vec<f64> {
    let d = d as usize;
    let mut k = vec![0.0; d + 1];
    let inner = n - d - 1;
    for i in 1..=inner {
        k.push(i as f64);
    }
    k.extend(std::iter::repeat_n((inner + 1) as f64, d + 1));
    k
}

fn catmull_to_bezier(pts: &[P2], closed: bool) -> (Vec<P2>, Vec<f64>) {
    let n = pts.len();
    if n == 2 {
        return (
            vec![
                pts[0],
                pts[0] * (2.0 / 3.0) + pts[1] * (1.0 / 3.0),
                pts[0] * (1.0 / 3.0) + pts[1] * (2.0 / 3.0),
                pts[1],
            ],
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        );
    }
    let get = |i: isize| -> P2 {
        if closed {
            pts[i.rem_euclid(n as isize) as usize]
        } else {
            pts[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let m = if closed { n } else { n - 1 };
    let mut c = vec![pts[0]];
    let mut k = vec![0.0; 4];
    for i in 0..m as isize {
        let (p0, p1, p2_, p3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        c.push(p1 + (p2_ - p0) * (1.0 / 6.0));
        c.push(p2_ - (p3 - p1) * (1.0 / 6.0));
        c.push(p2_);
        let t = (i + 1) as f64;
        if (i as usize) < m - 1 {
            k.extend([t, t, t]);
        } else {
            k.extend([t, t, t, t]);
        }
    }
    (c, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knots_count() {
        let (c, k) = catmull_to_bezier(
            &[p2(0.0, 0.0), p2(5.0, 5.0), p2(10.0, 0.0), p2(15.0, 5.0)],
            false,
        );
        assert_eq!(k.len(), c.len() + 4);
        assert_eq!(clamped_knots(5, 3).len(), 9);
    }
}

/// Testo diviso in pezzi da 250 caratteri per i dati estesi (1000 ammette al massimo 255 byte).
fn xd_chunks(t: &str) -> Vec<String> {
    let t = t.replace("\r\n", "\n").replace('\n', "\\P");
    let mut v = vec![];
    let mut cur = String::new();
    for ch in t.chars() {
        if cur.len() + ch.len_utf8() > 250 {
            v.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    v.push(cur);
    v
}
