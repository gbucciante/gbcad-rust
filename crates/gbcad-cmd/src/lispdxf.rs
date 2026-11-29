//! Liste di entità AutoLISP (ENTGET / ENTMOD / ENTMAKE) ↔ oggetti del disegno.

use gbcad_core::*;
use gbcad_lisp::DV;

fn g(code: i64, v: DV) -> DV {
    DV::group(code, v)
}
fn s(x: &str) -> DV {
    DV::Str(x.into())
}
fn r(x: f64) -> DV {
    DV::Real(x)
}
fn i(x: i64) -> DV {
    DV::Int(x)
}
fn p3(p: P2) -> DV {
    DV::pt(p.x, p.y, 0.0)
}
fn p2d(p: P2) -> DV {
    DV::list(vec![r(p.x), r(p.y)])
}
/// Gruppo punto: (10 x y z) è la coppia (10 . (x y z)).
fn gp(code: i64, p: P2) -> DV {
    g(code, p3(p))
}

pub fn handle_of(id: EntityId) -> String {
    format!("{:X}", id)
}

/// ENTGET: la lista dei gruppi DXF dell'oggetto.
pub fn ent_to_list(doc: &Document, e: &Entity, paper: bool) -> DV {
    let mut v = vec![
        g(-1, DV::Ename(e.id)),
        g(0, s(e.geom.dxf_name())),
        g(5, s(&handle_of(e.id))),
        g(100, s("AcDbEntity")),
        g(67, i(paper as i64)),
    ];
    if paper {
        v.push(g(410, s(&layout_name(doc))));
    }
    v.push(g(8, s(&e.props.layer)));
    if let Some(lt) = &e.props.linetype {
        v.push(g(6, s(lt)));
    }
    if e.props.color != Color::ByLayer {
        v.push(g(62, i(e.props.color.to_aci_code() as i64)));
        if let Some(tc) = e.props.color.true_color() {
            v.push(g(420, i(tc as i64)));
        }
    }
    match e.props.lineweight {
        LineWeight::ByLayer => {}
        LineWeight::ByBlock => v.push(g(370, i(-2))),
        LineWeight::Default => v.push(g(370, i(-3))),
        LineWeight::Hundredths(h) => v.push(g(370, i(h as i64))),
    }
    if (e.props.ltscale - 1.0).abs() > 1e-12 {
        v.push(g(48, r(e.props.ltscale)));
    }
    match &e.geom {
        Geom::Line { a, b } => {
            v.push(g(100, s("AcDbLine")));
            v.push(gp(10, *a));
            v.push(gp(11, *b));
        }
        Geom::Circle { c, r: rad } => {
            v.push(g(100, s("AcDbCircle")));
            v.push(gp(10, *c));
            v.push(g(40, r(*rad)));
        }
        Geom::Arc { c, r: rad, a0, a1 } => {
            v.push(g(100, s("AcDbCircle")));
            v.push(gp(10, *c));
            v.push(g(40, r(*rad)));
            v.push(g(100, s("AcDbArc")));
            v.push(g(50, r(*a0)));
            v.push(g(51, r(*a1)));
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            v.push(g(100, s("AcDbPolyline")));
            v.push(g(90, i(verts.len() as i64)));
            v.push(g(70, i(*closed as i64)));
            v.push(g(43, r(*width)));
            for vx in verts {
                v.push(g(10, p2d(vx.p)));
                v.push(g(40, r(*width)));
                v.push(g(41, r(*width)));
                v.push(g(42, r(vx.bulge)));
            }
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            v.push(g(100, s("AcDbEllipse")));
            v.push(gp(10, *c));
            v.push(gp(11, *major));
            v.push(g(40, r(*ratio)));
            v.push(g(41, r(*t0)));
            v.push(g(42, r(*t1)));
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => {
            v.push(g(100, s("AcDbSpline")));
            v.push(g(70, i(if *closed { 11 } else { 8 })));
            v.push(g(71, i(*degree as i64)));
            v.push(g(72, i(knots.len() as i64)));
            v.push(g(73, i(ctrl.len() as i64)));
            v.push(g(74, i(fit.len() as i64)));
            for k in knots {
                v.push(g(40, r(*k)));
            }
            for p in ctrl {
                v.push(gp(10, *p));
            }
            for p in fit {
                v.push(gp(11, *p));
            }
        }
        Geom::Point { p, z } => {
            v.push(g(100, s("AcDbPoint")));
            v.push(g(10, DV::pt(p.x, p.y, *z)));
        }
        Geom::Text {
            p,
            align_pt,
            height,
            rot,
            value,
            style,
            h,
            v: va,
            width_factor,
        } => {
            v.push(g(100, s("AcDbText")));
            v.push(gp(10, *p));
            v.push(g(40, r(*height)));
            v.push(g(1, s(value)));
            v.push(g(50, r(*rot)));
            v.push(g(41, r(*width_factor)));
            v.push(g(7, s(style)));
            v.push(g(
                72,
                i(match h {
                    HAlign::Left => 0,
                    HAlign::Center => 1,
                    HAlign::Right => 2,
                }),
            ));
            v.push(gp(11, align_pt.unwrap_or(*p)));
            v.push(g(
                73,
                i(match va {
                    VAlign::Baseline => 0,
                    VAlign::Bottom => 1,
                    VAlign::Middle => 2,
                    VAlign::Top => 3,
                }),
            ));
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
            v.push(g(100, s("AcDbMText")));
            v.push(gp(10, *p));
            v.push(g(40, r(*height)));
            v.push(g(41, r(*width)));
            v.push(g(71, i(*attach as i64)));
            v.push(g(1, s(value)));
            v.push(g(7, s(style)));
            v.push(g(50, r(*rot)));
        }
        Geom::Insert {
            name,
            p,
            sx,
            sy,
            rot,
            ..
        } => {
            v.push(g(100, s("AcDbBlockReference")));
            v.push(g(2, s(name)));
            v.push(gp(10, *p));
            v.push(g(41, r(*sx)));
            v.push(g(42, r(*sy)));
            v.push(g(43, r(1.0)));
            v.push(g(50, r(*rot)));
        }
        Geom::Solid { pts } => {
            v.push(g(100, s("AcDbTrace")));
            for (k, p) in pts.iter().enumerate() {
                v.push(gp(10 + k as i64, *p));
            }
        }
        Geom::Dim {
            kind,
            p1,
            p2,
            dim_pt,
            text,
            style,
            ..
        } => {
            v.push(g(100, s("AcDbDimension")));
            v.push(g(2, s("*D")));
            v.push(gp(10, *dim_pt));
            v.push(g(1, s(text)));
            let t = match kind {
                DimKind::Rotated(_) => 0,
                DimKind::Aligned => 1,
                DimKind::Angular(_) => 2,
                DimKind::Diameter => 3,
                DimKind::Radius => 4,
            };
            v.push(g(70, i(t)));
            v.push(g(3, s(style)));
            v.push(g(42, r(dim::dim_measure(*kind, *p1, *p2))));
            v.push(gp(13, *p1));
            v.push(gp(14, *p2));
            if let DimKind::Rotated(a) = kind {
                v.push(g(50, r(*a)));
            }
            if let DimKind::Angular(c) = kind {
                v.push(gp(15, *c));
            }
        }
        Geom::Hatch {
            pattern,
            scale,
            angle,
            solid,
            loops,
            ..
        } => {
            v.push(g(100, s("AcDbHatch")));
            v.push(g(2, s(pattern)));
            v.push(g(70, i(*solid as i64)));
            v.push(g(91, i(loops.len() as i64)));
            v.push(g(41, r(*scale)));
            v.push(g(52, r(*angle)));
        }
        Geom::Region { loops } => {
            v.push(g(100, s("AcDbModelerGeometry")));
            v.push(g(90, i(loops.len() as i64)));
            v.push(g(41, r(hatch::hatch_area(loops))));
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
            v.push(g(100, s("AcDbText")));
            v.push(gp(10, *p));
            v.push(g(40, r(*height)));
            v.push(g(1, s(value)));
            v.push(g(50, r(*rot)));
            v.push(g(7, s(style)));
            v.push(g(100, s("AcDbAttributeDefinition")));
            v.push(g(3, s(prompt)));
            v.push(g(2, s(tag)));
        }
        Geom::Solid3d { mesh } => {
            v.push(g(100, s("AcDbModelerGeometry")));
            v.push(g(90, i(mesh.pts.len() as i64)));
            v.push(g(91, i(mesh.faces.len() as i64)));
        }
        Geom::Surface { name, pts, tris } => {
            v.push(g(100, s("AeccDbSurfaceTin")));
            v.push(g(2, s(name)));
            v.push(g(90, i(pts.len() as i64)));
            v.push(g(91, i(tris.len() as i64)));
        }
        Geom::Image { path, p, w, h, rot } => {
            v.push(g(100, s("AcDbRasterImage")));
            v.push(gp(10, *p));
            v.push(g(1, s(path)));
            v.push(g(40, r(*w)));
            v.push(g(41, r(*h)));
            v.push(g(50, r(*rot)));
        }
        Geom::Leader {
            pts, text, height, ..
        } => {
            v.push(g(100, s("AcDbMLeader")));
            for q in pts {
                v.push(gp(10, *q));
            }
            v.push(g(304, s(text)));
            v.push(g(40, r(*height)));
        }
        Geom::Table {
            p,
            cols,
            rows,
            height,
            ..
        } => {
            v.push(g(100, s("AcDbTable")));
            v.push(gp(10, *p));
            v.push(g(91, i(rows.len() as i64)));
            v.push(g(92, i(cols.len() as i64)));
            v.push(g(140, r(*height)));
        }
        Geom::Wipeout { pts, .. } => {
            v.push(g(100, s("AcDbWipeout")));
            for q in pts {
                v.push(gp(14, *q));
            }
        }
        Geom::Viewport { c, w, h, .. } => {
            v.push(g(100, s("AcDbViewport")));
            v.push(gp(10, *c));
            v.push(g(40, r(*w)));
            v.push(g(41, r(*h)));
        }
    }
    DV::list(v)
}

fn layout_name(doc: &Document) -> String {
    match doc.space {
        Space::Model => "Model".into(),
        Space::Layout(k) => doc
            .layouts
            .get(k)
            .map(|l| l.name.clone())
            .unwrap_or_default(),
    }
}

fn pt_of(d: &DV) -> Option<P2> {
    d.point().map(|(x, y, _)| p2(x, y))
}

/// Oggetto vuoto del tipo DXF dato (per ENTMAKE).
fn blank(kind: &str, doc: &Document) -> Option<Geom> {
    let o = P2::ZERO;
    Some(match kind {
        "LINE" => Geom::Line { a: o, b: o },
        "CIRCLE" => Geom::Circle { c: o, r: 1.0 },
        "ARC" => Geom::Arc {
            c: o,
            r: 1.0,
            a0: 0.0,
            a1: std::f64::consts::PI,
        },
        "LWPOLYLINE" | "POLYLINE" => Geom::Polyline {
            verts: vec![],
            closed: false,
            width: 0.0,
        },
        "ELLIPSE" => Geom::Ellipse {
            c: o,
            major: p2(1.0, 0.0),
            ratio: 0.5,
            t0: 0.0,
            t1: std::f64::consts::TAU,
        },
        "POINT" => Geom::Point { p: o, z: 0.0 },
        "TEXT" => Geom::Text {
            p: o,
            align_pt: None,
            height: doc.header.textsize,
            rot: 0.0,
            value: String::new(),
            style: doc.current_text_style.clone(),
            h: HAlign::Left,
            v: VAlign::Baseline,
            width_factor: 1.0,
        },
        "MTEXT" => Geom::MText {
            p: o,
            height: doc.header.textsize,
            width: 0.0,
            rot: 0.0,
            value: String::new(),
            style: doc.current_text_style.clone(),
            attach: 1,
        },
        "ATTDEF" => Geom::AttDef {
            p: o,
            height: doc.header.textsize,
            rot: 0.0,
            tag: "TAG".into(),
            prompt: String::new(),
            value: String::new(),
            style: doc.current_text_style.clone(),
        },
        "INSERT" => Geom::Insert {
            name: String::new(),
            p: o,
            sx: 1.0,
            sy: 1.0,
            rot: 0.0,
            attrs: vec![],
            dynv: None,
        },
        "SOLID" | "TRACE" => Geom::Solid { pts: [o; 4] },
        "SPLINE" => Geom::Spline {
            degree: 3,
            ctrl: vec![],
            knots: vec![],
            fit: vec![],
            closed: false,
        },
        _ => return None,
    })
}

/// Applica i gruppi di una lista a un oggetto (ENTMOD) o a uno nuovo (ENTMAKE, `base` None).
pub fn list_to_entity(doc: &Document, list: &DV, base: Option<&Entity>) -> Result<Entity, String> {
    let groups: Vec<(i64, &DV)> = list
        .items()
        .into_iter()
        .filter_map(|x| x.as_group())
        .collect();
    let kind = groups
        .iter()
        .find(|(c, _)| *c == 0)
        .and_then(|(_, v)| v.as_str())
        .map(|s| s.to_uppercase());
    let mut e = match (base, &kind) {
        (Some(b), Some(k)) if k != b.geom.dxf_name() => {
            return Err(format!(
                "entmod: il tipo {} non si può cambiare",
                b.geom.dxf_name()
            ))
        }
        (Some(b), _) => b.clone(),
        (None, Some(k)) => {
            let g =
                blank(k, doc).ok_or_else(|| format!("entmake: tipo di oggetto non gestito {k}"))?;
            Entity::with_props(g, doc.current_props())
        }
        (None, None) => return Err("entmake: manca il gruppo 0 (tipo)".into()),
    };
    // polilinea: i vertici sono gruppi 10 ripetuti, ciascuno seguito dai suoi 40/41/42
    let is_poly = matches!(e.geom, Geom::Polyline { .. });
    let is_spline = matches!(e.geom, Geom::Spline { .. });
    let mut pverts: Vec<Vertex> = Vec::new();
    let mut ctrl = Vec::new();
    let mut fit = Vec::new();
    let mut knots = Vec::new();
    let mut seen10 = false;
    for (code, v) in &groups {
        let num = v.num();
        let st = v.as_str();
        match code {
            8 => {
                if let Some(l) = st {
                    e.props.layer = l.to_string();
                }
            }
            6 => {
                if let Some(l) = st {
                    e.props.linetype =
                        if l.eq_ignore_ascii_case("BYLAYER") || l.eq_ignore_ascii_case("DALAYER") {
                            None
                        } else {
                            Some(l.to_string())
                        };
                }
            }
            62 => {
                if let Some(n) = num {
                    e.props.color = Color::from_aci_code(n as i32);
                }
            }
            420 => {
                if let Some(n) = num {
                    let n = n as i64;
                    e.props.color =
                        Color::Rgb((n >> 16 & 255) as u8, (n >> 8 & 255) as u8, (n & 255) as u8);
                }
            }
            370 => {
                if let Some(n) = num {
                    e.props.lineweight = match n as i64 {
                        -1 => LineWeight::ByLayer,
                        -2 => LineWeight::ByBlock,
                        -3 => LineWeight::Default,
                        h => LineWeight::Hundredths(h as i16),
                    }
                }
            }
            48 => {
                if let Some(n) = num {
                    e.props.ltscale = n;
                }
            }
            _ => {}
        }
        let p = pt_of(v);
        match &mut e.geom {
            Geom::Line { a, b } => match (code, p) {
                (10, Some(q)) => *a = q,
                (11, Some(q)) => *b = q,
                _ => {}
            },
            Geom::Circle { c, r } => match code {
                10 => {
                    if let Some(q) = p {
                        *c = q
                    }
                }
                40 => *r = num.unwrap_or(*r),
                _ => {}
            },
            Geom::Arc { c, r, a0, a1 } => match code {
                10 => {
                    if let Some(q) = p {
                        *c = q
                    }
                }
                40 => *r = num.unwrap_or(*r),
                50 => *a0 = num.unwrap_or(*a0),
                51 => *a1 = num.unwrap_or(*a1),
                _ => {}
            },
            Geom::Polyline { closed, width, .. } => match code {
                10 => {
                    if let Some(q) = p {
                        if !seen10 {
                            seen10 = true;
                        }
                        pverts.push(Vertex { p: q, bulge: 0.0 });
                    }
                }
                42 => {
                    if let Some(last) = pverts.last_mut() {
                        last.bulge = num.unwrap_or(0.0);
                    }
                }
                70 => *closed = num.unwrap_or(0.0) as i64 & 1 == 1,
                43 => *width = num.unwrap_or(0.0),
                _ => {}
            },
            Geom::Ellipse {
                c,
                major,
                ratio,
                t0,
                t1,
            } => match code {
                10 => {
                    if let Some(q) = p {
                        *c = q
                    }
                }
                11 => {
                    if let Some(q) = p {
                        *major = q
                    }
                }
                40 => *ratio = num.unwrap_or(*ratio),
                41 => *t0 = num.unwrap_or(*t0),
                42 => *t1 = num.unwrap_or(*t1),
                _ => {}
            },
            Geom::Spline { degree, closed, .. } => match code {
                10 => ctrl.extend(p),
                11 => fit.extend(p),
                40 => knots.extend(num),
                71 => *degree = num.unwrap_or(3.0) as u32,
                70 => *closed = num.unwrap_or(0.0) as i64 & 1 == 1,
                _ => {}
            },
            Geom::Point { p: pp, z } => {
                if let (10, Some(q)) = (code, p) {
                    *pp = q;
                    *z = v.point().map(|t| t.2).unwrap_or(0.0);
                }
            }
            Geom::Text {
                p: pp,
                align_pt,
                height,
                rot,
                value,
                style,
                h,
                v: va,
                width_factor,
            } => match code {
                10 => {
                    if let Some(q) = p {
                        *pp = q
                    }
                }
                11 => *align_pt = p,
                40 => *height = num.unwrap_or(*height),
                1 => *value = st.unwrap_or("").to_string(),
                50 => *rot = num.unwrap_or(*rot),
                41 => *width_factor = num.unwrap_or(*width_factor),
                7 => *style = st.unwrap_or("Standard").to_string(),
                72 => {
                    *h = match num.unwrap_or(0.0) as i64 {
                        1 | 4 => HAlign::Center,
                        2 => HAlign::Right,
                        _ => HAlign::Left,
                    }
                }
                73 => {
                    *va = match num.unwrap_or(0.0) as i64 {
                        1 => VAlign::Bottom,
                        2 => VAlign::Middle,
                        3 => VAlign::Top,
                        _ => VAlign::Baseline,
                    }
                }
                _ => {}
            },
            Geom::MText {
                p: pp,
                height,
                width,
                rot,
                value,
                style,
                attach,
            } => match code {
                10 => {
                    if let Some(q) = p {
                        *pp = q
                    }
                }
                40 => *height = num.unwrap_or(*height),
                41 => *width = num.unwrap_or(*width),
                71 => *attach = num.unwrap_or(1.0) as u8,
                1 => *value = st.unwrap_or("").to_string(),
                7 => *style = st.unwrap_or("Standard").to_string(),
                50 => *rot = num.unwrap_or(*rot),
                _ => {}
            },
            Geom::Insert {
                name,
                p: pp,
                sx,
                sy,
                rot,
                ..
            } => match code {
                2 => *name = st.unwrap_or("").to_string(),
                10 => {
                    if let Some(q) = p {
                        *pp = q
                    }
                }
                41 => *sx = num.unwrap_or(*sx),
                42 => *sy = num.unwrap_or(*sy),
                50 => *rot = num.unwrap_or(*rot),
                _ => {}
            },
            Geom::Solid { pts } => {
                if let (10..=13, Some(q)) = (*code, p) {
                    pts[(*code - 10) as usize] = q;
                }
            }
            Geom::Dim {
                text,
                style,
                dim_pt,
                p1,
                p2,
                ..
            } => match code {
                1 => *text = st.unwrap_or("").to_string(),
                3 => *style = st.unwrap_or("ISO-25").to_string(),
                10 => {
                    if let Some(q) = p {
                        *dim_pt = q
                    }
                }
                13 => {
                    if let Some(q) = p {
                        *p1 = q
                    }
                }
                14 => {
                    if let Some(q) = p {
                        *p2 = q
                    }
                }
                _ => {}
            },
            Geom::Hatch { scale, angle, .. } => match code {
                41 => *scale = num.unwrap_or(*scale),
                52 => *angle = num.unwrap_or(*angle),
                _ => {}
            },
            Geom::AttDef {
                p: pp,
                height,
                rot,
                tag,
                prompt,
                value,
                style,
            } => match code {
                10 => {
                    if let Some(q) = p {
                        *pp = q
                    }
                }
                40 => *height = num.unwrap_or(*height),
                50 => *rot = num.unwrap_or(*rot),
                1 => *value = st.unwrap_or("").to_string(),
                2 => *tag = st.unwrap_or("").to_uppercase(),
                3 => *prompt = st.unwrap_or("").to_string(),
                7 => *style = st.unwrap_or("Standard").to_string(),
                _ => {}
            },
            Geom::Image {
                path,
                p: pp,
                w,
                h,
                rot,
            } => match code {
                10 => {
                    if let Some(q) = p {
                        *pp = q
                    }
                }
                1 => *path = st.unwrap_or("").to_string(),
                40 => *w = num.unwrap_or(*w),
                41 => *h = num.unwrap_or(*h),
                50 => *rot = num.unwrap_or(*rot),
                _ => {}
            },
            Geom::Leader { text, height, .. } => match code {
                304 => *text = st.unwrap_or("").to_string(),
                40 => *height = num.unwrap_or(*height),
                _ => {}
            },
            Geom::Viewport { .. }
            | Geom::Region { .. }
            | Geom::Surface { .. }
            | Geom::Solid3d { .. }
            | Geom::Table { .. }
            | Geom::Wipeout { .. } => {}
        }
    }
    if is_poly && seen10 {
        if let Geom::Polyline { verts, .. } = &mut e.geom {
            *verts = pverts;
        }
    }
    if is_spline {
        if let Geom::Spline {
            ctrl: c,
            fit: f,
            knots: k,
            ..
        } = &mut e.geom
        {
            if !ctrl.is_empty() {
                *c = ctrl;
                *k = knots;
            }
            if !fit.is_empty() {
                *f = fit;
            }
        }
    }
    if let Geom::Hatch {
        pattern,
        scale,
        angle,
        loops,
        solid,
        ..
    } = &e.geom
    {
        // ricalcola le linee del motivo dopo un cambio di scala o angolo
        let h = hatch::make_hatch(
            loops.clone(),
            if *solid { "SOLID" } else { pattern },
            *scale,
            *angle,
        );
        e.geom = h;
    }
    if let Geom::Insert { name, .. } = &e.geom {
        if !doc.blocks.contains_key(name) {
            return Err(format!("entmake: blocco \"{name}\" non definito"));
        }
    }
    if let Geom::Polyline { verts, .. } = &e.geom {
        if verts.len() < 2 {
            return Err("entmake: la polilinea ha bisogno di almeno due vertici".into());
        }
    }
    if doc.layer(&e.props.layer).is_none() && base.is_none() {
        // ENTMAKE crea il livello se manca, come AutoCAD
    }
    Ok(e)
}

/// Il valore di un gruppo nella lista di un oggetto (per i filtri di SSGET).
fn group_value<'a>(list: &'a DV, code: i64) -> Option<&'a DV> {
    list.items()
        .into_iter()
        .filter_map(|x| x.as_group())
        .find(|(c, _)| *c == code)
        .map(|(_, v)| v)
}

/// Filtro di SSGET: ogni gruppo deve corrispondere (stringhe con WCMATCH, senza maiuscole/minuscole).
pub fn filter_ok(list: &DV, filter: &DV) -> bool {
    for f in filter.items() {
        let Some((code, want)) = f.as_group() else {
            continue;
        };
        if code == -4 {
            continue;
        }
        let have = group_value(list, code);
        let ok = match (want, have) {
            (DV::Str(w), Some(DV::Str(h))) => {
                let (w, h) = (w.to_uppercase(), h.to_uppercase());
                // "LWPOLYLINE" risponde anche a "POLYLINE"
                gbcad_lisp::wcmatch(&h, &w)
                    || (code == 0 && h == "LWPOLYLINE" && gbcad_lisp::wcmatch("POLYLINE", &w))
            }
            (w, Some(h)) if w.num().is_some() && h.num().is_some() => {
                (w.num().unwrap() - h.num().unwrap()).abs() < 1e-9
            }
            (w, None) if code == 62 => w.num() == Some(256.0),
            (w, Some(h)) => w == h,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}
