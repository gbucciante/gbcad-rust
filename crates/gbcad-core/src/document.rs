//! Il documento: livelli, tipi di linea, blocchi, spazio modello e layout, annulla/ripristina.

use crate::color::Color;
use crate::entity::*;
use crate::geom::*;
use crate::dim::{self, DimStyle};
use crate::tess;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    pub linetype: String,
    pub lineweight: LineWeight,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    /// stile di stampa denominato (tabelle STB), «Normal» se non assegnato
    pub plot_style: String,
}

impl Layer {
    pub fn new(name: &str, color: u8) -> Self {
        Layer { name: name.into(), color: Color::Aci(color), linetype: "CONTINUOUS".into(), lineweight: LineWeight::Default, on: true, frozen: false, locked: false, plot: true, plot_style: "Normal".into() }
    }
    pub fn visible(&self) -> bool {
        self.on && !self.frozen
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linetype {
    pub name: String,
    pub description: String,
    /// Trattini (>0), spazi (<0), punti (0), in unità del disegno (mm per acadiso.lin).
    pub pattern: Vec<f64>,
}

impl Linetype {
    pub fn new(name: &str, description: &str, pattern: &[f64]) -> Self {
        Linetype { name: name.into(), description: description.into(), pattern: pattern.to_vec() }
    }
    pub fn total(&self) -> f64 {
        self.pattern.iter().map(|v| v.abs()).sum()
    }
    /// Tipi di linea standard (valori di acadiso.lin).
    pub fn standard() -> Vec<Linetype> {
        vec![
            Linetype::new("CONTINUOUS", "Continua", &[]),
            Linetype::new("DASHED", "Tratteggiata __ __ __", &[12.7, -6.35]),
            Linetype::new("HIDDEN", "Nascosta _ _ _ _", &[6.35, -3.175]),
            Linetype::new("CENTER", "Asse ____ _ ____ _", &[31.75, -6.35, 6.35, -6.35]),
            Linetype::new("DASHDOT", "Tratto punto __ . __ .", &[12.7, -6.35, 0.0, -6.35]),
            Linetype::new("DOT", "Punteggiata . . . .", &[0.0, -6.35]),
            Linetype::new("PHANTOM", "Fantasma ____ _ _ ____", &[31.75, -6.35, 6.35, -6.35, 6.35, -6.35]),
            Linetype::new("BORDER", "Bordo __ __ . __ __ .", &[12.7, -6.35, 12.7, -6.35, 0.0, -6.35]),
            Linetype::new("DIVIDE", "Divisione __ . . __ . .", &[12.7, -6.35, 0.0, -6.35, 0.0, -6.35]),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub base: P2,
    pub entities: Vec<Entity>,
    /// Riferimento esterno: il percorso del disegno collegato (il contenuto viene ricaricato).
    pub xref: Option<String>,
    /// Parametri del blocco dinamico.
    pub dynamic: Option<crate::dynblock::DynDef>,
}

/// L'editor di blocchi aperto (BEDIT): nel modello ci sono gli oggetti del blocco, il disegno vero
/// aspetta da parte in `host` e torna al suo posto alla chiusura.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockEdit {
    pub name: String,
    pub host: Vec<Entity>,
    pub host_space: Space,
    pub base: P2,
    /// punto base della definizione salvata (se cambia, le istanze restano dove sono)
    pub saved_base: P2,
    pub dynamic: Option<crate::dynblock::DynDef>,
    /// la definizione nuova non esiste ancora
    pub is_new: bool,
    /// stato di visibilità corrente nell'editor (BVSTATE)
    pub vis_cur: String,
    /// oggetti nascosti del disegno (ISOLA/NASCONDI) da ripristinare all'uscita
    pub host_hidden: std::collections::BTreeSet<EntityId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub name: String,
    /// Dimensioni del foglio in mm.
    pub paper_w: f64,
    pub paper_h: f64,
    pub entities: Vec<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Space {
    Model,
    Layout(usize),
}

/// Stile di testo (tabella STYLE): font, altezza fissa (0 = variabile), fattore di larghezza, obliquo.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub name: String,
    pub font: String,
    pub height: f64,
    pub width_factor: f64,
    /// angolo obliquo in gradi
    pub oblique: f64,
}

impl TextStyle {
    pub fn new(name: &str, font: &str) -> Self {
        TextStyle { name: name.into(), font: font.into(), height: 0.0, width_factor: 1.0, oblique: 0.0 }
    }
}

/// Una finestra affiancata dello spazio modello (tabella VPORT *ACTIVE): angoli in frazioni
/// dell'area di disegno (0..1, origine in basso a sinistra), centro e altezza della vista.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub ll: P2,
    pub ur: P2,
    pub c: P2,
    /// altezza della vista in unità di disegno; 0 = da prendere dalla vista corrente
    pub h: f64,
}

/// Le disposizioni di FINESTRE (VPORTS): "1", "2V", "2H", "3D", "3S", "3A", "3B", "3V", "3H", "4".
/// 2V = affiancate, 2H = sovrapposte; 3D/3S/3A/3B = la grande a destra/sinistra/sopra/sotto.
pub fn tile_layout(kind: &str) -> Vec<Tile> {
    let t = |x0: f64, y0: f64, x1: f64, y1: f64| Tile { ll: P2::new(x0, y0), ur: P2::new(x1, y1), c: P2::ZERO, h: 0.0 };
    match kind.to_ascii_uppercase().as_str() {
        "2V" => vec![t(0.0, 0.0, 0.5, 1.0), t(0.5, 0.0, 1.0, 1.0)],
        "2H" => vec![t(0.0, 0.5, 1.0, 1.0), t(0.0, 0.0, 1.0, 0.5)],
        "3D" | "3R" => vec![t(0.5, 0.0, 1.0, 1.0), t(0.0, 0.5, 0.5, 1.0), t(0.0, 0.0, 0.5, 0.5)],
        "3S" | "3L" => vec![t(0.0, 0.0, 0.5, 1.0), t(0.5, 0.5, 1.0, 1.0), t(0.5, 0.0, 1.0, 0.5)],
        "3A" => vec![t(0.0, 0.5, 1.0, 1.0), t(0.0, 0.0, 0.5, 0.5), t(0.5, 0.0, 1.0, 0.5)],
        "3B" => vec![t(0.0, 0.0, 1.0, 0.5), t(0.0, 0.5, 0.5, 1.0), t(0.5, 0.5, 1.0, 1.0)],
        "3V" => vec![t(0.0, 0.0, 1.0 / 3.0, 1.0), t(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0), t(2.0 / 3.0, 0.0, 1.0, 1.0)],
        "3H" => vec![t(0.0, 2.0 / 3.0, 1.0, 1.0), t(0.0, 1.0 / 3.0, 1.0, 2.0 / 3.0), t(0.0, 0.0, 1.0, 1.0 / 3.0)],
        "4" => vec![t(0.0, 0.5, 0.5, 1.0), t(0.5, 0.5, 1.0, 1.0), t(0.0, 0.0, 0.5, 0.5), t(0.5, 0.0, 1.0, 0.5)],
        _ => vec![],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub ids: Vec<EntityId>,
}

/// Uno stato dei livelli: per ogni livello acceso, congelato, bloccato e colore.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerState {
    pub name: String,
    pub layers: Vec<(String, bool, bool, bool, Color)>,
}

impl LayerState {
    pub fn capture(name: &str, doc: &Document) -> Self {
        LayerState { name: name.to_string(), layers: doc.layers.iter().map(|l| (l.name.clone(), l.on, l.frozen, l.locked, l.color)).collect() }
    }
    pub fn restore(&self, doc: &mut Document) -> usize {
        let mut n = 0;
        for (nm, on, fr, lk, c) in &self.layers {
            if let Some(l) = doc.layer_mut(nm) {
                (l.on, l.frozen, l.locked, l.color) = (*on, *fr, *lk, *c);
                n += 1;
            }
        }
        n
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub ltscale: f64,
    pub textsize: f64,
    pub dimtxt: f64,
    /// $INSUNITS: 4 = mm
    pub insunits: i32,
    pub pdmode: i32,
    pub pdsize: f64,
    /// $LUPREC: decimali di coordinate e distanze
    pub luprec: i32,
}

impl Default for Header {
    fn default() -> Self {
        Header { ltscale: 1.0, textsize: 2.5, dimtxt: 2.5, insunits: 4, pdmode: 0, pdsize: 0.0, luprec: 4 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub layers: Vec<Layer>,
    pub current_layer: String,
    pub current_color: Color,
    pub current_linetype: Option<String>,
    pub current_lineweight: LineWeight,
    pub linetypes: Vec<Linetype>,
    pub blocks: BTreeMap<String, Block>,
    pub model: Vec<Entity>,
    pub layouts: Vec<Layout>,
    pub space: Space,
    pub header: Header,
    pub text_styles: Vec<TextStyle>,
    pub current_text_style: String,
    pub dim_styles: Vec<DimStyle>,
    pub current_dim_style: String,
    /// Vincoli geometrici (non salvati nel DXF 2000 standard: vedi dati estesi).
    pub constraints: Vec<crate::constraint::Constraint>,
    /// Gruppi con nome (GRUPPO): toccandone un membro si selezionano tutti.
    pub groups: Vec<Group>,
    /// Stati dei livelli salvati (GESTIONE STATI LIVELLO).
    pub layer_states: Vec<LayerState>,
    /// Livelli congelati solo in una finestra di layout (id della finestra → nomi).
    pub vp_frozen: BTreeMap<EntityId, Vec<String>>,
    /// Scala di annotazione del modello (CANNOSCALE): 100 = 1:100.
    pub anno_scale: f64,
    /// Scala della finestra di layout in corso di disegno (la impostano la vista e la stampa).
    pub anno_vp: std::cell::Cell<Option<f64>>,
    /// Editor di blocchi aperto.
    pub bedit: Option<BlockEdit>,
    /// Finestre affiancate dello spazio modello (vuoto o una sola = vista unica).
    pub tiles: Vec<Tile>,
    /// La finestra corrente fra `tiles`.
    pub tile_active: usize,
    /// Revisione delle entità: cambia a ogni accesso in scrittura, così il disegno in cache sa
    /// quando rifarsi (una copia del documento tiene la stessa revisione, perché ha lo stesso contenuto).
    pub rev: Rev,
    /// Oggetti nascosti per ora (NASCONDIOGGETTI, ISOLAOGGETTI): non si salvano nel file.
    pub hidden: std::collections::BTreeSet<EntityId>,
    /// Tratteggi associativi (id del tratteggio → oggetti del contorno).
    pub hatch_assoc: BTreeMap<EntityId, crate::assoc::HatchAssoc>,
    /// Finestre di layout sagomate (VPCLIP): il contorno, con i punti in unità di larghezza e
    /// altezza della finestra attorno al suo centro (così segue spostamenti e ridimensionamenti).
    pub vp_clip: BTreeMap<EntityId, Vec<P2>>,
    /// Campi (CAMPO): (oggetto, posizione del testo) → codice; il testo dell'oggetto ha il valore.
    pub fields: BTreeMap<(EntityId, u32), String>,
    /// Proprietà del disegno (PROPRIETADISEGNO).
    pub props: crate::field::DwgProps,
    /// Tabelle di estrazione dati (ESTRAIDATI) collegate ai blocchi: id della tabella → cosa estrae.
    pub data_links: BTreeMap<EntityId, crate::dataext::Extract>,
    next_id: EntityId,
    /// Indice dei livelli per nome (si rifà da solo quando i livelli cambiano).
    layer_ix: NameIndex,
}

/// Indice nome → posizione, senza distinguere maiuscole e minuscole. Ogni risposta si verifica
/// sul vettore vero, quindi un indice vecchio non dà mai un livello sbagliato: al più si cerca
/// per scorrimento e si rifà l'indice. Non conta nei confronti e non si copia con il documento.
#[derive(Default)]
struct NameIndex(std::cell::RefCell<std::collections::HashMap<u64, u32>>);

impl Clone for NameIndex {
    fn clone(&self) -> Self {
        NameIndex(std::cell::RefCell::new(self.0.borrow().clone()))
    }
}
impl PartialEq for NameIndex {
    fn eq(&self, _: &NameIndex) -> bool {
        true
    }
}
impl std::fmt::Debug for NameIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NameIndex")
    }
}

/// Impronta di un nome senza maiuscole/minuscole (FNV-1a).
fn name_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b.to_ascii_lowercase() as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

impl NameIndex {
    /// Posizione di `name` in `names`.
    fn find<'a>(&self, names: impl ExactSizeIterator<Item = &'a str> + Clone, name: &str) -> Option<usize> {
        let h = name_hash(name);
        if let Some(&i) = self.0.borrow().get(&h) {
            if names.clone().nth(i as usize).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
                return Some(i as usize);
            }
        }
        let found = names.clone().position(|n| n.eq_ignore_ascii_case(name));
        if found.is_some() {
            // indice vecchio (livello aggiunto, rinominato o tolto): si rifà
            let mut m = self.0.borrow_mut();
            m.clear();
            for (i, n) in names.enumerate() {
                m.entry(name_hash(n)).or_insert(i as u32);
            }
        }
        found
    }
}

/// Aggiunge al riquadro gli estremi di un arco e i suoi punti a 0°, 90°, 180°, 270°.
fn arc_bbox(bb: &mut BBox, a: &ArcGeom) {
    bb.add(a.start());
    bb.add(a.end());
    for k in 0..4 {
        let t = k as f64 * std::f64::consts::FRAC_PI_2;
        if a.contains_angle(t) {
            bb.add(a.point_at(t));
        }
    }
}

/// Posizione dell'oggetto `id` in `v`. Gli id crescono nell'ordine in cui gli oggetti si
/// aggiungono, quindi di solito basta una ricerca binaria; se l'ordine è stato cambiato
/// (ORDINEVIS, blocchi dinamici…) si scorre tutto, come prima.
pub fn find_id(v: &[Entity], id: EntityId) -> Option<usize> {
    if let Ok(i) = v.binary_search_by_key(&id, |e| e.id) {
        if v[i].id == id {
            return Some(i);
        }
    }
    v.iter().position(|e| e.id == id)
}

/// Numero di revisione unico in tutto il programma; non conta nei confronti fra documenti.
#[derive(Clone, Copy, Debug)]
pub struct Rev(pub u64);

static NEXT_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Rev {
    pub fn fresh() -> Rev {
        Rev(NEXT_REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl PartialEq for Rev {
    fn eq(&self, _: &Rev) -> bool {
        true
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Document {
            layers: vec![Layer::new("0", 7), Layer { plot: false, ..Layer::new("Defpoints", 7) }],
            current_layer: "0".into(),
            current_color: Color::ByLayer,
            current_linetype: None,
            current_lineweight: LineWeight::ByLayer,
            linetypes: Linetype::standard(),
            blocks: BTreeMap::new(),
            model: Vec::new(),
            layouts: vec![Layout { name: "Layout1".into(), paper_w: 420.0, paper_h: 297.0, entities: Vec::new() }],
            space: Space::Model,
            header: Header::default(),
            text_styles: vec![TextStyle::new("Standard", "arial.ttf"), TextStyle::new("Annotativo", "arial.ttf")],
            current_text_style: "Standard".into(),
            dim_styles: vec![DimStyle::default(), DimStyle::standard()],
            current_dim_style: "ISO-25".into(),
            constraints: Vec::new(),
            groups: Vec::new(),
            layer_states: Vec::new(),
            vp_frozen: BTreeMap::new(),
            anno_scale: 1.0,
            anno_vp: std::cell::Cell::new(None),
            bedit: None,
            tiles: Vec::new(),
            tile_active: 0,
            rev: Rev::fresh(),
            hidden: Default::default(),
            hatch_assoc: Default::default(),
            vp_clip: Default::default(),
            fields: Default::default(),
            props: Default::default(),
            data_links: Default::default(),
            next_id: 1,
            layer_ix: NameIndex::default(),
        }
    }

    pub fn alloc_id(&mut self) -> EntityId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /* ----- livelli ----- */
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        let i = self.layer_ix.find(self.layers.iter().map(|l| l.name.as_str()), name)?;
        self.layers.get(i)
    }
    pub fn layer_mut(&mut self, name: &str) -> Option<&mut Layer> {
        let i = self.layer_ix.find(self.layers.iter().map(|l| l.name.as_str()), name)?;
        self.layers.get_mut(i)
    }
    pub fn ensure_layer(&mut self, name: &str) -> &mut Layer {
        if self.layer(name).is_none() {
            self.layers.push(Layer::new(name, 7));
        }
        self.layer_mut(name).unwrap()
    }
    /// Stile di quota per nome (se manca, il corrente o il primo).
    pub fn dim_style(&self, name: &str) -> &DimStyle {
        self.dim_styles
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
            .or_else(|| self.dim_styles.iter().find(|d| d.name.eq_ignore_ascii_case(&self.current_dim_style)))
            .or_else(|| self.dim_styles.first())
            .expect("almeno uno stile di quota")
    }
    pub fn dim_style_mut(&mut self, name: &str) -> Option<&mut DimStyle> {
        self.dim_styles.iter_mut().find(|d| d.name.eq_ignore_ascii_case(name))
    }
    pub fn text_style(&self, name: &str) -> Option<&TextStyle> {
        self.text_styles.iter().find(|d| d.name.eq_ignore_ascii_case(name))
    }
    /// Le parti di una quota (linee, frecce, testo) con il suo stile.
    pub fn dim_parts(&self, g: &Geom) -> Vec<Geom> {
        let Geom::Dim { style, .. } = g else { return vec![] };
        dim::dim_geometry_with(g, self.dim_style(style))
    }
    pub fn linetype(&self, name: &str) -> Option<&Linetype> {
        self.linetypes.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// Proprietà correnti per una nuova entità (livello, colore, tipo e spessore correnti).
    pub fn current_props(&self) -> Props {
        Props { layer: self.current_layer.clone(), color: self.current_color, linetype: self.current_linetype.clone(), lineweight: self.current_lineweight, ltscale: 1.0, annotative: false, elev: 0.0, zs: Vec::new() }
    }

    /* ----- spazi ----- */
    pub fn space_ents(&self, s: Space) -> &Vec<Entity> {
        match s {
            Space::Model => &self.model,
            Space::Layout(i) => &self.layouts[i.min(self.layouts.len() - 1)].entities,
        }
    }
    /// Segna le entità come cambiate (chi modifica `model` direttamente deve chiamarla).
    /// Il contorno sagomato di una finestra di layout, in coordinate del foglio.
    pub fn vp_clip_pts(&self, e: &Entity) -> Option<Vec<P2>> {
        let Geom::Viewport { c, w, h, .. } = &e.geom else { return None };
        let n = self.vp_clip.get(&e.id)?;
        (n.len() >= 3).then(|| n.iter().map(|q| P2::new(c.x + q.x * w, c.y + q.y * h)).collect())
    }
    /// Imposta il contorno sagomato (coordinate del foglio); None lo toglie.
    pub fn set_vp_clip(&mut self, id: EntityId, pts: Option<&[P2]>) {
        let Some(Geom::Viewport { c, w, h, .. }) = self.get(id).map(|e| e.geom.clone()) else { return };
        match pts {
            Some(p) if p.len() >= 3 && w > 0.0 && h > 0.0 => {
                self.vp_clip.insert(id, p.iter().map(|q| P2::new((q.x - c.x) / w, (q.y - c.y) / h)).collect());
            }
            _ => {
                self.vp_clip.remove(&id);
            }
        }
        self.touch();
    }
    pub fn touch(&mut self) {
        self.rev = Rev::fresh();
    }
    pub fn space_ents_mut(&mut self, s: Space) -> &mut Vec<Entity> {
        self.rev = Rev::fresh();
        match s {
            Space::Model => &mut self.model,
            Space::Layout(i) => {
                let n = self.layouts.len() - 1;
                &mut self.layouts[i.min(n)].entities
            }
        }
    }
    pub fn ents(&self) -> &Vec<Entity> {
        self.space_ents(self.space)
    }
    pub fn ents_mut(&mut self) -> &mut Vec<Entity> {
        let s = self.space;
        self.space_ents_mut(s)
    }

    /// Aggiunge un'entità allo spazio corrente con le proprietà correnti.
    pub fn add(&mut self, g: Geom) -> EntityId {
        let props = self.current_props();
        self.add_with(g, props)
    }
    pub fn add_with(&mut self, g: Geom, props: Props) -> EntityId {
        let id = self.alloc_id();
        self.ents_mut().push(Entity { id, props, geom: g });
        id
    }
    pub fn add_entity(&mut self, mut e: Entity) -> EntityId {
        e.id = self.alloc_id();
        let id = e.id;
        self.ents_mut().push(e);
        id
    }
    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        let v = self.ents();
        v.get(find_id(v, id)?)
    }
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        let i = find_id(self.ents(), id)?;
        self.ents_mut().get_mut(i)
    }
    /// Posizione dell'oggetto `id` nello spazio corrente.
    pub fn index_of(&self, id: EntityId) -> Option<usize> {
        find_id(self.ents(), id)
    }
    pub fn remove(&mut self, ids: &[EntityId]) -> usize {
        let before = self.ents().len();
        if ids.len() > 16 {
            let set: std::collections::HashSet<EntityId> = ids.iter().copied().collect();
            self.ents_mut().retain(|e| !set.contains(&e.id));
        } else {
            self.ents_mut().retain(|e| !ids.contains(&e.id));
        }
        before - self.ents().len()
    }
    /// Riassegna gli id dopo una lettura da file.
    pub fn renumber(&mut self) {
        self.touch();
        let mut next = 1;
        let mut f = |v: &mut Vec<Entity>| {
            for e in v.iter_mut() {
                e.id = next;
                next += 1;
            }
        };
        f(&mut self.model);
        for l in &mut self.layouts {
            f(&mut l.entities);
        }
        for b in self.blocks.values_mut() {
            if b.dynamic.is_some() {
                // azioni e stati dei blocchi dinamici citano gli oggetti per posizione (indice + 1)
                for (i, e) in b.entities.iter_mut().enumerate() {
                    e.id = i as u64 + 1;
                }
            } else {
                f(&mut b.entities);
            }
        }
        self.next_id = next;
    }

    pub fn entity_layer(&self, e: &Entity) -> Option<&Layer> {
        self.layer(&e.props.layer)
    }
    pub fn is_visible(&self, e: &Entity) -> bool {
        !self.hidden.contains(&e.id) && self.entity_layer(e).map(|l| l.visible()).unwrap_or(true)
    }
    /// Nasconde gli oggetti (come NASCONDIOGGETTI): restano nel disegno ma non si vedono.
    pub fn hide(&mut self, ids: &[EntityId]) {
        self.hidden.extend(ids.iter().copied());
        self.touch();
    }
    /// Lascia visibili solo questi oggetti dello spazio corrente (ISOLAOGGETTI).
    pub fn isolate(&mut self, keep: &[EntityId]) {
        let others: Vec<EntityId> = self.ents().iter().map(|e| e.id).filter(|i| !keep.contains(i)).collect();
        self.hidden.extend(others);
        self.touch();
    }
    /// Mostra di nuovo tutti gli oggetti nascosti o isolati; restituisce quanti erano.
    pub fn unhide_all(&mut self) -> usize {
        let n = self.hidden.len();
        self.hidden.clear();
        self.touch();
        n
    }
    pub fn is_locked(&self, e: &Entity) -> bool {
        self.entity_layer(e).map(|l| l.locked).unwrap_or(false)
    }

    /* ----- blocchi ----- */
    /// Le entità di un INSERT nel sistema del disegno (un livello di annidamento; i blocchi annidati restano INSERT).
    pub fn explode_insert(&self, g: &Geom) -> Vec<Entity> {
        let Geom::Insert { name, p, sx, sy, rot, attrs, dynv } = g else { return vec![] };
        let Some(b) = self.blocks.get(name) else { return vec![] };
        let m = tess::insert_matrix(*p, *sx, *sy, *rot, b.base);
        let dents;
        let src: &[Entity] = match (&b.dynamic, dynv) {
            (Some(d), Some(i)) => {
                dents = d.apply(&b.entities, i);
                &dents
            }
            (Some(d), None) if !d.states.is_empty() || !d.vis.is_empty() => {
                dents = d.apply(&b.entities, &crate::dynblock::DynInst::default());
                &dents
            }
            _ => &b.entities,
        };
        src
            .iter()
            .map(|e| {
                // gli attributi mostrano il valore dell'inserimento (o quello predefinito)
                let g = match &e.geom {
                    Geom::AttDef { tag, value, .. } => {
                        let v = attrs.iter().find(|a| a.0.eq_ignore_ascii_case(tag)).map(|a| a.1.as_str()).unwrap_or(value);
                        e.geom.attdef_text(v).unwrap()
                    }
                    g => g.clone(),
                };
                Entity { id: 0, props: e.props.clone(), geom: g.transformed(&m) }
            })
            .collect()
    }

    /* ----- blocchi dinamici ----- */
    /// Le maniglie dinamiche di un inserimento: (tipo, punto nel disegno). Vedi [`crate::dynblock::DynDef::grips`].
    pub fn dyn_grips(&self, g: &Geom) -> Vec<(char, P2)> {
        let Geom::Insert { name, p, sx, sy, rot, dynv, .. } = g else { return vec![] };
        let Some(b) = self.blocks.get(name) else { return vec![] };
        let Some(d) = &b.dynamic else { return vec![] };
        let inst = dynv.as_deref().cloned().unwrap_or_default();
        let one = crate::dynblock::DynInst { nx: 1, ny: 1, ..inst.clone() };
        let mut bb = BBox::EMPTY;
        for e in d.apply(&b.entities, &one) {
            bb.union(&self.entity_bbox(&e));
        }
        let m = tess::insert_matrix(*p, *sx, *sy, *rot, b.base);
        let ext = (!bb.is_empty()).then_some(bb);
        let quick = d.sx.is_some() || d.sy.is_some() || d.fx.is_some() || d.fy.is_some() || d.ar.is_some() || !d.states.is_empty();
        let mut v: Vec<(char, P2)> = if quick { d.grips(ext, b.base, &inst) } else { vec![] };
        v.extend(d.param_grips(&inst).into_iter().map(|(k, q, _)| (k, q)));
        v.into_iter().map(|(k, q)| (k, m.apply(q))).collect()
    }

    /// La maniglia `i` apre un elenco (stati di visibilità, righe di una tabella di consultazione)?
    /// Dà (proprietà, scelte, valore corrente), come il menu a discesa delle maniglie di AutoCAD.
    pub fn dyn_grip_menu(&self, g: &Geom, i: usize) -> Option<(String, Vec<String>, String)> {
        let n0 = crate::grips::grips(g).len();
        let dg = self.dyn_grips(g);
        let (kind, _) = *dg.get(i.checked_sub(n0)?)?;
        if kind != 'S' && kind != 'K' {
            return None;
        }
        let Geom::Insert { name, dynv, .. } = g else { return None };
        let d = self.blocks.get(name)?.dynamic.as_ref()?;
        let inst = dynv.as_deref().cloned().unwrap_or_default();
        let pg = d.param_grips(&inst);
        let quick_n = dg.len() - pg.len();
        if i - n0 < quick_n {
            let cur = d.state(&inst.st).map(|s| s.0.clone()).unwrap_or_default();
            return Some(("Visibilità".into(), d.states.iter().map(|s| s.0.clone()).collect(), cur));
        }
        let (_, _, k) = pg[i - n0 - quick_n];
        let p = &d.params[k];
        let opts: Vec<String> = match &p.kind {
            crate::dynblock::ParamKind::Visibility { .. } => d.vis.iter().map(|v| v.name.clone()).collect(),
            _ => d.lookups.iter().find(|t| t.param.eq_ignore_ascii_case(&p.name)).map(|t| t.rows.iter().map(|r| r.0.clone()).collect()).unwrap_or_default(),
        };
        let cur = d.custom_props(&inst).into_iter().find(|x| x.0 == p.name).map(|x| x.1).unwrap_or_default();
        Some((p.name.clone(), opts, cur))
    }

    /// Sceglie `choice` nel menu della maniglia `i`.
    pub fn dyn_grip_choose(&self, g: &Geom, i: usize, choice: &str) -> Geom {
        let Some((prop, _, _)) = self.dyn_grip_menu(g, i) else { return g.clone() };
        let Geom::Insert { name, dynv, .. } = g else { return g.clone() };
        let Some(d) = self.blocks.get(name).and_then(|b| b.dynamic.as_ref()) else { return g.clone() };
        let mut inst = dynv.as_deref().cloned().unwrap_or_default();
        if d.param(&prop).is_some() {
            if d.set_custom(&mut inst, &prop, choice).is_err() {
                return g.clone();
            }
        } else {
            inst.st = choice.to_string();
        }
        let mut out = g.clone();
        if let Geom::Insert { dynv, .. } = &mut out {
            *dynv = (!inst.is_default()).then(|| Box::new(inst));
        }
        out
    }

    /// Tutte le maniglie di un oggetto: quelle normali e, per i blocchi dinamici, quelle dei parametri.
    pub fn grips(&self, g: &Geom) -> Vec<P2> {
        let mut v = crate::grips::grips(g);
        v.extend(self.dyn_grips(g).into_iter().map(|x| x.1));
        v
    }
    /// Il tipo di ogni maniglia (' ' = normale).
    pub fn grip_kinds(&self, g: &Geom) -> Vec<char> {
        let mut v = vec![' '; crate::grips::grips(g).len()];
        v.extend(self.dyn_grips(g).into_iter().map(|x| x.0));
        v
    }

    /// Sposta la maniglia `i`: per quelle dinamiche cambia i valori dell'istanza.
    pub fn move_grip(&self, g: &Geom, i: usize, np: P2) -> Geom {
        let n0 = crate::grips::grips(g).len();
        if i < n0 {
            return crate::grips::move_grip(g, i, np);
        }
        let dg = self.dyn_grips(g);
        let Some(&(kind, old)) = dg.get(i - n0) else { return g.clone() };
        let Geom::Insert { name, p, sx, sy, rot, dynv, .. } = g else { return g.clone() };
        let Some(b) = self.blocks.get(name) else { return g.clone() };
        let Some(d) = &b.dynamic else { return g.clone() };
        let m = tess::insert_matrix(*p, *sx, *sy, *rot, b.base);
        let Some(inv) = m.invert() else { return g.clone() };
        let (lo, ln) = (inv.apply(old), inv.apply(np));
        let mut inst = dynv.as_deref().cloned().unwrap_or_default();
        // le maniglie dei parametri «come AutoCAD» vengono dopo quelle rapide
        let pg = d.param_grips(&inst);
        let quick_n = dg.len() - pg.len();
        if i - n0 >= quick_n {
            if let Some(&(_, _, k)) = pg.get(i - n0 - quick_n) {
                d.drag_param(k, &mut inst, ln);
            }
            let mut out = g.clone();
            if let Geom::Insert { dynv, .. } = &mut out {
                *dynv = (!inst.is_default()).then(|| Box::new(inst));
            }
            return out;
        }
        match kind {
            'X' => inst.dx += ln.x - lo.x,
            'Y' => inst.dy += ln.y - lo.y,
            'F' => inst.fx = !inst.fx,
            'G' => inst.fy = !inst.fy,
            'A' => {
                if let Some(a) = &d.ar {
                    let (nx, ny) = d.counts(&inst);
                    if a.dx.abs() > 1e-12 {
                        inst.nx = (nx as f64 + ((ln.x - lo.x) / a.dx).round()).max(1.0) as u32;
                    }
                    if a.dy.abs() > 1e-12 {
                        inst.ny = (ny as f64 + ((ln.y - lo.y) / a.dy).round()).max(1.0) as u32;
                    }
                    let (nx, ny) = d.counts(&inst);
                    inst.nx = nx;
                    inst.ny = ny;
                }
            }
            'S' => {
                // la maniglia degli stati passa allo stato seguente
                let cur = d.states.iter().position(|s| s.0.eq_ignore_ascii_case(&inst.st)).unwrap_or(0);
                if let Some(s) = d.states.get((cur + 1) % d.states.len().max(1)) {
                    inst.st = s.0.clone();
                }
            }
            _ => {}
        }
        let mut out = g.clone();
        if let Geom::Insert { dynv, .. } = &mut out {
            *dynv = (!inst.is_default()).then(|| Box::new(inst));
        }
        out
    }

    /// Carica (o ricarica) un riferimento esterno: il modello di `x` diventa il blocco `name`,
    /// i suoi blocchi e livelli prendono il prefisso "name|" come in AutoCAD.
    pub fn bind_xref(&mut self, name: &str, path: &str, x: &Document) {
        let pre = |n: &str| format!("{name}|{n}");
        let fix = |e: &Entity| {
            let mut e = e.clone();
            if e.props.layer != "0" {
                e.props.layer = pre(&e.props.layer);
            }
            if let Geom::Insert { name: n, .. } = &mut e.geom {
                *n = pre(n);
            }
            e
        };
        // via i contenuti dipendenti di un caricamento precedente
        let dep = format!("{name}|");
        self.touch();
        self.blocks.retain(|k, _| !k.starts_with(&dep));
        for (bn, b) in &x.blocks {
            if b.xref.is_some() || bn.starts_with('*') {
                continue;
            }
            self.blocks.insert(pre(bn), Block { name: pre(bn), base: b.base, entities: b.entities.iter().map(fix).collect(), xref: None, dynamic: b.dynamic.clone() });
        }
        for l in &x.layers {
            if l.name == "0" || self.layer(&pre(&l.name)).is_some() {
                continue;
            }
            let mut nl = l.clone();
            nl.name = pre(&l.name);
            self.layers.push(nl);
        }
        let ents = x.model.iter().map(fix).collect();
        self.blocks.insert(name.to_string(), Block { name: name.to_string(), base: P2::ZERO, entities: ents, xref: Some(path.to_string()), dynamic: None });
    }

    /// Scarica un riferimento esterno (SCARICA della gestione riferimenti): resta collegato ma
    /// non si vede finché non si ricarica.
    pub fn unload_xref(&mut self, name: &str) -> bool {
        let dep = format!("{name}|");
        let Some(b) = self.blocks.get_mut(name).filter(|b| b.xref.is_some()) else { return false };
        b.entities.clear();
        self.blocks.retain(|k, _| !k.starts_with(&dep));
        self.touch();
        true
    }

    /// Unisce un riferimento esterno al disegno (UNISCI / XBIND): diventa un blocco normale; i
    /// blocchi e i livelli "rif|nome" diventano "rif$0$nome" come in AutoCAD.
    pub fn bind_xref_into(&mut self, name: &str) -> bool {
        if !self.blocks.get(name).is_some_and(|b| b.xref.is_some()) {
            return false;
        }
        let dep = format!("{name}|");
        let ren = |n: &str| match n.strip_prefix(&dep) {
            Some(r) => format!("{name}$0${r}"),
            None => n.to_string(),
        };
        let fix = |e: &mut Entity| {
            if e.props.layer.starts_with(&dep) {
                e.props.layer = ren(&e.props.layer);
            }
            if let Geom::Insert { name: n, .. } = &mut e.geom {
                if n.starts_with(&dep) {
                    *n = ren(n);
                }
            }
        };
        let old = std::mem::take(&mut self.blocks);
        for (k, mut b) in old {
            if k == name {
                b.xref = None;
            }
            let nk = ren(&k);
            b.name = nk.clone();
            for e in &mut b.entities {
                fix(e);
            }
            self.blocks.insert(nk, b);
        }
        for l in &mut self.layers {
            if l.name.starts_with(&dep) {
                l.name = ren(&l.name);
            }
        }
        for e in self.model.iter_mut().chain(self.layouts.iter_mut().flat_map(|l| l.entities.iter_mut())) {
            fix(e);
        }
        self.touch();
        true
    }

    /// Cambia il percorso di un riferimento esterno (il contenuto si ricarica dopo).
    pub fn repath_xref(&mut self, name: &str, path: &str) -> bool {
        match self.blocks.get_mut(name).filter(|b| b.xref.is_some()) {
            Some(b) => {
                b.xref = Some(path.to_string());
                self.touch();
                true
            }
            None => false,
        }
    }

    /// Stacca un riferimento esterno: via il blocco, i suoi dipendenti, i livelli e gli inserimenti.
    pub fn detach_xref(&mut self, name: &str) -> usize {
        let dep = format!("{name}|");
        self.blocks.retain(|k, _| k != name && !k.starts_with(&dep));
        self.layers.retain(|l| !l.name.starts_with(&dep));
        let is_ref = |e: &Entity| matches!(&e.geom, Geom::Insert { name: n, .. } if n == name);
        let before = self.model.len() + self.layouts.iter().map(|l| l.entities.len()).sum::<usize>();
        self.model.retain(|e| !is_ref(e));
        for l in &mut self.layouts {
            l.entities.retain(|e| !is_ref(e));
        }
        before - self.model.len() - self.layouts.iter().map(|l| l.entities.len()).sum::<usize>()
    }

    /// Gli attributi di un inserimento come (etichetta, testo già posizionato nel disegno).
    pub fn insert_attribs(&self, g: &Geom) -> Vec<(String, Geom)> {
        let Geom::Insert { name, p, sx, sy, rot, attrs, .. } = g else { return vec![] };
        let Some(b) = self.blocks.get(name) else { return vec![] };
        let m = tess::insert_matrix(*p, *sx, *sy, *rot, b.base);
        b.entities
            .iter()
            .filter_map(|e| match &e.geom {
                Geom::AttDef { tag, value, .. } => {
                    let v = attrs.iter().find(|a| a.0.eq_ignore_ascii_case(tag)).map(|a| a.1.as_str()).unwrap_or(value);
                    Some((tag.clone(), e.geom.attdef_text(v)?.transformed(&m)))
                }
                _ => None,
            })
            .collect()
    }

    /// Geometrie "piatte" (senza INSERT) di un'entità, ricorsivamente, con le proprietà effettive.
    /// Fattore delle annotazioni: la scala della finestra che si sta disegnando, se c'è, altrimenti
    /// la scala di annotazione del modello (CANNOSCALE, 100 = 1:100).
    pub fn anno_factor(&self) -> f64 {
        self.anno_vp.get().unwrap_or(self.anno_scale).max(1e-9)
    }

    /// La geometria di un oggetto annotativo alla scala corrente.
    pub fn anno_geom(&self, g: &Geom) -> Geom {
        let f = self.anno_factor();
        let mut g = g.clone();
        match &mut g {
            Geom::Text { height, .. } | Geom::MText { height, .. } | Geom::AttDef { height, .. } => *height *= f,
            Geom::Leader { height, arrow, .. } => {
                *height = if *height > 0.0 { *height * f } else { 2.5 * f };
                *arrow = if *arrow > 0.0 { *arrow * f } else { 0.0 };
            }
            Geom::Table { cols, rows, height, .. } => {
                cols.iter_mut().for_each(|c| *c *= f);
                rows.iter_mut().for_each(|r| *r *= f);
                *height *= f;
            }
            _ => {}
        }
        g
    }

    pub fn flatten(&self, e: &Entity, out: &mut Vec<Entity>, depth: usize) {
        if depth > 16 || (depth == 0 && self.hidden.contains(&e.id)) {
            return;
        }
        if e.props.annotative {
            if let Geom::Dim { style, .. } = &e.geom {
                let mut ds = self.dim_style(style).clone();
                ds.scale *= self.anno_factor();
                for g in dim::dim_geometry_with(&e.geom, &ds) {
                    out.push(Entity { id: e.id, props: e.props.clone(), geom: g });
                }
                return;
            }
            let g = self.anno_geom(&e.geom);
            if g != e.geom {
                let mut e2 = e.clone();
                e2.geom = g;
                e2.props.annotative = false;
                self.flatten(&e2, out, depth);
                return;
            }
        }
        match &e.geom {
            Geom::Insert { .. } => {
                for mut sub in self.explode_insert(&e.geom) {
                    // le proprietà DaBlocco ereditano quelle dell'inserimento
                    if sub.props.layer == "0" {
                        sub.props.layer = e.props.layer.clone();
                    }
                    if sub.props.color == Color::ByBlock {
                        sub.props.color = e.props.color;
                    }
                    if sub.props.lineweight == LineWeight::ByBlock {
                        sub.props.lineweight = e.props.lineweight;
                    }
                    self.flatten(&sub, out, depth + 1);
                }
            }
            Geom::Dim { .. } => {
                for g in self.dim_parts(&e.geom) {
                    out.push(Entity { id: e.id, props: e.props.clone(), geom: g });
                }
            }
            Geom::Leader { .. } | Geom::Table { .. } => {
                for g in crate::annot::parts(&e.geom) {
                    out.push(Entity { id: e.id, props: e.props.clone(), geom: g });
                }
            }
            Geom::AttDef { tag, .. } => out.push(Entity { id: e.id, props: e.props.clone(), geom: e.geom.attdef_text(tag).unwrap() }),
            _ => out.push(e.clone()),
        }
    }

    /* ----- misure ----- */
    pub fn entity_bbox(&self, e: &Entity) -> BBox {
        let mut bb = BBox::EMPTY;
        let mut flat = Vec::new();
        self.flatten(e, &mut flat, 0);
        for f in &flat {
            match &f.geom {
                Geom::Circle { c, r } => {
                    bb.add(*c - p2(*r, *r));
                    bb.add(*c + p2(*r, *r));
                }
                // segmenti, archi e polilinee: riquadro esatto senza tessellare
                Geom::Line { a, b } => {
                    bb.add(*a);
                    bb.add(*b);
                }
                Geom::Arc { c, r, a0, a1 } => arc_bbox(&mut bb, &ArcGeom { c: *c, r: *r, a0: *a0, a1: *a1 }),
                Geom::Polyline { verts, closed, .. } if verts.len() > 1 => {
                    for (a, b, bu) in Geom::poly_segments(verts, *closed) {
                        bb.add(a);
                        bb.add(b);
                        if let Some((arc, _)) = bulge_arc(a, b, bu) {
                            arc_bbox(&mut bb, &arc);
                        }
                    }
                }
                g => {
                    for pl in tess::tessellate(g, 0.0) {
                        for p in pl {
                            bb.add(p);
                        }
                    }
                }
            }
        }
        bb
    }
    pub fn extents(&self, s: Space) -> BBox {
        let mut bb = BBox::EMPTY;
        for e in self.space_ents(s) {
            if self.is_visible(e) {
                // le linee di costruzione infinite non contano per le estensioni (come in AutoCAD)
                if let Geom::XLine { p, .. } = &e.geom {
                    bb.add(*p);
                    continue;
                }
                bb.union(&self.entity_bbox(e));
            }
        }
        // nell'editor di blocchi anche i parametri, che si devono vedere
        if let (Space::Model, Some(d)) = (s, self.bedit.as_ref().and_then(|b| b.dynamic.as_ref())) {
            for p in d.params.iter().flat_map(crate::dynblock::DynDef::param_points) {
                bb.add(p);
            }
            if !d.params.is_empty() && !bb.is_empty() {
                // spazio per i nomi dei parametri e delle azioni
                let m = (bb.max - bb.min) * 0.12;
                bb.add(bb.max + m);
                bb.add(bb.min - m);
            }
        }
        bb
    }

    /// Effettivo colore RGB di un'entità già "appiattita".
    pub fn rgb_of(&self, e: &Entity) -> [u8; 3] {
        let lc = self.entity_layer(e).map(|l| l.color).unwrap_or(Color::Aci(7));
        e.props.color.resolve(lc, None)
    }
    /// Indice ACI effettivo di un oggetto (None per i colori RGB), per le tabelle di stampa CTB.
    pub fn aci_of(&self, e: &Entity) -> Option<u8> {
        match e.props.color {
            Color::Aci(a) => Some(a),
            Color::Rgb(..) => None,
            Color::ByBlock => Some(7),
            Color::ByLayer => match self.entity_layer(e).map(|l| l.color) {
                Some(Color::Aci(a)) => Some(a),
                Some(Color::Rgb(..)) => None,
                _ => Some(7),
            },
        }
    }
    /// Il motivo del tipo di linea effettivo (vuoto = continua).
    pub fn pattern_of(&self, e: &Entity) -> Vec<f64> {
        let name = match &e.props.linetype {
            Some(n) if n.eq_ignore_ascii_case("BYLAYER") => None,
            Some(n) => Some(n.clone()),
            None => None,
        };
        let name = name.or_else(|| self.entity_layer(e).map(|l| l.linetype.clone())).unwrap_or_default();
        self.linetype(&name).map(|l| l.pattern.iter().map(|v| v * self.header.ltscale * e.props.ltscale).collect()).unwrap_or_default()
    }
    pub fn lineweight_mm(&self, e: &Entity) -> f64 {
        let ll = self.entity_layer(e).map(|l| l.lineweight).unwrap_or(LineWeight::Default);
        e.props.lineweight.mm(ll)
    }
}

/// Annulla/ripristina per istantanee del documento. Solo l'ultima istantanea di ogni pila è
/// intera: le altre tengono le differenze rispetto a quella sopra (gli oggetti cambiati, l'ordine
/// se è cambiato, blocchi e layout solo se diversi). Su un disegno grande 200 passi di ANNULLA
/// non tengono più 200 copie del disegno in memoria.
#[derive(Default, Clone)]
pub struct History {
    undo: Pila,
    redo: Pila,
    pub limit: usize,
}

/// Una pila di istantanee: la cima è sempre intera.
#[derive(Default, Clone)]
struct Pila(Vec<(String, Snap)>);

#[derive(Clone)]
enum Snap {
    Full(Box<Document>),
    Delta(Box<Delta>),
}

/// Un documento come differenza rispetto al documento "sopra" nella pila.
#[derive(Clone)]
struct Delta {
    /// il documento senza le entità del modello (e senza blocchi e layout se uguali a quelli sopra)
    rest: Document,
    blocks_same: bool,
    layouts_same: bool,
    order: Order,
    /// oggetti del modello diversi da quelli del documento sopra, per posizione
    changed: Vec<(u32, Entity)>,
}

#[derive(Clone)]
enum Order {
    /// i primi `n` oggetti di quello sopra (sopra se ne sono aggiunti in fondo, o nessuno)
    Prefix(usize),
    /// per ogni oggetto, la sua posizione nel documento sopra (`u32::MAX`: è fra i cambiati)
    Pos(Vec<u32>),
}

/// Oggetto vuoto che tiene il posto di uno spostato altrove (non alloca memoria).
fn hole() -> Entity {
    Entity { id: 0, props: Props { layer: String::new(), color: crate::color::Color::ByLayer, linetype: None, lineweight: LineWeight::ByLayer, ltscale: 1.0, annotative: false, elev: 0.0, zs: Vec::new() }, geom: Geom::Point { p: P2::ZERO, z: 0.0 } }
}

/// Dal documento intero `old` (la cima della pila) e dal documento attuale `doc`: le differenze
/// per ricostruire `old` e la nuova cima, copia di `doc`. Gli oggetti uguali passano da `old`
/// alla nuova cima senza copiarli né liberarli: su un disegno grande è questo che costa.
fn advance(mut old: Document, doc: &mut Document) -> (Delta, Document) {
    let dm = std::mem::take(&mut doc.model);
    let db = std::mem::take(&mut doc.blocks);
    let dl = std::mem::take(&mut doc.layouts);
    let mut nf = doc.clone();
    let blocks_same = old.blocks == db;
    nf.blocks = if blocks_same { std::mem::take(&mut old.blocks) } else { db.clone() };
    let layouts_same = old.layouts == dl;
    nf.layouts = if layouts_same { std::mem::take(&mut old.layouts) } else { dl.clone() };
    let mut om = std::mem::take(&mut old.model);
    let mut changed = Vec::new();
    let prefix = om.len() <= dm.len() && om.iter().zip(dm.iter()).all(|(a, b)| a.id == b.id);
    let order = if prefix {
        for (i, (a, b)) in om.iter_mut().zip(dm.iter()).enumerate() {
            if a != b {
                changed.push((i as u32, std::mem::replace(a, b.clone())));
            }
        }
        let n = om.len();
        om.extend_from_slice(&dm[n..]);
        nf.model = om;
        Order::Prefix(n)
    } else {
        let mut map = std::collections::HashMap::with_capacity(om.len());
        for (j, e) in om.iter().enumerate() {
            map.entry(e.id).or_insert(j);
        }
        let mut pos = vec![u32::MAX; om.len()];
        let mut nm = Vec::with_capacity(dm.len());
        for (k, e) in dm.iter().enumerate() {
            match map.get(&e.id) {
                Some(&j) if pos[j] == u32::MAX && om[j] == *e => {
                    pos[j] = k as u32;
                    nm.push(std::mem::replace(&mut om[j], hole()));
                }
                _ => nm.push(e.clone()),
            }
        }
        for (j, p) in pos.iter().enumerate() {
            if *p == u32::MAX {
                changed.push((j as u32, std::mem::replace(&mut om[j], hole())));
            }
        }
        nf.model = nm;
        Order::Pos(pos)
    };
    doc.model = dm;
    doc.blocks = db;
    doc.layouts = dl;
    (Delta { rest: old, blocks_same, layouts_same, order, changed }, nf)
}

impl Delta {
    fn rebuild(self, new: &Document) -> Document {
        let Delta { mut rest, blocks_same, layouts_same, order, changed } = self;
        if blocks_same {
            rest.blocks = new.blocks.clone();
        }
        if layouts_same {
            rest.layouts = new.layouts.clone();
        }
        let nm = &new.model;
        let mut model: Vec<Entity> = match order {
            Order::Prefix(n) => nm[..n.min(nm.len())].to_vec(),
            Order::Pos(pos) => pos.iter().map(|&p| if p == u32::MAX { hole() } else { nm[p as usize].clone() }).collect(),
        };
        for (i, e) in changed {
            model[i as usize] = e;
        }
        rest.model = model;
        rest
    }
}

impl Pila {
    /// Mette in cima una copia di `doc`.
    fn push(&mut self, label: String, doc: &mut Document) {
        let full = match self.0.last_mut() {
            Some((_, top @ Snap::Full(_))) => {
                let Snap::Full(prev) = std::mem::replace(top, Snap::Full(Box::default())) else { unreachable!() };
                let (delta, full) = advance(*prev, doc);
                *top = Snap::Delta(Box::new(delta));
                full
            }
            _ => doc.clone(),
        };
        self.0.push((label, Snap::Full(Box::new(full))));
    }
    /// Mette in cima `doc` stesso (già una copia).
    fn push_owned(&mut self, label: String, mut doc: Document) {
        self.push(label, &mut doc);
    }
    fn pop(&mut self) -> Option<(String, Document)> {
        let (label, top) = self.0.pop()?;
        let Snap::Full(doc) = top else { unreachable!("la cima della pila è sempre intera") };
        if let Some((_, below)) = self.0.last_mut() {
            if let Snap::Delta(_) = below {
                let Snap::Delta(d) = std::mem::replace(below, Snap::Full(Box::default())) else { unreachable!() };
                *below = Snap::Full(Box::new(d.rebuild(&doc)));
            }
        }
        Some((label, *doc))
    }
    /// Toglie la voce più vecchia (in fondo: è una differenza, nessuno ne dipende).
    fn drop_oldest(&mut self) {
        if self.0.len() > 1 {
            self.0.remove(0);
        }
    }
    fn len(&self) -> usize {
        self.0.len()
    }
}

impl History {
    pub fn new() -> Self {
        History { undo: Pila::default(), redo: Pila::default(), limit: 200 }
    }
    /// Da chiamare PRIMA di modificare il documento.
    pub fn push(&mut self, label: &str, doc: &mut Document) {
        self.undo.push(label.into(), doc);
        if self.undo.len() > self.limit.max(1) {
            self.undo.drop_oldest();
        }
        self.redo = Pila::default();
    }
    pub fn undo(&mut self, doc: &mut Document) -> Option<String> {
        let (label, prev) = self.undo.pop()?;
        let cur = std::mem::replace(doc, prev);
        self.redo.push_owned(label.clone(), cur);
        Some(label)
    }
    pub fn redo(&mut self, doc: &mut Document) -> Option<String> {
        let (label, next) = self.redo.pop()?;
        let cur = std::mem::replace(doc, next);
        self.undo.push_owned(label.clone(), cur);
        Some(label)
    }
    pub fn can_undo(&self) -> bool {
        self.undo.len() > 0
    }
    pub fn can_redo(&self) -> bool {
        self.redo.len() > 0
    }
    pub fn clear(&mut self) {
        self.undo = Pila::default();
        self.redo = Pila::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generatore pseudo-casuale semplice (le prove devono ripetersi uguali).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
    }

    /// Una modifica a caso, come farebbe un comando.
    fn modifica(d: &mut Document, r: &mut Rng) {
        let n = d.model.len();
        match r.below(8) {
            0 | 1 => {
                let x = r.below(1000) as f64;
                d.add(Geom::Line { a: p2(x, 0.0), b: p2(x, 5.0) });
            }
            2 if n > 0 => {
                let id = d.model[r.below(n)].id;
                d.remove(&[id]);
            }
            3 if n > 0 => {
                let id = d.model[r.below(n)].id;
                d.get_mut(id).unwrap().geom = Geom::Circle { c: p2(r.below(50) as f64, 1.0), r: 2.0 };
            }
            4 if n > 1 => {
                // ORDINEVIS: un oggetto in fondo
                let e = d.ents_mut().remove(r.below(n));
                d.ents_mut().insert(0, e);
            }
            5 => {
                d.ensure_layer(&format!("L{}", r.below(5))).color = crate::color::Color::Aci(r.below(200) as u8 + 1);
            }
            6 => {
                let mut b = Block { name: format!("B{}", r.below(3)), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
                b.entities.push(Entity::new(Geom::Line { a: P2::ZERO, b: p2(1.0, r.below(9) as f64) }));
                d.blocks.insert(b.name.clone(), b);
            }
            _ => {
                let id = d.alloc_id();
                d.layouts[0].entities.push(Entity { id, props: Props::default(), geom: Geom::Circle { c: P2::ZERO, r: 1.0 } });
            }
        }
    }

    #[test]
    fn annulla_e_ripristina_a_differenze() {
        let mut r = Rng(0x9e3779b97f4a7c15);
        let mut d = Document::new();
        for i in 0..50 {
            d.add(Geom::Line { a: p2(i as f64, 0.0), b: p2(i as f64, 1.0) });
        }
        let mut h = History::new();
        let mut storia = vec![d.clone()];
        for _ in 0..120 {
            h.push("x", &mut d);
            modifica(&mut d, &mut r);
            storia.push(d.clone());
        }
        // indietro fino all'inizio, ogni passo uguale a com'era
        for k in (0..storia.len() - 1).rev() {
            assert!(h.undo(&mut d).is_some());
            assert!(d == storia[k], "annulla al passo {k}");
            assert_eq!(d.model.iter().map(|e| e.id).collect::<Vec<_>>(), storia[k].model.iter().map(|e| e.id).collect::<Vec<_>>());
        }
        assert!(h.undo(&mut d).is_none());
        // avanti a metà, poi una modifica nuova cancella i ripristini
        for k in 1..60 {
            assert!(h.redo(&mut d).is_some());
            assert!(d == storia[k], "ripristina al passo {k}");
        }
        let prima = d.clone();
        h.push("y", &mut d);
        modifica(&mut d, &mut r);
        assert!(h.redo(&mut d).is_none());
        h.undo(&mut d);
        assert!(d == prima);
        for k in (0..59).rev() {
            h.undo(&mut d);
            assert!(d == storia[k], "di nuovo indietro al passo {k}");
        }
    }

    #[test]
    fn limite_dei_passi() {
        let mut d = Document::new();
        let mut h = History::new();
        h.limit = 5;
        for i in 0..20 {
            h.push("x", &mut d);
            d.add(Geom::Line { a: p2(i as f64, 0.0), b: p2(i as f64, 1.0) });
        }
        let mut n = 0;
        while h.undo(&mut d).is_some() {
            n += 1;
        }
        assert_eq!(n, 5);
        assert_eq!(d.model.len(), 15);
    }

    #[test]
    fn ricerca_per_id_anche_fuori_ordine() {
        let mut d = Document::new();
        let ids: Vec<EntityId> = (0..100).map(|i| d.add(Geom::Line { a: p2(i as f64, 0.0), b: p2(1.0, 1.0) })).collect();
        assert!(ids.iter().all(|i| d.get(*i).map(|e| e.id) == Some(*i)));
        let e = d.ents_mut().remove(70);
        d.ents_mut().insert(3, e);
        d.ents_mut().reverse();
        assert!(ids.iter().all(|i| d.get(*i).map(|e| e.id) == Some(*i)));
        assert!(d.get(10_000).is_none());
        assert_eq!(d.remove(&ids[..40]), 40);
        assert!(ids[..40].iter().all(|i| d.get(*i).is_none()));
    }

    #[test]
    fn livelli_per_nome_con_indice() {
        let mut d = Document::new();
        for i in 0..50 {
            d.ensure_layer(&format!("Muri-{i}"));
        }
        assert_eq!(d.layer("MURI-7").unwrap().name, "Muri-7");
        // rinominato: il nome vecchio non si trova più, il nuovo sì
        d.layer_mut("muri-7").unwrap().name = "Pareti".into();
        assert!(d.layer("Muri-7").is_none());
        assert_eq!(d.layer("PARETI").unwrap().name, "Pareti");
        // tolto un livello in mezzo: gli altri si trovano ancora
        d.layers.retain(|l| l.name != "Muri-3");
        assert!(d.layer("muri-3").is_none());
        assert_eq!(d.layer("Muri-49").unwrap().name, "Muri-49");
        let c = d.clone();
        assert_eq!(c.layer("muri-20").unwrap().name, "Muri-20");
    }
}
