//! Comandi brevi di vista e d'interfaccia: zoom rapidi, cerchio per 2 e 3 punti, UCS globale,
//! MODELLO/LAYOUT, UNITA, LWDISPLAY, SCALAVP, SCALADIS, schermo pulito, input dinamico, alias personali.

use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{form, form_p, Step};
use crate::{State, ViewRequest};

fn any(_: &Geom) -> bool {
    true
}
fn is_vp(g: &Geom) -> bool {
    matches!(g, Geom::Viewport { .. })
}

/// Unità di inserimento ($INSUNITS) proposte da UNITA.
pub const UNITS: [(i32, &str, &str); 7] = [
    (0, "S", "Senza unità"),
    (1, "P", "Pollici"),
    (2, "PI", "Piedi"),
    (4, "MM", "Millimetri"),
    (5, "CM", "Centimetri"),
    (6, "M", "Metri"),
    (7, "KM", "Chilometri"),
];

pub fn units_name(u: i32) -> &'static str {
    UNITS
        .iter()
        .find(|x| x.0 == u)
        .map(|x| x.2)
        .unwrap_or("Altro")
}

/// "1:100", "100", "1/50", "2:1" → unità di modello per unità di carta.
pub fn parse_scale(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    let (a, b) = match t.split_once([':', '/']) {
        Some((a, b)) => (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?),
        None => (1.0, t.parse::<f64>().ok()?),
    };
    (a > 0.0 && b > 0.0).then_some(b / a)
}

pub fn make(name: &str) -> Option<Box<dyn crate::Command>> {
    Some(match name {
        "zoomin" => form("zoomin", vec![], |st, _| st.view_request = Some(ViewRequest::Factor(2.0))),
        "zoomout" => form("zoomout", vec![], |st, _| st.view_request = Some(ViewRequest::Factor(0.5))),
        "zoomprev" => form("zoomprev", vec![], |st, _| st.view_request = Some(ViewRequest::Previous)),
        "zoomsel" => form("zoomsel", vec![Step::Sel("Selezionare gli oggetti:", any)], |st, a| {
            let mut bb = BBox::EMPTY;
            for id in a[0].sel() {
                if let Some(e) = st.doc.get(*id) {
                    bb.union(&st.doc.entity_bbox(e));
                }
            }
            if bb.is_empty() {
                return;
            }
            // un po' di margine, e mai una finestra di dimensione nulla (un punto da solo)
            let m = (bb.width().max(bb.height()) * 0.05).max(1.0);
            st.view_request = Some(ViewRequest::Window(BBox { min: bb.min - p2(m, m), max: bb.max + p2(m, m) }));
        }),
        "circle2" => form_p("circle2", vec![Step::Point(String::from("Specificare il primo estremo del diametro del cerchio:")), Step::PointFrom(String::from("Specificare il secondo estremo del diametro del cerchio:"), 0)], |st, a| {
            let (p, q) = (a[0].pt(), a[1].pt());
            if p.dist(q) < 1e-9 {
                st.msg("I due punti coincidono.");
                return;
            }
            st.checkpoint("Cerchio");
            st.add(Geom::Circle { c: (p + q) * 0.5, r: p.dist(q) / 2.0 });
        }, |_, a, c| match a {
            [p] => vec![Geom::Circle { c: (p.pt() + c) * 0.5, r: (p.pt().dist(c) / 2.0).max(1e-9) }],
            _ => vec![],
        }),
        "circle3" => form_p(
            "circle3",
            vec![Step::Point(String::from("Specificare il primo punto sul cerchio:")), Step::PointFrom(String::from("Specificare il secondo punto sul cerchio:"), 0), Step::PointFrom(String::from("Specificare il terzo punto sul cerchio:"), 1)],
            |st, a| match geom::circle_from_3(a[0].pt(), a[1].pt(), a[2].pt()) {
                Some((c, r)) => {
                    st.checkpoint("Cerchio");
                    st.add(Geom::Circle { c, r });
                }
                None => st.msg("I tre punti sono allineati: nessun cerchio."),
            },
            |_, a, c| match a {
                [p, q] => geom::circle_from_3(p.pt(), q.pt(), c).map(|(c, r)| vec![Geom::Circle { c, r }]).unwrap_or_else(|| vec![Geom::Line { a: p.pt(), b: c }]),
                _ => vec![],
            },
        ),
        "ucsg" => form("ucsg", vec![], |st, _| {
            if st.ucs != crate::Ucs::default() {
                st.ucs_prev.push(st.ucs.clone());
            }
            st.ucs = crate::Ucs::default();
            st.msg("UCS globale (WCS).");
        }),
        "model" => form("model", vec![], |st, _| st.space_request = Some(Space::Model)),
        "layout" => form(
            "layout",
            vec![
                Step::Kw(String::from("Opzione di layout"), vec![("N", "Nuovo"), ("C", "Copia"), ("R", "Rinomina"), ("E", "Elimina"), ("I", "Imposta"), ("?", "Elenco")], "I"),
                Step::Lazy(|st, a| {
                    let cur = match st.doc.space {
                        Space::Layout(i) => st.doc.layouts.get(i).map(|l| l.name.clone()),
                        Space::Model => st.doc.layouts.first().map(|l| l.name.clone()),
                    }
                    .unwrap_or_default();
                    match a[0].text() {
                        "?" => None,
                        "N" => Some(Step::Text(String::from("Nome del nuovo layout"), format!("Layout{}", st.doc.layouts.len() + 1))),
                        "C" => Some(Step::Text(String::from("Layout da copiare"), cur)),
                        "R" => Some(Step::Text(String::from("Layout da rinominare"), cur)),
                        "E" => Some(Step::Text(String::from("Layout da eliminare"), cur)),
                        _ => Some(Step::Text(String::from("Layout da rendere corrente"), cur)),
                    }
                }),
                Step::Lazy(|st, a| match a[0].text() {
                    "C" => Some(Step::Text(String::from("Nome della copia"), format!("{} (2)", a[1].text()))),
                    "R" => Some(Step::Text(String::from("Nuovo nome"), a[1].text().to_string())),
                    _ => {
                        let _ = st;
                        None
                    }
                }),
            ],
            |st, a| layout_cmd(st, a[0].text(), a[1].text().trim(), a[2].text().trim()),
        ),
        "units" => form(
            "units",
            vec![
                Step::Lazy(|st, _| {
                    let cur = UNITS.iter().find(|u| u.0 == st.doc.header.insunits).map(|u| u.1).unwrap_or("MM");
                    Some(Step::Kw(format!("Unità di inserimento (ora {})", units_name(st.doc.header.insunits)), UNITS.iter().map(|u| (u.1, u.2)).collect(), cur))
                }),
                Step::Lazy(|st, _| Some(Step::Num(String::from("Precisione: decimali di coordinate e distanze"), st.doc.header.luprec as f64))),
            ],
            |st, a| {
                let u = UNITS.iter().find(|u| u.1 == a[0].text()).map(|u| u.0).unwrap_or(4);
                let p = a[1].num().round().clamp(0.0, 8.0) as i32;
                st.checkpoint("Unità");
                st.doc.header.insunits = u;
                st.doc.header.luprec = p;
                st.modified = true;
                st.msg(format!("Unità: {}, {} decimali.", units_name(u), p));
            },
        ),
        "lwdisplay" => form("lwdisplay", vec![Step::Lazy(|st, _| Some(Step::Kw(String::from("Mostrare gli spessori di linea?"), vec![("S", "Sì"), ("N", "No")], if st.modes.lwt { "N" } else { "S" })))], |st, a| {
            st.modes.lwt = a[0].text() == "S";
            st.msg(if st.modes.lwt { "Spessori di linea visibili (LWDISPLAY = 1)." } else { "Spessori di linea nascosti (LWDISPLAY = 0)." });
        }),
        "scalavp" => form(
            "scalavp",
            vec![Step::Sel("Selezionare le finestre del layout:", is_vp), Step::Lazy(|st, a| {
                let cur = a[0].sel().iter().find_map(|i| match st.doc.get(*i).map(|e| &e.geom) {
                    Some(Geom::Viewport { h, view_h, .. }) if *h > 0.0 => Some(view_h / h),
                    _ => None,
                });
                Some(Step::Text(String::from("Scala della finestra (per esempio 1:100)"), cur.map(|k| format!("1:{}", fmt((k * 1000.0).round() / 1000.0))).unwrap_or_else(|| "1:100".into())))
            })],
            |st, a| {
                let Some(k) = parse_scale(a[1].text()) else {
                    st.msg("Scala non valida: scrivere per esempio 1:100.");
                    return;
                };
                st.checkpoint("Scala finestre");
                let mut n = 0;
                for id in a[0].sel() {
                    if let Some(Geom::Viewport { h, view_h, .. }) = st.doc.get_mut(*id).map(|e| &mut e.geom) {
                        *view_h = *h * k;
                        n += 1;
                    }
                }
                st.msg(format!("Scala 1:{} su {n} finestre.", fmt((k * 1000.0).round() / 1000.0)));
            },
        ),
        "scaladoc" => form(
            "scaladoc",
            vec![Step::Num(String::from("Fattore di scala di tutto il disegno (per esempio 0.1 da mm a cm, 1000 da m a mm)"), 1.0), Step::Point(String::from("Specificare il punto base:"))],
            |st, a| {
                let k = a[0].num();
                if !(k > 0.0) || (k - 1.0).abs() < 1e-12 {
                    st.msg("Fattore 1 o non valido: nulla da fare.");
                    return;
                }
                let m = Affine::scale_about(a[1].pt(), k);
                st.checkpoint("Scala del disegno");
                let ents = st.doc.ents_mut();
                for e in ents.iter_mut() {
                    e.geom = e.geom.transformed(&m);
                }
                let n = ents.len();
                st.msg(format!("Disegno scalato di {}: {n} oggetti. Le quote si aggiornano da sole.", fmt(k)));
                st.view_request = Some(ViewRequest::Extents);
            },
        ),
        "cleanscreen" => form("cleanscreen", vec![], |st, _| st.panel_request = Some("cleanscreen")),
        "dynmode" => form("dynmode", vec![], |st, _| {
            st.modes.dyn_input = !st.modes.dyn_input;
            st.msg(if st.modes.dyn_input { "<Input dinamico attivato>" } else { "<Input dinamico disattivato>" });
        }),
        "aliasedit" => form("aliasedit", vec![], |st, _| st.panel_request = Some("aliasedit")),
        "qatcust" => form("qatcust", vec![], |st, _| st.panel_request = Some("qatcust")),
        // aree di lavoro e barre, come WSCURRENT, TOOLBAR, RIBBON, RIBBONCLOSE e MENUBAR di AutoCAD
        "wscurrent" => form(
            "wscurrent",
            vec![Step::Kw(String::from("Nuovo valore per WSCURRENT"), vec![("D", "Disegno e annotazione"), ("C", "GB-CAD classico")], "D")],
            |st, a| st.panel_request = Some(if a[0].text().eq_ignore_ascii_case("C") { "ws_classic" } else { "ws_ribbon" }),
        ),
        "wsclassic" => form("wsclassic", vec![], |st, _| st.panel_request = Some("ws_classic")),
        "toolbar" => form("toolbar", vec![], |st, _| st.panel_request = Some("toolbar")),
        "ribbon" => form("ribbon", vec![], |st, _| st.panel_request = Some("ribbon")),
        "ribbonclose" => form("ribbonclose", vec![], |st, _| st.panel_request = Some("ribbonclose")),
        "menubar" => form(
            "menubar",
            vec![Step::Kw(String::from("Nuovo valore per MENUBAR (0 = nascosta, 1 = visibile)"), vec![("1", "Visibile"), ("0", "Nascosta")], "1")],
            |st, a| st.panel_request = Some(if a[0].text() == "0" { "menubar_off" } else { "menubar_on" }),
        ),
        _ => return None,
    })
}

fn layout_cmd(st: &mut State, op: &str, name: &str, name2: &str) {
    let find = |st: &State, n: &str| {
        st.doc
            .layouts
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(n))
    };
    match op {
        "?" => {
            let list: Vec<String> = st
                .doc
                .layouts
                .iter()
                .map(|l| format!("{} ({:.0} x {:.0} mm)", l.name, l.paper_w, l.paper_h))
                .collect();
            st.msg(format!("Layout: {}", list.join(", ")));
        }
        "N" | "C" => {
            let (src, newname) = if op == "N" {
                (None, name)
            } else {
                (find(st, name), name2)
            };
            if op == "C" && src.is_none() {
                st.msg(format!("Layout «{name}» non trovato."));
                return;
            }
            if newname.is_empty() || find(st, newname).is_some() {
                st.msg(format!("Nome «{newname}» non valido o già usato."));
                return;
            }
            st.checkpoint("Layout");
            let mut l = match src {
                Some(i) => st.doc.layouts[i].clone(),
                None => Layout {
                    name: String::new(),
                    paper_w: 420.0,
                    paper_h: 297.0,
                    entities: vec![],
                },
            };
            l.name = newname.to_string();
            if src.is_some() {
                for e in l.entities.iter_mut() {
                    e.id = st.doc.alloc_id();
                }
            }
            st.doc.layouts.push(l);
            st.space_request = Some(Space::Layout(st.doc.layouts.len() - 1));
            st.msg(format!("Layout «{newname}» creato."));
        }
        "R" => match find(st, name) {
            Some(i) if !name2.is_empty() && find(st, name2).is_none_or(|j| j == i) => {
                st.checkpoint("Rinomina layout");
                st.doc.layouts[i].name = name2.to_string();
                st.msg(format!("Layout «{name}» rinominato «{name2}»."));
            }
            Some(_) => st.msg(format!("Nome «{name2}» non valido o già usato.")),
            None => st.msg(format!("Layout «{name}» non trovato.")),
        },
        "E" => match find(st, name) {
            Some(_) if st.doc.layouts.len() <= 1 => st.msg("Non si può eliminare l'unico layout."),
            Some(i) => {
                st.checkpoint("Elimina layout");
                st.doc.layouts.remove(i);
                if let Space::Layout(k) = st.doc.space {
                    if k >= i {
                        st.space_request = Some(if k == i {
                            Space::Model
                        } else {
                            Space::Layout(k - 1)
                        });
                        st.doc.space = Space::Model;
                    }
                }
                st.msg(format!("Layout «{name}» eliminato."));
            }
            None => st.msg(format!("Layout «{name}» non trovato.")),
        },
        _ => match find(st, name) {
            Some(i) => st.space_request = Some(Space::Layout(i)),
            None if name.eq_ignore_ascii_case("modello") || name.eq_ignore_ascii_case("model") => {
                st.space_request = Some(Space::Model)
            }
            None => st.msg(format!("Layout «{name}» non trovato.")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_scritte() {
        assert_eq!(parse_scale("1:100"), Some(100.0));
        assert_eq!(parse_scale("1/50"), Some(50.0));
        assert_eq!(parse_scale("2:1"), Some(0.5));
        assert_eq!(parse_scale("200"), Some(200.0));
        assert_eq!(parse_scale("x"), None);
    }
}
