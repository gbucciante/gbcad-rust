//! Codifica dei testi nel DXF: %%c %%d %%p, \U+XXXX, codici di formattazione MTEXT.

pub fn decode_dxf_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let ch: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c == '%' && i + 2 < ch.len() && ch[i + 1] == '%' {
            match ch[i + 2].to_ascii_lowercase() {
                'c' => out.push('Ø'),
                'd' => out.push('°'),
                'p' => out.push('±'),
                '%' => out.push('%'),
                'u' | 'o' => {}
                d if d.is_ascii_digit() => {
                    // %%nnn: codice del carattere
                    let mut j = i + 2;
                    let mut n = 0u32;
                    while j < ch.len() && j < i + 5 && ch[j].is_ascii_digit() {
                        n = n * 10 + ch[j].to_digit(10).unwrap();
                        j += 1;
                    }
                    if let Some(cc) = char::from_u32(n) {
                        out.push(cc);
                    }
                    i = j;
                    continue;
                }
                _ => {
                    out.push(c);
                    i += 1;
                    continue;
                }
            }
            i += 3;
            continue;
        }
        if c == '\\'
            && i + 6 < ch.len() + 0
            && (ch[i + 1] == 'U' || ch[i + 1] == 'u')
            && ch[i + 2] == '+'
        {
            let hex: String = ch[i + 3..(i + 7).min(ch.len())].iter().collect();
            if let Ok(n) = u32::from_str_radix(&hex, 16) {
                if let Some(cc) = char::from_u32(n) {
                    out.push(cc);
                    i += 7;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Ripulisce il testo MTEXT dai codici di formattazione, tenendo gli a capo come `\P`.
pub fn clean_mtext(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        match c {
            '{' | '}' => {
                i += 1;
            }
            '\\' if i + 1 < ch.len() => {
                let k = ch[i + 1];
                match k {
                    'P' => {
                        out.push_str("\\P");
                        i += 2;
                    }
                    'N' | 'X' => {
                        out.push_str("\\P");
                        i += 2;
                    }
                    '~' => {
                        out.push(' ');
                        i += 2;
                    }
                    '\\' | '{' | '}' => {
                        out.push(k);
                        i += 2;
                    }
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => i += 2,
                    'S' => {
                        // impilato a/b → a/b
                        let mut j = i + 2;
                        while j < ch.len() && ch[j] != ';' {
                            let cc = ch[j];
                            out.push(if cc == '^' || cc == '#' { '/' } else { cc });
                            j += 1;
                        }
                        i = j + 1;
                    }
                    'U' | 'u' => {
                        out.push('\\');
                        i += 1;
                    }
                    _ => {
                        // \fArial|b0;  \H2.5;  \C1;  \A1;  \W0.8;  \Q15;  \T1.1;
                        let mut j = i + 2;
                        while j < ch.len() && ch[j] != ';' {
                            j += 1;
                        }
                        i = j + 1;
                    }
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    decode_dxf_text(&out)
}

/// Il testo come lo vuole un DXF ASCII: i caratteri non ASCII diventano \U+XXXX.
pub fn encode_dxf_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\r' | '\n' => out.push(' '),
            'Ø' | 'ø' | '⌀' => out.push_str("%%c"),
            '°' => out.push_str("%%d"),
            '±' => out.push_str("%%p"),
            c if (c as u32) < 0x20 => {}
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let n = c as u32;
                if n <= 0xFFFF {
                    out.push_str(&format!("\\U+{:04X}", n));
                }
            }
        }
    }
    out
}
