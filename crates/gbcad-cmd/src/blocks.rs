//! Blocchi, come in AutoCAD e negli Express Tools: editor di blocchi (BEDIT, BSAVE, BSAVEAS,
//! BCLOSE, punto base, parametri dinamici), BCOUNT, BURST, NCOPY, BLOCKREPLACE, proprietà
//! dinamiche delle istanze, rinomina ed eliminazione delle definizioni.

use std::collections::{BTreeMap, BTreeSet};

use gbcad_core::dynblock::{self, DynArray, DynDef, DynInst};
use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{any, form, Ans, Step};
use crate::State;

/// I comandi che nell'editor di blocchi non hanno senso (si fanno nel disegno).
pub const NOT_IN_EDITOR: &[&str] = &[
    "new", "open", "save", "saveas", "plot", "mview", "bedit", "xattach", "xref", "layout",
    "pspace", "mspace", "blkrepl", "brename", "bdelete",
];
/// I comandi che valgono solo dentro l'editor.
pub const ONLY_IN_EDITOR: &[&str] = &["bsave", "bsaveas", "bclose", "bbase", "bparam"];

fn is_ins(g: &Geom) -> bool {
    matches!(g, Geom::Insert { .. })
}

pub fn make(name: &str) -> Option<Box<dyn crate::Command>> {
    Some(match name {
        "bedit" => form(
            "bedit",
            vec![Step::Lazy(|st, _| {
                let def = st
                    .sel
                    .iter()
                    .filter_map(|i| st.doc.get(*i))
                    .find_map(|e| match &e.geom {
                        Geom::Insert { name, .. } => Some(name.clone()),
                        _ => None,
                    })
                    .or_else(|| {
                        (!st.vars.insert_name.is_empty()).then(|| st.vars.insert_name.clone())
                    })
                    .or_else(|| user_blocks(&st.doc).into_iter().next())
                    .unwrap_or_default();
                Some(Step::Text(
                    String::from("Nome del blocco da modificare (un nome nuovo crea un blocco)"),
                    def,
                ))
            })],
            |st, a| {
                let n = a[0].text().trim().to_string();
                enter(st, &n);
            },
        ),
        "bsave" => form("bsave", vec![], |st, _| {
            save(st, None);
        }),
        "bsaveas" => form(
            "bsaveas",
            vec![Step::Lazy(|st, _| {
                Some(Step::Text(
                    String::from("Nome del nuovo blocco"),
                    format!(
                        "{} copia",
                        st.doc.bedit.as_ref().map(|b| b.name.as_str()).unwrap_or("")
                    ),
                ))
            })],
            |st, a| {
                let n = a[0].text().trim().to_string();
                let cur = st
                    .doc
                    .bedit
                    .as_ref()
                    .map(|b| b.name.clone())
                    .unwrap_or_default();
                if n.is_empty() || n.starts_with('*') {
                    st.msg("Nome di blocco non valido.");
                } else if n == cur {
                    save(st, None);
                } else {
                    save(st, Some(n));
                }
            },
        ),
        "bclose" => form(
            "bclose",
            vec![Step::Lazy(|st, _| {
                dirty(st).then(|| {
                    Step::Kw(
                        format!(
                            "Salvare le modifiche al blocco «{}»?",
                            st.doc.bedit.as_ref().map(|b| b.name.as_str()).unwrap_or("")
                        ),
                        vec![("S", "Salva"), ("N", "Non salvare")],
                        "S",
                    )
                })
            })],
            |st, a| {
                if a[0].text() == "S" && !save(st, None) {
                    return;
                }
                leave(st);
            },
        ),
        "bbase" => form(
            "bbase",
            vec![Step::Point(String::from(
                "Specificare il punto base del blocco",
            ))],
            |st, a| {
                let p = a[0].pt();
                st.checkpoint("Punto base del blocco");
                if let Some(b) = &mut st.doc.bedit {
                    b.base = p;
                }
                st.msg(format!("Nuovo punto base: X {}  Y {}. Le istanze già inserite restano dove sono; vale quando si salva il blocco.", fmt(p.x), fmt(p.y)));
            },
        ),
        "bparam" => {
            form(
                "bparam",
                vec![
                    Step::Lazy(|st, _| {
                        Some(Step::Text(String::from("Allungamento orizzontale: posizione X del taglio dal punto base («.» = nessuno)"), cur_param(st, 0)))
                    }),
                    Step::Lazy(|st, _| {
                        Some(Step::Text(String::from("Allungamento verticale: posizione Y del taglio dal punto base («.» = nessuno)"), cur_param(st, 1)))
                    }),
                    Step::Lazy(|st, _| {
                        Some(Step::Text(
                            String::from(
                                "Ribaltamento: asse verticale, X dal punto base («.» = nessuno)",
                            ),
                            cur_param(st, 2),
                        ))
                    }),
                    Step::Lazy(|st, _| {
                        Some(Step::Text(
                            String::from(
                                "Ribaltamento: asse orizzontale, Y dal punto base («.» = nessuno)",
                            ),
                            cur_param(st, 3),
                        ))
                    }),
                    Step::Lazy(|st, _| {
                        Some(Step::Text(String::from("Serie: passo X,Y e numero massimo di copie, «dx,dy,n» («.» = nessuna)"), cur_param(st, 4)))
                    }),
                    Step::Lazy(|st, _| {
                        Some(Step::Text(String::from("Stati di visibilità «Nome: livello1, livello2; Nome2: livello3» («.» = nessuno)"), cur_param(st, 5)))
                    }),
                ],
                |st, a| {
                    let Some(b) = &st.doc.bedit else { return };
                    let base = b.base;
                    let num = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok();
                    let off = |t: &str, o: f64| {
                        if t.trim() == "." {
                            None
                        } else {
                            num(t).map(|v| v + o)
                        }
                    };
                    let ar = {
                        let t = a[4].text().trim();
                        let v: Vec<f64> = t
                            .split(',')
                            .filter_map(|x| x.trim().parse::<f64>().ok())
                            .collect();
                        (t != "." && v.len() >= 2 && (v[0] != 0.0 || v[1] != 0.0)).then(|| {
                            DynArray {
                                dx: v[0],
                                dy: v[1],
                                max: v.get(2).map(|n| (*n as u32).clamp(2, 500)).unwrap_or(20),
                            }
                        })
                    };
                    let states = if a[5].text().trim() == "." {
                        vec![]
                    } else {
                        dynblock::parse_states(a[5].text())
                    };
                    let d = DynDef {
                        sx: off(a[0].text(), base.x),
                        sy: off(a[1].text(), base.y),
                        fx: off(a[2].text(), base.x),
                        fy: off(a[3].text(), base.y),
                        ar,
                        states,
                    };
                    st.checkpoint("Parametri dinamici");
                    let empty = d.is_empty();
                    if let Some(b) = &mut st.doc.bedit {
                        b.dynamic = (!empty).then_some(d);
                    }
                    st.msg(if empty {
                        "Il blocco non è più dinamico (vale quando si salva).".to_string()
                    } else {
                        "Parametri dinamici aggiornati: valgono quando si salva il blocco."
                            .to_string()
                    });
                },
            )
        }
        "bdynprop" => form(
            "bdynprop",
            vec![
                Step::Pick("Selezionare un blocco dinamico:", is_ins),
                Step::Lazy(|st, a| {
                    let d = dyn_of(st, a[0].id())?;
                    let mut k: Vec<(&'static str, &'static str)> = vec![];
                    if d.sx.is_some() {
                        k.push(("X", "AllungaX"));
                    }
                    if d.sy.is_some() {
                        k.push(("Y", "AllungaY"));
                    }
                    if d.fx.is_some() {
                        k.push(("F", "RibaltaX"));
                    }
                    if d.fy.is_some() {
                        k.push(("G", "RibaltaY"));
                    }
                    if d.ar.is_some() {
                        k.push(("C", "Colonne"));
                        k.push(("R", "Righe"));
                    }
                    if !d.states.is_empty() {
                        k.push(("V", "Visibilità"));
                    }
                    let def = k.first().map(|x| x.0).unwrap_or("X");
                    Some(Step::Kw(String::from("Parametro da cambiare"), k, def))
                }),
                Step::Lazy(|st, a| {
                    let i = inst_of(st, a[0].id());
                    let d = dyn_of(st, a[0].id())?;
                    Some(match a[1].text() {
                        "X" => Step::Text(String::from("Allungamento orizzontale"), fmt(i.dx)),
                        "Y" => Step::Text(String::from("Allungamento verticale"), fmt(i.dy)),
                        "F" | "G" => return None,
                        "C" => Step::Text(
                            String::from("Numero di colonne"),
                            d.counts(&i).0.to_string(),
                        ),
                        "R" => {
                            Step::Text(String::from("Numero di righe"), d.counts(&i).1.to_string())
                        }
                        _ => Step::Text(
                            format!(
                                "Stato di visibilità ({})",
                                d.states
                                    .iter()
                                    .map(|x| x.0.as_str())
                                    .collect::<Vec<_>>()
                                    .join("/")
                            ),
                            d.state(&i.st).map(|x| x.0.clone()).unwrap_or_default(),
                        ),
                    })
                }),
            ],
            |st, a| {
                let id = a[0].id();
                let mut i = inst_of(st, id);
                let Some(d) = dyn_of(st, id) else {
                    st.msg("Il blocco non è dinamico: i parametri si aggiungono nell'editor di blocchi (BE, poi PARAMETRIDINAMICI).");
                    return;
                };
                let v = a[2].text().trim().replace(',', ".");
                let n = v.parse::<f64>().ok();
                match a[1].text() {
                    "X" => i.dx = n.unwrap_or(i.dx),
                    "Y" => i.dy = n.unwrap_or(i.dy),
                    "F" => i.fx = !i.fx,
                    "G" => i.fy = !i.fy,
                    "C" => i.nx = n.map(|v| v.max(1.0) as u32).unwrap_or(i.nx),
                    "R" => i.ny = n.map(|v| v.max(1.0) as u32).unwrap_or(i.ny),
                    _ => match d.states.iter().find(|x| x.0.eq_ignore_ascii_case(&v)) {
                        Some(x) => i.st = x.0.clone(),
                        None => {
                            st.msg(format!("Stato «{v}» non trovato."));
                            return;
                        }
                    },
                }
                st.checkpoint("Proprietà dinamiche");
                set_inst(st, id, i);
            },
        ),
        "bcount" => form("bcount", vec![], |st, _| {
            let ids = std::mem::take(&mut st.sel);
            let top: Vec<Entity> = if ids.is_empty() {
                st.doc.ents().clone()
            } else {
                ids.iter().filter_map(|i| st.doc.get(*i).cloned()).collect()
            };
            let mut count = BTreeMap::new();
            for e in &top {
                count_ins(&st.doc, &e.geom, 1, &mut count, 0);
            }
            if count.is_empty() {
                st.msg("Nessun blocco inserito.");
                return;
            }
            let w = count
                .keys()
                .map(|k: &String| k.chars().count())
                .max()
                .unwrap_or(5)
                .max(6);
            st.msg(format!("{:<w$}  Quantità", "Blocco"));
            st.msg(format!("{}  --------", "-".repeat(w)));
            let mut tot = 0;
            for (k, n) in &count {
                st.msg(format!("{k:<w$}  {n}"));
                tot += n;
            }
            st.msg(format!(
                "{} blocchi diversi, {tot} istanze{}.",
                count.len(),
                if ids.is_empty() {
                    " nel disegno (anche quelle annidate)"
                } else {
                    " nella selezione"
                }
            ));
        }),
        "burst" => form(
            "burst",
            vec![Step::Sel("Selezionare i blocchi da spezzare:", is_ins)],
            |st, a| {
                let ids = a[0].sel().to_vec();
                st.checkpoint("Spezza blocco");
                let mut n = 0;
                let mut new = vec![];
                for id in ids {
                    let Some(e) = st.doc.get(id).cloned() else {
                        continue;
                    };
                    if let Geom::Insert { name, .. } = &e.geom {
                        if st.doc.blocks.get(name).is_some_and(|b| b.xref.is_some()) {
                            st.msg(format!(
                                "«{name}» è un riferimento esterno: si lascia com'è."
                            ));
                            continue;
                        }
                    }
                    let Some(parts) = modify::explode(&st.doc, &e) else {
                        continue;
                    };
                    st.doc.remove(&[id]);
                    for mut p in parts {
                        if p.props.lineweight == LineWeight::ByBlock {
                            p.props.lineweight = e.props.lineweight;
                        }
                        new.push(st.doc.add_entity(p));
                    }
                    n += 1;
                }
                st.msg(format!("Spezzati {n} blocchi in {} oggetti (gli attributi diventano testi col loro valore).", new.len()));
                st.sel = new;
            },
        ),
        "ncopy" => form(
            "ncopy",
            vec![Step::Pick(
                "Selezionare un oggetto dentro un blocco:",
                is_ins,
            )],
            |st, a| {
                let (id, p) = match &a[0] {
                    Ans::Pick(i, p) => (*i, *p),
                    _ => return,
                };
                let Some(mut e) = st.doc.get(id).cloned() else {
                    return;
                };
                // si scende fino all'oggetto più vicino al punto indicato
                for _ in 0..16 {
                    let Some(mut parts) = modify::explode(&st.doc, &e) else {
                        break;
                    };
                    for (k, q) in parts.iter_mut().enumerate() {
                        q.id = k as u64 + 1;
                    }
                    let Some(best) = snap::pick(&st.doc, &parts, p, 1e300) else {
                        break;
                    };
                    let next = parts.swap_remove((best - 1) as usize);
                    let nested = matches!(next.geom, Geom::Insert { .. });
                    e = next;
                    if !nested {
                        break;
                    }
                }
                if matches!(st.doc.get(id), Some(x) if x.geom == e.geom) {
                    st.msg("Nessun oggetto annidato trovato.");
                    return;
                }
                st.checkpoint("Copia annidata");
                let nid = st.doc.add_entity(e.clone());
                st.msg(format!(
                    "Copiato {} dal blocco (al suo posto: si può spostare con SPOSTA).",
                    e.geom.kind_name()
                ));
                st.sel = vec![nid];
            },
        ),
        "blkrepl" => form(
            "blkrepl",
            vec![
                Step::Lazy(|st, _| {
                    Some(Step::Text(
                        String::from("Blocco da sostituire"),
                        st.sel
                            .iter()
                            .filter_map(|i| st.doc.get(*i))
                            .find_map(|e| {
                                if let Geom::Insert { name, .. } = &e.geom {
                                    Some(name.clone())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default(),
                    ))
                }),
                Step::Text(String::from("Blocco che lo sostituisce"), String::new()),
            ],
            |st, a| {
                let (Some(old), Some(new)) = (
                    find_block(&st.doc, a[0].text()),
                    find_block(&st.doc, a[1].text()),
                ) else {
                    st.msg("Blocco non trovato.");
                    return;
                };
                if old == new || block_tree(&st.doc, &new).contains(&old) {
                    st.msg("Un blocco non può contenere se stesso.");
                    return;
                }
                st.checkpoint("Sostituisci blocco");
                let nd = st
                    .doc
                    .blocks
                    .get(&new)
                    .map(|b| b.dynamic.is_some())
                    .unwrap_or(false);
                let n = rename_inserts(&mut st.doc, &old, &new, !nd);
                st.msg(format!("{n} istanze di «{old}» sostituite con «{new}»."));
            },
        ),
        "brename" => form(
            "brename",
            vec![
                Step::Text(String::from("Blocco da rinominare"), String::new()),
                Step::Text(String::from("Nuovo nome"), String::new()),
            ],
            |st, a| {
                let Some(old) = find_block(&st.doc, a[0].text()) else {
                    st.msg("Blocco non trovato.");
                    return;
                };
                let new = a[1].text().trim().to_string();
                if new.is_empty() || new.starts_with('*') || st.doc.blocks.contains_key(&new) {
                    st.msg("Nome non valido o già usato.");
                    return;
                }
                st.checkpoint("Rinomina blocco");
                rename_block(&mut st.doc, &old, &new);
                st.msg(format!("Blocco «{old}» rinominato «{new}»."));
            },
        ),
        "bdelete" => form(
            "bdelete",
            vec![Step::Text(
                String::from("Blocco da eliminare (con tutte le sue istanze)"),
                String::new(),
            )],
            |st, a| {
                let Some(name) = find_block(&st.doc, a[0].text()) else {
                    st.msg("Blocco non trovato.");
                    return;
                };
                if st.doc.blocks.values().any(|b| {
                    b.name != name
                        && b.entities
                            .iter()
                            .any(|e| matches!(&e.geom, Geom::Insert { name: n, .. } if *n == name))
                }) {
                    st.msg(format!(
                        "«{name}» è usato dentro un altro blocco: toglierlo prima da lì."
                    ));
                    return;
                }
                st.checkpoint("Elimina blocco");
                let n = st.doc.detach_xref(&name);
                st.msg(format!("Blocco «{name}» eliminato con {n} istanze."));
            },
        ),
        "bselect" => form(
            "bselect",
            vec![Step::Pick(
                "Selezionare un blocco: si scelgono tutte le sue istanze",
                is_ins,
            )],
            |st, a| {
                let Some(Geom::Insert { name, .. }) = st.doc.get(a[0].id()).map(|e| e.geom.clone())
                else {
                    return;
                };
                let ids: Vec<EntityId> = st
                    .doc
                    .ents()
                    .iter()
                    .filter(|e| matches!(&e.geom, Geom::Insert { name: n, .. } if *n == name))
                    .map(|e| e.id)
                    .collect();
                st.msg(format!("{} istanze di «{name}» selezionate.", ids.len()));
                st.sel = ids;
            },
        ),
        "blib" => form("blib", vec![], |st, _| st.panel_request = Some("blib")),
        "bmanager" => form("bmanager", vec![], |st, _| {
            st.panel_request = Some("bmanager")
        }),
        _ => {
            let _ = any;
            return None;
        }
    })
}

/* ---------- editor di blocchi ---------- */

pub fn user_blocks(doc: &Document) -> Vec<String> {
    doc.blocks
        .iter()
        .filter(|(k, b)| !k.starts_with('*') && b.xref.is_none() && !k.contains('|'))
        .map(|(k, _)| k.clone())
        .collect()
}

fn find_block(doc: &Document, t: &str) -> Option<String> {
    let t = t.trim();
    doc.blocks
        .keys()
        .find(|k| k.eq_ignore_ascii_case(t))
        .cloned()
}

/// I blocchi che `name` tira dentro (lui compreso).
pub fn block_tree(doc: &Document, name: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![name.to_string()];
    while let Some(n) = todo.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        if let Some(b) = doc.blocks.get(&n) {
            for e in &b.entities {
                if let Geom::Insert { name, .. } = &e.geom {
                    todo.push(name.clone());
                }
            }
        }
    }
    seen
}

pub fn enter(st: &mut State, name: &str) {
    if st.doc.bedit.is_some() {
        st.msg("L'editor di blocchi è già aperto: chiudilo con CHIUDIBLOCCO.");
        return;
    }
    let name = find_block(&st.doc, name).unwrap_or_else(|| name.trim().to_string());
    if name.is_empty()
        || name.starts_with('*')
        || name.contains(['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '`'])
    {
        st.msg("Nome di blocco non valido.");
        return;
    }
    let def = st.doc.blocks.get(&name).cloned();
    if def.as_ref().is_some_and(|b| b.xref.is_some()) {
        st.msg(format!(
            "«{name}» è un riferimento esterno: si modifica nel suo file."
        ));
        return;
    }
    st.checkpoint(&format!("Editor del blocco «{name}»"));
    let host = std::mem::take(&mut st.doc.model);
    let (base, dynamic) = def
        .as_ref()
        .map(|b| (b.base, b.dynamic.clone()))
        .unwrap_or((P2::ZERO, None));
    st.doc.bedit = Some(BlockEdit {
        name: name.clone(),
        host,
        host_space: st.doc.space,
        base,
        saved_base: base,
        dynamic,
        is_new: def.is_none(),
    });
    st.doc.space = Space::Model;
    for e in def.map(|b| b.entities).unwrap_or_default() {
        st.doc.add_entity(e);
    }
    st.sel.clear();
    st.view_request = Some(crate::ViewRequest::Extents);
    st.msg(format!(
        "Editor di blocchi: «{name}»{}. Si disegna e si modifica con tutti i comandi; SALVABLOCCO (BSAVE) salva, CHIUDIBLOCCO (BC) torna al disegno, PUNTOBASE e PARAMETRIDINAMICI per il punto base e i parametri.",
        if st.doc.bedit.as_ref().is_some_and(|b| b.is_new) { " (nuovo)" } else { "" }
    ));
}

/// Gli oggetti dell'editor come entità della definizione.
fn editor_entities(st: &State) -> Vec<Entity> {
    st.doc
        .model
        .iter()
        .enumerate()
        .map(|(i, e)| Entity {
            id: i as u64 + 1,
            ..e.clone()
        })
        .collect()
}

/// Ci sono modifiche non salvate nell'editor?
pub fn dirty(st: &State) -> bool {
    let Some(b) = &st.doc.bedit else { return false };
    let Some(def) = st.doc.blocks.get(&b.name) else {
        return true;
    };
    if b.base != def.base || b.dynamic != def.dynamic || st.doc.model.len() != def.entities.len() {
        return true;
    }
    st.doc
        .model
        .iter()
        .zip(def.entities.iter())
        .any(|(a, d)| a.geom != d.geom || a.props != d.props)
}

pub fn save(st: &mut State, as_name: Option<String>) -> bool {
    let Some(b) = st.doc.bedit.clone() else {
        st.msg("Questo comando vale dentro l'editor di blocchi: aprilo con EDITABLOCCO (BE).");
        return false;
    };
    let name = as_name.clone().unwrap_or(b.name.clone());
    if let Some(bad) = st.doc.model.iter().find_map(|e| match &e.geom {
        Geom::Insert { name: n, .. } if *n == name || block_tree(&st.doc, n).contains(&name) => {
            Some(n.clone())
        }
        _ => None,
    }) {
        st.msg(format!("Non salvato: «{name}» finirebbe per contenere se stesso attraverso «{bad}». Togli quell'istanza."));
        return false;
    }
    st.checkpoint("Salva blocco");
    let ents = editor_entities(st);
    let n = ents.len();
    st.doc.blocks.insert(
        name.clone(),
        Block {
            name: name.clone(),
            base: b.base,
            entities: ents,
            xref: None,
            dynamic: b.dynamic.clone(),
        },
    );
    let mut moved = 0;
    if as_name.is_none() && b.base != b.saved_base && !b.is_new {
        moved = keep_instances(st, &name, b.base - b.saved_base);
    }
    if let Some(e) = &mut st.doc.bedit {
        e.saved_base = e.base;
        e.name = name.clone();
        e.is_new = false;
    }
    let uses = uses(&st.doc, &name);
    st.msg(format!(
        "Blocco «{name}» salvato con {n} oggetti{}{}{}.",
        if uses > 0 {
            format!(": {uses} istanze aggiornate")
        } else {
            " (ancora nessuna istanza nel disegno)".into()
        },
        if moved > 0 {
            format!(". Punto base spostato: le {moved} istanze sono rimaste al loro posto")
        } else {
            String::new()
        },
        if b.dynamic.is_some() {
            ". Dinamico"
        } else {
            ""
        }
    ));
    true
}

/// Il punto base è cambiato di `d`: si spostano gli inserimenti perché il disegno resti com'era.
fn keep_instances(st: &mut State, name: &str, d: P2) -> usize {
    let mut n = 0;
    let mut fix = |e: &mut Entity| {
        if let Geom::Insert {
            name: bn,
            p,
            sx,
            sy,
            rot,
            ..
        } = &mut e.geom
        {
            if bn == name {
                let v = Affine::rotate(*rot).apply(p2(d.x * *sx, d.y * *sy));
                *p = *p + v;
                n += 1;
            }
        }
    };
    if let Some(b) = &mut st.doc.bedit {
        b.host.iter_mut().for_each(&mut fix);
    }
    for l in &mut st.doc.layouts {
        l.entities.iter_mut().for_each(&mut fix);
    }
    for (k, b) in st.doc.blocks.iter_mut() {
        if k != name {
            b.entities.iter_mut().for_each(&mut fix);
        }
    }
    n
}

pub fn leave(st: &mut State) {
    let Some(b) = st.doc.bedit.take() else { return };
    st.doc.model = b.host;
    st.doc.space = b.host_space;
    st.sel.clear();
    st.view_request = Some(crate::ViewRequest::Previous);
    let hint = if st.doc.blocks.contains_key(&b.name) && uses(&st.doc, &b.name) == 0 {
        format!(": ora «{}» si inserisce con INSERISCI (I)", b.name)
    } else {
        String::new()
    };
    st.msg(format!("Editor di blocchi chiuso{hint}."));
}

pub fn uses(doc: &Document, name: &str) -> usize {
    let is = |e: &Entity| matches!(&e.geom, Geom::Insert { name: n, .. } if n == name);
    let host = doc.bedit.as_ref().map(|b| &b.host).unwrap_or(&doc.model);
    host.iter().filter(|e| is(e)).count()
        + doc
            .layouts
            .iter()
            .flat_map(|l| l.entities.iter())
            .filter(|e| is(e))
            .count()
        + doc
            .blocks
            .values()
            .flat_map(|b| b.entities.iter())
            .filter(|e| is(e))
            .count()
}

fn cur_param(st: &State, k: usize) -> String {
    let Some(b) = &st.doc.bedit else {
        return String::new();
    };
    let d = b.dynamic.clone().unwrap_or_default();
    let o = |v: Option<f64>, base: f64| v.map(|x| fmt(x - base)).unwrap_or_else(|| ".".into());
    match k {
        0 => o(d.sx, b.base.x),
        1 => o(d.sy, b.base.y),
        2 => o(d.fx, b.base.x),
        3 => o(d.fy, b.base.y),
        4 => {
            d.ar.map(|a| format!("{},{},{}", fmt(a.dx), fmt(a.dy), a.max))
                .unwrap_or_else(|| ".".into())
        }
        _ => {
            let t = dynblock::states_str(&d.states);
            if t.is_empty() {
                ".".into()
            } else {
                t
            }
        }
    }
}

/* ---------- istanze ---------- */

fn dyn_of(st: &State, id: EntityId) -> Option<DynDef> {
    let Some(Geom::Insert { name, .. }) = st.doc.get(id).map(|e| &e.geom) else {
        return None;
    };
    st.doc.blocks.get(name)?.dynamic.clone()
}
fn inst_of(st: &State, id: EntityId) -> DynInst {
    match st.doc.get(id).map(|e| &e.geom) {
        Some(Geom::Insert { dynv: Some(i), .. }) => (**i).clone(),
        _ => DynInst::default(),
    }
}
fn set_inst(st: &mut State, id: EntityId, i: DynInst) {
    if let Some(Geom::Insert { dynv, .. }) = st.doc.get_mut(id).map(|e| &mut e.geom) {
        *dynv = (!i.is_default()).then(|| Box::new(i));
    }
}

fn count_ins(
    doc: &Document,
    g: &Geom,
    mul: usize,
    out: &mut BTreeMap<String, usize>,
    depth: usize,
) {
    let Geom::Insert { name, .. } = g else { return };
    if depth > 16 {
        return;
    }
    if !name.starts_with('*') {
        *out.entry(name.clone()).or_default() += mul;
    }
    if let Some(b) = doc.blocks.get(name) {
        for e in &b.entities {
            count_ins(doc, &e.geom, mul, out, depth + 1);
        }
    }
}

/// Fa puntare a `new` tutte le istanze di `old` (nel disegno, nei layout e nei blocchi).
pub fn rename_inserts(doc: &mut Document, old: &str, new: &str, drop_dyn: bool) -> usize {
    let mut n = 0;
    let mut fix = |e: &mut Entity| {
        if let Geom::Insert { name, dynv, .. } = &mut e.geom {
            if name == old {
                *name = new.to_string();
                if drop_dyn {
                    *dynv = None;
                }
                n += 1;
            }
        }
    };
    doc.model.iter_mut().for_each(&mut fix);
    if let Some(b) = &mut doc.bedit {
        b.host.iter_mut().for_each(&mut fix);
    }
    for l in &mut doc.layouts {
        l.entities.iter_mut().for_each(&mut fix);
    }
    for b in doc.blocks.values_mut() {
        b.entities.iter_mut().for_each(&mut fix);
    }
    n
}

pub fn rename_block(doc: &mut Document, old: &str, new: &str) {
    if let Some(mut b) = doc.blocks.remove(old) {
        b.name = new.to_string();
        doc.blocks.insert(new.to_string(), b);
    }
    rename_inserts(doc, old, new, false);
}

/// Definisce (o ridefinisce) il blocco `name` col modello di un altro disegno: la libreria di
/// blocchi e l'inserimento di un file. Livelli, stili e blocchi annidati mancanti vengono copiati.
pub fn define_from_document(doc: &mut Document, name: &str, x: &Document) {
    for l in &x.layers {
        if doc.layer(&l.name).is_none() {
            doc.layers.push(l.clone());
        }
    }
    for (k, b) in &x.blocks {
        if !doc.blocks.contains_key(k) && !k.starts_with('*') && b.xref.is_none() {
            doc.blocks.insert(k.clone(), b.clone());
        }
    }
    for t in &x.text_styles {
        if !doc
            .text_styles
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&t.name))
        {
            doc.text_styles.push(t.clone());
        }
    }
    let ents: Vec<Entity> = x
        .model
        .iter()
        .enumerate()
        .map(|(i, e)| Entity {
            id: i as u64 + 1,
            ..e.clone()
        })
        .collect();
    doc.blocks.insert(
        name.to_string(),
        Block {
            name: name.to_string(),
            base: P2::ZERO,
            entities: ents,
            xref: None,
            dynamic: None,
        },
    );
}

impl crate::Engine {
    /// Libreria di blocchi: il disegno `x` diventa il blocco `name` e si comincia a inserirlo.
    pub fn insert_library_block(&mut self, name: &str, x: &Document, scale: f64, rot_deg: f64) {
        let name: String = name
            .chars()
            .map(|c| if "<>/\\\":;?*|=`".contains(c) { '_' } else { c })
            .collect();
        self.st.checkpoint("Blocco dalla libreria");
        define_from_document(&mut self.st.doc, &name, x);
        self.st.vars.insert_name = name.clone();
        self.st.vars.insert_scale = scale;
        self.st.vars.insert_rot = rot_deg;
        self.st.msg(format!(
            "Blocco «{name}» dalla libreria: {} oggetti.",
            x.model.len()
        ));
        self.run("insert");
        self.enter();
    }
}
