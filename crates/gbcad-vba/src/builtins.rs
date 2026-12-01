//! Funzioni e costanti predefinite di VBA (e le costanti di AutoCAD più usate).

use gbcad_lisp::{InKind, Req, DV};

use crate::value::*;
use crate::vm::*;

pub fn constant(n: &str) -> Option<Value> {
    let i = |x: i64| Some(Value::Int(x));
    match n {
        "VBCRLF" | "VBNEWLINE" => Some(Value::str("\r\n")),
        "VBCR" => Some(Value::str("\r")),
        "VBLF" => Some(Value::str("\n")),
        "VBTAB" => Some(Value::str("\t")),
        "VBNULLSTRING" => Some(Value::str("")),
        "VBNULLCHAR" => Some(Value::str("\0")),
        "VBBACK" => Some(Value::str("\u{8}")),
        "VBOKONLY" => i(0),
        "VBOKCANCEL" => i(1),
        "VBABORTRETRYIGNORE" => i(2),
        "VBYESNOCANCEL" => i(3),
        "VBYESNO" => i(4),
        "VBRETRYCANCEL" => i(5),
        "VBCRITICAL" => i(16),
        "VBQUESTION" => i(32),
        "VBEXCLAMATION" => i(48),
        "VBINFORMATION" => i(64),
        "VBDEFAULTBUTTON1" => i(0),
        "VBDEFAULTBUTTON2" => i(256),
        "VBDEFAULTBUTTON3" => i(512),
        "VBAPPLICATIONMODAL" => i(0),
        "VBSYSTEMMODAL" => i(4096),
        "VBOK" => i(1),
        "VBCANCEL" => i(2),
        "VBABORT" => i(3),
        "VBRETRY" => i(4),
        "VBIGNORE" => i(5),
        "VBYES" => i(6),
        "VBNO" => i(7),
        "VBTRUE" => i(-1),
        "VBFALSE" => i(0),
        "VBBINARYCOMPARE" => i(0),
        "VBTEXTCOMPARE" => i(1),
        "VBEMPTY" => i(0),
        "VBNULL" => i(1),
        "VBINTEGER" => i(2),
        "VBLONG" => i(3),
        "VBSINGLE" => i(4),
        "VBDOUBLE" => i(5),
        "VBDATE" => i(7),
        "VBSTRING" => i(8),
        "VBOBJECT" => i(9),
        "VBBOOLEAN" => i(11),
        "VBVARIANT" => i(12),
        "VBARRAY" => i(8192),
        "VBUPPERCASE" => i(1),
        "VBLOWERCASE" => i(2),
        "VBPROPERCASE" => i(3),
        "VBOBJECTERROR" => i(-2147221504),
        "VBSUNDAY" => i(1),
        "VBMONDAY" => i(2),
        // colori ACI
        "ACBYBLOCK" => i(0),
        "ACRED" => i(1),
        "ACYELLOW" => i(2),
        "ACGREEN" => i(3),
        "ACCYAN" => i(4),
        "ACBLUE" => i(5),
        "ACMAGENTA" => i(6),
        "ACWHITE" => i(7),
        "ACBYLAYER" => i(256),
        // spazi
        "ACPAPERSPACE" => i(0),
        "ACMODELSPACE" => i(1),
        // selezioni
        "ACSELECTIONSETWINDOW" => i(0),
        "ACSELECTIONSETCROSSING" => i(1),
        "ACSELECTIONSETFENCE" => i(2),
        "ACSELECTIONSETPREVIOUS" => i(3),
        "ACSELECTIONSETLAST" => i(4),
        "ACSELECTIONSETALL" => i(5),
        "ACSELECTIONSETWINDOWPOLYGON" => i(6),
        "ACSELECTIONSETCROSSINGPOLYGON" => i(7),
        // estensione delle intersezioni
        "ACEXTENDNONE" => i(0),
        "ACEXTENDTHISENTITY" => i(1),
        "ACEXTENDOTHERENTITY" => i(2),
        "ACEXTENDBOTH" => i(3),
        // unità per RealToString / AngleToString
        "ACSCIENTIFIC" => i(1),
        "ACDECIMAL" => i(2),
        "ACENGINEERING" => i(3),
        "ACARCHITECTURAL" => i(4),
        "ACFRACTIONAL" => i(5),
        "ACDEFAULTUNITS" => i(-1),
        "ACDEGREES" => i(0),
        "ACDEGREEMINUTESECONDS" => i(1),
        "ACGRADS" => i(2),
        "ACRADIANS" => i(3),
        // zoom
        "ACZOOMSCALEDABSOLUTE" => i(0),
        "ACZOOMSCALEDRELATIVE" => i(1),
        "ACZOOMSCALEDRELATIVEPSPACE" => i(2),
        // allineamento del testo
        "ACALIGNMENTLEFT" => i(0),
        "ACALIGNMENTCENTER" => i(1),
        "ACALIGNMENTRIGHT" => i(2),
        "ACALIGNMENTALIGNED" => i(3),
        "ACALIGNMENTMIDDLE" => i(4),
        "ACALIGNMENTFIT" => i(5),
        // tratteggi
        "ACHATCHPATTERNTYPEUSERDEFINED" => i(0),
        "ACHATCHPATTERNTYPEPREDEFINED" => i(1),
        "ACHATCHPATTERNTYPECUSTOMDEFINED" => i(2),
        "ACHATCHLOOPTYPEDEFAULT" => i(0),
        "ACHATCHLOOPTYPEEXTERNAL" => i(1),
        // spessori di linea
        "ACLNWTBYLAYER" => i(-1),
        "ACLNWTBYBLOCK" => i(-2),
        "ACLNWTBYLWDEFAULT" => i(-3),
        "ACLNWT000" => i(0),
        "ACLNWT005" => i(5),
        "ACLNWT009" => i(9),
        "ACLNWT013" => i(13),
        "ACLNWT015" => i(15),
        "ACLNWT018" => i(18),
        "ACLNWT020" => i(20),
        "ACLNWT025" => i(25),
        "ACLNWT030" => i(30),
        "ACLNWT035" => i(35),
        "ACLNWT040" => i(40),
        "ACLNWT050" => i(50),
        "ACLNWT053" => i(53),
        "ACLNWT060" => i(60),
        "ACLNWT070" => i(70),
        "ACLNWT080" => i(80),
        "ACLNWT090" => i(90),
        "ACLNWT100" => i(100),
        "ACLNWT106" => i(106),
        "ACLNWT120" => i(120),
        "ACLNWT140" => i(140),
        "ACLNWT158" => i(158),
        "ACLNWT200" => i(200),
        "ACLNWT211" => i(211),
        "ACACTIVEVIEWPORT" => i(0),
        "ACALLVIEWPORTS" => i(1),
        "ACWORLD" => i(0),
        "ACUCS" => i(1),
        "ACDISPLAYDCS" => i(2),
        "ACPAPERSPACEDCS" => i(3),
        "ACOCS" => i(4),
        _ => None,
    }
}

/// MsgBox(Prompt:=…, Buttons:=…): rimette gli argomenti con nome nella posizione giusta.
pub fn reorder_named(func: &str, mut a: Vec<Value>, named: &[(usize, String)]) -> Vec<Value> {
    let order: &[&str] = match func {
        "MSGBOX" => &["PROMPT", "BUTTONS", "TITLE"],
        "INPUTBOX" => &["PROMPT", "TITLE", "DEFAULT"],
        "SPLIT" => &["EXPRESSION", "DELIMITER", "LIMIT", "COMPARE"],
        "REPLACE" => &["EXPRESSION", "FIND", "REPLACE", "START", "COUNT", "COMPARE"],
        "INSTR" => &["START", "STRING1", "STRING2", "COMPARE"],
        "FORMAT" => &["EXPRESSION", "FORMAT"],
        "ROUND" => &["NUMBER", "NUMDIGITSAFTERDECIMAL"],
        _ => return a,
    };
    let mut out: Vec<Value> = vec![Value::Missing; order.len().max(a.len())];
    let named_idx: Vec<usize> = named.iter().map(|x| x.0).collect();
    let mut pos = 0;
    for (i, v) in a.drain(..).enumerate() {
        if let Some((_, n)) = named.iter().find(|x| x.0 == i) {
            if let Some(k) = order.iter().position(|o| o == n) {
                out[k] = v;
            }
        } else if !named_idx.contains(&i) {
            out[pos] = v;
            pos += 1;
        }
    }
    while matches!(out.last(), Some(Value::Missing)) {
        out.pop();
    }
    out
}

fn arg(a: &[Value], i: usize) -> Option<&Value> {
    match a.get(i) {
        None | Some(Value::Missing) => None,
        Some(v) => Some(v),
    }
}

/* ---------------- date ---------------- */

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// Giorni dal 30/12/1899 (le date di VBA) al 1/1/1970.
const EPOCH: i64 = 25569;

pub fn date_serial(y: i64, m: i64, d: i64) -> f64 {
    // mesi e giorni fuori intervallo si riportano come fa VBA
    let y2 = y + (m - 1).div_euclid(12);
    let m2 = (m - 1).rem_euclid(12) + 1;
    (days_from_civil(y2, m2, 1) + EPOCH + d - 1) as f64
}
pub fn date_parts(s: f64) -> (i64, i64, i64, i64, i64, i64) {
    let days = s.floor() as i64;
    let mut secs = ((s - s.floor()) * 86400.0).round() as i64;
    let mut days = days;
    if secs >= 86400 {
        secs -= 86400;
        days += 1;
    }
    let (y, m, d) = civil_from_days(days - EPOCH);
    (y, m, d, secs / 3600, secs / 60 % 60, secs % 60)
}
pub fn now_serial() -> f64 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    secs / 86400.0 + EPOCH as f64 + local_offset_hours() / 24.0
}
fn local_offset_hours() -> f64 {
    std::env::var("GBCAD_TZ").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0)
}
pub fn fmt_date(s: f64) -> String {
    let (y, m, d, h, n, sec) = date_parts(s);
    if s.fract() == 0.0 {
        format!("{d:02}/{m:02}/{y}")
    } else if s.abs() < 1.0 {
        format!("{h:02}:{n:02}:{sec:02}")
    } else {
        format!("{d:02}/{m:02}/{y} {h:02}:{n:02}:{sec:02}")
    }
}
/// "31/12/2024", "2024-12-31", "12:30", "31/12/2024 12:30:00"
pub fn parse_date(s: &str) -> Option<f64> {
    let s = s.trim();
    let (dpart, tpart) = match s.split_once(' ') {
        Some((a, b)) if a.contains(['/', '-']) => (Some(a), Some(b)),
        _ if s.contains(':') => (None, Some(s)),
        _ => (Some(s), None),
    };
    let mut v = 0.0;
    if let Some(d) = dpart {
        let p: Vec<i64> = d.split(['/', '-', '.']).filter_map(|x| x.trim().parse().ok()).collect();
        if p.len() != 3 {
            return None;
        }
        v = if p[0] > 31 { date_serial(p[0], p[1], p[2]) } else { date_serial(if p[2] < 100 { p[2] + 2000 } else { p[2] }, p[1], p[0]) };
    }
    if let Some(t) = tpart {
        let p: Vec<f64> = t.split(':').filter_map(|x| x.trim().parse().ok()).collect();
        if p.is_empty() {
            return None;
        }
        v += (p[0] * 3600.0 + p.get(1).unwrap_or(&0.0) * 60.0 + p.get(2).unwrap_or(&0.0)) / 86400.0;
    }
    Some(v)
}

const MESI: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const GIORNI: [&str; 7] = ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"];

fn weekday(s: f64) -> i64 {
    // 1 = domenica
    ((s.floor() as i64 - 1).rem_euclid(7)) + 1
}

fn format_date(s: f64, f: &str) -> String {
    let (y, m, d, h, n, sec) = date_parts(s);
    let mut out = String::new();
    let cs: Vec<char> = f.chars().collect();
    let mut i = 0;
    let mut last_h = false;
    while i < cs.len() {
        let c = cs[i].to_ascii_lowercase();
        let mut k = i;
        while k < cs.len() && cs[k].to_ascii_lowercase() == c {
            k += 1;
        }
        let run = k - i;
        match c {
            'd' => out.push_str(&match run {
                1 => d.to_string(),
                2 => format!("{d:02}"),
                3 => GIORNI[(weekday(s) - 1) as usize][..3].to_string(),
                _ => GIORNI[(weekday(s) - 1) as usize].to_string(),
            }),
            'm' if last_h => {
                out.push_str(&if run == 1 { n.to_string() } else { format!("{n:02}") });
            }
            'm' => out.push_str(&match run {
                1 => m.to_string(),
                2 => format!("{m:02}"),
                3 => MESI[(m - 1) as usize][..3].to_string(),
                _ => MESI[(m - 1) as usize].to_string(),
            }),
            'y' => out.push_str(&if run <= 2 { format!("{:02}", y % 100) } else { y.to_string() }),
            'h' => out.push_str(&if run == 1 { h.to_string() } else { format!("{h:02}") }),
            'n' => out.push_str(&if run == 1 { n.to_string() } else { format!("{n:02}") }),
            's' => out.push_str(&if run == 1 { sec.to_string() } else { format!("{sec:02}") }),
            _ => {
                for _ in 0..run {
                    out.push(cs[i]);
                }
            }
        }
        if c == 'h' {
            last_h = true;
        } else if c.is_alphabetic() {
            last_h = false;
        }
        i = k;
    }
    out
}

/* ---------------- Format ---------------- */

fn group3(int: &str) -> String {
    let neg = int.starts_with('-');
    let digits = int.trim_start_matches('-');
    let mut out = String::new();
    for (k, ch) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

pub fn format_num(x: f64, f: &str) -> String {
    match f.to_lowercase().as_str() {
        "" | "general number" => return fmt_num(x),
        "fixed" => return format!("{:.2}", x),
        "standard" => {
            let s = format!("{:.2}", x);
            let (a, b) = s.split_once('.').unwrap_or((&s, "00"));
            return format!("{}.{b}", group3(a));
        }
        "percent" => return format!("{:.2}%", x * 100.0),
        "scientific" => return format!("{:.2E}", x).replace('E', "E+"),
        "yes/no" => return if x != 0.0 { "Sì" } else { "No" }.into(),
        "true/false" => return if x != 0.0 { "True" } else { "False" }.into(),
        "on/off" => return if x != 0.0 { "On" } else { "Off" }.into(),
        _ => {}
    }
    // sezioni positivo;negativo;zero
    let secs: Vec<&str> = f.split(';').collect();
    let (f, x) = if x < 0.0 && secs.len() > 1 && !secs[1].is_empty() {
        (secs[1], -x)
    } else if x == 0.0 && secs.len() > 2 && !secs[2].is_empty() {
        (secs[2], x)
    } else {
        (secs[0], x)
    };
    let is_ph = |c: char| matches!(c, '0' | '#' | '.' | ',');
    let cs: Vec<char> = f.chars().collect();
    let first = cs.iter().position(|&c| c == '0' || c == '#');
    let Some(first) = first else {
        return f.replace(['"', '\\'], "");
    };
    let mut last = first;
    for (k, &c) in cs.iter().enumerate().skip(first) {
        if is_ph(c) {
            last = k;
        } else {
            break;
        }
    }
    let prefix: String = cs[..first].iter().filter(|&&c| c != '"' && c != '\\').collect();
    let suffix: String = cs[last + 1..].iter().filter(|&&c| c != '"' && c != '\\').collect();
    let pat: String = cs[first..=last].iter().collect();
    let pct = suffix.contains('%') || prefix.contains('%');
    let x = if pct { x * 100.0 } else { x };
    let (ip, dp) = pat.split_once('.').unwrap_or((&pat, ""));
    let thousands = ip.contains(',');
    let min_int = ip.chars().filter(|&c| c == '0').count();
    let max_dec = dp.chars().filter(|&c| c == '0' || c == '#').count();
    let min_dec = dp.chars().take_while(|&c| c == '0').count();
    let s = format!("{:.*}", max_dec, x);
    let (mut a, mut b) = match s.split_once('.') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (s.clone(), String::new()),
    };
    while b.len() > min_dec && b.ends_with('0') {
        b.pop();
    }
    let neg = a.starts_with('-');
    let mut digits = a.trim_start_matches('-').to_string();
    if digits == "0" && min_int == 0 {
        digits.clear();
    }
    while digits.len() < min_int {
        digits.insert(0, '0');
    }
    if thousands && !digits.is_empty() {
        digits = group3(&digits);
    }
    a = if neg && (digits.chars().any(|c| c != '0' && c != ',') || b.chars().any(|c| c != '0')) { format!("-{digits}") } else { digits };
    let mut out = prefix;
    out.push_str(&a);
    if !b.is_empty() {
        out.push('.');
        out.push_str(&b);
    }
    out.push_str(&suffix);
    out
}

/// Like: * ? # [abc] [!abc] [a-z]
pub fn like(s: &str, p: &str, text: bool) -> bool {
    let (s, p) = if text { (s.to_lowercase(), p.to_lowercase()) } else { (s.to_string(), p.to_string()) };
    let s: Vec<char> = s.chars().collect();
    let p: Vec<char> = p.chars().collect();
    fn m(s: &[char], p: &[char]) -> bool {
        if p.is_empty() {
            return s.is_empty();
        }
        match p[0] {
            '*' => (0..=s.len()).any(|k| m(&s[k..], &p[1..])),
            '?' => !s.is_empty() && m(&s[1..], &p[1..]),
            '#' => !s.is_empty() && s[0].is_ascii_digit() && m(&s[1..], &p[1..]),
            '[' => {
                let Some(end) = p.iter().position(|&c| c == ']') else { return !s.is_empty() && s[0] == '[' && m(&s[1..], &p[1..]) };
                if s.is_empty() {
                    return false;
                }
                let set = &p[1..end];
                let (neg, set) = if set.first() == Some(&'!') { (true, &set[1..]) } else { (false, set) };
                let mut hit = false;
                let mut k = 0;
                while k < set.len() {
                    if k + 2 < set.len() && set[k + 1] == '-' {
                        if s[0] >= set[k] && s[0] <= set[k + 2] {
                            hit = true;
                        }
                        k += 3;
                    } else {
                        if s[0] == set[k] {
                            hit = true;
                        }
                        k += 1;
                    }
                }
                hit != neg && m(&s[1..], &p[end + 1..])
            }
            c => !s.is_empty() && s[0] == c && m(&s[1..], &p[1..]),
        }
    }
    m(&s, &p)
}

impl Vm {
    fn num_arg(&self, a: &[Value], i: usize) -> R<f64> {
        match arg(a, i) {
            Some(v) => self.to_f(v),
            None => std_err(449),
        }
    }
    fn str_arg(&self, a: &[Value], i: usize) -> R<String> {
        match arg(a, i) {
            Some(v) => self.to_s(v),
            None => std_err(449),
        }
    }
    fn int_arg(&self, a: &[Value], i: usize) -> R<i64> {
        match arg(a, i) {
            Some(v) => self.to_i(v),
            None => std_err(449),
        }
    }
    fn opt_int(&self, a: &[Value], i: usize, d: i64) -> R<i64> {
        match arg(a, i) {
            Some(v) => self.to_i(v),
            None => Ok(d),
        }
    }
    fn rnd(&mut self) -> f64 {
        // xorshift64*
        let mut x = self.rnd;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rnd = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Le funzioni di VBA. None se il nome non è una funzione predefinita.
    pub(crate) fn builtin(&mut self, n: &str, a: Vec<Value>) -> Option<R<Value>> {
        let r = (|| -> R<Value> {
            let a = &a;
            Ok(match n {
                // matematica
                "ABS" => match arg(a, 0) {
                    Some(Value::Int(i)) => Value::Int(i.abs()),
                    _ => Value::Dbl(self.num_arg(a, 0)?.abs()),
                },
                "SGN" => Value::Int(self.num_arg(a, 0)?.partial_cmp(&0.0).map(|o| o as i64).unwrap_or(0)),
                "SQR" => {
                    let x = self.num_arg(a, 0)?;
                    if x < 0.0 {
                        return std_err(5);
                    }
                    Value::Dbl(x.sqrt())
                }
                "SIN" => Value::Dbl(self.num_arg(a, 0)?.sin()),
                "COS" => Value::Dbl(self.num_arg(a, 0)?.cos()),
                "TAN" => Value::Dbl(self.num_arg(a, 0)?.tan()),
                "ATN" => Value::Dbl(self.num_arg(a, 0)?.atan()),
                "EXP" => Value::Dbl(self.num_arg(a, 0)?.exp()),
                "LOG" => {
                    let x = self.num_arg(a, 0)?;
                    if x <= 0.0 {
                        return std_err(5);
                    }
                    Value::Dbl(x.ln())
                }
                "INT" => match arg(a, 0) {
                    Some(Value::Int(i)) => Value::Int(*i),
                    _ => Value::Dbl(self.num_arg(a, 0)?.floor()),
                },
                "FIX" => match arg(a, 0) {
                    Some(Value::Int(i)) => Value::Int(*i),
                    _ => Value::Dbl(self.num_arg(a, 0)?.trunc()),
                },
                "ROUND" => {
                    let x = self.num_arg(a, 0)?;
                    let d = self.opt_int(a, 1, 0)?;
                    let k = 10f64.powi(d as i32);
                    let r = round_even((x * k * 1e9).round() / 1e9) / k;
                    if d == 0 {
                        Value::Dbl(r)
                    } else {
                        Value::Dbl(r)
                    }
                }
                "RND" => {
                    if let Some(v) = arg(a, 0) {
                        let x = self.to_f(v)?;
                        if x == 0.0 {
                            return Ok(Value::Dbl(self.last_rnd));
                        }
                    }
                    let r = self.rnd();
                    self.last_rnd = r;
                    Value::Dbl(r)
                }
                "ATAN2" => Value::Dbl(self.num_arg(a, 0)?.atan2(self.num_arg(a, 1)?)),
                // conversioni
                "CINT" | "CLNG" | "CLNGLNG" | "CLNGPTR" | "CBYTE" => {
                    let v = arg(a, 0).cloned().unwrap_or(Value::Empty);
                    let i = self.to_i(&v)?;
                    if n == "CINT" && !(-32768..=32767).contains(&i) {
                        return std_err(6);
                    }
                    Value::Int(i)
                }
                "CDBL" | "CSNG" | "CCUR" | "CDEC" => Value::Dbl(self.num_arg(a, 0)?),
                "CSTR" => Value::Str(self.str_arg(a, 0)?),
                "CBOOL" => Value::Bool(self.to_b(arg(a, 0).unwrap_or(&Value::Empty))?),
                "CDATE" | "DATEVALUE" | "TIMEVALUE" => match arg(a, 0) {
                    Some(Value::Str(s)) => Value::Date(parse_date(s).ok_or(()).or_else(|_| std_err(13))?),
                    Some(v) => Value::Date(self.to_f(v)?),
                    None => return std_err(449),
                },
                "CVAR" => arg(a, 0).cloned().unwrap_or(Value::Empty),
                "VAL" => {
                    let s = self.str_arg(a, 0)?;
                    let v = val_prefix(&s);
                    Value::Dbl(v)
                }
                "STR" => {
                    let x = self.num_arg(a, 0)?;
                    let s = fmt_num(x);
                    Value::Str(if x >= 0.0 { format!(" {s}") } else { s })
                }
                "HEX" => Value::Str(format!("{:X}", self.int_arg(a, 0)? as i32)),
                "OCT" => Value::Str(format!("{:o}", self.int_arg(a, 0)? as i32)),
                // testo
                "LEN" => match arg(a, 0) {
                    Some(Value::Null) => Value::Null,
                    Some(v) => Value::Int(self.to_s(v)?.chars().count() as i64),
                    None => Value::Int(0),
                },
                "LEFT" => {
                    let s = self.str_arg(a, 0)?;
                    let k = self.int_arg(a, 1)?.max(0) as usize;
                    Value::Str(s.chars().take(k).collect())
                }
                "RIGHT" => {
                    let s = self.str_arg(a, 0)?;
                    let k = self.int_arg(a, 1)?.max(0) as usize;
                    let n = s.chars().count();
                    Value::Str(s.chars().skip(n.saturating_sub(k)).collect())
                }
                "MID" => {
                    let s = self.str_arg(a, 0)?;
                    let st = self.int_arg(a, 1)?;
                    if st < 1 {
                        return std_err(5);
                    }
                    let len = match arg(a, 2) {
                        Some(v) => self.to_i(v)?.max(0) as usize,
                        None => usize::MAX,
                    };
                    Value::Str(s.chars().skip(st as usize - 1).take(len).collect())
                }
                "UCASE" => Value::Str(self.str_arg(a, 0)?.to_uppercase()),
                "LCASE" => Value::Str(self.str_arg(a, 0)?.to_lowercase()),
                "TRIM" => Value::Str(self.str_arg(a, 0)?.trim_matches(' ').to_string()),
                "LTRIM" => Value::Str(self.str_arg(a, 0)?.trim_start_matches(' ').to_string()),
                "RTRIM" => Value::Str(self.str_arg(a, 0)?.trim_end_matches(' ').to_string()),
                "SPACE" => Value::Str(" ".repeat(self.int_arg(a, 0)?.max(0) as usize)),
                "STRING" => {
                    let k = self.int_arg(a, 0)?.max(0) as usize;
                    let c = match arg(a, 1) {
                        Some(Value::Str(s)) => s.chars().next().unwrap_or(' '),
                        Some(v) => char::from_u32(self.to_i(v)? as u32).unwrap_or(' '),
                        None => return std_err(449),
                    };
                    Value::Str(std::iter::repeat_n(c, k).collect())
                }
                "CHR" | "CHRW" => Value::Str(char::from_u32(self.int_arg(a, 0)? as u32).map(|c| c.to_string()).unwrap_or_default()),
                "ASC" | "ASCW" => {
                    let s = self.str_arg(a, 0)?;
                    match s.chars().next() {
                        Some(c) => Value::Int(c as i64),
                        None => return std_err(5),
                    }
                }
                "INSTR" => {
                    // InStr([start,] s1, s2 [, compare])
                    let (start, s1, s2, cmp) = if a.len() >= 3 || matches!(arg(a, 0), Some(Value::Int(_)) | Some(Value::Dbl(_))) && a.len() >= 3 {
                        (self.int_arg(a, 0)?, self.str_arg(a, 1)?, self.str_arg(a, 2)?, self.opt_int(a, 3, 0)?)
                    } else {
                        (1, self.str_arg(a, 0)?, self.str_arg(a, 1)?, 0)
                    };
                    let (h, nd) = if cmp == 1 { (s1.to_lowercase(), s2.to_lowercase()) } else { (s1, s2) };
                    let hc: Vec<char> = h.chars().collect();
                    let nc: Vec<char> = nd.chars().collect();
                    let st = (start.max(1) - 1) as usize;
                    if nc.is_empty() {
                        return Ok(Value::Int(if st < hc.len() || hc.is_empty() { start } else { 0 }));
                    }
                    let mut res = 0;
                    if hc.len() >= nc.len() {
                        for k in st..=hc.len() - nc.len() {
                            if hc[k..k + nc.len()] == nc[..] {
                                res = k as i64 + 1;
                                break;
                            }
                        }
                    }
                    Value::Int(res)
                }
                "INSTRREV" => {
                    let s1 = self.str_arg(a, 0)?;
                    let s2 = self.str_arg(a, 1)?;
                    let hc: Vec<char> = s1.chars().collect();
                    let nc: Vec<char> = s2.chars().collect();
                    let start = self.opt_int(a, 2, -1)?;
                    let end = if start < 0 { hc.len() } else { (start as usize).min(hc.len()) };
                    let mut res = 0;
                    if !nc.is_empty() && end >= nc.len() {
                        for k in (0..=end - nc.len()).rev() {
                            if hc[k..k + nc.len()] == nc[..] {
                                res = k as i64 + 1;
                                break;
                            }
                        }
                    }
                    Value::Int(res)
                }
                "REPLACE" => {
                    let s = self.str_arg(a, 0)?;
                    let f = self.str_arg(a, 1)?;
                    let r = self.str_arg(a, 2)?;
                    let start = self.opt_int(a, 3, 1)?.max(1) as usize;
                    let count = self.opt_int(a, 4, -1)?;
                    let cmp = self.opt_int(a, 5, 0)?;
                    let tail: String = s.chars().skip(start - 1).collect();
                    if f.is_empty() {
                        return Ok(Value::Str(tail));
                    }
                    let out = if cmp == 1 {
                        replace_ci(&tail, &f, &r, count)
                    } else if count < 0 {
                        tail.replace(&f, &r)
                    } else {
                        tail.replacen(&f, &r, count as usize)
                    };
                    Value::Str(out)
                }
                "STRCOMP" => {
                    let x = self.str_arg(a, 0)?;
                    let y = self.str_arg(a, 1)?;
                    let o = if self.opt_int(a, 2, 0)? == 1 { x.to_lowercase().cmp(&y.to_lowercase()) } else { x.cmp(&y) };
                    Value::Int(o as i64)
                }
                "STRREVERSE" => Value::Str(self.str_arg(a, 0)?.chars().rev().collect()),
                "STRCONV" => {
                    let s = self.str_arg(a, 0)?;
                    match self.int_arg(a, 1)? {
                        1 => Value::Str(s.to_uppercase()),
                        2 => Value::Str(s.to_lowercase()),
                        3 => Value::Str(s.split(' ').map(|w| {
                            let mut c = w.chars();
                            match c.next() {
                                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                                None => String::new(),
                            }
                        }).collect::<Vec<_>>().join(" ")),
                        _ => Value::Str(s),
                    }
                }
                "SPLIT" => {
                    let s = self.str_arg(a, 0)?;
                    let d = match arg(a, 1) {
                        Some(v) => self.to_s(v)?,
                        None => " ".into(),
                    };
                    let lim = self.opt_int(a, 2, -1)?;
                    let parts: Vec<Value> = if s.is_empty() {
                        vec![]
                    } else if d.is_empty() {
                        vec![Value::Str(s)]
                    } else if lim > 0 {
                        s.splitn(lim as usize, d.as_str()).map(|x| Value::Str(x.to_string())).collect()
                    } else {
                        s.split(d.as_str()).map(|x| Value::Str(x.to_string())).collect()
                    };
                    let mut arr = Array::from_vec(parts, Ty::Str);
                    if arr.data.is_empty() {
                        arr.len = vec![0];
                    }
                    Value::Arr(Box::new(arr))
                }
                "JOIN" => {
                    let d = match arg(a, 1) {
                        Some(v) => self.to_s(v)?,
                        None => " ".into(),
                    };
                    match arg(a, 0) {
                        Some(Value::Arr(arr)) => Value::Str(arr.data.iter().map(|x| self.to_s_lossy(x)).collect::<Vec<_>>().join(&d)),
                        _ => return std_err(13),
                    }
                }
                "FORMAT" | "FORMAT$" => {
                    let v = arg(a, 0).cloned().unwrap_or(Value::Empty);
                    let f = match arg(a, 1) {
                        Some(x) => self.to_s(x)?,
                        None => String::new(),
                    };
                    match &v {
                        Value::Date(d) => Value::Str(if f.is_empty() { fmt_date(*d) } else { format_date(*d, &named_date(&f)) }),
                        Value::Str(s) if parse_num(s).is_none() => Value::Str(s.clone()),
                        Value::Empty => Value::Str(String::new()),
                        _ if is_date_format(&f) => Value::Str(format_date(self.to_f(&v)?, &named_date(&f))),
                        _ => Value::Str(format_num(self.to_f(&v)?, &f)),
                    }
                }
                "FORMATNUMBER" => {
                    let x = self.num_arg(a, 0)?;
                    let d = self.opt_int(a, 1, 2)?.max(0) as usize;
                    Value::Str(format_num(x, &format!("#,##0{}{}", if d > 0 { "." } else { "" }, "0".repeat(d))))
                }
                // matrici
                "ARRAY" => Value::Arr(Box::new(Array::from_vec(a.to_vec(), Ty::Variant))),
                "UBOUND" | "LBOUND" => {
                    let d = self.opt_int(a, 1, 1)?;
                    match arg(a, 0) {
                        Some(Value::Arr(arr)) => {
                            let b = arr.bounds();
                            if b.is_empty() || d < 1 || d as usize > b.len() {
                                return std_err(9);
                            }
                            let (lo, hi) = b[d as usize - 1];
                            Value::Int(if n == "UBOUND" { hi } else { lo })
                        }
                        _ => return std_err(13),
                    }
                }
                "ISARRAY" => Value::Bool(matches!(arg(a, 0), Some(Value::Arr(_)))),
                // tipi
                "ISEMPTY" => Value::Bool(matches!(a.first(), Some(Value::Empty) | None)),
                "ISNULL" => Value::Bool(matches!(a.first(), Some(Value::Null))),
                "ISMISSING" => Value::Bool(matches!(a.first(), Some(Value::Missing) | None)),
                "ISOBJECT" => Value::Bool(matches!(a.first(), Some(Value::Obj(_)) | Some(Value::Nothing))),
                "ISNUMERIC" => Value::Bool(match a.first() {
                    Some(Value::Int(_) | Value::Dbl(_) | Value::Bool(_) | Value::Empty) => true,
                    Some(Value::Str(s)) => parse_num(s).is_some(),
                    _ => false,
                }),
                "ISDATE" => Value::Bool(match a.first() {
                    Some(Value::Date(_)) => true,
                    Some(Value::Str(s)) => parse_date(s).is_some() && (s.contains('/') || s.contains(':') || s.contains('-')),
                    _ => false,
                }),
                "ISERROR" => Value::Bool(false),
                "TYPENAME" => Value::Str(a.first().map(|v| v.type_name()).unwrap_or_else(|| "Empty".into())),
                "VARTYPE" => Value::Int(a.first().map(|v| v.var_type()).unwrap_or(0)),
                "IIF" => {
                    let c = self.truthy(a.first().unwrap_or(&Value::Empty))?;
                    a.get(if c { 1 } else { 2 }).cloned().unwrap_or(Value::Empty)
                }
                "CHOOSE" => {
                    let k = self.int_arg(a, 0)?;
                    if k < 1 || k as usize >= a.len() {
                        Value::Null
                    } else {
                        a[k as usize].clone()
                    }
                }
                "SWITCH" => {
                    let mut out = Value::Null;
                    for p in a.chunks(2) {
                        if p.len() == 2 && self.truthy(&p[0])? {
                            out = p[1].clone();
                            break;
                        }
                    }
                    out
                }
                "NZ" => match a.first() {
                    Some(Value::Null) | Some(Value::Empty) => a.get(1).cloned().unwrap_or(Value::Int(0)),
                    Some(v) => v.clone(),
                    None => Value::Int(0),
                },
                "RGB" => Value::Int(self.int_arg(a, 0)? & 255 | (self.int_arg(a, 1)? & 255) << 8 | (self.int_arg(a, 2)? & 255) << 16),
                "QBCOLOR" => Value::Int([0, 0x800000, 0x8000, 0x808000, 0x80, 0x800080, 0x8080, 0xC0C0C0, 0x808080, 0xFF0000, 0xFF00, 0xFFFF00, 0xFF, 0xFF00FF, 0xFFFF, 0xFFFFFF][(self.int_arg(a, 0)? & 15) as usize]),
                // date
                "NOW" => Value::Date(now_serial()),
                "DATE" => Value::Date(now_serial().floor()),
                "TIME" => Value::Date(now_serial().fract()),
                "TIMER" => Value::Dbl(now_serial().fract() * 86400.0),
                "YEAR" | "MONTH" | "DAY" | "HOUR" | "MINUTE" | "SECOND" | "WEEKDAY" => {
                    let v = match arg(a, 0) {
                        Some(Value::Str(s)) => parse_date(s).ok_or(()).or_else(|_| std_err(13))?,
                        Some(v) => self.to_f(v)?,
                        None => return std_err(449),
                    };
                    let (y, m, d, h, mi, s) = date_parts(v);
                    Value::Int(match n {
                        "YEAR" => y,
                        "MONTH" => m,
                        "DAY" => d,
                        "HOUR" => h,
                        "MINUTE" => mi,
                        "SECOND" => s,
                        _ => weekday(v),
                    })
                }
                "DATESERIAL" => Value::Date(date_serial(self.int_arg(a, 0)?, self.int_arg(a, 1)?, self.int_arg(a, 2)?)),
                "TIMESERIAL" => Value::Date((self.num_arg(a, 0)? * 3600.0 + self.num_arg(a, 1)? * 60.0 + self.num_arg(a, 2)?) / 86400.0),
                "DATEADD" => {
                    let unit = self.str_arg(a, 0)?.to_lowercase();
                    let k = self.num_arg(a, 1)?;
                    let d = self.num_arg(a, 2)?;
                    Value::Date(match unit.as_str() {
                        "d" | "y" | "w" => d + k,
                        "ww" => d + 7.0 * k,
                        "h" => d + k / 24.0,
                        "n" => d + k / 1440.0,
                        "s" => d + k / 86400.0,
                        "m" | "q" | "yyyy" => {
                            let (y, m, dd, ..) = date_parts(d);
                            let mm = match unit.as_str() {
                                "m" => k as i64,
                                "q" => 3 * k as i64,
                                _ => 12 * k as i64,
                            };
                            date_serial(y, m + mm, dd) + d.fract()
                        }
                        _ => return std_err(5),
                    })
                }
                "DATEDIFF" => {
                    let unit = self.str_arg(a, 0)?.to_lowercase();
                    let d1 = self.num_arg(a, 1)?;
                    let d2 = self.num_arg(a, 2)?;
                    Value::Int(match unit.as_str() {
                        "d" | "y" => (d2.floor() - d1.floor()) as i64,
                        "ww" | "w" => ((d2.floor() - d1.floor()) / 7.0).trunc() as i64,
                        "h" => ((d2 - d1) * 24.0).trunc() as i64,
                        "n" => ((d2 - d1) * 1440.0).trunc() as i64,
                        "s" => ((d2 - d1) * 86400.0).round() as i64,
                        "m" | "q" | "yyyy" => {
                            let (y1, m1, ..) = date_parts(d1);
                            let (y2, m2, ..) = date_parts(d2);
                            let months = (y2 - y1) * 12 + m2 - m1;
                            match unit.as_str() {
                                "m" => months,
                                "q" => months / 3,
                                _ => y2 - y1,
                            }
                        }
                        _ => return std_err(5),
                    })
                }
                "MONTHNAME" => Value::Str(MESI.get((self.int_arg(a, 0)? - 1).max(0) as usize).unwrap_or(&"").to_string()),
                "WEEKDAYNAME" => Value::Str(GIORNI.get(((self.int_arg(a, 0)? - 1).rem_euclid(7)) as usize).unwrap_or(&"").to_string()),
                // ambiente e interfaccia
                "ENVIRON" | "ENVIRON$" => Value::Str(std::env::var(self.str_arg(a, 0)?).unwrap_or_default()),
                "DOEVENTS" => Value::Int(0),
                "BEEP" => Value::Empty,
                "MSGBOX" => {
                    let text = self.str_arg(a, 0)?;
                    let buttons = self.opt_int(a, 1, 0)?;
                    let title = match arg(a, 2) {
                        Some(v) => self.to_s(v)?,
                        None => "GB-CAD".into(),
                    };
                    let r = self.ext("MSGBOX", vec![DV::Str(text), DV::Int(buttons), DV::Str(title)])?;
                    Value::Int(r.num().unwrap_or(1.0) as i64)
                }
                "INPUTBOX" => {
                    let text = self.str_arg(a, 0)?;
                    let def = match arg(a, 2) {
                        Some(v) => self.to_s(v)?,
                        None => String::new(),
                    };
                    let prompt = if def.is_empty() { format!("{text}:") } else { format!("{text} <{def}>:") };
                    let r = self.req(Req::Input { kind: InKind::Str(true), prompt, base: None, kws: vec![], bits: 0 })?;
                    let s = r.as_str().unwrap_or("").to_string();
                    Value::Str(if s.is_empty() { def } else { s })
                }
                "CREATEOBJECT" | "GETOBJECT" => {
                    let c = match arg(a, 0).or(arg(a, 1)) {
                        Some(v) => self.to_s(v)?,
                        None => "AutoCAD.Application".into(),
                    };
                    let u = c.to_uppercase();
                    if u.starts_with("AUTOCAD.APPLICATION") || u.starts_with("GBCAD") {
                        self.single("app", || Obj::App)
                    } else if u == "SCRIPTING.DICTIONARY" {
                        self.new_object("DICTIONARY")?
                    } else {
                        return err(429, format!("{} ({c})", std_msg(429)));
                    }
                }
                "ERROR" | "ERROR$" => Value::Str(match arg(a, 0) {
                    Some(v) => std_msg(self.to_i(v)?).to_string(),
                    None => self.err.desc.clone(),
                }),
                "CVERR" => Value::Int(self.int_arg(a, 0)?),
                "SHELL" | "SENDKEYS" | "KILL" | "MKDIR" | "RMDIR" | "FILECOPY" | "NAME" => return err(5, format!("{n} non è disponibile in GB-CAD")),
                "DIR" | "DIR$" => {
                    let p = self.str_arg(a, 0)?;
                    let path = std::path::Path::new(&p);
                    Value::Str(if path.exists() { path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() } else { String::new() })
                }
                "CURDIR" | "CURDIR$" => Value::Str(std::env::current_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()),
                _ => return Err(Ctl::NotPlace),
            })
        })();
        match r {
            Err(Ctl::NotPlace) => None,
            r => Some(r),
        }
    }
}

fn is_date_format(f: &str) -> bool {
    let l = f.to_lowercase();
    matches!(l.as_str(), "general date" | "long date" | "short date" | "long time" | "short time" | "medium date" | "medium time") || (l.contains("dd") || l.contains("yy") || l.contains("hh") || l.contains("nn") || l.contains("mm/") || l.contains("/mm")) && !l.contains('0') && !l.contains('#')
}
fn named_date(f: &str) -> String {
    match f.to_lowercase().as_str() {
        "general date" => "dd/mm/yyyy hh:nn:ss".into(),
        "long date" => "dddd d mmmm yyyy".into(),
        "medium date" => "dd-mmm-yy".into(),
        "short date" => "dd/mm/yyyy".into(),
        "long time" | "medium time" => "hh:nn:ss".into(),
        "short time" => "hh:nn".into(),
        _ => f.to_string(),
    }
}

fn replace_ci(s: &str, f: &str, r: &str, count: i64) -> String {
    let ls = s.to_lowercase();
    let lf = f.to_lowercase();
    let mut out = String::new();
    let mut i = 0;
    let mut n = 0;
    while let Some(k) = ls[i..].find(&lf) {
        if count >= 0 && n >= count {
            break;
        }
        out.push_str(&s[i..i + k]);
        out.push_str(r);
        i += k + lf.len();
        n += 1;
    }
    out.push_str(&s[i..]);
    out
}
