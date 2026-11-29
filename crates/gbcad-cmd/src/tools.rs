//! Livelli (blocca, elimina, unisci, sfoglia, stati, congela nella finestra) e pulizia del disegno
//! (gruppi, selezione rapida, duplicati, taglia tutto, semplifica, densifica, inverti, offset multiplo…).

use gbcad_core::*;

use crate::form::{any, form, Ans, Step};
use crate::{Command, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    let s = |t: &str| t.to_string();
    Some(match name {
        "laylck" => form(
            "laylck",
            vec![Step::Sel(
                "Selezionare un oggetto sul livello da bloccare:",
                any,
            )],
            |st, a| lay_set(st, a[0].sel(), |l| l.locked = true, "bloccati"),
        ),
        "layulk" => form("layulk", vec![], |st, _| {
            st.checkpoint("Sblocca livelli");
            let n = st
                .doc
                .layers
                .iter_mut()
                .filter(|l| l.locked)
                .map(|l| l.locked = false)
                .count();
            st.msg(format!("Sbloccati {n} livelli."));
        }),
        "laylckcur" => form("laylckcur", vec![], |st, _| {
            st.checkpoint("Blocca livello corrente");
            let cur = st.doc.current_layer.clone();
            if let Some(l) = st.doc.layer_mut(&cur) {
                l.locked = !l.locked;
                let m = format!(
                    "{} il livello corrente \"{}\".",
                    if l.locked { "Bloccato" } else { "Sbloccato" },
                    l.name
                );
                st.msg(m);
            }
        }),
        "layoffothers" => form("layoffothers", vec![], |st, _| {
            st.checkpoint("Spegni altri livelli");
            let cur = st.doc.current_layer.clone();
            let n = st
                .doc
                .layers
                .iter_mut()
                .filter(|l| l.on && !l.name.eq_ignore_ascii_case(&cur))
                .map(|l| l.on = false)
                .count();
            st.msg(format!("Spenti {n} livelli: resta acceso solo \"{cur}\"."));
        }),
        "laydel" => form(
            "laydel",
            vec![Step::Text(
                s("Nome del livello da eliminare (con tutti i suoi oggetti)"),
                String::new(),
            )],
            |st, a| lay_delete(st, a[0].text()),
        ),
        "laymrg" => form(
            "laymrg",
            vec![
                Step::Sel("Selezionare oggetti sui livelli da unire:", any),
                Step::Pick("Selezionare un oggetto sul livello di destinazione:", any),
            ],
            |st, a| {
                let Some(dest) = st.doc.get(a[1].id()).map(|e| e.props.layer.clone()) else {
                    return;
                };
                let mut src: Vec<String> = a[0]
                    .sel()
                    .iter()
                    .filter_map(|i| st.doc.get(*i))
                    .map(|e| e.props.layer.clone())
                    .filter(|l| !l.eq_ignore_ascii_case(&dest))
                    .collect();
                src.sort();
                src.dedup();
                if src.is_empty() {
                    st.msg("Nessun livello da unire.");
                    return;
                }
                st.checkpoint("Unisci livelli");
                let n = move_layers(&mut st.doc, &src, &dest);
                for l in &src {
                    if l != "0" && !l.eq_ignore_ascii_case("Defpoints") {
                        st.doc.layers.retain(|x| !x.name.eq_ignore_ascii_case(l));
                    }
                }
                if src
                    .iter()
                    .any(|l| l.eq_ignore_ascii_case(&st.doc.current_layer))
                {
                    st.doc.current_layer = dest.clone();
                }
                st.msg(format!(
                    "Uniti {} livelli in \"{dest}\" ({n} oggetti spostati).",
                    src.len()
                ));
            },
        ),
        "laymove" => form(
            "laymove",
            vec![
                Step::Sel("Selezionare oggetti da spostare:", any),
                Step::Text(
                    s("Livello di destinazione (nuovo o esistente)"),
                    String::new(),
                ),
            ],
            |st, a| {
                let dest = a[1].text().trim().to_string();
                if dest.is_empty() {
                    return;
                }
                st.checkpoint("Sposta su livello");
                let dest = st.doc.ensure_layer(&dest).name.clone();
                for id in a[0].sel() {
                    if let Some(e) = st.doc.get_mut(*id) {
                        e.props.layer = dest.clone();
                    }
                }
                st.msg(format!(
                    "Spostati {} oggetti sul livello \"{dest}\".",
                    a[0].sel().len()
                ));
            },
        ),
        "layreport" => form("layreport", vec![], |st, _| {
            let mut csv = String::from(
                "Livello;Colore;Acceso;Congelato;Bloccato;Tipo di linea;Oggetti;Tipi\n",
            );
            for l in &st.doc.layers {
                let ents: Vec<&Entity> = st
                    .doc
                    .model
                    .iter()
                    .filter(|e| e.props.layer.eq_ignore_ascii_case(&l.name))
                    .collect();
                let mut kinds: Vec<&str> = ents.iter().map(|e| e.geom.dxf_name()).collect();
                kinds.sort();
                kinds.dedup();
                let yn = |b: bool| if b { "sì" } else { "no" };
                csv.push_str(&format!(
                    "{};{};{};{};{};{};{};{}\n",
                    l.name,
                    l.color.label(),
                    yn(l.on),
                    yn(l.frozen),
                    yn(l.locked),
                    l.linetype,
                    ents.len(),
                    kinds.join(" ")
                ));
            }
            st.msg(format!(
                "Rapporto di {} livelli pronto.",
                st.doc.layers.len()
            ));
            export(st, "livelli.csv", csv);
        }),
        "laywalk" => Box::<LayWalk>::default(),
        "layerstate" => form(
            "layerstate",
            vec![Step::Kw(
                s("Stati dei livelli"),
                vec![
                    ("S", "Salva"),
                    ("R", "Ripristina"),
                    ("E", "Elimina"),
                    ("L", "eLenco"),
                ],
                "L",
            )],
            |st, a| {
                let names: Vec<String> =
                    st.doc.layer_states.iter().map(|l| l.name.clone()).collect();
                match a[0].text() {
                    "S" => st.chain = Some("lssave"),
                    "R" | "E" => {
                        if names.is_empty() {
                            st.msg("Nessuno stato dei livelli salvato.");
                        } else {
                            st.msg(format!("Stati: {}", names.join(", ")));
                            st.chain = Some(if a[0].text() == "R" {
                                "lsrestore"
                            } else {
                                "lsdelete"
                            });
                        }
                    }
                    _ => {
                        if names.is_empty() {
                            st.msg("Nessuno stato dei livelli salvato.");
                        }
                        let lines: Vec<String> = st
                            .doc
                            .layer_states
                            .iter()
                            .map(|l| {
                                let off = l.layers.iter().filter(|x| !x.1 || x.2).count();
                                format!(
                                    "  {}: {} livelli, {} spenti o congelati",
                                    l.name,
                                    l.layers.len(),
                                    off
                                )
                            })
                            .collect();
                        for l in lines {
                            st.msg(l);
                        }
                    }
                }
            },
        ),
        "lssave" => form(
            "lssave",
            vec![Step::Text(
                s("Nome del nuovo stato dei livelli"),
                String::new(),
            )],
            |st, a| {
                let n = a[0].text().trim();
                if n.is_empty() {
                    return;
                }
                st.checkpoint("Salva stato livelli");
                let ls = LayerState::capture(n, &st.doc);
                st.doc
                    .layer_states
                    .retain(|l| !l.name.eq_ignore_ascii_case(n));
                st.doc.layer_states.push(ls);
                st.msg(format!("Stato dei livelli \"{n}\" salvato."));
            },
        ),
        "lsrestore" => form(
            "lsrestore",
            vec![Step::Text(
                s("Nome dello stato da ripristinare"),
                String::new(),
            )],
            |st, a| {
                let Some(ls) = st
                    .doc
                    .layer_states
                    .iter()
                    .find(|l| l.name.eq_ignore_ascii_case(a[0].text()))
                    .cloned()
                else {
                    st.msg("Stato dei livelli non trovato.");
                    return;
                };
                st.checkpoint("Ripristina stato livelli");
                let n = ls.restore(&mut st.doc);
                st.msg(format!(
                    "Stato \"{}\" ripristinato su {n} livelli.",
                    ls.name
                ));
            },
        ),
        "lsdelete" => form(
            "lsdelete",
            vec![Step::Text(
                s("Nome dello stato da eliminare"),
                String::new(),
            )],
            |st, a| {
                let n0 = st.doc.layer_states.len();
                st.checkpoint("Elimina stato livelli");
                st.doc
                    .layer_states
                    .retain(|l| !l.name.eq_ignore_ascii_case(a[0].text()));
                st.msg(if st.doc.layer_states.len() < n0 {
                    "Stato eliminato."
                } else {
                    "Stato dei livelli non trovato."
                });
            },
        ),
        "vpfrz" => form(
            "vpfrz",
            vec![Step::Sel(
                "Selezionare oggetti dei livelli da congelare nella finestra:",
                any,
            )],
            |st, a| {
                let Some(vp) = target_vp(st) else { return };
                let mut names: Vec<String> = a[0]
                    .sel()
                    .iter()
                    .filter_map(|i| {
                        st.doc
                            .get(*i)
                            .or_else(|| st.doc.model.iter().find(|e| e.id == *i))
                    })
                    .map(|e| e.props.layer.clone())
                    .collect();
                names.sort();
                names.dedup();
                st.checkpoint("Congela nella finestra");
                let list = st.doc.vp_frozen.entry(vp).or_default();
                let mut n = 0;
                for nm in &names {
                    if !list.iter().any(|x| x.eq_ignore_ascii_case(nm)) {
                        list.push(nm.clone());
                        n += 1;
                    }
                }
                st.msg(format!(
                    "Congelati {n} livelli solo in questa finestra: {}",
                    names.join(", ")
                ));
            },
        ),
        "vpthw" => form("vpthw", vec![], |st, _| {
            let Some(vp) = target_vp(st) else { return };
            match st.doc.vp_frozen.get(&vp).map(|l| l.len()).unwrap_or(0) {
                0 => st.msg("In questa finestra non ci sono livelli congelati."),
                n => {
                    st.checkpoint("Scongela nella finestra");
                    st.doc.vp_frozen.remove(&vp);
                    st.msg(format!("Scongelati {n} livelli in questa finestra."));
                }
            }
        }),

        /* ---------- gruppi ---------- */
        "group" => form(
            "group",
            vec![
                Step::Sel("Selezionare gli oggetti del gruppo:", any),
                Step::Text(s("Nome del gruppo"), String::new()),
            ],
            |st, a| {
                let ids = a[0].sel().to_vec();
                if ids.len() < 2 {
                    st.msg("Un gruppo vuole almeno due oggetti.");
                    return;
                }
                let mut name = a[1].text().trim().to_string();
                if name.is_empty() {
                    let mut k = st.doc.groups.len() + 1;
                    while st.doc.groups.iter().any(|g| g.name == format!("*A{k}")) {
                        k += 1;
                    }
                    name = format!("*A{k}");
                }
                if st
                    .doc
                    .groups
                    .iter()
                    .any(|g| g.name.eq_ignore_ascii_case(&name))
                {
                    st.msg("Esiste già un gruppo con questo nome.");
                    return;
                }
                st.checkpoint("Gruppo");
                st.doc.groups.push(Group {
                    name: name.clone(),
                    ids: ids.clone(),
                });
                st.msg(format!(
                    "Creato il gruppo \"{name}\" con {} oggetti.",
                    ids.len()
                ));
            },
        ),
        "ungroup" => form(
            "ungroup",
            vec![Step::Pick(
                "Selezionare un oggetto del gruppo da sciogliere:",
                any,
            )],
            |st, a| {
                let id = a[0].id();
                let n0 = st.doc.groups.len();
                st.checkpoint("Sciogli gruppo");
                st.doc.groups.retain(|g| !g.ids.contains(&id));
                let n = n0 - st.doc.groups.len();
                st.msg(if n > 0 {
                    format!("Sciolti {n} gruppi.")
                } else {
                    "L'oggetto non fa parte di un gruppo.".to_string()
                });
            },
        ),
        "groupedit" => form("groupedit", vec![], |st, _| {
            if st.doc.groups.is_empty() {
                st.msg("Nessun gruppo nel disegno.");
            }
            let live =
                |d: &Document, g: &Group| g.ids.iter().filter(|i| d.get(**i).is_some()).count();
            let lines: Vec<String> = st
                .doc
                .groups
                .iter()
                .map(|g| format!("  {}: {} oggetti", g.name, live(&st.doc, g)))
                .collect();
            for l in lines {
                st.msg(l);
            }
        }),
        "pickstyle" => form("pickstyle", vec![], |st, _| {
            st.vars.group_sel = !st.vars.group_sel;
            st.msg(if st.vars.group_sel {
                "Selezione a gruppi attivata."
            } else {
                "Selezione a gruppi disattivata: ogni oggetto si seleziona da solo."
            });
        }),

        /* ---------- selezione rapida ---------- */
        "qselect" => form(
            "qselect",
            vec![
                Step::Kw(
                    s("Tipo di oggetto"),
                    vec![
                        ("T", "Tutti"),
                        ("L", "Linee"),
                        ("P", "Polilinee"),
                        ("C", "Cerchi"),
                        ("A", "Archi"),
                        ("X", "Testi"),
                        ("B", "Blocchi"),
                        ("Q", "Quote"),
                        ("H", "Tratteggi"),
                        ("U", "pUnti"),
                    ],
                    "T",
                ),
                Step::Text(s("Livello (vuoto = tutti; ammessi * e ?)"), String::new()),
                Step::Text(s("Colore (vuoto = tutti, DALAYER, 1-255)"), String::new()),
                Step::Kw(
                    s("Aggiungere alla selezione corrente o sostituirla"),
                    vec![("S", "Sostituisci"), ("A", "Aggiungi")],
                    "S",
                ),
            ],
            |st, a| {
                let kind = a[0].text().to_string();
                let lay = a[1].text().to_uppercase();
                let col = a[2].text().to_uppercase();
                let mut ids: Vec<EntityId> = st
                    .doc
                    .ents()
                    .iter()
                    .filter(|e| st.doc.is_visible(e))
                    .filter(|e| match kind.as_str() {
                        "L" => matches!(e.geom, Geom::Line { .. }),
                        "P" => matches!(e.geom, Geom::Polyline { .. }),
                        "C" => matches!(e.geom, Geom::Circle { .. }),
                        "A" => matches!(e.geom, Geom::Arc { .. }),
                        "X" => matches!(e.geom, Geom::Text { .. } | Geom::MText { .. }),
                        "B" => matches!(e.geom, Geom::Insert { .. }),
                        "Q" => matches!(e.geom, Geom::Dim { .. }),
                        "H" => matches!(e.geom, Geom::Hatch { .. }),
                        "U" => matches!(e.geom, Geom::Point { .. }),
                        _ => true,
                    })
                    .filter(|e| lay.is_empty() || wildcard(&lay, &e.props.layer.to_uppercase()))
                    .filter(|e| {
                        col.is_empty()
                            || e.props.color.label().to_uppercase() == col
                            || (col == "DALAYER" && e.props.color == Color::ByLayer)
                    })
                    .map(|e| e.id)
                    .collect();
                if a[3].text() == "A" {
                    let mut prev = st.sel.clone();
                    prev.retain(|i| !ids.contains(i));
                    ids.extend(prev);
                }
                st.msg(format!("{} oggetti selezionati.", ids.len()));
                st.sel = ids;
            },
        ),

        /* ---------- pulizia ---------- */
        "overkill" => form(
            "overkill",
            vec![
                Step::Sel("Selezionare oggetti (Invio = tutto il disegno):", any),
                Step::Num(s("Tolleranza"), 1e-6),
            ],
            |st, a| {
                let tol = a[1].num().max(1e-12);
                let ids = a[0].sel().to_vec();
                let (dup, merged) = overkill(&mut st.doc, &ids, tol, true);
                st.msg(format!(
                    "{dup} oggetti duplicati eliminati, {merged} segmenti sovrapposti uniti."
                ));
            },
        ),
        "extrim" => form(
            "extrim",
            vec![
                Step::Pick(
                    "Selezionare il bordo di taglio (polilinea, cerchio o linea):",
                    any,
                ),
                Step::Point(s("Specificare il lato da tagliare")),
            ],
            |st, a| extrim(st, a[0].id(), a[1].pt()),
        ),
        "simplify" => form(
            "simplify",
            vec![
                Step::Sel("Selezionare le polilinee:", is_pl),
                Step::Num(s("Scostamento massimo ammesso"), 0.05),
            ],
            |st, a| {
                let tol = a[1].num();
                let mut via = 0;
                st.checkpoint("Semplifica");
                for id in a[0].sel() {
                    if let Some(Entity {
                        geom: Geom::Polyline { verts, .. },
                        ..
                    }) = st.doc.get_mut(*id)
                    {
                        if verts.iter().any(|v| v.bulge != 0.0) {
                            continue;
                        }
                        let pts: Vec<P2> = verts.iter().map(|v| v.p).collect();
                        let keep = douglas_peucker(&pts, tol);
                        via += pts.len() - keep.len();
                        *verts = keep.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect();
                    }
                }
                st.msg(format!("Tolti {via} vertici."));
            },
        ),
        "densify" => form(
            "densify",
            vec![
                Step::Sel("Selezionare le polilinee:", is_pl),
                Step::Num(s("Passo"), 1.0),
            ],
            |st, a| {
                let step = a[1].num().max(1e-9);
                st.checkpoint("Densifica");
                let mut n = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get(*id) else { continue };
                    let Geom::Polyline { closed, width, .. } = e.geom.clone() else {
                        continue;
                    };
                    let pts = densify(&e.geom, step);
                    if let Some(e) = st.doc.get_mut(*id) {
                        n += 1;
                        e.geom = Geom::Polyline {
                            verts: pts.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(),
                            closed,
                            width,
                        };
                    }
                }
                st.msg(format!("Densificate {n} polilinee."));
            },
        ),
        "reverse" => form(
            "reverse",
            vec![Step::Sel(
                "Selezionare linee, polilinee o archi da invertire:",
                |g| {
                    matches!(
                        g,
                        Geom::Line { .. }
                            | Geom::Polyline { .. }
                            | Geom::Arc { .. }
                            | Geom::Spline { .. }
                    )
                },
            )],
            |st, a| {
                st.checkpoint("Inverti");
                for id in a[0].sel() {
                    if let Some(e) = st.doc.get_mut(*id) {
                        e.geom = reversed(&e.geom);
                    }
                }
                st.msg(format!("Invertiti {} oggetti.", a[0].sel().len()));
            },
        ),
        "multioffset" => form(
            "multioffset",
            vec![
                Step::Sel("Selezionare gli oggetti da sdoppiare:", |g| {
                    matches!(
                        g,
                        Geom::Line { .. }
                            | Geom::Polyline { .. }
                            | Geom::Arc { .. }
                            | Geom::Circle { .. }
                    )
                }),
                Step::Num(s("Distanza fra le copie"), 1.0),
                Step::Num(s("Quante copie per lato"), 1.0),
                Step::Kw(
                    s("Da che parte"),
                    vec![("E", "Entrambe"), ("S", "Sinistra"), ("D", "Destra")],
                    "E",
                ),
            ],
            |st, a| {
                let (d, n) = (a[1].num(), a[2].num().round().max(1.0) as usize);
                let side = a[3].text().to_string();
                st.checkpoint("Offset multiplo");
                let mut made = 0;
                for id in a[0].sel() {
                    let Some(e) = st.doc.get(*id).cloned() else {
                        continue;
                    };
                    let Some((p, dir)) = mid_and_dir(&e.geom) else {
                        continue;
                    };
                    let left = p + dir.perp() * 1e-3;
                    let right = p - dir.perp() * 1e-3;
                    for k in 1..=n {
                        for (sd, pt) in [("S", left), ("D", right)] {
                            if side != "E" && side != sd {
                                continue;
                            }
                            if let Some(g) = gbcad_core::modify::offset(&e.geom, d * k as f64, pt) {
                                st.doc.add_with(g, e.props.clone());
                                made += 1;
                            }
                        }
                    }
                }
                st.msg(format!("Create {made} parallele."));
            },
        ),
        "inout" => form(
            "inout",
            vec![
                Step::Pick("Selezionare la polilinea chiusa di confine:", |g| {
                    matches!(g, Geom::Polyline { closed: true, .. } | Geom::Circle { .. })
                }),
                Step::Kw(s("Eliminare"), vec![("D", "Dentro"), ("F", "Fuori")], "D"),
                Step::Kw(
                    s("Quali oggetti"),
                    vec![
                        ("P", "Punti"),
                        ("T", "Testi"),
                        ("B", "Blocchi"),
                        ("C", "Cerchi"),
                        ("O", "Ogni tipo"),
                    ],
                    "O",
                ),
            ],
            |st, a| {
                let Some(b) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else {
                    return;
                };
                let poly: Vec<P2> = tess::tessellate(&b, 0.01).into_iter().flatten().collect();
                let inside = a[1].text() == "D";
                let what = a[2].text().to_string();
                let bid = a[0].id();
                let del: Vec<EntityId> = st
                    .doc
                    .ents()
                    .iter()
                    .filter(|e| e.id != bid && !st.doc.is_locked(e))
                    .filter_map(|e| {
                        let p = match (&e.geom, what.as_str()) {
                            (Geom::Point { p, .. }, "P" | "O") => *p,
                            (Geom::Text { p, .. } | Geom::MText { p, .. }, "T" | "O") => *p,
                            (Geom::Insert { p, .. }, "B" | "O") => *p,
                            (Geom::Circle { c, .. }, "C" | "O") => *c,
                            (g, "O") => st
                                .doc
                                .entity_bbox(&Entity {
                                    id: 0,
                                    props: e.props.clone(),
                                    geom: g.clone(),
                                })
                                .center(),
                            _ => return None,
                        };
                        (geom::point_in_poly(p, &poly) == inside).then_some(e.id)
                    })
                    .collect();
                if del.is_empty() {
                    st.msg("Nessun oggetto da eliminare.");
                    return;
                }
                st.checkpoint("Elimina dentro/fuori");
                let n = st.doc.remove(&del);
                st.msg(format!(
                    "Eliminati {n} oggetti {}.",
                    if inside {
                        "dentro il confine"
                    } else {
                        "fuori dal confine"
                    }
                ));
            },
        ),
        "bestfit" => form(
            "bestfit",
            vec![Step::Sel(
                "Selezionare punti, cerchi, linee o polilinee:",
                any,
            )],
            |st, a| {
                let mut pts = Vec::new();
                for id in a[0].sel() {
                    match st.doc.get(*id).map(|e| &e.geom) {
                        Some(Geom::Point { p, .. }) => pts.push(*p),
                        Some(Geom::Circle { c, .. }) => pts.push(*c),
                        Some(Geom::Line { a, b }) => pts.extend([*a, *b]),
                        Some(Geom::Polyline { verts, .. }) => pts.extend(verts.iter().map(|v| v.p)),
                        _ => {}
                    }
                }
                let Some((p, q)) = best_fit(&pts) else {
                    st.msg("Servono almeno due punti distinti.");
                    return;
                };
                st.checkpoint("Retta di miglior adattamento");
                st.add(Geom::Line { a: p, b: q });
                st.msg(format!(
                    "Retta su {} punti, inclinata di {:.2}°.",
                    pts.len(),
                    geom::deg((q - p).angle())
                ));
            },
        ),
        "lengths" => form(
            "lengths",
            vec![Step::Sel(
                "Selezionare linee, polilinee, archi o cerchi:",
                |g| {
                    matches!(
                        g,
                        Geom::Line { .. }
                            | Geom::Polyline { .. }
                            | Geom::Arc { .. }
                            | Geom::Circle { .. }
                            | Geom::Spline { .. }
                            | Geom::Ellipse { .. }
                    )
                },
            )],
            |st, a| {
                let mut csv = String::from("Tipo;Livello;Lunghezza\n");
                let mut tot = 0.0;
                for id in a[0].sel() {
                    if let Some(e) = st.doc.get(*id) {
                        let l = e.geom.length();
                        tot += l;
                        csv.push_str(&format!(
                            "{};{};{:.3}\n",
                            e.geom.kind_name(),
                            e.props.layer,
                            l
                        ));
                    }
                }
                csv.push_str(&format!("TOTALE;;{tot:.3}\n"));
                st.msg(format!(
                    "Lunghezza totale di {} oggetti: {tot:.3}",
                    a[0].sel().len()
                ));
                st.export_text = Some(("lunghezze.csv".into(), csv));
                st.msg("Digitare ESPORTA per salvare l'elenco in CSV.");
            },
        ),
        "exporttext" => form("exporttext", vec![], |st, _| {
            if st.export_text.is_some() {
                st.file_request = Some(crate::FileRequest::ExportText);
            } else {
                st.msg("Niente da esportare.");
            }
        }),
        "alignleft" => form(
            "alignleft",
            vec![Step::Sel("Selezionare i testi da incolonnare:", |g| {
                matches!(g, Geom::Text { .. } | Geom::MText { .. })
            })],
            |st, a| {
                let xs: Vec<(EntityId, f64)> = a[0]
                    .sel()
                    .iter()
                    .filter_map(|i| st.doc.get(*i))
                    .map(|e| (e.id, st.doc.entity_bbox(e).min.x))
                    .collect();
                if xs.len() < 2 {
                    st.msg("Servono almeno due testi.");
                    return;
                }
                let x0 = xs.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
                st.checkpoint("Incolonna testi");
                for (id, x) in &xs {
                    if let Some(e) = st.doc.get_mut(*id) {
                        e.geom = e.geom.transformed(&Affine::translate(p2(x0 - x, 0.0)));
                    }
                }
                st.msg(format!(
                    "Incolonnati {} testi sul bordo sinistro.",
                    xs.len()
                ));
            },
        ),
        _ => return None,
    })
}

pub fn is_pl(g: &Geom) -> bool {
    matches!(g, Geom::Polyline { .. })
}

/// Propone un testo da salvare su file (CSV, rapporti): l'interfaccia apre la finestra Salva.
pub fn export(st: &mut State, name: &str, text: String) {
    st.export_text = Some((name.to_string(), text));
    st.file_request = Some(crate::FileRequest::ExportText);
}

fn lay_set(st: &mut State, ids: &[EntityId], f: fn(&mut Layer), what: &str) {
    let mut names: Vec<String> = ids
        .iter()
        .filter_map(|i| st.doc.get(*i))
        .map(|e| e.props.layer.clone())
        .collect();
    names.sort();
    names.dedup();
    st.checkpoint("Livelli");
    for n in &names {
        if let Some(l) = st.doc.layer_mut(n) {
            f(l);
        }
    }
    st.msg(format!("Livelli {what}: {}", names.join(", ")));
}

fn move_layers(doc: &mut Document, src: &[String], dest: &str) -> usize {
    let mut n = 0;
    let has = |l: &str| src.iter().any(|s| s.eq_ignore_ascii_case(l));
    let mut fix = |v: &mut Vec<Entity>| {
        for e in v.iter_mut() {
            if has(&e.props.layer) {
                e.props.layer = dest.to_string();
                n += 1;
            }
        }
    };
    fix(&mut doc.model);
    for l in &mut doc.layouts {
        fix(&mut l.entities);
    }
    for b in doc.blocks.values_mut() {
        fix(&mut b.entities);
    }
    n
}

fn lay_delete(st: &mut State, name: &str) {
    let name = name.trim();
    let Some(real) = st.doc.layer(name).map(|l| l.name.clone()) else {
        st.msg(format!("Livello \"{name}\" non trovato."));
        return;
    };
    if real == "0"
        || real.eq_ignore_ascii_case("Defpoints")
        || real.eq_ignore_ascii_case(&st.doc.current_layer)
    {
        st.msg("Non si possono eliminare il livello 0, Defpoints o quello corrente.");
        return;
    }
    st.checkpoint("Elimina livello");
    let is = |e: &Entity| e.props.layer.eq_ignore_ascii_case(&real);
    let n0 = st.doc.model.len()
        + st.doc
            .layouts
            .iter()
            .map(|l| l.entities.len())
            .sum::<usize>();
    st.doc.model.retain(|e| !is(e));
    for l in &mut st.doc.layouts {
        l.entities.retain(|e| !is(e));
    }
    for b in st.doc.blocks.values_mut() {
        b.entities.retain(|e| !is(e));
    }
    let n = n0
        - st.doc.model.len()
        - st.doc
            .layouts
            .iter()
            .map(|l| l.entities.len())
            .sum::<usize>();
    st.doc.layers.retain(|l| l.name != real);
    st.msg(format!("Eliminato il livello \"{real}\" con {n} oggetti."));
}

fn target_vp(st: &mut State) -> Option<EntityId> {
    let found = st.active_vp.or_else(|| {
        // senza MSPAZIO: la sola finestra del layout corrente
        let vps: Vec<EntityId> = st
            .doc
            .ents()
            .iter()
            .filter(|e| matches!(e.geom, Geom::Viewport { .. }))
            .map(|e| e.id)
            .collect();
        (vps.len() == 1).then(|| vps[0])
    });
    if found.is_none() {
        st.msg("Serve una finestra: in un layout fare doppio clic dentro la finestra (MSPAZIO) e ridare il comando.");
    }
    found
}

/// `*` e `?` come in AutoCAD.
pub fn wildcard(pat: &str, s: &str) -> bool {
    fn m(p: &[char], s: &[char]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some('*'), _) => m(&p[1..], s) || (!s.is_empty() && m(p, &s[1..])),
            (Some('?'), Some(_)) => m(&p[1..], &s[1..]),
            (Some(a), Some(b)) if a == b => m(&p[1..], &s[1..]),
            _ => false,
        }
    }
    pat.split(',').any(|p| {
        m(
            &p.trim().chars().collect::<Vec<_>>(),
            &s.chars().collect::<Vec<_>>(),
        )
    })
}

/* ---------- SFOGLIA LIVELLI ---------- */

#[derive(Default)]
struct LayWalk {
    before: Vec<(String, bool)>,
    i: usize,
}

impl LayWalk {
    fn show(&self, st: &mut State) {
        let n = st.doc.layers.len();
        let i = self.i % n.max(1);
        for (k, l) in st.doc.layers.iter_mut().enumerate() {
            l.on = k == i;
        }
        let name = st.doc.layers[i].name.clone();
        let cnt = st
            .doc
            .model
            .iter()
            .filter(|e| e.props.layer.eq_ignore_ascii_case(&name))
            .count();
        st.ask(
            Want::Value,
            &format!("Livello {}/{n}: \"{name}\" ({cnt} oggetti)", i + 1),
        );
        st.kw(&[
            ("S", "Successivo"),
            ("P", "Precedente"),
            ("T", "Tieni così"),
            ("R", "Ripristina"),
        ]);
    }
    fn restore(&self, st: &mut State) {
        for (n, on) in &self.before {
            if let Some(l) = st.doc.layer_mut(n) {
                l.on = *on;
            }
        }
    }
}

impl Command for LayWalk {
    fn name(&self) -> &'static str {
        "laywalk"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.layers.is_empty() {
            return Flow::Done;
        }
        self.before = st
            .doc
            .layers
            .iter()
            .map(|l| (l.name.clone(), l.on))
            .collect();
        self.show(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let n = st.doc.layers.len().max(1);
        match inp {
            Input::Keyword(k) if k == "P" => {
                self.i = (self.i + n - 1) % n;
                self.show(st);
            }
            Input::Keyword(k) if k == "T" => return Flow::Done,
            Input::Keyword(k) if k == "R" => {
                self.restore(st);
                return Flow::Done;
            }
            Input::Keyword(_) | Input::Enter => {
                if inp == Input::Enter && self.i + 1 >= n {
                    self.restore(st);
                    return Flow::Done;
                }
                self.i = (self.i + 1) % n;
                self.show(st);
            }
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------- geometria di servizio ---------- */

pub fn douglas_peucker(pts: &[P2], tol: f64) -> Vec<P2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (mut idx, mut dmax) = (0, 0.0);
        for i in a + 1..b {
            let d = geom::seg_dist(pts[i], pts[a], pts[b]);
            if d > dmax {
                (idx, dmax) = (i, d);
            }
        }
        if dmax > tol {
            keep[idx] = true;
            stack.push((a, idx));
            stack.push((idx, b));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

pub fn densify(g: &Geom, step: f64) -> Vec<P2> {
    let path: Vec<P2> = tess::tessellate(g, step / 20.0)
        .into_iter()
        .flatten()
        .collect();
    let mut out = vec![];
    for w in path.windows(2) {
        let l = w[0].dist(w[1]);
        let k = (l / step).ceil().max(1.0) as usize;
        for i in 0..k {
            out.push(w[0].lerp(w[1], i as f64 / k as f64));
        }
    }
    if let Some(l) = path.last() {
        out.push(*l);
    }
    if let Geom::Polyline { closed: true, .. } = g {
        if out.len() > 1 && out[0].approx_eq(*out.last().unwrap(), 1e-9) {
            out.pop();
        }
    }
    out.dedup_by(|a, b| a.approx_eq(*b, 1e-12));
    out
}

pub fn reversed(g: &Geom) -> Geom {
    match g {
        Geom::Line { a, b } => Geom::Line { a: *b, b: *a },
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            let n = verts.len();
            let mut v: Vec<Vertex> = verts
                .iter()
                .rev()
                .map(|v| Vertex { p: v.p, bulge: 0.0 })
                .collect();
            // il bulge del segmento i→i+1 diventa quello del segmento invertito, col segno cambiato
            for i in 0..n {
                let src = if *closed {
                    (2 * n - 2 - i) % n
                } else {
                    n.wrapping_sub(2).wrapping_sub(i)
                };
                if src < n && (i + 1 < n || *closed) {
                    v[i].bulge = -verts[src].bulge;
                }
            }
            Geom::Polyline {
                verts: v,
                closed: *closed,
                width: *width,
            }
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => {
            let m = knots.last().copied().unwrap_or(1.0) + knots.first().copied().unwrap_or(0.0);
            Geom::Spline {
                degree: *degree,
                ctrl: ctrl.iter().rev().copied().collect(),
                knots: knots.iter().rev().map(|k| m - k).collect(),
                fit: fit.iter().rev().copied().collect(),
                closed: *closed,
            }
        }
        g => g.clone(),
    }
}

fn mid_and_dir(g: &Geom) -> Option<(P2, P2)> {
    let pl: Vec<P2> = tess::tessellate(g, 0.01).into_iter().next()?;
    let i = pl.len() / 2;
    let (a, b) = if i + 1 < pl.len() {
        (pl[i], pl[i + 1])
    } else {
        (pl[i - 1], pl[i])
    };
    Some((a.lerp(b, 0.5), (b - a).norm()))
}

pub fn best_fit(pts: &[P2]) -> Option<(P2, P2)> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let c = pts.iter().fold(P2::ZERO, |s, p| s + *p) * (1.0 / n);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in pts {
        let d = *p - c;
        sxx += d.x * d.x;
        sxy += d.x * d.y;
        syy += d.y * d.y;
    }
    if sxx + syy < 1e-18 {
        return None;
    }
    let ang = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let dir = P2::polar(1.0, ang);
    let ts: Vec<f64> = pts.iter().map(|p| (*p - c).dot(dir)).collect();
    let (t0, t1) = (
        ts.iter().copied().fold(f64::INFINITY, f64::min),
        ts.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    Some((c + dir * t0, c + dir * t1))
}

/// OVERKILL: via i duplicati (stessa geometria entro la tolleranza e stesse proprietà) e unisce
/// le linee sovrapposte o in prolungamento sulla stessa retta. Restituisce (eliminati, uniti).
pub fn overkill(doc: &mut Document, ids: &[EntityId], tol: f64, merge: bool) -> (usize, usize) {
    let cand: Vec<Entity> = if ids.is_empty() {
        doc.ents().clone()
    } else {
        ids.iter().filter_map(|i| doc.get(*i).cloned()).collect()
    };
    let sig = |e: &Entity| -> Vec<i64> {
        let q = |v: f64| (v / tol.max(1e-9)).round() as i64;
        let mut s: Vec<i64> = match &e.geom {
            // una linea è la stessa anche percorsa al contrario
            Geom::Line { a, b } => {
                let (a, b) = if (a.x, a.y) <= (b.x, b.y) {
                    (a, b)
                } else {
                    (b, a)
                };
                vec![1, q(a.x), q(a.y), q(b.x), q(b.y)]
            }
            g => {
                let mut v = vec![2];
                for pl in tess::tessellate(g, 0.01) {
                    for p in pl {
                        v.push(q(p.x));
                        v.push(q(p.y));
                    }
                }
                v.push(g.dxf_name().len() as i64);
                v
            }
        };
        s.extend(e.props.layer.to_uppercase().bytes().map(|b| b as i64));
        s
    };
    let mut seen = std::collections::HashSet::new();
    let mut del = Vec::new();
    for e in &cand {
        if matches!(
            e.geom,
            Geom::Text { .. } | Geom::MText { .. } | Geom::Insert { .. }
        ) {
            // anche testi e blocchi: stessa posizione e stesso contenuto
            let k = format!("{:?}{}", e.geom, e.props.layer);
            if !seen.insert(vec![k.len() as i64, k.bytes().map(|b| b as i64).sum()]) {
                del.push(e.id);
            }
            continue;
        }
        if !seen.insert(sig(e)) {
            del.push(e.id);
        }
    }
    let mut merged = 0;
    if !del.is_empty() || merge {
        doc.remove(&del);
    }
    if merge {
        // linee collineari che si toccano o si sovrappongono
        loop {
            let lines: Vec<(EntityId, P2, P2, String)> = doc
                .ents()
                .iter()
                .filter(|e| ids.is_empty() || ids.contains(&e.id))
                .filter_map(|e| match e.geom {
                    Geom::Line { a, b } => Some((e.id, a, b, e.props.layer.clone())),
                    _ => None,
                })
                .collect();
            let mut found = None;
            'o: for i in 0..lines.len() {
                for j in i + 1..lines.len() {
                    let (ia, a1, a2, la) = &lines[i];
                    let (ib, b1, b2, lb) = &lines[j];
                    if la != lb {
                        continue;
                    }
                    let d = (*a2 - *a1).norm();
                    if geom::seg_dist(*b1, *a1 + d * -1e9, *a2 + d * 1e9) > tol
                        || geom::seg_dist(*b2, *a1 + d * -1e9, *a2 + d * 1e9) > tol
                    {
                        continue;
                    }
                    let t = |p: P2| (p - *a1).dot(d);
                    let (s0, s1) = (0.0, t(*a2));
                    let (u0, u1) = (t(*b1).min(t(*b2)), t(*b1).max(t(*b2)));
                    if u0 > s1 + tol || u1 < s0 - tol {
                        continue;
                    }
                    let lo = s0.min(u0);
                    let hi = s1.max(u1);
                    found = Some((*ia, *ib, *a1 + d * lo, *a1 + d * hi));
                    break 'o;
                }
            }
            let Some((ia, ib, p, q)) = found else { break };
            if let Some(e) = doc.get_mut(ia) {
                e.geom = Geom::Line { a: p, b: q };
            }
            doc.remove(&[ib]);
            merged += 1;
        }
    }
    (del.len(), merged)
}

/// TAGLIATUTTO: taglia tutto quello che attraversa il bordo, dal lato indicato.
fn extrim(st: &mut State, bid: EntityId, side: P2) {
    let Some(b) = st.doc.get(bid).map(|e| e.geom.clone()) else {
        return;
    };
    let poly: Vec<P2> = tess::tessellate(&b, 0.01).into_iter().flatten().collect();
    let closed = matches!(
        b,
        Geom::Circle { .. } | Geom::Polyline { closed: true, .. } | Geom::Ellipse { .. }
    );
    let side_in = closed && geom::point_in_poly(side, &poly);
    // per un bordo aperto: lato = segno del prodotto vettoriale rispetto al tratto più vicino
    let side_of = |p: P2| -> bool {
        if closed {
            return geom::point_in_poly(p, &poly) == side_in;
        }
        let near = |q: P2| {
            poly.windows(2)
                .min_by(|x, y| {
                    geom::seg_dist(q, x[0], x[1]).total_cmp(&geom::seg_dist(q, y[0], y[1]))
                })
                .map(|w| (w[1] - w[0]).cross(q - w[0]) > 0.0)
                .unwrap_or(false)
        };
        near(p) == near(side)
    };
    let targets: Vec<Entity> = st
        .doc
        .ents()
        .iter()
        .filter(|e| e.id != bid && !st.doc.is_locked(e) && st.doc.is_visible(e))
        .cloned()
        .collect();
    let mut changes: Vec<(EntityId, Vec<Geom>)> = vec![];
    for e in &targets {
        let xs = gbcad_core::intersect::geom_intersections(&e.geom, &b);
        if xs.is_empty() {
            continue;
        }
        // si taglia a pezzi ogni oggetto e si tengono solo quelli dal lato giusto
        let mut pieces = vec![e.geom.clone()];
        for x in &xs {
            let mut next = vec![];
            for g in pieces {
                match gbcad_core::modify::break_between(&g, *x, *x) {
                    Some(v) if v.len() > 1 => next.extend(v),
                    _ => next.push(g),
                }
            }
            pieces = next;
        }
        let keep: Vec<Geom> = pieces
            .into_iter()
            .filter(|g| {
                let pl: Vec<P2> = tess::tessellate(g, 0.01).into_iter().flatten().collect();
                let m = pl.get(pl.len() / 2).copied().unwrap_or(P2::ZERO);
                !side_of(m)
            })
            .collect();
        changes.push((e.id, keep));
    }
    if changes.is_empty() {
        st.msg("Nessun oggetto attraversa il bordo.");
        return;
    }
    st.checkpoint("Taglia tutto");
    let n = changes.len();
    for (id, keep) in changes {
        let props = st.doc.get(id).map(|e| e.props.clone()).unwrap_or_default();
        st.doc.remove(&[id]);
        for g in keep {
            st.doc.add_with(g, props.clone());
        }
    }
    st.msg(format!("Tagliati {n} oggetti."));
}

#[allow(dead_code)]
fn unused(_: Ans) {}
