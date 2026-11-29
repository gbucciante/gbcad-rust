//! Valori AutoLISP, lettura del sorgente e stampa.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use crate::{Interp, LErr};

pub type Subr = fn(&mut Interp, Vec<V>) -> Result<V, LErr>;

pub struct Lambda {
    pub params: Vec<Rc<str>>,
    pub locals: Vec<Rc<str>>,
    pub body: V,
    pub name: Option<Rc<str>>,
}

/// Un valore AutoLISP. I simboli sono sempre in maiuscolo; `T` è il simbolo T.
#[derive(Clone)]
pub enum V {
    Nil,
    Int(i64),
    Real(f64),
    Str(Rc<str>),
    Sym(Rc<str>),
    Cons(Rc<(V, V)>),
    /// Nome di entità (l'id dell'oggetto nel disegno).
    Ename(u64),
    /// Gruppo di selezione.
    Ss(Rc<RefCell<Vec<u64>>>),
    Subr(&'static str, Subr),
    Lambda(Rc<Lambda>),
    /// Risultato di vl-catch-all-apply finito in errore.
    CatchErr(Rc<str>),
}

impl V {
    pub fn t() -> V {
        V::Sym("T".into())
    }
    pub fn sym(s: &str) -> V {
        V::Sym(s.to_uppercase().into())
    }
    pub fn str(s: &str) -> V {
        V::Str(s.into())
    }
    pub fn bool(b: bool) -> V {
        if b {
            V::t()
        } else {
            V::Nil
        }
    }
    pub fn cons(a: V, d: V) -> V {
        V::Cons(Rc::new((a, d)))
    }
    pub fn list(v: Vec<V>) -> V {
        Self::list_tail(v, V::Nil)
    }
    pub fn list_tail(v: Vec<V>, tail: V) -> V {
        let mut r = tail;
        for x in v.into_iter().rev() {
            r = V::cons(x, r);
        }
        r
    }
    pub fn pt(x: f64, y: f64, z: f64) -> V {
        V::list(vec![V::Real(x), V::Real(y), V::Real(z)])
    }
    pub fn is_nil(&self) -> bool {
        matches!(self, V::Nil)
    }
    pub fn truthy(&self) -> bool {
        !self.is_nil()
    }
    pub fn is_list(&self) -> bool {
        matches!(self, V::Nil | V::Cons(_))
    }
    pub fn car(&self) -> V {
        match self {
            V::Cons(c) => c.0.clone(),
            _ => V::Nil,
        }
    }
    pub fn cdr(&self) -> V {
        match self {
            V::Cons(c) => c.1.clone(),
            _ => V::Nil,
        }
    }
    /// Gli elementi di una lista (ignora la coda di una coppia puntata).
    pub fn items(&self) -> Vec<V> {
        let mut out = Vec::new();
        let mut l = self;
        while let V::Cons(c) = l {
            out.push(c.0.clone());
            l = &c.1;
        }
        out
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            V::Int(i) => Some(*i as f64),
            V::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn sym_name(&self) -> Option<&str> {
        match self {
            V::Sym(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            _ => None,
        }
    }
    /// Un punto 2D o 3D (lista di 2 o 3 numeri).
    pub fn point(&self) -> Option<(f64, f64, f64)> {
        let it = self.items();
        if !(2..=3).contains(&it.len()) || !matches!(self, V::Cons(_)) {
            return None;
        }
        let x = it[0].num()?;
        let y = it[1].num()?;
        let z = if it.len() == 3 { it[2].num()? } else { 0.0 };
        Some((x, y, z))
    }
    pub fn type_name(&self) -> &'static str {
        match self {
            V::Nil => "NIL",
            V::Int(_) => "INT",
            V::Real(_) => "REAL",
            V::Str(_) => "STR",
            V::Sym(_) => "SYM",
            V::Cons(_) => "LIST",
            V::Ename(_) => "ENAME",
            V::Ss(_) => "PICKSET",
            V::Subr(..) => "SUBR",
            V::Lambda(_) => "USUBR",
            V::CatchErr(_) => "VL-CATCH-ALL-APPLY-ERROR",
        }
    }
}

/// EQ: identità (numeri, stringhe e simboli uguali sono identici, come in pratica in AutoLISP).
pub fn eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Nil, V::Nil) => true,
        (V::Int(x), V::Int(y)) => x == y,
        (V::Real(x), V::Real(y)) => x == y,
        (V::Sym(x), V::Sym(y)) => x == y,
        (V::Str(x), V::Str(y)) => Rc::ptr_eq(x, y) || x == y,
        (V::Cons(x), V::Cons(y)) => Rc::ptr_eq(x, y),
        (V::Ename(x), V::Ename(y)) => x == y,
        (V::Ss(x), V::Ss(y)) => Rc::ptr_eq(x, y),
        (V::Lambda(x), V::Lambda(y)) => Rc::ptr_eq(x, y),
        (V::Subr(x, _), V::Subr(y, _)) => x == y,
        _ => false,
    }
}

/// EQUAL con tolleranza facoltativa sui numeri.
pub fn equal(a: &V, b: &V, fuzz: f64) -> bool {
    match (a, b) {
        (V::Cons(x), V::Cons(y)) => equal(&x.0, &y.0, fuzz) && equal(&x.1, &y.1, fuzz),
        _ => match (a.num(), b.num()) {
            (Some(x), Some(y)) => (x - y).abs() <= fuzz,
            _ => eq(a, b),
        },
    }
}

/// Un reale come lo stampa AutoLISP (6 cifre significative circa, sempre con il punto).
pub fn fmt_real(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "nan".into()
        } else if x < 0.0 {
            "-1.#INF".into()
        } else {
            "1.#INF".into()
        };
    }
    let a = x.abs();
    if a != 0.0 && !(1e-6..1e15).contains(&a) {
        let s = format!("{:.5e}", x);
        // 1.23450e7 -> 1.2345e+007 circa; teniamo la forma compatta
        let (m, e) = s.split_once('e').unwrap();
        let m = m.trim_end_matches('0').trim_end_matches('.');
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{m}e{}{:03}", if e < 0 { "-" } else { "+" }, e.abs());
    }
    let digits = if a >= 1.0 {
        6 - (a.log10().floor() as i32 + 1)
    } else {
        6
    };
    let mut s = format!("{:.*}", digits.max(1) as usize, x);
    if s.contains('.') {
        s = s.trim_end_matches('0').to_string();
        if s.ends_with('.') {
            s.push('0');
        }
    }
    if s == "-0.0" {
        s = "0.0".into();
    }
    s
}

fn escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o
}

/// Rappresentazione testuale: `quoted` come PRIN1 (stringhe tra virgolette), altrimenti come PRINC.
pub fn show(v: &V, quoted: bool) -> String {
    let mut s = String::new();
    show_into(&mut s, v, quoted, 0);
    s
}

fn show_into(o: &mut String, v: &V, q: bool, depth: usize) {
    if depth > 200 {
        o.push_str("...");
        return;
    }
    match v {
        V::Nil => o.push_str("nil"),
        V::Int(i) => {
            let _ = write!(o, "{i}");
        }
        V::Real(r) => o.push_str(&fmt_real(*r)),
        V::Str(s) => {
            if q {
                let _ = write!(o, "\"{}\"", escape(s));
            } else {
                o.push_str(s)
            }
        }
        V::Sym(s) => o.push_str(s),
        V::Ename(id) => {
            let _ = write!(o, "<Nome entità: {:x}>", id);
        }
        V::Ss(ss) => {
            let _ = write!(o, "<Gruppo di selezione: {}>", ss.borrow().len());
        }
        V::Subr(n, _) => {
            let _ = write!(o, "#<SUBR @{n}>");
        }
        V::Lambda(l) => match &l.name {
            Some(n) => {
                let _ = write!(o, "#<USUBR @{n}>");
            }
            None => o.push_str("#<USUBR @LAMBDA>"),
        },
        V::CatchErr(m) => {
            let _ = write!(o, "#<%catch-all-apply-error%: {m}>");
        }
        V::Cons(_) => {
            // (QUOTE x) -> 'x
            if let (Some("QUOTE"), V::Cons(rest)) = (v.car().sym_name(), v.cdr()) {
                if rest.1.is_nil() {
                    o.push('\'');
                    show_into(o, &rest.0, q, depth + 1);
                    return;
                }
            }
            o.push('(');
            let mut l = v.clone();
            let mut first = true;
            loop {
                match l {
                    V::Cons(c) => {
                        if !first {
                            o.push(' ');
                        }
                        first = false;
                        show_into(o, &c.0, q, depth + 1);
                        l = c.1.clone();
                    }
                    V::Nil => break,
                    other => {
                        o.push_str(" . ");
                        show_into(o, &other, q, depth + 1);
                        break;
                    }
                }
            }
            o.push(')');
        }
    }
}

/// Legge tutte le espressioni di un sorgente.
pub fn parse(src: &str) -> Result<Vec<V>, LErr> {
    let mut r = Reader {
        c: src.chars().collect(),
        i: 0,
    };
    let mut out = Vec::new();
    loop {
        r.skip();
        if r.i >= r.c.len() {
            break;
        }
        out.push(r.read()?);
    }
    Ok(out)
}

struct Reader {
    c: Vec<char>,
    i: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn skip(&mut self) {
        loop {
            while self.peek().is_some_and(|c| c.is_whitespace()) {
                self.i += 1;
            }
            if self.peek() == Some(';') {
                if self.c.get(self.i + 1) == Some(&'|') {
                    self.i += 2;
                    while self.i < self.c.len()
                        && !(self.c[self.i] == '|' && self.c.get(self.i + 1) == Some(&';'))
                    {
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.c.len());
                } else {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
            } else {
                break;
            }
        }
    }
    fn read(&mut self) -> Result<V, LErr> {
        self.skip();
        let Some(c) = self.peek() else {
            return Err(LErr::msg(
                "fine del file inattesa: manca una parentesi chiusa",
            ));
        };
        match c {
            '(' => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.skip();
                    match self.peek() {
                        None => return Err(LErr::msg("parentesi chiusa mancante")),
                        Some(')') => {
                            self.i += 1;
                            return Ok(V::list(items));
                        }
                        Some('.')
                            if self
                                .c
                                .get(self.i + 1)
                                .is_some_and(|c| c.is_whitespace() || *c == '(')
                                && !items.is_empty() =>
                        {
                            self.i += 1;
                            let tail = self.read()?;
                            self.skip();
                            if self.peek() == Some(')') {
                                self.i += 1;
                            } else {
                                return Err(LErr::msg("coppia puntata non valida"));
                            }
                            return Ok(V::list_tail(items, tail));
                        }
                        _ => items.push(self.read()?),
                    }
                }
            }
            ')' => {
                self.i += 1;
                Err(LErr::msg("parentesi chiusa in più"))
            }
            '\'' => {
                self.i += 1;
                let x = self.read()?;
                Ok(V::list(vec![V::sym("QUOTE"), x]))
            }
            '"' => {
                self.i += 1;
                let mut s = String::new();
                loop {
                    let Some(c) = self.peek() else {
                        return Err(LErr::msg("stringa non chiusa"));
                    };
                    self.i += 1;
                    match c {
                        '"' => break,
                        '\\' => {
                            let e = self.peek().unwrap_or('\\');
                            self.i += 1;
                            match e {
                                'n' => s.push('\n'),
                                't' => s.push('\t'),
                                'r' => s.push('\r'),
                                'e' => s.push('\u{1b}'),
                                '0'..='7' => {
                                    let mut v = e.to_digit(8).unwrap();
                                    for _ in 0..2 {
                                        if let Some(d) = self.peek().and_then(|c| c.to_digit(8)) {
                                            v = v * 8 + d;
                                            self.i += 1;
                                        }
                                    }
                                    s.push(char::from_u32(v).unwrap_or('?'));
                                }
                                other => s.push(other),
                            }
                        }
                        c => s.push(c),
                    }
                }
                Ok(V::Str(s.into()))
            }
            _ => {
                let st = self.i;
                while let Some(c) = self.peek() {
                    if c.is_whitespace() || "()'\";".contains(c) {
                        break;
                    }
                    self.i += 1;
                }
                let tok: String = self.c[st..self.i].iter().collect();
                Ok(atom(&tok))
            }
        }
    }
}

fn atom(t: &str) -> V {
    if let Ok(i) = t.parse::<i64>() {
        if i.abs() <= i32::MAX as i64 {
            return V::Int(i);
        }
        return V::Real(i as f64);
    }
    let looks_num = t
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+')
        && t.chars().any(|c| c.is_ascii_digit());
    if looks_num {
        if let Ok(r) = t.parse::<f64>() {
            return V::Real(r);
        }
    }
    if t.eq_ignore_ascii_case("nil") {
        return V::Nil;
    }
    V::sym(t)
}

/// WCMATCH di AutoLISP: # cifra, @ lettera, . non alfanumerico, * qualsiasi sequenza, ? un carattere,
/// ~ (all'inizio) negazione, [...] classi, ` carattere letterale, la virgola separa più modelli.
pub fn wcmatch(s: &str, pat: &str) -> bool {
    split_patterns(pat).iter().any(|p| {
        let pc: Vec<char> = p.chars().collect();
        let (neg, pc) = if pc.first() == Some(&'~') {
            (true, &pc[1..])
        } else {
            (false, &pc[..])
        };
        let sc: Vec<char> = s.chars().collect();
        wc1(&sc, pc) != neg
    })
}

fn split_patterns(p: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut esc = false;
    let mut br = false;
    for c in p.chars() {
        if esc {
            out.last_mut().unwrap().push('`');
            out.last_mut().unwrap().push(c);
            esc = false;
            continue;
        }
        match c {
            '`' => esc = true,
            '[' => {
                br = true;
                out.last_mut().unwrap().push(c)
            }
            ']' => {
                br = false;
                out.last_mut().unwrap().push(c)
            }
            ',' if !br => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

fn wc1(s: &[char], p: &[char]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    match p[0] {
        '*' => (0..=s.len()).any(|k| wc1(&s[k..], &p[1..])),
        '`' if p.len() > 1 => !s.is_empty() && s[0] == p[1] && wc1(&s[1..], &p[2..]),
        '[' => {
            let Some(end) = p.iter().position(|&c| c == ']') else {
                return false;
            };
            if s.is_empty() {
                return false;
            }
            let mut cls = &p[1..end];
            let neg = cls.first() == Some(&'~');
            if neg {
                cls = &cls[1..];
            }
            let mut hit = false;
            let mut k = 0;
            while k < cls.len() {
                if k + 2 < cls.len() && cls[k + 1] == '-' {
                    if s[0] >= cls[k] && s[0] <= cls[k + 2] {
                        hit = true;
                    }
                    k += 3;
                } else {
                    if s[0] == cls[k] {
                        hit = true;
                    }
                    k += 1;
                }
            }
            hit != neg && wc1(&s[1..], &p[end + 1..])
        }
        c => {
            if s.is_empty() {
                return false;
            }
            let ok = match c {
                '?' => true,
                '#' => s[0].is_ascii_digit(),
                '@' => s[0].is_alphabetic(),
                '.' => !s[0].is_alphanumeric(),
                c => c == s[0],
            };
            ok && wc1(&s[1..], &p[1..])
        }
    }
}
