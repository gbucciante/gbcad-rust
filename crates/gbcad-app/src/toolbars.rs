//! Barre degli strumenti come nell'area di lavoro classica di AutoCAD: Standard, Livelli, Proprietà,
//! Disegna, Modifica, Quota…, agganciate in alto, a sinistra, a destra o mobili, e barre dell'utente.
//! Clic destro su una barra: elenco delle barre da mostrare e "Personalizza…" (comando BARRA/TOOLBAR).
//! Tutto si salva in `barre.txt` nella cartella di configurazione, con l'area di lavoro corrente.

use eframe::egui::{self, Color32, RichText, Stroke};
use gbcad_cmd::Engine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Top,
    Left,
    Right,
    Float,
}

impl Dock {
    fn key(self) -> &'static str {
        match self {
            Dock::Top => "alto",
            Dock::Left => "sinistra",
            Dock::Right => "destra",
            Dock::Float => "mobile",
        }
    }
    fn from_key(s: &str) -> Dock {
        match s.trim() {
            "sinistra" => Dock::Left,
            "destra" => Dock::Right,
            "mobile" => Dock::Float,
            _ => Dock::Top,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Dock::Top => "In alto",
            Dock::Left => "A sinistra",
            Dock::Right => "A destra",
            Dock::Float => "Mobile",
        }
    }
}

/// Area di lavoro: barra multifunzione (Disegno e annotazione) o classica (menu e barre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workspace {
    Ribbon,
    Classic,
}

impl Workspace {
    pub fn label(self) -> &'static str {
        match self {
            Workspace::Ribbon => "Disegno e annotazione",
            Workspace::Classic => "GB-CAD classico",
        }
    }
    fn idx(self) -> usize {
        match self {
            Workspace::Ribbon => 0,
            Workspace::Classic => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toolbar {
    pub name: String,
    /// comandi (id delle icone); "|" = separatore; "@layer", "@color", "@ltype", "@lweight" = elenchi a discesa
    pub cmds: Vec<String>,
    /// visibile nell'area [multifunzione, classica]
    pub visible: [bool; 2],
    pub dock: Dock,
    /// barra dell'utente (si può eliminare e rinominare)
    pub custom: bool,
}

fn tb(name: &str, dock: Dock, classic: bool, cmds: &str) -> Toolbar {
    Toolbar {
        name: name.into(),
        cmds: cmds
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        visible: [false, classic],
        dock,
        custom: false,
    }
}

/// Le barre di partenza, come quelle di AutoCAD.
pub fn defaults() -> Vec<Toolbar> {
    vec![
        tb("Standard", Dock::Top, true, "new,open,save,plot,|,matchprop,|,undo,redo,|,pan,zoomwin,zoomprev,zoomext,|,props,dimstyle,style,|,help"),
        tb("Livelli", Dock::Top, true, "layer,@layer,laymcur,layiso,layon"),
        tb("Proprietà", Dock::Top, true, "@color,@ltype,@lweight"),
        tb("Disegna", Dock::Left, true, "line,pline,polygon,rect,arc,circle,revcloud,spline,ellipse,|,insert,block,point,hatch,gradient,region,table,mtext"),
        tb("Modifica", Dock::Right, true, "erase,copy,mirror,offset,array,move,rotate,scale,stretch,trim,extend,break,join,chamfer,fillet,explode"),
        tb("Quota", Dock::Top, false, "dimlinear,dimaligned,dimradius,dimdiameter,dimangular,|,leader,mleader,|,dimstyle"),
        tb("Testo", Dock::Top, false, "text,mtext,style,|,tcase,tjust,textfit,arctext"),
        tb("Zoom", Dock::Right, false, "zoomwin,zoomsel,zoomin,zoomout,zoomprev,zoomext,pan"),
        tb("Interroga", Dock::Top, false, "dist,area,list,id"),
        tb("UCS", Dock::Top, false, "ucs,plan"),
        tb("Gruppi", Dock::Top, false, "group,ungroup,groupedit"),
        tb("Blocchi", Dock::Top, false, "block,insert,bedit,bmanager,blib,|,attdef,attedit,|,bcount,burst"),
        tb("Riferimenti", Dock::Top, false, "xref,image,pdfattach"),
        tb("Vincoli geometrici", Dock::Float, false, "gccoincident,gccollinear,gcconcentric,gcfix,gcparallel,gcperpendicular,gchorizontal,gcvertical,gctangent,gcsymmetric,gcequal,|,autoconstrain,constraintbar,delconstraint"),
        tb("Rilievo", Dock::Float, false, "importpoints,tin,contours,volumes,profile,|,zquota,ctstaz,veh,scarpata"),
        tb("Vista 3D", Dock::Top, false, "3dorbit,vs_shade,vs_wire,plan"),
        tb("Modellazione", Dock::Top, false, "box,wedge,cylinder,cone,sphere,torus,pyramid,|,extrude,revolve,|,union,subtract,intersect,|,slice,section,|,movez,rotate3d,massprop,stlout"),
    ]
}

pub struct Toolbars {
    pub list: Vec<Toolbar>,
    pub ws: Workspace,
    /// RIBBONCLOSE: barra multifunzione chiusa anche nella sua area di lavoro
    pub ribbon_closed: bool,
    /// MENUBAR: barra dei menu a discesa
    pub menubar: bool,
    pub editor: Option<Editor>,
}

pub struct Editor {
    pub sel: usize,
    pub new_cmd: String,
    pub new_name: String,
    pub msg: String,
}

impl Toolbars {
    pub fn load() -> Self {
        let mut t = Toolbars {
            list: defaults(),
            ws: Workspace::Ribbon,
            ribbon_closed: false,
            menubar: true,
            editor: None,
        };
        if let Some(text) = crate::settings::read("barre.txt") {
            t.parse(&text);
        }
        t
    }

    fn parse(&mut self, text: &str) {
        let mut cur: Option<Toolbar> = None;
        let mut out: Vec<Toolbar> = vec![];
        for l in text.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with(';') {
                continue;
            }
            if let Some(n) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                out.extend(cur.take());
                let base = defaults().into_iter().find(|d| d.name == n);
                cur = Some(base.unwrap_or(Toolbar {
                    name: n.to_string(),
                    cmds: vec![],
                    visible: [false, true],
                    dock: Dock::Float,
                    custom: true,
                }));
                continue;
            }
            let Some((k, v)) = l.split_once('=') else {
                continue;
            };
            match (k.trim(), cur.as_mut()) {
                ("area", None) => {
                    self.ws = if v.trim() == "classica" {
                        Workspace::Classic
                    } else {
                        Workspace::Ribbon
                    }
                }
                ("multifunzione_chiusa", None) => self.ribbon_closed = v.trim() == "1",
                ("menu", None) => self.menubar = v.trim() != "0",
                ("aggancio", Some(t)) => t.dock = Dock::from_key(v),
                ("visibile", Some(t)) => {
                    let b: Vec<bool> = v.split(',').map(|x| x.trim() == "1").collect();
                    t.visible = [
                        b.first().copied().unwrap_or(false),
                        b.get(1).copied().unwrap_or(false),
                    ];
                }
                ("comandi", Some(t)) => {
                    t.cmds = v
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                }
                _ => {}
            }
        }
        out.extend(cur);
        // le barre predefinite che il file non nomina restano com'erano
        let mut list = defaults();
        for t in out {
            match list.iter_mut().find(|d| d.name == t.name) {
                Some(d) => *d = t,
                None => list.push(t),
            }
        }
        self.list = list;
    }

    pub fn to_text(&self) -> String {
        let mut s = format!(
            "; Barre degli strumenti di GB-CAD\narea={}\nmultifunzione_chiusa={}\nmenu={}\n",
            if self.ws == Workspace::Classic {
                "classica"
            } else {
                "multifunzione"
            },
            self.ribbon_closed as u8,
            self.menubar as u8
        );
        for t in &self.list {
            s.push_str(&format!(
                "\n[{}]\naggancio={}\nvisibile={},{}\ncomandi={}\n",
                t.name,
                t.dock.key(),
                t.visible[0] as u8,
                t.visible[1] as u8,
                t.cmds.join(",")
            ));
        }
        s
    }

    pub fn save(&self, eng: &mut Engine) {
        if let Err(e) = crate::settings::write("barre.txt", &self.to_text()) {
            eng.st.msg(format!("Barre non salvate: {e}"));
        }
    }

    pub fn ribbon_visible(&self) -> bool {
        self.ws == Workspace::Ribbon && !self.ribbon_closed
    }

    pub fn set_workspace(&mut self, ws: Workspace, eng: &mut Engine) {
        self.ws = ws;
        if ws == Workspace::Ribbon {
            self.ribbon_closed = false;
        }
        eng.st.msg(format!("Area di lavoro: {}.", ws.label()));
        self.save(eng);
    }

    fn shown(&self, t: &Toolbar) -> bool {
        t.visible[self.ws.idx()]
    }

    /// Disegna le barre visibili; restituisce il comando scelto.
    pub fn show(&mut self, ctx: &egui::Context, eng: &mut Engine) -> Option<String> {
        let mut go: Option<String> = None;
        let mut changed = false;
        for dock in [Dock::Top, Dock::Left, Dock::Right] {
            let idx: Vec<usize> = (0..self.list.len())
                .filter(|&i| self.list[i].dock == dock && self.shown(&self.list[i]))
                .collect();
            if idx.is_empty() {
                continue;
            }
            let frame = egui::Frame::none()
                .fill(crate::ribbon::BG)
                .inner_margin(egui::Margin::same(2.0));
            let mut body = |ui: &mut egui::Ui, this: &mut Self, vertical: bool| {
                for &i in &idx {
                    if let Some(c) = this.bar(ui, i, vertical, eng, &mut changed) {
                        go = Some(c);
                    }
                }
            };
            match dock {
                Dock::Top => {
                    egui::TopBottomPanel::top("barre_alto")
                        .frame(frame)
                        .show(ctx, |ui| {
                            ui.horizontal_wrapped(|ui| body(ui, self, false));
                        });
                }
                Dock::Left => {
                    egui::SidePanel::left("barre_sx")
                        .frame(frame)
                        .resizable(false)
                        .exact_width(32.0 * idx.len() as f32)
                        .show(ctx, |ui| {
                            ui.horizontal_top(|ui| body(ui, self, true));
                        });
                }
                _ => {
                    egui::SidePanel::right("barre_dx")
                        .frame(frame)
                        .resizable(false)
                        .exact_width(32.0 * idx.len() as f32)
                        .show(ctx, |ui| {
                            ui.horizontal_top(|ui| body(ui, self, true));
                        });
                }
            }
        }
        for i in 0..self.list.len() {
            if self.list[i].dock != Dock::Float || !self.shown(&self.list[i]) {
                continue;
            }
            let mut open = true;
            let name = self.list[i].name.clone();
            egui::Window::new(RichText::new(&name).size(12.0))
                .id(egui::Id::new(("barra", &name)))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_pos(egui::pos2(300.0 + 30.0 * i as f32, 220.0 + 20.0 * i as f32))
                .show(ctx, |ui| {
                    ui.set_max_width(260.0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(c) = self.bar(ui, i, false, eng, &mut changed) {
                            go = Some(c);
                        }
                    });
                });
            if !open {
                let w = self.ws.idx();
                self.list[i].visible[w] = false;
                changed = true;
            }
        }
        if changed {
            self.save(eng);
        }
        go
    }

    /// Una barra: maniglia, pulsanti, menu col tasto destro.
    fn bar(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        vertical: bool,
        eng: &mut Engine,
        changed: &mut bool,
    ) -> Option<String> {
        let mut go = None;
        let t = self.list[i].clone();
        let inner = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing = egui::vec2(1.0, 1.0);
            // maniglia, come le due righe in rilievo delle barre di AutoCAD
            let (r, resp) = ui.allocate_exact_size(
                if vertical {
                    egui::vec2(24.0, 7.0)
                } else {
                    egui::vec2(7.0, 24.0)
                },
                egui::Sense::click(),
            );
            let c = Color32::from_gray(120);
            if vertical {
                ui.painter().line_segment(
                    [
                        egui::pos2(r.left() + 3.0, r.center().y - 1.5),
                        egui::pos2(r.right() - 3.0, r.center().y - 1.5),
                    ],
                    Stroke::new(1.0_f32, c),
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(r.left() + 3.0, r.center().y + 1.5),
                        egui::pos2(r.right() - 3.0, r.center().y + 1.5),
                    ],
                    Stroke::new(1.0_f32, c),
                );
            } else {
                ui.painter().line_segment(
                    [
                        egui::pos2(r.center().x - 1.5, r.top() + 3.0),
                        egui::pos2(r.center().x - 1.5, r.bottom() - 3.0),
                    ],
                    Stroke::new(1.0_f32, c),
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(r.center().x + 1.5, r.top() + 3.0),
                        egui::pos2(r.center().x + 1.5, r.bottom() - 3.0),
                    ],
                    Stroke::new(1.0_f32, c),
                );
            }
            let mut menu_resp = resp.on_hover_text(&t.name);
            for c in &t.cmds {
                match c.as_str() {
                    "|" => {
                        if vertical {
                            ui.add(egui::Separator::default().horizontal().spacing(4.0));
                        } else {
                            ui.add(egui::Separator::default().vertical().spacing(4.0));
                        }
                    }
                    "@layer" => {
                        ui.scope(|ui| {
                            ui.set_max_width(170.0);
                            crate::panels::layer_combo(ui, eng);
                        });
                    }
                    "@color" => crate::panels::color_combo(ui, eng),
                    "@ltype" => crate::panels::linetype_combo(ui, eng),
                    "@lweight" => crate::panels::lweight_combo(ui, eng),
                    id => {
                        let tip = tooltip(id);
                        let r = ui.add(ToolButton(id.to_string())).on_hover_text(tip);
                        if r.clicked() {
                            go = Some(id.to_string());
                        }
                        menu_resp = menu_resp.union(r);
                    }
                }
            }
            menu_resp
        };
        let resp = if vertical {
            ui.vertical(inner).inner
        } else {
            ui.horizontal(inner).inner
        };
        let frame_rect = ui.min_rect();
        let _ = frame_rect;
        resp.context_menu(|ui| {
            self.context(ui, Some(i), changed);
        });
        let _ = eng;
        go
    }

    /// Menu col tasto destro: le barre da mostrare, l'aggancio, Personalizza.
    pub fn context(&mut self, ui: &mut egui::Ui, cur: Option<usize>, changed: &mut bool) {
        let w = self.ws.idx();
        ui.label(RichText::new("Barre degli strumenti").strong());
        for t in self.list.iter_mut() {
            if ui.checkbox(&mut t.visible[w], &t.name).changed() {
                *changed = true;
            }
        }
        if let Some(i) = cur {
            ui.separator();
            ui.label(RichText::new(format!("Barra «{}»", self.list[i].name)).strong());
            for d in [Dock::Top, Dock::Left, Dock::Right, Dock::Float] {
                if ui.radio(self.list[i].dock == d, d.label()).clicked() {
                    self.list[i].dock = d;
                    *changed = true;
                    ui.close_menu();
                }
            }
        }
        ui.separator();
        if ui.button("Personalizza…").clicked() {
            self.open_editor(cur.unwrap_or(0));
            ui.close_menu();
        }
    }

    pub fn open_editor(&mut self, sel: usize) {
        self.editor = Some(Editor {
            sel,
            new_cmd: String::new(),
            new_name: String::new(),
            msg: String::new(),
        });
    }

    /// Finestra "Personalizza barre degli strumenti" (come CUI per le barre).
    pub fn editor_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(mut ed) = self.editor.take() else {
            return;
        };
        let mut open = true;
        let mut changed = false;
        let w = self.ws.idx();
        egui::Window::new("Personalizza barre degli strumenti")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Area di lavoro:");
                    for ws in [Workspace::Ribbon, Workspace::Classic] {
                        if ui.radio(self.ws == ws, ws.label()).clicked() {
                            self.ws = ws;
                            changed = true;
                        }
                    }
                });
                ui.separator();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(190.0);
                        ui.label(RichText::new("Barre").strong());
                        egui::ScrollArea::vertical()
                            .id_salt("barre_el")
                            .max_height(300.0)
                            .show(ui, |ui| {
                                for (i, t) in self.list.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .checkbox(&mut t.visible[w], "")
                                            .on_hover_text("Visibile in questa area di lavoro")
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if ui.selectable_label(ed.sel == i, &t.name).clicked() {
                                            ed.sel = i;
                                        }
                                    });
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.new_name)
                                    .desired_width(110.0)
                                    .hint_text("nome"),
                            );
                            if ui.button("Nuova").clicked() {
                                let n = ed.new_name.trim().to_string();
                                if n.is_empty()
                                    || self.list.iter().any(|t| t.name.eq_ignore_ascii_case(&n))
                                    || n.contains(['[', ']'])
                                {
                                    ed.msg = "Scrivere un nome nuovo per la barra.".into();
                                } else {
                                    self.list.push(Toolbar {
                                        name: n,
                                        cmds: vec![],
                                        visible: [w == 0, w == 1],
                                        dock: Dock::Float,
                                        custom: true,
                                    });
                                    ed.sel = self.list.len() - 1;
                                    ed.new_name.clear();
                                    ed.msg.clear();
                                    changed = true;
                                }
                            }
                        });
                        if ui.button("Ripristina le barre predefinite").clicked() {
                            let custom: Vec<Toolbar> =
                                self.list.iter().filter(|t| t.custom).cloned().collect();
                            self.list = defaults();
                            self.list.extend(custom);
                            ed.sel = 0;
                            changed = true;
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(t) = self.list.get_mut(ed.sel) else {
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Barra «{}»", t.name)).strong());
                            if t.custom {
                                ui.label(
                                    RichText::new("(dell'utente)").color(Color32::from_gray(170)),
                                );
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Aggancio:");
                            egui::ComboBox::from_id_salt("aggancio")
                                .selected_text(t.dock.label())
                                .show_ui(ui, |ui| {
                                    for d in [Dock::Top, Dock::Left, Dock::Right, Dock::Float] {
                                        if ui.selectable_value(&mut t.dock, d, d.label()).changed()
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("barre_cmd")
                            .max_height(230.0)
                            .show(ui, |ui| {
                                let mut act: Option<(usize, i32)> = None;
                                for (k, c) in t.cmds.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if c == "|" {
                                            ui.label(
                                                RichText::new("- - - separatore - - -")
                                                    .color(Color32::from_gray(160)),
                                            );
                                        } else if c.starts_with('@') {
                                            ui.label(
                                                RichText::new(format!("elenco {}", &c[1..]))
                                                    .color(Color32::from_gray(200)),
                                            );
                                        } else {
                                            let (rr, _) = ui.allocate_exact_size(
                                                egui::vec2(18.0, 18.0),
                                                egui::Sense::hover(),
                                            );
                                            crate::ribbon::icon(ui.painter(), rr, c);
                                            ui.label(tooltip(c));
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Togli").clicked() {
                                                    act = Some((k, 0));
                                                }
                                                if ui.small_button("Giù").clicked() {
                                                    act = Some((k, 1));
                                                }
                                                if ui.small_button("Su").clicked() {
                                                    act = Some((k, -1));
                                                }
                                            },
                                        );
                                    });
                                }
                                if let Some((k, a)) = act {
                                    match a {
                                        0 => {
                                            t.cmds.remove(k);
                                        }
                                        -1 if k > 0 => t.cmds.swap(k, k - 1),
                                        1 if k + 1 < t.cmds.len() => t.cmds.swap(k, k + 1),
                                        _ => {}
                                    }
                                    changed = true;
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.new_cmd)
                                    .desired_width(120.0)
                                    .hint_text("comando, es. OFFSET"),
                            );
                            if ui.button("Aggiungi").clicked() {
                                match gbcad_cmd::alias::lookup(ed.new_cmd.trim()) {
                                    Some(name) => {
                                        t.cmds.push(name.to_string());
                                        ed.new_cmd.clear();
                                        ed.msg.clear();
                                        changed = true;
                                    }
                                    None => {
                                        ed.msg = format!(
                                            "Il comando «{}» non esiste.",
                                            ed.new_cmd.trim()
                                        )
                                    }
                                }
                            }
                            if ui.button("Separatore").clicked() {
                                t.cmds.push("|".into());
                                changed = true;
                            }
                        });
                        if t.custom {
                            ui.horizontal(|ui| {
                                if ui.button("Elimina la barra").clicked() {
                                    ed.msg = String::new();
                                    t.cmds.clear();
                                    t.name.clear();
                                    changed = true;
                                }
                            });
                        }
                    });
                });
                if !ed.msg.is_empty() {
                    ui.colored_label(Color32::from_rgb(240, 150, 110), &ed.msg);
                }
            });
        // una barra dell'utente eliminata ha il nome vuoto
        if self.list.iter().any(|t| t.name.is_empty()) {
            self.list.retain(|t| !t.name.is_empty());
            ed.sel = 0;
        }
        if changed {
            self.save(eng);
        }
        if open {
            self.editor = Some(ed);
        }
    }
}

/// Descrizione di un comando per il suggerimento.
pub fn tooltip(id: &str) -> String {
    let name = gbcad_cmd::alias::lookup(id).unwrap_or(id);
    let d = gbcad_cmd::alias::description(name);
    let first = gbcad_cmd::alias::COMMANDS
        .iter()
        .find(|c| c.0 == name)
        .and_then(|c| c.2.iter().find(|a| a.chars().count() > 2).or(c.2.first()))
        .copied();
    match (d.is_empty(), first) {
        (false, Some(a)) => format!("{d} ({a})"),
        (false, None) => d.to_string(),
        _ => match id {
            "props" => "Proprietà (Ctrl+1)".into(),
            "zoomwin" => "Zoom finestra".into(),
            "zoomext" => "Zoom estensioni".into(),
            "vs_shade" => "Stile di visualizzazione ombreggiato".into(),
            "vs_wire" => "Stile di visualizzazione filo di ferro".into(),
            "contours" => "Curve di livello".into(),
            "tin" => "Superficie TIN".into(),
            _ => id.to_uppercase(),
        },
    }
}

/// Pulsante quadrato con l'icona, come quelli delle barre di AutoCAD.
struct ToolButton(String);

impl egui::Widget for ToolButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
        if resp.hovered() {
            ui.painter().rect(
                r,
                2.0,
                crate::ribbon::HOVER,
                Stroke::new(1.0_f32, crate::ribbon::HOVER_BORDER),
            );
        }
        crate::ribbon::icon(ui.painter(), r.shrink(3.0), &self.0);
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barre_salvate_e_rilette() {
        let mut t = Toolbars {
            list: defaults(),
            ws: Workspace::Classic,
            ribbon_closed: false,
            menubar: true,
            editor: None,
        };
        t.list[0].dock = Dock::Float;
        t.list.push(Toolbar {
            name: "Mia".into(),
            cmds: vec!["line".into(), "|".into(), "offset".into()],
            visible: [true, false],
            dock: Dock::Left,
            custom: true,
        });
        let text = t.to_text();
        let mut u = Toolbars {
            list: vec![],
            ws: Workspace::Ribbon,
            ribbon_closed: false,
            menubar: true,
            editor: None,
        };
        u.parse(&text);
        assert_eq!(u.ws, Workspace::Classic);
        assert_eq!(u.list, t.list);
        // ogni comando delle barre predefinite esiste
        for b in defaults() {
            for c in b.cmds.iter().filter(|c| *c != "|" && !c.starts_with('@')) {
                assert!(
                    gbcad_cmd::alias::lookup(c).is_some()
                        || [
                            "props", "zoomwin", "zoomext", "vs_shade", "vs_wire", "contours",
                            "tin", "help", "image", "xref"
                        ]
                        .contains(&c.as_str()),
                    "{c}"
                );
            }
        }
    }
}
