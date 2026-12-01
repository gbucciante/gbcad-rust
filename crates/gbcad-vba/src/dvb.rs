//! Lettura dei progetti VBA di AutoCAD (.dvb): file composti OLE (CFB) con i moduli
//! salvati compressi (MS-OVBA). Si estrae il codice sorgente dei moduli; i form (UserForm)
//! non si possono usare.

use std::collections::HashMap;

pub struct DvbModule {
    pub name: String,
    /// true = modulo standard; false = modulo di documento o di classe
    pub standard: bool,
    pub source: String,
}

struct Cfb<'a> {
    data: &'a [u8],
    ss: usize,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    ministream: Vec<u8>,
    dirs: Vec<DirEnt>,
}

#[derive(Clone)]
struct DirEnt {
    name: String,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u64,
}

const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;

fn u16le(d: &[u8], o: usize) -> u16 {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0)
}
fn u32le(d: &[u8], o: usize) -> u32 {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(FREE)
}

impl<'a> Cfb<'a> {
    fn open(data: &'a [u8]) -> Result<Cfb<'a>, String> {
        if data.len() < 512 || data[..8] != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
            return Err("non è un file di progetto VBA (.dvb) valido".into());
        }
        let ss = 1usize << u16le(data, 0x1E).min(16);
        let nfat = u32le(data, 0x2C) as usize;
        let first_dir = u32le(data, 0x30);
        let first_mini = u32le(data, 0x3C);
        let mut difat_sec = u32le(data, 0x44);
        let mut fat_secs: Vec<u32> = (0..109).map(|k| u32le(data, 0x4C + 4 * k)).filter(|&s| s != FREE).collect();
        let mut guard = 0;
        while difat_sec != END && difat_sec != FREE && guard < 10_000 {
            let off = (difat_sec as usize + 1) * ss;
            let n = ss / 4 - 1;
            for k in 0..n {
                let s = u32le(data, off + 4 * k);
                if s != FREE {
                    fat_secs.push(s);
                }
            }
            difat_sec = u32le(data, off + 4 * n);
            guard += 1;
        }
        fat_secs.truncate(nfat.max(fat_secs.len().min(nfat)));
        let mut fat = Vec::new();
        for s in fat_secs {
            let off = (s as usize + 1) * ss;
            for k in 0..ss / 4 {
                fat.push(u32le(data, off + 4 * k));
            }
        }
        let mut c = Cfb { data, ss, fat, minifat: vec![], ministream: vec![], dirs: vec![] };
        let dirbytes = c.chain(first_dir, None);
        for e in dirbytes.chunks(128) {
            if e.len() < 128 {
                break;
            }
            let nl = (u16le(e, 0x40) as usize).min(64);
            let name: String = char::decode_utf16((0..nl.saturating_sub(2) / 2).map(|k| u16le(e, 2 * k))).filter_map(|r| r.ok()).collect();
            c.dirs.push(DirEnt { name, kind: e[0x42], left: u32le(e, 0x44), right: u32le(e, 0x48), child: u32le(e, 0x4C), start: u32le(e, 0x74), size: u32le(e, 0x78) as u64 });
        }
        if c.dirs.is_empty() {
            return Err("directory del file vuota".into());
        }
        c.minifat = c.chain(first_mini, None).chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let root = c.dirs[0].clone();
        c.ministream = c.chain(root.start, Some(root.size as usize));
        Ok(c)
    }

    fn chain(&self, mut s: u32, size: Option<usize>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut guard = 0;
        while s != END && s != FREE && (s as usize) < self.fat.len() + 1 && guard < 1_000_000 {
            let off = (s as usize + 1) * self.ss;
            if off >= self.data.len() {
                break;
            }
            out.extend_from_slice(&self.data[off..(off + self.ss).min(self.data.len())]);
            s = *self.fat.get(s as usize).unwrap_or(&END);
            guard += 1;
            if size.is_some_and(|n| out.len() >= n) {
                break;
            }
        }
        if let Some(n) = size {
            out.truncate(n);
        }
        out
    }
    fn mini_chain(&self, mut s: u32, size: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut guard = 0;
        while s != END && s != FREE && guard < 1_000_000 {
            let off = s as usize * 64;
            if off >= self.ministream.len() {
                break;
            }
            out.extend_from_slice(&self.ministream[off..(off + 64).min(self.ministream.len())]);
            s = *self.minifat.get(s as usize).unwrap_or(&END);
            guard += 1;
        }
        out.truncate(size);
        out
    }
    fn read(&self, e: &DirEnt) -> Vec<u8> {
        if e.size < 4096 {
            self.mini_chain(e.start, e.size as usize)
        } else {
            self.chain(e.start, Some(e.size as usize))
        }
    }
    /// I figli di una cartella (albero rosso-nero di fratelli).
    fn children(&self, idx: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![self.dirs[idx].child];
        let mut guard = 0;
        while let Some(i) = stack.pop() {
            guard += 1;
            if i == FREE || i as usize >= self.dirs.len() || guard > 100_000 {
                continue;
            }
            let e = &self.dirs[i as usize];
            out.push(i as usize);
            stack.push(e.left);
            stack.push(e.right);
        }
        out
    }
}

/// Decompressione MS-OVBA 2.4.1.
pub fn decompress(src: &[u8]) -> Result<Vec<u8>, String> {
    if src.first() != Some(&1) {
        return Err("contenitore compresso non valido".into());
    }
    let mut out: Vec<u8> = Vec::new();
    let mut p = 1;
    while p + 2 <= src.len() {
        let hdr = u16le(src, p);
        let size = (hdr & 0x0FFF) as usize + 3;
        let compressed = hdr & 0x8000 != 0;
        let end = (p + size).min(src.len());
        p += 2;
        let start = out.len();
        if !compressed {
            out.extend_from_slice(&src[p..(p + 4096).min(src.len())]);
            p += 4096;
            continue;
        }
        while p < end {
            let flags = src[p];
            p += 1;
            for bit in 0..8 {
                if p >= end {
                    break;
                }
                if flags & (1 << bit) == 0 {
                    out.push(src[p]);
                    p += 1;
                } else {
                    let tok = u16le(src, p) as usize;
                    p += 2;
                    let diff = out.len() - start;
                    let mut bits = 4;
                    while (1usize << bits) < diff {
                        bits += 1;
                    }
                    let len_mask = 0xFFFFusize >> bits;
                    let len = (tok & len_mask) + 3;
                    let off = (tok >> (16 - bits)) + 1;
                    if off > out.len() {
                        return Err("dati compressi non validi".into());
                    }
                    for _ in 0..len {
                        let b = out[out.len() - off];
                        out.push(b);
                    }
                }
            }
        }
        p = end;
    }
    Ok(out)
}

/// Testo nella code page del progetto (di solito 1252).
pub fn decode_cp1252(b: &[u8]) -> String {
    const HI: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    if let Ok(s) = std::str::from_utf8(b) {
        return s.to_string();
    }
    b.iter().map(|&c| if (0x80..0xA0).contains(&c) { HI[(c - 0x80) as usize] } else { c as char }).collect()
}

/// Estrae i moduli di un progetto .dvb.
pub fn read_dvb(data: &[u8]) -> Result<Vec<DvbModule>, String> {
    let c = Cfb::open(data)?;
    // la cartella "VBA" con il flusso "dir"
    let mut vba = None;
    for (i, e) in c.dirs.iter().enumerate() {
        if e.kind == 1 && e.name.eq_ignore_ascii_case("VBA") {
            let kids = c.children(i);
            if kids.iter().any(|&k| c.dirs[k].name.eq_ignore_ascii_case("dir")) {
                vba = Some((i, kids));
                break;
            }
        }
    }
    let Some((_, kids)) = vba else {
        return Err("nel file non c'è un progetto VBA".into());
    };
    let streams: HashMap<String, usize> = kids.iter().map(|&k| (c.dirs[k].name.to_uppercase(), k)).collect();
    let dir = c.read(&c.dirs[streams["DIR"]]);
    let dir = decompress(&dir)?;
    let mut mods: Vec<(String, String, usize, bool)> = Vec::new();
    let mut cur: Option<(String, String, usize, bool)> = None;
    let mut p = 0;
    while p + 6 <= dir.len() {
        let id = u16le(&dir, p);
        let mut size = u32le(&dir, p + 2) as usize;
        if id == 0x0009 {
            size = 6;
        }
        let d = &dir[p + 6..(p + 6 + size).min(dir.len())];
        match id {
            0x0019 => cur = Some((decode_cp1252(d), String::new(), 0, true)),
            0x001A => {
                if let Some(m) = cur.as_mut() {
                    m.1 = decode_cp1252(d);
                }
            }
            0x0031 => {
                if let Some(m) = cur.as_mut() {
                    m.2 = u32le(d, 0) as usize;
                }
            }
            0x0022 => {
                if let Some(m) = cur.as_mut() {
                    m.3 = false;
                }
            }
            0x002B => {
                if let Some(m) = cur.take() {
                    mods.push(m);
                }
            }
            _ => {}
        }
        p += 6 + size;
    }
    let mut out = Vec::new();
    for (name, stream, off, standard) in mods {
        let Some(&k) = streams.get(&stream.to_uppercase()) else { continue };
        let raw = c.read(&c.dirs[k]);
        if off >= raw.len() {
            continue;
        }
        let src = decompress(&raw[off..])?;
        out.push(DvbModule { name, standard, source: decode_cp1252(&src).replace("\r\n", "\n") });
    }
    if out.is_empty() {
        return Err("il progetto non contiene moduli di codice".into());
    }
    Ok(out)
}
