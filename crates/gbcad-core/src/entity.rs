//! Entità del disegno (equivalenti alle entità DXF/AutoCAD).

use crate::color::Color;
use crate::geom::*;

pub type EntityId = u64;

/// Spessore di linea in centesimi di mm (come DXF 370). -1 DaLayer, -2 DaBlocco, -3 default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineWeight {
    ByLayer,
    ByBlock,
    Default,
    Hundredths(i16),
}

impl Default for LineWeight {
    fn default() -> Self {
        LineWeight::ByLayer
    }
}

impl LineWeight {
    pub fn to_code(&self) -> i32 {
        match *self {
            LineWeight::ByLayer => -1,
            LineWeight::ByBlock => -2,
            LineWeight::Default => -3,
            LineWeight::Hundredths(v) => v as i32,
        }
    }
    pub fn from_code(c: i32) -> Self {
        match c {
            -1 => LineWeight::ByLayer,
            -2 => LineWeight::ByBlock,
            -3 => LineWeight::Default,
            v if v >= 0 => LineWeight::Hundredths(v as i16),
            _ => LineWeight::ByLayer,
        }
    }
    /// Valori standard di AutoCAD.
    pub const STANDARD: [i16; 24] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];
    pub fn mm(&self, layer: LineWeight) -> f64 {
        match *self {
            LineWeight::Hundredths(v) => v as f64 / 100.0,
            LineWeight::ByLayer => match layer {
                LineWeight::Hundredths(v) => v as f64 / 100.0,
                _ => 0.25,
            },
            _ => 0.25,
        }
    }
}

/// Proprietà comuni a tutte le entità.
#[derive(Clone, Debug, PartialEq)]
pub struct Props {
    pub layer: String,
    pub color: Color,
    /// None = DaLayer
    pub linetype: Option<String>,
    pub lineweight: LineWeight,
    pub ltscale: f64,
    /// Annotativo: l'altezza è in millimetri di carta e si moltiplica per la scala di annotazione.
    pub annotative: bool,
    /// Quota (elevazione) dell'oggetto: il disegno resta in pianta, la quota è un dato in più
    /// (punti dei cerchi, blocchi, testi, polilinee a quota costante).
    pub elev: f64,
    /// Quote dei vertici (linee: inizio e fine; polilinee 3D: una per vertice). Vuoto = tutti a `elev`.
    pub zs: Vec<f64>,
}

impl Default for Props {
    fn default() -> Self {
        Props {
            layer: "0".into(),
            color: Color::ByLayer,
            linetype: None,
            lineweight: LineWeight::ByLayer,
            ltscale: 1.0,
            annotative: false,
            elev: 0.0,
            zs: Vec::new(),
        }
    }
}

impl Props {
    /// La quota del vertice `i`.
    pub fn z_at(&self, i: usize) -> f64 {
        self.zs.get(i).copied().unwrap_or(self.elev)
    }
    /// Ha quote diverse da un vertice all'altro.
    pub fn is_3d(&self) -> bool {
        self.zs.iter().any(|z| (z - self.zs[0]).abs() > 1e-12)
    }
    /// Stessa quota per tutto l'oggetto.
    pub fn set_z(&mut self, z: f64) {
        self.elev = z;
        self.zs.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Baseline,
    Bottom,
    Middle,
    Top,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vertex {
    pub p: P2,
    /// Bulge del segmento che parte da questo vertice.
    pub bulge: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Geom {
    Line {
        a: P2,
        b: P2,
    },
    Circle {
        c: P2,
        r: f64,
    },
    /// Arco antiorario da a0 ad a1 (radianti).
    Arc {
        c: P2,
        r: f64,
        a0: f64,
        a1: f64,
    },
    Polyline {
        verts: Vec<Vertex>,
        closed: bool,
        width: f64,
    },
    /// Ellisse: centro, semiasse maggiore (vettore), rapporto minore/maggiore, parametri iniziale e finale.
    Ellipse {
        c: P2,
        major: P2,
        ratio: f64,
        t0: f64,
        t1: f64,
    },
    /// Spline B (NURBS non razionale): grado, punti di controllo, nodi. Se i nodi mancano, uniformi agganciati.
    Spline {
        degree: u32,
        ctrl: Vec<P2>,
        knots: Vec<f64>,
        fit: Vec<P2>,
        closed: bool,
    },
    /// Punto, con la sua quota (Z) per i rilievi e le superfici.
    Point {
        p: P2,
        z: f64,
    },
    Text {
        p: P2,
        align_pt: Option<P2>,
        height: f64,
        rot: f64,
        value: String,
        style: String,
        h: HAlign,
        v: VAlign,
        width_factor: f64,
    },
    MText {
        p: P2,
        height: f64,
        width: f64,
        rot: f64,
        value: String,
        style: String,
        attach: u8,
    },
    /// Blocco inserito; `attrs` sono i valori degli attributi (etichetta, valore).
    Insert {
        name: String,
        p: P2,
        sx: f64,
        sy: f64,
        rot: f64,
        attrs: Vec<(String, String)>,
        dynv: Option<Box<crate::dynblock::DynInst>>,
    },
    /// Pieno a 3 o 4 vertici (SOLID), nell'ordine DXF 1-2-4-3.
    Solid {
        pts: [P2; 4],
    },
    /// Quota lineare/allineata: punti misurati, posizione della linea di quota, testo (vuoto = misura).
    Dim {
        kind: DimKind,
        p1: P2,
        p2: P2,
        dim_pt: P2,
        text: String,
        height: f64,
        style: String,
    },
    /// Tratteggio: contorni chiusi (con bulge), motivo con le linee già scalate e ruotate, oppure pieno.
    Hatch {
        loops: Vec<Vec<Vertex>>,
        pattern: String,
        scale: f64,
        angle: f64,
        solid: bool,
        lines: Vec<PatLine>,
        grad: Option<Gradient>,
    },
    /// Direttrice multipla (MLEADER): freccia sul primo punto, tratti fino all'ultimo, piccolo
    /// tratto orizzontale d'appoggio e testo multilinea.
    Leader {
        pts: Vec<P2>,
        text: String,
        height: f64,
        style: String,
        arrow: f64,
    },
    /// Tabella: angolo in alto a sinistra, larghezze delle colonne, altezze delle righe,
    /// celle riga per riga (la prima riga è il titolo, a tutta larghezza se le altre celle sono vuote).
    Table {
        p: P2,
        cols: Vec<f64>,
        rows: Vec<f64>,
        cells: Vec<String>,
        height: f64,
        style: String,
    },
    /// Copertura (WIPEOUT): un poligono che nasconde ciò che sta sotto, con o senza cornice.
    Wipeout {
        pts: Vec<P2>,
        frame: bool,
    },
    /// Finestra di layout (paper space) che mostra lo spazio modello.
    Viewport {
        c: P2,
        w: f64,
        h: f64,
        view_c: P2,
        view_h: f64,
        on: bool,
    },
    /// Regione (REGIONE): contorni chiusi; quelli interni sono fori (regola pari-dispari).
    Region {
        loops: Vec<Vec<Vertex>>,
    },
    /// Superficie TIN: punti (x, y, z) e triangoli (indici dei punti).
    Surface {
        name: String,
        pts: Vec<[f64; 3]>,
        tris: Vec<[u32; 3]>,
    },
    /// Definizione di attributo (ATTDEF): nei blocchi diventa il valore dell'inserimento.
    AttDef {
        p: P2,
        height: f64,
        rot: f64,
        tag: String,
        prompt: String,
        value: String,
        style: String,
    },
    /// Immagine raster collegata (IMMAGINE): file, angolo in basso a sinistra, larghezza, altezza, rotazione.
    Image {
        path: String,
        p: P2,
        w: f64,
        h: f64,
        rot: f64,
    },
    /// Solido 3D: poliedro chiuso (nel DXF una mesh polifaccia, che AutoCAD converte con CONVTOSOLID).
    Solid3d {
        mesh: crate::solid::Mesh3,
    },
}

/// Riempimento sfumato di un tratteggio: il primo colore è quello dell'oggetto, il secondo è `c2`
/// (None = sfumatura a un colore verso il bianco, con `tint`). `name` come in AutoCAD:
/// LINEAR, CYLINDER, INVCYLINDER, SPHERICAL, INVSPHERICAL, HEMISPHERICAL, CURVED.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub name: String,
    pub c2: Option<[u8; 3]>,
    pub angle: f64,
    pub centered: bool,
    pub tint: f64,
}

impl Gradient {
    /// Peso (0 = primo colore, 1 = secondo) nel punto `q` di un contorno con riquadro [min, max].
    pub fn weight(&self, q: P2, min: P2, max: P2) -> f64 {
        let c = (min + max) * 0.5;
        let half = ((max - min) * 0.5).len().max(1e-12);
        let (sa, ca) = self.angle.sin_cos();
        let along = ((q.x - c.x) * ca + (q.y - c.y) * sa) / half; // -1..1
        let r = (q - c).len() / half;
        let t = match self.name.to_ascii_uppercase().as_str() {
            "CYLINDER" => along.abs(),
            "INVCYLINDER" => 1.0 - along.abs(),
            "SPHERICAL" => r,
            "INVSPHERICAL" => 1.0 - r,
            "HEMISPHERICAL" => (q - (c + P2::new(-ca, -sa) * half * 0.5)).len() / (1.5 * half),
            "CURVED" => (along * 0.5 + 0.5).powf(0.6),
            _ => along * 0.5 + 0.5,
        };
        t.clamp(0.0, 1.0)
    }
    /// Colore nel punto, dato il primo colore.
    pub fn color_at(&self, c1: [u8; 3], q: P2, min: P2, max: P2) -> [u8; 3] {
        let t = self.weight(q, min, max);
        let c2 = self.c2.unwrap_or_else(|| {
            let k = self.tint.clamp(0.0, 1.0);
            [
                (c1[0] as f64 + (255.0 - c1[0] as f64) * k) as u8,
                (c1[1] as f64 + (255.0 - c1[1] as f64) * k) as u8,
                (c1[2] as f64 + (255.0 - c1[2] as f64) * k) as u8,
            ]
        });
        let mix = |a: u8, b: u8| {
            (a as f64 + (b as f64 - a as f64) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        [mix(c1[0], c2[0]), mix(c1[1], c2[1]), mix(c1[2], c2[2])]
    }
}

/// Riga di definizione di un motivo di tratteggio (come nei file .pat): angolo, origine,
/// spostamento fra le linee, trattini (>0), spazi (<0), punti (0).
#[derive(Clone, Debug, PartialEq)]
pub struct PatLine {
    pub angle: f64,
    pub base: P2,
    pub offset: P2,
    pub dashes: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DimKind {
    /// Quota lineare ruotata (0 = orizzontale, π/2 = verticale), come DIMLINEARE.
    Rotated(f64),
    /// Parallela ai due punti, come DIMALLINEATA.
    Aligned,
    /// Angolare: vertice; p1/p2 sono punti sui due lati, dim_pt sull'arco di quota.
    Angular(P2),
    /// Raggio: p1 centro, p2 punto sul cerchio, dim_pt posizione del testo.
    Radius,
    /// Diametro: come il raggio.
    Diameter,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub id: EntityId,
    pub props: Props,
    pub geom: Geom,
}

impl Entity {
    pub fn new(geom: Geom) -> Self {
        Entity {
            id: 0,
            props: Props::default(),
            geom,
        }
    }
    pub fn with_props(geom: Geom, props: Props) -> Self {
        Entity { id: 0, props, geom }
    }
    pub fn kind_name(&self) -> &'static str {
        self.geom.kind_name()
    }
}

impl Geom {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Geom::Line { .. } => "Linea",
            Geom::Circle { .. } => "Cerchio",
            Geom::Arc { .. } => "Arco",
            Geom::Polyline { .. } => "Polilinea",
            Geom::Ellipse { .. } => "Ellisse",
            Geom::Spline { .. } => "Spline",
            Geom::Point { .. } => "Punto",
            Geom::Text { .. } => "Testo",
            Geom::MText { .. } => "Testo multilinea",
            Geom::Insert { .. } => "Blocco",
            Geom::Solid { .. } => "Solido 2D",
            Geom::Dim { .. } => "Quota",
            Geom::Hatch { .. } => "Tratteggio",
            Geom::Region { .. } => "Regione",
            Geom::Surface { .. } => "Superficie TIN",
            Geom::Solid3d { .. } => "Solido 3D",
            Geom::AttDef { .. } => "Definizione attributo",
            Geom::Image { .. } => "Immagine raster",
            Geom::Leader { .. } => "Direttrice multipla",
            Geom::Table { .. } => "Tabella",
            Geom::Wipeout { .. } => "Copertura",
            Geom::Viewport { .. } => "Finestra",
        }
    }
    pub fn dxf_name(&self) -> &'static str {
        match self {
            Geom::Line { .. } => "LINE",
            Geom::Circle { .. } => "CIRCLE",
            Geom::Arc { .. } => "ARC",
            Geom::Polyline { .. } => "LWPOLYLINE",
            Geom::Ellipse { .. } => "ELLIPSE",
            Geom::Spline { .. } => "SPLINE",
            Geom::Point { .. } => "POINT",
            Geom::Text { .. } => "TEXT",
            Geom::MText { .. } => "MTEXT",
            Geom::Insert { .. } => "INSERT",
            Geom::Solid { .. } => "SOLID",
            Geom::Dim { .. } => "DIMENSION",
            Geom::Hatch { .. } => "HATCH",
            Geom::Region { .. } => "REGION",
            Geom::Surface { .. } => "TIN",
            Geom::Solid3d { .. } => "3DSOLID",
            Geom::AttDef { .. } => "ATTDEF",
            Geom::Image { .. } => "IMAGE",
            Geom::Leader { .. } => "MULTILEADER",
            Geom::Table { .. } => "ACAD_TABLE",
            Geom::Wipeout { .. } => "WIPEOUT",
            Geom::Viewport { .. } => "VIEWPORT",
        }
    }

    /// Il testo che mostra una definizione di attributo (l'etichetta, o il valore dentro un blocco).
    pub fn attdef_text(&self, value: &str) -> Option<Geom> {
        match self {
            Geom::AttDef {
                p,
                height,
                rot,
                style,
                ..
            } => Some(Geom::Text {
                p: *p,
                align_pt: None,
                height: *height,
                rot: *rot,
                value: value.to_string(),
                style: style.clone(),
                h: HAlign::Left,
                v: VAlign::Baseline,
                width_factor: 1.0,
            }),
            _ => None,
        }
    }

    pub fn line(a: P2, b: P2) -> Geom {
        Geom::Line { a, b }
    }
    pub fn polyline(pts: &[P2], closed: bool) -> Geom {
        Geom::Polyline {
            verts: pts.iter().map(|&p| Vertex { p, bulge: 0.0 }).collect(),
            closed,
            width: 0.0,
        }
    }
    pub fn text(p: P2, height: f64, value: &str) -> Geom {
        Geom::Text {
            p,
            align_pt: None,
            height,
            rot: 0.0,
            value: value.into(),
            style: "Standard".into(),
            h: HAlign::Left,
            v: VAlign::Baseline,
            width_factor: 1.0,
        }
    }

    /// Segmenti di una polilinea: (p_i, p_{i+1}, bulge_i).
    pub fn poly_segments(verts: &[Vertex], closed: bool) -> Vec<(P2, P2, f64)> {
        let n = verts.len();
        let mut out = Vec::new();
        if n < 2 {
            return out;
        }
        let m = if closed { n } else { n - 1 };
        for i in 0..m {
            let a = &verts[i];
            let b = &verts[(i + 1) % n];
            out.push((a.p, b.p, a.bulge));
        }
        out
    }

    /// Lunghezza (per curve) — 0 per il resto.
    pub fn length(&self) -> f64 {
        match self {
            Geom::Line { a, b } => a.dist(*b),
            Geom::Circle { r, .. } => std::f64::consts::TAU * r,
            Geom::Arc { r, a0, a1, .. } => r * sweep_ccw(*a0, *a1),
            Geom::Polyline { verts, closed, .. } => Self::poly_segments(verts, *closed)
                .iter()
                .map(|&(a, b, bu)| match bulge_arc(a, b, bu) {
                    Some((arc, _)) => arc.length(),
                    None => a.dist(b),
                })
                .sum(),
            g @ (Geom::Ellipse { .. } | Geom::Spline { .. }) => {
                let pts = crate::tess::tessellate(g, 0.001);
                pts.iter()
                    .flat_map(|pl| pl.windows(2).map(|w| w[0].dist(w[1])))
                    .sum()
            }
            _ => 0.0,
        }
    }

    /// Area racchiusa (cerchi, polilinee chiuse con archi, ellissi chiuse).
    pub fn area(&self) -> Option<f64> {
        match self {
            Geom::Circle { r, .. } => Some(std::f64::consts::PI * r * r),
            Geom::Polyline {
                verts,
                closed: true,
                ..
            } => {
                let pts: Vec<P2> = verts.iter().map(|v| v.p).collect();
                let mut a = poly_area(&pts);
                // correzione dei segmenti circolari
                for (p, q, b) in Self::poly_segments(verts, true) {
                    if let Some((arc, _)) = bulge_arc(p, q, b) {
                        let th = arc.sweep();
                        let seg = arc.r * arc.r / 2.0 * (th - th.sin());
                        a += if b > 0.0 { seg } else { -seg };
                    }
                }
                Some(a.abs())
            }
            Geom::Ellipse {
                major,
                ratio,
                t0,
                t1,
                ..
            } if (sweep_ccw(*t0, *t1) - std::f64::consts::TAU).abs() < 1e-9 => {
                Some(std::f64::consts::PI * major.len() * major.len() * ratio)
            }
            _ => None,
        }
    }
}
