//! Blocchi dinamici, come in GB-CAD: allungamento (un taglio in X e/o Y, i punti oltre il taglio
//! si spostano), ribaltamento (assi verticale/orizzontale), serie (copie a passo fisso) e stati di
//! visibilità (ogni stato mostra solo i livelli indicati; i livelli non elencati in nessuno stato
//! restano sempre visibili).
//!
//! Le posizioni dei tagli e degli assi sono nel sistema del blocco (come le sue entità).

use crate::entity::Entity;
use crate::geom::{p2, Affine, BBox, P2};
use crate::modify;

/// Serie: passo in X e in Y, numero massimo di copie per direzione.
#[derive(Clone, Debug, PartialEq)]
pub struct DynArray {
    pub dx: f64,
    pub dy: f64,
    pub max: u32,
}

/// Parametri dinamici della definizione del blocco.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DynDef {
    /// Taglio dell'allungamento orizzontale (X nel blocco).
    pub sx: Option<f64>,
    /// Taglio dell'allungamento verticale (Y nel blocco).
    pub sy: Option<f64>,
    /// Asse di ribaltamento orizzontale (una retta verticale x = fx).
    pub fx: Option<f64>,
    /// Asse di ribaltamento verticale (una retta orizzontale y = fy).
    pub fy: Option<f64>,
    pub ar: Option<DynArray>,
    /// Stati di visibilità: nome e livelli mostrati.
    pub states: Vec<(String, Vec<String>)>,
}

/// I valori di un'istanza.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DynInst {
    pub dx: f64,
    pub dy: f64,
    pub fx: bool,
    pub fy: bool,
    pub nx: u32,
    pub ny: u32,
    /// Stato di visibilità (vuoto = il primo).
    pub st: String,
}

impl DynInst {
    pub fn is_default(&self) -> bool {
        self.dx == 0.0
            && self.dy == 0.0
            && !self.fx
            && !self.fy
            && self.nx <= 1
            && self.ny <= 1
            && self.st.is_empty()
    }
    /// Testo compatto per i dati estesi del DXF: "dx;dy;fx;fy;nx;ny;stato".
    pub fn encode(&self) -> String {
        format!(
            "{};{};{};{};{};{};{}",
            self.dx,
            self.dy,
            self.fx as u8,
            self.fy as u8,
            self.nx.max(1),
            self.ny.max(1),
            self.st.replace(';', ",")
        )
    }
    pub fn decode(s: &str) -> Option<DynInst> {
        let v: Vec<&str> = s.splitn(7, ';').collect();
        if v.len() < 6 {
            return None;
        }
        let f = |i: usize| v[i].trim().parse::<f64>().ok();
        Some(DynInst {
            dx: f(0)?,
            dy: f(1)?,
            fx: v[2].trim() == "1",
            fy: v[3].trim() == "1",
            nx: f(4)? as u32,
            ny: f(5)? as u32,
            st: v.get(6).map(|s| s.to_string()).unwrap_or_default(),
        })
    }
}

impl DynDef {
    pub fn is_empty(&self) -> bool {
        self.sx.is_none()
            && self.sy.is_none()
            && self.fx.is_none()
            && self.fy.is_none()
            && self.ar.is_none()
            && self.states.is_empty()
    }

    /// Lo stato effettivo di un'istanza (il primo se il nome manca o non esiste).
    pub fn state<'a>(&'a self, st: &str) -> Option<&'a (String, Vec<String>)> {
        self.states
            .iter()
            .find(|s| s.0.eq_ignore_ascii_case(st))
            .or(self.states.first())
    }

    /// Se un'entità del blocco (sul livello `layer`) si vede nello stato `st`.
    pub fn visible(&self, layer: &str, st: &str) -> bool {
        let Some(s) = self.state(st) else { return true };
        let used = self
            .states
            .iter()
            .any(|x| x.1.iter().any(|l| l.eq_ignore_ascii_case(layer)));
        !used || s.1.iter().any(|l| l.eq_ignore_ascii_case(layer))
    }

    /// Numero di copie della serie in X e in Y.
    pub fn counts(&self, i: &DynInst) -> (u32, u32) {
        match &self.ar {
            None => (1, 1),
            Some(a) => {
                let mx = if a.max > 0 { a.max } else { 100 };
                (i.nx.clamp(1, mx), i.ny.clamp(1, mx))
            }
        }
    }

    /// Le entità di un'istanza nel sistema del blocco.
    pub fn apply(&self, ents: &[Entity], i: &DynInst) -> Vec<Entity> {
        let big = 1e300;
        let mut base = Vec::new();
        for e in ents {
            if !self.visible(&e.props.layer, &i.st) {
                continue;
            }
            let mut g = e.geom.clone();
            if let (Some(sx), true) = (self.sx, i.dx != 0.0) {
                let bb = BBox {
                    min: p2(sx + 1e-12, -big),
                    max: p2(big, big),
                };
                g = modify::stretch(&g, &bb, p2(i.dx, 0.0));
            }
            if let (Some(sy), true) = (self.sy, i.dy != 0.0) {
                let bb = BBox {
                    min: p2(-big, sy + 1e-12),
                    max: p2(big, big),
                };
                g = modify::stretch(&g, &bb, p2(0.0, i.dy));
            }
            if let (Some(fx), true) = (self.fx, i.fx) {
                g = g.transformed(&Affine::mirror(p2(fx, 0.0), p2(fx, 1.0)));
            }
            if let (Some(fy), true) = (self.fy, i.fy) {
                g = g.transformed(&Affine::mirror(p2(0.0, fy), p2(1.0, fy)));
            }
            base.push(Entity {
                id: e.id,
                props: e.props.clone(),
                geom: g,
            });
        }
        let (nx, ny) = self.counts(i);
        let Some(a) = &self.ar else { return base };
        if nx <= 1 && ny <= 1 {
            return base;
        }
        let mut out = Vec::with_capacity(base.len() * (nx * ny) as usize);
        for ix in 0..nx {
            for iy in 0..ny {
                let m = Affine::translate(p2(ix as f64 * a.dx, iy as f64 * a.dy));
                for e in &base {
                    out.push(Entity {
                        id: e.id,
                        props: e.props.clone(),
                        geom: if ix == 0 && iy == 0 {
                            e.geom.clone()
                        } else {
                            e.geom.transformed(&m)
                        },
                    });
                }
            }
        }
        out
    }

    /// Le maniglie dinamiche di un'istanza, nel sistema del blocco: (tipo, punto).
    /// Tipi: 'X' allungamento orizzontale, 'Y' verticale, 'F'/'G' ribaltamenti, 'A' serie, 'S' stato.
    pub fn grips(&self, ext: Option<BBox>, base: P2, i: &DynInst) -> Vec<(char, P2)> {
        let bb = ext.unwrap_or(BBox {
            min: base,
            max: base,
        });
        let mid = bb.center();
        let mut v = Vec::new();
        if let Some(sx) = self.sx {
            v.push(('X', p2(bb.max.x.max(sx), mid.y)));
        }
        if let Some(sy) = self.sy {
            v.push(('Y', p2(mid.x, bb.max.y.max(sy))));
        }
        if let Some(fx) = self.fx {
            v.push(('F', p2(fx, bb.min.y)));
        }
        if let Some(fy) = self.fy {
            v.push(('G', p2(bb.min.x, fy)));
        }
        if let Some(a) = &self.ar {
            // in fondo all'ultima copia della serie
            let (nx, ny) = self.counts(i);
            v.push((
                'A',
                bb.max + p2(a.dx * (nx - 1) as f64, a.dy * (ny - 1) as f64),
            ));
        }
        if !self.states.is_empty() {
            v.push(('S', p2(bb.min.x, bb.max.y)));
        }
        v
    }
}

/// Testo per i dati estesi del DXF della definizione.
pub fn encode_def(d: &DynDef) -> Vec<String> {
    let o = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    let mut out = vec![format!("{};{};{};{}", o(d.sx), o(d.sy), o(d.fx), o(d.fy))];
    out.push(match &d.ar {
        Some(a) => format!("{};{};{}", a.dx, a.dy, a.max),
        None => String::new(),
    });
    out.push(states_str(&d.states));
    out
}

pub fn decode_def(v: &[String]) -> Option<DynDef> {
    let first = v.first()?;
    let f: Vec<Option<f64>> = first
        .split(';')
        .map(|s| s.trim().parse::<f64>().ok())
        .collect();
    let g = |i: usize| f.get(i).copied().flatten();
    let ar = v.get(1).and_then(|s| {
        let a: Vec<f64> = s.split(';').filter_map(|x| x.trim().parse().ok()).collect();
        (a.len() == 3).then(|| DynArray {
            dx: a[0],
            dy: a[1],
            max: a[2] as u32,
        })
    });
    let d = DynDef {
        sx: g(0),
        sy: g(1),
        fx: g(2),
        fy: g(3),
        ar,
        states: v.get(2).map(|s| parse_states(s)).unwrap_or_default(),
    };
    (!d.is_empty()).then_some(d)
}

/// «Nome: livello1, livello2; Nome2: livello3»
pub fn states_str(sts: &[(String, Vec<String>)]) -> String {
    sts.iter()
        .map(|(n, l)| format!("{n}: {}", l.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn parse_states(s: &str) -> Vec<(String, Vec<String>)> {
    let mut o: Vec<(String, Vec<String>)> = Vec::new();
    for part in s.split(';') {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let (n, l) = match t.find(':') {
            Some(k) => (t[..k].trim(), &t[k + 1..]),
            None => (t, ""),
        };
        if n.is_empty() || o.iter().any(|x| x.0 == n) {
            continue;
        }
        o.push((
            n.to_string(),
            l.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
        ));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Entity, Geom};

    #[test]
    fn allungamento_ribaltamento_serie_stati() {
        let mut a = Entity::new(Geom::Line {
            a: p2(0.0, 0.0),
            b: p2(10.0, 0.0),
        });
        a.props.layer = "APERTA".into();
        let mut b = Entity::new(Geom::Line {
            a: p2(0.0, 0.0),
            b: p2(0.0, 5.0),
        });
        b.props.layer = "CHIUSA".into();
        let d = DynDef {
            sx: Some(5.0),
            fx: Some(0.0),
            ar: Some(DynArray {
                dx: 20.0,
                dy: 0.0,
                max: 10,
            }),
            states: parse_states("Aperta: APERTA; Chiusa: CHIUSA"),
            ..Default::default()
        };
        let i = DynInst {
            dx: 4.0,
            ..Default::default()
        };
        let r = d.apply(&[a.clone(), b.clone()], &i);
        assert_eq!(r.len(), 1);
        assert_eq!(
            r[0].geom,
            Geom::Line {
                a: p2(0.0, 0.0),
                b: p2(14.0, 0.0)
            }
        );
        let i = DynInst {
            fx: true,
            nx: 3,
            ny: 1,
            st: "Chiusa".into(),
            ..Default::default()
        };
        let r = d.apply(&[a, b], &i);
        assert_eq!(r.len(), 3);
        assert!(matches!(r[2].geom, Geom::Line { a, .. } if (a.x - 40.0).abs() < 1e-9));
        assert_eq!(DynInst::decode(&i.encode()), Some(i));
        assert_eq!(decode_def(&encode_def(&d)), Some(d));
    }
}
