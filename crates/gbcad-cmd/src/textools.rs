//! Strumenti per i testi (come quelli "Express" di AutoCAD): testo su arco, maiuscole/minuscole,
//! giustifica, raddrizza, adatta fra due punti, spezza, unisci, testo lungo una linea,
//! aggiungi o togli caratteri.

use gbcad_core::*;
use std::f64::consts::{PI, TAU};

use crate::form::{form, form_p, Step};
use crate::{Command, State};

fn is_text(g: &Geom) -> bool {
    matches!(g, Geom::Text { .. } | Geom::MText { .. })
}
fn is_line_text(g: &Geom) -> bool {
    matches!(g, Geom::Text { .. })
}
fn is_text_like(g: &Geom) -> bool {
    matches!(
        g,
        Geom::Text { .. } | Geom::MText { .. } | Geom::Leader { .. } | Geom::AttDef { .. }
    )
}

/// Applica `f` al contenuto dei testi selezionati; restituisce quanti sono cambiati.
fn map_values(st: &mut State, ids: &[EntityId], label: &str, f: impl Fn(&str) -> String) -> usize {
    st.checkpoint(label);
    let mut n = 0;
    for id in ids {
        let Some(e) = st.doc.get_mut(*id) else {
            continue;
        };
        let v = match &mut e.geom {
            Geom::Text { value, .. } | Geom::MText { value, .. } | Geom::AttDef { value, .. } => {
                value
            }
            Geom::Leader { text, .. } => text,
            _ => continue,
        };
        // nei testi multilinea l'a capo \P non si tocca
        let nv = v.split("\\P").map(&f).collect::<Vec<_>>().join("\\P");
        if nv != *v {
            *v = nv;
            n += 1;
        }
    }
    n
}

fn title_case(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
            if c.is_whitespace() || "'\"(-/".contains(c) {
                start = true;
            } else if c.is_alphabetic() {
                start = false;
            }
        }
    }
    out
}

fn sentence_case(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
            if ".!?".contains(c) {
                start = true;
            }
        }
    }
    out
}

/// Il testo con un'altra giustificazione, senza che si sposti sullo schermo.
pub fn rejustify(g: &Geom, nh: HAlign, nv: VAlign) -> Option<Geom> {
    let Geom::Text {
        p,
        align_pt,
        height,
        rot,
        value,
        style,
        width_factor,
        ..
    } = g
    else {
        return None;
    };
    let f0 = tess::text_frame(g)?;
    let anchor = align_pt.unwrap_or(*p);
    let mut g1 = Geom::Text {
        p: *p,
        align_pt: Some(anchor),
        height: *height,
        rot: *rot,
        value: value.clone(),
        style: style.clone(),
        h: nh,
        v: nv,
        width_factor: *width_factor,
    };
    let f1 = tess::text_frame(&g1)?;
    let d = f0[0] - f1[0];
    if let Geom::Text {
        p, align_pt, h, v, ..
    } = &mut g1
    {
        *p += d;
        *align_pt = if *h == HAlign::Left && *v == VAlign::Baseline {
            None
        } else {
            align_pt.map(|a| a + d)
        };
        if align_pt.is_none() {
            // allineato a sinistra sulla linea di base: il punto d'inserimento è l'angolo del riquadro
            *p = f0[0];
        }
    }
    Some(g1)
}

/// Le lettere di un testo una per una, ciascuna centrata al suo posto.
fn letters(g: &Geom) -> Vec<Geom> {
    let Geom::Text {
        height,
        rot,
        value,
        style,
        width_factor,
        ..
    } = g
    else {
        return vec![];
    };
    let Some(f) = tess::text_frame(g) else {
        return vec![];
    };
    let adv = tess::text_width("x", *height, *width_factor);
    let ux = P2::polar(1.0, *rot);
    let uy = ux.perp();
    value
        .chars()
        .enumerate()
        .filter(|(_, c)| !c.is_whitespace())
        .map(|(i, c)| {
            let m = f[0] + ux * (adv * (i as f64 + 0.5)) + uy * (height / 2.0);
            Geom::Text {
                p: m,
                align_pt: Some(m),
                height: *height,
                rot: *rot,
                value: c.to_string(),
                style: style.clone(),
                h: HAlign::Center,
                v: VAlign::Middle,
                width_factor: *width_factor,
            }
        })
        .collect()
}

/// Punto e direzione alla distanza `s` lungo una spezzata.
fn along(pts: &[P2], s: f64) -> Option<(P2, P2)> {
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let l = (w[1] - w[0]).len();
        if l < 1e-12 {
            continue;
        }
        if acc + l >= s {
            let t = (s - acc) / l;
            return Some((w[0] + (w[1] - w[0]) * t, (w[1] - w[0]) * (1.0 / l)));
        }
        acc += l;
    }
    let n = pts.len();
    (n >= 2).then(|| (pts[n - 1], (pts[n - 1] - pts[n - 2]).norm()))
}

/// Un angolo leggibile (fra -90° e +90°).
fn readable(a: f64) -> f64 {
    let a = geom::norm_ang(a);
    if a > PI / 2.0 + 1e-9 && a < 3.0 * PI / 2.0 - 1e-9 {
        geom::norm_ang(a + PI)
    } else {
        a
    }
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    let s = |t: &str| t.to_string();
    Some(match name {
        "tcase" => form(
            "tcase",
            vec![
                Step::Sel("Selezionare i testi:", is_text_like),
                Step::Kw(
                    s("Scrivere"),
                    vec![
                        ("M", "MAIUSCOLO"),
                        ("I", "minuscolo"),
                        ("T", "Iniziali Maiuscole"),
                        ("F", "come una Frase"),
                    ],
                    "M",
                ),
            ],
            |st, a| {
                let ids = a[0].sel().to_vec();
                let n = match a[1].text() {
                    "I" => map_values(st, &ids, "Maiuscole/minuscole", |t| t.to_lowercase()),
                    "T" => map_values(st, &ids, "Maiuscole/minuscole", title_case),
                    "F" => map_values(st, &ids, "Maiuscole/minuscole", sentence_case),
                    _ => map_values(st, &ids, "Maiuscole/minuscole", |t| t.to_uppercase()),
                };
                st.msg(format!("Cambiati {n} testi."));
            },
        ),
        "tjust" => form(
            "tjust",
            vec![
                Step::Sel("Selezionare i testi (una riga):", is_line_text),
                Step::Kw(
                    s("In orizzontale"),
                    vec![("S", "Sinistra"), ("C", "Centro"), ("D", "Destra")],
                    "S",
                ),
                Step::Kw(
                    s("In verticale"),
                    vec![
                        ("L", "Linea di base"),
                        ("B", "Basso"),
                        ("M", "Mezzo"),
                        ("A", "Alto"),
                    ],
                    "L",
                ),
            ],
            |st, a| {
                let h = match a[1].text() {
                    "C" => HAlign::Center,
                    "D" => HAlign::Right,
                    _ => HAlign::Left,
                };
                let v = match a[2].text() {
                    "B" => VAlign::Bottom,
                    "M" => VAlign::Middle,
                    "A" => VAlign::Top,
                    _ => VAlign::Baseline,
                };
                st.checkpoint("Giustifica testo");
                let mut n = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    if let Some(g) = rejustify(&e.geom, h, v) {
                        e.geom = g;
                        n += 1;
                    }
                }
                st.msg(format!(
                    "Cambiato l'allineamento di {n} testi: restano dove sono."
                ));
            },
        ),
        "torient" => form(
            "torient",
            vec![Step::Sel("Selezionare i testi da raddrizzare:", is_text)],
            |st, a| {
                st.checkpoint("Raddrizza testo");
                let mut n = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    let rot = match &e.geom {
                        Geom::Text { rot, .. } | Geom::MText { rot, .. } => *rot,
                        _ => continue,
                    };
                    if readable(rot) == geom::norm_ang(rot) {
                        continue;
                    }
                    let Some(f) = tess::text_frame(&e.geom) else {
                        continue;
                    };
                    let c = f[0].mid(f[2]);
                    e.geom = e.geom.transformed(&Affine::rotate_about(c, PI));
                    n += 1;
                }
                st.msg(if n > 0 {
                    format!("Raddrizzati {n} testi: ora si leggono da sinistra a destra.")
                } else {
                    "Erano già tutti leggibili.".into()
                });
            },
        ),
        "textfit" => form_p(
            "textfit",
            vec![
                Step::Pick("Selezionare il testo da adattare:", is_line_text),
                Step::Point(s("Specificare il punto iniziale")),
                Step::PointFrom(s("Specificare il punto finale"), 1),
            ],
            |st, a| {
                let (p0, p1) = (a[1].pt(), a[2].pt());
                let len = (p1 - p0).len();
                if len < 1e-9 {
                    return;
                }
                let Some(Geom::Text {
                    height,
                    value,
                    style,
                    ..
                }) = st.doc.get(a[0].id()).map(|e| e.geom.clone())
                else {
                    return;
                };
                let w1 = tess::text_width(&value, height, 1.0).max(1e-9);
                st.checkpoint("Adatta testo");
                if let Some(e) = st.doc.get_mut(a[0].id()) {
                    e.geom = Geom::Text {
                        p: p0,
                        align_pt: None,
                        height,
                        rot: (p1 - p0).angle(),
                        value,
                        style,
                        h: HAlign::Left,
                        v: VAlign::Baseline,
                        width_factor: len / w1,
                    };
                }
                st.msg(format!(
                    "Fattore di larghezza {}.",
                    crate::draw::fmt(len / w1)
                ));
            },
            |st, a, c| {
                let (Some(t), Some(p0)) = (a.first(), a.get(1)) else {
                    return vec![];
                };
                let len = (c - p0.pt()).len();
                let Some(Geom::Text {
                    height,
                    value,
                    style,
                    ..
                }) = st.doc.get(t.id()).map(|e| e.geom.clone())
                else {
                    return vec![];
                };
                if len < 1e-9 {
                    return vec![];
                }
                let w1 = tess::text_width(&value, height, 1.0).max(1e-9);
                vec![Geom::Text {
                    p: p0.pt(),
                    align_pt: None,
                    height,
                    rot: (c - p0.pt()).angle(),
                    value,
                    style,
                    h: HAlign::Left,
                    v: VAlign::Baseline,
                    width_factor: len / w1,
                }]
            },
        ),
        "txtexp" => form(
            "txtexp",
            vec![Step::Sel("Selezionare i testi da spezzare:", is_text)],
            |st, a| {
                st.checkpoint("Spezza testo");
                let (mut n, mut pieces) = (0, 0);
                let mut new_sel = vec![];
                for id in a[0].sel().to_vec() {
                    let Some(e) = st.doc.get(id).cloned() else {
                        continue;
                    };
                    let parts: Vec<Geom> = match &e.geom {
                        // un paragrafo diventa righe, una riga diventa lettere
                        Geom::MText { .. } => modify::explode(&st.doc, &e)
                            .map(|v| v.into_iter().map(|x| x.geom).collect())
                            .unwrap_or_default(),
                        Geom::Text { .. } => letters(&e.geom),
                        _ => vec![],
                    };
                    if parts.len() < 2 {
                        continue;
                    }
                    st.doc.remove(&[id]);
                    for g in parts {
                        new_sel.push(st.doc.add_with(g, e.props.clone()));
                        pieces += 1;
                    }
                    n += 1;
                }
                st.msg(format!("Spezzati {n} testi in {pieces} pezzi."));
                st.sel = new_sel;
            },
        ),
        "mtjoin" => form(
            "mtjoin",
            vec![Step::Sel(
                "Selezionare i testi da unire (almeno due):",
                is_line_text,
            )],
            |st, a| {
                let mut v: Vec<Entity> = a[0]
                    .sel()
                    .iter()
                    .filter_map(|i| st.doc.get(*i).cloned())
                    .collect();
                if v.len() < 2 {
                    st.msg("Servono almeno due testi.");
                    return;
                }
                v.sort_by(|a, b| {
                    let (pa, pb) = (
                        tess::text_frame(&a.geom).unwrap()[0],
                        tess::text_frame(&b.geom).unwrap()[0],
                    );
                    (pb.y - pa.y)
                        .abs()
                        .gt(&1e-9)
                        .then(|| pb.y.partial_cmp(&pa.y).unwrap())
                        .unwrap_or(pa.x.partial_cmp(&pb.x).unwrap())
                });
                let Geom::Text {
                    height, rot, style, ..
                } = &v[0].geom
                else {
                    return;
                };
                let f = tess::text_frame(&v[0].geom).unwrap();
                let value = v
                    .iter()
                    .filter_map(|e| {
                        if let Geom::Text { value, .. } = &e.geom {
                            Some(value.clone())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\\P");
                let g = Geom::MText {
                    p: f[3],
                    height: *height,
                    width: 0.0,
                    rot: *rot,
                    value,
                    style: style.clone(),
                    attach: 1,
                };
                st.checkpoint("Unisci testi");
                let ids: Vec<EntityId> = v.iter().map(|e| e.id).collect();
                st.doc.remove(&ids);
                let id = st.doc.add_with(g, v[0].props.clone());
                st.sel = vec![id];
                st.msg(format!("Uniti {} testi in un solo paragrafo.", ids.len()));
            },
        ),
        "arctext" => form(
            "arctext",
            vec![
                Step::Pick("Selezionare il testo (una riga):", is_line_text),
                Step::Pick("Selezionare l'arco o il cerchio:", |g| {
                    matches!(g, Geom::Arc { .. } | Geom::Circle { .. })
                }),
                Step::Kw(
                    s("Lettere"),
                    vec![
                        ("F", "verso l'esterno (Fuori)"),
                        ("D", "verso il centro (Dentro)"),
                    ],
                    "F",
                ),
                Step::Kw(s("Tenere l'arco"), vec![("S", "Sì"), ("N", "No")], "S"),
            ],
            |st, a| {
                let Some(t) = st.doc.get(a[0].id()).cloned() else {
                    return;
                };
                let Geom::Text {
                    height,
                    value,
                    style,
                    width_factor,
                    ..
                } = &t.geom
                else {
                    return;
                };
                let (c, r, mid) = match st.doc.get(a[1].id()).map(|e| &e.geom) {
                    Some(Geom::Arc { c, r, a0, a1 }) => {
                        (*c, *r, a0 + geom::norm_ang(a1 - a0) / 2.0)
                    }
                    Some(Geom::Circle { c, r }) => (*c, *r, PI / 2.0),
                    _ => return,
                };
                let inside = a[2].text() == "D";
                // il testo sta sopra l'arco (o sotto, se le lettere guardano il centro) e si legge in senso orario
                let rr = if inside {
                    r - height * 1.1
                } else {
                    r + height * 0.1
                };
                let rr = rr.max(*height);
                let adv = tess::text_width("x", *height, *width_factor);
                let chars: Vec<char> = value.chars().collect();
                let span = adv * chars.len() as f64 / rr;
                if span >= TAU {
                    st.msg("Il testo è più lungo della circonferenza.");
                    return;
                }
                st.checkpoint("Testo su arco");
                let mut ids = vec![];
                for (i, ch) in chars.iter().enumerate() {
                    if ch.is_whitespace() {
                        continue;
                    }
                    let ang = mid + span / 2.0 - (i as f64 + 0.5) * adv / rr;
                    let q = c + P2::polar(rr + height / 2.0, ang);
                    let rot = if inside {
                        ang + PI / 2.0
                    } else {
                        ang - PI / 2.0
                    };
                    let g = Geom::Text {
                        p: q,
                        align_pt: Some(q),
                        height: *height,
                        rot: geom::norm_ang(rot),
                        value: ch.to_string(),
                        style: style.clone(),
                        h: HAlign::Center,
                        v: VAlign::Middle,
                        width_factor: *width_factor,
                    };
                    ids.push(st.doc.add_with(g, t.props.clone()));
                }
                st.doc.remove(&[t.id]);
                if a[3].text() == "N" {
                    st.doc.remove(&[a[1].id()]);
                }
                st.sel = ids;
                st.msg(format!("{} lettere disposte lungo l'arco.", st.sel.len()));
            },
        ),
        "textonline" => form(
            "textonline",
            vec![
                Step::Pick("Selezionare la linea o polilinea:", |g| {
                    matches!(
                        g,
                        Geom::Line { .. } | Geom::Polyline { .. } | Geom::Arc { .. }
                    )
                }),
                Step::Text(s("Testo"), String::new()),
                Step::Num(s("Posizione lungo la linea in %"), 50.0),
                Step::Num(s("Altezza"), 2.5),
                Step::Num(s("Scostamento dalla linea"), 1.0),
            ],
            |st, a| {
                let txt = a[1].text().to_string();
                if txt.trim().is_empty() {
                    return;
                }
                let Some(g) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else {
                    return;
                };
                let pts: Vec<P2> = tess::tessellate(&g, 0.01).into_iter().flatten().collect();
                let len: f64 = pts.windows(2).map(|w| (w[1] - w[0]).len()).sum();
                let Some((q, d)) = along(&pts, (len * a[2].num() / 100.0).clamp(0.0, len)) else {
                    return;
                };
                let rot = readable(d.angle());
                let n = P2::polar(1.0, rot).perp();
                let h = a[3].num().abs().max(1e-6);
                let at = q + n * (a[4].num() + h / 2.0);
                st.checkpoint("Testo lungo una linea");
                let g = Geom::Text {
                    p: at,
                    align_pt: Some(at),
                    height: h,
                    rot,
                    value: txt,
                    style: st.doc.current_text_style.clone(),
                    h: HAlign::Center,
                    v: VAlign::Middle,
                    width_factor: 1.0,
                };
                st.add(g);
            },
        ),
        "textchars" => form(
            "textchars",
            vec![
                Step::Sel("Selezionare i testi:", is_text_like),
                Step::Text(s("Da mettere davanti"), String::new()),
                Step::Text(s("Da mettere in fondo"), String::new()),
                Step::Num(s("Caratteri da togliere davanti"), 0.0),
                Step::Num(s("Caratteri da togliere in fondo"), 0.0),
            ],
            |st, a| {
                let (pre, suf) = (a[1].text().to_string(), a[2].text().to_string());
                let (dp, ds) = (
                    a[3].num().max(0.0).round() as usize,
                    a[4].num().max(0.0).round() as usize,
                );
                let ids = a[0].sel().to_vec();
                // si tolgono i caratteri e poi si aggiungono prefisso e suffisso (sull'intero testo, non riga per riga)
                st.checkpoint("Aggiungi caratteri");
                let mut n = 0;
                for id in &ids {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    let v = match &mut e.geom {
                        Geom::Text { value, .. }
                        | Geom::MText { value, .. }
                        | Geom::AttDef { value, .. } => value,
                        Geom::Leader { text, .. } => text,
                        _ => continue,
                    };
                    let ch: Vec<char> = v.chars().collect();
                    let core: String = if dp + ds >= ch.len() {
                        String::new()
                    } else {
                        ch[dp..ch.len() - ds].iter().collect()
                    };
                    *v = format!("{pre}{core}{suf}");
                    n += 1;
                }
                st.msg(format!("Modificati {n} testi."));
            },
        ),
        _ => return None,
    })
}
