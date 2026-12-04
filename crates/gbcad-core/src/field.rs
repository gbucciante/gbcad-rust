//! Campi (CAMPO / FIELD) e formule delle tabelle, come in AutoCAD.
//!
//! Un campo è un codice dentro un testo, scritto come in AutoCAD:
//!
//! - `%<\AcVar Date \f "dd/MM/yyyy">%` data di oggi (anche `SaveDate`, `PlotDate`, `CreateDate`)
//! - `%<\AcVar Filename \f "%fn2">%` nome del disegno (`%fn0` percorso e nome, `%fn1` solo
//!   percorso, `%fn2` nome con estensione, `%fn6` nome senza estensione)
//! - `%<\AcVar ctab>%` nome del layout dove sta il testo, `%<\AcVar Title>%`, `Author`,
//!   `Subject`, `Keywords`, `Comments`, `LastSavedBy`, `RevisionNumber` (PROPRIETADISEGNO) e
//!   `%<\AcVar CustomDP.Nome>%` per le proprietà personalizzate; ogni altro nome è una variabile
//!   di sistema (`%<\AcVar dwgname>%`, `%<\AcVar ltscale>%`…)
//! - `%<\AcObjProp Object(%<\_ObjId 12>%).Area \f "%lu2%pr2">%` proprietà di un oggetto
//!   (`Area`, `Length`, `Radius`, `Diameter`, `Layer`, `Name`, `StandardScale`, `CustomScale`)
//! - `%<\AcSm SheetNumber>%`, `SheetTitle`, `SheetSet.Name` (gruppo di fogli)
//! - `%<\AcExpr (Sum(A1:A3)*2) \f "%lu2%pr2">%` formula (nelle tabelle con i riferimenti
//!   alle celle; fuori dalle tabelle solo numeri)
//!
//! Il testo dell'oggetto tiene il valore già calcolato, così lo vedono il disegno, la stampa e i
//! file; il codice resta da parte in [`crate::Document::fields`] e si ricalcola a ogni comando,
//! all'apertura, al salvataggio e alla stampa (come FIELDEVAL di AutoCAD). Un valore che non si può
//! calcolare si mostra `####`.

use crate::document::Document;
use crate::entity::{EntityId, Geom};

/// Codice d'inizio di un campo.
pub const OPEN: &str = "%<\\";

/// Testo che si mostra quando il campo non si può calcolare.
pub const INVALID: &str = "####";

/// Il testo contiene almeno un campo.
pub fn has_field(s: &str) -> bool {
    s.contains(OPEN)
}

/// Proprietà del disegno (PROPRIETADISEGNO / DWGPROPS).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DwgProps {
    pub title: String,
    pub subject: String,
    pub author: String,
    pub keywords: String,
    pub comments: String,
    pub last_saved_by: String,
    pub revision: String,
    /// proprietà personalizzate (nome, valore)
    pub custom: Vec<(String, String)>,
}

impl DwgProps {
    pub fn is_empty(&self) -> bool {
        *self == DwgProps::default()
    }
    pub fn get(&self, name: &str) -> Option<String> {
        let n = name.to_ascii_lowercase();
        Some(match n.as_str() {
            "title" | "titolo" => self.title.clone(),
            "subject" | "oggetto" => self.subject.clone(),
            "author" | "autore" => self.author.clone(),
            "keywords" | "parolechiave" => self.keywords.clone(),
            "comments" | "commenti" => self.comments.clone(),
            "lastsavedby" => self.last_saved_by.clone(),
            "revisionnumber" | "revisione" => self.revision.clone(),
            _ => {
                let k = n.strip_prefix("customdp.").unwrap_or(&n);
                return self.custom.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone());
            }
        })
    }
}

/// Il foglio di un gruppo di fogli a cui appartiene il layout del testo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetInfo {
    pub set_name: String,
    pub number: String,
    pub title: String,
    /// descrizione del gruppo, numero totale dei fogli
    pub set_desc: String,
    pub count: usize,
}

/// Dati che il calcolo dei campi prende dall'esterno del documento.
#[derive(Clone, Debug, Default)]
pub struct FieldInfo {
    /// percorso completo del disegno (None = mai salvato)
    pub file: Option<String>,
    /// secondi dal 1970 (UTC)
    pub now: i64,
    pub save_date: Option<i64>,
    pub plot_date: Option<i64>,
    pub create_date: Option<i64>,
    /// scarto dell'ora locale dall'UTC, in secondi
    pub tz: i64,
    /// fogli del gruppo di fogli aperto: (indice del layout nel disegno, foglio)
    pub sheets: Vec<(usize, SheetInfo)>,
    /// variabili di sistema già calcolate (nome in minuscolo, valore)
    pub vars: Vec<(String, String)>,
}

/// Dove sta il testo del campo: per `ctab` e per i fogli.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    Model,
    Layout(usize),
    Block,
}

/* ---------------- divisione del testo in pezzi ---------------- */

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Field(String),
}

/// Divide un testo in parti normali e codici di campo (`%<\...>%`, anche annidati).
pub fn split(s: &str) -> Vec<Piece> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut lit = String::new();
    let mut i = 0;
    while i < b.len() {
        if s[i..].starts_with(OPEN) {
            // fine del campo: il ">%" che chiude il livello giusto
            let mut depth = 0;
            let mut j = i;
            let mut end = None;
            let mut in_q = false;
            while j < b.len() {
                if b[j] == b'"' {
                    in_q = !in_q;
                }
                if !in_q && s[j..].starts_with("%<") {
                    depth += 1;
                    j += 2;
                    continue;
                }
                if !in_q && s[j..].starts_with(">%") {
                    depth -= 1;
                    j += 2;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                    continue;
                }
                j += 1;
            }
            match end {
                Some(e) => {
                    if !lit.is_empty() {
                        out.push(Piece::Text(std::mem::take(&mut lit)));
                    }
                    out.push(Piece::Field(s[i + 3..e - 2].to_string()));
                    i = e;
                }
                None => {
                    lit.push_str(&s[i..]);
                    break;
                }
            }
        } else {
            let c = s[i..].chars().next().unwrap();
            lit.push(c);
            i += c.len_utf8();
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Text(lit));
    }
    out
}

/// Un codice di campo già diviso: tipo (AcVar, AcObjProp…), argomento e formato.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub kind: String,
    pub arg: String,
    pub fmt: String,
}

/// Legge il corpo di un campo (senza `%<\` e `>%`).
pub fn parse_code(body: &str) -> Code {
    let body = body.trim();
    let (kind, rest) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
    let mut rest = rest.trim().to_string();
    let mut fmt = String::new();
    // il formato è l'ultimo \f "..." fuori dai campi annidati
    if let Some(k) = find_top(&rest, "\\f") {
        let f = rest[k + 2..].trim();
        fmt = f.trim_matches('"').to_string();
        if let (Some(a), Some(z)) = (f.find('"'), f.rfind('"')) {
            if z > a {
                fmt = f[a + 1..z].to_string();
            }
        }
        rest = rest[..k].trim().to_string();
    }
    Code { kind: kind.to_string(), arg: rest, fmt }
}

fn find_top(s: &str, pat: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut found = None;
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with("%<") {
            depth += 1;
            i += 2;
            continue;
        }
        if s[i..].starts_with(">%") {
            depth -= 1;
            i += 2;
            continue;
        }
        if depth == 0 && s[i..].starts_with(pat) {
            found = Some(i);
        }
        i += s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    found
}

/// Scrive un campo pronto da mettere in un testo.
pub fn code(kind: &str, arg: &str, fmt: &str) -> String {
    if fmt.is_empty() {
        format!("%<\\{kind} {arg}>%")
    } else {
        format!("%<\\{kind} {arg} \\f \"{fmt}\">%")
    }
}

/// Campo di una proprietà di un oggetto.
pub fn obj_code(id: EntityId, prop: &str, fmt: &str) -> String {
    code("AcObjProp", &format!("Object(%<\\_ObjId {id}>%).{prop}"), fmt)
}

/* ---------------- date ---------------- */

const MESI: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const GIORNI: [&str; 7] = ["giovedì", "venerdì", "sabato", "domenica", "lunedì", "martedì", "mercoledì"];

/// Anno, mese, giorno, ore, minuti, secondi, giorno della settimana (0 = giovedì 1/1/1970).
pub fn civil(t: i64) -> (i64, i64, i64, i64, i64, i64, usize) {
    let (days, sec) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    (y, m, d, sec / 3600, sec % 3600 / 60, sec % 60, days.rem_euclid(7) as usize)
}

/// Data nel formato di AutoCAD (`dd/MM/yyyy`, `d MMMM yyyy`, `HH:mm`…), con i nomi in italiano.
pub fn format_date(t: i64, fmt: &str) -> String {
    let fmt = if fmt.trim().is_empty() || fmt.starts_with('%') { "dd/MM/yyyy" } else { fmt };
    let (y, mo, d, h, mi, s, wd) = civil(t);
    let b: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let mut n = 1;
        while i + n < b.len() && b[i + n] == c {
            n += 1;
        }
        let cap = |s: &str| {
            let mut cs = s.chars();
            cs.next().map(|f| f.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default()
        };
        match c {
            'y' => out += &if n <= 2 { format!("{:02}", y % 100) } else { format!("{y}") },
            'M' => {
                out += &match n {
                    1 => mo.to_string(),
                    2 => format!("{mo:02}"),
                    3 => cap(&MESI[(mo - 1) as usize][..3]),
                    _ => MESI[(mo - 1) as usize].to_string(),
                }
            }
            'd' => {
                out += &match n {
                    1 => d.to_string(),
                    2 => format!("{d:02}"),
                    3 => cap(&GIORNI[wd].chars().take(3).collect::<String>()),
                    _ => GIORNI[wd].to_string(),
                }
            }
            'H' => out += &if n == 1 { h.to_string() } else { format!("{h:02}") },
            'h' => {
                let h12 = if h % 12 == 0 { 12 } else { h % 12 };
                out += &if n == 1 { h12.to_string() } else { format!("{h12:02}") }
            }
            'm' => out += &if n == 1 { mi.to_string() } else { format!("{mi:02}") },
            's' => out += &if n == 1 { s.to_string() } else { format!("{s:02}") },
            't' => out += if h < 12 { "AM" } else { "PM" },
            _ => {
                for _ in 0..n {
                    out.push(c);
                }
            }
        }
        i += n;
    }
    out
}

/* ---------------- numeri ---------------- */

/// Numero con il formato di AutoCAD: `%prN` decimali, `%ct8[f]` fattore di conversione,
/// `%ps[prima,dopo]` prefisso e suffisso, `%ds44` virgola decimale, `%th46` separatore migliaia.
pub fn format_number(v: f64, fmt: &str) -> String {
    let mut prec: usize = 2;
    let mut factor = 1.0;
    let (mut pre, mut suf) = (String::new(), String::new());
    let mut dec = '.';
    let mut th: Option<char> = None;
    let mut rest = fmt;
    while let Some(k) = rest.find('%') {
        rest = &rest[k + 1..];
        if let Some(r) = rest.strip_prefix("pr") {
            let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
            prec = digits.parse().unwrap_or(2).min(8);
        } else if let Some(r) = rest.strip_prefix("ct8[") {
            if let Some(z) = r.find(']') {
                factor = r[..z].trim().parse().unwrap_or(1.0);
            }
        } else if let Some(r) = rest.strip_prefix("ps[") {
            if let Some(z) = r.find(']') {
                let (a, b) = r[..z].split_once(',').unwrap_or((&r[..z], ""));
                pre = a.to_string();
                suf = b.to_string();
            }
        } else if let Some(r) = rest.strip_prefix("ds") {
            let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
            dec = digits.parse::<u32>().ok().and_then(char::from_u32).unwrap_or('.');
        } else if let Some(r) = rest.strip_prefix("th") {
            let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
            th = digits.parse::<u32>().ok().and_then(char::from_u32);
        }
    }
    let v = v * factor;
    let s = format!("{:.*}", prec, v);
    let (int, frac) = s.split_once('.').map(|(a, b)| (a.to_string(), Some(b.to_string()))).unwrap_or((s.clone(), None));
    let int = match th {
        Some(t) => {
            let (neg, digits) = int.strip_prefix('-').map(|d| (true, d)).unwrap_or((false, int.as_str()));
            let mut g = String::new();
            for (k, c) in digits.chars().enumerate() {
                if k > 0 && (digits.len() - k) % 3 == 0 {
                    g.push(t);
                }
                g.push(c);
            }
            if neg {
                format!("-{g}")
            } else {
                g
            }
        }
        None => int,
    };
    let num = match frac {
        Some(f) => format!("{int}{dec}{f}"),
        None => int,
    };
    format!("{pre}{num}{suf}")
}

/// Testo con il formato maiuscole/minuscole di AutoCAD (`%tc1` maiuscolo, `%tc2` minuscolo,
/// `%tc3` iniziale maiuscola, `%tc4` ogni parola con l'iniziale maiuscola).
pub fn format_text(s: &str, fmt: &str) -> String {
    if fmt.contains("%tc1") {
        s.to_uppercase()
    } else if fmt.contains("%tc2") {
        s.to_lowercase()
    } else if fmt.contains("%tc3") {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
    } else if fmt.contains("%tc4") {
        s.split(' ')
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        s.to_string()
    }
}

/* ---------------- formule ---------------- */

/// Le celle di una tabella viste da una formula (riga e colonna da 0).
pub trait Cells {
    fn cell(&self, row: usize, col: usize) -> Option<f64>;
}

struct NoCells;
impl Cells for NoCells {
    fn cell(&self, _: usize, _: usize) -> Option<f64> {
        None
    }
}

/// Riferimento di cella "B3" → (riga 2, colonna 1).
pub fn cell_ref(s: &str) -> Option<(usize, usize)> {
    let s = s.trim().trim_start_matches('$');
    let letters: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits = s[letters.len()..].trim_start_matches('$');
    if letters.is_empty() || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut col = 0usize;
    for c in letters.to_ascii_uppercase().chars() {
        col = col * 26 + (c as usize - 'A' as usize + 1);
    }
    let row: usize = digits.parse().ok()?;
    (row >= 1).then(|| (row - 1, col - 1))
}

/// Nome di cella da riga e colonna (da 0): (2, 1) → "B3".
pub fn cell_name(row: usize, col: usize) -> String {
    let mut c = col + 1;
    let mut s = String::new();
    while c > 0 {
        let r = (c - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        c = (c - 1) / 26;
    }
    format!("{s}{}", row + 1)
}

/// Calcola una formula: + - * / ^, parentesi, celle (A1), intervalli (A1:B3) e le funzioni
/// Sum/Somma, Average/Media, Count/Conta, Min, Max, Abs, Sqrt/Radq, Round/Arrotonda, Pi.
pub fn eval_expr(expr: &str, cells: &dyn Cells) -> Option<f64> {
    let toks = lex(expr)?;
    let mut p = Parser { t: &toks, i: 0, cells };
    let v = p.sum()?;
    (p.i == toks.len() && v.is_finite()).then_some(v)
}

/// Calcola una formula senza tabella.
pub fn eval_plain(expr: &str) -> Option<f64> {
    eval_expr(expr, &NoCells)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Op(char),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let b: Vec<char> = s.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.' || ((b[i] == 'e' || b[i] == 'E') && b.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '-' || *d == '+'))) {
                if b[i] == 'e' || b[i] == 'E' {
                    i += 1;
                }
                i += 1;
            }
            v.push(Tok::Num(b[st..i].iter().collect::<String>().parse().ok()?));
        } else if c.is_alphabetic() || c == '$' || c == '_' {
            let st = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '$' || b[i] == '_') {
                i += 1;
            }
            v.push(Tok::Id(b[st..i].iter().collect()));
        } else if "+-*/^(),:;".contains(c) {
            v.push(Tok::Op(if c == ';' { ',' } else { c }));
            i += 1;
        } else {
            return None;
        }
    }
    Some(v)
}

struct Parser<'a> {
    t: &'a [Tok],
    i: usize,
    cells: &'a dyn Cells,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Op(c)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.prod()?;
        loop {
            if self.eat('+') {
                v += self.prod()?;
            } else if self.eat('-') {
                v -= self.prod()?;
            } else {
                return Some(v);
            }
        }
    }
    fn prod(&mut self) -> Option<f64> {
        let mut v = self.pow()?;
        loop {
            if self.eat('*') {
                v *= self.pow()?;
            } else if self.eat('/') {
                let d = self.pow()?;
                if d == 0.0 {
                    return None;
                }
                v /= d;
            } else {
                return Some(v);
            }
        }
    }
    fn pow(&mut self) -> Option<f64> {
        let b = self.unary()?;
        if self.eat('^') {
            let e = self.pow()?;
            return Some(b.powf(e));
        }
        Some(b)
    }
    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.atom()
    }
    /// Argomenti di una funzione: numeri o intervalli di celle, tutti appiattiti.
    fn args(&mut self) -> Option<Vec<f64>> {
        let mut out = vec![];
        if self.eat(')') {
            return Some(out);
        }
        loop {
            // intervallo A1:B3
            if let (Some(Tok::Id(a)), Some(Tok::Op(':')), Some(Tok::Id(b))) = (self.t.get(self.i), self.t.get(self.i + 1), self.t.get(self.i + 2)) {
                let ((r0, c0), (r1, c1)) = (cell_ref(a)?, cell_ref(b)?);
                for r in r0.min(r1)..=r0.max(r1) {
                    for c in c0.min(c1)..=c0.max(c1) {
                        if let Some(v) = self.cells.cell(r, c) {
                            out.push(v);
                        }
                    }
                }
                self.i += 3;
            } else {
                out.push(self.sum()?);
            }
            if self.eat(')') {
                return Some(out);
            }
            if !self.eat(',') {
                return None;
            }
        }
    }
    fn atom(&mut self) -> Option<f64> {
        match self.peek()?.clone() {
            Tok::Num(n) => {
                self.i += 1;
                Some(n)
            }
            Tok::Op('(') => {
                self.i += 1;
                let v = self.sum()?;
                self.eat(')').then_some(v)
            }
            Tok::Id(id) => {
                self.i += 1;
                if self.eat('(') {
                    let a = self.args()?;
                    let f = id.to_ascii_lowercase();
                    return match f.as_str() {
                        "sum" | "somma" => Some(a.iter().sum()),
                        "average" | "media" => (!a.is_empty()).then(|| a.iter().sum::<f64>() / a.len() as f64),
                        "count" | "conta" => Some(a.len() as f64),
                        "min" => a.iter().copied().reduce(f64::min),
                        "max" => a.iter().copied().reduce(f64::max),
                        "abs" => a.first().map(|v| v.abs()),
                        "sqrt" | "radq" => a.first().filter(|v| **v >= 0.0).map(|v| v.sqrt()),
                        "round" | "arrotonda" => {
                            let d = a.get(1).copied().unwrap_or(0.0).clamp(0.0, 10.0) as i32;
                            a.first().map(|v| (v * 10f64.powi(d)).round() / 10f64.powi(d))
                        }
                        "pi" => Some(std::f64::consts::PI),
                        _ => None,
                    };
                }
                if id.eq_ignore_ascii_case("pi") {
                    return Some(std::f64::consts::PI);
                }
                let (r, c) = cell_ref(&id)?;
                self.cells.cell(r, c)
            }
            _ => None,
        }
    }
}

/// Numero letto da una cella ("1.250,5 m²" → 1250.5 non si tenta: si prende il primo numero, con
/// la virgola come separatore decimale se non c'è il punto).
pub fn cell_number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let st = s.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.')?;
    let num: String = s[st..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-').collect();
    let num = if num.contains('.') { num.replace(',', "") } else { num.replace(',', ".") };
    num.parse().ok()
}

/* ---------------- calcolo dei campi di un testo ---------------- */

/// Tutto quello che serve per calcolare un campo.
pub struct Env<'a> {
    pub doc: &'a Document,
    pub info: &'a FieldInfo,
    pub at: Where,
    pub cells: Option<&'a dyn Cells>,
}

impl Env<'_> {
    fn time(&self, t: i64) -> i64 {
        t + self.info.tz
    }

    /// Valore di un campo (None = non calcolabile).
    pub fn eval(&self, body: &str) -> Option<String> {
        let c = parse_code(body);
        match c.kind.to_ascii_lowercase().as_str() {
            "acvar" => self.var(&c.arg, &c.fmt),
            "acobjprop" => self.obj(&c.arg, &c.fmt),
            "acsm" => self.sheet(&c.arg, &c.fmt),
            "acexpr" => {
                let e = c.arg.trim();
                let v = eval_expr(e, self.cells.unwrap_or(&NoCells))?;
                Some(format_number(v, &c.fmt))
            }
            _ => None,
        }
    }

    fn var(&self, name: &str, fmt: &str) -> Option<String> {
        let n = name.trim();
        let low = n.to_ascii_lowercase();
        let date = |t: Option<i64>| t.map(|t| format_date(self.time(t), fmt));
        Some(match low.as_str() {
            "date" => format_date(self.time(self.info.now), fmt),
            "savedate" => return date(self.info.save_date),
            "plotdate" => return date(self.info.plot_date),
            "createdate" => return date(self.info.create_date.or(Some(self.info.now))),
            "filename" => {
                let f = self.info.file.clone().unwrap_or_else(|| "Disegno1.dwg".into());
                let p = std::path::Path::new(&f);
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let dir = p.parent().map(|s| s.display().to_string()).unwrap_or_default();
                let v = if fmt.contains("%fn0") {
                    f.clone()
                } else if fmt.contains("%fn1") {
                    dir
                } else if fmt.contains("%fn6") || fmt.contains("%fn7") {
                    stem
                } else {
                    name
                };
                format_text(&v, fmt)
            }
            "ctab" => match self.at {
                Where::Model => "Modello".into(),
                Where::Layout(i) => self.doc.layouts.get(i).map(|l| l.name.clone())?,
                Where::Block => return None,
            },
            _ => {
                if let Some(v) = self.doc.props.get(n).filter(|v| !v.is_empty() || !low.starts_with("customdp.")) {
                    format_text(&v, fmt)
                } else if let Some((_, v)) = self.info.vars.iter().find(|(k, _)| *k == low) {
                    match v.parse::<f64>() {
                        Ok(x) if fmt.contains("%pr") || fmt.contains("%ct") => format_number(x, fmt),
                        _ => format_text(v, fmt),
                    }
                } else {
                    return None;
                }
            }
        })
    }

    fn obj(&self, arg: &str, fmt: &str) -> Option<String> {
        // Object(%<\_ObjId 12>%).Area
        let k = arg.find("_ObjId")?;
        let digits: String = arg[k + 6..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        let id: EntityId = digits.parse().ok()?;
        let prop = arg.rsplit_once(").").map(|(_, p)| p.trim()).unwrap_or("");
        let e = self.doc.model.iter().chain(self.doc.layouts.iter().flat_map(|l| l.entities.iter())).find(|e| e.id == id)?;
        let p = prop.to_ascii_lowercase();
        let num = |v: f64| Some(format_number(v, if fmt.is_empty() { "%lu2%pr2" } else { fmt }));
        match p.as_str() {
            "area" => num(e.geom.area()?),
            "length" | "lunghezza" | "perimeter" => num(e.geom.length()),
            "radius" | "raggio" => match &e.geom {
                Geom::Circle { r, .. } | Geom::Arc { r, .. } => num(*r),
                _ => None,
            },
            "diameter" | "diametro" => match &e.geom {
                Geom::Circle { r, .. } | Geom::Arc { r, .. } => num(2.0 * r),
                _ => None,
            },
            "layer" | "livello" => Some(format_text(&e.props.layer, fmt)),
            "name" | "nome" | "effectivename" => match &e.geom {
                Geom::Insert { name, .. } => Some(format_text(name, fmt)),
                _ => None,
            },
            "customscale" | "standardscale" | "scale" | "scala" => match &e.geom {
                Geom::Viewport { h, view_h, .. } if *view_h > 0.0 => {
                    let s = h / view_h; // mm di carta per unità del modello
                    if p == "customscale" {
                        num(s)
                    } else if s >= 1.0 {
                        Some(format!("{}:1", trim_num(s)))
                    } else {
                        Some(format!("1:{}", trim_num(1.0 / s)))
                    }
                }
                Geom::Insert { sx, .. } => num(*sx),
                _ => None,
            },
            _ => {
                // valore di un attributo dell'inserimento
                if let Geom::Insert { attrs, .. } = &e.geom {
                    return attrs.iter().find(|(t, _)| t.eq_ignore_ascii_case(prop)).map(|(_, v)| v.clone());
                }
                None
            }
        }
    }

    fn sheet(&self, arg: &str, fmt: &str) -> Option<String> {
        let Where::Layout(li) = self.at else { return None };
        let s = self.info.sheets.iter().find(|(i, _)| *i == li).map(|(_, s)| s)?;
        let a = arg.trim().to_ascii_lowercase();
        let v = match a.as_str() {
            "sheetnumber" | "numero" => s.number.clone(),
            "sheettitle" | "titolo" => s.title.clone(),
            "sheetnumberandtitle" => format!("{} - {}", s.number, s.title),
            "sheetset.name" | "sheetsetname" => s.set_name.clone(),
            "sheetset.description" => s.set_desc.clone(),
            "sheetset.count" | "sheetcount" => s.count.to_string(),
            _ => return None,
        };
        Some(format_text(&v, fmt))
    }

    /// Il testo con i campi calcolati.
    pub fn render(&self, template: &str) -> String {
        split(template)
            .into_iter()
            .map(|p| match p {
                Piece::Text(t) => t,
                Piece::Field(f) => self.eval(&f).unwrap_or_else(|| INVALID.to_string()),
            })
            .collect()
    }
}

fn trim_num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

/* ---------------- tabelle ---------------- */

/// Celle di una tabella con i valori già calcolati.
struct TableCells<'a> {
    vals: &'a [String],
    ncols: usize,
}

impl Cells for TableCells<'_> {
    fn cell(&self, row: usize, col: usize) -> Option<f64> {
        if col >= self.ncols {
            return None;
        }
        self.vals.get(row * self.ncols + col).and_then(|s| cell_number(s))
    }
}

/// Le celle di una tabella con formule e campi calcolati: `templates` ha, per ogni cella, il
/// codice (se ne ha uno). Le formule che usano altre formule si risolvono ripassando.
pub fn eval_table(env: &Env, cur: &[String], templates: &[Option<String>], ncols: usize) -> Vec<String> {
    let mut vals: Vec<String> = cur.to_vec();
    // prima i valori che non dipendono dalle celle
    for _pass in 0..6 {
        let snap = vals.clone();
        let cells = TableCells { vals: &snap, ncols };
        let e2 = Env { doc: env.doc, info: env.info, at: env.at, cells: Some(&cells) };
        let mut changed = false;
        for (i, t) in templates.iter().enumerate() {
            if let Some(t) = t {
                let v = e2.render(t);
                if i < vals.len() && vals[i] != v {
                    vals[i] = v;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    vals
}

/// Un testo scritto dall'utente in una cella: "=A1+B1" diventa una formula.
pub fn cell_input(s: &str) -> String {
    let t = s.trim();
    match t.strip_prefix('=') {
        Some(expr) if !expr.trim().is_empty() => code("AcExpr", &format!("({})", expr.trim()), "%lu2%pr2"),
        _ => s.to_string(),
    }
}

/// La formula di una cella mostrata come la scrive l'utente ("=Sum(A1:A3)"), se il codice è una
/// formula semplice; altrimenti il codice intero.
pub fn cell_display(template: &str) -> String {
    let p = split(template);
    if let [Piece::Field(f)] = p.as_slice() {
        let c = parse_code(f);
        if c.kind.eq_ignore_ascii_case("AcExpr") {
            let a = c.arg.trim();
            let a = a.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(a);
            return format!("={a}");
        }
    }
    template.to_string()
}

/* ---------------- testi del documento ---------------- */

/// I testi di un oggetto che possono avere campi: posizione (0 = testo principale, k = attributo
/// o cella k-1) e testo.
pub fn slots(g: &Geom) -> Vec<(u32, &str)> {
    match g {
        Geom::Text { value, .. } | Geom::MText { value, .. } => vec![(0, value.as_str())],
        Geom::AttDef { value, .. } => vec![(0, value.as_str())],
        Geom::Leader { text, .. } => vec![(0, text.as_str())],
        Geom::Dim { text, .. } => vec![(0, text.as_str())],
        Geom::Insert { attrs, .. } => attrs.iter().enumerate().map(|(i, (_, v))| (i as u32 + 1, v.as_str())).collect(),
        Geom::Table { cells, .. } => cells.iter().enumerate().map(|(i, v)| (i as u32 + 1, v.as_str())).collect(),
        _ => vec![],
    }
}

/// Il testo nella posizione data, da cambiare.
pub fn slot_mut(g: &mut Geom, slot: u32) -> Option<&mut String> {
    match (g, slot) {
        (Geom::Text { value, .. } | Geom::MText { value, .. } | Geom::AttDef { value, .. }, 0) => Some(value),
        (Geom::Leader { text, .. } | Geom::Dim { text, .. }, 0) => Some(text),
        (Geom::Insert { attrs, .. }, k) if k > 0 => attrs.get_mut(k as usize - 1).map(|a| &mut a.1),
        (Geom::Table { cells, .. }, k) if k > 0 => cells.get_mut(k as usize - 1),
        _ => None,
    }
}

/// Il codice del campo di un testo dell'oggetto (se ne ha), per mostrarlo nell'editor.
pub fn template_of(doc: &Document, id: EntityId, slot: u32) -> Option<&String> {
    doc.fields.get(&(id, slot))
}

/// Ricalcola tutti i campi del documento. I testi con codici nuovi (scritti a mano, da LISP,
/// letti dal file) diventano campi. Tocca solo i testi che cambiano davvero; restituisce quanti.
pub fn update(doc: &mut Document, info: &FieldInfo) -> usize {
    // 1. codici nuovi nei testi
    let mut found: Vec<((EntityId, u32), String)> = vec![];
    let scan = |ents: &[crate::entity::Entity], found: &mut Vec<((EntityId, u32), String)>| {
        for e in ents {
            for (k, s) in slots(&e.geom) {
                if has_field(s) && e.id != 0 {
                    found.push(((e.id, k), s.to_string()));
                }
            }
        }
    };
    scan(&doc.model, &mut found);
    for l in &doc.layouts {
        scan(&l.entities, &mut found);
    }
    // i campi degli oggetti cancellati non servono più
    let alive: std::collections::HashSet<EntityId> = doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).map(|e| e.id).collect();
    let stale: Vec<(EntityId, u32)> = doc.fields.keys().filter(|(id, _)| !alive.contains(id)).copied().collect();
    if found.is_empty() && doc.fields.is_empty() {
        return 0;
    }
    if !stale.is_empty() {
        for k in stale {
            doc.fields.remove(&k);
        }
    }
    for (k, t) in found {
        doc.fields.insert(k, t);
    }
    if doc.fields.is_empty() {
        return 0;
    }
    // 2. valori nuovi
    let mut changes: Vec<(EntityId, u32, String)> = vec![];
    {
        let d: &Document = doc;
        let mut by_ent: std::collections::BTreeMap<EntityId, Vec<(u32, &String)>> = Default::default();
        for ((id, k), t) in &d.fields {
            by_ent.entry(*id).or_default().push((*k, t));
        }
        let find = |id: EntityId| -> Option<(&crate::entity::Entity, Where)> {
            if let Some(e) = d.model.iter().find(|e| e.id == id) {
                return Some((e, Where::Model));
            }
            d.layouts.iter().enumerate().find_map(|(i, l)| l.entities.iter().find(|e| e.id == id).map(|e| (e, Where::Layout(i))))
        };
        for (id, list) in by_ent {
            let Some((e, at)) = find(id) else { continue };
            let env = Env { doc: d, info, at, cells: None };
            if let Geom::Table { cells, cols, .. } = &e.geom {
                let mut tpl: Vec<Option<String>> = vec![None; cells.len()];
                for (k, t) in &list {
                    if *k >= 1 && (*k as usize) <= cells.len() {
                        tpl[*k as usize - 1] = Some((*t).clone());
                    }
                }
                let vals = eval_table(&env, cells, &tpl, cols.len().max(1));
                for (i, v) in vals.into_iter().enumerate() {
                    if tpl[i].is_some() && cells[i] != v {
                        changes.push((id, i as u32 + 1, v));
                    }
                }
                continue;
            }
            for (k, t) in list {
                let cur = slots(&e.geom).into_iter().find(|(s, _)| *s == k).map(|(_, s)| s.to_string());
                let v = env.render(t);
                if cur.as_deref() != Some(v.as_str()) {
                    changes.push((id, k, v));
                }
            }
        }
    }
    let n = changes.len();
    if n > 0 {
        doc.touch();
    }
    for (id, k, v) in changes {
        let e = doc.model.iter_mut().chain(doc.layouts.iter_mut().flat_map(|l| l.entities.iter_mut())).find(|e| e.id == id);
        if let Some(e) = e {
            match slot_mut(&mut e.geom, k) {
                Some(s) => *s = v,
                // il testo non c'è più (attributo tolto…): via il campo
                None => {
                    doc.fields.remove(&(id, k));
                }
            }
        }
    }
    n
}

/// Toglie i campi dagli oggetti dati, lasciando il valore come testo normale (come
/// CONVERTI CAMPO IN TESTO / FIELD → testo).
pub fn to_text(doc: &mut Document, ids: &[EntityId]) -> usize {
    let before = doc.fields.len();
    doc.fields.retain(|(id, _), _| !ids.contains(id));
    before - doc.fields.len()
}

/// Il documento per il file: i testi con i campi hanno il loro codice al posto del valore (lo
/// usa chi salva in un formato che tiene i campi).
pub fn templates_for(doc: &Document, id: EntityId) -> Vec<(u32, &String)> {
    doc.fields.range((id, 0)..=(id, u32::MAX)).map(|((_, k), t)| (*k, t)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{HAlign, VAlign};
    use crate::geom::p2;

    fn text(v: &str) -> Geom {
        Geom::Text { p: p2(0.0, 0.0), align_pt: None, height: 2.5, rot: 0.0, value: v.into(), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 }
    }

    #[test]
    fn dates_and_numbers() {
        // 3 dicembre 2026, 20:01:30 UTC
        let t = 1_796_328_090;
        assert_eq!(format_date(t, "dd/MM/yyyy"), "03/12/2026");
        assert_eq!(format_date(t, "d MMMM yyyy"), "3 dicembre 2026");
        assert_eq!(format_date(t, "dddd"), "giovedì");
        assert_eq!(format_date(t, "HH:mm"), "20:01");
        assert_eq!(format_number(1234.5678, "%lu2%pr2"), "1234.57");
        assert_eq!(format_number(1234.5678, "%lu2%pr1%ds44%th46"), "1.234,6");
        assert_eq!(format_number(2_500_000.0, "%lu2%pr2%ct8[0.000001]%ps[, m²]"), "2.50 m²");
    }

    #[test]
    fn split_nested() {
        let s = "Area: %<\\AcObjProp Object(%<\\_ObjId 7>%).Area \\f \"%pr1\">% mm";
        let p = split(s);
        assert_eq!(p.len(), 3);
        let Piece::Field(f) = &p[1] else { panic!() };
        let c = parse_code(f);
        assert_eq!(c.kind, "AcObjProp");
        assert_eq!(c.fmt, "%pr1");
        assert!(c.arg.contains("_ObjId 7"));
    }

    #[test]
    fn formulas() {
        assert_eq!(eval_plain("2+3*4"), Some(14.0));
        assert_eq!(eval_plain("(2+3)*4^2"), Some(80.0));
        assert_eq!(eval_plain("1/0"), None);
        assert_eq!(cell_ref("B3"), Some((2, 1)));
        assert_eq!(cell_ref("AA10"), Some((9, 26)));
        assert_eq!(cell_name(9, 26), "AA10");
        assert_eq!(cell_input("=Sum(A1:A3)"), "%<\\AcExpr (Sum(A1:A3)) \\f \"%lu2%pr2\">%");
        assert_eq!(cell_display(&cell_input("=Sum(A1:A3)")), "=Sum(A1:A3)");
        assert_eq!(cell_number("12,5 m"), Some(12.5));
    }

    #[test]
    fn update_document_fields_and_table() {
        let mut d = Document::new();
        let id = d.add(text("Disegno %<\\AcVar Filename \\f \"%fn6\">% del %<\\AcVar Date \\f \"dd/MM/yyyy\">%"));
        let c = d.add(Geom::Circle { c: p2(0.0, 0.0), r: 10.0 });
        let a = d.add(text(&obj_code(c, "Area", "%lu2%pr1")));
        // tabella 3×2: titolo, due righe di numeri e il totale con una formula
        let cells: Vec<String> = ["Titolo", "", "3", "4", "5", "6", "=Sum(A2:B3)", "=A4*2"].iter().map(|s| cell_input(s)).collect();
        let tb = d.add(Geom::Table { p: p2(0.0, 0.0), cols: vec![20.0, 20.0], rows: vec![8.0; 4], cells, height: 2.5, style: "Standard".into() });
        let info = FieldInfo { file: Some("/lavori/Pianta piano terra.dwg".into()), now: 1_796_328_090, ..Default::default() };
        let n = update(&mut d, &info);
        assert!(n >= 3);
        let val = |d: &Document, id| match &d.get(id).unwrap().geom {
            Geom::Text { value, .. } => value.clone(),
            _ => panic!(),
        };
        assert_eq!(val(&d, id), "Disegno Pianta piano terra del 03/12/2026");
        assert_eq!(val(&d, a), "314.2");
        let Geom::Table { cells, .. } = &d.get(tb).unwrap().geom else { panic!() };
        assert_eq!(cells[6], "18.00");
        assert_eq!(cells[7], "36.00");
        // il cerchio cambia: il campo segue
        if let Some(e) = d.get_mut(c) {
            e.geom = Geom::Circle { c: p2(0.0, 0.0), r: 1.0 };
        }
        update(&mut d, &info);
        assert_eq!(val(&d, a), "3.1");
        // un secondo passaggio senza cambiamenti non tocca niente
        assert_eq!(update(&mut d, &info), 0);
        // il campo cancellato sparisce
        d.remove(&[id]);
        update(&mut d, &info);
        assert!(d.fields.keys().all(|(i, _)| *i != id));
    }
}
