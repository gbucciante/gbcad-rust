//! Express Tools di AutoCAD che mancavano: FLATTEN, MPEDIT, MSTRETCH, EXOFFSET, BTRIM, BEXTEND,
//! MOCORO, CDORDER, SUPERHATCH, TCOUNT, TFRAMES, TEXTMASK/TEXTUNMASK, RTEXT (con DIESEL),
//! LAYUNISO, COPYTOLAYER, GETSEL, EXCHPROP, BSCALE, GATTE, ATTOUT/ATTIN, BLOCKTOXREF, XLIST,
//! REVERT, SAVEALL, CLOSEALL, QQUIT, REDIR, VPSYNC, RTUCS, QLATTACH/QLATTACHSET/QLDETACHSET,
//! MKLTYPE, MKSHAPE, EXPLAN, EXPRESSTOOLS. Nomi, richieste e opzioni come in AutoCAD.

use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{any, form, Ans, Step};
use crate::{Command, FileRequest, Flow, Input, State, Want};

fn s(t: &str) -> String {
    t.to_string()
}
fn is_curve(g: &Geom) -> bool {
    matches!(g, Geom::Line { .. } | Geom::Arc { .. } | Geom::Circle { .. } | Geom::Polyline { .. } | Geom::Ellipse { .. } | Geom::Spline { .. })
}
fn is_text(g: &Geom) -> bool {
    matches!(g, Geom::Text { .. } | Geom::MText { .. })
}
fn is_ins(g: &Geom) -> bool {
    matches!(g, Geom::Insert { .. })
}
fn is_att_ins(g: &Geom) -> bool {
    matches!(g, Geom::Insert { attrs, .. } if !attrs.is_empty())
}
fn is_vp(g: &Geom) -> bool {
    matches!(g, Geom::Viewport { .. })
}
fn is_closed(g: &Geom) -> bool {
    matches!(g, Geom::Circle { .. } | Geom::Polyline { closed: true, .. } | Geom::Spline { closed: true, .. }) || matches!(g, Geom::Ellipse { t0, t1, .. } if (t1 - t0).abs() >= std::f64::consts::TAU - 1e-9)
}

/// Selezione: la preselezione se c'è, altrimenti la richiesta (come `begin_selection` di modify).
fn begin_sel(st: &mut State, prompt: &str) -> Option<Vec<EntityId>> {
    if !st.sel.is_empty() {
        let ids = st.editable_sel();
        if !ids.is_empty() {
            return Some(ids);
        }
    }
    st.ask(Want::Selection, prompt);
    None
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "flatten" => form(
            "flatten",
            vec![Step::Sel("Selezionare gli oggetti da convertire in 2D:", any), Step::Kw(s("Rimuovere le linee nascoste?"), vec![("S", "Sì"), ("N", "No")], "N")],
            |st, a| flatten(st, a[0].sel(), a[1].text() == "S"),
        ),
        "mpedit" => Box::<MPedit>::default(),
        "mstretch" => Box::<MStretch>::default(),
        "exoffset" => form(
            "exoffset",
            vec![
                Step::Sel("Selezionare gli oggetti da sfalsare:", is_curve),
                Step::Lazy(|st, _| Some(Step::Num(s("Specificare la distanza di offset"), st.vars.offset_dist.unwrap_or(1.0)))),
                Step::Kw(s("Livello delle copie"), vec![("C", "Corrente"), ("O", "Origine")], "O"),
                Step::Kw(s("Cancellare l'oggetto di origine dopo l'offset?"), vec![("S", "Sì"), ("N", "No")], "N"),
                Step::Point(s("Specificare un punto sul lato da sfalsare")),
            ],
            |st, a| {
                let d = a[1].num().abs();
                st.vars.offset_dist = Some(d);
                let cur = st.doc.current_layer.clone();
                let mut made = vec![];
                for id in a[0].sel() {
                    let Some(e) = st.doc.get(*id).cloned() else { continue };
                    if let Some(g) = modify::offset(&e.geom, d, a[4].pt()) {
                        let mut p = e.props.clone();
                        if a[2].text() == "C" {
                            p.layer = cur.clone();
                        }
                        made.push((g, p));
                    }
                }
                if made.is_empty() {
                    st.msg("Nessun offset possibile con questa distanza.");
                    return;
                }
                st.checkpoint("EXOFFSET");
                let n = made.len();
                for (g, p) in made {
                    st.doc.add_with(g, p);
                }
                if a[3].text() == "S" {
                    st.doc.remove(a[0].sel());
                }
                st.msg(format!("{n} oggetti sfalsati di {}.", fmt(d)));
            },
        ),
        "btrim" => Box::new(BTrim { extend: false, cut: None }),
        "bextend" => Box::new(BTrim { extend: true, cut: None }),
        "mocoro" => Box::<Mocoro>::default(),
        "cdorder" => form(
            "cdorder",
            vec![
                Step::Sel("Selezionare gli oggetti:", any),
                Step::Lazy(|st, a| {
                    let mut c: Vec<u8> = a[0].sel().iter().filter_map(|i| st.doc.get(*i)).filter_map(|e| st.doc.aci_of(e)).collect();
                    c.sort();
                    c.dedup();
                    Some(Step::Text(s("Ordine dei colori, il primo sta sopra (numeri ACI separati da virgole)"), c.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")))
                }),
                Step::Kw(s("Disporre gli oggetti ordinati"), vec![("P", "Primo piano"), ("S", "Secondo piano")], "P"),
            ],
            |st, a| {
                let order: Vec<u8> = a[1].text().split(',').filter_map(|x| x.trim().parse().ok()).collect();
                let ids = a[0].sel().to_vec();
                let rank = |e: &Entity, d: &Document| d.aci_of(e).and_then(|c| order.iter().position(|o| *o == c)).unwrap_or(order.len());
                st.checkpoint("CDORDER");
                let doc_snapshot = st.doc.clone();
                let all = std::mem::take(st.doc.ents_mut());
                let set: std::collections::HashSet<EntityId> = ids.iter().copied().collect();
                let (mut moved, rest): (Vec<Entity>, Vec<Entity>) = all.into_iter().partition(|e| set.contains(&e.id));
                // il primo colore va disegnato per ultimo (sta sopra)
                moved.sort_by_key(|e| std::cmp::Reverse(rank(e, &doc_snapshot)));
                let n = moved.len();
                *st.doc.ents_mut() = if a[2].text() == "P" { rest.into_iter().chain(moved).collect() } else { moved.into_iter().chain(rest).collect() };
                st.msg(format!("{n} oggetti ordinati per colore."));
            },
        ),
        "superhatch" => form(
            "superhatch",
            vec![
                Step::Pick("Selezionare il contorno chiuso da riempire:", is_closed),
                Step::Kw(s("Tipo di motivo"), vec![("B", "Blocco"), ("W", "Wipeout")], "B"),
                Step::Lazy(|st, a| {
                    (a[1].text() == "B").then(|| {
                        let def = if st.doc.blocks.contains_key(&st.vars.insert_name) { st.vars.insert_name.clone() } else { st.doc.blocks.iter().find(|(_, b)| b.xref.is_none() && !b.name.starts_with('*')).map(|(n, _)| n.clone()).unwrap_or_default() };
                        Step::Text(s("Nome del blocco da usare come motivo"), def)
                    })
                }),
                Step::Lazy(|_, a| (a[1].text() == "B").then(|| Step::Num(s("Fattore di scala"), 1.0))),
                Step::Lazy(|_, a| (a[1].text() == "B").then(|| Step::Num(s("Angolo di rotazione"), 0.0))),
            ],
            superhatch,
        ),
        "tcount" => form(
            "tcount",
            vec![
                Step::Sel("Selezionare i testi da numerare:", is_text),
                Step::Kw(s("Ordinare gli oggetti selezionati per"), vec![("X", "X"), ("Y", "Y"), ("S", "Selezione")], "Y"),
                Step::Text(s("Specificare numero iniziale e incremento (Inizio,incremento)"), s("1,1")),
                Step::Kw(s("Posizionare i numeri nel testo"), vec![("S", "Sovrascrivi"), ("P", "Prefisso"), ("U", "sUffisso"), ("T", "Trova e sostituisci")], "P"),
                Step::Lazy(|_, a| (a[3].text() == "T").then(|| Step::Text(s("Testo da cercare e sostituire col numero"), String::new()))),
            ],
            tcount,
        ),
        "tframes" => form("tframes", vec![], |st, _| {
            st.checkpoint("TFRAMES");
            st.vars.wipeout_frame = !st.vars.wipeout_frame;
            let on = st.vars.wipeout_frame;
            for e in st.doc.ents_mut() {
                if let Geom::Wipeout { frame, .. } = &mut e.geom {
                    *frame = on;
                }
            }
            st.msg(if on { "Cornici di wipeout e maschere attivate." } else { "Cornici di wipeout e maschere disattivate." });
        }),
        "textmask" => form(
            "textmask",
            vec![Step::Sel("Selezionare il testo o il testo multilinea da mascherare:", is_text), Step::Num(s("Fattore di offset della maschera (rispetto all'altezza del testo)"), 0.35)],
            |st, a| textmask(st, a[0].sel(), a[1].num()),
        ),
        "textunmask" => form("textunmask", vec![Step::Sel("Selezionare il testo da cui togliere la maschera:", is_text)], |st, a| {
            let ids = a[0].sel().to_vec();
            let gs: Vec<Group> = st.doc.groups.iter().filter(|g| g.name.starts_with("TEXTMASK") && g.ids.iter().any(|i| ids.contains(i))).cloned().collect();
            if gs.is_empty() {
                st.msg("Nessun testo mascherato selezionato.");
                return;
            }
            st.checkpoint("TEXTUNMASK");
            let wipes: Vec<EntityId> = gs.iter().flat_map(|g| g.ids.iter().copied()).filter(|i| matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Wipeout { .. }))).collect();
            st.doc.remove(&wipes);
            st.doc.groups.retain(|g| !gs.contains(g));
            st.msg(format!("Tolta la maschera a {} testi.", gs.len()));
        }),
        "rtext" => form(
            "rtext",
            vec![
                Step::Kw(s("Immettere un'opzione"), vec![("F", "File"), ("D", "Diesel")], "D"),
                Step::Point(s("Specificare il punto iniziale del testo")),
                Step::Lazy(|_, a| (a[0].text() == "D").then(|| Step::Text(s("Espressione DIESEL"), s("$(getvar,dwgname)")))),
            ],
            |st, a| {
                let p = a[1].pt();
                if a[0].text() == "F" {
                    st.text_target = Some(("rtext", vec![p.x.to_string(), p.y.to_string()]));
                    st.file_request = Some(FileRequest::TextFile);
                    return;
                }
                let v = diesel(st, a[2].text());
                add_mtext(st, p, &v, "RTEXT");
                st.msg(format!("RTEXT: {v}"));
            },
        ),
        "layuniso" => form("layuniso", vec![], |st, _| match st.layiso_prev.take() {
            Some(ls) => {
                st.checkpoint("LAYUNISO");
                let n = ls.restore(&mut st.doc);
                st.msg(format!("Ripristinati {n} livelli com'erano prima di LAYISO."));
            }
            None => st.msg("Nessun LAYISO da annullare."),
        }),
        "copytolayer" => form(
            "copytolayer",
            vec![
                Step::Sel("Selezionare gli oggetti da copiare:", any),
                Step::Lazy(|st, _| Some(Step::Text(s("Specificare il livello di destinazione"), st.doc.current_layer.clone()))),
                Step::Kw(s("Spostare le copie?"), vec![("S", "Sì"), ("N", "No")], "N"),
                Step::Lazy(|_, a| (a[2].text() == "S").then(|| Step::Point(s("Specificare il punto base")))),
                Step::Lazy(|_, a| (a[2].text() == "S").then(|| Step::PointFrom(s("Specificare il secondo punto dello spostamento"), 3))),
            ],
            |st, a| {
                let dest = a[1].text().trim().to_string();
                if dest.is_empty() {
                    return;
                }
                let d = if a[2].text() == "S" { a[4].pt() - a[3].pt() } else { P2::ZERO };
                st.checkpoint("COPYTOLAYER");
                let dest = st.doc.ensure_layer(&dest).name.clone();
                let m = Affine::translate(d);
                let mut new = vec![];
                for id in a[0].sel() {
                    let Some(mut e) = st.doc.get(*id).cloned() else { continue };
                    e.props.layer = dest.clone();
                    e.geom = e.geom.transformed(&m);
                    new.push(st.doc.add_entity(e));
                }
                st.msg(format!("{} oggetti copiati sul livello \"{dest}\".", new.len()));
            },
        ),
        "getsel" => form(
            "getsel",
            vec![Step::Text(s("Livello degli oggetti da selezionare (* = tutti)"), s("*")), Step::Text(s("Tipo di oggetto da selezionare (* = tutti; per esempio LINE, CIRCLE, TEXT, INSERT)"), s("*"))],
            |st, a| {
                let lay = a[0].text().to_uppercase();
                let typ = a[1].text().to_uppercase();
                let ids: Vec<EntityId> = st
                    .doc
                    .ents()
                    .iter()
                    .filter(|e| st.doc.is_visible(e))
                    .filter(|e| crate::tools::wildcard(&lay, &e.props.layer.to_uppercase()))
                    .filter(|e| crate::tools::wildcard(&typ, e.geom.dxf_name()) || crate::tools::wildcard(&typ, &e.geom.kind_name().to_uppercase()) || (typ == "POLYLINE" && e.geom.dxf_name() == "LWPOLYLINE"))
                    .map(|e| e.id)
                    .collect();
                st.msg(format!("{} oggetti selezionati (si usano come preselezione per il comando successivo).", ids.len()));
                st.sel = ids;
            },
        ),
        "exchprop" => form(
            "exchprop",
            vec![
                Step::Sel("Selezionare gli oggetti:", any),
                Step::Kw(
                    s("Proprietà da cambiare"),
                    vec![("C", "Colore"), ("L", "Livello"), ("T", "Tipolinea"), ("S", "Scala tl"), ("P", "sPessore"), ("A", "Altezza testo"), ("E", "Elevazione")],
                    "C",
                ),
                Step::Lazy(|st, a| {
                    let def = match a[1].text() {
                        "C" => s("DALAYER"),
                        "L" => st.doc.current_layer.clone(),
                        "T" => s("DALAYER"),
                        "S" => s("1"),
                        "P" => s("DALAYER"),
                        "A" => fmt(st.doc.header.textsize),
                        _ => s("0"),
                    };
                    Some(Step::Text(s("Nuovo valore"), def))
                }),
            ],
            exchprop,
        ),
        "bscale" => form(
            "bscale",
            vec![Step::Sel("Selezionare i blocchi da scalare:", is_ins), Step::Kw(s("Tipo di scala"), vec![("A", "Assoluta"), ("R", "Relativa")], "R"), Step::Num(s("Specificare il fattore di scala"), 1.0)],
            |st, a| {
                let k = a[2].num();
                if k == 0.0 {
                    st.msg("Il fattore di scala non può essere zero.");
                    return;
                }
                st.checkpoint("BSCALE");
                let abs = a[1].text() == "A";
                let mut n = 0;
                for id in a[0].sel() {
                    if let Some(Entity { geom: Geom::Insert { sx, sy, .. }, .. }) = st.doc.get_mut(*id) {
                        if abs {
                            *sx = k * sx.signum();
                            *sy = k * sy.signum();
                        } else {
                            *sx *= k;
                            *sy *= k;
                        }
                        n += 1;
                    }
                }
                st.msg(format!("{n} blocchi scalati sul loro punto di inserimento."));
            },
        ),
        "gatte" => form(
            "gatte",
            vec![
                Step::Pick("Selezionare un blocco con attributi:", is_att_ins),
                Step::Lazy(|st, a| {
                    let tag = match st.doc.get(a[0].id()).map(|e| &e.geom) {
                        Some(Geom::Insert { attrs, .. }) => attrs.first().map(|x| x.0.clone()).unwrap_or_default(),
                        _ => String::new(),
                    };
                    Some(Step::Text(s("Etichetta dell'attributo"), tag))
                }),
                Step::Text(s("Nuovo valore per tutte le istanze"), String::new()),
            ],
            |st, a| {
                let Some(Geom::Insert { name, .. }) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else { return };
                let tag = a[1].text().to_uppercase();
                let val = a[2].text().to_string();
                st.checkpoint("GATTE");
                let mut n = 0;
                for e in all_ents_mut(&mut st.doc) {
                    if let Geom::Insert { name: nm, attrs, .. } = &mut e.geom {
                        if nm.eq_ignore_ascii_case(&name) {
                            for (t, v) in attrs.iter_mut() {
                                if t.to_uppercase() == tag {
                                    *v = val.clone();
                                    n += 1;
                                }
                            }
                        }
                    }
                }
                st.msg(format!("Blocco {name}: {n} attributi {tag} cambiati in \"{val}\"."));
            },
        ),
        "attout" => form("attout", vec![Step::Sel("Selezionare i blocchi con attributi:", is_att_ins)], |st, a| {
            let rows: Vec<(EntityId, String, Vec<(String, String)>)> = a[0]
                .sel()
                .iter()
                .filter_map(|i| st.doc.get(*i))
                .filter_map(|e| match &e.geom {
                    Geom::Insert { name, attrs, .. } => Some((e.id, name.clone(), attrs.clone())),
                    _ => None,
                })
                .collect();
            let mut tags: Vec<String> = vec![];
            for (_, _, at) in &rows {
                for (t, _) in at {
                    if !tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                        tags.push(t.to_uppercase());
                    }
                }
            }
            let mut out = format!("HANDLE\tBLOCKNAME\t{}\r\n", tags.join("\t"));
            for (id, name, at) in &rows {
                let vals: Vec<String> = tags.iter().map(|t| at.iter().find(|x| x.0.eq_ignore_ascii_case(t)).map(|x| x.1.clone()).unwrap_or_else(|| "<>".into())).collect();
                out.push_str(&format!("'{id:X}\t{name}\t{}\r\n", vals.join("\t")));
            }
            st.msg(format!("{} blocchi esportati con {} etichette.", rows.len(), tags.len()));
            crate::tools::export(st, "attributi.txt", out);
        }),
        "attin" => form("attin", vec![], |st, _| {
            st.text_target = Some(("attin", vec![]));
            st.file_request = Some(FileRequest::TextFile);
        }),
        "blocktoxref" => form(
            "blocktoxref",
            vec![Step::Pick("Selezionare il blocco da sostituire con un riferimento esterno:", |g| is_ins(g))],
            |st, a| {
                let Some(Geom::Insert { name, .. }) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else { return };
                if st.doc.blocks.get(&name).is_some_and(|b| b.xref.is_some()) {
                    st.msg(format!("\"{name}\" è già un riferimento esterno."));
                    return;
                }
                st.msg(format!("Scegliere il disegno da collegare al posto del blocco \"{name}\"."));
                st.text_target = Some(("blocktoxref", vec![name]));
                st.file_request = Some(FileRequest::XrefPick);
            },
        ),
        "xlist" => form("xlist", vec![Step::Pick("Selezionare l'oggetto annidato da elencare:", is_ins)], |st, a| {
            let (id, p) = match &a[0] {
                Ans::Pick(i, p) => (*i, *p),
                _ => return,
            };
            let Some(mut e) = st.doc.get(id).cloned() else { return };
            let mut block = String::new();
            for _ in 0..16 {
                let Geom::Insert { name, .. } = &e.geom else { break };
                block = name.clone();
                let Some(mut parts) = modify::explode(&st.doc, &e) else { break };
                for (k, q) in parts.iter_mut().enumerate() {
                    q.id = k as u64 + 1;
                }
                let Some(best) = snap::pick(&st.doc, &parts, p, 1e300) else { break };
                e = parts.swap_remove((best - 1) as usize);
            }
            let lt = e.props.linetype.clone().unwrap_or_else(|| "DALAYER".into());
            let txt = format!(
                "Oggetto: {}\nNome del blocco: {block}\nLivello: {}\nColore: {}\nTipo di linea: {lt}",
                e.geom.dxf_name(),
                e.props.layer,
                e.props.color.label()
            );
            for l in txt.lines() {
                st.msg(l.to_string());
            }
            st.alert = Some(txt);
        }),
        "revert" => form("revert", vec![], |st, _| st.file_request = Some(FileRequest::Revert)),
        "saveall" => form("saveall", vec![], |st, _| st.file_request = Some(FileRequest::Save)),
        "closeall" => form("closeall", vec![], |st, _| st.file_request = Some(FileRequest::New)),
        "qquit" => form("qquit", vec![], |st, _| st.file_request = Some(FileRequest::Quit)),
        "redir" => form(
            "redir",
            vec![Step::Lazy(|st, _| Some(Step::Text(format!("Modalità corrente: {}. Percorso vecchio da cercare", st.redir_mode), String::new()))), Step::Text(s("Percorso nuovo"), String::new())],
            |st, a| {
                let (old, new) = (a[0].text().to_string(), a[1].text().to_string());
                if old.is_empty() {
                    return;
                }
                let mode = st.redir_mode.to_uppercase();
                let rep = |p: &mut String| -> bool {
                    let lo = p.to_lowercase();
                    match lo.find(&old.to_lowercase()) {
                        Some(i) => {
                            p.replace_range(i..i + old.len(), &new);
                            true
                        }
                        None => false,
                    }
                };
                st.checkpoint("REDIR");
                let mut n = 0;
                if mode.contains("XREF") {
                    for b in st.doc.blocks.values_mut() {
                        if let Some(x) = &mut b.xref {
                            n += rep(x) as usize;
                        }
                    }
                }
                if mode.contains("STYLES") {
                    for t in &mut st.doc.text_styles {
                        n += rep(&mut t.font) as usize;
                    }
                }
                if mode.contains("IMAGES") {
                    for e in all_ents_mut(&mut st.doc) {
                        if let Geom::Image { path, .. } = &mut e.geom {
                            n += rep(path) as usize;
                        }
                    }
                }
                st.msg(format!("{n} percorsi reindirizzati. Ricaricare i riferimenti con XRIF Ricarica se servono."));
            },
        ),
        "redirmode" => form(
            "redirmode",
            vec![Step::Lazy(|st, _| Some(Step::Text(s("Tipi di oggetti da reindirizzare (STYLES, XREFS, IMAGES separati da virgole)"), st.redir_mode.clone())))],
            |st, a| {
                st.redir_mode = a[0].text().to_uppercase();
                st.msg(format!("REDIR agirà su: {}", st.redir_mode));
            },
        ),
        "vpsync" => form(
            "vpsync",
            vec![Step::Pick("Selezionare la finestra principale:", is_vp), Step::Sel("Selezionare le finestre da allineare:", is_vp)],
            |st, a| {
                let Some(Geom::Viewport { c: cm, h: hm, view_c: vcm, view_h: vhm, .. }) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) else { return };
                if hm <= 0.0 {
                    return;
                }
                let k = vhm / hm;
                st.checkpoint("VPSYNC");
                let mut n = 0;
                for id in a[1].sel() {
                    if *id == a[0].id() {
                        continue;
                    }
                    if let Some(Entity { geom: Geom::Viewport { c, h, view_c, view_h, .. }, .. }) = st.doc.get_mut(*id) {
                        *view_h = *h * k;
                        *view_c = vcm + (*c - cm) * k;
                        n += 1;
                    }
                }
                st.msg(format!("{n} finestre allineate alla principale (stessa scala)."));
            },
        ),
        "rtucs" => form(
            "rtucs",
            vec![Step::Num(s("Angolo di rotazione dell'UCS attorno a Z (gradi)"), 90.0)],
            |st, a| {
                st.ucs_prev.push(st.ucs);
                st.ucs.angle = geom::norm_ang(st.ucs.angle + geom::rad(a[0].num()));
                st.msg(format!("UCS ruotato: ora a {}°.", fmt(geom::deg(st.ucs.angle))));
            },
        ),
        "qlattach" => form(
            "qlattach",
            vec![Step::Pick("Selezionare la direttrice:", |g| matches!(g, Geom::Leader { .. })), Step::Pick("Selezionare l'annotazione (testo multilinea, testo o blocco):", |g| is_text(g) || is_ins(g))],
            |st, a| {
                st.checkpoint("QLATTACH");
                if ql_attach(st, a[0].id(), a[1].id()) {
                    st.msg("Direttrice associata all'annotazione.");
                }
            },
        ),
        "qlattachset" => form("qlattachset", vec![Step::Sel("Selezionare direttrici e annotazioni:", |g| matches!(g, Geom::Leader { .. }) || is_text(g) || is_ins(g))], |st, a| {
            let ids = a[0].sel().to_vec();
            let leaders: Vec<EntityId> = ids.iter().copied().filter(|i| matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Leader { .. }))).collect();
            let notes: Vec<EntityId> = ids.iter().copied().filter(|i| !leaders.contains(i)).collect();
            st.checkpoint("QLATTACHSET");
            let mut n = 0;
            for l in leaders {
                let Some(Geom::Leader { pts, .. }) = st.doc.get(l).map(|e| e.geom.clone()) else { continue };
                let Some(end) = pts.last().copied() else { continue };
                let best = notes.iter().filter_map(|i| st.doc.get(*i).map(|e| (*i, st.doc.entity_bbox(e).center().dist(end)))).min_by(|x, y| x.1.total_cmp(&y.1));
                if let Some((t, _)) = best {
                    n += ql_attach(st, l, t) as usize;
                }
            }
            st.msg(format!("{n} direttrici associate."));
        }),
        "qldetachset" => form("qldetachset", vec![Step::Sel("Selezionare le direttrici da separare:", any)], |st, a| {
            let ids = a[0].sel().to_vec();
            let before = st.doc.groups.len();
            st.checkpoint("QLDETACHSET");
            st.doc.groups.retain(|g| !(g.name.starts_with("QLATTACH") && g.ids.iter().any(|i| ids.contains(i))));
            st.msg(format!("{} direttrici separate dalle annotazioni.", before - st.doc.groups.len()));
        }),
        "mkltype" => form(
            "mkltype",
            vec![
                Step::Text(s("Nome del tipo di linea"), String::new()),
                Step::Text(s("Descrizione"), String::new()),
                Step::Point(s("Specificare l'inizio della definizione del tipo di linea")),
                Step::PointFrom(s("Specificare la fine della definizione del tipo di linea"), 2),
                Step::Sel("Selezionare linee e punti che formano il motivo:", |g| matches!(g, Geom::Line { .. } | Geom::Point { .. } | Geom::Polyline { .. })),
            ],
            mkltype,
        ),
        "mkshape" => form(
            "mkshape",
            vec![
                Step::Text(s("Nome della forma"), String::new()),
                Step::Num(s("Risoluzione (unità della griglia della forma)"), 128.0),
                Step::Point(s("Specificare il punto base")),
                Step::Sel("Selezionare gli oggetti della forma:", is_curve),
            ],
            mkshape,
        ),
        "explan" => form("explan", vec![], |st, _| {
            st.panel_request = Some("plan");
            st.msg("Vista in pianta dell'UCS corrente (lo zoom resta quello di prima).");
        }),
        "expresstools" => form("expresstools", vec![], |st, _| {
            st.panel_request = Some("express");
            st.msg("Express Tools: scheda della barra multifunzione e menu Express.");
        }),
        "dimupdate" => form("dimupdate", vec![Step::Sel("Selezionare le quote da aggiornare allo stile corrente:", |g| matches!(g, Geom::Dim { .. }))], |st, a| {
            let cur = st.doc.current_dim_style.clone();
            st.checkpoint("Aggiorna quote");
            let mut n = 0;
            for id in a[0].sel() {
                if let Some(Entity { geom: Geom::Dim { style, .. }, .. }) = st.doc.get_mut(*id) {
                    *style = cur.clone();
                    n += 1;
                }
            }
            st.msg(format!("{n} quote portate allo stile \"{cur}\"."));
        }),
        "finmul" => form(
            "finmul",
            vec![
                Step::Kw(s("Disposizione [1/2/3/4/Griglia]"), vec![("1", "1"), ("2", "2"), ("3", "3"), ("4", "4"), ("G", "Griglia")], "4"),
                Step::Lazy(|_, a| match a[0].text() {
                    "2" => Some(Step::Kw(s("Disposizione [Orizzontale/Verticale]"), vec![("O", "Orizzontale"), ("V", "Verticale")], "V")),
                    "3" => Some(Step::Kw(s("Finestra grande [Sinistra/Destra/sOpra/sOtto]"), vec![("S", "Sinistra"), ("D", "Destra"), ("O", "sOpra"), ("T", "sotTo")], "S")),
                    "G" => Some(Step::Num(s("Numero di righe"), 2.0)),
                    _ => None,
                }),
                Step::Lazy(|_, a| (a[0].text() == "G").then(|| Step::Num(s("Numero di colonne"), 3.0))),
                Step::Num(s("Distanza fra le finestre (mm)"), 0.0),
                Step::Kw(s("Area [Finestra/Adatta al foglio]"), vec![("F", "Finestra"), ("A", "Adatta")], "A"),
                Step::Lazy(|_, a| (a[4].text() == "F").then(|| Step::Point(s("Specificare il primo angolo")))),
                Step::Lazy(|_, a| (a[4].text() == "F").then(|| Step::PointFrom(s("Specificare l'angolo opposto"), 5))),
            ],
            |st, a| {
                let Space::Layout(li) = st.doc.space else {
                    st.msg("** Comando consentito solo in un layout **");
                    return;
                };
                let bb = if a[4].text() == "F" {
                    BBox::from_pts(a[5].pt(), a[6].pt())
                } else {
                    // il foglio meno 10 mm di margine
                    let l = &st.doc.layouts[li.min(st.doc.layouts.len() - 1)];
                    BBox::from_pts(p2(10.0, 10.0), p2(l.paper_w - 10.0, l.paper_h - 10.0))
                };
                let rows = a[1].num().round().max(1.0) as usize;
                let cols = a[2].num().round().max(1.0) as usize;
                let rects = finmul_rects(a[0].text(), a[1].text(), rows, cols, a[3].num().max(0.0), bb);
                if rects.is_empty() || rects.iter().any(|r| r.width() < 1e-6 || r.height() < 1e-6) {
                    st.msg("L'area è troppo piccola per questa disposizione.");
                    return;
                }
                let ext = st.doc.extents(Space::Model);
                st.checkpoint("Finestre multiple");
                for r in &rects {
                    let (w, h) = (r.width(), r.height());
                    let (vc, vh) = if ext.is_empty() { (P2::ZERO, 100.0) } else { (ext.center(), ext.height().max(ext.width() * h / w) * 1.05) };
                    st.add(Geom::Viewport { c: r.center(), w, h, view_c: vc, view_h: vh.max(1e-6), on: true });
                }
                st.msg(format!("Create {} finestre. Doppio clic dentro una finestra per spostare o zoomare la vista.", rects.len()));
            },
        ),
        "vpmax" => form("vpmax", vec![Step::Pick("Selezionare la finestra da ingrandire:", is_vp)], |st, a| {
            if let Some(Geom::Viewport { w, h, view_c, view_h, .. }) = st.doc.get(a[0].id()).map(|e| e.geom.clone()) {
                let vw = if h > 0.0 { w * view_h / h } else { view_h };
                st.vpmax_box = Some(BBox::from_pts(view_c - p2(vw / 2.0, view_h / 2.0), view_c + p2(vw / 2.0, view_h / 2.0)));
                st.panel_request = Some("vpmax");
                st.msg("Finestra a tutto schermo. VPMIN (o la scheda del layout) per tornare.");
            }
        }),
        "vpmin" => form("vpmin", vec![], |st, _| st.panel_request = Some("vpmin")),
        "planworld" => form("planworld", vec![], |st, _| {
            st.ucs_prev.push(st.ucs);
            st.ucs = crate::Ucs::default();
            st.panel_request = Some("plan");
            st.msg("Vista in pianta del sistema mondo (UCS mondiale).");
        }),
        "vshow" => form("vshow", vec![], |st, _| {
            st.vars.show_constraints = !st.vars.show_constraints;
            st.msg(if st.vars.show_constraints { "Simboli dei vincoli visibili." } else { "Simboli dei vincoli nascosti." });
        }),
        "wipeoutframe" => form(
            "wipeoutframe",
            vec![Step::Lazy(|st, _| Some(Step::Kw(s("Mostrare il bordo delle maschere?"), vec![("S", "Sì"), ("N", "No")], if st.vars.wipeout_frame { "S" } else { "N" })))],
            |st, a| {
                let on = a[0].text() == "S";
                st.checkpoint("WIPEOUTFRAME");
                st.vars.wipeout_frame = on;
                for e in st.doc.ents_mut() {
                    if let Geom::Wipeout { frame, .. } = &mut e.geom {
                        *frame = on;
                    }
                }
                st.msg(if on { "Bordo delle maschere visibile." } else { "Bordo delle maschere nascosto." });
            },
        ),
        "barsout" => form("barsout", vec![], |st, _| st.panel_request = Some("barsout")),
        "ribbout" => form("ribbout", vec![], |st, _| st.panel_request = Some("ribbout")),
        "propsout" => form("propsout", vec![], |st, _| st.panel_request = Some("propsout")),
        "layersout" => form("layersout", vec![], |st, _| st.panel_request = Some("layersout")),
        "cmdout" => form("cmdout", vec![], |st, _| st.panel_request = Some("cmdout")),
        "cmdfloat" => form("cmdfloat", vec![], |st, _| st.panel_request = Some("cmdfloat")),
        "commandline" => form("commandline", vec![], |st, _| st.panel_request = Some("commandline")),
        "commandlinehide" => form("commandlinehide", vec![], |st, _| st.panel_request = Some("commandlinehide")),
        "twomonitors" => form("twomonitors", vec![], |st, _| st.panel_request = Some("twomonitors")),
        "topbar" => form("topbar", vec![], |st, _| st.panel_request = Some("topbar")),
        "manual" => form("manual", vec![], |st, _| st.panel_request = Some("manual")),
        "video" => form("video", vec![], |st, _| st.panel_request = Some("video")),
        "doclinks" => form("doclinks", vec![], |st, _| st.panel_request = Some("doclinks")),
        "theme" => form("theme", vec![], |st, _| st.panel_request = Some("theme")),
        "pagesetup" => form("pagesetup", vec![], |st, _| st.panel_request = Some("pagesetup")),
        "drawingrecovery" => form("drawingrecovery", vec![], |st, _| st.panel_request = Some("recover")),
        "fileforget" => form("fileforget", vec![], |st, _| st.panel_request = Some("fileforget")),
        "odaponte" => form(
            "odaponte",
            vec![Step::Kw(s("Versione di arrivo"), vec![("2000", "2000"), ("2004", "2004"), ("2007", "2007"), ("2010", "2010"), ("2013", "2013"), ("2018", "2018")], "2018")],
            |st, a| {
                st.text_target = Some(("odaponte", vec![a[0].text().to_string()]));
                st.panel_request = Some("odaponte");
            },
        ),
        _ => return None,
    })
}

/// Tutte le entità del disegno: spazio modello e layout.
fn all_ents_mut(doc: &mut Document) -> impl Iterator<Item = &mut Entity> {
    doc.model.iter_mut().chain(doc.layouts.iter_mut().flat_map(|l| l.entities.iter_mut()))
}

fn add_mtext(st: &mut State, p: P2, value: &str, label: &str) {
    st.checkpoint(label);
    let height = st.doc.header.textsize.max(1e-6);
    let style = st.doc.current_text_style.clone();
    st.add(Geom::MText { p, height, width: 0.0, rot: 0.0, value: value.to_string(), style, attach: 1 });
}

/* ---------------- FLATTEN ---------------- */

fn flatten(st: &mut State, ids: &[EntityId], hidden: bool) {
    st.checkpoint("FLATTEN");
    let mut n = 0;
    let mut solids = vec![];
    for id in ids {
        let Some(e) = st.doc.get_mut(*id) else { continue };
        e.props.set_z(0.0);
        match &mut e.geom {
            Geom::Point { z, .. } => *z = 0.0,
            Geom::Surface { pts, .. } => pts.iter_mut().for_each(|p| p[2] = 0.0),
            Geom::Solid3d { mesh } => solids.push((*id, mesh.clone(), e.props.clone())),
            _ => {}
        }
        n += 1;
    }
    // i solidi diventano i loro spigoli visti dall'alto
    for (id, mesh, props) in solids {
        st.doc.remove(&[id]);
        for ed in mesh.sharp_edges() {
            if hidden && ed.n1[2] < 1e-9 && ed.n2[2] < 1e-9 {
                continue;
            }
            let (a, b) = (p2(ed.a[0], ed.a[1]), p2(ed.b[0], ed.b[1]));
            if a.dist(b) > 1e-9 {
                st.doc.add_with(Geom::line(a, b), props.clone());
            }
        }
    }
    st.msg(format!("{n} oggetti portati a quota zero."));
}

/* ---------------- MPEDIT ---------------- */

#[derive(Default)]
struct MPedit {
    ids: Vec<EntityId>,
    step: u8,
    marks: usize,
}

impl MPedit {
    fn opts(&self, st: &mut State) {
        self.step_opts(st);
    }
    fn step_opts(&self, st: &mut State) {
        st.ask(Want::Value, "Immettere un'opzione [Chiudi/Apri/Unisci/Larghezza/Adatta/Spline/Decurva/Inverti/ANnulla]:");
        st.kw(&[("C", "Chiudi"), ("A", "Apri"), ("U", "Unisci"), ("L", "Larghezza"), ("AD", "Adatta"), ("S", "Spline"), ("D", "Decurva"), ("I", "Inverti"), ("AN", "ANnulla")]);
    }
    fn after_sel(&mut self, st: &mut State, ids: Vec<EntityId>) -> Flow {
        self.ids = ids.into_iter().filter(|i| st.doc.get(*i).is_some_and(|e| matches!(e.geom, Geom::Line { .. } | Geom::Arc { .. } | Geom::Polyline { .. }))).collect();
        if self.ids.is_empty() {
            st.msg("Nessuna linea, arco o polilinea selezionati.");
            return Flow::Done;
        }
        if self.ids.iter().any(|i| !matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Polyline { .. }))) {
            self.step = 1;
            st.ask(Want::Value, "Convertire linee e archi in polilinee? [Sì/No] <S>:");
            st.kw(&[("S", "Sì"), ("N", "No")]);
        } else {
            self.step = 2;
            self.opts(st);
        }
        Flow::Continue
    }
    fn edit(&mut self, st: &mut State, label: &str, f: impl Fn(&mut Geom)) {
        st.checkpoint(label);
        self.marks += 1;
        for id in &self.ids {
            if let Some(e) = st.doc.get_mut(*id) {
                f(&mut e.geom);
            }
        }
    }
}

impl Command for MPedit {
    fn name(&self) -> &'static str {
        "mpedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match begin_sel(st, "Selezionare gli oggetti:") {
            Some(ids) => self.after_sel(st, ids),
            None => Flow::Continue,
        }
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp.clone()) {
            (0, Input::Enter) => {
                let ids = st.editable_sel();
                self.after_sel(st, ids)
            }
            (1, Input::Keyword(k)) if k == "N" => {
                self.ids.retain(|i| matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Polyline { .. })));
                if self.ids.is_empty() {
                    return Flow::Done;
                }
                self.step = 2;
                self.opts(st);
                Flow::Continue
            }
            (1, Input::Keyword(_) | Input::Enter) => {
                st.checkpoint("Converti in polilinee");
                self.marks += 1;
                for id in &self.ids {
                    if let Some(e) = st.doc.get_mut(*id) {
                        if let Some(g) = modify::to_polyline(&e.geom) {
                            e.geom = g;
                        }
                    }
                }
                self.step = 2;
                self.opts(st);
                Flow::Continue
            }
            (2, Input::Keyword(k)) => {
                match k.as_str() {
                    "C" | "A" => {
                        let c = k == "C";
                        self.edit(st, "MPEDIT Chiudi", |g| {
                            if let Geom::Polyline { closed, .. } = g {
                                *closed = c;
                            }
                        })
                    }
                    "D" => self.edit(st, "MPEDIT Decurva", |g| {
                        if let Geom::Polyline { verts, .. } = g {
                            verts.iter_mut().for_each(|v| v.bulge = 0.0);
                        }
                    }),
                    "I" => self.edit(st, "MPEDIT Inverti", |g| *g = crate::tools::reversed(g)),
                    "AD" | "S" => self.edit(st, "MPEDIT Adatta", |g| {
                        if let Geom::Polyline { verts, closed, .. } = g {
                            let fit: Vec<P2> = verts.iter().map(|v| v.p).collect();
                            if fit.len() >= 3 {
                                *g = Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit, closed: *closed };
                            }
                        }
                    }),
                    "L" => {
                        self.step = 3;
                        st.ask(Want::Value, "Specificare nuova larghezza per tutti i segmenti:");
                        return Flow::Continue;
                    }
                    "U" => {
                        self.step = 4;
                        st.ask(Want::Value, "Immettere distanza di approssimazione <0>:");
                        return Flow::Continue;
                    }
                    "AN" => {
                        if self.marks > 0 {
                            self.marks -= 1;
                            if let Some(l) = st.history.undo(&mut st.doc) {
                                st.msg(format!("Annulla: {l}"));
                            }
                        } else {
                            st.msg("Niente da annullare in MPEDIT.");
                        }
                    }
                    _ => {}
                }
                self.ids.retain(|i| st.doc.get(*i).is_some());
                self.opts(st);
                Flow::Continue
            }
            (2, Input::Enter) => Flow::Done,
            (3, Input::Value(w)) if w >= 0.0 => {
                self.edit(st, "MPEDIT Larghezza", |g| {
                    if let Geom::Polyline { width, .. } = g {
                        *width = w;
                    }
                });
                self.step = 2;
                self.opts(st);
                Flow::Continue
            }
            (4, Input::Value(_) | Input::Enter) => {
                let fuzz = match inp {
                    Input::Value(v) => v.abs(),
                    _ => 0.0,
                };
                st.checkpoint("MPEDIT Unisci");
                self.marks += 1;
                let n = join_all(st, &mut self.ids, fuzz.max(1e-6));
                st.msg(format!("{n} segmenti aggiunti alle polilinee."));
                self.step = 2;
                self.opts(st);
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }
}

/// Unisce fra loro gli oggetti dati (estremi entro `tol`); restituisce quanti sono stati assorbiti.
fn join_all(st: &mut State, ids: &mut Vec<EntityId>, tol: f64) -> usize {
    let mut absorbed = 0;
    let mut i = 0;
    while i < ids.len() {
        let rest: Vec<EntityId> = std::iter::once(ids[i]).chain(ids.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, x)| *x)).collect();
        let geoms: Vec<Geom> = rest.iter().filter_map(|x| st.doc.get(*x).map(|e| e.geom.clone())).collect();
        if geoms.len() != rest.len() {
            ids.retain(|x| st.doc.get(*x).is_some());
            continue;
        }
        match modify::join(&geoms, tol) {
            Some((g, used)) if used.len() > 1 && used.contains(&0) => {
                let gone: Vec<EntityId> = used.iter().filter(|u| **u != 0).map(|u| rest[*u]).collect();
                st.doc.remove(&gone);
                if let Some(e) = st.doc.get_mut(rest[0]) {
                    e.geom = g;
                }
                absorbed += gone.len();
                ids.retain(|x| !gone.contains(x));
                i = 0;
            }
            _ => i += 1,
        }
    }
    absorbed
}

/* ---------------- MSTRETCH ---------------- */

#[derive(Default)]
struct MStretch {
    wins: Vec<BBox>,
    first: Option<P2>,
    step: u8,
    whole: Vec<EntityId>,
    base: Option<P2>,
}

impl MStretch {
    fn ask_win(&self, st: &mut State) {
        st.ask_pt("Specificare il primo angolo della finestra di intersezione o [Fine] <Fine>:", None);
        st.kw(&[("F", "Fine")]);
    }
    fn result(&self, st: &State, d: P2) -> Vec<(EntityId, Geom)> {
        let ents = st.doc.ents();
        let mut out: Vec<(EntityId, Geom)> = vec![];
        let m = Affine::translate(d);
        for e in ents {
            if st.doc.is_locked(e) {
                continue;
            }
            if self.whole.contains(&e.id) {
                out.push((e.id, e.geom.transformed(&m)));
                continue;
            }
            let mut g = e.geom.clone();
            let mut hit = false;
            for bb in &self.wins {
                if snap::select_box(&st.doc, std::slice::from_ref(e), bb, true).contains(&e.id) {
                    g = modify::stretch(&g, bb, d);
                    hit = true;
                }
            }
            if hit {
                out.push((e.id, g));
            }
        }
        out
    }
}

impl Command for MStretch {
    fn name(&self) -> &'static str {
        "mstretch"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.msg("Definire le finestre di intersezione per lo stiramento.");
        self.ask_win(st);
        Flow::Continue
    }
    fn preview(&self, st: &State, cursor: P2) -> Vec<Geom> {
        match (self.step, self.base, self.first) {
            (3, Some(b), _) => self.result(st, cursor - b).into_iter().map(|x| x.1).collect(),
            (0, _, Some(a)) => vec![Geom::Polyline { verts: [a, p2(cursor.x, a.y), cursor, p2(a.x, cursor.y)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(), closed: true, width: 0.0 }],
            _ => vec![],
        }
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Point(p)) => match self.first.take() {
                None => {
                    self.first = Some(p);
                    st.ask_pt("Specificare l'angolo opposto:", None);
                }
                Some(a) => {
                    self.wins.push(BBox::from_pts(a, p));
                    st.msg(format!("{} finestre.", self.wins.len()));
                    self.ask_win(st);
                }
            },
            (0, Input::Enter | Input::Keyword(_)) => {
                if self.wins.is_empty() {
                    return Flow::Done;
                }
                self.step = 1;
                st.sel.clear();
                st.ask(Want::Selection, "Selezionare gli oggetti da spostare interamente (Invio per nessuno):");
            }
            (1, Input::Enter) => {
                self.whole = st.editable_sel();
                self.step = 2;
                st.ask_pt("Specificare il punto base:", None);
            }
            (2, Input::Point(p)) => {
                self.base = Some(p);
                self.step = 3;
                st.ask_pt("Specificare il secondo punto dello spostamento:", Some(p));
            }
            (2, Input::Enter) => return Flow::Done,
            (3, Input::Point(p)) => {
                let d = p - self.base.unwrap();
                let res = self.result(st, d);
                st.checkpoint("MSTRETCH");
                let n = res.len();
                for (id, g) in res {
                    if let Some(e) = st.doc.get_mut(id) {
                        e.geom = g;
                    }
                }
                st.msg(format!("{n} oggetti stirati o spostati."));
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- BTRIM / BEXTEND ---------------- */

struct BTrim {
    extend: bool,
    cut: Option<Vec<Geom>>,
}

impl BTrim {
    fn ask_obj(&self, st: &mut State) {
        st.ask(Want::Entity, if self.extend { "Selezionare l'oggetto da estendere (Invio per finire):" } else { "Selezionare l'oggetto da tagliare (Invio per finire):" });
    }
}

impl Command for BTrim {
    fn name(&self) -> &'static str {
        if self.extend {
            "bextend"
        } else {
            "btrim"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        st.ask(Want::Selection, if self.extend { "Selezionare blocchi, riferimenti o oggetti come contorni di estensione:" } else { "Selezionare blocchi, riferimenti o oggetti come bordi di taglio:" });
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (&self.cut, inp) {
            (None, Input::Enter) => {
                let ids = std::mem::take(&mut st.sel);
                let mut out = vec![];
                for id in &ids {
                    if let Some(e) = st.doc.get(*id) {
                        st.doc.flatten(e, &mut out, 1);
                    }
                }
                if out.is_empty() {
                    st.msg("Nessun bordo selezionato.");
                    return Flow::Done;
                }
                st.msg(format!("{} bordi (anche dentro i blocchi).", out.len()));
                self.cut = Some(out.into_iter().map(|e| e.geom).collect());
                self.ask_obj(st);
            }
            (Some(cut), Input::Pick(id, p)) => {
                let Some(e) = st.doc.get(id).cloned() else { return Flow::Continue };
                if st.doc.is_locked(&e) {
                    st.msg("L'oggetto è su un livello bloccato.");
                    return Flow::Continue;
                }
                let others: Vec<Geom> = cut.iter().filter(|g| **g != e.geom).cloned().collect();
                if self.extend {
                    match modify::extend(&e.geom, &others, p) {
                        Some(g) => {
                            st.checkpoint("BEXTEND");
                            st.doc.get_mut(id).unwrap().geom = g;
                        }
                        None => st.msg("L'oggetto non incontra nessun contorno."),
                    }
                } else {
                    match modify::trim(&e.geom, &others, p) {
                        Some(pieces) => {
                            st.checkpoint("BTRIM");
                            st.doc.remove(&[id]);
                            for g in pieces {
                                st.doc.add_with(g, e.props.clone());
                            }
                        }
                        None => st.msg("L'oggetto non interseca nessun bordo."),
                    }
                }
                self.ask_obj(st);
            }
            (Some(_), Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- MOCORO ---------------- */

#[derive(Default)]
struct Mocoro {
    ids: Vec<EntityId>,
    base: Option<P2>,
    /// 0 selezione, 1 punto base, 2 opzioni, 3 sposta, 4 copia, 5 ruota, 6 scala, 7 nuova base
    step: u8,
    marks: usize,
}

impl Mocoro {
    fn opts(&mut self, st: &mut State) {
        self.step = 2;
        st.ask(Want::Value, "Immettere un'opzione [Sposta/Copia/Ruota/scaLa/Base/Annulla/Esci] <Esci>:");
        st.kw(&[("S", "Sposta"), ("C", "Copia"), ("R", "Ruota"), ("L", "scaLa"), ("B", "Base"), ("A", "Annulla"), ("E", "Esci")]);
    }
    fn apply(&mut self, st: &mut State, m: Affine, copy: bool) {
        st.checkpoint(if copy { "MOCORO Copia" } else { "MOCORO" });
        self.marks += 1;
        for id in self.ids.clone() {
            let Some(e) = st.doc.get(id).cloned() else { continue };
            let g = e.geom.transformed(&m);
            if copy {
                let mut c = e.clone();
                c.geom = g;
                st.doc.add_entity(c);
            } else if let Some(x) = st.doc.get_mut(id) {
                x.geom = g;
            }
        }
    }
}

impl Command for Mocoro {
    fn name(&self) -> &'static str {
        "mocoro"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(ids) = begin_sel(st, "Selezionare gli oggetti:") {
            self.ids = ids;
            self.step = 1;
            st.ask_pt("Specificare il punto base:", None);
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, cursor: P2) -> Vec<Geom> {
        let Some(b) = self.base else { return vec![] };
        let m = match self.step {
            3 | 4 => Affine::translate(cursor - b),
            5 => Affine::rotate_about(b, (cursor - b).angle()),
            _ => return vec![],
        };
        st.geoms_of(&self.ids).iter().map(|g| g.transformed(&m)).collect()
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let b = self.base.unwrap_or(P2::ZERO);
        match (self.step, inp) {
            (0, Input::Enter) => match st.editable_sel() {
                ids if ids.is_empty() => return Flow::Done,
                ids => {
                    self.ids = ids;
                    self.step = 1;
                    st.ask_pt("Specificare il punto base:", None);
                }
            },
            (1, Input::Point(p)) => {
                self.base = Some(p);
                self.opts(st);
            }
            (1, Input::Enter) => return Flow::Done,
            (2, Input::Keyword(k)) => match k.as_str() {
                "S" => {
                    self.step = 3;
                    st.ask_pt("Specificare il secondo punto dello spostamento:", Some(b));
                }
                "C" => {
                    self.step = 4;
                    st.ask_pt("Specificare il secondo punto della copia (Invio per finire):", Some(b));
                }
                "R" => {
                    self.step = 5;
                    st.ask(Want::Value, "Specificare l'angolo di rotazione:");
                    st.prompt.base = Some(b);
                }
                "L" => {
                    self.step = 6;
                    st.ask(Want::Value, "Specificare il fattore di scala:");
                }
                "B" => {
                    self.step = 7;
                    st.ask_pt("Specificare il nuovo punto base:", None);
                }
                "A" => {
                    if self.marks > 0 {
                        self.marks -= 1;
                        st.history.undo(&mut st.doc);
                        st.msg("Annullata l'ultima operazione di MOCORO.");
                    }
                    self.opts(st);
                }
                _ => return Flow::Done,
            },
            (2, Input::Enter) => return Flow::Done,
            (3, Input::Point(p)) => {
                self.apply(st, Affine::translate(p - b), false);
                self.base = Some(p);
                self.opts(st);
            }
            (4, Input::Point(p)) => {
                self.apply(st, Affine::translate(p - b), true);
                st.ask_pt("Specificare il secondo punto della copia (Invio per finire):", Some(b));
            }
            (4, Input::Enter) | (3, Input::Enter) | (5, Input::Enter) | (6, Input::Enter) | (7, Input::Enter) => self.opts(st),
            (5, Input::Value(a)) => {
                self.apply(st, Affine::rotate_about(b, geom::rad(a)), false);
                self.opts(st);
            }
            (5, Input::Point(p)) => {
                self.apply(st, Affine::rotate_about(b, (p - b).angle()), false);
                self.opts(st);
            }
            (6, Input::Value(k)) if k > 0.0 => {
                self.apply(st, Affine::scale_about(b, k), false);
                self.opts(st);
            }
            (7, Input::Point(p)) => {
                self.base = Some(p);
                self.opts(st);
            }
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- SUPERHATCH ---------------- */

/// I pezzi di `g` che stanno dentro il contorno.
fn clip_inside(doc: &Document, g: &Geom, bnd: &Geom, poly: &[P2]) -> Vec<Geom> {
    let mid_in = |g: &Geom| {
        let pl: Vec<P2> = tess::tessellate(g, 0.01).concat();
        let m = if pl.len() == 2 { Some(pl[0].mid(pl[1])) } else { pl.get(pl.len() / 2).copied() };
        m.is_some_and(|m| geom::point_in_poly(m, poly))
    };
    if !is_curve(g) {
        let c = doc.entity_bbox(&Entity { id: 0, props: Props::default(), geom: g.clone() }).center();
        return if geom::point_in_poly(c, poly) { vec![g.clone()] } else { vec![] };
    }
    // si lavora su tratti semplici (linee e archi), che si spezzano bene nei punti d'incrocio
    let mut out = vec![];
    for seg in simple_pieces(g) {
        let xs = intersect::geom_intersections(&seg, bnd);
        let mut pieces = vec![seg];
        for x in &xs {
            let mut next = vec![];
            for q in pieces {
                match modify::break_between(&q, *x, *x) {
                    Some(v) if !v.is_empty() => next.extend(v),
                    _ => next.push(q),
                }
            }
            pieces = next;
        }
        out.extend(pieces.into_iter().filter(|q| mid_in(q)));
    }
    out
}

/// Una curva in linee e archi.
fn simple_pieces(g: &Geom) -> Vec<Geom> {
    match g {
        Geom::Line { .. } | Geom::Arc { .. } => vec![g.clone()],
        Geom::Circle { c, r } => vec![Geom::Arc { c: *c, r: *r, a0: 0.0, a1: std::f64::consts::PI }, Geom::Arc { c: *c, r: *r, a0: std::f64::consts::PI, a1: std::f64::consts::TAU }],
        Geom::Polyline { verts, closed, .. } => {
            let n = verts.len();
            let segs = if *closed { n } else { n.saturating_sub(1) };
            (0..segs)
                .filter_map(|i| {
                    let (a, b) = (verts[i].p, verts[(i + 1) % n].p);
                    match geom::bulge_arc(a, b, verts[i].bulge) {
                        Some((arc, _)) => Some(Geom::Arc { c: arc.c, r: arc.r, a0: arc.a0, a1: arc.a1 }),
                        None => (a.dist(b) > 1e-12).then(|| Geom::line(a, b)),
                    }
                })
                .collect()
        }
        _ => tess::tessellate(g, 0.01).into_iter().flat_map(|pl| pl.windows(2).map(|w| Geom::line(w[0], w[1])).collect::<Vec<_>>()).collect(),
    }
}


fn superhatch(st: &mut State, a: &[Ans]) {
    let bid = a[0].id();
    let Some(be) = st.doc.get(bid).cloned() else { return };
    let poly: Vec<P2> = tess::tessellate(&be.geom, 0.01).concat();
    if a[1].text() == "W" {
        st.checkpoint("SUPERHATCH");
        let frame = st.vars.wipeout_frame;
        st.add(Geom::Wipeout { pts: poly, frame });
        st.msg("Contorno riempito con un wipeout.");
        return;
    }
    let name = a[2].text().to_string();
    let Some(b) = st.doc.blocks.get(&name).cloned() else {
        st.msg(format!("Il blocco \"{name}\" non esiste."));
        return;
    };
    let (k, rot) = (a[3].num().abs().max(1e-9), geom::rad(a[4].num()));
    let proto = Geom::Insert { name: name.clone(), p: P2::ZERO, sx: k, sy: k, rot: 0.0, attrs: vec![], dynv: None };
    let mut parts = vec![];
    st.doc.flatten(&Entity { id: 0, props: Props::default(), geom: proto }, &mut parts, 1);
    let mut bb0 = BBox::EMPTY;
    for e in &parts {
        bb0.union(&st.doc.entity_bbox(e));
    }
    if bb0.is_empty() || bb0.width() < 1e-9 || bb0.height() < 1e-9 {
        st.msg(format!("Il blocco \"{}\" è vuoto o piatto: non si può usare come motivo.", b.name));
        return;
    }
    // si piastrella nel sistema ruotato, poi si riporta nel disegno
    let c = poly.iter().fold(P2::ZERO, |s, p| s + *p) * (1.0 / poly.len().max(1) as f64);
    let back = Affine::rotate_about(c, -rot);
    let mut bbb = BBox::EMPTY;
    for p in &poly {
        bbb.add(back.apply(*p));
    }
    let (w, h) = (bb0.width(), bb0.height());
    let (nx, ny) = ((bbb.width() / w).ceil() as usize + 1, (bbb.height() / h).ceil() as usize + 1);
    if nx * ny > 20000 {
        st.msg(format!("Servirebbero {} ripetizioni: aumentare la scala.", nx * ny));
        return;
    }
    let fwd = Affine::rotate_about(c, rot);
    let mut out: Vec<(Geom, Props)> = vec![];
    for i in 0..nx {
        for j in 0..ny {
            let off = bbb.min - bb0.min + p2(i as f64 * w, j as f64 * h);
            let m = fwd.then_pre(Affine::translate(off));
            for e in &parts {
                let g = e.geom.transformed(&m);
                for q in clip_inside(&st.doc, &g, &be.geom, &poly) {
                    let mut pr = e.props.clone();
                    if pr.layer == "0" {
                        pr.layer = st.doc.current_layer.clone();
                    }
                    out.push((q, pr));
                }
            }
        }
    }
    if out.is_empty() {
        st.msg("Nessun pezzo del motivo cade dentro il contorno.");
        return;
    }
    st.checkpoint("SUPERHATCH");
    let ids: Vec<EntityId> = out.into_iter().map(|(g, p)| st.doc.add_with(g, p)).collect();
    let n = st.doc.groups.iter().filter(|g| g.name.starts_with("SUPERHATCH")).count() + 1;
    st.doc.groups.push(Group { name: format!("SUPERHATCH{n}"), ids: ids.clone() });
    st.msg(format!("SUPERHATCH: {} oggetti del blocco \"{name}\" nel gruppo SUPERHATCH{n}.", ids.len()));
}

/* ---------------- TCOUNT ---------------- */

fn tcount(st: &mut State, a: &[Ans]) {
    let mut ids = a[0].sel().to_vec();
    let pos = |st: &State, i: &EntityId| match st.doc.get(*i).map(|e| &e.geom) {
        Some(Geom::Text { p, align_pt, .. }) => align_pt.unwrap_or(*p),
        Some(Geom::MText { p, .. }) => *p,
        _ => P2::ZERO,
    };
    match a[1].text() {
        "X" => ids.sort_by(|x, y| pos(st, x).x.total_cmp(&pos(st, y).x)),
        "Y" => ids.sort_by(|x, y| pos(st, y).y.total_cmp(&pos(st, x).y)),
        _ => {}
    }
    let nums: Vec<f64> = a[2].text().split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let (start, inc) = (nums.first().copied().unwrap_or(1.0), nums.get(1).copied().unwrap_or(1.0));
    let how = a[3].text().to_string();
    let find = a[4].text().to_string();
    st.checkpoint("TCOUNT");
    for (k, id) in ids.iter().enumerate() {
        let n = fmt(start + inc * k as f64);
        if let Some(Entity { geom: Geom::Text { value, .. } | Geom::MText { value, .. }, .. }) = st.doc.get_mut(*id) {
            *value = match how.as_str() {
                "S" => n,
                "U" => format!("{value} {n}"),
                "T" if !find.is_empty() => value.replace(&find, &n),
                "T" => value.clone(),
                _ => format!("{n} {value}"),
            };
        }
    }
    st.msg(format!("Numerati {} testi da {} con passo {}.", ids.len(), fmt(start), fmt(inc)));
}

/* ---------------- TEXTMASK ---------------- */

fn textmask(st: &mut State, ids: &[EntityId], off: f64) {
    st.checkpoint("TEXTMASK");
    let frame = st.vars.wipeout_frame;
    let mut n = 0;
    for id in ids {
        if st.doc.groups.iter().any(|g| g.name.starts_with("TEXTMASK") && g.ids.contains(id)) {
            continue;
        }
        let Some(e) = st.doc.get(*id).cloned() else { continue };
        let Some(f) = tess::text_frame(&e.geom) else { continue };
        let h = match &e.geom {
            Geom::Text { height, .. } | Geom::MText { height, .. } => *height,
            _ => 1.0,
        };
        let d = h * off;
        let ux = (f[1] - f[0]).normalized_or(p2(1.0, 0.0));
        let uy = ux.perp();
        let pts = vec![f[0] - ux * d - uy * d, f[1] + ux * d - uy * d, f[2] + ux * d + uy * d, f[3] - ux * d + uy * d];
        let wid = st.doc.add_with(Geom::Wipeout { pts, frame }, e.props.clone());
        // la maschera va subito sotto il suo testo
        let ents = st.doc.ents_mut();
        if let (Some(wi), Some(ti)) = (ents.iter().position(|x| x.id == wid), ents.iter().position(|x| x.id == *id)) {
            let w = ents.remove(wi);
            ents.insert(ti, w);
        }
        let k = st.doc.groups.iter().filter(|g| g.name.starts_with("TEXTMASK")).count() + 1;
        st.doc.groups.push(Group { name: format!("TEXTMASK{k}"), ids: vec![wid, *id] });
        n += 1;
    }
    st.msg(format!("{n} testi mascherati con un wipeout (offset {}×altezza).", fmt(off)));
}

/* ---------------- QLATTACH ---------------- */

fn ql_attach(st: &mut State, leader: EntityId, note: EntityId) -> bool {
    let Some(ng) = st.doc.get(note).cloned() else { return false };
    let Some(Geom::Leader { pts, .. }) = st.doc.get(leader).map(|e| e.geom.clone()) else { return false };
    let Some(&end) = pts.last() else { return false };
    let target = match tess::text_frame(&ng.geom) {
        Some(f) => {
            let (l, r) = (f[0].mid(f[3]), f[1].mid(f[2]));
            if l.dist(end) <= r.dist(end) {
                l
            } else {
                r
            }
        }
        None => st.doc.entity_bbox(&ng).center(),
    };
    if let Some(Entity { geom: Geom::Leader { pts, .. }, .. }) = st.doc.get_mut(leader) {
        let n = pts.len();
        pts[n - 1] = target;
    }
    st.doc.groups.retain(|g| !(g.name.starts_with("QLATTACH") && g.ids.contains(&leader)));
    let k = st.doc.groups.iter().filter(|g| g.name.starts_with("QLATTACH")).count() + 1;
    st.doc.groups.push(Group { name: format!("QLATTACH{k}"), ids: vec![leader, note] });
    true
}

/* ---------------- EXCHPROP ---------------- */

pub fn parse_color(t: &str) -> Option<Color> {
    let up = t.trim().to_uppercase();
    match up.as_str() {
        "DALAYER" | "BYLAYER" => Some(Color::ByLayer),
        "DABLOCCO" | "BYBLOCK" => Some(Color::ByBlock),
        "ROSSO" | "RED" => Some(Color::Aci(1)),
        "GIALLO" | "YELLOW" => Some(Color::Aci(2)),
        "VERDE" | "GREEN" => Some(Color::Aci(3)),
        "CIANO" | "CYAN" => Some(Color::Aci(4)),
        "BLU" | "BLUE" => Some(Color::Aci(5)),
        "MAGENTA" => Some(Color::Aci(6)),
        "BIANCO" | "WHITE" => Some(Color::Aci(7)),
        s if s.contains(',') => {
            let v: Vec<u8> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 3).then(|| Color::Rgb(v[0], v[1], v[2]))
        }
        s => s.parse::<u8>().ok().filter(|c| *c >= 1).map(Color::Aci),
    }
}

fn exchprop(st: &mut State, a: &[Ans]) {
    let ids = a[0].sel().to_vec();
    let v = a[2].text().trim().to_string();
    let up = v.to_uppercase();
    let num = crate::parse::parse_number(&v);
    let what = a[1].text().to_string();
    match what.as_str() {
        "C" if parse_color(&v).is_none() => return st.msg("Colore non valido."),
        "T" if !(up == "DALAYER" || up == "BYLAYER" || st.doc.linetype(&v).is_some()) => return st.msg(format!("Tipo di linea \"{v}\" non caricato.")),
        "S" | "A" | "E" if num.is_none() => return st.msg("Serve un numero."),
        "L" if v.is_empty() => return,
        _ => {}
    }
    st.checkpoint("EXCHPROP");
    if what == "L" {
        st.doc.ensure_layer(&v);
    }
    let lw = match up.as_str() {
        "DALAYER" | "BYLAYER" => LineWeight::ByLayer,
        "DABLOCCO" | "BYBLOCK" => LineWeight::ByBlock,
        "DEFAULT" | "PREDEFINITO" => LineWeight::Default,
        _ => num.map(|x| LineWeight::Hundredths((x * 100.0).round() as i16)).unwrap_or(LineWeight::ByLayer),
    };
    let lname = st.doc.linetype(&v).map(|l| l.name.clone());
    let mut n = 0;
    for id in &ids {
        let Some(e) = st.doc.get_mut(*id) else { continue };
        match what.as_str() {
            "C" => e.props.color = parse_color(&v).unwrap(),
            "L" => e.props.layer = v.clone(),
            "T" => e.props.linetype = lname.clone(),
            "S" => e.props.ltscale = num.unwrap(),
            "P" => e.props.lineweight = lw,
            "E" => e.props.set_z(num.unwrap()),
            "A" => match &mut e.geom {
                Geom::Text { height, .. } | Geom::MText { height, .. } | Geom::AttDef { height, .. } | Geom::Leader { height, .. } => *height = num.unwrap(),
                _ => continue,
            },
            _ => {}
        }
        n += 1;
    }
    st.msg(format!("Proprietà cambiata su {n} oggetti."));
}

/* ---------------- MKLTYPE / MKSHAPE ---------------- */

fn mkltype(st: &mut State, a: &[Ans]) {
    let name = a[0].text().trim().to_uppercase();
    if name.is_empty() {
        return;
    }
    let desc = a[1].text().to_string();
    let (o, e) = (a[2].pt(), a[3].pt());
    let len = o.dist(e);
    if len < 1e-9 {
        st.msg("Inizio e fine coincidono.");
        return;
    }
    let u = (e - o) * (1.0 / len);
    let t = |p: P2| (p - o).dot(u).clamp(0.0, len);
    let mut segs: Vec<(f64, f64)> = vec![];
    for id in a[4].sel() {
        match st.doc.get(*id).map(|x| &x.geom) {
            Some(Geom::Line { a, b }) => {
                let (x, y) = (t(*a), t(*b));
                segs.push((x.min(y), x.max(y)));
            }
            Some(Geom::Point { p, .. }) => segs.push((t(*p), t(*p))),
            Some(Geom::Polyline { verts, .. }) => {
                for w in verts.windows(2) {
                    let (x, y) = (t(w[0].p), t(w[1].p));
                    segs.push((x.min(y), x.max(y)));
                }
            }
            _ => {}
        }
    }
    segs.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut merged: Vec<(f64, f64)> = vec![];
    for sgm in segs {
        match merged.last_mut() {
            Some(m) if sgm.0 <= m.1 + 1e-9 && !(sgm.0 == sgm.1 && m.0 == m.1) && m.1 > m.0 => m.1 = m.1.max(sgm.1),
            _ => merged.push(sgm),
        }
    }
    let mut pat: Vec<f64> = vec![];
    let mut pos = 0.0;
    for (x, y) in merged {
        if x - pos > 1e-9 {
            pat.push(-(x - pos));
        }
        pat.push(y - x);
        pos = y;
    }
    if len - pos > 1e-9 {
        pat.push(-(len - pos));
    }
    if pat.iter().all(|v| *v < 0.0) {
        st.msg("Il motivo non ha trattini né punti.");
        return;
    }
    st.checkpoint("MKLTYPE");
    st.doc.linetypes.retain(|l| !l.name.eq_ignore_ascii_case(&name));
    st.doc.linetypes.push(Linetype::new(&name, &desc, &pat));
    let lin = format!("*{name},{desc}\nA,{}\n", pat.iter().map(|v| fmt(*v)).collect::<Vec<_>>().join(","));
    st.msg(format!("Tipo di linea {name} creato e caricato: {}", lin.lines().nth(1).unwrap_or("")));
    crate::tools::export(st, &format!("{}.lin", name.to_lowercase()), lin);
}

fn mkshape(st: &mut State, a: &[Ans]) {
    let name = a[0].text().trim().to_uppercase();
    if name.is_empty() {
        return;
    }
    let res = a[1].num().clamp(8.0, 32767.0);
    let base = a[2].pt();
    let polys: Vec<Vec<P2>> = a[3].sel().iter().filter_map(|i| st.doc.get(*i)).flat_map(|e| tess::tessellate(&e.geom, 0.01)).filter(|p| p.len() >= 2).collect();
    let mut bb = BBox::EMPTY;
    for p in polys.iter().flatten() {
        bb.add(*p);
    }
    bb.add(base);
    let ext = bb.width().max(bb.height());
    if ext < 1e-9 {
        st.msg("Nessuna geometria utilizzabile.");
        return;
    }
    let k = res / ext;
    let q = |p: P2| ((((p.x - base.x) * k).round()) as i64, (((p.y - base.y) * k).round()) as i64);
    let mut bytes: Vec<String> = vec![];
    let mut cur = (0i64, 0i64);
    let mv = |bytes: &mut Vec<String>, cur: &mut (i64, i64), to: (i64, i64)| {
        let (mut dx, mut dy) = (to.0 - cur.0, to.1 - cur.1);
        while dx != 0 || dy != 0 {
            let (sx, sy) = (dx.clamp(-127, 127), dy.clamp(-127, 127));
            bytes.push(format!("8,({sx},{sy})"));
            dx -= sx;
            dy -= sy;
        }
        *cur = to;
    };
    for pl in &polys {
        bytes.push("2".into());
        mv(&mut bytes, &mut cur, q(pl[0]));
        bytes.push("1".into());
        for p in &pl[1..] {
            mv(&mut bytes, &mut cur, q(*p));
        }
    }
    bytes.push("2".into());
    bytes.push("0".into());
    let count: usize = bytes.iter().map(|b| if b.starts_with("8,") { 3 } else { 1 }).sum();
    let mut out = format!("*1,{count},{name}\n");
    for chunk in bytes.chunks(10) {
        out.push_str(&chunk.join(","));
        out.push('\n');
    }
    st.msg(format!("Forma {name}: {count} byte, risoluzione {}.", fmt(res)));
    crate::tools::export(st, &format!("{}.shp", name.to_lowercase()), out);
}

/* ---------------- ATTIN, RTEXT da file, BLOCKTOXREF ---------------- */

/// Il file di testo chiesto da ATTIN o da RTEXT File.
pub fn text_file(st: &mut State, cmd: &str, args: &[String], text: &str) {
    match cmd {
        "rtext" => {
            let p = p2(args[0].parse().unwrap_or(0.0), args[1].parse().unwrap_or(0.0));
            let v: Vec<&str> = text.lines().collect();
            add_mtext(st, p, &v.join("\\P"), "RTEXT");
            st.msg(format!("RTEXT: {} righe dal file.", v.len()));
        }
        "attin" => attin(st, text),
        _ => {}
    }
}

fn attin(st: &mut State, text: &str) {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(head) = lines.next() else { return st.msg("File vuoto.") };
    let cols: Vec<String> = head.split('\t').map(|c| c.trim().to_uppercase()).collect();
    if cols.first().map(|c| c.as_str()) != Some("HANDLE") {
        st.msg("Il file non viene da ATTOUT: manca la colonna HANDLE.");
        return;
    }
    st.checkpoint("ATTIN");
    let (mut n, mut miss) = (0, 0);
    for l in lines {
        let v: Vec<&str> = l.split('\t').collect();
        let Some(id) = v.first().and_then(|h| u64::from_str_radix(h.trim().trim_start_matches('\''), 16).ok()) else { continue };
        let Some(e) = all_ents_mut(&mut st.doc).find(|e| e.id == id) else {
            miss += 1;
            continue;
        };
        if let Geom::Insert { attrs, .. } = &mut e.geom {
            for (c, val) in cols.iter().zip(v.iter()).skip(2) {
                if *val == "<>" {
                    continue;
                }
                if let Some(a) = attrs.iter_mut().find(|a| a.0.eq_ignore_ascii_case(c)) {
                    if a.1 != *val {
                        a.1 = val.to_string();
                        n += 1;
                    }
                }
            }
        }
    }
    st.msg(format!("ATTIN: {n} valori aggiornati{}.", if miss > 0 { format!(", {miss} blocchi non trovati") } else { String::new() }));
}

/// BLOCKTOXREF: il blocco diventa un riferimento esterno al file scelto (stesso posto, scala e rotazione).
pub fn block_to_xref(st: &mut State, path: &str, x: &Document) {
    let Some((_, args)) = st.text_target.take() else { return };
    let name = args[0].clone();
    if !st.doc.blocks.contains_key(&name) {
        return;
    }
    st.checkpoint("BLOCKTOXREF");
    st.doc.blocks.remove(&name);
    st.doc.bind_xref(&name, path, x);
    st.msg(format!("Il blocco \"{name}\" ora è un riferimento esterno a {path}."));
}

/* ---------------- DIESEL ---------------- */

/// Data e ora correnti (UTC): anno, mese, giorno, ore, minuti, secondi.
fn now() -> (i64, i64, i64, i64, i64, i64) {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, sec) = (t.div_euclid(86400), t.rem_euclid(86400));
    // da giorni a data civile (algoritmo di H. Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    (y, m, d, sec / 3600, sec % 3600 / 60, sec % 60)
}

pub(crate) fn getvar(st: &State, v: &str) -> String {
    let (y, mo, d, h, mi, s) = now();
    match v.to_lowercase().as_str() {
        "dwgname" => st.file_name.as_deref().and_then(|f| std::path::Path::new(f).file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1.dxf".into()),
        "dwgprefix" => st.file_name.as_deref().and_then(|f| std::path::Path::new(f).parent()).map(|f| format!("{}{}", f.display(), std::path::MAIN_SEPARATOR)).unwrap_or_default(),
        "clayer" => st.doc.current_layer.clone(),
        "cecolor" => st.doc.current_color.label(),
        "celtype" => st.doc.current_linetype.clone().unwrap_or_else(|| "BYLAYER".into()),
        "textstyle" => st.doc.current_text_style.clone(),
        "textsize" => fmt(st.doc.header.textsize),
        "ltscale" => fmt(st.doc.header.ltscale),
        "dimstyle" => st.doc.current_dim_style.clone(),
        "insunits" => st.doc.header.insunits.to_string(),
        "cdate" | "date" => format!("{y:04}{mo:02}{d:02}.{h:02}{mi:02}{s:02}"),
        "elevation" => fmt(st.vars.elev),
        _ => String::new(),
    }
}

/// Valuta un'espressione DIESEL: testo con `$(funzione,arg,…)` annidate.
pub fn diesel(st: &State, src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    dsl_seq(st, &c, &mut i, false)
}

fn dsl_seq(st: &State, c: &[char], i: &mut usize, in_args: bool) -> String {
    let mut out = String::new();
    while *i < c.len() {
        if c[*i] == '$' && c.get(*i + 1) == Some(&'(') {
            *i += 2;
            let mut args = vec![];
            loop {
                args.push(dsl_seq(st, c, i, true));
                match c.get(*i) {
                    Some(',') => *i += 1,
                    Some(')') => {
                        *i += 1;
                        break;
                    }
                    _ => break,
                }
            }
            out.push_str(&dsl_call(st, &args));
            continue;
        }
        if in_args && (c[*i] == ',' || c[*i] == ')') {
            break;
        }
        if in_args && c[*i] == '"' {
            *i += 1;
            while *i < c.len() && c[*i] != '"' {
                out.push(c[*i]);
                *i += 1;
            }
            *i += 1;
            continue;
        }
        out.push(c[*i]);
        *i += 1;
    }
    out
}

fn dsl_call(st: &State, a: &[String]) -> String {
    let f = a[0].trim().to_lowercase();
    let n = |k: usize| a.get(k).and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let nums: Vec<f64> = a[1..].iter().map(|x| x.trim().parse::<f64>().unwrap_or(0.0)).collect();
    let b = |v: bool| if v { "1".to_string() } else { "0".to_string() };
    match f.as_str() {
        "+" => fmt(nums.iter().sum()),
        "-" => fmt(nums.iter().skip(1).fold(nums.first().copied().unwrap_or(0.0), |s, x| s - x)),
        "*" => fmt(nums.iter().product()),
        "/" => fmt(nums.iter().skip(1).fold(nums.first().copied().unwrap_or(0.0), |s, x| if *x == 0.0 { s } else { s / x })),
        "=" => b(n(1) == n(2)),
        "<" => b(n(1) < n(2)),
        ">" => b(n(1) > n(2)),
        "<=" => b(n(1) <= n(2)),
        ">=" => b(n(1) >= n(2)),
        "!=" => b(n(1) != n(2)),
        "eq" => b(a.get(1) == a.get(2)),
        "if" => {
            let c = a.get(1).map(|x| x.trim()).unwrap_or("");
            if !c.is_empty() && c != "0" {
                a.get(2).cloned().unwrap_or_default()
            } else {
                a.get(3).cloned().unwrap_or_default()
            }
        }
        "upper" => a.get(1).map(|x| x.to_uppercase()).unwrap_or_default(),
        "lower" => a.get(1).map(|x| x.to_lowercase()).unwrap_or_default(),
        "strlen" => a.get(1).map(|x| x.chars().count()).unwrap_or(0).to_string(),
        "substr" => {
            let s: Vec<char> = a.get(1).map(|x| x.chars().collect()).unwrap_or_default();
            let st0 = (n(2).max(1.0) as usize - 1).min(s.len());
            let len = if a.len() > 3 { n(3).max(0.0) as usize } else { s.len() };
            s[st0..(st0 + len).min(s.len())].iter().collect()
        }
        "nth" => a.get(n(1) as usize + 2).cloned().unwrap_or_default(),
        "fix" => (n(1).trunc() as i64).to_string(),
        "rtos" => format!("{:.*}", if a.len() > 3 { n(3).max(0.0) as usize } else { 4 }, n(1)),
        "getvar" => getvar(st, a.get(1).map(|x| x.trim()).unwrap_or("")),
        "edtime" => {
            let (y, mo, d, h, mi, s) = now();
            let pic = a.get(2).cloned().unwrap_or_default();
            pic.replace("YYYY", &format!("{y:04}")).replace("YY", &format!("{:02}", y % 100)).replace("MO", &format!("{mo:02}")).replace("DD", &format!("{d:02}")).replace("HH", &format!("{h:02}")).replace("MM", &format!("{mi:02}")).replace("SS", &format!("{s:02}"))
        }
        _ => format!("$({},??)", a[0]),
    }
}

/// I riquadri di FINMUL: 1, 2 (O/V), 3 con una grande (S/D/O/T), 4, griglia righe × colonne.
pub fn finmul_rects(kind: &str, opt: &str, rows: usize, cols: usize, g: f64, bb: BBox) -> Vec<BBox> {
    let (x0, y0, w, h) = (bb.min.x, bb.min.y, bb.width(), bb.height());
    let r = |x: f64, y: f64, w: f64, h: f64| BBox::from_pts(p2(x, y), p2(x + w, y + h));
    let grid = |nr: usize, nc: usize| -> Vec<BBox> {
        let (cw, ch) = ((w - g * (nc as f64 - 1.0)) / nc as f64, (h - g * (nr as f64 - 1.0)) / nr as f64);
        // dall'alto a sinistra, riga per riga
        (0..nr).flat_map(|i| (0..nc).map(move |j| (i, j))).map(|(i, j)| r(x0 + j as f64 * (cw + g), y0 + (nr - 1 - i) as f64 * (ch + g), cw, ch)).collect()
    };
    let (w1, h1) = ((w - g) * 0.6, (h - g) * 0.6);
    let (w2, h2) = (w - g - w1, h - g - h1);
    let (hh, ww) = ((h - g) / 2.0, (w - g) / 2.0);
    match (kind, opt) {
        ("1", _) => vec![bb],
        ("2", "O") => grid(2, 1),
        ("2", _) => grid(1, 2),
        ("3", "D") => vec![r(x0 + w2 + g, y0, w1, h), r(x0, y0 + hh + g, w2, hh), r(x0, y0, w2, hh)],
        ("3", "O") => vec![r(x0, y0 + h2 + g, w, h1), r(x0, y0, ww, h2), r(x0 + ww + g, y0, ww, h2)],
        ("3", "T") => vec![r(x0, y0, w, h1), r(x0, y0 + h1 + g, ww, h2), r(x0 + ww + g, y0 + h1 + g, ww, h2)],
        ("3", _) => vec![r(x0, y0, w1, h), r(x0 + w1 + g, y0 + hh + g, w2, hh), r(x0 + w1 + g, y0, w2, hh)],
        ("G", _) => grid(rows.clamp(1, 20), cols.clamp(1, 20)),
        _ => grid(2, 2),
    }
}
