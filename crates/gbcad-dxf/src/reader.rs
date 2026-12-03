//! Lettore DXF ASCII: HEADER, TABLES (LAYER, LTYPE), BLOCKS, ENTITIES.

use crate::text::{clean_mtext, decode_dxf_text};
use crate::DxfError;
use gbcad_core::geom::rad;
use gbcad_core::*;
use gbcad_core::dim::{ArrowKind, DimStyle};
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct ReadReport {
    pub version: String,
    pub entities: usize,
    /// Tipi di entità non ancora gestiti, con il numero di occorrenze.
    pub skipped: BTreeMap<String, usize>,
    /// vincoli letti, con i numeri degli oggetti com'erano nel file (si rimappano alla fine)
    #[doc(hidden)]
    pub cons: Vec<gbcad_core::constraint::Constraint>,
    #[doc(hidden)]
    pub con_ids: Vec<(usize, EntityId)>,
    /// tratteggi associativi letti: (tratteggio, per punto, oggetti del contorno), numeri del file
    #[doc(hidden)]
    pub hassoc: Vec<(EntityId, bool, Vec<EntityId>)>,
    /// finestre sagomate: (finestra, contorno relativo)
    #[doc(hidden)]
    pub vpclip: Vec<(EntityId, Vec<P2>)>,
    /// tabelle di estrazione dati: (tabella, cosa estrae), numeri del file
    #[doc(hidden)]
    pub dx: Vec<(EntityId, String)>,
}

struct Pairs<'t> {
    codes: Vec<i32>,
    /// i valori puntano nel testo del file; si copiano solo quelli che vanno ricuciti
    vals: Vec<std::borrow::Cow<'t, str>>,
}

impl Pairs<'_> {
    fn len(&self) -> usize {
        self.codes.len()
    }
}

/// Un gruppo di coppie (un'entità o un record di tabella).
struct Rec<'a> {
    codes: &'a [i32],
    vals: &'a [std::borrow::Cow<'a, str>],
}

impl<'a> Rec<'a> {
    fn s(&self, c: i32) -> Option<&'a str> {
        self.codes.iter().position(|&k| k == c).map(|i| self.vals[i].trim_end())
    }
    fn f(&self, c: i32) -> Option<f64> {
        self.s(c).and_then(|v| v.trim().parse::<f64>().ok())
    }
    fn fd(&self, c: i32, d: f64) -> f64 {
        self.f(c).unwrap_or(d)
    }
    fn i(&self, c: i32) -> Option<i32> {
        self.s(c).and_then(|v| v.trim().parse::<f64>().ok()).map(|v| v as i32)
    }
    fn p(&self, cx: i32) -> P2 {
        P2::new(self.fd(cx, 0.0), self.fd(cx + 10, 0.0))
    }
    fn all_f(&self, c: i32) -> Vec<f64> {
        self.codes.iter().enumerate().filter(|(_, &k)| k == c).filter_map(|(i, _)| self.vals[i].trim().parse().ok()).collect()
    }
    /// Coppie di punti ripetuti (es. 10/20 delle LWPOLYLINE) in ordine.
    fn all_p(&self, cx: i32) -> Vec<P2> {
        let mut out = Vec::new();
        let mut cur: Option<f64> = None;
        for (i, &k) in self.codes.iter().enumerate() {
            if k == cx {
                cur = self.vals[i].trim().parse().ok();
            } else if k == cx + 10 {
                if let Some(x) = cur.take() {
                    out.push(P2::new(x, self.vals[i].trim().parse().unwrap_or(0.0)));
                }
            }
        }
        out
    }
}

fn decode_bytes(b: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(b) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        // DXF fino al 2004: ANSI_1252 → per i caratteri latini basta Latin-1
        Err(_) => std::borrow::Cow::Owned(b.iter().map(|&c| c as char).collect()),
    }
}

pub fn read_dxf_bytes(b: &[u8]) -> Result<(Document, ReadReport), DxfError> {
    if b.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfError::Binary);
    }
    read_dxf(&decode_bytes(b))
}

pub fn read_dxf(text: &str) -> Result<(Document, ReadReport), DxfError> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(DxfError::Empty);
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut pairs = Pairs { codes: Vec::with_capacity(lines.len() / 2), vals: Vec::with_capacity(lines.len() / 2) };
    let mut k = 0;
    while k + 1 < lines.len() {
        let Ok(c) = lines[k].trim().parse::<i32>() else {
            // un a capo dentro un valore (LibreDWG lo scrive così nei testi lunghi): la riga
            // continua il valore precedente, come un a capo di paragrafo
            if let Some(v) = pairs.vals.last_mut() {
                let v = v.to_mut();
                v.push_str("\\P");
                v.push_str(lines[k]);
            }
            k += 1;
            continue;
        };
        pairs.codes.push(c);
        pairs.vals.push(std::borrow::Cow::Borrowed(lines[k + 1]));
        k += 2;
    }
    if !pairs.codes.contains(&0) {
        return Err(DxfError::Syntax("nessuna sezione".into()));
    }
    let mut doc = Document::new();
    doc.layers.clear();
    doc.layouts[0].entities.clear();
    // layout dagli oggetti LAYOUT (DXF 2000+): nome, ordine, foglio, blocco *Paper_Space collegato
    let paper_map = scan_layouts(&pairs, &mut doc);
    let mut rep = ReadReport::default();
    let mut i = 0;
    let n = pairs.len();
    let is = |i: usize, c: i32, v: &str| i < n && pairs.codes[i] == c && pairs.vals[i].trim() == v;
    while i < n {
        if is(i, 0, "SECTION") && i + 1 < n && pairs.codes[i + 1] == 2 {
            let name = pairs.vals[i + 1].trim().to_string();
            i += 2;
            let start = i;
            while i < n && !is(i, 0, "ENDSEC") {
                i += 1;
            }
            let end = i;
            match name.as_str() {
                "HEADER" => read_header(&pairs, start, end, &mut doc, &mut rep),
                "TABLES" => read_tables(&pairs, start, end, &mut doc),
                "BLOCKS" => read_blocks(&pairs, start, end, &mut doc, &mut rep, &paper_map),
                "ENTITIES" => {
                    let ents = read_entities(&pairs, start, end, &mut rep);
                    for e in ents {
                        if e.1 {
                            let li = paper_map.get("*PAPER_SPACE").copied().unwrap_or(0);
                            doc.layouts[li].entities.push(e.0);
                        } else {
                            doc.model.push(e.0);
                        }
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    resolve_imagedefs(&pairs, &mut doc);
    read_dwgprops(&pairs, &mut doc);
    purge_anonymous(&mut doc);
    leader_sizes(&mut doc);
    if doc.layer("0").is_none() {
        doc.layers.insert(0, Layer::new("0", 7));
    }
    // livelli usati ma non dichiarati
    let used: Vec<String> = doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).map(|e| e.props.layer.clone()).collect();
    for l in used {
        doc.ensure_layer(&l);
    }
    // se nel file non c'è una finestra di layout, se ne crea una che mostra tutto
    if !doc.layouts[0].entities.iter().any(|e| matches!(e.geom, Geom::Viewport { .. })) {
        add_default_viewport(&mut doc);
    }
    // gli oggetti vincolati: dal numero che avevano nel file al nuovo numero
    let model_pos: std::collections::HashMap<usize, usize> = doc.model.iter().enumerate().map(|(i, e)| (e.id as usize, i)).filter(|(k, _)| *k != 0).collect();
    let any_pos: std::collections::HashMap<EntityId, (Option<usize>, usize)> = doc.model.iter().enumerate().map(|(i, e)| (e.id, (None, i))).chain(doc.layouts.iter().enumerate().flat_map(|(l, lay)| lay.entities.iter().enumerate().map(move |(i, e)| (e.id, (Some(l), i))))).filter(|(k, _)| *k != 0).collect();
    doc.renumber();
    for (h, by_point, src) in std::mem::take(&mut rep.hassoc) {
        let new_id = |old: &EntityId| any_pos.get(old).map(|(l, i)| match l {
            None => doc.model[*i].id,
            Some(l) => doc.layouts[*l].entities[*i].id,
        });
        let (Some(nh), Some(ns)) = (new_id(&h), src.iter().map(new_id).collect::<Option<Vec<EntityId>>>()) else { continue };
        let space = any_pos[&h].0;
        let saved = doc.space;
        doc.space = match space {
            None => Space::Model,
            Some(l) => Space::Layout(l),
        };
        let a = gbcad_core::assoc::HatchAssoc::new(&doc, ns, by_point);
        doc.space = saved;
        doc.hatch_assoc.insert(nh, a);
    }
    for (t, spec) in std::mem::take(&mut rep.dx) {
        let id = match any_pos.get(&t) {
            Some((None, i)) => doc.model[*i].id,
            Some((Some(l), i)) => doc.layouts[*l].entities[*i].id,
            None => continue,
        };
        if let Some(x) = gbcad_core::dataext::Extract::decode(&spec) {
            doc.data_links.insert(id, x);
        }
    }
    for (v, pts) in std::mem::take(&mut rep.vpclip) {
        if let Some((Some(l), i)) = any_pos.get(&v) {
            let id = doc.layouts[*l].entities[*i].id;
            doc.vp_clip.insert(id, pts);
        }
    }
    if !rep.cons.is_empty() {
        let map: std::collections::HashMap<EntityId, EntityId> = model_pos.iter().map(|(old, i)| (*old as EntityId, doc.model[*i].id)).collect();
        for mut c in std::mem::take(&mut rep.cons) {
            let ok = [Some(&mut c.a), c.b.as_mut(), c.c.as_mut()].into_iter().flatten().all(|r| match map.get(&r.ent) {
                Some(n) => {
                    r.ent = *n;
                    true
                }
                None => false,
            });
            if ok {
                doc.constraints.push(c);
            }
        }
    }
    rep.con_ids.clear();
    rep.entities = doc.model.len() + doc.layouts.iter().map(|l| l.entities.len()).sum::<usize>();
    // i blocchi anonimi *U delle direttrici e delle tabelle ricostruite non servono più
    let mut used = std::collections::BTreeSet::new();
    for e in doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).chain(doc.blocks.values().flat_map(|b| b.entities.iter())) {
        if let Geom::Insert { name, .. } = &e.geom {
            used.insert(name.to_ascii_uppercase());
        }
    }
    doc.blocks.retain(|k, _| !k.to_ascii_uppercase().starts_with("*U") || used.contains(&k.to_ascii_uppercase()));
    Ok((doc, rep))
}

/// IMAGE → IMAGEDEF: il nome del file dell'immagine dal suo oggetto di definizione.
/// Proprietà del disegno: l'XRECORD "DWGPROPS COOKIE" (come lo scrive AutoCAD).
fn read_dwgprops(p: &Pairs, doc: &mut Document) {
    let n = p.len();
    let mut i = 0;
    while i < n {
        if p.codes[i] == 0 && p.vals[i].trim() == "XRECORD" {
            let mut j = i + 1;
            let mut is_props = false;
            let mut pr = gbcad_core::field::DwgProps::default();
            while j < n && p.codes[j] != 0 {
                let v = decode_dxf_text(p.vals[j].trim_end_matches('\r'));
                match p.codes[j] {
                    1 if v.trim() == "DWGPROPS COOKIE" => is_props = true,
                    2 => pr.title = v,
                    3 => pr.subject = v,
                    4 => pr.author = v,
                    6 => pr.comments = v,
                    7 => pr.keywords = v,
                    8 => pr.last_saved_by = v,
                    9 => pr.revision = v,
                    300..=309 => {
                        if let Some((k, x)) = v.split_once('=') {
                            if !k.trim().is_empty() {
                                pr.custom.push((k.trim().to_string(), x.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if is_props {
                doc.props = pr;
                return;
            }
            i = j;
            continue;
        }
        i += 1;
    }
}

fn resolve_imagedefs(p: &Pairs, doc: &mut Document) {
    let mut defs = std::collections::HashMap::new();
    let n = p.len();
    let mut i = 0;
    while i < n {
        if p.codes[i] == 0 && p.vals[i].trim() == "IMAGEDEF" {
            let (mut h, mut f) = (None, None);
            let mut j = i + 1;
            while j < n && p.codes[j] != 0 {
                match p.codes[j] {
                    5 if h.is_none() => h = Some(p.vals[j].trim().to_ascii_uppercase()),
                    1 => f = Some(p.vals[j].trim().to_string()),
                    _ => {}
                }
                j += 1;
            }
            if let (Some(h), Some(f)) = (h, f) {
                defs.insert(h, f);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let fix = |e: &mut Entity| {
        if let Geom::Image { path, .. } = &mut e.geom {
            if let Some(h) = path.strip_prefix("\u{0}IMAGEDEF:") {
                *path = defs.get(h).cloned().unwrap_or_default();
            }
        }
    };
    doc.model.iter_mut().for_each(fix);
    doc.layouts.iter_mut().flat_map(|l| l.entities.iter_mut()).for_each(fix);
    doc.blocks.values_mut().flat_map(|b| b.entities.iter_mut()).for_each(fix);
}

/// Finestra standard del Layout1: il foglio meno i margini, con la vista estesa del modello.
pub fn add_default_viewport(doc: &mut Document) {
    let (w, h) = (doc.layouts[0].paper_w, doc.layouts[0].paper_h);
    let bb = doc.extents(Space::Model);
    let (vc, vh) = if bb.is_empty() { (P2::new(w / 2.0, h / 2.0), h - 20.0) } else { (bb.center(), (bb.height()).max(bb.width() * (h - 20.0) / (w - 20.0)) * 1.05) };
    let mut e = Entity::new(Geom::Viewport { c: P2::new(w / 2.0, h / 2.0), w: w - 20.0, h: h - 20.0, view_c: vc, view_h: vh.max(1e-6), on: true });
    e.props.layer = "0".into();
    doc.layouts[0].entities.insert(0, e);
}

fn read_header(p: &Pairs, s: usize, e: usize, doc: &mut Document, rep: &mut ReadReport) {
    let mut i = s;
    while i < e {
        if p.codes[i] == 9 {
            let var = p.vals[i].trim();
            let v = p.vals.get(i + 1).map(|v| v.trim()).unwrap_or("");
            match var {
                "$ACADVER" => rep.version = v.to_string(),
                "$LTSCALE" => doc.header.ltscale = v.parse().unwrap_or(1.0),
                "$TEXTSIZE" => doc.header.textsize = v.parse().unwrap_or(2.5),
                "$USERR5" => doc.anno_scale = v.parse::<f64>().ok().filter(|x| *x > 0.0).unwrap_or(1.0),
                "$DIMTXT" => doc.header.dimtxt = v.parse().unwrap_or(2.5),
                "$INSUNITS" => doc.header.insunits = v.parse().unwrap_or(4),
                "$LUPREC" => doc.header.luprec = v.trim().parse().unwrap_or(4),
                "$PDMODE" => doc.header.pdmode = v.parse().unwrap_or(0),
                "$PDSIZE" => doc.header.pdsize = v.parse().unwrap_or(0.0),
                "$CLAYER" => doc.current_layer = v.to_string(),
                _ => {}
            }
        }
        i += 1;
    }
}

fn records(p: &Pairs, s: usize, e: usize) -> Vec<(String, usize, usize)> {
    // (tipo, inizio, fine) di ogni gruppo che comincia con un codice 0
    let mut out = Vec::new();
    let mut i = s;
    while i < e {
        if p.codes[i] == 0 {
            let t = p.vals[i].trim().to_string();
            let st = i + 1;
            let mut j = st;
            while j < e && p.codes[j] != 0 {
                j += 1;
            }
            out.push((t, st, j));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn read_tables(p: &Pairs, s: usize, e: usize, doc: &mut Document) {
    // handle → nome dei BLOCK_RECORD (le frecce degli stili di quota li citano per handle)
    let mut brec: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for (t, a, b) in records(p, s, e) {
        if t == "BLOCK_RECORD" {
            let r = Rec { codes: &p.codes[a..b], vals: &p.vals[a..b] };
            if let (Some(h), Some(n)) = (r.s(5), r.s(2)) {
                brec.insert(h.trim().to_ascii_uppercase(), n.to_string());
            }
        }
    }
    let mut tiles = Vec::new();
    for (t, a, b) in records(p, s, e) {
        let r = Rec { codes: &p.codes[a..b], vals: &p.vals[a..b] };
        match t.as_str() {
            "VPORT" if r.s(2).is_some_and(|n| n.trim().eq_ignore_ascii_case("*ACTIVE")) => {
                // le finestre affiancate del modello: la prima è quella corrente
                let (ll, ur) = (r.p(10), r.p(11));
                if ur.x > ll.x && ur.y > ll.y {
                    tiles.push(Tile { ll, ur, c: r.p(12), h: r.fd(40, 0.0).max(0.0) });
                }
            }
            "LAYER" => {
                let Some(name) = r.s(2) else { continue };
                let c = r.i(62).unwrap_or(7);
                let flags = r.i(70).unwrap_or(0);
                let mut l = Layer::new(name, c.unsigned_abs().clamp(1, 255) as u8);
                if let Some(tc) = r.i(420) {
                    l.color = Color::Rgb(((tc >> 16) & 255) as u8, ((tc >> 8) & 255) as u8, (tc & 255) as u8);
                }
                l.on = c >= 0;
                l.frozen = flags & 1 != 0;
                l.locked = flags & 4 != 0;
                l.linetype = r.s(6).unwrap_or("CONTINUOUS").to_string();
                l.lineweight = r.i(370).map(LineWeight::from_code).unwrap_or(LineWeight::Default);
                l.plot = r.i(290).map(|v| v != 0).unwrap_or(true);
                if let Some(ps) = gbcad_strings(&r, "PSTYLE").and_then(|v| v.into_iter().next()).filter(|s| !s.trim().is_empty()) {
                    l.plot_style = ps;
                }
                if doc.layer(name).is_none() {
                    doc.layers.push(l);
                }
            }
            "LTYPE" => {
                let Some(name) = r.s(2) else { continue };
                if name.eq_ignore_ascii_case("BYLAYER") || name.eq_ignore_ascii_case("BYBLOCK") {
                    continue;
                }
                let pat = r.all_f(49);
                let desc = r.s(3).unwrap_or("").to_string();
                if let Some(lt) = doc.linetypes.iter_mut().find(|l| l.name.eq_ignore_ascii_case(name)) {
                    if !pat.is_empty() {
                        lt.pattern = pat;
                    }
                } else {
                    doc.linetypes.push(Linetype { name: name.into(), description: desc, pattern: pat });
                }
            }
            "STYLE" => {
                let Some(name) = r.s(2) else { continue };
                if name.is_empty() || r.i(70).unwrap_or(0) & 1 != 0 {
                    continue;
                }
                let ts = TextStyle { name: name.into(), font: r.s(3).unwrap_or("").to_string(), height: r.fd(40, 0.0), width_factor: r.fd(41, 1.0), oblique: r.fd(50, 0.0) };
                if let Some(x) = doc.text_styles.iter_mut().find(|t| t.name.eq_ignore_ascii_case(name)) {
                    *x = ts;
                } else {
                    doc.text_styles.push(ts);
                }
            }
            "DIMSTYLE" => {
                let Some(name) = r.s(2) else { continue };
                let base = DimStyle::default();
                let ds = DimStyle {
                    name: name.into(),
                    txt: r.fd(140, base.txt),
                    asz: r.fd(41, base.asz),
                    exo: r.fd(42, base.exo),
                    exe: r.fd(44, base.exe),
                    gap: r.fd(147, base.gap).abs(),
                    dec: r.i(271).map(|v| v.clamp(0, 8) as usize).unwrap_or(base.dec),
                    scale: { let v = r.fd(40, 1.0); if v > 0.0 { v } else { 1.0 } },
                    dsep: r.i(278).and_then(|c| char::from_u32(c as u32)).filter(|c| *c == ',' || *c == '.').unwrap_or('.'),
                    arrow: match r.s(342).or(r.s(343)).and_then(|h| brec.get(&h.trim().to_ascii_uppercase())) {
                        Some(n) => ArrowKind::from_block(n),
                        None => ArrowKind::from_block(r.s(5).unwrap_or("")),
                    },
                    text_style: "Standard".into(),
                    post: r.s(3).unwrap_or("").to_string(),
                    lfac: { let v = r.fd(144, 1.0); if v != 0.0 { v.abs() } else { 1.0 } },
                    adec: r.i(179).map(|v| v.clamp(0, 8) as usize).unwrap_or(0),
                };
                if let Some(x) = doc.dim_styles.iter_mut().find(|t| t.name.eq_ignore_ascii_case(name)) {
                    *x = ds;
                } else {
                    doc.dim_styles.push(ds);
                }
            }
            _ => {}
        }
    }
    if tiles.len() > 1 {
        doc.tiles = tiles;
        doc.tile_active = 0;
    }
}

/// Legge gli oggetti LAYOUT e prepara i layout del documento; restituisce nome del blocco → indice.
fn scan_layouts(p: &Pairs, doc: &mut Document) -> std::collections::HashMap<String, usize> {
    let mut brec: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut lays: Vec<(i32, String, f64, f64, String)> = Vec::new();
    for (t, a, b) in records(p, 0, p.len()) {
        let r = Rec { codes: &p.codes[a..b], vals: &p.vals[a..b] };
        match t.as_str() {
            "BLOCK_RECORD" => {
                if let (Some(h), Some(n)) = (r.s(5), r.s(2)) {
                    brec.insert(h.trim().to_ascii_uppercase(), n.to_ascii_uppercase());
                }
            }
            "LAYOUT" => {
                // il nome è il codice 1 dopo il marcatore AcDbLayout
                let sub = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 100 && v.trim() == "AcDbLayout").unwrap_or(0);
                let tail = Rec { codes: &r.codes[sub..], vals: &r.vals[sub..] };
                let name = tail.s(1).unwrap_or("").to_string();
                let order = tail.i(71).unwrap_or(0);
                let owner = tail.codes.iter().rposition(|c| *c == 330).map(|i| tail.vals[i].trim().to_ascii_uppercase()).unwrap_or_default();
                let (mut w, mut h) = (r.fd(44, 420.0), r.fd(45, 297.0));
                if r.i(73).unwrap_or(0) % 2 == 1 {
                    std::mem::swap(&mut w, &mut h);
                }
                if r.i(72).unwrap_or(1) == 0 {
                    // pollici
                    w *= 25.4;
                    h *= 25.4;
                }
                if name.eq_ignore_ascii_case("Model") || name.is_empty() {
                    continue;
                }
                lays.push((order, name, w, h, owner));
            }
            _ => {}
        }
    }
    let mut map = std::collections::HashMap::new();
    if lays.is_empty() {
        return map;
    }
    lays.sort_by_key(|l| l.0);
    doc.layouts.clear();
    for (i, (_, name, w, h, owner)) in lays.into_iter().enumerate() {
        let (w, h) = if w > 1.0 && h > 1.0 { (w, h) } else { (420.0, 297.0) };
        doc.layouts.push(Layout { name, paper_w: w, paper_h: h, entities: Vec::new() });
        if let Some(bn) = brec.get(&owner) {
            map.insert(bn.clone(), i);
        }
    }
    map
}

/// I nomi della tabella BLOCK_RECORD, in ordine (servono ai DXF R12 di LibreDWG, dove i BLOCK
/// non hanno il nome).
fn block_record_names(p: &Pairs) -> Vec<String> {
    records(p, 0, p.len())
        .into_iter()
        .filter(|(t, _, _)| t == "BLOCK_RECORD")
        .filter_map(|(_, a, b)| Rec { codes: &p.codes[a..b], vals: &p.vals[a..b] }.s(2).map(|n| n.trim().to_string()))
        .filter(|n| !n.is_empty() && !is_layout_name(n))
        .collect()
}

fn is_layout_name(n: &str) -> bool {
    let u = n.to_ascii_uppercase();
    u.starts_with("*MODEL_SPACE") || u.starts_with("*PAPER_SPACE")
}

/// Le direttrici LEADER lette dal file: freccia e altezza dallo stile di quota (× DIMSCALE).
fn leader_sizes(doc: &mut Document) {
    let styles = doc.dim_styles.clone();
    let fix = |e: &mut Entity| {
        if let Geom::Leader { height, arrow, style, .. } = &mut e.geom {
            if *arrow < 0.0 {
                let ds = styles.iter().find(|d| d.name.eq_ignore_ascii_case(style)).or(styles.first());
                let (asz, txt) = ds.map(|d| (d.asz * d.scale, d.txt * d.scale)).unwrap_or((2.5, 2.5));
                *arrow = asz;
                *height = txt;
                *style = "Standard".into();
            }
        }
    };
    doc.model.iter_mut().for_each(fix);
    doc.layouts.iter_mut().flat_map(|l| l.entities.iter_mut()).for_each(fix);
    doc.blocks.values_mut().flat_map(|b| b.entities.iter_mut()).for_each(fix);
}

/// Toglie i blocchi anonimi (*D delle quote, *U, *T…) che nessun inserimento usa: le quote si
/// ridisegnano da sole, e al salvataggio GB-CAD scrive blocchi nuovi (come AutoCAD, che li elimina).
fn purge_anonymous(doc: &mut Document) {
    loop {
        let mut used = std::collections::HashSet::new();
        let all = doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).chain(doc.blocks.values().flat_map(|b| b.entities.iter()));
        for e in all {
            if let Geom::Insert { name, .. } = &e.geom {
                used.insert(name.to_ascii_uppercase());
            }
        }
        let drop: Vec<String> = doc.blocks.keys().filter(|k| k.starts_with('*') && !used.contains(&k.to_ascii_uppercase())).cloned().collect();
        if drop.is_empty() {
            return;
        }
        for k in drop {
            doc.blocks.remove(&k);
        }
    }
}

fn read_blocks(p: &Pairs, s: usize, e: usize, doc: &mut Document, rep: &mut ReadReport, paper_map: &std::collections::HashMap<String, usize>) {
    let rec_names = block_record_names(p);
    let mut nth = 0;
    let mut i = s;
    while i < e {
        if p.codes[i] == 0 && p.vals[i].trim() == "BLOCK" {
            let st = i + 1;
            let mut j = st;
            while j < e && p.codes[j] != 0 {
                j += 1;
            }
            let r = Rec { codes: &p.codes[st..j], vals: &p.vals[st..j] };
            let mut name = r.s(2).unwrap_or("").trim().to_string();
            if name.is_empty() {
                if let Some(n) = rec_names.get(nth) {
                    name = n.clone();
                }
            }
            if !is_layout_name(&name) {
                nth += 1;
            }
            let base = r.p(10);
            let es = j;
            let mut k = j;
            while k < e && !(p.codes[k] == 0 && p.vals[k].trim() == "ENDBLK") {
                k += 1;
            }
            let upper = name.to_ascii_uppercase();
            let ents: Vec<Entity> = read_entities(p, es, k, rep).into_iter().map(|(e, _)| e).collect();
            if upper.starts_with("*PAPER_SPACE") {
                let li = paper_map.get(&upper).copied().unwrap_or(0).min(doc.layouts.len() - 1);
                for en in ents {
                    doc.layouts[li].entities.push(en);
                }
            } else if !upper.starts_with("*MODEL_SPACE") && !name.is_empty() {
                // 70 & 4: riferimento esterno, il percorso nel codice 1 (il contenuto si ricarica dal file)
                let xref = if r.i(70).unwrap_or(0) & 4 != 0 { r.s(1).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) } else { None };
                let dynamic = gbcad_strings(&r, "DYN").and_then(|v| gbcad_core::dynblock::decode_def(&v));
                doc.blocks.insert(name.clone(), Block { name, base, entities: ents, xref, dynamic });
            }
            i = k + 1;
            continue;
        }
        i += 1;
    }
}

fn props_of(r: &Rec) -> Props {
    let layer = r.s(8).map(str::trim).filter(|l| !l.is_empty()).unwrap_or("0");
    let mut pr = Props { layer: layer.to_string(), ..Props::default() };
    pr.annotative = r.codes.iter().zip(r.vals.iter()).any(|(c, v)| *c == 1001 && v.trim() == "GBCAD_ANNO");
    if let Some(c) = r.i(62) {
        pr.color = Color::from_aci_code(c);
    }
    if let Some(tc) = r.i(420) {
        pr.color = Color::Rgb(((tc >> 16) & 255) as u8, ((tc >> 8) & 255) as u8, (tc & 255) as u8);
    }
    if let Some(lt) = r.s(6) {
        if !lt.eq_ignore_ascii_case("BYLAYER") {
            pr.linetype = Some(lt.to_string());
        }
    }
    if let Some(lw) = r.i(370) {
        pr.lineweight = LineWeight::from_code(lw);
    }
    pr.ltscale = r.fd(48, 1.0);
    // quota: 38 (polilinee leggere) o la Z del punto principale
    pr.elev = r.f(38).or_else(|| r.f(30)).unwrap_or(0.0);
    if !pr.elev.is_finite() {
        pr.elev = 0.0;
    }
    pr
}

/// MULTILEADER di AutoCAD → direttrice di GB-CAD: le linee (LEADER_LINE) dalla freccia al punto
/// d'appoggio (10 del gruppo LEADER), testo (304) e altezza (41) dal contesto, freccia (140).
fn read_multileader(r: &Rec) -> Option<Geom> {
    let (mut text, mut height, mut arrow) = (String::new(), 0.0, 0.0);
    let mut legs: Vec<Vec<P2>> = vec![];
    let (mut depth, mut in_ctx) = (0, false);
    let (mut line, mut land): (Vec<P2>, Option<P2>) = (vec![], None);
    let mut cx: Option<f64> = None;
    let mut leaders: Vec<(Vec<Vec<P2>>, P2)> = vec![];
    let mut cur_lines: Vec<Vec<P2>> = vec![];
    for (c, v) in r.codes.iter().zip(r.vals.iter()) {
        let t = v.trim();
        let f = || t.parse::<f64>().ok();
        match (*c, t) {
            (300, "CONTEXT_DATA{") => {
                in_ctx = true;
                depth = 1;
            }
            (302, "LEADER{") => {
                depth = 2;
                cur_lines.clear();
                land = None;
            }
            (304, "LEADER_LINE{") if depth == 2 => {
                depth = 3;
                line.clear();
            }
            (305, "}") if depth == 3 => {
                depth = 2;
                cur_lines.push(std::mem::take(&mut line));
            }
            (303, "}") if depth == 2 => {
                depth = 1;
                if let Some(l) = land {
                    leaders.push((std::mem::take(&mut cur_lines), l));
                }
            }
            (301, "}") => {
                in_ctx = false;
                depth = 0;
            }
            (304, _) if in_ctx && depth == 1 && text.is_empty() => text = v.trim_end().to_string(),
            (41, _) if in_ctx && depth == 1 && height == 0.0 => height = f().unwrap_or(0.0),
            (140, _) if in_ctx && depth == 1 && arrow == 0.0 => arrow = f().unwrap_or(0.0),
            (10, _) if depth >= 2 => cx = f(),
            (20, _) if depth >= 2 => {
                if let (Some(x), Some(y)) = (cx.take(), f()) {
                    if depth == 3 {
                        line.push(P2::new(x, y));
                    } else {
                        land = Some(P2::new(x, y));
                    }
                }
            }
            _ => {}
        }
    }
    // la prima linea è la direttrice principale, le altre sono direttrici aggiunte
    let (lines, land) = leaders.into_iter().next()?;
    let mut it = lines.into_iter().filter(|l| !l.is_empty());
    let mut pts = it.next()?;
    pts.push(land);
    legs.extend(it);
    Some(Geom::Leader { pts, text: clean_mtext(&text), height, style: "Standard".into(), arrow, legs })
}

/// MLINE → una polilinea per elemento (i punti sono vertice + direzione d'angolo × distanza).
fn read_mline(r: &Rec) -> Vec<Geom> {
    let closed = r.i(71).unwrap_or(0) & 2 != 0;
    let n_el = r.i(73).unwrap_or(0).max(0) as usize;
    let verts = r.all_p(11);
    let miters = r.all_p(13);
    // per ogni vertice (11) e per ogni elemento (74 = quanti parametri seguono): il primo 41 è
    // la distanza dell'elemento dal vertice lungo la direzione d'angolo
    let mut dist: Vec<Vec<f64>> = vec![];
    let mut want = false;
    for (c, v) in r.codes.iter().zip(r.vals.iter()) {
        match *c {
            11 => dist.push(vec![]),
            74 => {
                if let Some(d) = dist.last_mut() {
                    d.push(0.0);
                    want = v.trim().parse::<i32>().unwrap_or(0) > 0;
                }
            }
            41 if want => {
                if let Some(x) = dist.last_mut().and_then(|d| d.last_mut()) {
                    *x = v.trim().parse().unwrap_or(0.0);
                }
                want = false;
            }
            _ => {}
        }
    }
    let mut out = vec![];
    if verts.len() < 2 || miters.len() < verts.len() || dist.len() < verts.len() {
        return out;
    }
    for e in 0..n_el {
        let pts: Vec<Vertex> = verts.iter().zip(miters.iter()).zip(dist.iter()).map(|((p, m), d)| Vertex { p: *p + *m * d.get(e).copied().unwrap_or(0.0), bulge: 0.0 }).collect();
        out.push(Geom::Polyline { verts: pts, closed, width: 0.0 });
    }
    out
}

/// Le entità fra s ed e. Restituisce (entità, sta nello spazio carta).
fn read_entities(p: &Pairs, s: usize, e: usize, rep: &mut ReadReport) -> Vec<(Entity, bool)> {
    let recs = records(p, s, e);
    let mut out = Vec::new();
    let mut k = 0;
    while k < recs.len() {
        let (t, a, b) = &recs[k];
        let r = Rec { codes: &p.codes[*a..*b], vals: &p.vals[*a..*b] };
        let paper = r.i(67).unwrap_or(0) == 1;
        let props = props_of(&r);
        let n_before = out.len();
        read_constraints(&r, rep, n_before);
        read_assoc(&r, rep, n_before);
        read_vpclip(&r, rep, n_before);
        read_dx(&r, rep, n_before);
        let mut push = |g: Geom, pr: Props| out.push((Entity::with_props(g, pr), paper));
        match t.as_str() {
            "LINE" => {
                let mut props = props;
                let (za, zb) = (r.fd(30, 0.0), r.fd(31, 0.0));
                props.elev = 0.0;
                if za != 0.0 || zb != 0.0 {
                    props.zs = vec![za, zb];
                    if za == zb {
                        props.set_z(za);
                    }
                }
                push(Geom::Line { a: r.p(10), b: r.p(11) }, props)
            }
            "XLINE" | "RAY" => {
                let d = r.p(11).normalized_or(p2(1.0, 0.0));
                push(Geom::XLine { p: r.p(10), dir: d, ray: t == "RAY" }, Props { elev: r.fd(30, 0.0), ..props })
            }
            "CIRCLE" => push(Geom::Circle { c: r.p(10), r: r.fd(40, 0.0) }, props),
            "ARC" => push(Geom::Arc { c: r.p(10), r: r.fd(40, 0.0), a0: rad(r.fd(50, 0.0)), a1: rad(r.fd(51, 360.0)) }, props),
            "POINT" => push(Geom::Point { p: r.p(10), z: r.fd(30, 0.0) }, Props { elev: 0.0, ..props }),
            "LWPOLYLINE" => {
                let flags = r.i(70).unwrap_or(0);
                let mut verts: Vec<Vertex> = Vec::new();
                let mut x: Option<f64> = None;
                for (i, &c) in r.codes.iter().enumerate() {
                    let v = r.vals[i].trim();
                    match c {
                        10 => x = v.parse().ok(),
                        20 => {
                            if let Some(xx) = x.take() {
                                verts.push(Vertex { p: P2::new(xx, v.parse().unwrap_or(0.0)), bulge: 0.0 });
                            }
                        }
                        42 => {
                            if let Some(last) = verts.last_mut() {
                                last.bulge = v.parse().unwrap_or(0.0);
                            }
                        }
                        _ => {}
                    }
                }
                let xd: Vec<&str> = r.codes.iter().enumerate().filter(|(_, &c)| c == 1000).map(|(i, _)| r.vals[i].trim()).collect();
                if r.s(1001) == Some("GBCAD") && xd.first() == Some(&"WIPEOUT") {
                    push(Geom::Wipeout { pts: verts.iter().map(|v| v.p).collect(), frame: r.i(1070).unwrap_or(1) != 0 }, props);
                } else if r.s(1001) == Some("GBCAD") && xd.first() == Some(&"IMAGE") && verts.len() == 4 {
                    let (o, a, c) = (verts[0].p, verts[1].p, verts[3].p);
                    push(Geom::Image { path: xd.get(1).unwrap_or(&"").to_string(), p: o, w: (a - o).len(), h: (c - o).len(), rot: (a - o).angle() }, props);
                } else {
                    push(Geom::Polyline { verts, closed: flags & 1 != 0, width: r.fd(43, 0.0) }, props);
                }
            }
            "POLYLINE" => {
                let flags = r.i(70).unwrap_or(0);
                let mut verts = Vec::new();
                let mut zs = Vec::new();
                let mut pf_pts: Vec<[f64; 3]> = Vec::new();
                let mut pf_faces: Vec<[i32; 4]> = Vec::new();
                let mut j = k + 1;
                while j < recs.len() && recs[j].0 == "VERTEX" {
                    let (_, va, vb) = recs[j];
                    let vr = Rec { codes: &p.codes[va..vb], vals: &p.vals[va..vb] };
                    let vf = vr.i(70).unwrap_or(0);
                    if flags & 64 != 0 {
                        // mesh polifaccia: vertici (128 + 64) e facce (solo 128)
                        if vf & 64 != 0 {
                            pf_pts.push([vr.fd(10, 0.0), vr.fd(20, 0.0), vr.fd(30, 0.0)]);
                        } else if vf & 128 != 0 {
                            pf_faces.push([0, 1, 2, 3].map(|q| vr.i(71 + q).unwrap_or(0) as i32));
                        }
                    }
                    // 16 = punto di controllo di una spline adattata: non è un vertice da disegnare
                    if vf & 16 == 0 && vf & 128 == 0 {
                        verts.push(Vertex { p: vr.p(10), bulge: vr.fd(42, 0.0) });
                        zs.push(vr.fd(30, 0.0));
                    }
                    j += 1;
                }
                let mut props = props;
                if flags & 8 != 0 {
                    // polilinea 3D: le quote dei vertici
                    props.elev = 0.0;
                    props.zs = zs;
                    if !props.is_3d() {
                        let z = props.zs.first().copied().unwrap_or(0.0);
                        props.set_z(z);
                    }
                }
                if j < recs.len() && recs[j].0 == "SEQEND" {
                    j += 1;
                }
                k = j;
                if flags & 64 != 0 && !pf_faces.is_empty() {
                    push(Geom::Solid3d { mesh: gbcad_core::solid::Mesh3::from_polyface(&pf_pts, &pf_faces) }, props);
                } else if flags & (16 | 64) != 0 {
                    *rep.skipped.entry("POLYLINE (mesh)".into()).or_default() += 1;
                } else {
                    push(Geom::Polyline { verts, closed: flags & 1 != 0, width: r.fd(40, 0.0) }, props);
                }
                continue;
            }
            "TEXT" | "ATTRIB" => {
                if t == "ATTRIB" && r.i(70).unwrap_or(0) & 1 != 0 {
                    k += 1;
                    continue;
                }
                let hj = r.i(72).unwrap_or(0);
                let vj = r.i(if t == "ATTRIB" { 74 } else { 73 }).unwrap_or(0);
                let h = match hj {
                    1 | 4 => HAlign::Center,
                    2 => HAlign::Right,
                    _ => HAlign::Left,
                };
                let v = if hj == 4 {
                    VAlign::Middle
                } else {
                    match vj {
                        1 => VAlign::Bottom,
                        2 => VAlign::Middle,
                        3 => VAlign::Top,
                        _ => VAlign::Baseline,
                    }
                };
                let align_pt = if hj != 0 || vj != 0 { r.f(11).map(|_| r.p(11)) } else { None };
                push(
                    Geom::Text {
                        p: r.p(10),
                        align_pt,
                        height: r.fd(40, 2.5),
                        rot: rad(r.fd(50, 0.0)),
                        value: decode_dxf_text(r.s(1).unwrap_or("")),
                        style: r.s(7).unwrap_or("Standard").to_string(),
                        h,
                        v,
                        width_factor: r.fd(41, 1.0),
                    },
                    props,
                );
            }
            "MTEXT" => {
                let mut raw = String::new();
                for (i, &c) in r.codes.iter().enumerate() {
                    if c == 3 {
                        raw.push_str(&r.vals[i]);
                    }
                }
                raw.push_str(r.s(1).unwrap_or(""));
                // la direzione 11/21 ha la precedenza; il codice 50 è in gradi come lo scrive ezdxf
                let rot = match r.f(11) {
                    Some(_) => r.p(11).angle(),
                    None => rad(r.fd(50, 0.0)),
                };
                push(
                    Geom::MText { p: r.p(10), height: r.fd(40, 2.5), width: r.fd(41, 0.0), rot, value: clean_mtext(&raw), style: r.s(7).unwrap_or("Standard").to_string(), attach: r.i(71).unwrap_or(1).clamp(1, 9) as u8 },
                    props,
                );
            }
            "ELLIPSE" => push(Geom::Ellipse { c: r.p(10), major: r.p(11), ratio: r.fd(40, 1.0), t0: r.fd(41, 0.0), t1: r.fd(42, std::f64::consts::TAU) }, props),
            "SPLINE" => {
                let flags = r.i(70).unwrap_or(0);
                push(Geom::Spline { degree: r.i(71).unwrap_or(3).max(1) as u32, ctrl: r.all_p(10), knots: r.all_f(40), fit: r.all_p(11), closed: flags & 1 != 0 }, props);
            }
            "INSERT" => {
                let name = r.s(2).unwrap_or("").to_string();
                // gli ATTRIB che seguono diventano i valori degli attributi del blocco
                let mut attrs = Vec::new();
                let mut j = k + 1;
                if r.i(66).unwrap_or(0) == 1 {
                    while j < recs.len() && recs[j].0 == "ATTRIB" {
                        let (_, va, vb) = recs[j];
                        let ar = Rec { codes: &p.codes[va..vb], vals: &p.vals[va..vb] };
                        attrs.push((ar.s(2).unwrap_or("").to_string(), decode_dxf_text(ar.s(1).unwrap_or(""))));
                        j += 1;
                    }
                    if j < recs.len() && recs[j].0 == "SEQEND" {
                        j += 1;
                    }
                }
                match gbcad_annot(&r) {
                    Some(g) => push(g, props),
                    None => {
                        // istanza di blocco dinamico: il blocco anonimo *U è la sua forma, il nome vero è nei dati estesi
                        let dy = gbcad_strings(&r, "DYNI");
                        let dynv = dy.as_ref().and_then(|v| {
                            let mut i = gbcad_core::dynblock::DynInst::decode(v.first()?)?;
                            let vals: String = v.iter().skip(2).map(|t| t.strip_prefix('+').unwrap_or(t)).collect();
                            i.decode_vals(&vals);
                            Some(i)
                        }).map(Box::new);
                        let name = dy.as_ref().and_then(|v| v.get(1)).filter(|_| dynv.is_some()).map(|s| s.trim().to_string()).unwrap_or(name);
                        push(Geom::Insert { name, p: r.p(10), sx: r.fd(41, 1.0), sy: r.fd(42, 1.0), rot: rad(r.fd(50, 0.0)), attrs, dynv }, props)
                    }
                }
                apply_fields(&r, &mut out, n_before);
                k = j;
                continue;
            }
            "ATTDEF" => push(
                Geom::AttDef {
                    p: r.p(10),
                    height: r.fd(40, 2.5),
                    rot: rad(r.fd(50, 0.0)),
                    tag: r.s(2).unwrap_or("").to_string(),
                    prompt: r.s(3).unwrap_or("").to_string(),
                    value: decode_dxf_text(r.s(1).unwrap_or("")),
                    style: r.s(7).unwrap_or("Standard").to_string(),
                },
                props,
            ),
            "3DFACE" => {
                // le facce consecutive sullo stesso layer formano una superficie TIN
                let layer = props.layer.clone();
                let mut pts: Vec<[f64; 3]> = Vec::new();
                let mut tris: Vec<[u32; 3]> = Vec::new();
                let idx = |pts: &mut Vec<[f64; 3]>, q: [f64; 3]| -> u32 {
                    if let Some(i) = pts.iter().position(|o| (o[0] - q[0]).abs() < 1e-9 && (o[1] - q[1]).abs() < 1e-9 && (o[2] - q[2]).abs() < 1e-9) {
                        return i as u32;
                    }
                    pts.push(q);
                    (pts.len() - 1) as u32
                };
                let mut j = k;
                while j < recs.len() && recs[j].0 == "3DFACE" {
                    let (_, va, vb) = recs[j];
                    let fr = Rec { codes: &p.codes[va..vb], vals: &p.vals[va..vb] };
                    if props_of(&fr).layer != layer {
                        break;
                    }
                    let c: Vec<[f64; 3]> = (0..4).map(|i| [fr.fd(10 + i, 0.0), fr.fd(20 + i, 0.0), fr.fd(30 + i, 0.0)]).collect();
                    let a = idx(&mut pts, c[0]);
                    let b = idx(&mut pts, c[1]);
                    let d = idx(&mut pts, c[2]);
                    if a != b && b != d && a != d {
                        tris.push([a, b, d]);
                    }
                    let e4 = idx(&mut pts, c[3]);
                    if e4 != d && e4 != a && e4 != b {
                        tris.push([a, d, e4]);
                    }
                    j += 1;
                }
                if j == k {
                    j += 1;
                }
                push(Geom::Surface { name: "TIN".into(), pts, tris }, props);
                k = j;
                continue;
            }
            "IMAGE" => {
                // senza IMAGEDEF risolta: cornice dalla direzione u/v (codici 11/12) e dimensioni in pixel (13)
                let o = r.p(10);
                let u = r.p(11);
                let v = r.p(12);
                let (px, py) = (r.fd(13, 1.0), r.fd(23, 1.0));
                let w = (u.x.hypot(u.y)) * px;
                let h = (v.x.hypot(v.y)) * py;
                // il percorso sta nell'IMAGEDEF (codice 340): si risolve a fine lettura
                let path = match (r.s(1), r.s(340)) {
                    (Some(s), _) if !s.is_empty() => s.to_string(),
                    (_, Some(h)) => format!("\u{0}IMAGEDEF:{}", h.trim().to_ascii_uppercase()),
                    _ => String::new(),
                };
                push(Geom::Image { path, p: o, w, h, rot: u.y.atan2(u.x) }, props);
            }
            "SEQEND" => {}
            "HATCH" => {
                if let Some(g) = read_hatch(&r) {
                    push(g, props);
                }
            }
            "SOLID" | "TRACE" => {
                let p3 = r.p(12);
                let p4 = if r.f(13).is_some() { r.p(13) } else { p3 };
                push(Geom::Solid { pts: [r.p(10), r.p(11), p3, p4] }, props);
            }
            "DIMENSION" => {
                let ty = r.i(70).unwrap_or(0) & 7;
                let text = decode_dxf_text(r.s(1).unwrap_or(""));
                let style = r.s(3).unwrap_or("Standard").to_string();
                let mk = |kind: DimKind, p1: P2, p2: P2, dim_pt: P2| Geom::Dim { kind, p1, p2, dim_pt, text: text.clone(), height: 0.0, style: style.clone() };
                let g = match ty {
                    0 => Some(mk(DimKind::Rotated(rad(r.fd(50, 0.0))), r.p(13), r.p(14), r.p(10))),
                    1 => Some(mk(DimKind::Aligned, r.p(13), r.p(14), r.p(10))),
                    2 => {
                        // due linee: 13-14 e 15-10, arco in 16
                        let (a1, a2, b1, b2) = (r.p(13), r.p(14), r.p(15), r.p(10));
                        gbcad_core::intersect::line_line(a1, a2, b1, b2).map(|(v, _, _)| {
                            let pa = if a1.dist(v) > a2.dist(v) { a1 } else { a2 };
                            let pb = if b1.dist(v) > b2.dist(v) { b1 } else { b2 };
                            mk(DimKind::Angular(v), pa, pb, r.p(16))
                        })
                    }
                    5 => Some(mk(DimKind::Angular(r.p(15)), r.p(13), r.p(14), r.p(10))),
                    3 => {
                        let (a, b) = (r.p(10), r.p(15));
                        Some(mk(DimKind::Diameter, (a + b) * 0.5, b, r.p(11)))
                    }
                    4 => Some(mk(DimKind::Radius, r.p(10), r.p(15), r.p(11))),
                    _ => None,
                };
                match g {
                    Some(g) => push(g, props),
                    None => {
                        // le altre quote (ordinate) si mostrano col loro blocco anonimo
                        if let Some(bn) = r.s(2) {
                            push(Geom::Insert { name: bn.to_string(), p: P2::ZERO, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None }, props);
                        }
                    }
                }
            }
            // linea 3D delle versioni antiche (R10 e prima)
            "3DLINE" => push(Geom::Line { a: r.p(10), b: r.p(11) }, props),
            // direttrice classica: freccia sul primo vertice; il testo (MTEXT) è un oggetto a parte.
            // Freccia e testo prendono le misure dallo stile di quota (si completano dopo le tabelle).
            "LEADER" => {
                let pts = r.all_p(10);
                if pts.len() >= 2 {
                    if r.i(71).unwrap_or(1) == 0 {
                        push(Geom::Polyline { verts: pts.iter().map(|&p| Vertex { p, bulge: 0.0 }).collect(), closed: false, width: 0.0 }, props);
                    } else {
                        let ds = r.s(3).unwrap_or("Standard").trim().to_string();
                        push(Geom::Leader { pts, text: String::new(), height: -1.0, style: ds, arrow: -1.0, legs: vec![] }, props);
                    }
                }
            }
            "MULTILEADER" => {
                if let Some(g) = read_multileader(&r) {
                    push(g, props);
                }
            }
            // multilinea: ogni elemento è una polilinea, spostata dal vertice lungo la direzione
            // d'angolo (13) del primo parametro dell'elemento (41)
            "MLINE" => {
                for g in read_mline(&r) {
                    push(g, props.clone());
                }
            }
            "VIEWPORT" => {
                let id = r.i(69).unwrap_or(2);
                if id != 1 {
                    let vh = r.fd(45, 100.0);
                    push(Geom::Viewport { c: r.p(10), w: r.fd(40, 100.0), h: r.fd(41, 100.0), view_c: r.p(12), view_h: vh, on: true }, props);
                }
            }
            other => {
                *rep.skipped.entry(other.to_string()).or_default() += 1;
            }
        }
        apply_fields(&r, &mut out, n_before);
        k += 1;
    }
    // gli oggetti vincolati riprendono per ora il numero che avevano nel file
    for (idx, cid) in std::mem::take(&mut rep.con_ids) {
        if let Some(o) = out.get_mut(idx) {
            o.0.id = cid;
        }
    }
    out
}

/// Cursore sequenziale sulle coppie di un'entità (per HATCH, dove l'ordine conta).
struct Seq<'a, 'b> {
    r: &'b Rec<'a>,
    i: usize,
}

impl Seq<'_, '_> {
    fn peek(&self) -> Option<i32> {
        self.r.codes.get(self.i).copied()
    }
    fn take(&mut self, c: i32) -> Option<&str> {
        if self.peek() == Some(c) {
            self.i += 1;
            Some(self.r.vals[self.i - 1].trim())
        } else {
            None
        }
    }
    fn num(&mut self, c: i32) -> Option<f64> {
        self.take(c).and_then(|v| v.parse().ok())
    }
    fn int(&mut self, c: i32) -> Option<i64> {
        self.num(c).map(|v| v as i64)
    }
    /// Avanza fino al prossimo codice `c`.
    fn seek(&mut self, c: i32) -> bool {
        while let Some(k) = self.peek() {
            if k == c {
                return true;
            }
            self.i += 1;
        }
        false
    }
    fn pt(&mut self, cx: i32) -> Option<P2> {
        let x = self.num(cx)?;
        let y = self.num(cx + 10).unwrap_or(0.0);
        self.num(cx + 20);
        Some(P2::new(x, y))
    }
}

fn read_hatch(r: &Rec) -> Option<Geom> {
    let mut s = Seq { r, i: 0 };
    if !s.seek(2) {
        return None;
    }
    let pattern = s.take(2).unwrap_or("").to_string();
    s.seek(70);
    let solid = s.int(70).unwrap_or(0) & 1 != 0;
    s.seek(91);
    let nloops = s.int(91).unwrap_or(0).max(0) as usize;
    let mut loops: Vec<Vec<Vertex>> = Vec::new();
    for _ in 0..nloops {
        if !s.seek(92) {
            break;
        }
        let flags = s.int(92).unwrap_or(0);
        let mut verts: Vec<Vertex> = Vec::new();
        if flags & 2 != 0 {
            let has_bulge = s.int(72).unwrap_or(0) != 0;
            s.int(73);
            let n = s.int(93).unwrap_or(0).max(0) as usize;
            for _ in 0..n {
                s.seek(10);
                let p = s.pt(10).unwrap_or(P2::ZERO);
                let bulge = if has_bulge { s.num(42).unwrap_or(0.0) } else { 0.0 };
                verts.push(Vertex { p, bulge });
            }
        } else {
            let n = s.int(93).unwrap_or(0).max(0) as usize;
            for _ in 0..n {
                s.seek(72);
                let ty = s.int(72).unwrap_or(1);
                match ty {
                    1 => {
                        let a = s.pt(10).unwrap_or(P2::ZERO);
                        let _b = s.pt(11);
                        push_vertex(&mut verts, a, 0.0);
                    }
                    2 => {
                        let c = s.pt(10).unwrap_or(P2::ZERO);
                        let rr = s.num(40).unwrap_or(0.0);
                        let a0 = gbcad_core::geom::rad(s.num(50).unwrap_or(0.0));
                        let a1 = gbcad_core::geom::rad(s.num(51).unwrap_or(0.0));
                        let ccw = s.int(73).unwrap_or(1) != 0;
                        // in senso orario gli angoli sono riflessi
                        let s0 = if ccw { a0 } else { -a0 };
                        let mut sw = gbcad_core::geom::sweep_ccw(a0, a1);
                        if sw.abs() < 1e-12 {
                            sw = std::f64::consts::TAU;
                        }
                        let sw = if ccw { sw } else { -sw };
                        let start = c + P2::polar(rr, s0);
                        if sw.abs() >= std::f64::consts::TAU - 1e-9 {
                            // cerchio intero: due semicerchi
                            let mid = c + P2::polar(rr, s0 + sw / 2.0);
                            let b = (sw / 8.0).tan();
                            push_vertex(&mut verts, start, b);
                            push_vertex(&mut verts, mid, b);
                        } else {
                            push_vertex(&mut verts, start, (sw / 4.0).tan());
                        }
                    }
                    3 => {
                        let c = s.pt(10).unwrap_or(P2::ZERO);
                        let major = s.pt(11).unwrap_or(P2::new(1.0, 0.0));
                        let ratio = s.num(40).unwrap_or(1.0);
                        let t0 = gbcad_core::geom::rad(s.num(50).unwrap_or(0.0));
                        let t1 = gbcad_core::geom::rad(s.num(51).unwrap_or(360.0));
                        let ccw = s.int(73).unwrap_or(1) != 0;
                        let mut sw = gbcad_core::geom::sweep_ccw(t0, t1);
                        if sw.abs() < 1e-12 {
                            sw = std::f64::consts::TAU;
                        }
                        let n = 32;
                        for k in 0..n {
                            let t = t0 + sw * k as f64 / n as f64;
                            let mut q = gbcad_core::tess::ellipse_point(c, major, ratio, t);
                            if !ccw {
                                q = P2::new(q.x, 2.0 * c.y - q.y);
                            }
                            push_vertex(&mut verts, q, 0.0);
                        }
                    }
                    4 => {
                        let degree = s.int(94).unwrap_or(3).max(1) as u32;
                        s.int(73);
                        s.int(74);
                        let nk = s.int(95).unwrap_or(0).max(0) as usize;
                        let nc = s.int(96).unwrap_or(0).max(0) as usize;
                        let mut knots = Vec::new();
                        for _ in 0..nk {
                            knots.push(s.num(40).unwrap_or(0.0));
                        }
                        let mut ctrl = Vec::new();
                        for _ in 0..nc {
                            ctrl.push(s.pt(10).unwrap_or(P2::ZERO));
                            s.num(42);
                        }
                        let mut fit = Vec::new();
                        if let Some(nf) = s.int(97) {
                            for _ in 0..nf.max(0) {
                                fit.push(s.pt(11).unwrap_or(P2::ZERO));
                            }
                        }
                        let pts = gbcad_core::tess::spline_points(degree, &ctrl, &knots, &fit, false, 8);
                        for q in pts.iter().take(pts.len().saturating_sub(1)) {
                            push_vertex(&mut verts, *q, 0.0);
                        }
                    }
                    _ => {}
                }
            }
        }
        if verts.len() >= 2 {
            loops.push(verts);
        }
    }
    let mut scale = 1.0;
    let mut angle = 0.0;
    let mut lines = Vec::new();
    if s.seek(75) {
        s.int(75);
        s.int(76);
        if !solid {
            angle = gbcad_core::geom::rad(s.num(52).unwrap_or(0.0));
            scale = s.num(41).unwrap_or(1.0);
            s.int(77);
            let n = s.int(78).unwrap_or(0).max(0) as usize;
            for _ in 0..n {
                if !s.seek(53) {
                    break;
                }
                let a = gbcad_core::geom::rad(s.num(53).unwrap_or(0.0));
                let base = P2::new(s.num(43).unwrap_or(0.0), s.num(44).unwrap_or(0.0));
                let offset = P2::new(s.num(45).unwrap_or(0.0), s.num(46).unwrap_or(0.0));
                let nd = s.int(79).unwrap_or(0).max(0) as usize;
                let mut dashes = Vec::new();
                for _ in 0..nd {
                    dashes.push(s.num(49).unwrap_or(0.0));
                }
                lines.push(PatLine { angle: a, base, offset, dashes });
            }
        }
    }
    // riempimento sfumato (codici 450-470)
    let gradient = r.i(450).unwrap_or(0) != 0;
    let solid = solid || gradient;
    let grad = if gradient {
        let mut cols: Vec<[u8; 3]> = vec![];
        let mut aci: Option<i32> = None;
        for (i, c) in r.codes.iter().enumerate() {
            let v = r.vals[i].trim();
            match c {
                463 => aci = None,
                63 => aci = v.parse().ok(),
                421 => {
                    let n: i64 = v.parse().unwrap_or(0);
                    cols.push([((n >> 16) & 255) as u8, ((n >> 8) & 255) as u8, (n & 255) as u8]);
                    aci = None;
                }
                470 => {
                    if let Some(a) = aci.take() {
                        cols.push(gbcad_core::color::aci_rgb(a.clamp(1, 255) as u8));
                    }
                }
                _ => {}
            }
        }
        let one = r.i(452).unwrap_or(0) == 1;
        Some(gbcad_core::Gradient {
            name: r.s(470).unwrap_or("LINEAR").trim().to_string(),
            c2: if one { None } else { cols.get(1).copied() },
            angle: r.fd(460, 0.0),
            centered: r.fd(461, 0.0) == 0.0,
            tint: r.fd(462, 0.0),
        })
    } else {
        None
    };
    if !solid && lines.is_empty() {
        lines = gbcad_core::hatch::pattern_lines(&pattern, scale, angle).unwrap_or_default();
    }
    if loops.is_empty() {
        return None;
    }
    let pattern = if grad.is_some() { "GRADIENT".into() } else if solid { "SOLID".into() } else { pattern };
    Some(Geom::Hatch { loops, pattern, scale, angle, solid, lines, grad })
}

fn push_vertex(v: &mut Vec<Vertex>, p: P2, bulge: f64) {
    if let Some(last) = v.last_mut() {
        if last.p.approx_eq(p, 1e-9) {
            last.bulge = bulge;
            return;
        }
    }
    v.push(Vertex { p, bulge });
}

/// Le stringhe (1000) dei dati estesi GBCAD che cominciano con la parola `kind`.
fn gbcad_strings(r: &Rec, kind: &str) -> Option<Vec<String>> {
    let start = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == "GBCAD")?;
    let mut it = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).take_while(|(c, _)| **c != 1001).filter(|(c, _)| **c == 1000).map(|(_, v)| v.to_string());
    (it.next()?.trim() == kind).then(|| it.collect())
}

/// Direttrici e tabelle di GB-CAD: un INSERT di blocco anonimo con i dati estesi GBCAD.
fn gbcad_annot(r: &Rec) -> Option<Geom> {
    let start = r.codes.iter().position(|&c| c == 1001)?;
    if r.vals[start].trim() != "GBCAD" {
        return None;
    }
    let xd: Vec<(i32, &str)> = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).map(|(c, v)| (*c, v.as_ref())).collect();
    let kind = xd.first().filter(|x| x.0 == 1000)?.1.trim();
    let num = |v: &str| v.trim().parse::<f64>().unwrap_or(0.0);
    match kind {
        "LEADER" => {
            let style = xd.get(1)?.1.trim().to_string();
            let mut nums = xd.iter().skip(2).filter(|x| x.0 == 1040).map(|x| num(x.1));
            let height = nums.next().unwrap_or(2.5);
            let arrow = nums.next().unwrap_or(height);
            let xs: Vec<f64> = xd.iter().filter(|x| x.0 == 1010).map(|x| num(x.1)).collect();
            let ys: Vec<f64> = xd.iter().filter(|x| x.0 == 1020).map(|x| num(x.1)).collect();
            let pts = xs.iter().zip(ys.iter()).map(|(x, y)| P2::new(*x, *y)).collect();
            // il testo sono i 1000 dopo l'ultimo punto
            let last_pt = xd.iter().rposition(|x| x.0 == 1030).unwrap_or(1);
            let text: String = xd.iter().skip(last_pt + 1).filter(|x| x.0 == 1000).map(|x| x.1.trim_end_matches(['\r', '\n'])).collect();
            let mut legs: Vec<Vec<P2>> = vec![];
            let mut lx = 0.0;
            for x in &xd {
                match x.0 {
                    1071 => legs.push(vec![]),
                    1011 => lx = num(x.1),
                    1021 => {
                        if let Some(l) = legs.last_mut() {
                            l.push(P2::new(lx, num(x.1)));
                        }
                    }
                    _ => {}
                }
            }
            legs.retain(|l| !l.is_empty());
            Some(Geom::Leader { pts, text: decode_dxf_text(&text), height, style, arrow, legs })
        }
        "TABLE" => {
            let style = xd.get(1)?.1.trim().to_string();
            let height = xd.iter().find(|x| x.0 == 1040).map(|x| num(x.1)).unwrap_or(2.5);
            let p = P2::new(xd.iter().find(|x| x.0 == 1010).map(|x| num(x.1))?, xd.iter().find(|x| x.0 == 1020).map(|x| num(x.1))?);
            let ints: Vec<usize> = xd.iter().filter(|x| x.0 == 1070).map(|x| num(x.1) as usize).collect();
            let (nc, nr) = (*ints.first()?, *ints.get(1)?);
            let sizes: Vec<f64> = xd.iter().filter(|x| x.0 == 1041).map(|x| num(x.1)).collect();
            if sizes.len() < nc + nr {
                return None;
            }
            let mut cells = vec![];
            let mut cur: Option<String> = None;
            for (c, v) in &xd {
                match (c, v.trim()) {
                    (1002, "{") => cur = Some(String::new()),
                    (1002, "}") => cells.push(cur.take().unwrap_or_default()),
                    (1000, _) => {
                        if let Some(s) = cur.as_mut() {
                            s.push_str(v.trim_end_matches(['\r', '\n']));
                        }
                    }
                    _ => {}
                }
            }
            cells.resize(nc * nr, String::new());
            Some(Geom::Table { p, cols: sizes[..nc].to_vec(), rows: sizes[nc..nc + nr].to_vec(), cells: cells.into_iter().map(|c| decode_dxf_text(&c)).collect(), height, style })
        }
        _ => None,
    }
}

/// Campi (GBCAD_FIELD): il codice torna nel testo dell'oggetto, e il motore ne fa di nuovo un
/// campo (gbcad_core::field::update) calcolandone il valore.
fn apply_fields(r: &Rec, out: &mut [(Entity, bool)], index: usize) {
    let Some(start) = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == "GBCAD_FIELD") else { return };
    let Some((e, _)) = out.get_mut(index) else { return };
    let mut slot: Option<u32> = None;
    let mut acc = String::new();
    let put = |slot: Option<u32>, acc: &mut String, e: &mut Entity| {
        if let Some(k) = slot {
            if let Some(s) = gbcad_core::field::slot_mut(&mut e.geom, k) {
                *s = std::mem::take(acc);
            }
        }
        acc.clear();
    };
    for (c, v) in r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()) {
        match *c {
            1001 => break,
            1070 => {
                put(slot, &mut acc, e);
                slot = v.trim().parse().ok();
            }
            1000 => {
                let v: &str = v;
                match v.strip_prefix('+') {
                    Some(t) if !acc.is_empty() => acc.push_str(t),
                    _ => acc.push_str(v),
                }
            }
            _ => {}
        }
    }
    put(slot, &mut acc, e);
}

/// Tabelle di estrazione dati: GBCAD_DX con il numero della tabella e cosa estrae.
fn read_dx(r: &Rec, rep: &mut ReadReport, index: usize) {
    let Some(start) = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == "GBCAD_DX") else { return };
    let xd: Vec<(i32, &str)> = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).take_while(|(c, _)| **c != 1001).map(|(c, v)| (*c, v.trim_end_matches(['\r', '\n']))).collect();
    let Some(own) = xd.iter().find(|x| x.0 == 1071).and_then(|x| x.1.trim().parse::<EntityId>().ok()) else { return };
    let mut spec = String::new();
    for (k, (_, v)) in xd.iter().filter(|x| x.0 == 1000).enumerate() {
        spec.push_str(if k > 0 { v.strip_prefix('+').unwrap_or(v) } else { v });
    }
    if !rep.con_ids.iter().any(|(i, _)| *i == index) {
        rep.con_ids.push((index, own));
    }
    rep.dx.push((own, spec));
}

/// Finestre sagomate: GBCAD_VPCLIP con il numero della finestra e i punti del contorno.
fn read_vpclip(r: &Rec, rep: &mut ReadReport, index: usize) {
    let Some(start) = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == "GBCAD_VPCLIP") else { return };
    let xd: Vec<(i32, &str)> = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).take_while(|(c, _)| **c != 1001).map(|(c, v)| (*c, v.trim())).collect();
    let Some(own) = xd.iter().find(|x| x.0 == 1071).and_then(|x| x.1.parse::<EntityId>().ok()) else { return };
    let xs: Vec<f64> = xd.iter().filter(|x| x.0 == 1010).filter_map(|x| x.1.parse().ok()).collect();
    let ys: Vec<f64> = xd.iter().filter(|x| x.0 == 1020).filter_map(|x| x.1.parse().ok()).collect();
    let pts: Vec<P2> = xs.iter().zip(ys.iter()).map(|(x, y)| P2::new(*x, *y)).collect();
    if pts.len() >= 3 {
        if !rep.con_ids.iter().any(|(i, _)| *i == index) {
            rep.con_ids.push((index, own));
        }
        rep.vpclip.push((own, pts));
    }
}

/// Tratteggi associativi: GBCAD_HAS sul tratteggio, GBCAD_ID sugli oggetti del contorno.
fn read_assoc(r: &Rec, rep: &mut ReadReport, index: usize) {
    for app in ["GBCAD_HAS", "GBCAD_ID"] {
        let Some(start) = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == app) else { continue };
        let xd: Vec<(i32, &str)> = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).take_while(|(c, _)| **c != 1001).map(|(c, v)| (*c, v.trim())).collect();
        let ids: Vec<EntityId> = xd.iter().filter(|x| x.0 == 1071).filter_map(|x| x.1.parse().ok()).collect();
        let Some(&own) = ids.first() else { continue };
        if !rep.con_ids.iter().any(|(i, _)| *i == index) {
            rep.con_ids.push((index, own));
        }
        if app == "GBCAD_HAS" && ids.len() > 1 {
            let by_point = xd.iter().find(|x| x.0 == 1070).map(|x| x.1 == "1").unwrap_or(false);
            rep.hassoc.push((own, by_point, ids[1..].to_vec()));
        }
    }
}

/// Vincoli nei dati estesi GBCAD_CON: il numero dell'oggetto (1071) e i vincoli fra { }.
fn read_constraints(r: &Rec, rep: &mut ReadReport, index: usize) {
    use gbcad_core::constraint::{ConKind, Constraint, Ref};
    let Some(start) = r.codes.iter().zip(r.vals.iter()).position(|(c, v)| *c == 1001 && v.trim() == "GBCAD_CON") else { return };
    let xd: Vec<(i32, &str)> = r.codes[start + 1..].iter().zip(r.vals[start + 1..].iter()).take_while(|(c, _)| **c != 1001).map(|(c, v)| (*c, v.trim())).collect();
    let Some(cid) = xd.first().filter(|x| x.0 == 1071).and_then(|x| x.1.parse::<EntityId>().ok()) else { return };
    rep.con_ids.push((index, cid));
    let mut i = 1;
    while i < xd.len() {
        if xd[i] != (1002, "{") {
            i += 1;
            continue;
        }
        let end = xd[i..].iter().position(|x| *x == (1002, "}")).map(|k| i + k).unwrap_or(xd.len());
        let body = &xd[i + 1..end];
        i = end + 1;
        let strs: Vec<&str> = body.iter().filter(|x| x.0 == 1000).map(|x| x.1).collect();
        let Some(kind) = strs.first().and_then(|k| ConKind::from_key(k)) else { continue };
        let ents: Vec<EntityId> = body.iter().filter(|x| x.0 == 1071).filter_map(|x| x.1.parse().ok()).collect();
        let ints: Vec<i64> = body.iter().filter(|x| x.0 == 1070).filter_map(|x| x.1.parse().ok()).collect();
        if ents.len() < 3 || ints.len() < 6 {
            continue;
        }
        let rf = |k: usize| (ents[k] != 0).then(|| Ref { ent: ents[k], seg: ints[2 * k].max(0) as usize, vtx: (ints[2 * k + 1] >= 0).then_some(ints[2 * k + 1] as usize) });
        let Some(a) = rf(0) else { continue };
        let mut c = Constraint::new(kind, a, rf(1));
        c.c = rf(2);
        c.value = body.iter().find(|x| x.0 == 1040).and_then(|x| x.1.parse().ok());
        c.name = strs.get(1).map(|s| s.to_string()).unwrap_or_default();
        rep.cons.push(c);
    }
}
