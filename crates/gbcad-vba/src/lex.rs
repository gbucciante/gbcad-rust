//! Analisi lessicale del codice VBA.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Id(String),
    Int(i64),
    Num(f64),
    Str(String),
    Date(String),
    Op(&'static str),
    Nl,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub t: Tok,
    pub line: u32,
    /// c'era uno spazio prima del simbolo (serve a distinguere `Foo (a)` da `Foo(a)`)
    pub sp: bool,
}

const OPS: &[&str] = &[":=", "<>", "<=", ">=", "(", ")", ",", ".", ":", ";", "=", "<", ">", "+", "-", "*", "/", "\\", "^", "&", "!", "#"];

fn is_id_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn lex(src: &str) -> Result<Vec<Token>, (u32, String)> {
    let cs: Vec<char> = src.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    let mut line = 1u32;
    let mut sp = true;
    let n = cs.len();
    let at_stmt_start = |out: &Vec<Token>| matches!(out.last().map(|t| &t.t), None | Some(Tok::Nl) | Some(Tok::Op(":")));
    while i < n {
        let c = cs[i];
        if c == '\r' {
            i += 1;
            continue;
        }
        if c == '\n' {
            out.push(Token { t: Tok::Nl, line, sp });
            line += 1;
            i += 1;
            sp = true;
            continue;
        }
        if c == ' ' || c == '\t' || c == '\u{a0}' {
            sp = true;
            i += 1;
            continue;
        }
        // continuazione di riga: " _" a fine riga
        if c == '_' && (i + 1 >= n || !is_id_char(cs[i + 1])) && sp {
            let mut j = i + 1;
            while j < n && (cs[j] == ' ' || cs[j] == '\t' || cs[j] == '\r') {
                j += 1;
            }
            if j >= n || cs[j] == '\n' {
                if j < n {
                    line += 1;
                }
                i = j + 1;
                sp = true;
                continue;
            }
        }
        if c == '\'' {
            while i < n && cs[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let start_line = line;
        if c == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                if i >= n || cs[i] == '\n' {
                    return Err((line, "Stringa non chiusa".into()));
                }
                if cs[i] == '"' {
                    if i + 1 < n && cs[i + 1] == '"' {
                        s.push('"');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                s.push(cs[i]);
                i += 1;
            }
            out.push(Token { t: Tok::Str(s), line: start_line, sp });
            sp = false;
            continue;
        }
        // numeri esadecimali/ottali &H1F &O17
        if c == '&' && i + 2 < n && matches!(cs[i + 1], 'h' | 'H' | 'o' | 'O') && cs[i + 2].is_ascii_hexdigit() {
            let radix = if matches!(cs[i + 1], 'h' | 'H') { 16 } else { 8 };
            let mut j = i + 2;
            let mut s = String::new();
            while j < n && cs[j].is_digit(radix) {
                s.push(cs[j]);
                j += 1;
            }
            if j < n && matches!(cs[j], '&' | '%') {
                j += 1;
            }
            let v = i64::from_str_radix(&s, radix).map_err(|e| (line, e.to_string()))?;
            // &HFFFF è -1 come Integer
            let v = if radix == 16 && s.len() == 4 && v > 0x7fff { v - 0x10000 } else if radix == 16 && s.len() == 8 && v > 0x7fff_ffff { v - 0x1_0000_0000 } else { v };
            out.push(Token { t: Tok::Int(v), line, sp });
            sp = false;
            i = j;
            continue;
        }
        let prev_value = matches!(out.last().map(|t| &t.t), Some(Tok::Id(_)) | Some(Tok::Op(")")) | Some(Tok::Int(_)) | Some(Tok::Num(_)) | Some(Tok::Str(_)));
        if c.is_ascii_digit() || (c == '.' && i + 1 < n && cs[i + 1].is_ascii_digit() && (sp || !prev_value)) {
            let mut j = i;
            let mut s = String::new();
            let mut real = false;
            while j < n && cs[j].is_ascii_digit() {
                s.push(cs[j]);
                j += 1;
            }
            if j < n && cs[j] == '.' && j + 1 < n && cs[j + 1].is_ascii_digit() || (j < n && cs[j] == '.' && (j + 1 >= n || !is_id_start(cs[j + 1]))) {
                real = true;
                s.push('.');
                j += 1;
                while j < n && cs[j].is_ascii_digit() {
                    s.push(cs[j]);
                    j += 1;
                }
            }
            if j < n && matches!(cs[j], 'e' | 'E' | 'd' | 'D') {
                let mut k = j + 1;
                if k < n && matches!(cs[k], '+' | '-') {
                    k += 1;
                }
                if k < n && cs[k].is_ascii_digit() {
                    real = true;
                    s.push('e');
                    s.extend(cs[j + 1..k].iter());
                    j = k;
                    while j < n && cs[j].is_ascii_digit() {
                        s.push(cs[j]);
                        j += 1;
                    }
                }
            }
            if j < n && matches!(cs[j], '#' | '!' | '@') {
                real = true;
                j += 1;
            } else if j < n && matches!(cs[j], '%' | '&') && (j + 1 >= n || !is_id_char(cs[j + 1])) {
                j += 1;
            }
            let tok = if real {
                Tok::Num(s.parse::<f64>().map_err(|e| (line, e.to_string()))?)
            } else {
                match s.parse::<i64>() {
                    Ok(v) => Tok::Int(v),
                    Err(_) => Tok::Num(s.parse::<f64>().map_err(|e| (line, e.to_string()))?),
                }
            };
            out.push(Token { t: tok, line, sp });
            sp = false;
            i = j;
            continue;
        }
        // date #1/2/2020#
        if c == '#' && !prev_value {
            if let Some(k) = cs[i + 1..].iter().position(|&x| x == '#' || x == '\n') {
                if cs[i + 1 + k] == '#' {
                    let s: String = cs[i + 1..i + 1 + k].iter().collect();
                    if s.chars().any(|c| c.is_ascii_digit()) {
                        out.push(Token { t: Tok::Date(s), line, sp });
                        sp = false;
                        i += k + 2;
                        continue;
                    }
                }
            }
        }
        if is_id_start(c) {
            let mut j = i;
            let mut s = String::new();
            while j < n && is_id_char(cs[j]) {
                s.push(cs[j]);
                j += 1;
            }
            // suffissi di tipo: Left$, n%, d#
            if j < n && matches!(cs[j], '$' | '%' | '#' | '@') && (j + 1 >= n || !is_id_char(cs[j + 1])) {
                j += 1;
            } else if j < n && cs[j] == '&' && (j + 1 >= n || matches!(cs[j + 1], ',' | ')' | '\n' | '\r' | ':' | '=')) {
                j += 1;
            } else if j < n && cs[j] == '!' && (j + 1 >= n || !is_id_char(cs[j + 1])) {
                j += 1;
            }
            if s.eq_ignore_ascii_case("rem") && at_stmt_start(&out) {
                while j < n && cs[j] != '\n' {
                    j += 1;
                }
                i = j;
                continue;
            }
            out.push(Token { t: Tok::Id(s), line, sp });
            sp = false;
            i = j;
            continue;
        }
        if c == '[' {
            // identificatore tra parentesi quadre
            if let Some(k) = cs[i + 1..].iter().position(|&x| x == ']' || x == '\n') {
                if cs[i + 1 + k] == ']' {
                    let s: String = cs[i + 1..i + 1 + k].iter().collect();
                    out.push(Token { t: Tok::Id(s), line, sp });
                    sp = false;
                    i += k + 2;
                    continue;
                }
            }
        }
        let mut found = None;
        for op in OPS {
            let oc: Vec<char> = op.chars().collect();
            if i + oc.len() <= n && cs[i..i + oc.len()] == oc[..] {
                found = Some(*op);
                break;
            }
        }
        match found {
            Some(op) => {
                out.push(Token { t: Tok::Op(op), line, sp });
                sp = false;
                i += op.chars().count();
            }
            None => return Err((line, format!("Carattere non valido: '{c}'"))),
        }
    }
    out.push(Token { t: Tok::Nl, line, sp: true });
    out.push(Token { t: Tok::Eof, line, sp: true });
    Ok(out)
}
