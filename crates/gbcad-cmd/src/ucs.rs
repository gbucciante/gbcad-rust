//! UCS: sistema di coordinate utente (origine e rotazione nel piano), come in AutoCAD 2D.

use gbcad_core::*;

use crate::{Command, Flow, Input, State, Ucs, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "ucs" => Box::new(UcsCmd {
            step: 0,
            origin: P2::ZERO,
        }),
        _ => return None,
    })
}

struct UcsCmd {
    step: u8,
    origin: P2,
}

fn set(st: &mut State, u: Ucs) {
    let old = st.ucs;
    st.ucs_prev.push(old);
    if st.ucs_prev.len() > 10 {
        st.ucs_prev.remove(0);
    }
    st.ucs = u;
}

impl UcsCmd {
    fn ask_main(&self, st: &mut State) {
        st.msg(format!(
            "Nome UCS corrente:  *{}*",
            if st.ucs.is_world() {
                "GLOBALE"
            } else {
                "SENZA NOME"
            }
        ));
        st.ask_pt(
            "Specificare origine dell'UCS o [Oggetto/Precedente/Globale/Z] <Globale>:",
            None,
        );
        st.kw(&[
            ("OG", "Oggetto"),
            ("P", "Precedente"),
            ("G", "Globale"),
            ("Z", "Z"),
        ]);
    }
}

impl Command for UcsCmd {
    fn name(&self) -> &'static str {
        "ucs"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask_main(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Enter) => {
                set(st, Ucs::default());
                st.msg("UCS globale (WCS).");
                Flow::Done
            }
            (0, Input::Keyword(k)) => match k.as_str() {
                "G" => {
                    set(st, Ucs::default());
                    st.msg("UCS globale (WCS).");
                    Flow::Done
                }
                "P" => {
                    match st.ucs_prev.pop() {
                        Some(u) => st.ucs = u,
                        None => st.msg("Nessun UCS precedente."),
                    }
                    Flow::Done
                }
                "Z" => {
                    self.step = 2;
                    st.ask(
                        Want::Value,
                        "Specificare angolo di rotazione attorno all'asse Z <90>:",
                    );
                    st.prompt.base = Some(st.ucs.origin);
                    Flow::Continue
                }
                "OG" => {
                    self.step = 3;
                    st.ask(Want::Entity, "Selezionare l'oggetto a cui allineare l'UCS:");
                    Flow::Continue
                }
                _ => Flow::Continue,
            },
            (0, Input::Point(p)) => {
                self.origin = p;
                self.step = 1;
                st.ask_pt("Specificare punto sull'asse X o <accetta>:", Some(p));
                Flow::Continue
            }
            (1, Input::Enter) => {
                let a = st.ucs.angle;
                set(
                    st,
                    Ucs {
                        origin: self.origin,
                        angle: a,
                    },
                );
                Flow::Done
            }
            (1, Input::Point(p)) => {
                let d = p - self.origin;
                if d.len() < 1e-12 {
                    st.msg("Il punto deve essere diverso dall'origine.");
                    return Flow::Continue;
                }
                set(
                    st,
                    Ucs {
                        origin: self.origin,
                        angle: d.angle(),
                    },
                );
                Flow::Done
            }
            (2, inp) => {
                let deg = match inp {
                    Input::Value(v) => v,
                    Input::Enter => 90.0,
                    Input::Point(p) => (st.ucs.vec_to_ucs(p - st.ucs.origin)).angle().to_degrees(),
                    _ => return Flow::Continue,
                };
                let u = st.ucs;
                set(
                    st,
                    Ucs {
                        origin: u.origin,
                        angle: geom::norm_ang(u.angle + deg.to_radians()),
                    },
                );
                Flow::Done
            }
            (3, Input::Pick(id, at)) => {
                let Some(e) = st.doc.get(id) else {
                    return Flow::Continue;
                };
                // come AutoCAD: origine nell'estremo più vicino, asse X lungo l'oggetto
                let (o, x) = match &e.geom {
                    Geom::Line { a, b } => {
                        if a.dist(at) <= b.dist(at) {
                            (*a, *b - *a)
                        } else {
                            (*b, *a - *b)
                        }
                    }
                    Geom::Polyline { verts, closed, .. } => {
                        let segs = Geom::poly_segments(verts, *closed);
                        let best = segs.iter().min_by(|s, t| {
                            geom::seg_dist(at, s.0, s.1)
                                .partial_cmp(&geom::seg_dist(at, t.0, t.1))
                                .unwrap()
                        });
                        match best {
                            Some((a, b, _)) => (*a, *b - *a),
                            None => return Flow::Done,
                        }
                    }
                    Geom::Circle { c, .. } => (*c, at - *c),
                    Geom::Arc { c, r, a0, .. } => (*c, P2::polar(*r, *a0)),
                    Geom::Text { p, rot, .. } | Geom::MText { p, rot, .. } => {
                        (*p, P2::polar(1.0, *rot))
                    }
                    Geom::Insert { p, rot, .. } => (*p, P2::polar(1.0, *rot)),
                    _ => {
                        st.msg("Oggetto non adatto per allineare l'UCS.");
                        return Flow::Continue;
                    }
                };
                set(
                    st,
                    Ucs {
                        origin: o,
                        angle: if x.len() > 1e-12 { x.angle() } else { 0.0 },
                    },
                );
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
}
