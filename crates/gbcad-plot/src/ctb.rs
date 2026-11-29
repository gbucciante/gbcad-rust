//! Tabelle degli stili di stampa (CTB dipendenti dal colore, STB denominati) e vecchie
//! configurazioni di penna (PCP): per ogni colore ACI, il colore e lo spessore con cui si stampa.
//!
//! I file CTB/STB di AutoCAD sono un'intestazione di testo ("PIAFILEVERSION_2.0,CTBVER1,compress")
//! seguita da dati zlib: dentro c'è un albero di testo `chiave=valore` con le parentesi graffe.

use gbcad_core::color::aci_rgb;

/// Come si stampa un colore.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pen {
    /// colore di stampa; None = quello dell'oggetto
    pub rgb: Option<[u8; 3]>,
    /// converti in scala di grigi
    pub gray: bool,
    /// spessore in mm; None = quello dell'oggetto
    pub width: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PenTable {
    /// nome del file (per esempio "monochrome.ctb")
    pub name: String,
    pub desc: String,
    /// true = tabella con stili denominati (STB): gli oggetti di GB-CAD non hanno uno stile assegnato
    pub named: bool,
    /// indice = colore ACI (0 non si usa)
    pub pens: Vec<Option<Pen>>,
    /// nomi degli stili, per le tabelle STB
    pub style_names: Vec<String>,
    /// stili con retinatura sotto il 100%, che non si applica
    pub screened: usize,
}

/// Spessori standard, nell'ordine in cui le tabelle li numerano.
pub const LW_STD: [f64; 26] = [
    0.0, 0.05, 0.09, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50, 0.53, 0.60, 0.65,
    0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40, 1.58, 2.00, 2.11,
];

impl PenTable {
    fn empty(name: &str) -> Self {
        PenTable {
            name: name.into(),
            desc: String::new(),
            named: false,
            pens: vec![None; 256],
            style_names: vec![],
            screened: 0,
        }
    }

    /// monochrome.ctb: tutto nero.
    pub fn monochrome() -> Self {
        let mut t = Self::empty("monochrome.ctb");
        t.desc = "Tutti i colori in nero".into();
        for p in t.pens.iter_mut().skip(1) {
            *p = Some(Pen {
                rgb: Some([0, 0, 0]),
                ..Default::default()
            });
        }
        t
    }

    /// grayscale.ctb: i colori diventano grigi.
    pub fn grayscale() -> Self {
        let mut t = Self::empty("grayscale.ctb");
        t.desc = "Colori convertiti in scala di grigi".into();
        for p in t.pens.iter_mut().skip(1) {
            *p = Some(Pen {
                gray: true,
                ..Default::default()
            });
        }
        t
    }

    /// Le tabelle che ci sono sempre, come quelle installate con AutoCAD.
    pub fn builtin() -> Vec<PenTable> {
        vec![Self::monochrome(), Self::grayscale()]
    }

    pub fn pen(&self, aci: u8) -> Option<&Pen> {
        if self.named {
            return None;
        }
        self.pens.get(aci as usize).and_then(|p| p.as_ref())
    }

    /// Colore di stampa di un oggetto di colore `rgb` (indice ACI `aci`, se lo ha).
    pub fn apply_rgb(&self, aci: Option<u8>, rgb: [u8; 3]) -> [u8; 3] {
        let Some(p) = aci.and_then(|a| self.pen(a)) else {
            return rgb;
        };
        let c = p.rgb.unwrap_or(rgb);
        if p.gray {
            let l = (0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64).round() as u8;
            [l, l, l]
        } else {
            c
        }
    }

    pub fn apply_width(&self, aci: Option<u8>, w: f64) -> f64 {
        aci.and_then(|a| self.pen(a))
            .and_then(|p| p.width)
            .unwrap_or(w)
    }

    /// Legge un file .ctb, .stb o .pcp/.pc2 (testo).
    pub fn read(bytes: &[u8], name: &str) -> Result<PenTable, String> {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(80)]).to_uppercase();
        if head.contains("PIAFILEVERSION") {
            let text =
                inflate_pia(bytes).ok_or_else(|| "dati compressi non leggibili".to_string())?;
            let mut t = Self::from_tree(&text, name);
            if head.contains("STBVER") {
                t.named = true;
            }
            return Ok(t);
        }
        let text: String = bytes.iter().map(|&b| b as char).collect();
        if text.contains("plot_style") {
            return Ok(Self::from_tree(&text, name));
        }
        if text
            .chars()
            .take(4000)
            .any(|c| (c as u32) < 9 || (14..32).contains(&(c as u32)))
        {
            return Err("file binario non riconosciuto".into());
        }
        let t = Self::from_pcp(&text, name);
        if t.pens.iter().all(|p| p.is_none()) {
            return Err("nessuna assegnazione di penna trovata".into());
        }
        Ok(t)
    }

    fn from_tree(text: &str, name: &str) -> PenTable {
        let root = tree(text);
        let mut t = Self::empty(name);
        t.desc = root
            .get("description")
            .and_then(Node::val)
            .unwrap_or_default()
            .to_string();
        let mut lw: Vec<f64> = vec![];
        if let Some(Node::Obj(tab)) = root.get("custom_lineweight_table") {
            for (k, v) in tab {
                if let (Ok(i), Some(x)) = (
                    k.parse::<usize>(),
                    v.val().and_then(|s| s.parse::<f64>().ok()),
                ) {
                    if lw.len() <= i {
                        lw.resize(i + 1, 0.0);
                    }
                    lw[i] = x;
                }
            }
        }
        let table: &[f64] = if lw.is_empty() { &LW_STD } else { &lw };
        let Some(Node::Obj(ps)) = root.get("plot_style") else {
            return t;
        };
        let mut all_color_names = true;
        for (k, s) in ps {
            let (Ok(num), Node::Obj(_)) = (k.parse::<usize>(), s) else {
                continue;
            };
            let get = |key: &str| {
                s.get(key)
                    .and_then(Node::val)
                    .unwrap_or_default()
                    .to_string()
            };
            let sname = {
                let n = get("name");
                if n.is_empty() {
                    get("localized_name")
                } else {
                    n
                }
            };
            let color_name = sname
                .to_ascii_lowercase()
                .strip_prefix("color")
                .map(|r| r.trim_start_matches(['_', ' ']).parse::<usize>().ok())
                .flatten();
            if color_name.is_none() {
                all_color_names = false;
            }
            t.style_names.push(sname.clone());
            let aci = color_name.unwrap_or(num + 1);
            let pol: i64 = get("color_policy").parse().unwrap_or(0);
            let mut pen = Pen {
                gray: pol & 2 != 0,
                ..Default::default()
            };
            if let Ok(c) = get("color").parse::<i64>() {
                let u = c as u32;
                // -1 e 0xC3FFFFFF = "usa il colore dell'oggetto"
                if c != -1 && u != 0xC3FF_FFFF {
                    pen.rgb = Some(if u >> 24 == 0xC2 {
                        aci_rgb((u & 0xFF) as u8)
                    } else {
                        [(u >> 16) as u8, (u >> 8) as u8, u as u8]
                    });
                }
            }
            let li: usize = get("lineweight").parse().unwrap_or(0);
            if li > 0 {
                if let Some(&w) = table.get(li - 1) {
                    if w > 0.0 {
                        pen.width = Some(w);
                    }
                }
            }
            if get("screen").parse::<f64>().is_ok_and(|s| s < 100.0) {
                t.screened += 1;
            }
            if (1..=255).contains(&aci) && pen != Pen::default() {
                t.pens[aci] = Some(pen);
            }
        }
        t.named = !ps.is_empty() && !all_color_names;
        t
    }

    /// Configurazione di penna di testo (PCP/PC2 di AutoCAD R12-R14): righe con COLOR, PEN, WIDTH.
    fn from_pcp(text: &str, name: &str) -> PenTable {
        let mut t = Self::empty(name);
        let inch = text.lines().any(|l| {
            let u = l.to_uppercase();
            (u.starts_with("UNITS") || u.starts_with("PLOTUNITS"))
                && (u.contains("INCH") || u.split(['=', ' ']).any(|w| w == "I" || w == "IN"))
        });
        let uf = if inch { 25.4 } else { 1.0 };
        for l in text.lines() {
            let u = l.to_uppercase();
            if !(u.contains("COLOR") || u.contains("COLOUR"))
                || !(u.contains("PEN") || u.contains("WIDTH"))
            {
                continue;
            }
            let field = |k: &str| -> Option<f64> {
                let i = u.find(k)? + k.len();
                let rest = u[i..].trim_start_matches(|c: char| c == ' ' || c == '=' || c == ':');
                let end = rest
                    .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                    .unwrap_or(rest.len());
                rest[..end].parse().ok()
            };
            let Some(c) = field("COLOUR").or_else(|| field("COLOR")) else {
                continue;
            };
            if !(1.0..=255.0).contains(&c) {
                continue;
            }
            let w = field("WIDTH").filter(|w| *w > 0.0).map(|w| w * uf);
            if w.is_some() {
                t.pens[c as usize] = Some(Pen {
                    width: w,
                    ..Default::default()
                });
            }
        }
        t.desc = "Configurazione di penna (PCP)".into();
        t
    }

    /// Righe di riepilogo per la finestra di stampa.
    pub fn summary(&self) -> Vec<String> {
        let mut out = vec![];
        if !self.desc.is_empty() {
            out.push(format!("Descrizione: {}", self.desc));
        }
        if self.named {
            out.push("Tabella con stili denominati (STB): gli oggetti di GB-CAD non hanno uno stile di stampa assegnato, quindi non si applica.".into());
            let mut s: Vec<&str> = self
                .style_names
                .iter()
                .map(String::as_str)
                .filter(|s| !s.is_empty())
                .take(12)
                .collect();
            if self.style_names.len() > 12 {
                s.push("…");
            }
            out.push(format!("Stili nel file: {}", s.join(", ")));
            return out;
        }
        let pens: Vec<&Pen> = self.pens.iter().flatten().collect();
        let nw = pens.iter().filter(|p| p.width.is_some()).count();
        let nc = pens.iter().filter(|p| p.rgb.is_some()).count();
        let nb = pens.iter().filter(|p| p.rgb == Some([0, 0, 0])).count();
        let ng = pens.iter().filter(|p| p.gray).count();
        out.push(if nw > 0 {
            format!("Spessori di stampa assegnati: {nw} colori")
        } else {
            "Ogni oggetto tiene il suo spessore".into()
        });
        if nc > 0 {
            out.push(format!(
                "Colori di stampa assegnati: {nc}{}",
                if nb > 0 {
                    format!(", di cui {nb} in nero")
                } else {
                    String::new()
                }
            ));
        }
        if ng > 0 {
            out.push(format!("Colori convertiti in grigio: {ng}"));
        }
        if self.screened > 0 {
            out.push(format!(
                "Nota: {} stili usano una retinatura sotto il 100%, che GB-CAD non applica.",
                self.screened
            ));
        }
        out
    }
}

/// Trova e decomprime i dati zlib dopo l'intestazione PIAFILEVERSION.
fn inflate_pia(b: &[u8]) -> Option<String> {
    for i in 20..b.len().saturating_sub(2).min(240) {
        if b[i] != 0x78 {
            continue;
        }
        if let Ok(out) = miniz_oxide::inflate::decompress_to_vec_zlib(&b[i..]) {
            let t: String = out.iter().map(|&c| c as char).collect();
            if t.contains("plot_style")
                || t.contains("custom_lineweight_table")
                || t.contains("description")
            {
                return Some(t);
            }
        }
    }
    None
}

/// Comprime un albero di testo nel formato dei file CTB (per le prove e per salvare tabelle).
pub fn pia_file(kind: &str, text: &str) -> Vec<u8> {
    let data: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let mut out = format!(
        "PIAFILEVERSION_2.0,{}VER1,compress\r\npmzlibcodec",
        kind.to_uppercase()
    )
    .into_bytes();
    out.resize(60, 0);
    out.extend_from_slice(&z);
    out
}

#[derive(Debug)]
enum Node {
    Val(String),
    Obj(Vec<(String, Node)>),
}

impl Node {
    fn val(&self) -> Option<&str> {
        match self {
            Node::Val(s) => Some(s),
            Node::Obj(_) => None,
        }
    }
    fn get(&self, k: &str) -> Option<&Node> {
        match self {
            Node::Obj(v) => v.iter().find(|(n, _)| n == k).map(|(_, n)| n),
            Node::Val(_) => None,
        }
    }
}

fn tree(text: &str) -> Node {
    let mut stack: Vec<(String, Vec<(String, Node)>)> = vec![(String::new(), vec![])];
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() {
            continue;
        }
        if l == "}" {
            if stack.len() > 1 {
                let (k, v) = stack.pop().unwrap();
                stack.last_mut().unwrap().1.push((k, Node::Obj(v)));
            }
            continue;
        }
        if let Some(k) = l.strip_suffix('{') {
            let k = k.trim().trim_end_matches('=').trim();
            stack.push((k.to_string(), vec![]));
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let v = v.trim();
            let v = v.strip_prefix('"').unwrap_or(v);
            let v = v.strip_suffix('"').unwrap_or(v);
            stack
                .last_mut()
                .unwrap()
                .1
                .push((k.trim().to_string(), Node::Val(v.to_string())));
        }
    }
    while stack.len() > 1 {
        let (k, v) = stack.pop().unwrap();
        stack.last_mut().unwrap().1.push((k, Node::Obj(v)));
    }
    Node::Obj(stack.pop().unwrap().1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTB: &str = "description=\"Prova\"\naci_table_available=TRUE\nscale_factor=1.0\napply_factor=FALSE\nplot_style{\n 0{\n  name=\"Color_1\"\n  color=-1023410176\n  color_policy=1\n  lineweight=8\n  screen=100\n }\n 1{\n  name=\"Color_2\"\n  color=-1006632961\n  color_policy=3\n  lineweight=0\n  screen=50\n }\n 2{\n  name=\"Color_3\"\n  color=-1006632961\n  color_policy=1\n  lineweight=255\n }\n}\ncustom_lineweight_table{\n 0=0.0\n 1=0.05\n 2=0.09\n 3=0.10\n 4=0.13\n 5=0.15\n 6=0.18\n 7=0.20\n 8=0.25\n}\n";

    #[test]
    fn legge_un_ctb_compresso() {
        let b = pia_file("ctb", CTB);
        let t = PenTable::read(&b, "prova.ctb").unwrap();
        assert!(!t.named);
        assert_eq!(t.desc, "Prova");
        // colore 1: nero, spessore della voce 8 dell'elenco (0.20)
        assert_eq!(
            t.pens[1],
            Some(Pen {
                rgb: Some([0, 0, 0]),
                gray: false,
                width: Some(0.20)
            })
        );
        // colore 2: colore dell'oggetto in grigio
        assert_eq!(
            t.pens[2],
            Some(Pen {
                rgb: None,
                gray: true,
                width: None
            })
        );
        // colore 3: tutto come l'oggetto
        assert_eq!(t.pens[3], None);
        assert_eq!(t.screened, 1);
        assert_eq!(t.apply_rgb(Some(2), [255, 0, 0]), [76, 76, 76]);
        assert_eq!(t.apply_width(Some(1), 0.5), 0.20);
        assert_eq!(t.apply_width(Some(5), 0.5), 0.5);
    }

    #[test]
    fn stb_e_pcp() {
        let stb = "plot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n }\n 1{\n  name=\"Spesso\"\n  lineweight=10\n }\n}\n";
        let t = PenTable::read(&pia_file("stb", stb), "x.stb").unwrap();
        assert!(t.named);
        assert!(t.pen(1).is_none());
        let pcp = "; configurazione\nUNITS=MM\nCOLOR=1 PEN=1 WIDTH=0.5\nCOLOR=3 PEN=2 WIDTH=0.25\n";
        let t = PenTable::read(pcp.as_bytes(), "x.pcp").unwrap();
        assert_eq!(t.apply_width(Some(1), 0.1), 0.5);
        assert_eq!(t.apply_width(Some(3), 0.1), 0.25);
        assert!(PenTable::monochrome().apply_rgb(Some(4), [0, 255, 255]) == [0, 0, 0]);
    }
}
