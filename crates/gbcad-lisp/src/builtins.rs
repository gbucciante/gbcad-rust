//! Le funzioni predefinite di AutoLISP.

use std::cell::RefCell;
use std::rc::Rc;

use crate::value::{eq, equal, show, wcmatch, Subr, V};
use crate::{from_dv, to_dv, InKind, Interp, LErr, Req, DV};

type R = Result<V, LErr>;

fn bad(f: &str, v: &V) -> LErr {
    LErr::msg(format!(
        "tipo di argomento errato: {} {}",
        f.to_lowercase(),
        show(v, true)
    ))
}
fn few(f: &str) -> LErr {
    LErr::msg(format!("troppo pochi argomenti: {}", f.to_lowercase()))
}
fn arg(a: &[V], i: usize) -> V {
    a.get(i).cloned().unwrap_or(V::Nil)
}
fn need(a: &[V], n: usize, f: &str) -> Result<(), LErr> {
    if a.len() < n {
        Err(few(f))
    } else {
        Ok(())
    }
}
fn num(a: &[V], i: usize, f: &str) -> Result<f64, LErr> {
    let v = a.get(i).ok_or_else(|| few(f))?;
    v.num().ok_or_else(|| bad(f, v))
}
fn int(a: &[V], i: usize, f: &str) -> Result<i64, LErr> {
    match a.get(i) {
        Some(V::Int(n)) => Ok(*n),
        Some(v) => Err(bad(f, v)),
        None => Err(few(f)),
    }
}
fn st(a: &[V], i: usize, f: &str) -> Result<String, LErr> {
    match a.get(i) {
        Some(V::Str(s)) => Ok(s.to_string()),
        Some(v) => Err(bad(f, v)),
        None => Err(few(f)),
    }
}
fn pt(a: &[V], i: usize, f: &str) -> Result<(f64, f64, f64), LErr> {
    let v = a.get(i).ok_or_else(|| few(f))?;
    v.point().ok_or_else(|| bad(f, v))
}
fn host(it: &mut Interp, r: Req) -> Result<DV, LErr> {
    it.host.call(r).map_err(LErr::msg)
}
fn hv(it: &mut Interp, r: Req) -> R {
    Ok(from_dv(&host(it, r)?))
}

/// Un numero: intero se lo sono tutti gli operandi.
#[derive(Clone, Copy)]
enum N {
    I(i64),
    F(f64),
}
fn nums(a: &[V], f: &str) -> Result<Vec<N>, LErr> {
    a.iter()
        .map(|v| match v {
            V::Int(i) => Ok(N::I(*i)),
            V::Real(r) => Ok(N::F(*r)),
            other => Err(bad(f, other)),
        })
        .collect()
}
fn nf(n: N) -> f64 {
    match n {
        N::I(i) => i as f64,
        N::F(f) => f,
    }
}
fn nv(n: N) -> V {
    match n {
        N::I(i) => V::Int(i),
        N::F(f) => V::Real(f),
    }
}
fn arith(
    a: &[V],
    f: &str,
    op: fn(i64, i64) -> Option<i64>,
    opf: fn(f64, f64) -> f64,
    unit: i64,
) -> R {
    let ns = nums(a, f)?;
    if ns.is_empty() {
        return Ok(V::Int(unit));
    }
    let mut acc = ns[0];
    if ns.len() == 1 && f == "-" {
        return Ok(nv(match acc {
            N::I(i) => N::I(-i),
            N::F(x) => N::F(-x),
        }));
    }
    for &n in &ns[1..] {
        acc = match (acc, n) {
            (N::I(x), N::I(y)) => match op(x, y) {
                Some(r) => N::I(r),
                None => N::F(opf(x as f64, y as f64)),
            },
            (x, y) => N::F(opf(nf(x), nf(y))),
        };
    }
    Ok(nv(acc))
}
fn div(_: &mut Interp, a: Vec<V>) -> R {
    let ns = nums(&a, "/")?;
    if ns.is_empty() {
        return Ok(V::Int(0));
    }
    let mut acc = ns[0];
    for &n in &ns[1..] {
        acc = match (acc, n) {
            (N::I(_), N::I(0)) => return Err(LErr::msg("divisione per zero")),
            (N::I(x), N::I(y)) => N::I(x / y),
            (x, y) => {
                if nf(y) == 0.0 {
                    return Err(LErr::msg("divisione per zero"));
                }
                N::F(nf(x) / nf(y))
            }
        };
    }
    Ok(nv(acc))
}
fn cmp_chain(a: &[V], f: &str, ok: fn(std::cmp::Ordering) -> bool) -> R {
    need(a, 1, f)?;
    for w in a.windows(2) {
        let o = match (&w[0], &w[1]) {
            (V::Str(x), V::Str(y)) => x.cmp(y),
            (x, y) => {
                let (p, q) = (
                    x.num().ok_or_else(|| bad(f, x))?,
                    y.num().ok_or_else(|| bad(f, y))?,
                );
                p.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal)
            }
        };
        if !ok(o) {
            return Ok(V::Nil);
        }
    }
    Ok(V::t())
}
fn same(x: &V, y: &V) -> bool {
    match (x, y) {
        (V::Str(a), V::Str(b)) => a == b,
        _ => match (x.num(), y.num()) {
            (Some(a), Some(b)) => a == b,
            _ => eq(x, y),
        },
    }
}

fn cxr(v: &V, path: &str, f: &str) -> R {
    let mut x = v.clone();
    for c in path.chars().rev() {
        if !x.is_list() {
            return Err(bad(f, &x));
        }
        x = if c == 'A' { x.car() } else { x.cdr() };
    }
    Ok(x)
}

macro_rules! cx {
    ($name:ident, $path:expr) => {
        fn $name(_: &mut Interp, a: Vec<V>) -> R {
            need(&a, 1, $path)?;
            cxr(&a[0], &$path[1..$path.len() - 1], $path)
        }
    };
}
cx!(car, "CAR");
cx!(cdr, "CDR");
cx!(caar, "CAAR");
cx!(cadr, "CADR");
cx!(cdar, "CDAR");
cx!(cddr, "CDDR");
cx!(caddr, "CADDR");
cx!(cdddr, "CDDDR");
cx!(cadar, "CADAR");
cx!(caadr, "CAADR");
cx!(cddar, "CDDAR");
cx!(cdadr, "CDADR");
cx!(caaar, "CAAAR");
cx!(cadddr, "CADDDR");

fn list_arg(a: &[V], i: usize, f: &str) -> Result<Vec<V>, LErr> {
    let v = arg(a, i);
    if !v.is_list() {
        return Err(bad(f, &v));
    }
    Ok(v.items())
}

fn rtos_s(x: f64, mode: i64, prec: i64) -> String {
    let p = prec.clamp(0, 16) as usize;
    match mode {
        1 => {
            let s = format!("{:.*e}", p, x);
            let (m, e) = s.split_once('e').unwrap();
            let e: i32 = e.parse().unwrap_or(0);
            format!("{m}E{}{:02}", if e < 0 { "-" } else { "+" }, e.abs())
        }
        _ => {
            let s = format!("{:.*}", p, x);
            if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
                s[1..].to_string()
            } else {
                s
            }
        }
    }
}

fn input(it: &mut Interp, kind: InKind, prompt: String, base: Option<(f64, f64, f64)>) -> R {
    let (bits, kws) = std::mem::take(&mut it.initget);
    let r = host(
        it,
        Req::Input {
            kind,
            prompt,
            base,
            kws,
            bits,
        },
    )?;
    Ok(match (kind, from_dv(&r)) {
        (InKind::Int, V::Real(x)) => V::Int(x.round() as i64),
        (_, v) => v,
    })
}
/// Argomenti di getpoint/getdist/getangle: [punto] [messaggio], in qualsiasi ordine.
fn pt_msg(a: &[V]) -> (Option<(f64, f64, f64)>, String) {
    let mut base = None;
    let mut msg = String::new();
    for v in a {
        match v {
            V::Str(s) => msg = s.to_string(),
            other => base = other.point(),
        }
    }
    (base, msg)
}

fn ss_of(v: &V, f: &str) -> Result<Rc<RefCell<Vec<u64>>>, LErr> {
    match v {
        V::Ss(s) => Ok(s.clone()),
        other => Err(bad(f, other)),
    }
}

fn s_of(v: &V) -> String {
    show(v, false)
}

fn angle_norm(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    let r = a % t;
    if r < 0.0 {
        r + t
    } else {
        r
    }
}

fn sort_with(it: &mut Interp, items: &mut [(usize, V)], f: &V) -> Result<(), LErr> {
    // ordinamento per inserzione stabile: il confronto è una funzione LISP che può fallire
    for i in 1..items.len() {
        let mut j = i;
        while j > 0 {
            let less = it
                .apply(f, vec![items[j].1.clone(), items[j - 1].1.clone()])?
                .truthy();
            if !less {
                break;
            }
            items.swap(j, j - 1);
            j -= 1;
        }
    }
    Ok(())
}

fn find_sub(hay: &[char], pat: &[char], start: usize) -> Option<usize> {
    if pat.is_empty() {
        return Some(start.min(hay.len()));
    }
    (start..=hay.len().saturating_sub(pat.len()))
        .find(|&i| i + pat.len() <= hay.len() && hay[i..i + pat.len()] == *pat)
}

fn cvunit_factor(u: &str) -> Option<f64> {
    Some(match u.to_lowercase().trim() {
        "mm" | "millimeter" | "millimetri" | "millimetro" => 0.001,
        "cm" | "centimeter" | "centimetri" => 0.01,
        "dm" => 0.1,
        "m" | "meter" | "metri" | "metro" => 1.0,
        "km" | "kilometer" => 1000.0,
        "inch" | "in" | "pollici" => 0.0254,
        "foot" | "feet" | "ft" | "piedi" => 0.3048,
        "yard" | "yd" => 0.9144,
        "mile" | "miglia" => 1609.344,
        "radian" | "radianti" => 1.0,
        "degree" | "gradi" | "deg" => std::f64::consts::PI / 180.0,
        _ => return None,
    })
}

fn load_file(it: &mut Interp, path: &str) -> R {
    let mut p = std::path::PathBuf::from(path);
    if p.extension().is_none() {
        p.set_extension("lsp");
    }
    let src = std::fs::read_to_string(&p)
        .map_err(|_| LErr::msg(format!("LOAD non riuscito: \"{path}\"")))?;
    let forms = crate::value::parse(&src)?;
    let mut r = V::Nil;
    for f in forms {
        r = it.eval(&f)?;
    }
    Ok(r)
}

fn f_load(it: &mut Interp, a: Vec<V>) -> R {
    let p = st(&a, 0, "LOAD")?;
    match load_file(it, &p) {
        Ok(v) => Ok(v),
        Err(e) if a.len() > 1 => {
            let _ = e;
            Ok(a[1].clone())
        }
        Err(e) => Err(e),
    }
}

pub(crate) static TABLE: &[(&str, Subr)] = &[
    // ---------- aritmetica ----------
    ("+", |_, a| {
        arith(&a, "+", i64::checked_add, |x, y| x + y, 0)
    }),
    ("-", |_, a| {
        arith(&a, "-", i64::checked_sub, |x, y| x - y, 0)
    }),
    ("*", |_, a| {
        arith(&a, "*", i64::checked_mul, |x, y| x * y, 1)
    }),
    ("/", div),
    ("1+", |_, a| {
        arith(
            &[arg(&a, 0), V::Int(1)],
            "1+",
            i64::checked_add,
            |x, y| x + y,
            0,
        )
    }),
    ("1-", |_, a| {
        arith(
            &[arg(&a, 0), V::Int(1)],
            "1-",
            i64::checked_sub,
            |x, y| x - y,
            0,
        )
    }),
    ("ABS", |_, a| match arg(&a, 0) {
        V::Int(i) => Ok(V::Int(i.abs())),
        V::Real(r) => Ok(V::Real(r.abs())),
        v => Err(bad("abs", &v)),
    }),
    ("MAX", |_, a| {
        let ns = nums(&a, "max")?;
        let any_real = ns.iter().any(|n| matches!(n, N::F(_)));
        let m = ns.iter().map(|&n| nf(n)).fold(f64::NEG_INFINITY, f64::max);
        Ok(if ns.is_empty() {
            V::Int(0)
        } else if any_real {
            V::Real(m)
        } else {
            V::Int(m as i64)
        })
    }),
    ("MIN", |_, a| {
        let ns = nums(&a, "min")?;
        let any_real = ns.iter().any(|n| matches!(n, N::F(_)));
        let m = ns.iter().map(|&n| nf(n)).fold(f64::INFINITY, f64::min);
        Ok(if ns.is_empty() {
            V::Int(0)
        } else if any_real {
            V::Real(m)
        } else {
            V::Int(m as i64)
        })
    }),
    ("REM", |_, a| {
        let ns = nums(&a, "rem")?;
        let mut acc = *ns.first().ok_or_else(|| few("rem"))?;
        for &n in &ns[1..] {
            acc = match (acc, n) {
                (N::I(_), N::I(0)) => return Err(LErr::msg("divisione per zero")),
                (N::I(x), N::I(y)) => N::I(x % y),
                (x, y) => N::F(nf(x) % nf(y)),
            }
        }
        Ok(nv(acc))
    }),
    ("GCD", |_, a| {
        let (mut x, mut y) = (int(&a, 0, "gcd")?.abs(), int(&a, 1, "gcd")?.abs());
        while y != 0 {
            (x, y) = (y, x % y);
        }
        Ok(V::Int(x))
    }),
    ("SQRT", |_, a| {
        let x = num(&a, 0, "sqrt")?;
        if x < 0.0 {
            return Err(LErr::msg(
                "argomento non valido: sqrt di un numero negativo",
            ));
        }
        Ok(V::Real(x.sqrt()))
    }),
    ("EXPT", |_, a| match (arg(&a, 0), arg(&a, 1)) {
        (V::Int(b), V::Int(e)) if e >= 0 => Ok(b
            .checked_pow(e as u32)
            .map(V::Int)
            .unwrap_or(V::Real((b as f64).powi(e as i32)))),
        _ => Ok(V::Real(num(&a, 0, "expt")?.powf(num(&a, 1, "expt")?))),
    }),
    ("EXP", |_, a| Ok(V::Real(num(&a, 0, "exp")?.exp()))),
    ("LOG", |_, a| {
        let x = num(&a, 0, "log")?;
        if x <= 0.0 {
            return Err(LErr::msg("argomento non valido: log"));
        }
        Ok(V::Real(x.ln()))
    }),
    ("SIN", |_, a| Ok(V::Real(num(&a, 0, "sin")?.sin()))),
    ("COS", |_, a| Ok(V::Real(num(&a, 0, "cos")?.cos()))),
    ("ATAN", |_, a| {
        let y = num(&a, 0, "atan")?;
        Ok(V::Real(if a.len() > 1 {
            y.atan2(num(&a, 1, "atan")?)
        } else {
            y.atan()
        }))
    }),
    ("FIX", |_, a| Ok(V::Int(num(&a, 0, "fix")?.trunc() as i64))),
    ("FLOAT", |_, a| Ok(V::Real(num(&a, 0, "float")?))),
    ("LOGAND", |_, a| {
        a.iter()
            .try_fold(-1i64, |acc, v| {
                if let V::Int(i) = v {
                    Ok(acc & i)
                } else {
                    Err(bad("logand", v))
                }
            })
            .map(V::Int)
    }),
    ("LOGIOR", |_, a| {
        a.iter()
            .try_fold(0i64, |acc, v| {
                if let V::Int(i) = v {
                    Ok(acc | i)
                } else {
                    Err(bad("logior", v))
                }
            })
            .map(V::Int)
    }),
    ("LSH", |_, a| {
        let (x, n) = (
            int(&a, 0, "lsh")?,
            a.get(1)
                .map(|_| int(&a, 1, "lsh"))
                .transpose()?
                .unwrap_or(0),
        );
        Ok(V::Int(if n >= 0 {
            ((x as i32) << n.min(31)) as i64
        } else {
            ((x as u32) >> (-n).min(31)) as i64
        }))
    }),
    ("~", |_, a| Ok(V::Int(!int(&a, 0, "~")?))),
    ("BOOLE", |_, a| {
        let op = int(&a, 0, "boole")?;
        let mut acc = int(&a, 1, "boole")?;
        for i in 2..a.len() {
            let b = int(&a, i, "boole")?;
            let mut r = 0;
            if op & 1 != 0 {
                r |= acc & b;
            }
            if op & 2 != 0 {
                r |= acc & !b;
            }
            if op & 4 != 0 {
                r |= !acc & b;
            }
            if op & 8 != 0 {
                r |= !acc & !b;
            }
            acc = r;
        }
        Ok(V::Int(acc))
    }),
    // ---------- confronti e predicati ----------
    ("=", |_, a| {
        need(&a, 1, "=")?;
        Ok(V::bool(a.windows(2).all(|w| same(&w[0], &w[1]))))
    }),
    ("/=", |_, a| {
        need(&a, 1, "/=")?;
        Ok(V::bool(a.windows(2).all(|w| !same(&w[0], &w[1]))))
    }),
    ("<", |_, a| cmp_chain(&a, "<", |o| o.is_lt())),
    (">", |_, a| cmp_chain(&a, ">", |o| o.is_gt())),
    ("<=", |_, a| cmp_chain(&a, "<=", |o| o.is_le())),
    (">=", |_, a| cmp_chain(&a, ">=", |o| o.is_ge())),
    ("EQ", |_, a| Ok(V::bool(eq(&arg(&a, 0), &arg(&a, 1))))),
    ("EQUAL", |_, a| {
        let fz = a.get(2).and_then(|v| v.num()).unwrap_or(0.0);
        Ok(V::bool(equal(&arg(&a, 0), &arg(&a, 1), fz)))
    }),
    ("NULL", |_, a| Ok(V::bool(arg(&a, 0).is_nil()))),
    ("NOT", |_, a| Ok(V::bool(arg(&a, 0).is_nil()))),
    ("ATOM", |_, a| {
        Ok(V::bool(!matches!(arg(&a, 0), V::Cons(_))))
    }),
    ("LISTP", |_, a| Ok(V::bool(arg(&a, 0).is_list()))),
    ("VL-CONSP", |_, a| {
        Ok(V::bool(matches!(arg(&a, 0), V::Cons(_))))
    }),
    ("NUMBERP", |_, a| Ok(V::bool(arg(&a, 0).num().is_some()))),
    ("ZEROP", |_, a| Ok(V::bool(num(&a, 0, "zerop")? == 0.0))),
    ("MINUSP", |_, a| Ok(V::bool(num(&a, 0, "minusp")? < 0.0))),
    ("BOUNDP", |it, a| {
        Ok(V::bool(match arg(&a, 0) {
            V::Sym(s) => it.globals.contains_key(&s),
            _ => false,
        }))
    }),
    ("TYPE", |_, a| {
        Ok(match arg(&a, 0) {
            V::Nil => V::Nil,
            v => V::sym(v.type_name()),
        })
    }),
    // ---------- liste ----------
    ("CAR", car),
    ("CDR", cdr),
    ("CAAR", caar),
    ("CADR", cadr),
    ("CDAR", cdar),
    ("CDDR", cddr),
    ("CADDR", caddr),
    ("CDDDR", cdddr),
    ("CADAR", cadar),
    ("CAADR", caadr),
    ("CDDAR", cddar),
    ("CDADR", cdadr),
    ("CAAAR", caaar),
    ("CADDDR", cadddr),
    ("CONS", |_, a| {
        need(&a, 2, "cons")?;
        Ok(V::cons(a[0].clone(), a[1].clone()))
    }),
    ("LIST", |_, a| Ok(V::list(a))),
    ("VL-LIST*", |_, a| {
        let mut a = a;
        let tail = a.pop().unwrap_or(V::Nil);
        Ok(V::list_tail(a, tail))
    }),
    ("APPEND", |_, a| {
        let mut all = Vec::new();
        for (i, l) in a.iter().enumerate() {
            if !l.is_list() {
                return Err(bad("append", l));
            }
            if i + 1 == a.len() {
                return Ok(V::list_tail(all, l.clone()));
            }
            all.extend(l.items());
        }
        Ok(V::list(all))
    }),
    ("REVERSE", |_, a| {
        let mut v = list_arg(&a, 0, "reverse")?;
        v.reverse();
        Ok(V::list(v))
    }),
    ("LENGTH", |_, a| {
        Ok(V::Int(list_arg(&a, 0, "length")?.len() as i64))
    }),
    ("VL-LIST-LENGTH", |_, a| {
        Ok(V::Int(list_arg(&a, 0, "vl-list-length")?.len() as i64))
    }),
    ("NTH", |_, a| {
        let n = int(&a, 0, "nth")?;
        let l = list_arg(&a, 1, "nth")?;
        Ok(if n < 0 {
            V::Nil
        } else {
            l.get(n as usize).cloned().unwrap_or(V::Nil)
        })
    }),
    ("LAST", |_, a| {
        Ok(list_arg(&a, 0, "last")?.pop().unwrap_or(V::Nil))
    }),
    ("MEMBER", |_, a| {
        let x = arg(&a, 0);
        let mut l = arg(&a, 1);
        while let V::Cons(c) = &l {
            if equal(&c.0, &x, 0.0) {
                return Ok(l);
            }
            let n = c.1.clone();
            l = n;
        }
        Ok(V::Nil)
    }),
    ("ASSOC", |_, a| {
        let k = arg(&a, 0);
        Ok(list_arg(&a, 1, "assoc")?
            .into_iter()
            .find(|e| matches!(e, V::Cons(_)) && equal(&e.car(), &k, 0.0))
            .unwrap_or(V::Nil))
    }),
    ("SUBST", |_, a| {
        fn sub(new: &V, old: &V, l: &V) -> V {
            if equal(l, old, 0.0) {
                return new.clone();
            }
            match l {
                V::Cons(c) => V::cons(sub(new, old, &c.0), sub(new, old, &c.1)),
                o => o.clone(),
            }
        }
        Ok(sub(&arg(&a, 0), &arg(&a, 1), &arg(&a, 2)))
    }),
    ("VL-REMOVE", |_, a| {
        let x = arg(&a, 0);
        Ok(V::list(
            list_arg(&a, 1, "vl-remove")?
                .into_iter()
                .filter(|e| !equal(e, &x, 0.0))
                .collect(),
        ))
    }),
    ("VL-POSITION", |_, a| {
        let x = arg(&a, 0);
        Ok(list_arg(&a, 1, "vl-position")?
            .iter()
            .position(|e| equal(e, &x, 0.0))
            .map(|i| V::Int(i as i64))
            .unwrap_or(V::Nil))
    }),
    ("MAPCAR", |it, a| {
        need(&a, 2, "mapcar")?;
        let lists: Vec<Vec<V>> = (1..a.len())
            .map(|i| list_arg(&a, i, "mapcar"))
            .collect::<Result<_, _>>()?;
        let n = lists.iter().map(|l| l.len()).min().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            out.push(it.apply(&a[0], lists.iter().map(|l| l[i].clone()).collect())?);
        }
        Ok(V::list(out))
    }),
    ("MAPCAN", |it, a| {
        need(&a, 2, "mapcan")?;
        let lists: Vec<Vec<V>> = (1..a.len())
            .map(|i| list_arg(&a, i, "mapcan"))
            .collect::<Result<_, _>>()?;
        let n = lists.iter().map(|l| l.len()).min().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            out.extend(
                it.apply(&a[0], lists.iter().map(|l| l[i].clone()).collect())?
                    .items(),
            );
        }
        Ok(V::list(out))
    }),
    ("APPLY", |it, a| {
        need(&a, 2, "apply")?;
        let args = list_arg(&a, 1, "apply")?;
        it.apply(&a[0], args)
    }),
    ("EVAL", |it, a| it.eval(&arg(&a, 0))),
    ("SET", |it, a| {
        let V::Sym(s) = arg(&a, 0) else {
            return Err(bad("set", &arg(&a, 0)));
        };
        it.set(s, arg(&a, 1));
        Ok(arg(&a, 1))
    }),
    ("READ", |_, a| {
        let s = st(&a, 0, "read")?;
        Ok(crate::value::parse(&s)?
            .into_iter()
            .next()
            .unwrap_or(V::Nil))
    }),
    ("VL-SORT", |it, a| {
        let mut v: Vec<(usize, V)> = list_arg(&a, 0, "vl-sort")?
            .into_iter()
            .enumerate()
            .collect();
        sort_with(it, &mut v, &arg(&a, 1))?;
        // vl-sort toglie i numeri doppi
        let mut out: Vec<V> = Vec::new();
        for (_, x) in v {
            if x.num().is_some() && out.last().is_some_and(|l| equal(l, &x, 0.0)) {
                continue;
            }
            out.push(x);
        }
        Ok(V::list(out))
    }),
    ("VL-SORT-I", |it, a| {
        let mut v: Vec<(usize, V)> = list_arg(&a, 0, "vl-sort-i")?
            .into_iter()
            .enumerate()
            .collect();
        sort_with(it, &mut v, &arg(&a, 1))?;
        Ok(V::list(
            v.into_iter().map(|(i, _)| V::Int(i as i64)).collect(),
        ))
    }),
    ("ACAD_STRLSORT", |_, a| {
        let mut v: Vec<String> = list_arg(&a, 0, "acad_strlsort")?
            .iter()
            .map(|x| {
                x.as_str()
                    .map(String::from)
                    .ok_or_else(|| bad("acad_strlsort", x))
            })
            .collect::<Result<_, _>>()?;
        v.sort();
        Ok(V::list(v.iter().map(|s| V::str(s)).collect()))
    }),
    ("VL-REMOVE-IF", |it, a| {
        let mut out = Vec::new();
        for x in list_arg(&a, 1, "vl-remove-if")? {
            if it.apply(&a[0], vec![x.clone()])?.is_nil() {
                out.push(x);
            }
        }
        Ok(V::list(out))
    }),
    ("VL-REMOVE-IF-NOT", |it, a| {
        let mut out = Vec::new();
        for x in list_arg(&a, 1, "vl-remove-if-not")? {
            if it.apply(&a[0], vec![x.clone()])?.truthy() {
                out.push(x);
            }
        }
        Ok(V::list(out))
    }),
    ("VL-MEMBER-IF", |it, a| {
        let mut l = arg(&a, 1);
        while let V::Cons(c) = l.clone() {
            if it.apply(&a[0], vec![c.0.clone()])?.truthy() {
                return Ok(l);
            }
            l = c.1.clone();
        }
        Ok(V::Nil)
    }),
    ("VL-MEMBER-IF-NOT", |it, a| {
        let mut l = arg(&a, 1);
        while let V::Cons(c) = l.clone() {
            if it.apply(&a[0], vec![c.0.clone()])?.is_nil() {
                return Ok(l);
            }
            l = c.1.clone();
        }
        Ok(V::Nil)
    }),
    ("VL-SOME", |it, a| {
        need(&a, 2, "vl-some")?;
        let lists: Vec<Vec<V>> = (1..a.len())
            .map(|i| list_arg(&a, i, "vl-some"))
            .collect::<Result<_, _>>()?;
        let n = lists.iter().map(|l| l.len()).min().unwrap_or(0);
        for i in 0..n {
            let r = it.apply(&a[0], lists.iter().map(|l| l[i].clone()).collect())?;
            if r.truthy() {
                return Ok(r);
            }
        }
        Ok(V::Nil)
    }),
    ("VL-EVERY", |it, a| {
        need(&a, 2, "vl-every")?;
        let lists: Vec<Vec<V>> = (1..a.len())
            .map(|i| list_arg(&a, i, "vl-every"))
            .collect::<Result<_, _>>()?;
        let n = lists.iter().map(|l| l.len()).min().unwrap_or(0);
        for i in 0..n {
            if it
                .apply(&a[0], lists.iter().map(|l| l[i].clone()).collect())?
                .is_nil()
            {
                return Ok(V::Nil);
            }
        }
        Ok(V::t())
    }),
    // ---------- stringhe ----------
    ("STRCAT", |_, a| {
        let mut s = String::new();
        for v in &a {
            s.push_str(v.as_str().ok_or_else(|| bad("strcat", v))?);
        }
        Ok(V::str(&s))
    }),
    ("STRLEN", |_, a| {
        let mut n = 0;
        for v in &a {
            n += v.as_str().ok_or_else(|| bad("strlen", v))?.chars().count();
        }
        Ok(V::Int(n as i64))
    }),
    ("SUBSTR", |_, a| {
        let s: Vec<char> = st(&a, 0, "substr")?.chars().collect();
        let start = int(&a, 1, "substr")?;
        if start < 1 {
            return Err(bad("substr", &arg(&a, 1)));
        }
        let st0 = ((start - 1) as usize).min(s.len());
        let len = if a.len() > 2 {
            int(&a, 2, "substr")?.max(0) as usize
        } else {
            s.len()
        };
        let end = (st0 + len).min(s.len());
        Ok(V::str(&s[st0..end].iter().collect::<String>()))
    }),
    ("STRCASE", |_, a| {
        let s = st(&a, 0, "strcase")?;
        Ok(V::str(&if arg(&a, 1).truthy() {
            s.to_lowercase()
        } else {
            s.to_uppercase()
        }))
    }),
    ("ATOI", |_, a| {
        let s = st(&a, 0, "atoi")?;
        let t = s.trim_start();
        let mut end = 0;
        for (i, c) in t.char_indices() {
            if c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+')) {
                end = i + 1;
            } else {
                break;
            }
        }
        Ok(V::Int(t[..end].parse().unwrap_or(0)))
    }),
    ("ATOF", |_, a| {
        let s = st(&a, 0, "atof")?;
        let t = s.trim_start();
        let mut best = 0.0;
        for end in (1..=t.len()).rev() {
            if t.is_char_boundary(end) {
                if let Ok(v) = t[..end].parse::<f64>() {
                    best = v;
                    break;
                }
            }
        }
        Ok(V::Real(best))
    }),
    ("ITOA", |_, a| Ok(V::str(&int(&a, 0, "itoa")?.to_string()))),
    ("CHR", |_, a| {
        Ok(V::str(
            &char::from_u32(int(&a, 0, "chr")? as u32)
                .map(String::from)
                .unwrap_or_default(),
        ))
    }),
    ("ASCII", |_, a| {
        Ok(V::Int(
            st(&a, 0, "ascii")?
                .chars()
                .next()
                .map(|c| c as i64)
                .unwrap_or(0),
        ))
    }),
    ("RTOS", |it, a| {
        let x = num(&a, 0, "rtos")?;
        let mode = if a.len() > 1 { int(&a, 1, "rtos")? } else { 2 };
        let prec = if a.len() > 2 {
            int(&a, 2, "rtos")?
        } else {
            match host(it, Req::GetVar("LUPREC".into()))? {
                DV::Int(i) => i,
                _ => 4,
            }
        };
        Ok(V::str(&rtos_s(x, mode, prec)))
    }),
    ("ANGTOS", |it, a| {
        let x = angle_norm(num(&a, 0, "angtos")?);
        let mode = if a.len() > 1 {
            int(&a, 1, "angtos")?
        } else {
            0
        };
        let prec = if a.len() > 2 {
            int(&a, 2, "angtos")?
        } else {
            match host(it, Req::GetVar("AUPREC".into()))? {
                DV::Int(i) => i,
                _ => 0,
            }
        };
        Ok(V::str(&match mode {
            3 => format!("{}r", rtos_s(x, 2, prec)),
            2 => format!("{}g", rtos_s(x.to_degrees() * 400.0 / 360.0, 2, prec)),
            1 => {
                let d = x.to_degrees();
                let deg = d.floor();
                let m = ((d - deg) * 60.0).floor();
                let s = ((d - deg) * 60.0 - m) * 60.0;
                format!("{}d{}'{}\"", deg, m, rtos_s(s, 2, (prec - 4).max(0)))
            }
            _ => rtos_s(x.to_degrees(), 2, prec),
        }))
    }),
    ("DISTOF", |_, a| {
        let s = st(&a, 0, "distof")?;
        Ok(s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .map(V::Real)
            .unwrap_or(V::Nil))
    }),
    ("ANGTOF", |_, a| {
        let s = st(&a, 0, "angtof")?;
        let mode = if a.len() > 1 {
            int(&a, 1, "angtof")?
        } else {
            0
        };
        let t = s.trim().trim_end_matches(['r', 'g', 'd']);
        Ok(match t.parse::<f64>() {
            Ok(v) => V::Real(match mode {
                3 => v,
                2 => (v * 360.0 / 400.0).to_radians(),
                _ => v.to_radians(),
            }),
            Err(_) => V::Nil,
        })
    }),
    ("WCMATCH", |_, a| {
        Ok(V::bool(wcmatch(
            &st(&a, 0, "wcmatch")?,
            &st(&a, 1, "wcmatch")?,
        )))
    }),
    ("VL-STRING-SEARCH", |_, a| {
        let p: Vec<char> = st(&a, 0, "vl-string-search")?.chars().collect();
        let s: Vec<char> = st(&a, 1, "vl-string-search")?.chars().collect();
        let start = if a.len() > 2 {
            int(&a, 2, "vl-string-search")?.max(0) as usize
        } else {
            0
        };
        Ok(find_sub(&s, &p, start)
            .map(|i| V::Int(i as i64))
            .unwrap_or(V::Nil))
    }),
    ("VL-STRING-SUBST", |_, a| {
        let new: Vec<char> = st(&a, 0, "vl-string-subst")?.chars().collect();
        let old: Vec<char> = st(&a, 1, "vl-string-subst")?.chars().collect();
        let mut s: Vec<char> = st(&a, 2, "vl-string-subst")?.chars().collect();
        let start = if a.len() > 3 {
            int(&a, 3, "vl-string-subst")?.max(0) as usize
        } else {
            0
        };
        if let Some(i) = find_sub(&s, &old, start) {
            s.splice(i..i + old.len(), new);
        }
        Ok(V::str(&s.iter().collect::<String>()))
    }),
    ("VL-STRING-TRIM", |_, a| {
        let set = st(&a, 0, "vl-string-trim")?;
        Ok(V::str(
            st(&a, 1, "vl-string-trim")?.trim_matches(|c| set.contains(c)),
        ))
    }),
    ("VL-STRING-LEFT-TRIM", |_, a| {
        let set = st(&a, 0, "vl-string-left-trim")?;
        Ok(V::str(
            st(&a, 1, "vl-string-left-trim")?.trim_start_matches(|c| set.contains(c)),
        ))
    }),
    ("VL-STRING-RIGHT-TRIM", |_, a| {
        let set = st(&a, 0, "vl-string-right-trim")?;
        Ok(V::str(
            st(&a, 1, "vl-string-right-trim")?.trim_end_matches(|c| set.contains(c)),
        ))
    }),
    ("VL-STRING-POSITION", |_, a| {
        let code = int(&a, 0, "vl-string-position")?;
        let s: Vec<char> = st(&a, 1, "vl-string-position")?.chars().collect();
        let start = if a.len() > 2 && arg(&a, 2).truthy() {
            int(&a, 2, "vl-string-position")?.max(0) as usize
        } else {
            0
        };
        let from_end = arg(&a, 3).truthy();
        let c = char::from_u32(code as u32).unwrap_or('\0');
        let r = if from_end {
            s.iter().rposition(|&x| x == c)
        } else {
            s.iter()
                .skip(start)
                .position(|&x| x == c)
                .map(|i| i + start)
        };
        Ok(r.map(|i| V::Int(i as i64)).unwrap_or(V::Nil))
    }),
    ("VL-STRING-TRANSLATE", |_, a| {
        let src: Vec<char> = st(&a, 0, "vl-string-translate")?.chars().collect();
        let dst: Vec<char> = st(&a, 1, "vl-string-translate")?.chars().collect();
        let s = st(&a, 2, "vl-string-translate")?;
        Ok(V::str(
            &s.chars()
                .map(|c| match src.iter().position(|&x| x == c) {
                    Some(i) => *dst.get(i).or(dst.last()).unwrap_or(&c),
                    None => c,
                })
                .collect::<String>(),
        ))
    }),
    ("VL-STRING->LIST", |_, a| {
        Ok(V::list(
            st(&a, 0, "vl-string->list")?
                .chars()
                .map(|c| V::Int(c as i64))
                .collect(),
        ))
    }),
    ("VL-LIST->STRING", |_, a| {
        let mut s = String::new();
        for v in list_arg(&a, 0, "vl-list->string")? {
            let V::Int(i) = v else {
                return Err(bad("vl-list->string", &v));
            };
            s.push(char::from_u32(i as u32).unwrap_or('?'));
        }
        Ok(V::str(&s))
    }),
    ("VL-PRINC-TO-STRING", |_, a| {
        Ok(V::str(&show(&arg(&a, 0), false)))
    }),
    ("VL-PRIN1-TO-STRING", |_, a| {
        Ok(V::str(&show(&arg(&a, 0), true)))
    }),
    ("VL-SYMBOL-NAME", |_, a| match arg(&a, 0) {
        V::Sym(s) => Ok(V::str(&s)),
        v => Err(bad("vl-symbol-name", &v)),
    }),
    ("VL-SYMBOL-VALUE", |it, a| match arg(&a, 0) {
        V::Sym(s) => Ok(it.get(&s)),
        v => Err(bad("vl-symbol-value", &v)),
    }),
    ("VL-SYMBOLP", |_, a| {
        Ok(V::bool(matches!(arg(&a, 0), V::Sym(_))))
    }),
    ("VL-FILENAME-BASE", |_, a| {
        let s = st(&a, 0, "vl-filename-base")?;
        Ok(V::str(
            std::path::Path::new(&s.replace('\\', "/"))
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or(""),
        ))
    }),
    ("VL-FILENAME-EXTENSION", |_, a| {
        let s = st(&a, 0, "vl-filename-extension")?;
        Ok(std::path::Path::new(&s)
            .extension()
            .and_then(|x| x.to_str())
            .map(|e| V::str(&format!(".{e}")))
            .unwrap_or(V::Nil))
    }),
    ("VL-FILENAME-DIRECTORY", |_, a| {
        let s = st(&a, 0, "vl-filename-directory")?;
        let i = s.rfind(['/', '\\']).unwrap_or(0);
        Ok(V::str(&s[..i]))
    }),
    // ---------- uscita ----------
    ("PRINC", |it, a| {
        let v = arg(&a, 0);
        if !a.is_empty() {
            it.host.print(&s_of(&v));
        }
        Ok(if a.is_empty() { V::sym("") } else { v })
    }),
    ("PRIN1", |it, a| {
        let v = arg(&a, 0);
        if !a.is_empty() {
            it.host.print(&show(&v, true));
        }
        Ok(if a.is_empty() { V::sym("") } else { v })
    }),
    ("PRINT", |it, a| {
        let v = arg(&a, 0);
        it.host.print(&format!("\n{} ", show(&v, true)));
        Ok(v)
    }),
    ("TERPRI", |it, _| {
        it.host.print("\n");
        Ok(V::Nil)
    }),
    ("PROMPT", |it, a| {
        it.host.print(&st(&a, 0, "prompt")?);
        Ok(V::Nil)
    }),
    ("ALERT", |it, a| {
        host(it, Req::Alert(st(&a, 0, "alert")?))?;
        Ok(V::Nil)
    }),
    ("EXIT", |_, _| {
        Err(LErr {
            msg: "exit".into(),
            exit: true,
            handled: false,
        })
    }),
    ("QUIT", |_, _| {
        Err(LErr {
            msg: "quit".into(),
            exit: true,
            handled: false,
        })
    }),
    ("ERROR", |_, a| Err(LErr::msg(s_of(&arg(&a, 0))))),
    ("VL-EXIT-WITH-ERROR", |_, a| {
        Err(LErr::msg(s_of(&arg(&a, 0))))
    }),
    ("VL-CATCH-ALL-APPLY", |it, a| {
        need(&a, 2, "vl-catch-all-apply")?;
        let args = list_arg(&a, 1, "vl-catch-all-apply")?;
        it.catching += 1;
        let r = it.apply(&a[0], args);
        it.catching -= 1;
        match r {
            Ok(v) => Ok(v),
            Err(e) if !e.exit => Ok(V::CatchErr(e.msg.into())),
            Err(e) => Err(e),
        }
    }),
    ("VL-CATCH-ALL-ERROR-P", |_, a| {
        Ok(V::bool(matches!(arg(&a, 0), V::CatchErr(_))))
    }),
    ("VL-CATCH-ALL-ERROR-MESSAGE", |_, a| match arg(&a, 0) {
        V::CatchErr(m) => Ok(V::str(&m)),
        v => Err(bad("vl-catch-all-error-message", &v)),
    }),
    ("VL-LOAD-COM", |_, _| Ok(V::Nil)),
    ("VL-LOAD-ALL", |_, _| Ok(V::Nil)),
    ("VL-ACAD-DEFUN", |_, a| Ok(arg(&a, 0))),
    ("TEXTSCR", |_, _| Ok(V::Nil)),
    ("GRAPHSCR", |_, _| Ok(V::Nil)),
    ("REDRAW", |_, _| Ok(V::Nil)),
    ("GRCLEAR", |_, _| Ok(V::Nil)),
    ("ENTUPD", |_, a| Ok(arg(&a, 0))),
    ("VER", |_, _| Ok(V::str("GB-LISP 1.0 (Rust)"))),
    ("GETENV", |_, a| {
        Ok(std::env::var(st(&a, 0, "getenv")?)
            .map(|s| V::str(&s))
            .unwrap_or(V::Nil))
    }),
    ("LOAD", f_load),
    ("FINDFILE", |_, a| {
        let s = st(&a, 0, "findfile")?;
        Ok(if std::path::Path::new(&s).exists() {
            V::str(&s)
        } else {
            V::Nil
        })
    }),
    ("GETCNAME", |_, a| {
        let s = st(&a, 0, "getcname")?;
        Ok(V::str(s.trim_start_matches(['_', '.'])))
    }),
    ("CVUNIT", |_, a| {
        let x = num(&a, 0, "cvunit")?;
        match (
            cvunit_factor(&st(&a, 1, "cvunit")?),
            cvunit_factor(&st(&a, 2, "cvunit")?),
        ) {
            (Some(f), Some(t)) => Ok(V::Real(x * f / t)),
            _ => Ok(V::Nil),
        }
    }),
    // ---------- geometria ----------
    ("POLAR", |_, a| {
        let (x, y, z) = pt(&a, 0, "polar")?;
        let (ang, d) = (num(&a, 1, "polar")?, num(&a, 2, "polar")?);
        let two_d = arg(&a, 0).items().len() == 2;
        let (nx, ny) = (x + d * ang.cos(), y + d * ang.sin());
        Ok(if two_d {
            V::list(vec![V::Real(nx), V::Real(ny)])
        } else {
            V::pt(nx, ny, z)
        })
    }),
    ("ANGLE", |_, a| {
        let (p, q) = (pt(&a, 0, "angle")?, pt(&a, 1, "angle")?);
        Ok(V::Real(angle_norm((q.1 - p.1).atan2(q.0 - p.0))))
    }),
    ("DISTANCE", |_, a| {
        let (p, q) = (pt(&a, 0, "distance")?, pt(&a, 1, "distance")?);
        Ok(V::Real(
            ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2) + (q.2 - p.2).powi(2)).sqrt(),
        ))
    }),
    ("INTERS", |_, a| {
        let (p1, p2, p3, p4) = (
            pt(&a, 0, "inters")?,
            pt(&a, 1, "inters")?,
            pt(&a, 2, "inters")?,
            pt(&a, 3, "inters")?,
        );
        let on_seg = a.len() < 5 || arg(&a, 4).truthy();
        let d = (p2.0 - p1.0) * (p4.1 - p3.1) - (p2.1 - p1.1) * (p4.0 - p3.0);
        if d.abs() < 1e-14 {
            return Ok(V::Nil);
        }
        let t = ((p3.0 - p1.0) * (p4.1 - p3.1) - (p3.1 - p1.1) * (p4.0 - p3.0)) / d;
        let u = ((p3.0 - p1.0) * (p2.1 - p1.1) - (p3.1 - p1.1) * (p2.0 - p1.0)) / d;
        let eps = 1e-10;
        if on_seg && (t < -eps || t > 1.0 + eps || u < -eps || u > 1.0 + eps) {
            return Ok(V::Nil);
        }
        Ok(V::pt(
            p1.0 + t * (p2.0 - p1.0),
            p1.1 + t * (p2.1 - p1.1),
            p1.2 + t * (p2.2 - p1.2),
        ))
    }),
    ("TRANS", |_, a| Ok(arg(&a, 0))),
    ("OSNAP", |_, a| Ok(arg(&a, 0))),
    // ---------- input ----------
    ("INITGET", |it, a| {
        let mut bits = 0;
        let mut kws = Vec::new();
        for v in &a {
            match v {
                V::Int(i) => bits = *i,
                V::Str(s) => kws = s.split_whitespace().map(String::from).collect(),
                _ => {}
            }
        }
        it.initget = (bits, kws);
        Ok(V::Nil)
    }),
    ("GETPOINT", |it, a| {
        let (b, m) = pt_msg(&a);
        input(it, InKind::Point, m, b)
    }),
    ("GETCORNER", |it, a| {
        let (b, m) = pt_msg(&a);
        input(it, InKind::Corner, m, b)
    }),
    ("GETDIST", |it, a| {
        let (b, m) = pt_msg(&a);
        input(it, InKind::Dist, m, b)
    }),
    ("GETANGLE", |it, a| {
        let (b, m) = pt_msg(&a);
        input(it, InKind::Angle, m, b)
    }),
    ("GETORIENT", |it, a| {
        let (b, m) = pt_msg(&a);
        input(it, InKind::Angle, m, b)
    }),
    ("GETREAL", |it, a| {
        let m = a.first().map(s_of).unwrap_or_default();
        input(it, InKind::Real, m, None)
    }),
    ("GETINT", |it, a| {
        let m = a.first().map(s_of).unwrap_or_default();
        input(it, InKind::Int, m, None)
    }),
    ("GETSTRING", |it, a| {
        let (cr, m) = match a.len() {
            0 => (false, String::new()),
            1 => match &a[0] {
                V::Str(s) => (false, s.to_string()),
                v => (v.truthy(), String::new()),
            },
            _ => (a[0].truthy(), s_of(&a[1])),
        };
        input(it, InKind::Str(cr), m, None)
    }),
    ("GETKWORD", |it, a| {
        let m = a.first().map(s_of).unwrap_or_default();
        input(it, InKind::Kword, m, None)
    }),
    ("ENTSEL", |it, a| {
        let m = a
            .first()
            .map(s_of)
            .unwrap_or_else(|| "Selezionare oggetto: ".into());
        input(it, InKind::EntSel, m, None)
    }),
    ("NENTSEL", |it, a| {
        let m = a
            .first()
            .map(s_of)
            .unwrap_or_else(|| "Selezionare oggetto: ".into());
        input(it, InKind::EntSel, m, None)
    }),
    // ---------- disegno ----------
    ("COMMAND", |it, a| {
        host(it, Req::Command(a.iter().map(to_dv).collect()))?;
        Ok(V::Nil)
    }),
    ("VL-CMDF", |it, a| {
        host(it, Req::Command(a.iter().map(to_dv).collect()))?;
        Ok(V::t())
    }),
    ("COMMAND-S", |it, a| {
        host(it, Req::Command(a.iter().map(to_dv).collect()))?;
        Ok(V::Nil)
    }),
    ("ENTGET", |it, a| match arg(&a, 0) {
        V::Ename(e) => hv(it, Req::EntGet(e)),
        v => Err(bad("entget", &v)),
    }),
    ("ENTMOD", |it, a| {
        let l = arg(&a, 0);
        if !matches!(l, V::Cons(_)) {
            return Err(bad("entmod", &l));
        }
        let r = host(it, Req::EntMod(to_dv(&l)))?;
        Ok(if r.is_nil() { V::Nil } else { l })
    }),
    ("ENTMAKE", |it, a| {
        let l = arg(&a, 0);
        if !matches!(l, V::Cons(_)) {
            return Err(bad("entmake", &l));
        }
        let r = host(it, Req::EntMake(to_dv(&l)))?;
        Ok(if r.is_nil() { V::Nil } else { l })
    }),
    ("ENTMAKEX", |it, a| {
        let l = arg(&a, 0);
        hv(it, Req::EntMake(to_dv(&l)))
    }),
    ("ENTDEL", |it, a| match arg(&a, 0) {
        V::Ename(e) => {
            host(it, Req::EntDel(e))?;
            Ok(V::Ename(e))
        }
        v => Err(bad("entdel", &v)),
    }),
    ("ENTLAST", |it, _| hv(it, Req::EntLast)),
    ("ENTNEXT", |it, a| match arg(&a, 0) {
        V::Ename(e) => hv(it, Req::EntNext(Some(e))),
        V::Nil => hv(it, Req::EntNext(None)),
        v => Err(bad("entnext", &v)),
    }),
    ("HANDENT", |it, a| {
        hv(it, Req::Handent(st(&a, 0, "handent")?))
    }),
    ("SSGET", |it, a| {
        let mut i = 0;
        let mut mode = None;
        if let Some(V::Str(s)) = a.first() {
            mode = Some(
                s.to_uppercase()
                    .trim_start_matches(['_', '+', '.', ':'])
                    .to_string(),
            );
            i = 1;
        }
        let mut pts = Vec::new();
        let mut filter = DV::Nil;
        for v in &a[i.min(a.len())..] {
            if v.point().is_some() && pts.len() < 2 && !matches!(v.car(), V::Cons(_)) {
                pts.push(to_dv(v));
            } else if matches!(v, V::Cons(_)) {
                // una lista di punti (per "F", "WP", "CP") o il filtro
                if v.car().point().is_some()
                    && mode
                        .as_deref()
                        .is_some_and(|m| matches!(m, "F" | "WP" | "CP"))
                {
                    pts.push(to_dv(v));
                } else {
                    filter = to_dv(v);
                }
            }
        }
        let mut it2 = pts.into_iter();
        let r = host(
            it,
            Req::SsGet {
                mode,
                a: it2.next().unwrap_or(DV::Nil),
                b: it2.next().unwrap_or(DV::Nil),
                filter,
            },
        )?;
        Ok(match r {
            DV::Ss(v) if !v.is_empty() => V::Ss(Rc::new(RefCell::new(v))),
            _ => V::Nil,
        })
    }),
    ("SSADD", |_, a| {
        if a.is_empty() {
            return Ok(V::Ss(Rc::new(RefCell::new(vec![]))));
        }
        let V::Ename(e) = arg(&a, 0) else {
            return Err(bad("ssadd", &arg(&a, 0)));
        };
        let ss = if a.len() > 1 {
            ss_of(&a[1], "ssadd")?
        } else {
            Rc::new(RefCell::new(vec![]))
        };
        if !ss.borrow().contains(&e) {
            ss.borrow_mut().push(e);
        }
        Ok(V::Ss(ss))
    }),
    ("SSDEL", |_, a| {
        let V::Ename(e) = arg(&a, 0) else {
            return Err(bad("ssdel", &arg(&a, 0)));
        };
        let ss = ss_of(&arg(&a, 1), "ssdel")?;
        let had = ss.borrow().contains(&e);
        ss.borrow_mut().retain(|x| *x != e);
        Ok(if had { V::Ss(ss) } else { V::Nil })
    }),
    ("SSLENGTH", |_, a| {
        Ok(V::Int(ss_of(&arg(&a, 0), "sslength")?.borrow().len() as i64))
    }),
    ("SSNAME", |_, a| {
        let ss = ss_of(&arg(&a, 0), "ssname")?;
        let i = num(&a, 1, "ssname")? as i64;
        let v = ss.borrow();
        Ok(if i < 0 {
            V::Nil
        } else {
            v.get(i as usize).map(|e| V::Ename(*e)).unwrap_or(V::Nil)
        })
    }),
    ("SSMEMB", |_, a| {
        let V::Ename(e) = arg(&a, 0) else {
            return Err(bad("ssmemb", &arg(&a, 0)));
        };
        let ss = ss_of(&arg(&a, 1), "ssmemb")?;
        let has = ss.borrow().contains(&e);
        Ok(if has { V::Ename(e) } else { V::Nil })
    }),
    ("SSSETFIRST", |it, a| {
        let ids = match arg(&a, 1) {
            V::Ss(s) => s.borrow().clone(),
            _ => vec![],
        };
        host(it, Req::SsSetFirst(ids))?;
        Ok(V::list(vec![V::Nil, arg(&a, 1)]))
    }),
    ("SSGETFIRST", |it, _| {
        let r = host(it, Req::SsGetFirst)?;
        Ok(V::list(vec![
            V::Nil,
            match r {
                DV::Ss(v) if !v.is_empty() => V::Ss(Rc::new(RefCell::new(v))),
                _ => V::Nil,
            },
        ]))
    }),
    ("GETVAR", |it, a| {
        hv(it, Req::GetVar(st(&a, 0, "getvar")?.to_uppercase()))
    }),
    ("SETVAR", |it, a| {
        let n = st(&a, 0, "setvar")?.to_uppercase();
        host(it, Req::SetVar(n, to_dv(&arg(&a, 1))))?;
        Ok(arg(&a, 1))
    }),
    ("TBLSEARCH", |it, a| {
        hv(
            it,
            Req::TblSearch(
                st(&a, 0, "tblsearch")?.to_uppercase(),
                st(&a, 1, "tblsearch")?,
            ),
        )
    }),
    ("TBLNEXT", |it, a| {
        hv(
            it,
            Req::TblNext(st(&a, 0, "tblnext")?.to_uppercase(), arg(&a, 1).truthy()),
        )
    }),
    ("TBLOBJNAME", |it, a| {
        let r = host(
            it,
            Req::TblSearch(
                st(&a, 0, "tblobjname")?.to_uppercase(),
                st(&a, 1, "tblobjname")?,
            ),
        )?;
        Ok(if r.is_nil() { V::Nil } else { V::Ename(0) })
    }),
];
