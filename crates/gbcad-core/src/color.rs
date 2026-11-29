//! Colori: indice ACI (AutoCAD Color Index), DaLayer/DaBlocco, colore vero RGB.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    ByLayer,
    ByBlock,
    /// 1..=255
    Aci(u8),
    Rgb(u8, u8, u8),
}

impl Default for Color {
    fn default() -> Self {
        Color::ByLayer
    }
}

fn hsv(h: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let f = |t: f64| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [f(r), f(g), f(b)]
}

/// Tabella dei 256 colori ACI (0 = DaBlocco, 256 = DaLayer non sono qui).
pub fn aci_table() -> &'static [[u8; 3]; 256] {
    use std::sync::OnceLock;
    static T: OnceLock<[[u8; 3]; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [[128u8, 128, 128]; 256];
        let fx: [[u8; 3]; 9] = [
            [255, 0, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 255, 255],
            [0, 0, 255],
            [255, 0, 255],
            [255, 255, 255],
            [128, 128, 128],
            [192, 192, 192],
        ];
        for (i, c) in fx.iter().enumerate() {
            t[i + 1] = *c;
        }
        let v = [1.0, 1.0, 0.65, 0.65, 0.5, 0.5, 0.3, 0.3, 0.15, 0.15];
        let s = [1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5];
        for i in 10..=249usize {
            let g = (i - 10) / 10;
            let p = (i - 10) % 10;
            t[i] = hsv(g as f64 * 15.0, s[p], v[p]);
        }
        let grays: [u8; 6] = [0x33, 0x50, 0x69, 0x82, 0xbe, 0xff];
        for (k, g) in grays.iter().enumerate() {
            t[250 + k] = [*g, *g, *g];
        }
        t
    })
}

pub fn aci_rgb(i: u8) -> [u8; 3] {
    aci_table()[i as usize]
}

/// L'indice ACI più vicino a un colore RGB (per la scrittura in DXF R12).
pub fn nearest_aci(rgb: [u8; 3]) -> u8 {
    let t = aci_table();
    let mut best = 7u8;
    let mut bd = i64::MAX;
    for i in 1..=255usize {
        let c = t[i];
        let d: i64 = (0..3).map(|k| (c[k] as i64 - rgb[k] as i64).pow(2)).sum();
        if d < bd {
            bd = d;
            best = i as u8;
        }
    }
    best
}

impl Color {
    /// Colore effettivo, dati il colore del livello e (se dentro un blocco) quello del blocco.
    pub fn resolve(&self, layer_color: Color, block_color: Option<Color>) -> [u8; 3] {
        match *self {
            Color::Rgb(r, g, b) => [r, g, b],
            Color::Aci(i) => aci_rgb(i),
            Color::ByLayer => match layer_color {
                Color::ByLayer | Color::ByBlock => aci_rgb(7),
                c => c.resolve(Color::Aci(7), None),
            },
            Color::ByBlock => match block_color {
                Some(c) => c.resolve(layer_color, None),
                None => aci_rgb(7),
            },
        }
    }
    /// Codice DXF 62: 0 = DaBlocco, 256 = DaLayer.
    pub fn to_aci_code(&self) -> i32 {
        match *self {
            Color::ByLayer => 256,
            Color::ByBlock => 0,
            Color::Aci(i) => i as i32,
            Color::Rgb(r, g, b) => nearest_aci([r, g, b]) as i32,
        }
    }
    /// Codice DXF 420 (colore vero), se c'è.
    pub fn true_color(&self) -> Option<i32> {
        match *self {
            Color::Rgb(r, g, b) => Some(((r as i32) << 16) | ((g as i32) << 8) | b as i32),
            _ => None,
        }
    }
    pub fn from_aci_code(c: i32) -> Color {
        match c {
            0 => Color::ByBlock,
            256 => Color::ByLayer,
            1..=255 => Color::Aci(c as u8),
            n if n < 0 => Color::Aci((-n).clamp(1, 255) as u8),
            _ => Color::ByLayer,
        }
    }
    pub fn label(&self) -> String {
        match *self {
            Color::ByLayer => "DaLayer".into(),
            Color::ByBlock => "DaBlocco".into(),
            Color::Aci(1) => "1 rosso".into(),
            Color::Aci(2) => "2 giallo".into(),
            Color::Aci(3) => "3 verde".into(),
            Color::Aci(4) => "4 ciano".into(),
            Color::Aci(5) => "5 blu".into(),
            Color::Aci(6) => "6 magenta".into(),
            Color::Aci(7) => "7 bianco".into(),
            Color::Aci(i) => format!("{i}"),
            Color::Rgb(r, g, b) => format!("{r},{g},{b}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table() {
        assert_eq!(aci_rgb(1), [255, 0, 0]);
        assert_eq!(aci_rgb(10), [255, 0, 0]);
        assert_eq!(aci_rgb(255), [255, 255, 255]);
        assert_eq!(nearest_aci([250, 2, 3]), 1);
    }
}
