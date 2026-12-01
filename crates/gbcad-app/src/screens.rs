//! Lavoro su due monitor: dove stanno la riga di comando, le palette Proprietà e Livelli, le barre
//! degli strumenti e la barra multifunzione. Ognuna può restare agganciata alla finestra principale,
//! galleggiare sopra il disegno (come le palette mobili di AutoCAD) o andare in una finestra a parte
//! del sistema, che si sposta su un altro monitor. Le scelte, la posizione e la misura delle finestre
//! esterne restano in `finestre.txt` nella cartella di configurazione.

use eframe::egui;
use std::collections::HashMap;

/// Dove si trova un pannello.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    /// agganciato a un bordo della finestra principale
    #[default]
    Docked,
    /// finestrella mobile sopra il disegno
    Floating,
    /// finestra separata del sistema (si porta su un altro monitor)
    Outside,
}

impl Place {
    pub fn key(self) -> &'static str {
        match self {
            Place::Docked => "agganciata",
            Place::Floating => "mobile",
            Place::Outside => "esterna",
        }
    }
    pub fn from_key(s: &str) -> Place {
        match s.trim() {
            "mobile" => Place::Floating,
            "esterna" => Place::Outside,
            _ => Place::Docked,
        }
    }
}

/// Le finestre esterne, con l'id della loro finestra di sistema e il titolo.
pub const OUT_CMD: &str = "riga_comando";
pub const OUT_PROPS: &str = "proprieta";
pub const OUT_LAYERS: &str = "livelli";
pub const OUT_BARS: &str = "barre";
pub const OUT_RIBBON: &str = "multifunzione";

pub fn title(id: &str) -> &'static str {
    match id {
        OUT_CMD => "GB-CAD — Riga di comando",
        OUT_PROPS => "GB-CAD — Proprietà",
        OUT_LAYERS => "GB-CAD — Gestione proprietà layer",
        OUT_BARS => "GB-CAD — Barre degli strumenti",
        _ => "GB-CAD — Barra multifunzione",
    }
}

fn default_size(id: &str) -> [f32; 2] {
    match id {
        OUT_CMD => [1000.0, 150.0],
        OUT_PROPS => [340.0, 640.0],
        OUT_LAYERS => [380.0, 480.0],
        OUT_BARS => [420.0, 400.0],
        _ => [1200.0, 150.0],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screens {
    pub cmd: Place,
    /// altezza della riga di comando agganciata (cronologia + prompt)
    pub cmd_height: f32,
    /// Ctrl+9 / COMMANDLINEHIDE: riga di comando nascosta (si scrive lo stesso)
    pub cmd_hidden: bool,
    pub props: Place,
    pub layers: Place,
    pub bars_out: bool,
    pub ribbon_out: bool,
    /// posizione esterna (x, y) e misura interna (larghezza, altezza) di ogni finestra esterna
    pub geom: HashMap<String, [f32; 4]>,
    /// la posizione con cui ogni finestra esterna è stata aperta: resta fissa finché è aperta
    opened: HashMap<String, Option<[f32; 4]>>,
}

impl Default for Screens {
    fn default() -> Self {
        Screens { cmd: Place::Docked, cmd_height: 84.0, cmd_hidden: false, props: Place::Docked, layers: Place::Docked, bars_out: false, ribbon_out: false, geom: HashMap::new(), opened: HashMap::new() }
    }
}

impl Screens {
    pub fn load() -> Self {
        crate::settings::read("finestre.txt").map(|t| Screens::parse(&t)).unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let mut s = Screens::default();
        for l in text.lines() {
            let l = l.trim();
            if l.starts_with(';') {
                continue;
            }
            let Some((k, v)) = l.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "riga_comando" => s.cmd = Place::from_key(v),
                "riga_comando_altezza" => s.cmd_height = v.parse::<f32>().unwrap_or(84.0).clamp(30.0, 500.0),
                "riga_comando_nascosta" => s.cmd_hidden = v == "1",
                "proprieta" => s.props = Place::from_key(v),
                "livelli" => s.layers = Place::from_key(v),
                "barre_fuori" => s.bars_out = v == "1",
                "multifunzione_fuori" => s.ribbon_out = v == "1",
                _ => {
                    if let Some(id) = k.strip_prefix("finestra.") {
                        let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                        if n.len() == 4 && n[2] > 50.0 && n[3] > 30.0 {
                            s.geom.insert(id.to_string(), [n[0], n[1], n[2], n[3]]);
                        }
                    }
                }
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut o = String::from("; Finestre di GB-CAD: dove stanno riga di comando, palette e barre (agganciata, mobile, esterna)\n");
        o.push_str(&format!("riga_comando={}\nriga_comando_altezza={:.0}\nriga_comando_nascosta={}\nproprieta={}\nlivelli={}\nbarre_fuori={}\nmultifunzione_fuori={}\n", self.cmd.key(), self.cmd_height, self.cmd_hidden as u8, self.props.key(), self.layers.key(), self.bars_out as u8, self.ribbon_out as u8));
        let mut ids: Vec<&String> = self.geom.keys().collect();
        ids.sort();
        for id in ids {
            let g = self.geom[id];
            o.push_str(&format!("finestra.{id}={:.0},{:.0},{:.0},{:.0}\n", g[0], g[1], g[2], g[3]));
        }
        o
    }

    pub fn save(&self) {
        let _ = crate::settings::write("finestre.txt", &self.to_text());
    }

    /// Qualcosa è fuori dalla finestra principale.
    pub fn any_outside(&self) -> bool {
        self.cmd == Place::Outside || self.props == Place::Outside || self.layers == Place::Outside || self.bars_out
    }

    /// DUEMONITOR: tutto sull'altro monitor, oppure tutto di nuovo nella finestra principale.
    pub fn toggle_two_monitors(&mut self) -> bool {
        let out = !self.any_outside();
        let p = if out { Place::Outside } else { Place::Docked };
        self.cmd = p;
        self.props = p;
        self.layers = p;
        self.bars_out = out;
        out
    }

    /// Il costruttore della finestra esterna `id`: alla prima apertura con la posizione ricordata,
    /// poi sempre uguale finché resta aperta (così egui non la rimette a posto a ogni fotogramma).
    pub fn builder(&mut self, id: &str) -> egui::ViewportBuilder {
        let g = *self.opened.entry(id.to_string()).or_insert_with(|| self.geom.get(id).copied());
        let mut b = egui::ViewportBuilder::default().with_title(title(id)).with_icon(crate::app::icon());
        match g {
            Some([x, y, w, h]) => b = b.with_position([x, y]).with_inner_size([w, h]),
            None => b = b.with_inner_size(default_size(id)),
        }
        b
    }

    /// Da chiamare dentro la finestra esterna: ne ricorda posizione e misura.
    pub fn track(&mut self, id: &str, ctx: &egui::Context) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        if let (Some(o), Some(i)) = (outer, inner) {
            if i.width() > 50.0 && i.height() > 30.0 {
                self.geom.insert(id.to_string(), [o.min.x, o.min.y, i.width(), i.height()]);
            }
        }
    }

    /// La finestra esterna `id` è stata chiusa (o riportata dentro): alla prossima apertura riparte
    /// dalla posizione ricordata.
    pub fn closed(&mut self, id: &str) {
        self.opened.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Screens { cmd: Place::Floating, cmd_height: 120.0, cmd_hidden: true, props: Place::Outside, layers: Place::Docked, bars_out: true, ribbon_out: false, ..Default::default() };
        s.geom.insert(OUT_PROPS.into(), [1930.0, 40.0, 340.0, 700.0]);
        let t = s.to_text();
        assert_eq!(Screens::parse(&t), s);
        assert!(s.any_outside());
    }

    #[test]
    fn two_monitors_toggle() {
        let mut s = Screens::default();
        assert!(s.toggle_two_monitors());
        assert_eq!((s.cmd, s.props, s.layers, s.bars_out), (Place::Outside, Place::Outside, Place::Outside, true));
        assert!(!s.toggle_two_monitors());
        assert_eq!((s.cmd, s.props, s.layers, s.bars_out), (Place::Docked, Place::Docked, Place::Docked, false));
    }

    #[test]
    fn negative_positions_are_kept() {
        // un monitor a sinistra di quello principale ha coordinate negative
        let s = Screens::parse("proprieta=esterna\nfinestra.proprieta=-1600,20,340,600\n");
        assert_eq!(s.geom[OUT_PROPS], [-1600.0, 20.0, 340.0, 600.0]);
    }
}
