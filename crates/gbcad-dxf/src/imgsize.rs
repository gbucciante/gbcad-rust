//! Dimensioni in pixel di un'immagine (PNG, JPEG, BMP, GIF, TIFF) leggendo solo l'intestazione:
//! servono all'IMAGEDEF del DXF senza decodificare il file.

pub fn image_px(path: &str) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = vec![0u8; 1 << 16];
    let n = f.read(&mut b).ok()?;
    b.truncate(n);
    px_of(&b)
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}
fn le16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}
fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}
fn le32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}

pub fn px_of(b: &[u8]) -> Option<(u32, u32)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(b, 16)?, be32(b, 20)?));
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(b, 6)?, le16(b, 8)?));
    }
    if b.starts_with(b"BM") {
        let h = le32(b, 22)? as i32;
        return Some((le32(b, 18)?, h.unsigned_abs()));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
                return Some((be16(b, i + 7)?, be16(b, i + 5)?));
            }
            i += 2 + be16(b, i + 2)? as usize;
        }
        return None;
    }
    if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        let le = b[0] == b'I';
        let r16 = |i| if le { le16(b, i) } else { be16(b, i) };
        let r32 = |i| if le { le32(b, i) } else { be32(b, i) };
        let ifd = r32(4)? as usize;
        let n = r16(ifd)? as usize;
        let (mut w, mut h) = (None, None);
        for k in 0..n {
            let e = ifd + 2 + k * 12;
            let tag = r16(e)?;
            let typ = r16(e + 2)?;
            let v = if typ == 3 { r16(e + 8)? } else { r32(e + 8)? };
            match tag {
                256 => w = Some(v),
                257 => h = Some(v),
                _ => {}
            }
        }
        return Some((w?, h?));
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn png_e_bmp() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(super::px_of(&png), Some((640, 480)));
        let mut bmp = vec![b'B', b'M'];
        bmp.resize(18, 0);
        bmp.extend_from_slice(&100u32.to_le_bytes());
        bmp.extend_from_slice(&(-50i32).to_le_bytes());
        assert_eq!(super::px_of(&bmp), Some((100, 50)));
    }
}
