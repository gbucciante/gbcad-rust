//! Terreno e strade, come gli strumenti civili di GB-CAD (CadTools): superfici (reticolo, bordo,
//! quote, pendenze, sezioni, appoggio), quote degli oggetti (QUOTAZ, LIVELLA, quote dal testo,
//! frecce e tabella delle pendenze), griglia di coordinate, disegno da coordinate, progressive e
//! stazionamento, segni di scarpata, segnaletica (chevron, attraversamenti, piste ciclabili),
//! esportazioni in CSV e traiettorie di ingombro dei veicoli.

use gbcad_core::civil;
use gbcad_core::*;

use crate::civil::{label_height, nice_step, props_on, surface_of};
use crate::draw::fmt;
use crate::form::{form, Ans, Step};
use crate::State;

type Surf = (Vec<[f64; 3]>, Vec<[u32; 3]>);

fn is_surf(g: &Geom) -> bool {
    matches!(g, Geom::Surface { .. })
}
fn is_curve(g: &Geom) -> bool {
    matches!(
        g,
        Geom::Line { .. }
            | Geom::Polyline { .. }
            | Geom::Arc { .. }
            | Geom::Spline { .. }
            | Geom::Circle { .. }
            | Geom::Ellipse { .. }
    )
}
fn is_pl(g: &Geom) -> bool {
    matches!(g, Geom::Polyline { .. } | Geom::Line { .. })
}
fn is_ptlike(g: &Geom) -> bool {
    matches!(
        g,
        Geom::Point { .. } | Geom::Circle { .. } | Geom::Insert { .. }
    )
}
fn is_line(g: &Geom) -> bool {
    matches!(g, Geom::Line { .. })
}
fn any(_: &Geom) -> bool {
    true
}

/* ---------- geometria dei percorsi ---------- */

/// Il percorso di una curva come spezzata.
pub fn path(g: &Geom) -> Option<Vec<P2>> {
    let mut v: Vec<P2> = match g {
        Geom::Line { a, b } => vec![*a, *b],
        Geom::Polyline { verts, closed, .. } if verts.iter().all(|v| v.bulge == 0.0) => {
            let mut v: Vec<P2> = verts.iter().map(|v| v.p).collect();
            if *closed && !v.is_empty() {
                v.push(v[0]);
            }
            v
        }
        _ if is_curve(g) => tess::tessellate(g, 0.01).into_iter().flatten().collect(),
        _ => return None,
    };
    v.dedup_by(|a, b| a.approx_eq(*b, 1e-9));
    (v.len() >= 2).then_some(v)
}

pub fn plen(p: &[P2]) -> f64 {
    p.windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// Punto e direzione (radianti) alla progressiva `s`.
pub fn at(p: &[P2], s: f64) -> Option<(P2, f64)> {
    if p.len() < 2 {
        return None;
    }
    let mut acc = 0.0;
    for i in 1..p.len() {
        let (a, b) = (p[i - 1], p[i]);
        let d = a.dist(b);
        if d < 1e-12 {
            continue;
        }
        if s <= acc + d || i == p.len() - 1 {
            let t = ((s - acc) / d).clamp(0.0, 1.0);
            return Some((a.lerp(b, t), (b - a).angle()));
        }
        acc += d;
    }
    None
}

/// Punto alla progressiva `s` con uno scostamento (positivo a sinistra).
pub fn at_off(p: &[P2], s: f64, off: f64) -> Option<(P2, f64)> {
    let (q, a) = at(p, s)?;
    Some((q + P2::polar(off, a + std::f64::consts::FRAC_PI_2), a))
}

/// Una polilinea a segmenti dritti (gli archi diventano corde).
fn straight(g: &Geom) -> Option<(Vec<P2>, bool)> {
    match g {
        Geom::Polyline { verts, closed, .. } => {
            if verts.iter().all(|v| v.bulge == 0.0) {
                return Some((verts.iter().map(|v| v.p).collect(), *closed));
            }
            let mut v: Vec<P2> = tess::tessellate(g, 0.01).into_iter().flatten().collect();
            v.dedup_by(|a, b| a.approx_eq(*b, 1e-9));
            if *closed && v.len() > 2 && v[0].approx_eq(*v.last().unwrap(), 1e-9) {
                v.pop();
            }
            Some((v, *closed))
        }
        Geom::Line { a, b } => Some((vec![*a, *b], false)),
        _ => None,
    }
}

/* ---------- quote ---------- */

pub fn z_of(e: &Entity) -> f64 {
    match &e.geom {
        Geom::Point { z, .. } => *z,
        _ => e.props.z_at(0),
    }
}
fn set_z(e: &mut Entity, z: f64) {
    match &mut e.geom {
        Geom::Point { z: pz, .. } => *pz = z,
        _ => e.props.set_z(z),
    }
}
fn base_pt(g: &Geom) -> Option<P2> {
    match g {
        Geom::Point { p, .. }
        | Geom::Insert { p, .. }
        | Geom::Text { p, .. }
        | Geom::MText { p, .. } => Some(*p),
        Geom::Circle { c, .. } | Geom::Arc { c, .. } => Some(*c),
        Geom::Line { a, .. } => Some(*a),
        Geom::Polyline { verts, .. } => verts.first().map(|v| v.p),
        _ => None,
    }
}

/// Il triangolo sotto il punto: quota e i tre vertici.
fn tri_at(s: &Surf, p: P2) -> Option<(f64, [[f64; 3]; 3])> {
    let (pts, tris) = s;
    for t in tris {
        let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-18 {
            continue;
        }
        let l1 = ((b[1] - c[1]) * (p.x - c[0]) + (c[0] - b[0]) * (p.y - c[1])) / d;
        let l2 = ((c[1] - a[1]) * (p.x - c[0]) + (a[0] - c[0]) * (p.y - c[1])) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9 {
            return Some((l1 * a[2] + l2 * b[2] + l3 * c[2], [a, b, c]));
        }
    }
    None
}

/// Pendenza in percento e direzione di discesa (radianti) di un triangolo.
pub fn tri_slope(t: [[f64; 3]; 3]) -> (f64, f64) {
    let [a, b, c] = t;
    let (ux, uy, uz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let (vx, vy, vz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    if nz.abs() < 1e-18 {
        return (f64::INFINITY, 0.0);
    }
    let sg = nz.signum();
    (
        (nx * nx + ny * ny).sqrt() / nz.abs() * 100.0,
        (ny * sg).atan2(nx * sg),
    )
}

/* ---------- aiuti per aggiungere ---------- */

fn add_all(st: &mut State, layer: &str, aci: u8, gs: Vec<Geom>) -> Vec<EntityId> {
    if gs.is_empty() {
        return vec![];
    }
    let pr = props_on(st, layer, aci);
    gs.into_iter()
        .map(|g| st.doc.add_with(g, pr.clone()))
        .collect()
}

fn text_at(p: P2, h: f64, s: &str, rot: f64) -> Geom {
    let mut t = Geom::text(p, h, s);
    if let Geom::Text { rot: r, .. } = &mut t {
        *r = rot;
    }
    t
}
fn text_al(p: P2, h: f64, s: &str, rot: f64, ha: HAlign, va: VAlign) -> Geom {
    let mut t = text_at(p, h, s, rot);
    if let Geom::Text {
        h: a, v, align_pt, ..
    } = &mut t
    {
        *a = ha;
        *v = va;
        *align_pt = Some(p);
    }
    t
}

/// Triangolo pieno (freccia).
fn tri(a: P2, b: P2, c: P2) -> Geom {
    Geom::Solid { pts: [a, b, c, c] }
}

/// Altezza dei testi proporzionata al disegno.
fn auto_h(st: &State) -> f64 {
    let bb = st.doc.extents(st.doc.space);
    if bb.is_empty() {
        2.5
    } else {
        label_height(bb.width().max(bb.height()))
    }
}

fn num(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Righe e colonne di un testo incollato: righe separate da a capo o da |, colonne da ; o tabulazione
/// (o da virgole/spazi se non ce ne sono).
pub fn rows(text: &str) -> Vec<Vec<String>> {
    text.split(['\n', '|'])
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let cols: Vec<String> = if l.contains(';') || l.contains('\t') {
                l.split([';', '\t']).map(|c| c.trim().to_string()).collect()
            } else if l.contains(',')
                && !l.contains(' ')
                && l.matches(',').count() >= 1
                && !l.contains('.')
            {
                // "x,y" all'italiana con la virgola come separatore di colonna
                l.split(',').map(|c| c.trim().to_string()).collect()
            } else if l.contains(',') && l.contains('.') {
                l.split(',').map(|c| c.trim().to_string()).collect()
            } else {
                l.split_whitespace().map(|c| c.to_string()).collect()
            };
            cols
        })
        .collect()
}

fn surf_of(st: &State, a: &Ans) -> Option<Surf> {
    surface_of(st, a.id())
}

fn sel_ents(st: &State, ids: &[EntityId]) -> Vec<Entity> {
    ids.iter().filter_map(|i| st.doc.get(*i).cloned()).collect()
}

/* ---------- comandi ---------- */

pub fn make(name: &str) -> Option<Box<dyn crate::Command>> {
    use self::s_ as s;
    let surf = || Step::Pick("Selezionare la superficie:", is_surf);
    Some(match name {
        "surftri" => form("surftri", vec![surf()], |st, a| surf_mesh(st, a, false)),
        "surfbordo" => form("surfbordo", vec![surf()], |st, a| surf_mesh(st, a, true)),
        "surflist" => {
            form("surflist", vec![], |st, _| {
                let list: Vec<(String, usize, usize, f64, f64)> = st
                    .doc
                    .ents()
                    .iter()
                    .filter_map(|e| match &e.geom {
                        Geom::Surface { name, pts, tris } => {
                            let lo = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
                            let hi = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
                            Some((name.clone(), pts.len(), tris.len(), lo, hi))
                        }
                        _ => None,
                    })
                    .collect();
                if list.is_empty() {
                    st.msg("Nessuna superficie: creane una con SUPERFICIE, selezionando i punti quotati.");
                    return;
                }
                st.msg("  #  Nome                      Punti  Triangoli  Quote");
                for (i, (n, p, t, lo, hi)) in list.iter().enumerate() {
                    st.msg(format!(
                        "{:>3}  {:<24} {:>6}  {:>9}  {} … {}",
                        i + 1,
                        n,
                        p,
                        t,
                        fmt((lo * 100.0).round() / 100.0),
                        fmt((hi * 100.0).round() / 100.0)
                    ));
                }
            })
        }
        "surfquota" => form(
            "surfquota",
            vec![
                surf(),
                Step::Sel("Selezionare punti, cerchi o blocchi:", is_ptlike),
                Step::Kw(
                    s("Scrivere la quota accanto al punto?"),
                    vec![("S", "Sì"), ("N", "No")],
                    "S",
                ),
                Step::Lazy(|st, a| {
                    (a[2].text() == "S").then(|| Step::Num(s("Altezza del testo"), auto_h(st)))
                }),
            ],
            |st, a| {
                let Some(sf) = surf_of(st, &a[0]) else { return };
                st.checkpoint("Quote dalla superficie");
                let h = if a[2].text() == "S" {
                    a[3].num().max(1e-6)
                } else {
                    0.0
                };
                let (mut n, mut fuori, mut txt) = (0, 0, vec![]);
                for id in a[1].sel() {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    let Some(p) = base_pt(&e.geom) else { continue };
                    match tri_at(&sf, p) {
                        Some((z, _)) => {
                            set_z(e, z);
                            n += 1;
                            if h > 0.0 {
                                txt.push(text_at(
                                    p + p2(h * 0.4, h * 0.4),
                                    h,
                                    &format!("{z:.2}"),
                                    0.0,
                                ));
                            }
                        }
                        None => fuori += 1,
                    }
                }
                add_all(st, "QUOTE", 3, txt);
                st.msg(format!(
                    "Quote lette dalla superficie su {n} punti{}.",
                    if fuori > 0 {
                        format!(" — {fuori} fuori dalla superficie")
                    } else {
                        String::new()
                    }
                ));
            },
        ),
        "surfpend" => form(
            "surfpend",
            vec![
                surf(),
                Step::Sel("Selezionare i punti dove leggere la pendenza:", is_ptlike),
                Step::Lazy(|st, _| Some(Step::Num(s("Altezza del testo"), auto_h(st)))),
            ],
            |st, a| {
                let Some(sf) = surf_of(st, &a[0]) else { return };
                let h = a[2].num().max(1e-6);
                let len = h * 4.0;
                let mut out = vec![];
                let mut n = 0;
                for e in sel_ents(st, a[1].sel()) {
                    let Some(p) = base_pt(&e.geom) else { continue };
                    let Some((_, t)) = tri_at(&sf, p) else {
                        continue;
                    };
                    let (pend, dir) = tri_slope(t);
                    n += 1;
                    out.push(text_at(
                        p + p2(h * 0.4, h * 0.4),
                        h,
                        &if pend.is_finite() {
                            format!("{pend:.1}%")
                        } else {
                            "—".into()
                        },
                        0.0,
                    ));
                    if pend.is_finite() && pend > 1e-9 {
                        let u = P2::polar(1.0, dir);
                        let nn = u.perp();
                        let tip = p + u * len;
                        out.push(Geom::line(p, tip));
                        out.push(tri(
                            tip,
                            p + u * (len * 0.75) + nn * (len * 0.18),
                            p + u * (len * 0.75) - nn * (len * 0.18),
                        ));
                    }
                }
                st.checkpoint("Pendenza della superficie");
                add_all(st, "PENDENZE", 5, out);
                st.msg(format!(
                    "Pendenza letta in {n} punti (le frecce puntano in discesa)."
                ));
            },
        ),
        "surfsez" => form(
            "surfsez",
            vec![
                surf(),
                Step::Pick(
                    "Selezionare la linea o polilinea lungo cui tagliare:",
                    is_curve,
                ),
            ],
            |st, a| {
                let Some((pts, tris)) = surf_of(st, &a[0]) else {
                    return;
                };
                let Some(pth) = st.doc.get(a[1].id()).and_then(|e| path(&e.geom)) else {
                    return;
                };
                let prof = civil::profile(&pts, &tris, &pth);
                let on: Vec<(f64, f64)> = prof
                    .iter()
                    .filter_map(|(s, z)| z.map(|z| (*s, z)))
                    .collect();
                if on.len() < 2 {
                    st.msg("La linea non passa sulla superficie.");
                    return;
                }
                let verts: Vec<P2> = on
                    .iter()
                    .filter_map(|(s, _)| at(&pth, *s).map(|q| q.0))
                    .collect();
                st.checkpoint("Sezione dalla superficie");
                let mut pr = props_on(st, "SEZIONE", 1);
                pr.zs = on.iter().map(|x| x.1).collect();
                let id = st.doc.add_with(Geom::polyline(&verts, false), pr);
                st.sel = vec![id];
                st.msg(format!("Sezione: polilinea 3D di {} punti, lunga {}. Per disegnarne il profilo: PROFILO.", on.len(), fmt((on.last().unwrap().0 * 100.0).round() / 100.0)));
            },
        ),
        "surfdrap" => form(
            "surfdrap",
            vec![
                surf(),
                Step::Sel(
                    "Selezionare gli oggetti da appoggiare sulla superficie:",
                    any,
                ),
                Step::Num(s("Infittire le polilinee ogni (0 = no)"), 0.0),
            ],
            |st, a| {
                let Some(sf) = surf_of(st, &a[0]) else { return };
                let den = a[2].num().max(0.0);
                st.checkpoint("Appoggia sulla superficie");
                let (mut n, mut fuori) = (0, 0);
                for id in a[1].sel().to_vec() {
                    let Some(e) = st.doc.get(id).cloned() else {
                        continue;
                    };
                    let mut e2 = e.clone();
                    match &e.geom {
                        Geom::Polyline { .. } | Geom::Line { .. } => {
                            let Some((mut v, closed)) = straight(&e.geom) else {
                                continue;
                            };
                            if den > 0.0 {
                                v = densify(&v, closed, den);
                            }
                            let zs: Vec<f64> = v
                                .iter()
                                .map(|p| {
                                    tri_at(&sf, *p).map(|q| q.0).unwrap_or_else(|| {
                                        fuori += 1;
                                        0.0
                                    })
                                })
                                .collect();
                            if matches!(e.geom, Geom::Polyline { .. }) {
                                e2.geom = Geom::polyline(&v, closed);
                            }
                            e2.props.elev = 0.0;
                            e2.props.zs = zs;
                        }
                        g => {
                            let Some(p) = base_pt(g) else { continue };
                            match tri_at(&sf, p) {
                                Some((z, _)) => set_z(&mut e2, z),
                                None => {
                                    fuori += 1;
                                    continue;
                                }
                            }
                        }
                    }
                    if let Some(x) = st.doc.get_mut(id) {
                        *x = e2;
                        n += 1;
                    }
                }
                st.msg(format!(
                    "Appoggiati sulla superficie {n} oggetti{}.",
                    if fuori > 0 {
                        format!(" — {fuori} punti fuori")
                    } else {
                        String::new()
                    }
                ));
            },
        ),
        "zquota" => form(
            "zquota",
            vec![
                Step::Sel("Selezionare gli oggetti a cui dare una quota:", any),
                Step::Lazy(|st, a| {
                    Some(Step::Num(
                        s("Quota (elevazione)"),
                        a[0].sel()
                            .first()
                            .and_then(|i| st.doc.get(*i))
                            .map(z_of)
                            .unwrap_or(0.0),
                    ))
                }),
                Step::Kw(
                    s("La quota"),
                    vec![("S", "Sostituisci"), ("A", "Aggiungi")],
                    "S",
                ),
            ],
            |st, a| {
                let z = a[1].num();
                let add = a[2].text() == "A";
                st.checkpoint("Quota degli oggetti");
                let mut n = 0;
                for id in a[0].sel() {
                    if let Some(e) = st.doc.get_mut(*id) {
                        let z0 = z_of(e);
                        set_z(e, if add { z0 + z } else { z });
                        n += 1;
                    }
                }
                st.sel = a[0].sel().to_vec();
                st.msg(format!(
                    "Quota {} {n} oggetti: {}.",
                    if add { "sommata a" } else { "data a" },
                    fmt(z)
                ));
            },
        ),
        "zvert" => form(
            "zvert",
            vec![
                Step::Pick("Selezionare la polilinea:", is_pl),
                Step::Lazy(|st, a| {
                    let e = st.doc.get(a[0].id())?;
                    let (v, _) = straight(&e.geom)?;
                    let cur: Vec<String> = (0..v.len())
                        .map(|i| fmt((e.props.z_at(i) * 1000.0).round() / 1000.0))
                        .collect();
                    Some(Step::Text(
                        format!("Quote dei {} vertici, separate da ;", v.len()),
                        cur.join(";"),
                    ))
                }),
            ],
            |st, a| {
                let id = a[0].id();
                let Some(e) = st.doc.get(id).cloned() else {
                    return;
                };
                let Some((v, closed)) = straight(&e.geom) else {
                    return;
                };
                let mut zs: Vec<f64> = (0..v.len()).map(|i| e.props.z_at(i)).collect();
                for (i, t) in a[1]
                    .text()
                    .split([';', '|', '\t', ' '])
                    .filter(|t| !t.trim().is_empty())
                    .enumerate()
                {
                    if let (Some(z), true) = (num(t), i < zs.len()) {
                        zs[i] = z;
                    }
                }
                st.checkpoint("Quote dei vertici");
                let x = st.doc.get_mut(id).unwrap();
                if matches!(e.geom, Geom::Polyline { .. }) {
                    x.geom = Geom::polyline(&v, closed);
                }
                x.props.elev = 0.0;
                x.props.zs = zs.clone();
                let l = plen(&v);
                let dz = zs.last().unwrap() - zs[0];
                st.msg(format!(
                    "Quote aggiornate su {} vertici · dislivello {} · pendenza media {}%.",
                    zs.len(),
                    fmt((dz * 1000.0).round() / 1000.0),
                    fmt(if l > 0.0 {
                        (dz / l * 1000.0).round() / 10.0
                    } else {
                        0.0
                    })
                ));
            },
        ),
        "zliv" => form(
            "zliv",
            vec![
                Step::Sel("Selezionare le polilinee da livellare:", is_pl),
                Step::Kw(
                    s("Come"),
                    vec![
                        ("L", "Pendenzacostante"),
                        ("C", "Stessaquota"),
                        ("P", "Pendenzadata"),
                    ],
                    "L",
                ),
                Step::Lazy(|st, a| {
                    Some(Step::Num(
                        s("Quota iniziale"),
                        a[0].sel()
                            .first()
                            .and_then(|i| st.doc.get(*i))
                            .map(|e| e.props.z_at(0))
                            .unwrap_or(0.0),
                    ))
                }),
                Step::Lazy(|st, a| match a[1].text() {
                    "L" => Some(Step::Num(
                        s("Quota finale"),
                        a[0].sel()
                            .first()
                            .and_then(|i| st.doc.get(*i))
                            .map(|e| e.props.zs.last().copied().unwrap_or(e.props.elev))
                            .unwrap_or(0.0),
                    )),
                    "P" => Some(Step::Num(s("Pendenza in percento"), 1.0)),
                    _ => None,
                }),
            ],
            |st, a| {
                let (m, z0, v1) = (a[1].text().to_string(), a[2].num(), a[3].num());
                st.checkpoint("Livella");
                let mut n = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get(*id).cloned() else {
                        continue;
                    };
                    let Some((v, closed)) = straight(&e.geom) else {
                        continue;
                    };
                    let mut dd = vec![0.0];
                    for w in v.windows(2) {
                        dd.push(dd.last().unwrap() + w[0].dist(w[1]));
                    }
                    let tot = dd.last().copied().unwrap_or(0.0).max(1e-12);
                    let zs: Vec<f64> = dd
                        .iter()
                        .map(|d| match m.as_str() {
                            "C" => z0,
                            "P" => z0 + d * v1 / 100.0,
                            _ => z0 + (v1 - z0) * d / tot,
                        })
                        .collect();
                    let x = st.doc.get_mut(*id).unwrap();
                    if matches!(e.geom, Geom::Polyline { .. }) {
                        x.geom = Geom::polyline(&v, closed);
                    }
                    if m == "C" {
                        x.props.set_z(z0);
                    } else {
                        x.props.elev = 0.0;
                        x.props.zs = zs;
                    }
                    n += 1;
                }
                st.msg(format!("Livellate {n} polilinee."));
            },
        ),
        "ztxt" => form(
            "ztxt",
            vec![
                Step::Sel("Selezionare le curve di livello da quotare:", is_pl),
                Step::Lazy(|st, _| {
                    Some(Step::Num(
                        s("Distanza massima fra testo e polilinea"),
                        auto_h(st) * 4.0,
                    ))
                }),
            ],
            |st, a| {
                let dmax = a[1].num().max(1e-9);
                let texts: Vec<(P2, f64)> = st
                    .doc
                    .ents()
                    .iter()
                    .filter_map(|e| match &e.geom {
                        Geom::Text { p, value, .. } | Geom::MText { p, value, .. } => {
                            num(value).map(|z| (*p, z))
                        }
                        _ => None,
                    })
                    .collect();
                if texts.is_empty() {
                    st.msg("Nel disegno non ci sono testi con un numero.");
                    return;
                }
                st.checkpoint("Quote dal testo");
                let (mut n, mut persi) = (0, 0);
                for id in a[0].sel() {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    let Some(pth) = path(&e.geom) else { continue };
                    let mut best: Option<(f64, f64)> = None;
                    for (p, z) in &texts {
                        let d = pth
                            .windows(2)
                            .map(|w| seg_dist(*p, w[0], w[1]))
                            .fold(f64::INFINITY, f64::min);
                        if d <= dmax && best.is_none_or(|b| d < b.0) {
                            best = Some((d, *z));
                        }
                    }
                    match best {
                        Some((_, z)) => {
                            e.props.set_z(z);
                            n += 1;
                        }
                        None => persi += 1,
                    }
                }
                st.msg(format!(
                    "Quotate {n} polilinee dal testo più vicino{}.",
                    if persi > 0 {
                        format!(" — {persi} senza testo entro {}", fmt(dmax))
                    } else {
                        String::new()
                    }
                ));
            },
        ),
        "zann" => form(
            "zann",
            vec![
                Step::Sel("Selezionare gli oggetti di cui scrivere la quota:", any),
                Step::Lazy(|st, _| Some(Step::Num(s("Altezza del testo"), auto_h(st)))),
                Step::Kw(
                    s("Una quota per ogni vertice delle polilinee?"),
                    vec![("S", "Sì"), ("N", "No")],
                    "N",
                ),
            ],
            |st, a| {
                let h = a[1].num().max(1e-6);
                let ver = a[2].text() == "S";
                let mut out = vec![];
                for e in sel_ents(st, a[0].sel()) {
                    let off = p2(h * 0.4, h * 0.4);
                    if ver {
                        if let Some((v, _)) = straight(&e.geom) {
                            for (i, p) in v.iter().enumerate() {
                                out.push(text_at(
                                    *p + off,
                                    h,
                                    &format!("{:.2}", e.props.z_at(i)),
                                    0.0,
                                ));
                            }
                            continue;
                        }
                    }
                    if let Some(p) = base_pt(&e.geom) {
                        out.push(text_at(p + off, h, &format!("{:.2}", z_of(&e)), 0.0));
                    }
                }
                st.checkpoint("Annota quote");
                let n = add_all(st, "QUOTE", 3, out).len();
                st.msg(format!("Annotate {n} quote."));
            },
        ),
        "zfrec" => form(
            "zfrec",
            vec![
                Step::Sel("Selezionare le polilinee quotate:", is_pl),
                Step::Lazy(|st, _| Some(Step::Num(s("Ogni quanto"), auto_h(st) * 10.0))),
                Step::Lazy(|st, _| Some(Step::Num(s("Lunghezza della freccia"), auto_h(st) * 2.0))),
            ],
            |st, a| {
                let (passo, dim) = (a[1].num().max(1e-6), a[2].num().max(1e-6));
                let mut out = vec![];
                for e in sel_ents(st, a[0].sel()) {
                    let Some((v, _)) = straight(&e.geom) else {
                        continue;
                    };
                    if e.props.zs.len() < v.len() {
                        continue;
                    }
                    let l = plen(&v);
                    let mut s = passo / 2.0;
                    while s < l {
                        if let Some((p, ang)) = at(&v, s) {
                            let (z1, z2) = (
                                z_at_sta(&v, &e.props, (s - 0.01).max(0.0)),
                                z_at_sta(&v, &e.props, (s + 0.01).min(l)),
                            );
                            if (z2 - z1).abs() > 1e-12 {
                                let a = ang + if z2 < z1 { 0.0 } else { std::f64::consts::PI };
                                let u = P2::polar(1.0, a);
                                let nn = u.perp() * (dim * 0.35);
                                out.push(tri(
                                    p + u * dim,
                                    p - u * (dim * 0.2) + nn,
                                    p - u * (dim * 0.2) - nn,
                                ));
                            }
                        }
                        s += passo;
                    }
                }
                if out.is_empty() {
                    st.msg("Servono polilinee con le quote sui vertici (TABELLAQUOTE, LIVELLA, DRAPPEGGIA).");
                    return;
                }
                st.checkpoint("Frecce di pendenza");
                let n = add_all(st, "PENDENZE", 5, out).len();
                st.msg(format!("Frecce di pendenza: {n} (puntano in discesa)."));
            },
        ),
        "zpend" => {
            form(
                "zpend",
                vec![
                    Step::Pick("Selezionare la polilinea:", is_pl),
                    Step::Kw(
                        s("Esportare la tabella in CSV?"),
                        vec![("S", "Sì"), ("N", "No")],
                        "N",
                    ),
                ],
                |st, a| {
                    let Some(e) = st.doc.get(a[0].id()).cloned() else {
                        return;
                    };
                    let Some((v, _)) = straight(&e.geom) else {
                        return;
                    };
                    let mut rows = vec!["Tratto;Lunghezza;Progressiva;Quota iniziale;Quota finale;Dislivello;Pendenza %".to_string()];
                    st.msg("Tratto  Lunghezza  Progressiva  Quota in.  Quota fin.  Dislivello  Pendenza %");
                    let mut acc = 0.0;
                    for i in 1..v.len() {
                        let d = v[i - 1].dist(v[i]);
                        acc += d;
                        let (z0, z1) = (e.props.z_at(i - 1), e.props.z_at(i));
                        let pend = if d > 1e-12 {
                            (z1 - z0) / d * 100.0
                        } else {
                            0.0
                        };
                        let r = |x: f64| fmt((x * 1000.0).round() / 1000.0);
                        st.msg(format!(
                            "{:>6}  {:>9}  {:>11}  {:>9}  {:>10}  {:>10}  {:>10}",
                            i,
                            r(d),
                            r(acc),
                            r(z0),
                            r(z1),
                            r(z1 - z0),
                            fmt((pend * 100.0).round() / 100.0)
                        ));
                        rows.push(format!(
                            "{i};{};{};{};{};{};{}",
                            r(d),
                            r(acc),
                            r(z0),
                            r(z1),
                            r(z1 - z0),
                            fmt((pend * 100.0).round() / 100.0)
                        ));
                    }
                    let dz = e.props.z_at(v.len() - 1) - e.props.z_at(0);
                    st.msg(format!(
                        "Lunga {}, dislivello {}, pendenza media {}%.",
                        fmt((acc * 1000.0).round() / 1000.0),
                        fmt((dz * 1000.0).round() / 1000.0),
                        fmt(if acc > 0.0 {
                            (dz / acc * 10000.0).round() / 100.0
                        } else {
                            0.0
                        })
                    ));
                    if a[1].text() == "S" {
                        crate::tools::export(st, "pendenze.csv", rows.join("\n"));
                    }
                },
            )
        }
        "ctgrid" => form(
            "ctgrid",
            vec![
                Step::Lazy(|st, _| {
                    let bb = st.doc.extents(st.doc.space);
                    Some(Step::Num(
                        s("Passo della griglia"),
                        if bb.is_empty() {
                            100.0
                        } else {
                            nice_step(bb.width().max(bb.height()), 6.0)
                        },
                    ))
                }),
                Step::Lazy(|st, a| {
                    Some(Step::Num(
                        s("Altezza del testo"),
                        (a[0].num() / 25.0).max(auto_h(st) * 0.5),
                    ))
                }),
            ],
            |st, a| {
                let bb = st.doc.extents(st.doc.space);
                if bb.is_empty() {
                    st.msg("Disegno vuoto.");
                    return;
                }
                let (passo, h) = (a[0].num().max(1e-9), a[1].num().max(1e-9));
                if bb.width() / passo * (bb.height() / passo) > 20000.0 {
                    st.msg("Passo troppo piccolo per questo disegno.");
                    return;
                }
                let cro = h;
                let gap = cro * 2.0;
                let (x0, y0) = (
                    (bb.min.x / passo).ceil() * passo,
                    (bb.min.y / passo).ceil() * passo,
                );
                let mut out = vec![];
                let mut x = x0;
                while x <= bb.max.x + 1e-9 {
                    let mut y = y0;
                    while y <= bb.max.y + 1e-9 {
                        out.push(Geom::line(p2(x - cro, y), p2(x + cro, y)));
                        out.push(Geom::line(p2(x, y - cro), p2(x, y + cro)));
                        y += passo;
                    }
                    out.push(text_al(
                        p2(x, bb.max.y + gap),
                        h,
                        &format!("X={}", fmt(x)),
                        0.0,
                        HAlign::Center,
                        VAlign::Bottom,
                    ));
                    x += passo;
                }
                let mut y = y0;
                while y <= bb.max.y + 1e-9 {
                    out.push(text_al(
                        p2(bb.min.x - gap, y),
                        h,
                        &format!("Y={}", fmt(y)),
                        std::f64::consts::FRAC_PI_2,
                        HAlign::Center,
                        VAlign::Bottom,
                    ));
                    y += passo;
                }
                st.checkpoint("Griglia di coordinate");
                let n = add_all(st, "GRIGLIA", 8, out).len();
                st.msg(format!(
                    "Griglia di coordinate: {n} oggetti, passo {}.",
                    fmt(passo)
                ));
            },
        ),
        "ctcoord" => form(
            "ctcoord",
            vec![
                Step::Kw(
                    s("Che cosa disegnare"),
                    vec![
                        ("P", "Polilinea"),
                        ("L", "Linee"),
                        ("C", "Cerchi"),
                        ("U", "Punti"),
                        ("T", "Testi"),
                        ("B", "Blocchi"),
                    ],
                    "P",
                ),
                Step::Lazy(|st, a| {
                    (a[0].text() == "B")
                        .then(|| Step::Text(s("Blocco da inserire"), st.vars.insert_name.clone()))
                }),
                Step::Text(
                    s("Righe di coordinate separate da | (Invio = leggi da un file)"),
                    String::new(),
                ),
            ],
            |st, a| {
                let t = a[2].text().to_string();
                if t.is_empty() {
                    st.msg("Scegli il file di testo o CSV con le coordinate.");
                    st.text_target = Some((
                        "ctcoord",
                        vec![a[0].text().to_string(), a[1].text().to_string()],
                    ));
                    st.file_request = Some(crate::FileRequest::TextFile);
                    return;
                }
                draw_coords(st, a[0].text(), a[1].text(), &t);
            },
        ),
        "ctstablk" | "ctstatxt" => form(
            if name == "ctstablk" {
                "ctstablk"
            } else {
                "ctstatxt"
            },
            vec![
                Step::Pick("Selezionare la polilinea che fa da asse:", is_curve),
                Step::Kw(
                    s("Che cosa"),
                    vec![("B", "Blocchi"), ("T", "Testi")],
                    if name == "ctstablk" { "B" } else { "T" },
                ),
                Step::Lazy(|st, a| {
                    (a[1].text() == "B")
                        .then(|| Step::Text(s("Blocco"), st.vars.insert_name.clone()))
                }),
                Step::Lazy(|_, a| {
                    Some(Step::Text(
                        if a[1].text() == "B" {
                            s("Righe «progressiva;scostamento;rotazione;scala» separate da | (Invio = da file)")
                        } else {
                            s("Righe «progressiva;scostamento;testo;altezza» separate da | (Invio = da file)")
                        },
                        String::new(),
                    ))
                }),
            ],
            |st, a| {
                let t = a[3].text().to_string();
                let args = vec![
                    a[0].id().to_string(),
                    a[1].text().to_string(),
                    a[2].text().to_string(),
                ];
                if t.is_empty() {
                    st.msg("Scegli il file di testo o CSV con le progressive.");
                    st.text_target = Some(("ctstation", args));
                    st.file_request = Some(crate::FileRequest::TextFile);
                    return;
                }
                station_items(st, &args, &t);
            },
        ),
        "ctstaz" => form(
            "ctstaz",
            vec![
                Step::Pick("Selezionare la polilinea da picchettare:", is_curve),
                Step::Lazy(|st, a| {
                    let l = st
                        .doc
                        .get(a[0].id())
                        .and_then(|e| path(&e.geom))
                        .map(|p| plen(&p))
                        .unwrap_or(100.0);
                    Some(Step::Num(
                        format!(
                            "Ogni quanto (la polilinea è lunga {})",
                            fmt((l * 100.0).round() / 100.0)
                        ),
                        nice_step(l, 10.0),
                    ))
                }),
                Step::Num(s("Progressiva iniziale"), 0.0),
                Step::Lazy(|st, _| Some(Step::Num(s("Altezza del testo"), auto_h(st)))),
                Step::Text(s("Prefisso (per esempio «km »)"), String::new()),
            ],
            |st, a| {
                let Some(pth) = st.doc.get(a[0].id()).and_then(|e| path(&e.geom)) else {
                    return;
                };
                let (passo, s0, h) = (a[1].num().max(1e-9), a[2].num(), a[3].num().max(1e-9));
                let pre = a[4].text().to_string();
                let l = plen(&pth);
                if l / passo > 10000.0 {
                    st.msg("Passo troppo piccolo.");
                    return;
                }
                let tr = h * 1.5;
                let mut out = vec![];
                let mut s = 0.0;
                while s <= l + 1e-9 {
                    if let (Some(a1), Some(b1), Some(e)) = (
                        at_off(&pth, s, tr / 2.0),
                        at_off(&pth, s, -tr / 2.0),
                        at_off(&pth, s, tr / 2.0 + h * 0.4),
                    ) {
                        out.push(Geom::line(a1.0, b1.0));
                        out.push(text_at(
                            e.0,
                            h,
                            &format!("{pre}{}", fmt(((s + s0) * 1000.0).round() / 1000.0)),
                            e.1,
                        ));
                    }
                    s += passo;
                }
                st.checkpoint("Stazionamento");
                let n = add_all(st, "STAZIONI", 2, out).len() / 2;
                st.msg(format!(
                    "Stazionamento ogni {}: {n} progressive.",
                    fmt(passo)
                ));
            },
        ),
        "ctannpt" => form(
            "ctannpt",
            vec![
                Step::Sel("Selezionare punti, cerchi o blocchi:", is_ptlike),
                Step::Kw(
                    s("Come scriverle"),
                    vec![("XY", "XY"), ("X", "X"), ("Y", "Y"), ("NE", "NE")],
                    "XY",
                ),
                Step::Lazy(|st, _| Some(Step::Num(s("Altezza del testo"), auto_h(st)))),
                Step::Num(s("Decimali"), 2.0),
            ],
            |st, a| {
                let h = a[2].num().max(1e-9);
                let dec = a[3].num().clamp(0.0, 6.0) as usize;
                let mut out = vec![];
                let ents = sel_ents(st, a[0].sel());
                for e in &ents {
                    let Some(p) = base_pt(&e.geom) else { continue };
                    let (x, y) = (format!("{:.*}", dec, p.x), format!("{:.*}", dec, p.y));
                    let lines = match a[1].text() {
                        "X" => vec![format!("X={x}")],
                        "Y" => vec![format!("Y={y}")],
                        "NE" => vec![format!("N={y}"), format!("E={x}")],
                        _ => vec![format!("X={x}"), format!("Y={y}")],
                    };
                    for (i, l) in lines.iter().enumerate() {
                        out.push(text_at(p + p2(h, h - i as f64 * h * 1.4), h, l, 0.0));
                    }
                }
                st.checkpoint("Annota coordinate");
                add_all(st, "QUOTE_PUNTI", 3, out);
                st.msg(format!("Annotate le coordinate di {} oggetti.", ents.len()));
            },
        ),
        "ctdedup" => form(
            "ctdedup",
            vec![
                Step::Sel("Selezionare le polilinee:", |g| {
                    matches!(g, Geom::Polyline { .. })
                }),
                Step::Num(s("Tolleranza"), 1e-6),
            ],
            |st, a| {
                let tol = a[1].num().max(0.0);
                st.checkpoint("Togli i vertici doppi");
                let mut tot = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    if let Geom::Polyline { verts, closed, .. } = &mut e.geom {
                        let n0 = verts.len();
                        let mut keep: Vec<usize> = vec![];
                        for i in 0..verts.len() {
                            if keep
                                .last()
                                .is_some_and(|&j| verts[j].p.dist(verts[i].p) <= tol)
                            {
                                continue;
                            }
                            keep.push(i);
                        }
                        if *closed
                            && keep.len() > 2
                            && verts[*keep.last().unwrap()].p.dist(verts[keep[0]].p) <= tol
                        {
                            keep.pop();
                        }
                        let zs = &e.props.zs;
                        let nz: Vec<f64> = if zs.len() == n0 {
                            keep.iter().map(|&i| zs[i]).collect()
                        } else {
                            zs.clone()
                        };
                        *verts = keep.iter().map(|&i| verts[i].clone()).collect();
                        e.props.zs = nz;
                        tot += n0 - verts.len();
                    }
                }
                st.msg(format!("Tolti {tot} vertici doppi."));
            },
        ),
        "ctchev" => form(
            "ctchev",
            vec![
                Step::Pick("Selezionare l'asse della zona neutra:", is_curve),
                Step::Num(s("Passo fra una punta e l'altra"), 3.0),
                Step::Num(s("Lunghezza della punta"), 2.0),
                Step::Num(s("Larghezza"), 3.0),
            ],
            |st, a| {
                let Some(pth) = st.doc.get(a[0].id()).and_then(|e| path(&e.geom)) else {
                    return;
                };
                let (passo, lung, larg) = (a[1].num().max(1e-6), a[2].num(), a[3].num());
                let l = plen(&pth);
                let mut out = vec![];
                let mut s = passo;
                while s < l - 1e-9 {
                    if let Some((p, ang)) = at(&pth, s) {
                        let u = P2::polar(1.0, ang);
                        let n = u.perp() * (larg / 2.0);
                        out.push(Geom::polyline(&[p + n, p + u * lung, p - n], false));
                    }
                    s += passo;
                }
                st.checkpoint("Chevron");
                let n = add_all(st, "SEGNALETICA", 7, out).len();
                st.msg(format!("Chevron: {n} punte."));
            },
        ),
        "ctzebra" => form(
            "ctzebra",
            vec![
                Step::Pick(
                    "Selezionare la linea di bordo dell'attraversamento:",
                    is_line,
                ),
                Step::Num(s("Larghezza dell'attraversamento"), 4.0),
                Step::Num(s("Larghezza della striscia"), 0.5),
                Step::Num(s("Spazio fra le strisce"), 0.5),
            ],
            |st, a| {
                let Some(Geom::Line { a: p0, b: p1 }) =
                    st.doc.get(a[0].id()).map(|e| e.geom.clone())
                else {
                    return;
                };
                let (larg, sl, vu) = (a[1].num(), a[2].num().max(1e-6), a[3].num().max(0.0));
                let d = p0.dist(p1);
                let u = (p1 - p0).norm();
                let n = u.perp() * larg;
                let mut out = vec![];
                let mut s = 0.0;
                while s + sl <= d + 1e-9 {
                    let (q0, q1) = (p0 + u * s, p0 + u * (s + sl));
                    out.push(Geom::polyline(&[q0, q1, q1 + n, q0 + n], true));
                    s += sl + vu;
                }
                st.checkpoint("Attraversamento pedonale");
                let n = add_all(st, "SEGNALETICA", 7, out).len();
                st.msg(format!("Attraversamento pedonale: {n} strisce (verso sinistra guardando dal primo al secondo punto)."));
            },
        ),
        "ctbike" => form(
            "ctbike",
            vec![
                Step::Pick("Selezionare l'asse della pista:", is_curve),
                Step::Num(s("Larghezza della pista"), 2.5),
                Step::Num(s("Lunghezza del tratto"), 1.0),
                Step::Num(s("Spazio fra i tratti"), 1.0),
            ],
            |st, a| {
                let Some(pth) = st.doc.get(a[0].id()).and_then(|e| path(&e.geom)) else {
                    return;
                };
                let (larg, tr, vu) = (a[1].num(), a[2].num().max(1e-6), a[3].num().max(0.0));
                let l = plen(&pth);
                let mut out = vec![];
                for lato in [larg / 2.0, -larg / 2.0] {
                    let mut s = 0.0;
                    while s < l - 1e-9 {
                        if let (Some(p), Some(q)) =
                            (at_off(&pth, s, lato), at_off(&pth, (s + tr).min(l), lato))
                        {
                            out.push(Geom::line(p.0, q.0));
                        }
                        s += tr + vu;
                    }
                }
                st.checkpoint("Pista ciclabile");
                let n = add_all(st, "SEGNALETICA", 7, out).len();
                st.msg(format!("Pista ciclabile: {n} tratti."));
            },
        ),
        "scarpata" => form(
            "scarpata",
            vec![
                Step::Pick(
                    "Selezionare la linea di testa (quella da cui partono le tacche):",
                    is_curve,
                ),
                Step::Pick(
                    "Selezionare la linea di piede (dove le tacche si fermano):",
                    is_curve,
                ),
                Step::Kw(
                    s("Impostazioni"),
                    vec![
                        ("S", "Scarpata"),
                        ("Z", "Zebre"),
                        ("P", "Precedenza"),
                        ("G", "Galloni"),
                        ("A", "Postiauto"),
                    ],
                    "S",
                ),
                Step::Lazy(|_, a| {
                    Some(Step::Num(
                        s("Intervallo fra le tacche"),
                        preset(a[2].text()).0,
                    ))
                }),
            ],
            |st, a| {
                let (Some(t), Some(b)) = (
                    st.doc.get(a[0].id()).map(|e| e.geom.clone()),
                    st.doc.get(a[1].id()).map(|e| e.geom.clone()),
                ) else {
                    return;
                };
                if a[0].id() == a[1].id() {
                    st.msg("Servono due linee diverse.");
                    return;
                }
                let (Some(tp), Some(bp)) = (path(&t), path(&b)) else {
                    return;
                };
                let (_, minor, ang, w0, w1, libero, lay) = preset(a[2].text());
                let chiusa = matches!(b, Geom::Circle { .. } | Geom::Polyline { closed: true, .. });
                let out = slope_marks(&tp, &bp, a[3].num(), minor, ang, w0, w1, libero, chiusa);
                if out.is_empty() {
                    st.msg("Nessuna tacca: le tacche partono dalla linea di testa e devono incontrare quella di piede.");
                    return;
                }
                st.checkpoint("Segni di scarpata");
                let n = add_all(st, lay, 3, out).len();
                st.msg(format!("Segni di scarpata: {n} tacche."));
            },
        ),
        "csvtxt" => form("csvtxt", vec![], |st, _| csv_export(st, "testi")),
        "csvpt" => form("csvpt", vec![], |st, _| csv_export(st, "punti")),
        "csvpl" => form("csvpl", vec![], |st, _| csv_export(st, "polilinee")),
        "csvha" => form("csvha", vec![], |st, _| csv_export(st, "tratteggi")),
        "csvblk" => form("csvblk", vec![], |st, _| csv_export(st, "blocchi")),
        "veh" => form(
            "veh",
            vec![
                Step::Pick(
                    "Selezionare il percorso (polilinea, linea, arco o spline):",
                    is_curve,
                ),
                Step::Lazy(|st, _| {
                    let _ = st;
                    Some(Step::Text(
                        format!(
                            "Veicolo: numero da 1 a {} o parte del nome (? = elenco)",
                            VEH_LIB.len()
                        ),
                        "P Personbil".into(),
                    ))
                }),
                Step::Num(String::from("Passo di calcolo (unità del disegno)"), 0.25),
                Step::Num(
                    String::from("Una sagoma del veicolo ogni (0 = nessuna)"),
                    10.0,
                ),
                Step::Kw(
                    String::from("Percorrere il tracciato"),
                    vec![("A", "Avanti"), ("I", "Indietro")],
                    "A",
                ),
            ],
            |st, a| {
                let q = a[1].text().trim().to_string();
                if q == "?" {
                    for (i, v) in VEH_LIB.iter().enumerate() {
                        st.msg(format!(
                            "{:>3}  {} — {} ({} unità, sterzo {}°)",
                            i + 1,
                            v.0,
                            v.1,
                            v.4.len(),
                            v.2
                        ));
                    }
                    st.msg("Ridai TRAIETTORIA e scrivi il numero del veicolo.");
                    return;
                }
                let k = q
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=VEH_LIB.len()).contains(n))
                    .map(|n| n - 1)
                    .or_else(|| {
                        let l = q.to_lowercase();
                        VEH_LIB.iter().position(|v| {
                            v.0.to_lowercase().contains(&l) || v.1.to_lowercase().contains(&l)
                        })
                    });
                let Some(k) = k else {
                    st.msg(format!("Veicolo «{q}» non trovato: scrivi ? per l'elenco."));
                    return;
                };
                let Some(g) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else {
                    return;
                };
                let Some(mut pth) = path(&g) else { return };
                if a[4].text() == "I" {
                    pth.reverse();
                }
                swept_path(st, k, &pth, a[2].num().max(0.01), a[3].num().max(0.0));
            },
        ),
        _ => return None,
    })
}

fn z_at_sta(v: &[P2], pr: &Props, s: f64) -> f64 {
    let mut acc = 0.0;
    for i in 1..v.len() {
        let d = v[i - 1].dist(v[i]);
        if s <= acc + d || i == v.len() - 1 {
            let t = if d > 1e-12 {
                ((s - acc) / d).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return pr.z_at(i - 1) + (pr.z_at(i) - pr.z_at(i - 1)) * t;
        }
        acc += d;
    }
    pr.z_at(0)
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 > 1e-24 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.dist(a + ab * t)
}

fn densify(v: &[P2], closed: bool, step: f64) -> Vec<P2> {
    let mut out = vec![];
    let n = v.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let (a, b) = (v[i], v[(i + 1) % n]);
        let k = (a.dist(b) / step).ceil().max(1.0) as usize;
        for j in 0..k {
            out.push(a.lerp(b, j as f64 / k as f64));
        }
    }
    if !closed {
        if let Some(l) = v.last() {
            out.push(*l);
        }
    }
    out
}

/// I lati di bordo concatenati in catene di indici.
fn chain_edges(edges: &[(u32, u32)]) -> Vec<Vec<u32>> {
    use std::collections::HashMap;
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in edges {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    let mut used = std::collections::HashSet::new();
    let mut out = vec![];
    for &(a, b) in edges {
        if used.contains(&(a.min(b), a.max(b))) {
            continue;
        }
        let mut c = vec![a, b];
        used.insert((a.min(b), a.max(b)));
        loop {
            let last = *c.last().unwrap();
            let next = adj.get(&last).and_then(|v| {
                v.iter()
                    .find(|&&n| !used.contains(&(last.min(n), last.max(n))))
                    .copied()
            });
            match next {
                Some(n) => {
                    used.insert((last.min(n), last.max(n)));
                    c.push(n);
                    if n == c[0] {
                        break;
                    }
                }
                None => break,
            }
        }
        out.push(c);
    }
    out
}

/// Impostazioni pronte dei segni di scarpata: (passo, corta %, angolo, larghezza inizio, fine,
/// intervallo libero, livello).
fn preset(k: &str) -> (f64, f64, f64, f64, f64, bool, &'static str) {
    match k {
        "Z" => (0.5, 100.0, 0.0, 0.5, 0.5, true, "SEGNALETICA"),
        "P" => (0.5, 100.0, 0.0, 0.5, 0.0, true, "SEGNALETICA"),
        "G" => (2.0, 100.0, 45.0, 0.3, 0.3, false, "SEGNALETICA"),
        "A" => (2.5, 100.0, 0.0, 0.0, 0.0, false, "SEGNALETICA"),
        _ => (5.0, 50.0, 0.0, 0.0, 0.0, false, "SCARPATE"),
    }
}

/// Dove il raggio da p in direzione d incontra la spezzata q (la distanza più corta).
fn ray_hit(p: P2, d: P2, q: &[P2], closed: bool) -> Option<f64> {
    let n = q.len() - 1 + usize::from(closed);
    let mut best: Option<f64> = None;
    for i in 0..n {
        let (a, b) = (q[i], q[(i + 1) % q.len()]);
        let e = b - a;
        let det = e.x * d.y - d.x * e.y;
        if det.abs() < 1e-12 {
            continue;
        }
        let w = a - p;
        let t = (e.x * w.y - w.x * e.y) / det;
        let u = (d.x * w.y - d.y * w.x) / det;
        if t < 1e-9 || !(-1e-9..=1.0 + 1e-9).contains(&u) {
            continue;
        }
        if best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
pub fn slope_marks(
    t: &[P2],
    b: &[P2],
    passo: f64,
    minor: f64,
    ang: f64,
    w0: f64,
    w1: f64,
    libero: bool,
    chiusa: bool,
) -> Vec<Geom> {
    let l = plen(t);
    let step = if libero { passo + w0.max(w1) } else { passo };
    if !(step > 1e-9) || l < 1e-9 {
        return vec![];
    }
    let rot = ang.to_radians();
    let mut st = vec![];
    let mut s = 0.0;
    while s <= l + 1e-9 && st.len() < 20000 {
        if let Some(q) = at(t, s.min(l)) {
            st.push(q);
        }
        s += step;
    }
    let vers = |a: f64, lato: f64| P2::polar(1.0, a + lato * std::f64::consts::FRAC_PI_2 + rot);
    let prova = |lato: f64| {
        let (mut k, mut som) = (0, 0.0);
        for (p, a) in &st {
            if let Some(h) = ray_hit(*p, vers(*a, lato), b, chiusa) {
                k += 1;
                som += h;
            }
        }
        (k, som)
    };
    let (pa, pc) = (prova(1.0), prova(-1.0));
    let lato = if pa.0 > pc.0 || (pa.0 == pc.0 && pa.1 <= pc.1) {
        1.0
    } else {
        -1.0
    };
    let mut out = vec![];
    for (i, (p, a)) in st.iter().enumerate() {
        let d = vers(*a, lato);
        let Some(h) = ray_hit(*p, d, b, chiusa) else {
            continue;
        };
        let len = if i % 2 == 1 { h * minor / 100.0 } else { h };
        if len < 1e-9 {
            continue;
        }
        let q = *p + d * len;
        let (h0, h1) = (w0 / 2.0, w1 / 2.0);
        if h0 <= 1e-12 && h1 <= 1e-12 {
            out.push(Geom::line(*p, q));
        } else {
            let m = d.perp();
            let mut v = vec![];
            if h0 > 1e-12 {
                v.push(*p + m * h0);
                v.push(*p - m * h0);
            } else {
                v.push(*p);
            }
            if h1 > 1e-12 {
                v.push(q - m * h1);
                v.push(q + m * h1);
            } else {
                v.push(q);
            }
            out.push(Geom::polyline(&v, true));
        }
    }
    out
}

/* ---------- disegno da coordinate e progressive ---------- */

/// Il testo di un file per il comando che l'ha chiesto (DACOORDINATE, STAZIONEBLOCCO/TESTO).
pub fn text_file_done(st: &mut State, text: &str) {
    let Some((cmd, args)) = st.text_target.take() else {
        return;
    };
    let joined: String = text.lines().collect::<Vec<_>>().join("\n");
    match cmd {
        "ctcoord" => draw_coords(st, &args[0], &args[1], &joined),
        "ctstation" => station_items(st, &args, &joined),
        _ => {}
    }
}

pub fn draw_coords(st: &mut State, kind: &str, block: &str, text: &str) {
    let r = rows(text);
    if r.is_empty() {
        st.msg("Nessuna riga valida.");
        return;
    }
    let nn = |c: &Vec<String>, i: usize| c.get(i).and_then(|x| num(x));
    let cur_layer = st.doc.current_layer.clone();
    let mut items: Vec<(String, Geom)> = vec![];
    let h0 = auto_h(st);
    match kind {
        "L" => {
            for c in &r {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                    (nn(c, 0), nn(c, 1), nn(c, 2), nn(c, 3))
                {
                    items.push((cur_layer.clone(), Geom::line(p2(x1, y1), p2(x2, y2))));
                }
            }
        }
        "P" => {
            // EOL interrompe la polilinea, LAYER=nome cambia livello
            let mut cur: Vec<P2> = vec![];
            let mut lay = cur_layer.clone();
            let close = |cur: &mut Vec<P2>, lay: &str, items: &mut Vec<(String, Geom)>| {
                if cur.len() >= 2 {
                    items.push((lay.to_string(), Geom::polyline(cur, false)));
                }
                cur.clear();
            };
            for c in &r {
                let t = c.join(" ").to_uppercase();
                let t = t.trim_matches(['<', '>']).trim().to_string();
                if t == "EOL" {
                    close(&mut cur, &lay, &mut items);
                    continue;
                }
                if let Some(n) = t.strip_prefix("LAYER") {
                    if let Some(n) = n.trim().strip_prefix('=') {
                        close(&mut cur, &lay, &mut items);
                        lay = c
                            .join(" ")
                            .split_once('=')
                            .map(|x| x.1.trim().trim_end_matches('>').to_string())
                            .unwrap_or(n.trim().to_string());
                        continue;
                    }
                }
                if let (Some(x), Some(y)) = (nn(c, 0), nn(c, 1)) {
                    cur.push(p2(x, y));
                }
            }
            close(&mut cur, &lay, &mut items);
        }
        _ => {
            for c in &r {
                let (Some(x), Some(y)) = (nn(c, 0), nn(c, 1)) else {
                    continue;
                };
                let p = p2(x, y);
                let g = match kind {
                    "C" => Geom::Circle {
                        c: p,
                        r: nn(c, 3).or(nn(c, 2)).unwrap_or(1.0).abs().max(1e-9),
                    },
                    "U" => Geom::Point {
                        p,
                        z: nn(c, 2).unwrap_or(0.0),
                    },
                    "T" => {
                        let s: String = c
                            .iter()
                            .skip(2)
                            .filter(|q| num(q).is_none())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let s = if s.is_empty() {
                            c.get(2).cloned().unwrap_or_default()
                        } else {
                            s
                        };
                        Geom::text(p, nn(c, 3).unwrap_or(h0), &s)
                    }
                    _ => {
                        if !st.doc.blocks.contains_key(block) {
                            st.msg(format!("Blocco «{block}» non trovato."));
                            return;
                        }
                        let sc = nn(c, 3).unwrap_or(1.0);
                        Geom::Insert {
                            name: block.to_string(),
                            p,
                            sx: sc,
                            sy: sc,
                            rot: nn(c, 2).unwrap_or(0.0).to_radians(),
                            attrs: vec![],
                            dynv: None,
                        }
                    }
                };
                items.push((cur_layer.clone(), g));
            }
        }
    }
    if items.is_empty() {
        st.msg("Nessuna riga con coordinate valide.");
        return;
    }
    st.checkpoint("Disegna da coordinate");
    let n = items.len();
    for (lay, g) in items {
        let mut pr = st.doc.current_props();
        st.doc.ensure_layer(&lay);
        pr.layer = lay;
        st.doc.add_with(g, pr);
    }
    st.view_request = Some(crate::ViewRequest::Extents);
    st.msg(format!(
        "Disegnati {n} oggetti da {} righe di coordinate.",
        r.len()
    ));
}

fn station_items(st: &mut State, args: &[String], text: &str) {
    let id: EntityId = args[0].parse().unwrap_or(0);
    let Some(pth) = st.doc.get(id).and_then(|e| path(&e.geom)) else {
        st.msg("Asse non trovato.");
        return;
    };
    let blk = args[1] == "B";
    if blk && !st.doc.blocks.contains_key(&args[2]) {
        st.msg(format!("Blocco «{}» non trovato.", args[2]));
        return;
    }
    let h0 = auto_h(st);
    let mut out = vec![];
    for c in rows(text) {
        let Some(s) = c.first().and_then(|x| num(x)) else {
            continue;
        };
        let off = c.get(1).and_then(|x| num(x)).unwrap_or(0.0);
        let Some((p, ang)) = at_off(&pth, s, off) else {
            continue;
        };
        if blk {
            let rot = ang + c.get(2).and_then(|x| num(x)).unwrap_or(0.0).to_radians();
            let sc = c.get(3).and_then(|x| num(x)).unwrap_or(1.0);
            out.push(Geom::Insert {
                name: args[2].clone(),
                p,
                sx: sc,
                sy: sc,
                rot,
                attrs: vec![],
                dynv: None,
            });
        } else {
            let t = c.get(2).cloned().unwrap_or_default();
            out.push(text_at(
                p,
                c.get(3).and_then(|x| num(x)).unwrap_or(h0),
                &t,
                ang,
            ));
        }
    }
    if out.is_empty() {
        st.msg("Nessuna riga valida (progressiva;scostamento;…).");
        return;
    }
    st.checkpoint("Elementi su progressiva");
    let n = out.len();
    for g in out {
        st.add(g);
    }
    st.msg(format!(
        "Inseriti {n} {} lungo l'asse.",
        if blk { "blocchi" } else { "testi" }
    ));
}

/* ---------- CSV ---------- */

fn csv_export(st: &mut State, kind: &str) {
    let q = |s: &str| {
        if s.contains([';', '"', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let mut rows: Vec<String> = vec![];
    let ents = st.doc.ents().clone();
    match kind {
        "testi" => {
            rows.push("Tipo;Testo;X;Y;Altezza;Rotazione;Livello".into());
            for e in &ents {
                match &e.geom {
                    Geom::Text {
                        p,
                        height,
                        rot,
                        value,
                        ..
                    } => rows.push(format!(
                        "Testo;{};{};{};{};{};{}",
                        q(value),
                        p.x,
                        p.y,
                        height,
                        rot.to_degrees(),
                        q(&e.props.layer)
                    )),
                    Geom::MText {
                        p,
                        height,
                        rot,
                        value,
                        ..
                    } => rows.push(format!(
                        "Paragrafo;{};{};{};{};{};{}",
                        q(&value.replace('\n', " ⏎ ")),
                        p.x,
                        p.y,
                        height,
                        rot.to_degrees(),
                        q(&e.props.layer)
                    )),
                    _ => {}
                }
            }
        }
        "punti" => {
            rows.push("Tipo;X;Y;Z;Raggio;Livello".into());
            for e in &ents {
                match &e.geom {
                    Geom::Point { p, z } => rows.push(format!(
                        "Punto;{};{};{};;{}",
                        p.x,
                        p.y,
                        z,
                        q(&e.props.layer)
                    )),
                    Geom::Circle { c, r } => rows.push(format!(
                        "Cerchio;{};{};{};{};{}",
                        c.x,
                        c.y,
                        e.props.elev,
                        r,
                        q(&e.props.layer)
                    )),
                    _ => {}
                }
            }
        }
        "polilinee" => {
            rows.push("Oggetto;Vertice;X;Y;Z;Lunghezza;Area;Livello".into());
            let mut k = 0;
            for e in &ents {
                let Some((v, closed)) = straight(&e.geom) else {
                    continue;
                };
                k += 1;
                let l = match &e.geom {
                    Geom::Polyline { .. } => tess::tessellate(&e.geom, 0.001)
                        .iter()
                        .map(|p| plen(p))
                        .sum::<f64>(),
                    _ => plen(&v),
                };
                let area = if closed {
                    (v.iter()
                        .zip(v.iter().cycle().skip(1))
                        .map(|(a, b)| a.cross(*b))
                        .sum::<f64>()
                        / 2.0)
                        .abs()
                } else {
                    0.0
                };
                for (i, p) in v.iter().enumerate() {
                    let (ls, as_) = if i == 0 {
                        (
                            format!("{}", (l * 1000.0).round() / 1000.0),
                            if closed {
                                format!("{}", (area * 1000.0).round() / 1000.0)
                            } else {
                                String::new()
                            },
                        )
                    } else {
                        (String::new(), String::new())
                    };
                    rows.push(format!(
                        "{k};{};{};{};{};{ls};{as_};{}",
                        i + 1,
                        p.x,
                        p.y,
                        e.props.z_at(i),
                        q(&e.props.layer)
                    ));
                }
            }
        }
        "tratteggi" => {
            rows.push("Motivo;Area;Perimetro;Livello".into());
            for e in &ents {
                if let Geom::Hatch { loops, pattern, .. } = &e.geom {
                    let polys = gbcad_core::hatch::loop_polys(loops, 0.001);
                    let (mut a, mut p) = (0.0, 0.0);
                    for l in &polys {
                        let n = l.len();
                        a += (0..n)
                            .map(|i| l[i].cross(l[(i + 1) % n]))
                            .sum::<f64>()
                            .abs()
                            / 2.0;
                        p += (0..n).map(|i| l[i].dist(l[(i + 1) % n])).sum::<f64>();
                    }
                    rows.push(format!(
                        "{};{};{};{}",
                        q(pattern),
                        (a * 1000.0).round() / 1000.0,
                        (p * 1000.0).round() / 1000.0,
                        q(&e.props.layer)
                    ));
                }
            }
        }
        _ => {
            let mut tags: Vec<String> = vec![];
            for e in &ents {
                if let Geom::Insert { name, .. } = &e.geom {
                    if let Some(b) = st.doc.blocks.get(name) {
                        for x in &b.entities {
                            if let Geom::AttDef { tag, .. } = &x.geom {
                                if !tags.contains(tag) {
                                    tags.push(tag.clone());
                                }
                            }
                        }
                    }
                }
            }
            rows.push(format!(
                "Blocco;X;Y;Scala X;Scala Y;Rotazione;Livello{}",
                tags.iter()
                    .map(|t| format!(";{}", q(t)))
                    .collect::<String>()
            ));
            for e in &ents {
                if let Geom::Insert {
                    name,
                    p,
                    sx,
                    sy,
                    rot,
                    attrs,
                    ..
                } = &e.geom
                {
                    let av: String = tags
                        .iter()
                        .map(|t| {
                            format!(
                                ";{}",
                                q(&attrs
                                    .iter()
                                    .find(|a| a.0.eq_ignore_ascii_case(t))
                                    .map(|a| a.1.clone())
                                    .unwrap_or_default())
                            )
                        })
                        .collect();
                    rows.push(format!(
                        "{};{};{};{};{};{};{}{av}",
                        q(name),
                        p.x,
                        p.y,
                        sx,
                        sy,
                        rot.to_degrees(),
                        q(&e.props.layer)
                    ));
                }
            }
        }
    }
    if rows.len() < 2 {
        st.msg("Niente da esportare.");
        return;
    }
    st.msg(format!(
        "{} righe di {kind} pronte per il CSV.",
        rows.len() - 1
    ));
    crate::tools::export(st, &format!("{kind}.csv"), rows.join("\n"));
}

/* ---------- traiettorie di ingombro ---------- */

/// Libreria dei veicoli: (nome, descrizione, sterzo massimo °, snodo massimo °, unità).
/// Ogni unità: [larghezza, carreggiata, sbalzo anteriore, passo, sbalzo posteriore, gancio].
#[allow(clippy::type_complexity)]
pub const VEH_LIB: &[(&str, &str, f64, f64, &[[f64; 6]])] = &[
    (
        "SWEDEN P Personbil (4,9m)",
        "Autovettura",
        42.5,
        70.0,
        &[[1.8, 1.8, 0.8, 2.8, 1.3, 0.0]],
    ),
    (
        "SWEDEN LBm Minibuss (7m)",
        "Minibus",
        42.5,
        70.0,
        &[[2.2, 2.2, 1.4, 3.8, 1.8, 0.0]],
    ),
    (
        "SWEDEN LBn Tung lastbil, Buss (12m)",
        "Autocarro pesante o autobus",
        42.5,
        70.0,
        &[[2.6, 2.6, 2.6, 6.0, 3.4, 0.0]],
    ),
    (
        "SWEDEN Los Oljebil, Sopbil (9,4m)",
        "Autobotte o compattatore",
        42.5,
        70.0,
        &[[2.6, 2.6, 1.4, 5.35, 2.65, 0.0]],
    ),
    (
        "SWEDEN Lu Utryckningsfordon (10m)",
        "Mezzo di soccorso",
        40.0,
        70.0,
        &[[2.6, 2.6, 2.5, 5.0, 2.5, 0.0]],
    ),
    (
        "SWEDEN Ldrift Driftfordon (10,95m)",
        "Mezzo di servizio",
        40.0,
        70.0,
        &[[2.6, 2.6, 3.2, 6.75, 1.0, 0.0]],
    ),
    (
        "SWEDEN Bb Boggibuss (15m)",
        "Autobus a tre assi",
        42.5,
        70.0,
        &[[2.6, 2.6, 2.6, 7.55, 4.85, 0.0]],
    ),
    (
        "SWEDEN Bf Förlängs buss (13m)",
        "Autobus lungo",
        42.5,
        70.0,
        &[[2.6, 2.6, 2.8, 6.5, 3.7, 0.0]],
    ),
    (
        "SWEDEN BL, Ledbuss (18m)",
        "Autobus snodato",
        40.0,
        50.0,
        &[
            [2.6, 2.6, 2.8, 5.1, 2.2, 2.2],
            [2.6, 2.6, 0.61, 5.0, 2.9, 0.0],
        ],
    ),
    (
        "SWEDEN Lps (16m)",
        "Autoarticolato corto",
        40.0,
        70.0,
        &[
            [2.6, 2.6, 1.4, 3.65, 2.05, 0.0],
            [2.6, 2.6, 0.91, 9.3, 1.65, 0.0],
        ],
    ),
    (
        "SWEDEN Lspec (19m)",
        "Autoarticolato",
        40.0,
        70.0,
        &[
            [2.55, 2.6, 1.4, 3.65, 1.0, 0.0],
            [2.55, 2.6, 0.91, 11.45, 2.5, 0.0],
        ],
    ),
    (
        "SWEDEN Ls (24m)",
        "Autotreno",
        40.0,
        70.0,
        &[
            [2.6, 2.6, 1.4, 5.55, 2.65, 2.65],
            [0.0, 0.0, 0.0, 3.0, 0.0, 0.0],
            [2.6, 2.6, 0.91, 9.3, 2.1, 3.0],
        ],
    ),
    (
        "SWEDEN Lmod (25,25m)",
        "Autotreno modulare",
        40.0,
        70.0,
        &[
            [2.6, 2.6, 1.4, 5.6, 3.15, 3.15],
            [0.0, 0.0, 0.0, 3.1, 0.0, 0.0],
            [2.6, 2.6, 0.91, 7.8, 4.2, 3.1],
        ],
    ),
    (
        "SWEDEN Ts Traktor med släp (9,2m)",
        "Trattore con rimorchio agricolo",
        40.0,
        70.0,
        &[
            [2.2, 2.2, 0.7, 2.1, 0.4, 0.4],
            [0.0, 0.0, 0.0, 2.3, 0.0, 0.0],
            [2.2, 2.2, 1.0, 3.0, 0.7, 2.3],
        ],
    ),
    (
        "AASHTO P",
        "Autovettura (USA)",
        31.6,
        70.0,
        &[[2.13, 2.13, 0.91, 3.35, 1.53, 0.0]],
    ),
    (
        "AASHTO P-T",
        "Auto con rimorchio",
        21.5,
        70.0,
        &[
            [2.13, 2.13, 0.91, 3.35, 1.52, 1.52],
            [2.13, 2.13, 0.82, 5.39, 3.66, 0.0],
        ],
    ),
    (
        "AASHTO BUS-40",
        "Autobus 12 m (USA)",
        39.3,
        70.0,
        &[[2.44, 2.44, 1.83, 7.88, 2.48, 0.0]],
    ),
    (
        "AASHTO BUS-45",
        "Autobus 13,7 m (USA)",
        44.3,
        70.0,
        &[[2.44, 2.44, 1.83, 8.69, 3.2, 0.0]],
    ),
    (
        "AASHTO A-BUSM",
        "Autobus snodato (USA)",
        38.3,
        50.0,
        &[
            [2.44, 2.44, 2.62, 6.71, 1.5, 1.89],
            [2.44, 2.44, 0.61, 4.02, 3.05, 0.0],
        ],
    ),
    (
        "AASHTO WB-40",
        "Autoarticolato 12 m",
        20.3,
        70.0,
        &[
            [2.55, 2.6, 0.91, 3.81, 1.0, 0.0],
            [2.55, 2.6, 0.91, 7.7, 1.45, 0.0],
        ],
    ),
    (
        "AASHTO WB-50",
        "Autoarticolato 15 m",
        17.7,
        70.0,
        &[
            [2.55, 2.6, 0.91, 3.81, 1.0, 0.0],
            [2.55, 2.6, 0.91, 10.82, 1.22, 0.0],
        ],
    ),
    (
        "AASHTO WB-62",
        "Autoarticolato 19 m",
        28.4,
        70.0,
        &[
            [2.55, 2.6, 1.22, 5.94, 1.0, 0.0],
            [2.55, 2.6, 0.91, 12.34, 1.38, 0.0],
        ],
    ),
    (
        "AASHTO WB-65",
        "Autoarticolato 20 m",
        28.4,
        70.0,
        &[
            [2.55, 2.6, 1.22, 5.94, 1.0, 0.0],
            [2.55, 2.6, 0.91, 13.26, 1.98, 0.0],
        ],
    ),
    (
        "AASHTO WB-67",
        "Autoarticolato 20,8 m",
        28.4,
        70.0,
        &[
            [2.55, 2.6, 1.22, 5.94, 1.0, 0.0],
            [2.55, 2.6, 0.91, 13.87, 1.37, 0.0],
        ],
    ),
    (
        "AASHTO WB-67D",
        "Autotreno doppio",
        15.6,
        70.0,
        &[
            [2.44, 2.5, 0.71, 3.35, 1.0, 0.0],
            [2.44, 2.5, 0.76, 7.01, 0.91, 0.91],
            [0.0, 0.0, 0.0, 2.13, 0.0, 2.13],
            [2.44, 2.5, 0.76, 7.01, 0.92, 0.0],
        ],
    ),
    (
        "AASHTO WB-100T",
        "Autotreno triplo",
        15.6,
        70.0,
        &[
            [2.44, 2.5, 0.71, 3.35, 1.0, -0.15],
            [2.44, 2.5, 0.91, 7.01, 0.91, 0.91],
            [0.0, 0.0, 0.0, 2.13, 0.0, 0.0],
            [2.44, 2.5, 0.91, 7.01, 0.91, 0.0],
            [0.0, 0.0, 0.0, 2.13, 0.0, 0.0],
            [2.44, 2.5, 0.91, 7.01, 0.91, 0.0],
        ],
    ),
    (
        "DRAWBAR, FTA 98 (UK)",
        "Autocarro con rimorchio (UK)",
        37.9,
        70.0,
        &[
            [2.55, 2.55, 1.36, 5.49, 1.44, 1.88],
            [2.55, 2.55, 2.19, 6.1, 3.91, 0.0],
        ],
    ),
    (
        "LZV (25,25m)",
        "Veicolo lungo 25,25 m",
        25.1,
        70.0,
        &[
            [2.3, 2.5, 1.45, 5.4, 2.14, 0.74],
            [2.3, 2.5, 2.81, 6.17, 3.56, 1.76],
            [2.3, 2.5, 2.81, 6.17, 3.56, 0.0],
        ],
    ),
    (
        "Euro Combi type A (25,25m)",
        "Euro Combi 25,25 m",
        25.1,
        70.0,
        &[
            [2.3, 2.5, 1.45, 5.4, 2.14, 0.74],
            [2.3, 2.5, 2.81, 6.17, 3.56, 1.76],
            [2.3, 2.5, 2.81, 6.17, 3.56, 0.0],
        ],
    ),
    (
        "Tandem Trailer (25m)",
        "Autotreno 25 m",
        20.6,
        70.0,
        &[
            [2.3, 2.5, 1.0, 4.0, 1.0, -0.4],
            [2.3, 2.5, 0.9, 8.1, 1.0, 0.0],
            [2.3, 2.5, 0.2, 9.4, 2.9, 0.0],
        ],
    ),
];

/// Ricampiona la spezzata a passo costante.
fn resample(p: &[P2], ds: f64) -> Vec<P2> {
    let mut out = vec![p[0]];
    let mut rest = ds;
    for &b in &p[1..] {
        let mut a = *out.last().unwrap();
        let mut d = a.dist(b);
        while d >= rest && out.len() < 20000 {
            let q = a.lerp(b, rest / d);
            out.push(q);
            a = q;
            d = a.dist(b);
            rest = ds;
        }
        rest -= d;
    }
    let last = *p.last().unwrap();
    if last.dist(*out.last().unwrap()) > ds * 0.2 {
        out.push(last);
    }
    out
}

pub struct SweptResult {
    pub left: Vec<P2>,
    pub right: Vec<P2>,
    pub bodies: Vec<Vec<[P2; 4]>>,
    pub wheels: Vec<(Vec<P2>, Vec<P2>)>,
    pub axles: Vec<Vec<P2>>,
    pub max_steer: f64,
    pub max_art: f64,
    pub n_steer: usize,
    pub n_art: usize,
}

/// Simulazione a bicicletta con inseguimento a trattrice: l'asse anteriore segue il percorso,
/// il posteriore insegue, ogni rimorchio insegue il gancio di quello davanti.
pub fn simulate(k: usize, pts: &[P2]) -> Option<SweptResult> {
    let (_, _, steer, art, units) = VEH_LIB[k];
    let u: Vec<[f64; 6]> = units.to_vec();
    if u.is_empty() || u[0][3] <= 0.0 || pts.len() < 2 {
        return None;
    }
    let u0 = (pts[1] - pts[0]).norm();
    let mut a: Vec<P2> = vec![];
    let mut h: Vec<P2> = vec![P2::ZERO; u.len()];
    for kk in 0..u.len() {
        if kk == 0 {
            a.push(pts[0] - u0 * u[0][3]);
        } else {
            let hh = a[kk - 1] - u0 * u[kk - 1][5];
            a.push(hh - u0 * u[kk][3]);
        }
    }
    let n = u.len();
    let mut res = SweptResult {
        left: vec![],
        right: vec![],
        bodies: vec![],
        wheels: vec![(vec![], vec![]); n],
        axles: vec![vec![]; n],
        max_steer: 0.0,
        max_art: 0.0,
        n_steer: 0,
        n_art: 0,
    };
    for i in 0..pts.len() {
        let f = pts[i];
        let v = f - a[0];
        let l = v.len().max(1e-9);
        a[0] = f - v * (u[0][3] / l);
        let mut dirs = vec![(f - a[0]) * (1.0 / u[0][3])];
        if i > 0 {
            let pv = f - pts[i - 1];
            let d0 = dirs[0];
            let ang = pv.cross(d0).atan2(pv.dot(d0)).abs().to_degrees();
            res.max_steer = res.max_steer.max(ang);
            if ang > steer + 0.5 {
                res.n_steer += 1;
            }
        }
        for kk in 1..n {
            let (pu, pa) = (dirs[kk - 1], a[kk - 1]);
            let hh = pa - pu * u[kk - 1][5];
            let w = hh - a[kk];
            let l = w.len().max(1e-9);
            a[kk] = hh - w * (u[kk][3] / l);
            let uk = (hh - a[kk]) * (1.0 / u[kk][3].max(1e-9));
            let ang = pu.cross(uk).atan2(pu.dot(uk)).abs().to_degrees();
            res.max_art = res.max_art.max(ang);
            if ang > art + 0.5 {
                res.n_art += 1;
            }
            h[kk] = hh;
            dirs.push(uk);
        }
        let mut bodies = vec![];
        let (mut bl, mut br, mut dl, mut dr) = (None, None, f64::NEG_INFINITY, f64::INFINITY);
        let nn0 = dirs[0].perp();
        for kk in 0..n {
            let (uu, q) = (dirs[kk], u[kk]);
            let nn = uu.perp();
            res.axles[kk].push(a[kk]);
            if q[0] <= 0.0 {
                continue;
            }
            let fr = if kk == 0 {
                a[kk] + uu * (q[3] + q[2])
            } else {
                h[kk] + uu * q[2]
            };
            let rr = a[kk] - uu * q[4];
            let hw = q[0] / 2.0;
            let b = [fr + nn * hw, fr - nn * hw, rr - nn * hw, rr + nn * hw];
            for p in b {
                let d = (p - f).dot(nn0);
                if d > dl {
                    dl = d;
                    bl = Some(p);
                }
                if d < dr {
                    dr = d;
                    br = Some(p);
                }
            }
            bodies.push(b);
            let hr = q[1] / 2.0;
            res.wheels[kk].0.push(a[kk] + nn * hr);
            res.wheels[kk].1.push(a[kk] - nn * hr);
        }
        if let (Some(l), Some(r)) = (bl, br) {
            res.left.push(l);
            res.right.push(r);
        }
        res.bodies.push(bodies);
    }
    res.max_steer = (res.max_steer * 10.0).round() / 10.0;
    res.max_art = (res.max_art * 10.0).round() / 10.0;
    Some(res)
}

fn swept_path(st: &mut State, k: usize, pth: &[P2], ds: f64, ogni: f64) {
    let pts = resample(pth, ds);
    if pts.len() < 3 {
        st.msg("Percorso troppo corto per il passo di calcolo.");
        return;
    }
    let Some(r) = simulate(k, &pts) else {
        st.msg("Veicolo non valido.");
        return;
    };
    let (name, _, steer, art, units) = VEH_LIB[k];
    let mut out = vec![
        Geom::polyline(&r.left, false),
        Geom::polyline(&r.right, false),
    ];
    for (a, b) in &r.wheels {
        if a.len() > 1 {
            out.push(Geom::polyline(a, false));
            out.push(Geom::polyline(b, false));
        }
    }
    if ogni > 0.0 {
        let step = ((ogni / ds).round() as usize).max(1);
        let mut idx: Vec<usize> = (0..r.bodies.len()).step_by(step).collect();
        if idx.last() != Some(&(r.bodies.len() - 1)) {
            idx.push(r.bodies.len() - 1);
        }
        for i in idx {
            for b in &r.bodies[i] {
                out.push(Geom::polyline(b, true));
            }
        }
    }
    st.checkpoint("Traiettoria di ingombro");
    let n = add_all(st, "TRAIETTORIA", 30, out).len();
    let mut avv = vec![];
    if r.n_steer > 0 {
        avv.push(format!(
            "lo sterzo richiesto supera i {steer}° del veicolo in {} punti (massimo {}°)",
            r.n_steer, r.max_steer
        ));
    }
    if r.n_art > 0 {
        avv.push(format!(
            "lo snodo supera i {art}° in {} punti (massimo {}°)",
            r.n_art, r.max_art
        ));
    }
    st.msg(format!(
        "Traiettoria di «{name}»: {n} oggetti sul livello TRAIETTORIA ({} passi){}",
        pts.len(),
        if avv.is_empty() {
            format!(
                "; sterzo massimo {}°{}.",
                r.max_steer,
                if units.len() > 1 {
                    format!(", snodo massimo {}°", r.max_art)
                } else {
                    String::new()
                }
            )
        } else {
            format!(
                " — attenzione: {}. Allarga la curva o prova un veicolo più corto.",
                avv.join("; ")
            )
        }
    ));
}

fn s_(t: &str) -> String {
    t.to_string()
}

/// SURFTRI / SURFBORDO: lati dei triangoli, o il solo bordo, della superficie scelta.
fn surf_mesh(st: &mut State, a: &[Ans], bordo: bool) {
    let Some((pts, tris)) = surf_of(st, &a[0]) else {
        return;
    };
    st.checkpoint(if bordo {
        "Bordo della superficie"
    } else {
        "Reticolo della superficie"
    });
    let xy = |i: u32| p2(pts[i as usize][0], pts[i as usize][1]);
    if bordo {
        let chains = chain_edges(&civil::border_edges(&tris));
        let n = chains.len();
        let gs = chains
            .into_iter()
            .map(|c| {
                let closed = c.len() > 2 && c.first() == c.last();
                let mut v: Vec<P2> = c.iter().map(|i| xy(*i)).collect();
                if closed {
                    v.pop();
                }
                Geom::polyline(&v, closed)
            })
            .collect();
        add_all(st, "BORDO", 6, gs);
        st.msg(format!("Bordo della superficie: {n} polilinee."));
    } else {
        let gs: Vec<Geom> = civil::edges(&tris)
            .into_iter()
            .map(|(i, j)| Geom::line(xy(i), xy(j)))
            .collect();
        let n = add_all(st, "TRIANGOLI", 8, gs).len();
        st.msg(format!("Reticolo della superficie: {n} lati."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traiettoria_in_rettilineo_e_in_curva() {
        let pth: Vec<P2> = (0..=100).map(|i| p2(i as f64, 0.0)).collect();
        let r = simulate(0, &resample(&pth, 0.25)).unwrap();
        // in rettilineo l'ingombro è largo quanto il veicolo
        let w = r.left.last().unwrap().dist(*r.right.last().unwrap());
        assert!((w - 1.8).abs() < 1e-6, "{w}");
        assert!(r.max_steer < 1e-6);
        // curva a 90° stretta: lo sterzo cresce
        let mut c: Vec<P2> = (0..=20).map(|i| p2(i as f64, 0.0)).collect();
        c.extend((1..=20).map(|i| p2(20.0, i as f64)));
        let r = simulate(9, &resample(&c, 0.25)).unwrap();
        assert!(r.max_steer > 20.0);
    }

    #[test]
    fn tacche_di_scarpata() {
        let t = vec![p2(0.0, 10.0), p2(20.0, 10.0)];
        let b = vec![p2(0.0, 0.0), p2(20.0, 0.0)];
        let m = slope_marks(&t, &b, 5.0, 50.0, 0.0, 0.0, 0.0, false, false);
        assert_eq!(m.len(), 5);
        assert!(
            matches!(m[0], Geom::Line { a, b } if a == p2(0.0, 10.0) && (b.y - 0.0).abs() < 1e-9)
        );
        assert!(matches!(m[1], Geom::Line { b, .. } if (b.y - 5.0).abs() < 1e-9));
    }

    #[test]
    fn righe_di_coordinate() {
        let r = rows("10;20\n30\t40 | 1.5,2.5 | 7 8");
        assert_eq!(
            r,
            vec![
                vec!["10", "20"],
                vec!["30", "40"],
                vec!["1.5", "2.5"],
                vec!["7", "8"]
            ]
        );
    }
}
