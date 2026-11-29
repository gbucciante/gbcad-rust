//! ORTOGRAFIA (SPELL): ricerca delle parole sconosciute nei testi del disegno e loro correzione.
//! Il dialogo è nell'applicazione; qui la scansione e le sostituzioni, che si possono provare.

use gbcad_core::*;

/// Dove controllare, come nel dialogo di AutoCAD.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Where {
    #[default]
    All,
    Current,
    Selected,
}

/// Un testo da controllare: entità e campo (per i blocchi l'attributo, per le tabelle la cella).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub space: Space,
    pub id: EntityId,
}

/// Una parola sconosciuta trovata. `a..b` sono byte nel testo semplice del campo.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub t: Target,
    pub field: usize,
    pub a: usize,
    pub b: usize,
    pub word: String,
    /// il testo semplice del campo, per mostrare il contesto
    pub text: String,
}

/// Il punto da cui riprende la ricerca.
#[derive(Clone, Copy, Default, Debug)]
pub struct Cursor {
    pub target: usize,
    pub field: usize,
    pub offset: usize,
}

/// I testi dell'entità, nell'ordine dei campi.
pub fn fields(g: &Geom) -> Vec<&str> {
    match g {
        Geom::Text { value, .. } | Geom::MText { value, .. } => vec![value],
        Geom::Dim { text, .. } | Geom::Leader { text, .. } => vec![text],
        Geom::AttDef { prompt, value, .. } => vec![prompt, value],
        Geom::Insert { attrs, .. } => attrs.iter().map(|a| a.1.as_str()).collect(),
        Geom::Table { cells, .. } => cells.iter().map(|s| s.as_str()).collect(),
        _ => vec![],
    }
}

fn field_mut(g: &mut Geom, i: usize) -> Option<&mut String> {
    match g {
        Geom::Text { value, .. } | Geom::MText { value, .. } if i == 0 => Some(value),
        Geom::Dim { text, .. } | Geom::Leader { text, .. } if i == 0 => Some(text),
        Geom::AttDef { prompt, value, .. } => [prompt, value].into_iter().nth(i),
        Geom::Insert { attrs, .. } => attrs.get_mut(i).map(|a| &mut a.1),
        Geom::Table { cells, .. } => cells.get_mut(i),
        _ => None,
    }
}

/// Testo semplice di una stringa con codici di formattazione del testo multiriga, e per ogni byte
/// del testo semplice la posizione nel testo originale (più una in fondo).
pub fn plain_map(raw: &str) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut map = vec![];
    let b = raw.as_bytes();
    let mut i = 0;
    let push = |out: &mut String, map: &mut Vec<usize>, s: &str, at: usize| {
        for _ in 0..s.len() {
            map.push(at);
        }
        out.push_str(s);
    };
    while i < raw.len() {
        let c = raw[i..].chars().next().unwrap_or(' ');
        match c {
            '\\' if i + 1 < raw.len() => {
                let k = b[i + 1] as char;
                match k {
                    'P' | 'X' => {
                        push(&mut out, &mut map, "\n", i);
                        i += 2;
                    }
                    '~' => {
                        push(&mut out, &mut map, " ", i);
                        i += 2;
                    }
                    '\\' | '{' | '}' => {
                        map.push(i + 1);
                        out.push(k);
                        i += 2;
                    }
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'N' => i += 2,
                    // \f…; \H…; \C…; \S…; ecc.: fino al punto e virgola
                    _ => {
                        let end = raw[i..].find(';').map(|e| i + e + 1).unwrap_or(raw.len());
                        if k == 'S' {
                            push(&mut out, &mut map, " ", i);
                        }
                        i = end;
                    }
                }
            }
            '{' | '}' => i += 1,
            _ => {
                let l = c.len_utf8();
                for j in 0..l {
                    map.push(i + j);
                }
                out.push(c);
                i += l;
            }
        }
    }
    map.push(raw.len());
    (out, map)
}

/// I testi da controllare.
pub fn targets(doc: &Document, wh: Where, sel: &[EntityId]) -> Vec<Target> {
    let spaces: Vec<Space> = match wh {
        Where::All => std::iter::once(Space::Model).chain((0..doc.layouts.len()).map(Space::Layout)).collect(),
        _ => vec![doc.space],
    };
    let mut out = vec![];
    for s in spaces {
        for e in doc.space_ents(s) {
            if (wh != Where::Selected || sel.contains(&e.id)) && !fields(&e.geom).is_empty() && doc.is_visible(e) {
                out.push(Target { space: s, id: e.id });
            }
        }
    }
    out
}

fn geom_of(doc: &Document, t: Target) -> Option<&Geom> {
    doc.space_ents(t.space).iter().find(|e| e.id == t.id).map(|e| &e.geom)
}

/// La prossima parola sconosciuta a partire dal cursore (compreso).
pub fn next(doc: &Document, ts: &[Target], cur: Cursor) -> Option<Hit> {
    for (ti, t) in ts.iter().enumerate().skip(cur.target) {
        let Some(g) = geom_of(doc, *t) else { continue };
        for (fi, raw) in fields(g).into_iter().enumerate() {
            if ti == cur.target && fi < cur.field {
                continue;
            }
            let from = if ti == cur.target && fi == cur.field { cur.offset } else { 0 };
            let (plain, _) = plain_map(raw);
            if let Some(&(a, b)) = spell::misspelled(&plain).iter().find(|w| w.0 >= from) {
                return Some(Hit { t: *t, field: fi, a, b, word: plain[a..b].to_string(), text: plain });
            }
        }
    }
    None
}

/// Il cursore subito dopo la parola (per «Ignora»), o dopo la sostituzione lunga `new_len`.
pub fn after(ts: &[Target], h: &Hit, new_len: usize) -> Cursor {
    let target = ts.iter().position(|t| *t == h.t).unwrap_or(0);
    Cursor { target, field: h.field, offset: h.a + new_len }
}

/// Sostituisce la parola trovata. Falso se nel frattempo il testo è cambiato.
pub fn replace(doc: &mut Document, h: &Hit, new: &str) -> bool {
    let Some(e) = doc.space_ents_mut(h.t.space).iter_mut().find(|e| e.id == h.t.id) else { return false };
    let Some(s) = field_mut(&mut e.geom, h.field) else { return false };
    let (plain, map) = plain_map(s);
    if plain.get(h.a..h.b) != Some(h.word.as_str()) {
        return false;
    }
    let (ra, rb) = (map[h.a], map[h.b - 1] + 1);
    s.replace_range(ra..rb, new);
    true
}

/// «Cambia tutto»: ogni occorrenza della parola (come parola intera) nei testi. Quante.
pub fn replace_all(doc: &mut Document, ts: &[Target], word: &str, new: &str) -> usize {
    let mut n = 0;
    for t in ts {
        let Some(fs) = geom_of(doc, *t).map(|g| fields(g).into_iter().map(|s| s.to_string()).collect::<Vec<_>>()) else { continue };
        for (fi, raw) in fs.iter().enumerate() {
            let (plain, _) = plain_map(raw);
            // dall'ultima alla prima, così le posizioni delle precedenti restano valide
            for &(a, b) in spell::words(&plain).iter().rev().filter(|&&(a, b)| &plain[a..b] == word) {
                let h = Hit { t: *t, field: fi, a, b, word: word.into(), text: plain.clone() };
                n += usize::from(replace(doc, &h, new));
            }
        }
    }
    n
}
