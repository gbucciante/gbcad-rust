//! Quote (lineari, allineate, angolari, raggio, diametro) e stili di quota, generate come geometria
//! (linee, frecce, testo) come fanno i blocchi anonimi *D di AutoCAD.

use crate::entity::*;
use crate::geom::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    /// Freccia piena chiusa (_ClosedFilled, il predefinito)
    Closed,
    /// Tratto obliquo (_ArchTick / _Oblique)
    Tick,
    /// Punto pieno (_Dot)
    Dot,
    /// Freccia aperta (_Open)
    Open,
}

impl ArrowKind {
    pub fn label(&self) -> &'static str {
        match self {
            ArrowKind::Closed => "Chiusa piena",
            ArrowKind::Tick => "Obliqua (architettonica)",
            ArrowKind::Dot => "Punto",
            ArrowKind::Open => "Aperta",
        }
    }
    /// Nome del blocco freccia nel DXF ($DIMBLK); vuoto = chiusa piena.
    pub fn block_name(&self) -> &'static str {
        match self {
            ArrowKind::Closed => "",
            ArrowKind::Tick => "_ARCHTICK",
            ArrowKind::Dot => "_DOT",
            ArrowKind::Open => "_OPEN",
        }
    }
    pub fn from_block(name: &str) -> ArrowKind {
        match name.trim().to_ascii_uppercase().trim_start_matches('_') {
            "ARCHTICK" | "OBLIQUE" => ArrowKind::Tick,
            "DOT" | "DOTSMALL" | "DOTBLANK" => ArrowKind::Dot,
            "OPEN" | "OPEN30" | "OPEN90" => ArrowKind::Open,
            _ => ArrowKind::Closed,
        }
    }
    pub const ALL: [ArrowKind; 4] = [
        ArrowKind::Closed,
        ArrowKind::Tick,
        ArrowKind::Dot,
        ArrowKind::Open,
    ];
}

/// Stile di quota (le variabili DIMxxx principali).
#[derive(Clone, Debug, PartialEq)]
pub struct DimStyle {
    pub name: String,
    /// DIMTXT altezza del testo
    pub txt: f64,
    /// DIMASZ dimensione delle frecce
    pub asz: f64,
    /// DIMEXO distanza delle linee di estensione dall'origine
    pub exo: f64,
    /// DIMEXE prolungamento oltre la linea di quota
    pub exe: f64,
    /// DIMGAP distanza del testo dalla linea di quota
    pub gap: f64,
    /// DIMDEC decimali
    pub dec: usize,
    /// DIMSCALE scala globale
    pub scale: f64,
    /// DIMDSEP separatore decimale
    pub dsep: char,
    pub arrow: ArrowKind,
    /// DIMTXSTY stile di testo
    pub text_style: String,
    /// DIMPOST prefisso/suffisso, con <> al posto della misura
    pub post: String,
    /// DIMLFAC fattore delle misure lineari
    pub lfac: f64,
    /// DIMADEC decimali degli angoli
    pub adec: usize,
}

impl Default for DimStyle {
    fn default() -> Self {
        // come lo stile ISO-25 dei modelli metrici
        DimStyle {
            name: "ISO-25".into(),
            txt: 2.5,
            asz: 2.5,
            exo: 0.625,
            exe: 1.25,
            gap: 0.625,
            dec: 2,
            scale: 1.0,
            dsep: ',',
            arrow: ArrowKind::Closed,
            text_style: "Standard".into(),
            post: String::new(),
            lfac: 1.0,
            adec: 0,
        }
    }
}

impl DimStyle {
    pub fn standard() -> Self {
        DimStyle {
            name: "Standard".into(),
            txt: 2.5,
            asz: 2.5,
            exo: 0.625,
            exe: 1.25,
            gap: 0.625,
            dec: 2,
            scale: 1.0,
            dsep: ',',
            ..Default::default()
        }
    }
    pub fn fmt_len(&self, v: f64) -> String {
        let s = format!("{:.*}", self.dec, v * self.lfac);
        let s = if self.dsep == '.' {
            s
        } else {
            s.replace('.', &self.dsep.to_string())
        };
        if self.post.contains("<>") {
            self.post.replace("<>", &s)
        } else {
            format!("{s}{}", self.post)
        }
    }
    pub fn fmt_ang(&self, rad_v: f64) -> String {
        let s = format!("{:.*}", self.adec.min(8), deg(rad_v));
        let s = if self.dsep == '.' {
            s
        } else {
            s.replace('.', &self.dsep.to_string())
        };
        format!("{s}°")
    }
}

/// Direzione della linea di quota (solo lineari e allineate).
pub fn dim_dir(kind: DimKind, p1: P2, p2: P2) -> P2 {
    match kind {
        DimKind::Rotated(a) => P2::polar(1.0, a),
        _ => {
            let d = (p2 - p1).norm();
            if d.len() < EPS {
                P2::new(1.0, 0.0)
            } else {
                d
            }
        }
    }
}

/// Orientamento automatico di DIMLINEARE in base a dove si trova la linea di quota.
pub fn auto_linear_angle(p1: P2, p2: P2, at: P2) -> f64 {
    let (minx, maxx) = (p1.x.min(p2.x), p1.x.max(p2.x));
    let (miny, maxy) = (p1.y.min(p2.y), p1.y.max(p2.y));
    let inx = at.x >= minx && at.x <= maxx;
    let iny = at.y >= miny && at.y <= maxy;
    if inx && !iny {
        0.0
    } else if iny && !inx {
        FRAC_PI_2
    } else {
        let ox = (at.x - (minx + maxx) / 2.0).abs() - (maxx - minx) / 2.0;
        let oy = (at.y - (miny + maxy) / 2.0).abs() - (maxy - miny) / 2.0;
        if oy >= ox {
            0.0
        } else {
            FRAC_PI_2
        }
    }
}

/// Angolo misurato da una quota angolare (vertice, punti sui due lati, punto sull'arco).
pub fn angular_span(v: P2, p1: P2, p2: P2, at: P2) -> (f64, f64) {
    // si sceglie fra i quattro settori formati dalle due rette quello che contiene il punto dell'arco
    let a1 = v.angle_to(p1);
    let a2 = v.angle_to(p2);
    let aa = v.angle_to(at);
    let cands = [(a1, a2), (a2, a1 + PI), (a1 + PI, a2 + PI), (a2 + PI, a1)];
    for (s, e) in cands {
        if ang_in_arc(aa, s, e) {
            return (norm_ang(s), norm_ang(e));
        }
    }
    (norm_ang(a1), norm_ang(a2))
}

/// Il valore misurato, già formattato col suo stile.
pub fn measure_text(kind: DimKind, p1: P2, p2: P2, at: P2, st: &DimStyle) -> String {
    match kind {
        DimKind::Rotated(_) | DimKind::Aligned => st.fmt_len(dim_measure(kind, p1, p2)),
        DimKind::Radius => format!("R{}", st.fmt_len(p1.dist(p2))),
        DimKind::Diameter => format!("Ø{}", st.fmt_len(2.0 * p1.dist(p2))),
        DimKind::Angular(v) => {
            let (s, e) = angular_span(v, p1, p2, at);
            st.fmt_ang(sweep_ccw(s, e))
        }
    }
}

pub fn dim_measure(kind: DimKind, p1: P2, p2: P2) -> f64 {
    match kind {
        DimKind::Radius => p1.dist(p2),
        DimKind::Diameter => 2.0 * p1.dist(p2),
        DimKind::Angular(v) => sweep_ccw(v.angle_to(p1), v.angle_to(p2)),
        _ => ((p2 - p1).dot(dim_dir(kind, p1, p2))).abs(),
    }
}

pub fn fmt_len(v: f64, dec: usize) -> String {
    format!("{:.*}", dec, v).replace('.', ",")
}

fn arrow(out: &mut Vec<Geom>, tip: P2, back: P2, st: &DimStyle) {
    let asz = st.asz * st.scale;
    let base = tip + back * asz;
    match st.arrow {
        ArrowKind::Closed => {
            let w = back.perp() * (asz / 6.0);
            out.push(Geom::Solid {
                pts: [tip, tip, base + w, base - w],
            });
        }
        ArrowKind::Open => {
            let w = back.perp() * (asz / 4.0);
            out.push(Geom::Line {
                a: tip,
                b: base + w,
            });
            out.push(Geom::Line {
                a: tip,
                b: base - w,
            });
        }
        ArrowKind::Tick => {
            let d = (back + back.perp()).norm() * (asz * 0.5);
            out.push(Geom::Line {
                a: tip - d,
                b: tip + d,
            });
        }
        ArrowKind::Dot => {
            let r = asz / 4.0;
            out.push(Geom::Polyline {
                verts: vec![
                    Vertex {
                        p: tip + p2(-r / 2.0, 0.0),
                        bulge: 1.0,
                    },
                    Vertex {
                        p: tip + p2(r / 2.0, 0.0),
                        bulge: 1.0,
                    },
                ],
                closed: true,
                width: r,
            });
        }
    }
}

fn text_at(mid: P2, dir: P2, txt: &str, h: f64, st: &DimStyle, above: bool) -> (Geom, P2) {
    let mut rot = dir.angle();
    let mut up = dir.perp();
    if rot > FRAC_PI_2 + 1e-9 || rot <= -FRAC_PI_2 + 1e-9 {
        rot += PI;
        up = -up;
    }
    let p = if above {
        mid + up * (st.gap * st.scale)
    } else {
        mid
    };
    (
        Geom::Text {
            p,
            align_pt: Some(p),
            height: h,
            rot: norm_ang(rot),
            value: txt.to_string(),
            style: st.text_style.clone(),
            h: HAlign::Center,
            v: if above {
                VAlign::Bottom
            } else {
                VAlign::Middle
            },
            width_factor: 1.0,
        },
        up,
    )
}

/// Le parti della quota come entità semplici, con lo stile dato.
pub fn dim_geometry_with(g: &Geom, st: &DimStyle) -> Vec<Geom> {
    let Geom::Dim {
        kind,
        p1,
        p2,
        dim_pt,
        text,
        height,
        ..
    } = g
    else {
        return vec![];
    };
    let k = st.scale.max(1e-9);
    let h = if *height > 0.0 { *height } else { st.txt * k };
    let measured = measure_text(*kind, *p1, *p2, *dim_pt, st);
    let val = if text.is_empty() || text == "<>" {
        measured
    } else {
        text.replace("<>", &measured)
    };
    let mut out = Vec::new();
    let asz = st.asz * k;
    match *kind {
        DimKind::Rotated(_) | DimKind::Aligned => {
            let u = dim_dir(*kind, *p1, *p2);
            let d1 = *dim_pt + u * ((*p1 - *dim_pt).dot(u));
            let d2 = *dim_pt + u * ((*p2 - *dim_pt).dot(u));
            for (p, d) in [(*p1, d1), (*p2, d2)] {
                let v = d - p;
                let l = v.len();
                if l > st.exo * k {
                    let n = v / l;
                    out.push(Geom::Line {
                        a: p + n * (st.exo * k),
                        b: d + n * (st.exe * k),
                    });
                }
            }
            let dl = d1.dist(d2);
            let dir = if dl > EPS { (d2 - d1) / dl } else { u };
            let inside = dl > 2.2 * asz;
            if inside {
                out.push(Geom::Line { a: d1, b: d2 });
            } else {
                out.push(Geom::Line {
                    a: d1 - dir * (asz * 2.0),
                    b: d2 + dir * (asz * 2.0),
                });
            }
            for (tip, sgn) in [(d1, 1.0), (d2, -1.0)] {
                let back = dir * (if inside { sgn } else { -sgn });
                arrow(&mut out, tip, back, st);
            }
            out.push(text_at(d1.mid(d2), dir, &val, h, st, true).0);
        }
        DimKind::Radius | DimKind::Diameter => {
            let c = *p1;
            let r = c.dist(*p2);
            let dirv = (*dim_pt - c).norm();
            let dirv = if dirv.len() < EPS {
                (*p2 - c).norm()
            } else {
                dirv
            };
            let on = c + dirv * r;
            let outside = dim_pt.dist(c) > r;
            let start = if *kind == DimKind::Diameter {
                c - dirv * r
            } else if outside {
                on
            } else {
                c
            };
            let end = if outside { *dim_pt } else { on };
            out.push(Geom::Line { a: start, b: end });
            arrow(&mut out, on, if outside { dirv } else { -dirv }, st);
            if *kind == DimKind::Diameter {
                arrow(
                    &mut out,
                    c - dirv * r,
                    if outside { -dirv } else { dirv },
                    st,
                );
            }
            // centro (DIMCEN)
            let cm = asz * 0.5;
            out.push(Geom::Line {
                a: c - crate::geom::p2(cm, 0.0),
                b: c + crate::geom::p2(cm, 0.0),
            });
            out.push(Geom::Line {
                a: c - crate::geom::p2(0.0, cm),
                b: c + crate::geom::p2(0.0, cm),
            });
            let tpos = if outside { *dim_pt } else { c.mid(on) };
            out.push(text_at(tpos, dirv, &val, h, st, true).0);
        }
        DimKind::Angular(v) => {
            let (s, e) = angular_span(v, *p1, *p2, *dim_pt);
            let r = v.dist(*dim_pt).max(1e-9);
            out.push(Geom::Arc {
                c: v,
                r,
                a0: s,
                a1: e,
            });
            // linee di estensione dai lati fino all'arco
            for (ang, p) in [(s, *p1), (e, *p2)] {
                let dir = P2::polar(1.0, ang);
                let from = v + dir * (v.dist(p).min(r));
                let to = v + dir * (r + st.exe * k);
                if from.dist(to) > st.exo * k {
                    out.push(Geom::Line {
                        a: from + dir * (st.exo * k) * (if r > v.dist(p) { 1.0 } else { -1.0 }),
                        b: to,
                    });
                }
            }
            let ps = v + P2::polar(r, s);
            let pe = v + P2::polar(r, e);
            arrow(&mut out, ps, P2::polar(1.0, s).perp(), st);
            arrow(&mut out, pe, -P2::polar(1.0, e).perp(), st);
            let mid = s + sweep_ccw(s, e) / 2.0;
            let mp = v + P2::polar(r, mid);
            let tan = P2::polar(1.0, mid).perp();
            let (mut t, up) = text_at(mp, tan, &val, h, st, true);
            // il testo sta fuori dall'arco
            if up.dot(P2::polar(1.0, mid)) < 0.0 {
                if let Geom::Text { p, align_pt, .. } = &mut t {
                    *p = mp + P2::polar(1.0, mid) * (st.gap * k + h);
                    *align_pt = Some(*p);
                }
            }
            out.push(t);
            let _ = TAU;
        }
    }
    out
}

/// Con lo stile predefinito (quando non si ha il documento sotto mano).
pub fn dim_geometry(g: &Geom) -> Vec<Geom> {
    dim_geometry_with(g, &DimStyle::default())
}
