//! Controllo ortografico: dizionari Hunspell (.dic + .aff, gli stessi di LibreOffice e Firefox)
//! oppure semplici elenchi di parole, più il dizionario personale dell'utente.
//!
//! La ricerca segue Hunspell senza espandere le forme: una parola è giusta se è una radice
//! del dizionario o se, tolto un prefisso e/o un suffisso ammesso dalla radice, resta una radice.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

#[derive(Clone, Copy, PartialEq)]
enum FlagMode {
    Char,
    Long,
    Num,
    Utf8,
}

#[derive(Clone, Debug)]
enum CondPart {
    Any,
    Set(Vec<char>, bool),
}

#[derive(Clone, Debug)]
struct Affix {
    flag: String,
    cross: bool,
    strip: String,
    add: String,
    cond: Vec<CondPart>,
}

fn parse_cond(s: &str) -> Vec<CondPart> {
    let mut out = vec![];
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '.' => out.push(CondPart::Any),
            '[' => {
                let mut j = i + 1;
                let neg = cs.get(j) == Some(&'^');
                if neg {
                    j += 1;
                }
                let mut set = vec![];
                while j < cs.len() && cs[j] != ']' {
                    set.push(cs[j]);
                    j += 1;
                }
                out.push(CondPart::Set(set, neg));
                i = j;
            }
            c => out.push(CondPart::Set(vec![c], false)),
        }
        i += 1;
    }
    out
}

fn cond_ok(cond: &[CondPart], chars: &[char]) -> bool {
    cond.len() <= chars.len()
        && cond.iter().zip(chars).all(|(c, ch)| match c {
            CondPart::Any => true,
            CondPart::Set(s, neg) => s.contains(ch) != *neg,
        })
}

/// Un dizionario caricato.
#[derive(Default)]
pub struct Dict {
    pub name: String,
    stems: HashMap<String, Vec<String>>,
    sfx: Vec<Affix>,
    pfx: Vec<Affix>,
    try_chars: Vec<char>,
    reps: Vec<(String, String)>,
}

impl Dict {
    pub fn len(&self) -> usize {
        self.stems.len()
    }
    pub fn is_empty(&self) -> bool {
        self.stems.is_empty()
    }

    /// Un dizionario Hunspell: il testo del .dic e quello del .aff.
    pub fn from_hunspell(name: &str, dic: &str, aff: &str) -> Dict {
        let mut d = Dict { name: name.into(), ..Default::default() };
        let mut mode = FlagMode::Char;
        let mut lines = aff.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty());
        // prima passata per FLAG (può stare ovunque, di solito in cima)
        for l in aff.lines() {
            let t: Vec<&str> = l.split_whitespace().collect();
            if t.first() == Some(&"FLAG") {
                mode = match t.get(1).copied() {
                    Some("long") => FlagMode::Long,
                    Some("num") => FlagMode::Num,
                    Some("UTF-8") => FlagMode::Utf8,
                    _ => FlagMode::Char,
                };
            }
        }
        while let Some(l) = lines.next() {
            let t: Vec<&str> = l.split_whitespace().collect();
            match t[0] {
                "TRY" if t.len() > 1 => d.try_chars = t[1].chars().collect(),
                "REP" if t.len() == 3 => d.reps.push((t[1].replace('_', " "), t[2].replace('_', " "))),
                "SFX" | "PFX" if t.len() >= 4 && t[3].parse::<usize>().is_ok() && (t[2] == "Y" || t[2] == "N") => {
                    let (flag, cross, n) = (t[1].to_string(), t[2] == "Y", t[3].parse::<usize>().unwrap_or(0));
                    for _ in 0..n {
                        let Some(r) = lines.next() else { break };
                        let r: Vec<&str> = r.split_whitespace().collect();
                        if r.len() < 4 || r[0] != t[0] {
                            continue;
                        }
                        let strip = if r[2] == "0" { String::new() } else { r[2].to_string() };
                        let add = r[3].split('/').next().unwrap_or("");
                        let add = if add == "0" { String::new() } else { add.to_string() };
                        let mut cond = parse_cond(r.get(4).copied().unwrap_or("."));
                        let a = if t[0] == "SFX" {
                            cond.reverse();
                            Affix { flag: flag.clone(), cross, strip, add, cond }
                        } else {
                            Affix { flag: flag.clone(), cross, strip, add, cond }
                        };
                        if t[0] == "SFX" {
                            d.sfx.push(a);
                        } else {
                            d.pfx.push(a);
                        }
                    }
                }
                _ => {}
            }
        }
        let split_flags = |s: &str| -> Vec<String> {
            match mode {
                FlagMode::Char | FlagMode::Utf8 => s.chars().map(|c| c.to_string()).collect(),
                FlagMode::Long => s.chars().collect::<Vec<_>>().chunks(2).map(|c| c.iter().collect()).collect(),
                FlagMode::Num => s.split(',').map(|x| x.trim().to_string()).collect(),
            }
        };
        for (i, l) in dic.lines().enumerate() {
            let l = l.trim_end();
            if l.is_empty() || (i == 0 && l.trim().parse::<usize>().is_ok()) {
                continue;
            }
            // la parola finisce al primo spazio o tab (dopo vengono i dati morfologici)
            let w = l.split(['\t', ' ']).next().unwrap_or("");
            // «/» separa i flag, salvo quando è preceduto da «\»
            let (word, flags) = match w.char_indices().find(|&(k, c)| c == '/' && (k == 0 || !w[..k].ends_with('\\'))) {
                Some((k, _)) => (w[..k].replace("\\/", "/"), split_flags(&w[k + 1..])),
                None => (w.replace("\\/", "/"), vec![]),
            };
            if !word.is_empty() {
                d.stems.entry(word).or_default().extend(flags);
            }
        }
        d
    }

    /// Un elenco di parole, una per riga (va bene anche un .dic senza .aff).
    pub fn from_words(name: &str, text: &str) -> Dict {
        let mut d = Dict { name: name.into(), ..Default::default() };
        for (i, l) in text.lines().enumerate() {
            let w = l.split(['/', '\t']).next().unwrap_or("").trim();
            if w.is_empty() || w.starts_with('#') || (i == 0 && w.parse::<usize>().is_ok()) {
                continue;
            }
            d.stems.entry(w.to_string()).or_default();
        }
        d
    }

    fn has(&self, stem: &str, flag: Option<&str>) -> bool {
        match (self.stems.get(stem), flag) {
            (Some(_), None) => true,
            (Some(f), Some(fl)) => f.iter().any(|x| x == fl),
            _ => false,
        }
    }

    /// Togli il suffisso `a` da `w`: la radice, se la condizione è rispettata.
    fn strip_sfx(a: &Affix, w: &str) -> Option<String> {
        let base = w.strip_suffix(a.add.as_str())?;
        if base.is_empty() && a.strip.is_empty() {
            return None;
        }
        let stem = format!("{base}{}", a.strip);
        let rev: Vec<char> = stem.chars().rev().collect();
        cond_ok(&a.cond, &rev).then_some(stem)
    }
    fn strip_pfx(a: &Affix, w: &str) -> Option<String> {
        let base = w.strip_prefix(a.add.as_str())?;
        if base.is_empty() && a.strip.is_empty() {
            return None;
        }
        let stem = format!("{}{base}", a.strip);
        let ch: Vec<char> = stem.chars().collect();
        cond_ok(&a.cond, &ch).then_some(stem)
    }

    /// La parola, così com'è scritta, è nel dizionario (radice o forma con affissi)?
    pub fn lookup(&self, w: &str) -> bool {
        if self.has(w, None) {
            return true;
        }
        for s in &self.sfx {
            if let Some(stem) = Self::strip_sfx(s, w) {
                if self.has(&stem, Some(&s.flag)) {
                    return true;
                }
                // prefisso + suffisso
                if s.cross {
                    for p in self.pfx.iter().filter(|p| p.cross) {
                        if let Some(st2) = Self::strip_pfx(p, &stem) {
                            if self.stems.get(&st2).is_some_and(|f| f.contains(&s.flag) && f.contains(&p.flag)) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        for p in &self.pfx {
            if let Some(stem) = Self::strip_pfx(p, w) {
                if self.has(&stem, Some(&p.flag)) {
                    return true;
                }
            }
        }
        false
    }
}

/* ---------------- dizionari attivi ---------------- */

struct Speller {
    dicts: Vec<Dict>,
    user: HashSet<String>,
    user_file: Option<PathBuf>,
    ignored: HashSet<String>,
}

static SPELL: std::sync::LazyLock<RwLock<Speller>> =
    std::sync::LazyLock::new(|| RwLock::new(Speller { dicts: Vec::new(), user: HashSet::new(), user_file: None, ignored: HashSet::new() }));

/// Aggiunge un dizionario a quelli attivi (sostituisce quello con lo stesso nome).
pub fn add_dict(d: Dict) {
    let mut s = SPELL.write().unwrap();
    s.dicts.retain(|x| x.name != d.name);
    s.dicts.push(d);
}

/// I nomi dei dizionari attivi, con il numero di radici.
pub fn dict_names() -> Vec<(String, usize)> {
    SPELL.read().unwrap().dicts.iter().map(|d| (d.name.clone(), d.len())).collect()
}

pub fn has_dicts() -> bool {
    !SPELL.read().unwrap().dicts.is_empty()
}

/// Carica un dizionario da file: `x.dic` con `x.aff` accanto (Hunspell) oppure un elenco di parole.
pub fn load_dict_file(p: &Path) -> Option<String> {
    let text = read_text(p)?;
    let name = p.file_stem()?.to_string_lossy().to_string();
    let aff = p.with_extension("aff");
    let d = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dic")) && aff.is_file() {
        Dict::from_hunspell(&name, &text, &read_text(&aff).unwrap_or_default())
    } else {
        Dict::from_words(&name, &text)
    };
    if d.is_empty() {
        return None;
    }
    add_dict(d);
    Some(name)
}

/// Tutti i dizionari (.dic, .txt) di una cartella, o un solo file.
pub fn load_dict_path(p: &Path) -> Vec<String> {
    if p.is_file() {
        return load_dict_file(p).into_iter().collect();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("dic") || e.eq_ignore_ascii_case("txt")))
        .filter(|f| !f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("dizionario-utente")))
        .collect();
    files.sort();
    files.iter().filter_map(|f| load_dict_file(f)).collect()
}

/// Legge un file di testo in UTF-8, o in Latin-1 se non è UTF-8 (molti .dic vecchi lo sono).
fn read_text(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    Some(match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => e.into_bytes().iter().map(|&c| c as char).collect(),
    })
}

/// Il dizionario personale: si legge subito e vi si aggiungono le parole con [`add_user_word`].
pub fn set_user_file(p: PathBuf) {
    let words: Vec<String> = std::fs::read_to_string(&p).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let mut s = SPELL.write().unwrap();
    s.user.extend(words);
    s.user_file = Some(p);
}

/// Aggiunge una parola al dizionario personale (e al suo file, se c'è).
pub fn add_user_word(w: &str) {
    let mut s = SPELL.write().unwrap();
    if !s.user.insert(w.to_string()) {
        return;
    }
    if let Some(f) = s.user_file.clone() {
        let mut v: Vec<&String> = s.user.iter().collect();
        v.sort();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&f, v.iter().map(|x| x.as_str()).collect::<Vec<_>>().join("\n") + "\n");
    }
}

/// «Ignora tutto»: la parola non viene più segnalata in questa sessione.
pub fn ignore_word(w: &str) {
    SPELL.write().unwrap().ignored.insert(w.to_string());
}

fn is_upper(w: &str) -> bool {
    w.chars().any(|c| c.is_alphabetic()) && w.chars().all(|c| !c.is_lowercase())
}

fn capitalized(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}

fn known_in(s: &Speller, w: &str) -> bool {
    let found = |x: &str| s.user.contains(x) || s.dicts.iter().any(|d| d.lookup(x));
    if found(w) {
        return true;
    }
    let lower = w.to_lowercase();
    let first_up = w.chars().next().is_some_and(|c| c.is_uppercase());
    // «Casa» a inizio frase, «CASA» tutto maiuscolo
    (first_up && found(&lower)) || (is_upper(w) && (found(&capitalized(w)) || found(&lower)))
}

/// Elisioni comuni: «l'», «dell'», «un'»… valide anche se il dizionario non le ha.
const ELISIONI: &[&str] = &[
    "l", "un", "dell", "all", "dall", "nell", "sull", "coll", "d", "c", "s", "m", "t", "v", "n", "quell", "quest", "bell", "sant", "tutt", "nessun", "alcun", "ciascun", "qualcun", "senz", "com", "dov", "anch", "po", "mo",
];

/// La parola è nota? Vuoto = nessun dizionario (tutto è giusto).
pub fn is_known(w: &str) -> bool {
    let s = SPELL.read().unwrap();
    if s.dicts.is_empty() || s.ignored.contains(w) {
        return true;
    }
    if known_in(&s, w) {
        return true;
    }
    // «dell'acqua»: si controllano le due parti
    if let Some((a, b)) = w.split_once(['\'', '’']) {
        let a_ok = a.is_empty() || ELISIONI.contains(&a.to_lowercase().as_str()) || known_in(&s, &format!("{a}'")) || known_in(&s, a);
        return a_ok && (b.is_empty() || known_in(&s, b) || s.ignored.contains(b));
    }
    false
}

/// Le parole di un testo, con la loro posizione in byte. Salta numeri, sigle con cifre e lettere singole.
pub fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut start: Option<usize> = None;
    let is_wc = |c: char| c.is_alphabetic() || c == '\'' || c == '’' || c.is_ascii_digit() || c == '-';
    let push = |a: usize, b: usize, out: &mut Vec<(usize, usize)>| {
        let w = text[a..b].trim_matches(|c: char| c == '\'' || c == '’' || c == '-');
        if w.is_empty() {
            return;
        }
        let off = a + text[a..b].find(w).unwrap_or(0);
        // parole composte con il trattino: ogni parte
        let mut pos = off;
        for part in w.split('-') {
            let pa = pos;
            pos = pa + part.len() + 1;
            let ptrim = part.trim_matches(|c: char| c == '\'' || c == '’');
            if ptrim.chars().filter(|c| c.is_alphabetic()).count() < 2 || ptrim.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            let o = pa + part.find(ptrim).unwrap_or(0);
            out.push((o, o + ptrim.len()));
        }
    };
    for (i, c) in text.char_indices() {
        if is_wc(c) {
            start.get_or_insert(i);
        } else if let Some(a) = start.take() {
            push(a, i, &mut out);
        }
    }
    if let Some(a) = start {
        push(a, text.len(), &mut out);
    }
    out
}

/// Le parole sconosciute di un testo semplice (senza codici di formattazione).
pub fn misspelled(text: &str) -> Vec<(usize, usize)> {
    if !has_dicts() {
        return vec![];
    }
    words(text).into_iter().filter(|&(a, b)| !is_known(&text[a..b])).collect()
}

/// Suggerimenti per una parola sconosciuta (al più `max`), i più probabili per primi.
pub fn suggest(w: &str, max: usize) -> Vec<String> {
    let s = SPELL.read().unwrap();
    let mut out: Vec<String> = vec![];
    let mut seen = HashSet::new();
    let mut try_add = |c: String, out: &mut Vec<String>| {
        if c != w && !c.is_empty() && seen.insert(c.clone()) && known_in(&s, &c) {
            out.push(c);
        }
    };
    // sostituzioni tipiche (REP del .aff)
    for d in &s.dicts {
        for (a, b) in &d.reps {
            if w.contains(a.as_str()) {
                try_add(w.replacen(a.as_str(), b, 1), &mut out);
            }
        }
    }
    let mut alpha: Vec<char> = s.dicts.iter().flat_map(|d| d.try_chars.iter().copied()).collect();
    if alpha.is_empty() {
        alpha = "eaioncrltsdmupvgbfzhqàèéìòùkwxjy".chars().collect();
    }
    let mut ah = HashSet::new();
    alpha.retain(|c| ah.insert(*c));
    let cs: Vec<char> = w.chars().collect();
    let mk = |v: &[char]| v.iter().collect::<String>();
    // accenti e doppie sono gli errori più frequenti: prima le sostituzioni e gli scambi
    for i in 0..cs.len() {
        for &a in &alpha {
            if a != cs[i] {
                let mut v = cs.clone();
                v[i] = a;
                try_add(mk(&v), &mut out);
            }
        }
    }
    for i in 0..cs.len().saturating_sub(1) {
        let mut v = cs.clone();
        v.swap(i, i + 1);
        try_add(mk(&v), &mut out);
    }
    for i in 0..cs.len() {
        let mut v = cs.clone();
        v.remove(i);
        try_add(mk(&v), &mut out);
    }
    for i in 0..=cs.len() {
        for &a in &alpha {
            let mut v = cs.clone();
            v.insert(i, a);
            try_add(mk(&v), &mut out);
        }
    }
    // due parole attaccate
    for i in 2..cs.len().saturating_sub(1) {
        let (a, b) = (mk(&cs[..i]), mk(&cs[i..]));
        if known_in(&s, &a) && known_in(&s, &b) {
            let c = format!("{a} {b}");
            if seen.insert(c.clone()) {
                out.push(c);
            }
        }
    }
    // stessa maiuscola iniziale della parola scritta
    if cs.first().is_some_and(|c| c.is_uppercase()) {
        for o in out.iter_mut() {
            *o = capitalized_first(o);
        }
        let mut seen2 = HashSet::new();
        out.retain(|o| seen2.insert(o.clone()));
    }
    out.truncate(max);
    out
}

fn capitalized_first(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Toglie i dizionari e le parole ignorate (per i test).
pub fn reset() {
    let mut s = SPELL.write().unwrap();
    s.dicts.clear();
    s.ignored.clear();
    s.user.clear();
    s.user_file = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFF: &str = "SET UTF-8\nTRY aeiouncrlts\nREP 1\nREP ss s\nSFX A Y 2\nSFX A o i o\nSFX A o a o\nSFX B Y 1\nSFX B are o are\nPFX R Y 1\nPFX R 0 ri .\n";
    const DIC: &str = "4\ngatto/A\ncasa\nparlare/BR\nmuro\n";

    #[test]
    fn hunspell_radici_e_affissi() {
        let d = Dict::from_hunspell("t", DIC, AFF);
        for w in ["gatto", "gatti", "gatta", "casa", "parlare", "parlo", "riparlo", "riparlare"] {
            assert!(d.lookup(w), "{w}");
        }
        for w in ["gatte", "case", "rimuro", "muri", "parli"] {
            assert!(!d.lookup(w), "{w}");
        }
    }

    #[test]
    fn controllo_e_suggerimenti() {
        reset();
        add_dict(Dict::from_hunspell("t", DIC, AFF));
        add_dict(Dict::from_words("w", "dell'\nacqua\nil\n"));
        let t = "Il gattto beve dell'acqua, CASA e Casa; 25cm A-1 parlo.";
        let bad: Vec<&str> = misspelled(t).iter().map(|&(a, b)| &t[a..b]).collect();
        assert_eq!(bad, vec!["gattto", "beve"]);
        assert_eq!(suggest("gattto", 5)[0], "gatto");
        assert_eq!(suggest("Gatoo", 5)[0], "Gatto");
        assert!(suggest("casamuro", 5).contains(&"casa muro".to_string()));
        ignore_word("beve");
        assert!(misspelled(t).len() == 1);
        let f = std::env::temp_dir().join(format!("gbcad-dizutente-{}.txt", std::process::id()));
        set_user_file(f.clone());
        add_user_word("gattto");
        assert!(misspelled(t).is_empty());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "gattto\n");
        let _ = std::fs::remove_file(f);
        reset();
        assert!(misspelled(t).is_empty(), "senza dizionari non si segnala nulla");
    }
}
