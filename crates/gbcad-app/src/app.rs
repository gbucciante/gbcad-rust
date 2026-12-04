//! Finestra principale: menu, barre, area di disegno, riga di comando, schede Modello/Layout, barra di stato.

use crate::panels;
use crate::render::{self, View};
use eframe::egui::{self, Color32, CursorIcon, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke};
use gbcad_cmd::{alias, Engine, FileRequest, ViewRequest, Want};
use gbcad_core::snap::SnapHit;
use gbcad_core::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Pending {
    New,
    Open,
    /// apre `App::open_after` (Apri dalla palette dei riferimenti)
    OpenFile,
    Quit,
}

/// Le configurazioni di FINESTRE nel menu Visualizza e nella barra multifunzione.
const VP_CONFIGS: [(&str, &str); 10] = [("Singola", "vp_1"), ("Due: verticale", "vp_2v"), ("Due: orizzontale", "vp_2h"), ("Tre: destra", "vp_3d"), ("Tre: sinistra", "vp_3s"), ("Tre: sopra", "vp_3a"), ("Tre: sotto", "vp_3b"), ("Tre: verticale", "vp_3v"), ("Tre: orizzontale", "vp_3h"), ("Quattro: uguale", "vp_4")];

/// Il menu Express, ordinato come quello degli Express Tools di AutoCAD.
pub const EXPRESS_MENU: &[(&str, &[(&str, &str)])] = &[
    ("Blocchi", &[("Elenca proprietà oggetto annidato (XLIST)", "xlist"), ("Copia oggetti annidati (NCOPY)", "ncopy"), ("Taglia su bordo di blocco (BTRIM)", "btrim"), ("Estendi a bordo di blocco (BEXTEND)", "bextend"), ("Esplodi attributi in testo (BURST)", "burst"), ("Sostituisci blocco con xrif (BLOCKTOXREF)", "blocktoxref"), ("Sostituisci blocco (BLOCKREPLACE)", "blkrepl"), ("Scala blocchi (BSCALE)", "bscale"), ("Conta blocchi (BCOUNT)", "bcount"), ("Esporta valori attributi (ATTOUT)", "attout"), ("Importa valori attributi (ATTIN)", "attin"), ("Modifica attributo globale (GATTE)", "gatte")]),
    ("Testo", &[("Testo remoto (RTEXT)", "rtext"), ("Adatta testo (TEXTFIT)", "textfit"), ("Maschera testo (TEXTMASK)", "textmask"), ("Togli maschera (TEXTUNMASK)", "textunmask"), ("Esplodi testo (TXTEXP)", "txtexp"), ("Converti testo in testo multilinea (TXT2MTXT)", "mtjoin"), ("Testo allineato ad arco (ARCTEXT)", "arctext"), ("Allinea testo (TJUST)", "tjust"), ("Ruota testo (TORIENT)", "torient"), ("Cambia maiuscole/minuscole (TCASE)", "tcase"), ("Numerazione automatica (TCOUNT)", "tcount"), ("Mostra/nascondi cornici (TFRAMES)", "tframes")]),
    ("Strumenti di layout", &[("Allinea spazio (VPSYNC)", "vpsync"), ("Scala finestre (VPSCALE)", "scalavp"), ("Finestre multiple", "finmul"), ("Ingrandisci finestra (VPMAX)", "vpmax"), ("Riduci finestra (VPMIN)", "vpmin")]),
    ("Quote", &[("Aggiorna quote allo stile corrente", "dimupdate"), ("Associa direttrice ad annotazione (QLATTACH)", "qlattach"), ("Associa direttrici globalmente (QLATTACHSET)", "qlattachset"), ("Separa direttrici (QLDETACHSET)", "qldetachset"), ("Esporta stili di quota (DIMEX)", "dimex"), ("Importa stili di quota (DIMIM)", "dimim")]),
    ("Strumenti di selezione", &[("Seleziona per livello e tipo (GETSEL)", "getsel"), ("Selezione rapida (QSELECT)", "qselect")]),
    ("Livelli", &[("Isola livello (LAYISO)", "layiso"), ("Annulla isolamento (LAYUNISO)", "layuniso"), ("Corrispondenza livello (LAYMCH)", "laymove"), ("Livello corrente dall'oggetto (LAYCUR)", "laycur"), ("Copia oggetti su nuovo livello (COPYTOLAYER)", "copytolayer"), ("Disattiva livello (LAYOFF)", "layoff"), ("Attiva tutti i livelli (LAYON)", "layon"), ("Congela livello (LAYFRZ)", "layfrz"), ("Scongela tutti i livelli (LAYTHW)", "laythw"), ("Blocca livello (LAYLCK)", "laylck"), ("Sblocca livello (LAYULK)", "layulk"), ("Esplora livelli (LAYWALK)", "laywalk"), ("Unisci livelli (LAYMRG)", "laymrg"), ("Elimina livello (LAYDEL)", "laydel")]),
    ("Modifica", &[("Stiramento multiplo (MSTRETCH)", "mstretch"), ("Sposta/Copia/Ruota/Scala (MOCORO)", "mocoro"), ("Taglia esteso (EXTRIM)", "extrim"), ("Offset avanzato (EXOFFSET)", "exoffset"), ("Ordine per colore (CDORDER)", "cdorder"), ("Converti in 2D (FLATTEN)", "flatten"), ("Modifica polilinee multiple (MPEDIT)", "mpedit"), ("Elimina oggetti duplicati (OVERKILL)", "overkill"), ("Cambia proprietà (EXCHPROP)", "exchprop")]),
    ("Disegna", &[("Linea di interruzione (BREAKLINE)", "breakline"), ("Super tratteggio (SUPERHATCH)", "superhatch")]),
    ("Strumenti per file", &[("Ripristina disegno salvato (REVERT)", "revert"), ("Salva tutti i disegni (SAVEALL)", "saveall"), ("Chiudi tutti i disegni (CLOSEALL)", "closeall"), ("Esci rapido (QQUIT)", "qquit"), ("Reindirizza percorsi (REDIR)", "redir"), ("Modalità di reindirizzamento (REDIRMODE)", "redirmode"), ("Converti versione DWG (CONVERTIVERSIONE)", "odaponte")]),
    ("Strumenti", &[("Ruota UCS (RTUCS)", "rtucs"), ("Vista in pianta (EXPLAN)", "explan"), ("Crea tipo di linea (MKLTYPE)", "mkltype"), ("Crea forma (MKSHAPE)", "mkshape"), ("Modifica alias (ALIASEDIT)", "aliasedit")]),
];

/// Il menu CadTools (topografia e strade), come nella versione web.
pub const CADTOOLS_MENU: &[(&str, &[(&str, &str)])] = &[
    ("Superfici", &[("Crea superficie", "tin"), ("Elenco delle superfici", "surflist"), ("Reticolo dei triangoli", "surftri"), ("Bordo della superficie", "surfbordo"), ("Curve di livello", "contours"), ("Quota dalla superficie", "surfquota"), ("Pendenza dalla superficie", "surfpend"), ("Drappeggia", "surfdrap"), ("Volumi di sterro e riporto", "volumes"), ("Sezione dalla superficie", "surfsez")]),
    ("Quote", &[("Quota agli oggetti (QUOTAZ)", "zquota"), ("Tabella delle quote", "zvert"), ("Livella polilinea", "zliv"), ("Quote dal testo", "ztxt"), ("Annota quote", "zann"), ("Frecce di pendenza", "zfrec"), ("Tabella delle pendenze", "zpend"), ("Profilo longitudinale", "profile")]),
    ("Coordinate e assi", &[("Griglia di coordinate", "ctgrid"), ("Disegna da coordinate", "ctcoord"), ("Blocchi su progressiva", "ctstablk"), ("Testi su progressiva", "ctstatxt"), ("Stazionamento", "ctstaz"), ("Annota coordinate dei punti", "ctannpt")]),
    ("Polilinee", &[("Calcolo delle lunghezze", "lengths"), ("Offset multiplo", "multioffset"), ("Inverti polilinea", "reverse"), ("Densifica", "densify"), ("Pulisci vertici", "ctdedup"), ("Semplifica", "simplify"), ("Retta di miglior adattamento", "bestfit")]),
    ("Segnaletica", &[("Scarpata", "scarpata"), ("Chevron", "ctchev"), ("Attraversamento pedonale", "ctzebra"), ("Pista ciclabile", "ctbike"), ("Traiettoria di un veicolo", "veh")]),
    ("Livelli", &[("Spegni gli altri livelli", "layoffothers"), ("Spegni livello", "layoff"), ("Sposta su livello", "laymove"), ("Rapporto livelli CSV", "layreport")]),
    ("Esportazioni CSV", &[("Testi", "csvtxt"), ("Punti e cerchi", "csvpt"), ("Polilinee", "csvpl"), ("Aree dei tratteggi", "csvha"), ("Blocchi e attributi", "csvblk")]),
    ("Testi e pulizia", &[("Aggiungi o togli caratteri", "textchars"), ("Allinea a sinistra", "alignleft"), ("Testo lungo una linea", "textonline"), ("Elimina dentro/fuori", "inout")]),
];

pub struct App {
    pub eng: Engine,
    views: HashMap<Space, View>,
    view_prev: Vec<(Space, View)>,
    last_wheel_push: Option<Instant>,
    cmd_input: String,
    cmd_hist: Vec<String>,
    hist_idx: Option<usize>,
    file: Option<PathBuf>,
    box_start: Option<(P2, Pos2)>,
    grip: Option<(EntityId, usize)>,
    canvas: Rect,
    /// tutta l'area di disegno (con le finestre affiancate `canvas` è solo quella corrente)
    canvas_full: Rect,
    /// GBCAD_BENCH=N: misura N fotogrammi di zoom e pan automatici, scrive i tempi ed esce
    bench: Option<(usize, Vec<f64>, Instant, Vec<f64>)>,
    /// Disegno in cache dello spazio modello (linee nella scheda grafica, riquadri per lo scarto).
    dcache: crate::display::Cache,
    /// evidenziazione delle selezioni grandi nella scheda grafica
    scache: crate::display::SelCache,
    /// Ultima vista disegnata e quando è cambiata: a vista ferma la cache si ritessella allo zoom giusto.
    last_view: (View, Instant),
    fit_pending: bool,
    confirm: Option<Pending>,
    allow_close: bool,
    pub show_layers: bool,
    pub show_props: bool,
    pub show_osnap: bool,
    pub show_help: bool,
    cursor_world: P2,
    snap_hit: Option<SnapHit>,
    last_title: String,
    tab: crate::ribbon::Tab,
    save_r12: bool,
    save_dwg: crate::dwg::DwgVer,
    /// La versione DWG scelta in Salva con nome per il file aperto: «Salva» la riusa (come AutoCAD).
    file_dwg: Option<crate::dwg::DwgVer>,
    pub prefs: crate::prefs::Prefs,
    saved_modes: gbcad_cmd::Modes,
    options: Option<crate::options::OptionsUi>,
    /// menu del tasto destro aperto in questo punto dello schermo
    /// il clic è cominciato con un menu aperto: serve solo a chiuderlo
    press_in_menu: bool,
    rc_menu: Option<Pos2>,
    /// menu del grip di una polilinea (tasto destro sul grip): posizione, oggetto, grip
    grip_menu: Option<(Pos2, EntityId, usize)>,
    show_dimstyle: bool,
    show_textstyle: bool,
    ds_sel: String,
    ts_sel: String,
    text_buf: Option<String>,
    plot_dlg: Option<crate::plotdlg::PlotDlg>,
    /// la finestra Stampa nascosta mentre si indica la finestra di stampa nel disegno
    plot_pick: Option<crate::plotdlg::PlotDlg>,
    plot_tables: Option<(Vec<gbcad_plot::PenTable>, Option<usize>)>,
    pdf_dlg: Option<crate::pdfunder::PdfDlg>,
    /// schermo pulito (Ctrl+0): senza barra multifunzione e pannelli
    clean: bool,
    /// comandi della barra di accesso rapido
    qat: Vec<String>,
    /// barre degli strumenti e area di lavoro (multifunzione o classica)
    bars: crate::toolbars::Toolbars,
    show_qat: bool,
    /// Libreria dei motivi di tratteggio (MOTIVI): aperta e filtro per nome.
    show_patterns: Option<String>,
    spell: Option<SpellUi>,
    qat_new: String,
    /// finestra degli alias personali: copia in modifica, alias e comando nuovi, messaggio
    alias_edit: Option<(Vec<(String, String)>, String, String, String)>,
    /// spazio modello attivo dentro una finestra di layout (layout, id della finestra)
    mspace: Option<(usize, EntityId)>,
    show_lisp: bool,
    /// finestre VBA (Macro, Gestione VBA, Editor di Visual Basic)
    vba: crate::vbaui::VbaUi,
    lisp_buf: String,
    /// texture delle immagini raster collegate, per percorso
    images: HashMap<String, Option<egui::TextureHandle>>,
    /// vista 3D attiva (3DORBITA)
    orbit: Option<crate::view3d::Orbit>,
    /// l'editor di blocchi era aperto al fotogramma precedente
    bedit_seen: bool,
    /// menu a discesa di una maniglia dinamica: (blocco, maniglia, posizione, proprietà, scelte, corrente)
    dyn_menu: Option<(EntityId, usize, Pos2, String, Vec<String>, String)>,
    dyn_menu_frame: u64,
    blk_mgr: crate::blockpanels::Manager,
    blk_lib: crate::blockpanels::Library,
    /// REVERT: domanda di conferma aperta
    revert_ask: bool,
    /// VPMAX: layout a cui tornare con VPMIN
    vpmax_back: Option<Space>,
    /// due monitor: dove stanno riga di comando, palette, barre e barra multifunzione (screens.rs)
    scr: crate::screens::Screens,
    /// logo in alto a sinistra
    logo: Option<egui::TextureHandle>,
    /// PULSANTI: barra di accesso rapido nascosta
    hide_qat: bool,
    /// COLLEGAMENTI: finestra dei collegamenti a manuale e video
    show_links: bool,
    autosave: crate::recover::Autosave,
    recover_list: Vec<crate::recover::Entry>,
    show_recover: bool,
    page_setup: Option<crate::plotdlg::PageSetup>,
    /// finestra «Campo» (nascosta mentre si sceglie l'oggetto)
    field_dlg: Option<crate::fieldsui::FieldDlg>,
    field_picking: bool,
    props_dlg: Option<crate::fieldsui::PropsDlg>,
    dx_dlg: Option<crate::fieldsui::DxDlg>,
    dx_picking: bool,
    show_xrefs: bool,
    xref_sel: Option<String>,
    xwatch: crate::xrefui::Watch,
    open_after: Option<PathBuf>,
    /// layout da aprire dopo il caricamento (Apri foglio)
    open_layout: Option<String>,
    show_ssm: bool,
    sheetset: Option<crate::fogli::SheetSet>,
    ss_sel: Option<usize>,
    ss_dirty: bool,
    publish_dlg: Option<crate::fogli::PublishDlg>,
}

const CMD_ID: &str = "gbcad_cmdline";
/// Logo di GB-CAD in alto a sinistra (assets/gbcad-logo.svg disegnato a 52 px di altezza).
const LOGO_PNG: &[u8] = include_bytes!("../assets/gbcad-logo.png");

/// Icona delle finestre di GB-CAD (la stessa di gbcad.ico).
pub fn icon() -> std::sync::Arc<egui::IconData> {
    // sempre la stessa Arc: egui riconosce l'icona già data alle finestre e non la rimanda a ogni fotogramma
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| std::sync::Arc::new(eframe::icon_data::from_png_bytes(include_bytes!("../assets/gbcad-256.png")).unwrap_or_default())).clone()
}

/// Numero di versione mostrato accanto al nome (Cargo.toml del progetto).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
use crate::screens::{Place, OUT_BARS, OUT_CMD, OUT_LAYERS, OUT_PROPS, OUT_RIBBON};

/// Vero se il testo è un'espressione LISP con parentesi (o virgolette) ancora aperte.
fn lisp_unbalanced(s: &str) -> bool {
    let t = s.trim_start();
    if !(t.starts_with('(') || t.starts_with('!')) {
        return false;
    }
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for c in t.chars() {
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    depth > 0 || in_str
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<String>) -> Self {
        crate::settings::load_saved_patterns();
        crate::settings::init_spell();
        let mut app = App {
            eng: Engine::new(),
            views: HashMap::new(),
            view_prev: Vec::new(),
            last_wheel_push: None,
            cmd_input: String::new(),
            cmd_hist: Vec::new(),
            hist_idx: None,
            file: None,
            box_start: None,
            grip: None,
            canvas: Rect::NOTHING,
            canvas_full: Rect::NOTHING,
            dcache: crate::display::Cache::new(),
            scache: crate::display::SelCache::new(),
            last_view: (View::default(), Instant::now()),
            bench: std::env::var("GBCAD_BENCH").ok().and_then(|v| v.parse().ok()).map(|n| (n, vec![], Instant::now(), vec![])),
            fit_pending: false,
            confirm: None,
            allow_close: false,
            show_layers: false,
            show_props: false,
            show_osnap: false,
            show_help: false,
            cursor_world: P2::ZERO,
            snap_hit: None,
            last_title: String::new(),
            tab: crate::ribbon::Tab::Home,
            save_r12: false,
            save_dwg: crate::settings::load_dwg_version(),
            file_dwg: None,
            prefs: Default::default(),
            saved_modes: Default::default(),
            options: None,
            rc_menu: None,
            grip_menu: None,
            press_in_menu: false,
            show_dimstyle: false,
            show_textstyle: false,
            ds_sel: String::new(),
            ts_sel: String::new(),
            text_buf: None,
            plot_dlg: None,
            plot_pick: None,
            plot_tables: None,
            pdf_dlg: None,
            clean: false,
            qat: crate::settings::load_qat(),
            bars: crate::toolbars::Toolbars::load(),
            show_qat: false,
            show_patterns: None,
            spell: None,
            qat_new: String::new(),
            alias_edit: None,
            mspace: None,
            show_lisp: false,
            vba: Default::default(),
            lisp_buf: "(defun c:CIAO ()\n  (princ \"\\nCiao da GB-LISP!\")\n  (princ))\n".into(),
            images: HashMap::new(),
            orbit: None,
            bedit_seen: false,
            dyn_menu: None,
            dyn_menu_frame: 0,
            blk_mgr: Default::default(),
            blk_lib: Default::default(),
            revert_ask: false,
            vpmax_back: None,
            scr: crate::screens::Screens::load(),
            logo: None,
            hide_qat: false,
            show_links: false,
            autosave: Default::default(),
            recover_list: crate::recover::orphans(),
            show_recover: false,
            page_setup: None,
            field_dlg: None,
            field_picking: false,
            props_dlg: None,
            dx_dlg: None,
            dx_picking: false,
            show_xrefs: false,
            xref_sel: None,
            xwatch: Default::default(),
            open_after: None,
            open_layout: None,
            show_ssm: false,
            sheetset: None,
            ss_sel: None,
            ss_dirty: false,
            publish_dlg: None,
        };
        app.eng.st.field_info.tz = crate::fieldsui::tz_offset();
        app.show_recover = !app.recover_list.is_empty();
        app.eng.st.user_aliases = crate::settings::load_aliases();
        app.prefs = crate::prefs::Prefs::load(&mut app.eng.st.modes);
        app.saved_modes = app.eng.st.modes.clone();
        app.apply_prefs(&cc.egui_ctx);
        app.eng.st.doc.layouts[0].entities.clear();
        if let Some(f) = file {
            app.load(PathBuf::from(f));
        } else {
            gbcad_dxf_default_viewport(&mut app.eng.st.doc);
        }
        app
    }

    /// Mette in opera le opzioni che non si leggono a ogni disegno (scala dell'interfaccia, icona UCS).
    fn apply_prefs(&mut self, ctx: &egui::Context) {
        ctx.set_zoom_factor(self.prefs.ui_scale);
        crate::ribbon::set_light(self.prefs.light);
        crate::ribbon::set_mono(self.prefs.mono_icons);
        ctx.set_visuals(crate::ribbon::visuals());
        render::UCS_ICON.with(|c| c.set(self.prefs.ucs));
    }

    fn open_options(&mut self) {
        let doc = &self.eng.st.doc;
        let ds = doc.dim_style(&doc.current_dim_style);
        self.options = Some(crate::options::OptionsUi {
            tab: self.options.as_ref().map(|o| o.tab).unwrap_or(crate::options::Tab::Display),
            prefs: self.prefs.clone(),
            modes: self.eng.st.modes.clone(),
            save_r12: self.save_r12,
            dwg: self.save_dwg,
            ws: self.bars.ws,
            menubar: self.bars.menubar,
            ltscale: doc.header.ltscale,
            dimtxt: ds.txt,
            dimdec: ds.dec,
            dimstyle: ds.name.clone(),
            polar_text: format!("{}", self.eng.st.modes.polar_inc),
        });
    }

    fn apply_options(&mut self, ctx: &egui::Context, u: &crate::options::OptionsUi) {
        self.prefs = u.prefs.clone();
        let mut m = u.modes.clone();
        match u.polar_text.trim().replace(',', ".").parse::<f64>() {
            Ok(v) if v > 0.0 && v <= 180.0 => m.polar_inc = v,
            _ => self.eng.st.msg(format!("Angolo di incremento polare non valido (da 0 a 180): resta {}°.", m.polar_inc)),
        }
        self.eng.st.modes = m;
        self.save_r12 = u.save_r12;
        if u.dwg != self.save_dwg {
            self.save_dwg = u.dwg;
            crate::settings::save_dwg_version(u.dwg);
        }
        if u.ws != self.bars.ws {
            self.bars.set_workspace(u.ws, &mut self.eng);
        }
        if u.menubar != self.bars.menubar {
            self.bars.menubar = u.menubar;
            self.bars.save(&mut self.eng);
        }
        let doc = &self.eng.st.doc;
        let ds = doc.dim_style(&doc.current_dim_style).clone();
        if (u.ltscale - doc.header.ltscale).abs() > 1e-12 || (u.dimtxt - ds.txt).abs() > 1e-12 || u.dimdec != ds.dec {
            self.eng.st.checkpoint("Opzioni del disegno");
            let doc = &mut self.eng.st.doc;
            if u.ltscale > 0.0 {
                doc.header.ltscale = u.ltscale;
            }
            let name = doc.current_dim_style.clone();
            if let Some(d) = doc.dim_style_mut(&name) {
                if u.dimtxt > 0.0 {
                    d.txt = u.dimtxt;
                }
                d.dec = u.dimdec.min(8);
            }
            doc.touch();
        }
        self.apply_prefs(ctx);
        self.save_prefs();
    }

    fn save_prefs(&mut self) {
        self.saved_modes = self.eng.st.modes.clone();
        if let Err(e) = self.prefs.save(&self.eng.st.modes) {
            self.eng.st.msg(format!("Opzioni non salvate: {e}"));
        }
    }

    fn options_window(&mut self, ctx: &egui::Context) {
        use crate::options::Action;
        let Some(mut u) = self.options.take() else { return };
        let cfg = crate::settings::config_dir().map(|d| d.display().to_string()).unwrap_or_else(|| "(non trovata)".into());
        let dn = gbcad_core::spell::dict_names();
        let dicts = if dn.is_empty() { "Nessun dizionario caricato".to_string() } else { format!("Caricati: {}", dn.iter().map(|d| d.0.as_str()).collect::<Vec<_>>().join(", ")) };
        let act = crate::options::show(ctx, &mut u, &cfg, &dicts, crate::dwg::oda_available());
        let mut keep = true;
        match act {
            Some(Action::Ok) => {
                self.apply_options(ctx, &u);
                self.eng.st.msg("Opzioni salvate.");
                keep = false;
            }
            Some(Action::Apply) => self.apply_options(ctx, &u),
            Some(Action::Cancel) => keep = false,
            Some(Action::Defaults) => {
                let mut m = gbcad_cmd::Modes::default();
                m.grid_spacing = u.modes.grid_spacing;
                m.snap_spacing = u.modes.snap_spacing;
                u.prefs = crate::prefs::Prefs::default();
                u.polar_text = format!("{}", m.polar_inc);
                u.modes = m;
            }
            Some(Action::Patterns) => self.show_patterns = Some(String::new()),
            Some(Action::Dicts) => {
                if let Some(p) = rfd::FileDialog::new().set_title("Dizionario Hunspell (.dic con il suo .aff) o elenco di parole").add_filter("Dizionari", &["dic", "DIC", "txt", "TXT"]).pick_file() {
                    match gbcad_core::spell::load_dict_file(&p) {
                        Some(n) => {
                            crate::settings::remember_dict_path(&p);
                            self.eng.st.msg(format!("Dizionario «{n}» caricato."));
                        }
                        None => self.eng.st.msg(format!("«{}» non contiene parole.", p.display())),
                    }
                }
            }
            Some(Action::Qat) => self.show_qat = true,
            Some(Action::Aliases) => self.eng.run("aliasedit"),
            Some(Action::Toolbars) => self.bars.open_editor(0),
            Some(Action::OpenFolder) => {
                if let Some(d) = crate::settings::config_dir() {
                    let _ = std::fs::create_dir_all(&d);
                    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                    if std::process::Command::new(opener).arg(&d).spawn().is_err() {
                        self.eng.st.msg(format!("Cartella delle impostazioni: {}", d.display()));
                    }
                }
            }
            Some(Action::Export) => {
                self.apply_options(ctx, &u);
                if let Some(p) = rfd::FileDialog::new().add_filter("Configurazione GB-CAD", &["txt"]).set_file_name("GB-CAD-configurazione.txt").save_file() {
                    match std::fs::write(&p, crate::prefs::export_config()) {
                        Ok(_) => self.eng.st.msg(format!("Configurazione esportata in {}.", p.display())),
                        Err(e) => self.eng.st.msg(format!("Esportazione non riuscita: {e}")),
                    }
                }
            }
            Some(Action::Import) => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Configurazione GB-CAD", &["txt"]).pick_file() {
                    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| crate::prefs::import_config(&t)) {
                        Ok(n) => {
                            self.prefs = crate::prefs::Prefs::load(&mut self.eng.st.modes);
                            self.saved_modes = self.eng.st.modes.clone();
                            self.eng.st.user_aliases = crate::settings::load_aliases();
                            self.save_dwg = crate::settings::load_dwg_version();
                            crate::settings::load_saved_patterns();
                            self.apply_prefs(ctx);
                            self.eng.st.msg(format!("Configurazione importata ({n} file). Barre e barra di accesso rapido valgono dal prossimo avvio."));
                            self.open_options();
                            return;
                        }
                        Err(e) => self.eng.st.msg(format!("Importazione non riuscita: {e}")),
                    }
                }
            }
            None => {}
        }
        if keep {
            self.options = Some(u);
        }
    }

    /// Lo spazio che si vede: con MSPAZIO attivo è il layout, anche se si lavora nel modello.
    /// Aggiorna il disegno in cache dello spazio modello: subito se il documento è cambiato,
    /// a vista ferma se lo zoom è lontano da quello con cui si era tessellato.
    fn update_cache(&mut self, ctx: &egui::Context) {
        if self.space() != Space::Model {
            return;
        }
        let v = self.view();
        let now = Instant::now();
        if v != self.last_view.0 {
            self.last_view = (v, now);
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        let idle = now.duration_since(self.last_view.1).as_millis() >= 250;
        let st = render::Style { paper_white: false, lwt: self.eng.st.modes.lwt };
        let key = crate::display::key_of(&self.eng.st.doc, &st);
        if self.dcache.stale(key, v.s, idle) {
            self.dcache.build(&self.eng.st.doc, &st, key, v.s, v.c);
        }
    }

    /// Le entità dello spazio corrente vicine a `q`: dalla cache se è aggiornata, altrimenti tutte.
    fn near(&self, q: P2, tol: f64) -> std::borrow::Cow<'_, [Entity]> {
        near_in(&self.dcache, &self.eng.st.doc, self.eng.st.modes.lwt, self.space() == Space::Model, q, tol)
    }

    fn space(&self) -> Space {
        match self.mspace {
            Some((i, _)) => Space::Layout(i),
            None => self.eng.st.doc.space,
        }
    }

    /// Matrice modello → carta della finestra attiva e il suo rettangolo sul foglio.
    fn vp_affine(&self) -> Option<(Affine, P2, P2)> {
        let (i, id) = self.mspace?;
        let e = self.eng.st.doc.layouts.get(i)?.entities.iter().find(|e| e.id == id)?;
        let Geom::Viewport { c, w, h, view_c, view_h, .. } = &e.geom else { return None };
        let k = h / view_h.max(1e-12);
        Some((Affine::translate(*c).then_pre(Affine::scale(k, k)).then_pre(Affine::translate(-*view_c)), *c - P2::new(w / 2.0, h / 2.0), *c + P2::new(w / 2.0, h / 2.0)))
    }

    fn enter_mspace(&mut self, layout: usize, vp: EntityId) {
        self.eng.cancel();
        self.eng.st.sel.clear();
        self.mspace = Some((layout, vp));
        self.eng.st.doc.space = Space::Model;
        self.eng.st.msg("MSPAZIO: si lavora nel modello dentro la finestra (doppio clic fuori per tornare alla carta).");
    }

    fn exit_mspace(&mut self) {
        if let Some((i, _)) = self.mspace.take() {
            self.eng.cancel();
            self.eng.st.sel.clear();
            self.eng.st.doc.space = Space::Layout(i);
        }
    }

    /// Zoom (fattore > 1 = avvicina) e pan della finestra attiva, in coordinate di carta.
    fn vp_zoom_pan(&mut self, at_paper: Option<P2>, factor: f64, pan_paper: P2) {
        let Some((i, id)) = self.mspace else { return };
        if let Some(e) = self.eng.st.doc.layouts[i].entities.iter_mut().find(|e| e.id == id) {
            if let Geom::Viewport { c, h, view_c, view_h, .. } = &mut e.geom {
                let k = *h / view_h.max(1e-12);
                if let Some(p) = at_paper {
                    let q = *view_c + (p - *c) / k;
                    *view_h /= factor;
                    let k2 = *h / view_h.max(1e-12);
                    *view_c = q - (p - *c) / k2;
                }
                let k = *h / view_h.max(1e-12);
                *view_c = *view_c - pan_paper / k;
            }
        }
    }

    /// Finestre affiancate attive nello spazio modello (FINESTRE).
    fn tiled(&self) -> bool {
        self.mspace.is_none() && self.eng.st.doc.space == Space::Model && self.eng.st.doc.tiles.len() > 1 && self.orbit.is_none()
    }

    /// Rettangolo sullo schermo della finestra affiancata `i`.
    fn tile_rect(&self, i: usize) -> Rect {
        let f = self.canvas_full;
        let t = &self.eng.st.doc.tiles[i];
        let (w, h) = (f.width(), f.height());
        Rect::from_min_max(egui::pos2(f.left() + t.ll.x as f32 * w, f.bottom() - t.ur.y as f32 * h), egui::pos2(f.left() + t.ur.x as f32 * w, f.bottom() - t.ll.y as f32 * h))
    }

    fn tile_view(&self, i: usize) -> View {
        let t = &self.eng.st.doc.tiles[i];
        let ph = self.tile_rect(i).height().max(1.0) as f64;
        View { c: t.c, s: if t.h > 0.0 { ph / t.h } else { 2.0 } }
    }

    fn view(&self) -> View {
        if self.tiled() {
            return self.tile_view(self.eng.st.doc.tile_active.min(self.eng.st.doc.tiles.len() - 1));
        }
        let s = self.space();
        self.views.get(&s).copied().unwrap_or_else(|| match s {
            Space::Model => View { c: P2::new(210.0, 148.5), s: 2.0 },
            Space::Layout(i) => {
                let l = &self.eng.st.doc.layouts[i.min(self.eng.st.doc.layouts.len() - 1)];
                View { c: P2::new(l.paper_w / 2.0, l.paper_h / 2.0), s: 2.0 }
            }
        })
    }

    fn set_view(&mut self, v: View) {
        if self.tiled() {
            let i = self.eng.st.doc.tile_active.min(self.eng.st.doc.tiles.len() - 1);
            let ph = self.tile_rect(i).height().max(1.0) as f64;
            let t = &mut self.eng.st.doc.tiles[i];
            t.c = v.c;
            t.h = ph / v.s.max(1e-12);
            return;
        }
        let s = self.space();
        self.views.insert(s, v);
    }

    fn push_view(&mut self) {
        let v = self.view();
        self.view_prev.push((self.space(), v));
        if self.view_prev.len() > 50 {
            self.view_prev.remove(0);
        }
    }

    fn zoom_extents(&mut self) {
        if let Some((i, id)) = self.mspace {
            let bb = self.eng.st.doc.extents(Space::Model);
            if let Some(e) = self.eng.st.doc.layouts[i].entities.iter_mut().find(|e| e.id == id) {
                if let (Geom::Viewport { w, h, view_c, view_h, .. }, false) = (&mut e.geom, bb.is_empty()) {
                    *view_c = bb.center();
                    *view_h = (bb.height().max(bb.width() * *h / w.max(1e-9)) * 1.05).max(1e-6);
                }
            }
            return;
        }
        self.push_view();
        let mut v = self.view();
        let bb = match self.space() {
            Space::Model => self.eng.st.doc.extents(Space::Model),
            Space::Layout(i) => {
                let l = &self.eng.st.doc.layouts[i];
                let mut b = BBox::from_pts(P2::ZERO, P2::new(l.paper_w, l.paper_h));
                b.union(&self.eng.st.doc.extents(Space::Layout(i)));
                b
            }
        };
        if bb.is_empty() {
            return;
        }
        let bb = if bb.width() < 1e-9 && bb.height() < 1e-9 { bb.inflate(10.0) } else { bb };
        v.fit(&bb, self.canvas);
        self.set_view(v);
    }

    fn title(&self) -> String {
        let name = self.file.as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1.dxf".into());
        format!("GB-CAD {} — {}{}", VERSION, name, if self.eng.st.modified { " *" } else { "" })
    }

    /* ---------------- file ---------------- */

    fn load_lisp(&mut self, path: &std::path::Path) {
        match std::fs::read(path) {
            Ok(b) => {
                let text = String::from_utf8(b.clone()).unwrap_or_else(|_| b.iter().map(|&c| c as char).collect());
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.eng.lisp_load(&name, &text);
                crate::settings::remember_lisp(path);
            }
            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
        }
    }

    fn load(&mut self, path: PathBuf) {
        let is_dwg = path.extension().map(|e| e.eq_ignore_ascii_case("dwg")).unwrap_or(false);
        let data = if is_dwg {
            self.eng.st.msg(format!("Conversione DWG con {}…", crate::dwg::available().unwrap_or_else(|| "convertitore esterno".into())));
            crate::dwg::dwg_to_dxf(&path).map_err(|e| std::io::Error::other(e))
        } else {
            std::fs::read(&path)
        };
        match data {
            Ok(bytes) => match gbcad_dxf::read_dxf_bytes(&bytes) {
                Ok((doc, rep)) => {
                    let n = rep.entities;
                    self.eng.st.file_name = Some(path.to_string_lossy().to_string());
                    self.eng.st.field_info.save_date = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                    self.eng.st.field_info.plot_date = None;
                    self.eng.set_document(doc);
                    self.eng.st.msg(format!("Aperto {} ({}): {} oggetti.", path.display(), if rep.version.is_empty() { "DXF".into() } else { rep.version.clone() }, n));
                    if !rep.skipped.is_empty() {
                        let s: Vec<String> = rep.skipped.iter().map(|(k, v)| format!("{k} ×{v}")).collect();
                        self.eng.st.msg(format!("Non ancora gestiti (saltati): {}", s.join(", ")));
                    }
                    self.file = Some(path);
                    self.file_dwg = None;
                    self.xwatch.forget_all();
                    self.reload_xrefs();
                    self.images.clear();
                    self.views.clear();
                    self.view_prev.clear();
                    self.fit_pending = true;
                }
                Err(e) => self.eng.st.msg(format!("Impossibile aprire il file: {e}")),
            },
            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
        }
    }

    /// Percorso di un file collegato (immagine o riferimento): com'è, o accanto al disegno.
    fn resolve(&self, p: &str) -> PathBuf {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return pb;
        }
        if let Some(dir) = self.file.as_ref().and_then(|f| f.parent()) {
            let rel = dir.join(&pb);
            if rel.exists() {
                return rel;
            }
            if let Some(name) = pb.file_name() {
                return dir.join(name);
            }
        }
        pb
    }

    fn reload_xrefs(&mut self) {
        if self.eng.st.doc.blocks.values().any(|b| b.xref.is_some()) {
            self.reload_xrefs_only(None);
        }
    }

    /// Ricarica un riferimento (o tutti), da DWG o DXF; la data del file si ricorda per l'avviso.
    fn reload_xrefs_only(&mut self, only: Option<&str>) {
        let res: Vec<(String, String, PathBuf)> = self.eng.st.doc.blocks.values().filter_map(|b| b.xref.clone().map(|p| (b.name.clone(), p))).map(|(n, p)| {
            let r = self.resolve(&p);
            (n, p, r)
        }).collect();
        let mut done = vec![];
        self.eng.reload_xrefs_named(only, |p| {
            let real = res.iter().find(|(_, a, _)| a == p).map(|(_, _, r)| r.clone()).unwrap_or_else(|| PathBuf::from(p));
            let d = crate::xrefui::load_doc(&real)?;
            done.push(real);
            Ok(d)
        });
        for (n, _, r) in &res {
            if done.contains(r) {
                self.xwatch.loaded(n, r);
            }
        }
    }

    /// La barra del confronto sopra il disegno, come quella di AutoCAD.
    fn compare_bar(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.eng.st.compare else { return };
        let mut cmd: Option<&str> = None;
        let pos = egui::pos2(self.canvas.center().x, self.canvas.top() + 8.0);
        egui::Area::new(egui::Id::new("barra_confronto")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_TOP).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("Confronto con {}", c.name));
                    ui.separator();
                    ui.checkbox(&mut c.show_a, egui::RichText::new(format!("■ Solo qui: {}", c.diff.only_a.len())).color(Color32::from_rgb(60, 200, 90)));
                    ui.checkbox(&mut c.show_b, egui::RichText::new(format!("■ Solo in {}: {}", c.name, c.diff.only_b.len())).color(Color32::from_rgb(235, 70, 60)));
                    ui.label(format!("Uguali: {}", c.diff.common));
                    ui.checkbox(&mut c.show_clouds, "Nuvole");
                    ui.separator();
                    let n = c.diff.zones.len();
                    let at = c.cur.map(|i| format!("{}/{n}", i + 1)).unwrap_or_else(|| format!("{n}"));
                    if ui.add_enabled(n > 0, egui::Button::new("◀")).on_hover_text("Differenza precedente").clicked() {
                        cmd = Some("compareprev");
                    }
                    ui.label(at);
                    if ui.add_enabled(n > 0, egui::Button::new("▶")).on_hover_text("Differenza successiva").clicked() {
                        cmd = Some("comparenext");
                    }
                    ui.separator();
                    if ui.add_enabled(!c.diff.only_b.is_empty(), egui::Button::new("Importa")).on_hover_text("Copia qui gli oggetti che ci sono solo nell'altro disegno").clicked() {
                        cmd = Some("compareimport");
                    }
                    if ui.button("Esporta").on_hover_text("Salva un DXF con il confronto colorato").clicked() {
                        cmd = Some("compareexport");
                    }
                    if ui.button("✕ Chiudi").clicked() {
                        cmd = Some("compareexit");
                    }
                });
            });
        });
        if let Some(c) = cmd {
            self.run(c);
        }
    }

    /// I campi dei cartigli con numero e titolo del foglio del gruppo di fogli aperto.
    fn sync_sheet_fields(&mut self) {
        let infos = match (&self.sheetset, &self.file) {
            (Some(ss), Some(f)) => ss.infos_for(f, &self.eng.st.doc),
            _ => vec![],
        };
        if infos != self.eng.st.field_info.sheets {
            self.eng.st.field_info.sheets = infos;
            self.eng.st.fields_now = true;
            self.eng.sync_assoc();
        }
    }

    fn sheets_ui(&mut self, ctx: &egui::Context) {
        use crate::fogli::{PubAction, SetAction, SheetSet};
        if self.show_ssm {
            let mut open = true;
            let act = crate::fogli::manager(ctx, &mut open, &mut self.sheetset, &mut self.ss_sel, self.ss_dirty);
            self.show_ssm = open;
            let filt = |d: rfd::FileDialog| d.add_filter("Gruppo di fogli GB-CAD", &[crate::fogli::EXT]);
            let was_changed = matches!(act, Some(SetAction::Changed));
            match act {
                Some(SetAction::New) => {
                    if let Some(p) = filt(rfd::FileDialog::new()).set_title("Nuovo gruppo di fogli").set_file_name(format!("Gruppo di fogli.{}", crate::fogli::EXT)).save_file() {
                        let p = if p.extension().is_none() { p.with_extension(crate::fogli::EXT) } else { p };
                        let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        let mut ss = SheetSet { name, path: Some(p), ..Default::default() };
                        if let Some(f) = self.file.clone() {
                            ss.add_layouts(&f, &self.eng.st.doc);
                        }
                        match ss.save() {
                            Ok(()) => self.eng.st.msg(format!("Gruppo di fogli creato: {} fogli.", ss.sheets.len())),
                            Err(e) => self.eng.st.msg(format!("Impossibile salvare il gruppo di fogli: {e}")),
                        }
                        self.sheetset = Some(ss);
                        self.ss_dirty = false;
                    }
                }
                Some(SetAction::Open) => {
                    if let Some(p) = filt(rfd::FileDialog::new()).set_title("Apri gruppo di fogli").pick_file() {
                        match SheetSet::load(&p) {
                            Ok(ss) => {
                                self.eng.st.msg(format!("Gruppo di fogli «{}»: {} fogli.", ss.name, ss.sheets.len()));
                                self.sheetset = Some(ss);
                                self.ss_dirty = false;
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile aprire il gruppo di fogli: {e}")),
                        }
                    }
                }
                Some(SetAction::Save) => {
                    if let Some(ss) = &self.sheetset {
                        match ss.save() {
                            Ok(()) => self.ss_dirty = false,
                            Err(e) => self.eng.st.msg(format!("Impossibile salvare il gruppo di fogli: {e}")),
                        }
                    }
                }
                Some(SetAction::ImportFiles) => {
                    if let Some(files) = rfd::FileDialog::new().add_filter("Disegni", &["dwg", "DWG", "dxf", "DXF"]).set_title("Importa layout come fogli").pick_files() {
                        let mut n = 0;
                        for f in files {
                            match crate::xrefui::load_doc(&f) {
                                Ok(d) => n += self.sheetset.as_mut().map(|ss| ss.add_layouts(&f, &d)).unwrap_or(0),
                                Err(e) => self.eng.st.msg(format!("{}: {e}", f.display())),
                            }
                        }
                        self.eng.st.msg(format!("{n} fogli aggiunti."));
                        self.ss_dirty |= n > 0;
                    }
                }
                Some(SetAction::AddCurrent) => match self.file.clone() {
                    Some(f) => {
                        let n = self.sheetset.as_mut().map(|ss| ss.add_layouts(&f, &self.eng.st.doc)).unwrap_or(0);
                        self.eng.st.msg(format!("{n} fogli aggiunti."));
                        self.ss_dirty |= n > 0;
                    }
                    None => self.eng.st.msg("Salvare prima il disegno: il foglio ricorda il suo file."),
                },
                Some(SetAction::OpenSheet(f, l)) => {
                    if self.file.as_ref().is_some_and(|c| c == &f) {
                        if let Some(i) = self.eng.st.doc.layouts.iter().position(|x| x.name.eq_ignore_ascii_case(&l)) {
                            self.switch_space(Space::Layout(i));
                        }
                    } else {
                        self.open_after = Some(f);
                        self.open_layout = Some(l);
                        self.request(ctx, Pending::OpenFile);
                    }
                }
                Some(SetAction::Publish) => {
                    if let Some(ss) = &self.sheetset {
                        let items = ss.sheets.iter().map(|s| crate::fogli::PubItem { file: Some(s.file.clone()), layout: s.layout.clone(), name: format!("{} {}", s.number, s.title).trim().to_string(), on: true }).collect();
                        self.publish_dlg = Some(crate::fogli::PublishDlg::new(items, true));
                    }
                }
                Some(SetAction::Changed) => self.ss_dirty = true,
                None => {}
            }
            // il gruppo di fogli si salva da solo dopo le modifiche, come in AutoCAD
            if self.ss_dirty && !was_changed {
                if let Some(ss) = &self.sheetset {
                    if ss.save().is_ok() {
                        self.ss_dirty = false;
                    }
                }
            }
        }
        self.sync_sheet_fields();
        if self.publish_dlg.is_some() && self.plot_tables.is_none() {
            self.plot_tables = Some((crate::plotdlg::all_tables(), None));
        }
        let tables = self.plot_tables.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        if let Some(d) = &mut self.publish_dlg {
            match d.show(ctx, &tables, self.file.as_deref()) {
                Some(PubAction::AddFiles) => {
                    if let Some(files) = rfd::FileDialog::new().add_filter("Disegni", &["dwg", "DWG", "dxf", "DXF"]).set_title("Aggiungi fogli").pick_files() {
                        for f in files {
                            match crate::xrefui::load_doc(&f) {
                                Ok(doc) => d.items.extend(crate::fogli::items_of(Some(&f), &doc)),
                                Err(e) => self.eng.st.msg(format!("{}: {e}", f.display())),
                            }
                        }
                    }
                }
                Some(PubAction::Publish) => {
                    let base = self.file.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Fogli".into());
                    let base = if d.from_set { self.sheetset.as_ref().map(|s| s.name.clone()).unwrap_or(base) } else { base };
                    let dest = if d.single {
                        rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{base}.pdf")).set_title("Pubblica in PDF").save_file()
                    } else {
                        rfd::FileDialog::new().set_title("Cartella dei PDF").pick_folder()
                    };
                    if let Some(dest) = dest {
                        let opt = crate::fogli::PubOptions { single: d.single, pens: if d.table == 0 { None } else { tables.get(d.table - 1).cloned() }, monochrome: d.mono };
                        self.eng.st.field_info.plot_date = Some(gbcad_cmd::fields::now_secs());
                        self.eng.update_fields();
                        let (sheets, errs) = crate::fogli::publish(&d.items, &self.eng.st.doc, self.file.as_deref(), &self.eng.st.field_info, self.sheetset.as_ref(), &opt);
                        for e in errs {
                            self.eng.st.msg(format!("Pubblica: {e}"));
                        }
                        match crate::fogli::write(&sheets, &dest, d.single) {
                            Ok(files) => self.eng.st.msg(format!("Pubblicati {} fogli in {} PDF ({}).", sheets.len(), files.len(), dest.display())),
                            Err(e) => self.eng.st.msg(format!("Errore di pubblicazione: {e}")),
                        }
                        self.publish_dlg = None;
                    }
                }
                Some(PubAction::Cancel) => self.publish_dlg = None,
                None => {}
            }
        }
    }

    /// I riferimenti con il file trovato (per l'avviso delle modifiche).
    fn xref_files(&self) -> Vec<(String, PathBuf)> {
        self.eng.st.doc.blocks.values().filter(|b| !self.eng.st.xref_unloaded.contains(&b.name)).filter_map(|b| b.xref.as_ref().map(|p| (b.name.clone(), self.resolve(p)))).collect()
    }

    fn xref_ui(&mut self, ctx: &egui::Context) {
        if !self.eng.st.doc.blocks.is_empty() {
            let list = self.xref_files();
            if !list.is_empty() {
                self.xwatch.tick(&list);
            }
        }
        if crate::xrefui::bubble(ctx, &mut self.xwatch) {
            let ch = std::mem::take(&mut self.xwatch.changed);
            for n in ch {
                self.reload_xrefs_only(Some(&n));
            }
        }
        if !self.show_xrefs {
            return;
        }
        let rows = {
            let me = &*self;
            crate::xrefui::rows(&me.eng, &me.xwatch, &|p| me.resolve(p))
        };
        let mut open = true;
        let act = crate::xrefui::palette(ctx, &mut open, &mut self.xref_sel, &rows, self.file.as_deref());
        self.show_xrefs = open;
        use crate::xrefui::Act;
        match act {
            Some(Act::AttachDwg) => self.eng.st.file_request = Some(gbcad_cmd::FileRequest::XrefAttach),
            Some(Act::AttachImage) => self.run("imageattach"),
            Some(Act::AttachPdf) => self.run("pdfattach"),
            Some(Act::ReloadAll) => {
                self.eng.st.xref_unloaded.clear();
                self.reload_xrefs_only(None);
                self.xwatch.changed.clear();
            }
            Some(Act::Reload(n)) => self.reload_xrefs_only(Some(&n)),
            Some(Act::Unload(n)) => {
                self.run("xref");
                self.eng.submit("C");
                self.eng.submit(&n);
            }
            Some(Act::Detach(n)) => {
                self.run("xref");
                self.eng.submit("S");
                self.eng.submit(&n);
            }
            Some(Act::Bind(n)) => {
                self.run("xref");
                self.eng.submit("U");
                self.eng.submit(&n);
            }
            Some(Act::Open(p)) => {
                self.open_after = Some(p);
                self.request(ctx, Pending::OpenFile);
            }
            Some(Act::Repath(n)) => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Disegni", &["dwg", "DWG", "dxf", "DXF"]).set_title("Nuovo percorso del riferimento").pick_file() {
                    self.eng.st.checkpoint("Percorso riferimento");
                    self.eng.st.doc.repath_xref(&n, &path.to_string_lossy());
                    self.reload_xrefs_only(Some(&n));
                }
            }
            None => {}
        }
    }

    /// Texture di un'immagine collegata (caricata una volta; None se il file manca).
    fn image_texture(&mut self, ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.images.get(path) {
            return t.clone();
        }
        let real = self.resolve(path);
        // un PDF sottoposto: le sue linee (SVG accanto all'immagine) servono allo snap
        let svg = real.with_extension("svg");
        if svg.is_file() && gbcad_core::underlay::get(path).is_none() {
            crate::pdfunder::load_vectors(&svg, Some(path));
        }
        let tex = image::open(&real).ok().map(|img| {
            // le immagini molto grandi si riducono per la memoria video
            let img = if img.width().max(img.height()) > 4096 { img.thumbnail(4096, 4096) } else { img };
            let rgba = img.to_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
            ctx.load_texture(path, ci, egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR })
        });
        if tex.is_none() {
            self.eng.st.msg(format!("Immagine non trovata: {path}"));
        }
        self.images.insert(path.to_string(), tex.clone());
        tex
    }

    fn save_to(&mut self, path: PathBuf) {
        let ver = self.file_dwg.unwrap_or(self.save_dwg);
        self.save_to_ver(path, ver);
    }

    fn save_to_ver(&mut self, path: PathBuf, ver: crate::dwg::DwgVer) {
        let path = if path.extension().is_none() { path.with_extension("dxf") } else { path };
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // campi: DataSalvataggio e NomeFile prendono i valori nuovi prima di scrivere
        self.eng.st.file_name = Some(path.to_string_lossy().to_string());
        self.eng.st.field_info.save_date = Some(gbcad_cmd::fields::now_secs());
        self.eng.update_fields();
        let r12 = self.save_r12;
        let s = if r12 { gbcad_dxf::write_dxf_r12(&self.eng.st.doc) } else { gbcad_dxf::write_dxf_2000(&self.eng.st.doc) };
        // il DWG si scrive dal DXF 2000 anche se per il DXF è scelto R12
        let s = if ext == "dwg" && r12 { gbcad_dxf::write_dxf_2000(&self.eng.st.doc) } else { s };
        if self.prefs.isavebak {
            crate::recover::backup(&path);
        }
        let res = if ext == "dwg" { crate::dwg::dxf_to_dwg(&s, &path, ver).map_err(std::io::Error::other) } else { std::fs::write(&path, s) };
        let dwg_fmt = format!("DWG {}", ver.year());
        let fmt = if ext == "dwg" { dwg_fmt.as_str() } else if r12 { "DXF R12" } else { "DXF 2000" };
        match res {
            Ok(_) => {
                self.eng.st.msg(format!("Salvato {} ({fmt}).", path.display()));
                self.eng.st.modified = false;
                self.file = Some(path);
            }
            Err(e) => self.eng.st.msg(format!("Errore di scrittura: {e}")),
        }
    }

    fn save(&mut self, force_ask: bool) -> bool {
        if !(force_ask || self.file.is_none()) {
            let p = self.file.clone().unwrap();
            self.save_to(p);
            return true;
        }
        // come AutoCAD: una sola finestra, con il nome e il «Tipo file» (versione DWG o DXF)
        use crate::savedlg::{self, SaveType};
        let def_ver = self.file_dwg.unwrap_or(self.save_dwg);
        let is_dxf = self.file.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")));
        let def = if is_dxf { SaveType::Dxf } else { SaveType::Dwg(def_ver) };
        let name = self.file.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1".into());
        let Some((path, chosen)) = savedlg::ask("Salva disegno con nome", &name, def) else { return false };
        match savedlg::resolve(&path, chosen, def_ver) {
            SaveType::Dwg(v) => {
                let path = if path.extension().is_none() { path.with_extension("dwg") } else { path };
                if !v.writable() {
                    self.eng.st.msg(format!("Per salvare in DWG {} serve GB-CAD con LibreDWG integrata o ODA File Converter.", v.year()));
                    return false;
                }
                self.file_dwg = Some(v);
                self.save_to_ver(path, v);
            }
            SaveType::Dxf => self.save_to(path),
        }
        true
    }

    fn do_pending(&mut self, ctx: &egui::Context, p: Pending) {
        match p {
            Pending::New => {
                let mut d = Document::new();
                d.layouts[0].entities.clear();
                gbcad_dxf_default_viewport(&mut d);
                self.eng.set_document(d);
                self.file = None;
                self.file_dwg = None;
                self.views.clear();
                self.eng.st.msg("Nuovo disegno.");
            }
            Pending::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Disegni", &["dxf", "DXF", "dwg", "DWG"]).pick_file() {
                    self.load(path);
                }
            }
            Pending::OpenFile => {
                if let Some(p) = self.open_after.take() {
                    self.load(p);
                    if let Some(l) = self.open_layout.take() {
                        if let Some(i) = self.eng.st.doc.layouts.iter().position(|x| x.name.eq_ignore_ascii_case(&l)) {
                            self.switch_space(Space::Layout(i));
                        }
                    }
                }
            }
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn request(&mut self, ctx: &egui::Context, p: Pending) {
        if self.eng.st.modified {
            self.confirm = Some(p);
        } else {
            self.do_pending(ctx, p);
        }
    }

    fn handle_requests(&mut self, ctx: &egui::Context) {
        self.eng.st.file_name = self.file.as_ref().map(|f| f.to_string_lossy().to_string());
        self.eng.st.active_vp = self.mspace.map(|(_, id)| id);
        if let Some(r) = self.eng.st.file_request.take() {
            match r {
                FileRequest::New => self.request(ctx, Pending::New),
                FileRequest::Open => self.request(ctx, Pending::Open),
                FileRequest::Save => {
                    self.save(false);
                }
                FileRequest::SaveAs => {
                    self.save(true);
                }
                FileRequest::Quit => self.request(ctx, Pending::Quit),
                FileRequest::Plot(f) => {
                    let mut d = crate::plotdlg::PlotDlg::new(f, self.space());
                    // la tabella scelta l'ultima volta, e quelle caricate, restano per la stampa successiva
                    if let Some((tables, sel)) = &self.plot_tables {
                        d.tables = tables.clone();
                        d.table = *sel;
                    }
                    if self.space() == Space::Model && self.canvas.is_positive() {
                        let v = self.view();
                        let (a, b) = (v.to_world(self.canvas, self.canvas.left_top()), v.to_world(self.canvas, self.canvas.right_bottom()));
                        d.display = Some(BBox::from_pts(a, b));
                    }
                    self.plot_dlg = Some(d);
                }
                FileRequest::AppLoad => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("AutoLISP", &["lsp", "LSP"]).add_filter("Tutti i file", &["*"]).set_title("Carica applicazioni").pick_file() {
                        self.load_lisp(&path);
                    }
                }
                FileRequest::VbaLoad => crate::vbaui::pick_and_load(&mut self.eng),
                FileRequest::ImageAttach => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Immagini", &["png", "jpg", "jpeg", "bmp", "PNG", "JPG", "JPEG", "BMP"]).add_filter("Tutti i file", &["*"]).set_title("Seleziona file immagine").pick_file() {
                        match image::image_dimensions(&path) {
                            Ok((w, h)) => self.eng.attach_image(&path.to_string_lossy(), w, h),
                            Err(e) => self.eng.st.msg(format!("Immagine non leggibile: {e}")),
                        }
                    }
                }
                FileRequest::XrefAttach => {
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("Disegno (DWG, DXF)", &["dwg", "DWG", "dxf", "DXF"]).set_title("Seleziona file di riferimento")) {
                        match crate::xrefui::load_doc(&path) {
                            Ok(x) => self.eng.attach_xref(&path.to_string_lossy(), &x),
                            Err(e) => self.eng.st.msg(format!("Impossibile caricare il riferimento: {e}")),
                        }
                    }
                }
                FileRequest::XrefReload => self.reload_xrefs(),
                FileRequest::CompareOpen => {
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("Disegno (DWG, DXF)", &["dwg", "DWG", "dxf", "DXF"]).set_title("Confronta con il disegno")) {
                        match crate::xrefui::load_doc(&path) {
                            Ok(d) => {
                                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                if self.eng.st.doc.space != Space::Model {
                                    self.switch_space(Space::Model);
                                }
                                self.eng.start_compare(&name, d);
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile aprire il disegno da confrontare: {e}")),
                        }
                    }
                }
                FileRequest::Revert => match &self.file {
                    None => self.eng.st.msg("Il disegno non è mai stato salvato: non c'è una versione a cui tornare."),
                    Some(_) if !self.eng.st.modified => self.eng.st.msg("Nessuna modifica dall'ultimo salvataggio."),
                    Some(_) => self.revert_ask = true,
                },
                FileRequest::XrefPick => {
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("Disegno DXF", &["dxf", "DXF"]).set_title("Seleziona il disegno da collegare")) {
                        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| gbcad_dxf::read_dxf_bytes(&b).map_err(|e| e.to_string())) {
                            Ok((x, _)) => gbcad_cmd::express::block_to_xref(&mut self.eng.st, &path.to_string_lossy(), &x),
                            Err(e) => self.eng.st.msg(format!("Impossibile caricare il riferimento: {e}")),
                        }
                    } else {
                        self.eng.st.text_target = None;
                    }
                }
                FileRequest::ExportText => {
                    let bin = self.eng.st.export_bin.take();
                    if let Some((name, text)) = bin.or_else(|| self.eng.st.export_text.take().map(|(n, t)| (n, t.into_bytes()))) {
                        let ext = std::path::Path::new(&name).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "txt".into());
                        if let Some(path) = rfd::FileDialog::new().set_file_name(&name).add_filter(ext.to_uppercase(), &[ext.as_str()]).set_title("Salva").save_file() {
                            match std::fs::write(&path, &text) {
                                Ok(_) => self.eng.st.msg(format!("Salvato {}", path.display())),
                                Err(e) => self.eng.st.msg(format!("Impossibile salvare: {e}")),
                            }
                        }
                    }
                }
                FileRequest::StlImport => {
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("STL", &["stl", "STL"]).set_title("Importa STL")) {
                        match std::fs::read(&path) {
                            Ok(b) => {
                                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                gbcad_cmd::solid3d::stl_import(&mut self.eng.st, &b, &name);
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
                        }
                    }
                }
                FileRequest::DimImport => {
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("Stili di quota", &["dim", "DIM"]).set_title("Importa stili di quota")) {
                        match std::fs::read(&path) {
                            Ok(b) => {
                                gbcad_cmd::files::dim_import(&mut self.eng.st, &b, &path.to_string_lossy());
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
                        }
                    }
                }
                FileRequest::PdfAttach | FileRequest::PdfImport => {
                    let import = matches!(r, FileRequest::PdfImport);
                    if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("PDF", &["pdf", "PDF"]).set_title("Seleziona il file PDF")) {
                        match crate::pdfunder::PdfDlg::open(path) {
                            Ok(d) => self.pdf_dlg = Some(crate::pdfunder::PdfDlg { import, ..d }),
                            Err(e) => self.eng.st.alert = Some(format!("PDF non {}: {e}", if import { "importato" } else { "inserito" })),
                        }
                    }
                }
                FileRequest::TextFile => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Testo (txt, csv)", &["txt", "csv", "TXT", "CSV"]).add_filter("Tutti i file", &["*"]).set_title("Seleziona file").pick_file() {
                        match std::fs::read(&path) {
                            Ok(b) => {
                                let text = String::from_utf8_lossy(&b).into_owned();
                                gbcad_cmd::terrain::text_file_done(&mut self.eng.st, &text);
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
                        }
                    } else {
                        self.eng.st.text_target = None;
                    }
                }
                FileRequest::ImportPoints => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Punti (txt, csv, xyz)", &["txt", "csv", "xyz", "pnt", "TXT", "CSV", "XYZ"]).add_filter("Tutti i file", &["*"]).set_title("Importa punti").pick_file() {
                        match std::fs::read(&path) {
                            Ok(b) => {
                                let text = String::from_utf8_lossy(&b).into_owned();
                                self.eng.import_points(&text);
                            }
                            Err(e) => self.eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
                        }
                    }
                }
            }
        }
        if let Some(v) = self.eng.st.view_request.take() {
            match v {
                ViewRequest::Extents => self.zoom_extents(),
                ViewRequest::Previous => {
                    if let Some((s, v)) = self.view_prev.pop() {
                        self.views.insert(s, v);
                    }
                }
                ViewRequest::Window(bb) => {
                    self.push_view();
                    let mut v = self.view();
                    v.fit(&bb, self.canvas);
                    self.set_view(v);
                }
                ViewRequest::Factor(f) => {
                    self.push_view();
                    let mut v = self.view();
                    v.s *= f;
                    self.set_view(v);
                }
                ViewRequest::Center(c, s) => self.set_view(View { c, s }),
            }
        }
        if let Some(sp) = self.eng.st.space_request.take() {
            self.switch_space(sp);
        }
        if let Some(p) = self.eng.st.panel_request.take() {
            match p {
                "cleanscreen" => self.clean = !self.clean,
                "aliasedit" => self.alias_edit = Some((self.eng.st.user_aliases.clone(), String::new(), String::new(), String::new())),
                "qatcust" => self.show_qat = true,
                "hatchpatterns" => self.show_patterns = Some(String::new()),
                "spell" => {
                    if !gbcad_core::spell::has_dicts() {
                        crate::settings::load_saved_dicts();
                    }
                    let sel = std::mem::take(&mut self.eng.st.sel);
                    self.spell = Some(SpellUi { wh: if sel.is_empty() { Where::All } else { Where::Selected }, sel, ..Default::default() });
                }
                "ws_ribbon" => self.bars.set_workspace(crate::toolbars::Workspace::Ribbon, &mut self.eng),
                "ws_classic" => self.bars.set_workspace(crate::toolbars::Workspace::Classic, &mut self.eng),
                "toolbar" => self.bars.open_editor(0),
                "ribbon" => {
                    self.bars.ws = crate::toolbars::Workspace::Ribbon;
                    self.bars.ribbon_closed = false;
                    self.bars.save(&mut self.eng);
                }
                "ribbonclose" => {
                    self.bars.ribbon_closed = true;
                    self.bars.save(&mut self.eng);
                }
                "menubar_on" | "menubar_off" => {
                    self.bars.menubar = p == "menubar_on";
                    self.bars.save(&mut self.eng);
                }
                "layers" => self.show_layers = true,
                "props" => self.show_props = true,
                "mspace" => {
                    if let Space::Layout(li) = self.space() {
                        if self.mspace.is_none() {
                            match self.eng.st.doc.layouts[li].entities.iter().find(|e| matches!(e.geom, Geom::Viewport { on: true, .. })).map(|e| e.id) {
                                Some(id) => self.enter_mspace(li, id),
                                None => self.eng.st.msg("Nessuna finestra attiva in questo layout."),
                            }
                        }
                    } else {
                        self.eng.st.msg("** Comando non consentito nella scheda Modello **");
                    }
                }
                "pspace" => self.exit_mspace(),
                "dimstyle" => self.show_dimstyle = true,
                "bmanager" => self.blk_mgr.open = true,
                "blib" => self.blk_lib.open = true,
                "textstyle" => self.show_textstyle = true,
                "lisp" => self.show_lisp = true,
                "orbit" => {
                    let keep = self.orbit.map(|o| (o.shaded, o.persp, o.zscale));
                    let mut o = crate::view3d::Orbit::fit(&self.eng.st.doc);
                    if let Some((sh, pe, zs)) = keep {
                        (o.shaded, o.persp, o.zscale) = (sh, pe, zs);
                    }
                    self.orbit = Some(o);
                    self.eng.st.msg("Trascinare per ruotare la vista. Esc o PIANTA per tornare alla pianta.");
                }
                "plan" => self.orbit = None,
                "express" => {
                    self.tab = crate::ribbon::Tab::Express;
                    self.bars.ribbon_closed = false;
                }
                "vpmax" => {
                    if let Some(bb) = self.eng.st.vpmax_box.take() {
                        let back = self.space();
                        self.switch_space(Space::Model);
                        self.vpmax_back = Some(back);
                        self.fit_pending = false;
                        self.push_view();
                        let mut v = self.view();
                        v.fit(&bb, self.canvas);
                        self.set_view(v);
                    }
                }
                "barsout" | "ribbout" | "propsout" | "layersout" | "cmdout" | "cmdfloat" | "commandline" | "commandlinehide" | "twomonitors" => self.screens_request(p),
                "topbar" => self.hide_qat = !self.hide_qat,
                "doclinks" => self.show_links = true,
                "theme" => {
                    self.prefs.light = !self.prefs.light;
                    self.apply_prefs(ctx);
                    let _ = self.prefs.save(&self.eng.st.modes);
                    self.eng.st.msg(if self.prefs.light { "Tema chiaro." } else { "Tema scuro." });
                }
                "pagesetup" => match self.eng.st.doc.space {
                    Space::Layout(i) => self.page_setup = Some(crate::plotdlg::PageSetup::new(&self.eng.st.doc, i)),
                    Space::Model => self.eng.st.msg("IMPOSTAPAGINA: passare a un layout per sceglierne il foglio."),
                },
                "field" => {
                    // dopo «Seleziona oggetto» la finestra torna con l'oggetto scelto
                    if self.field_picking {
                        self.field_picking = false;
                        let id = self.eng.st.sel.first().copied();
                        self.eng.st.sel.clear();
                        let d = self.field_dlg.get_or_insert_with(Default::default);
                        if id.is_some() {
                            d.obj = id;
                        }
                    } else {
                        self.field_dlg = Some(Default::default());
                    }
                }
                "dataextraction" => {
                    if self.dx_picking {
                        self.dx_picking = false;
                        let ids = std::mem::take(&mut self.eng.st.sel);
                        match &mut self.dx_dlg {
                            Some(d) if !ids.is_empty() => {
                                d.ids = ids;
                                d.refresh(&self.eng);
                            }
                            Some(_) => {}
                            None => self.dx_dlg = Some(crate::fieldsui::DxDlg::new(&self.eng, ids)),
                        }
                    } else {
                        let ids = std::mem::take(&mut self.eng.st.sel);
                        self.dx_dlg = Some(crate::fieldsui::DxDlg::new(&self.eng, ids));
                    }
                }
                "xrefs" => self.show_xrefs = true,
                "sheetset" => self.show_ssm = true,
                "publish" => {
                    let items = crate::fogli::items_of(self.file.as_deref(), &self.eng.st.doc);
                    self.publish_dlg = Some(crate::fogli::PublishDlg::new(items, false));
                }
                "dwgprops" => self.props_dlg = Some(crate::fieldsui::PropsDlg::new(&self.eng)),
                "recover" => {
                    self.recover_list = crate::recover::orphans();
                    self.show_recover = true;
                }
                "manual" => open_doc(&mut self.eng, "GB-CAD-manuale.html", Some("https://github.com/gbucciante/gbcad-rust#readme")),
                "video" => open_doc(&mut self.eng, "GB-CAD-video.mp4", None),
                "fileforget" => {
                    self.file = None;
                    self.eng.st.msg("Disegno scollegato dal file: «Salva» chiederà dove metterlo.");
                }
                "odaponte" => self.oda_convert(),
                "vpmin" => match self.vpmax_back.take() {
                    Some(sp) => self.switch_space(sp),
                    None => self.eng.st.msg("Nessuna finestra ingrandita con VPMAX."),
                },
                "vs_shade" | "vs_wire" => {
                    let o = self.orbit.get_or_insert_with(|| crate::view3d::Orbit::fit(&self.eng.st.doc));
                    o.shaded = p == "vs_shade";
                }
                "persp" => {
                    if let Some(o) = &mut self.orbit {
                        o.persp = !o.persp;
                    }
                }
                "osnap" => self.show_osnap = true,
                "options" => self.open_options(),
                "help" => self.show_help = true,
                p => {
                    self.vba.panel(p, &mut self.eng);
                }
            }
        }
    }

    /// Il menu a discesa delle maniglie degli stati di visibilità e delle tabelle di consultazione.
    fn dyn_menu_ui(&mut self, ctx: &egui::Context) {
        let Some((id, gi, pos, prop, opts, cur)) = self.dyn_menu.clone() else { return };
        let mut chosen: Option<String> = None;
        let mut close = false;
        let r = egui::Area::new(egui::Id::new("dyn_grip_menu")).order(egui::Order::Foreground).fixed_pos(pos + egui::vec2(8.0, 8.0)).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(150.0);
                ui.label(egui::RichText::new(&prop).small().color(Color32::from_gray(170)));
                ui.separator();
                for o in &opts {
                    let mark = if *o == cur { "● " } else { "    " };
                    if ui.add(egui::Button::new(format!("{mark}{o}")).frame(false)).clicked() {
                        chosen = Some(o.clone());
                    }
                }
            });
        });
        if ctx.cumulative_pass_nr() > self.dyn_menu_frame && r.response.clicked_elsewhere() {
            close = true;
        }
        if let Some(c) = chosen {
            if let Some(e) = self.eng.st.doc.get(id).cloned() {
                self.eng.st.checkpoint("Proprietà dinamiche");
                let ng = self.eng.st.doc.dyn_grip_choose(&e.geom, gi, &c);
                if let Some(x) = self.eng.st.doc.get_mut(id) {
                    x.geom = ng;
                }
                self.eng.st.doc.touch();
                self.eng.st.modified = true;
                self.eng.st.msg(format!("{prop}: {c}"));
            }
            close = true;
        }
        if close {
            self.dyn_menu = None;
        }
    }

    pub fn run(&mut self, cmd: &str) {
        self.grip = None;
        self.eng.run(cmd);
    }

    /* ---------------- tastiera ---------------- */

    /// Invio, barra spaziatrice, Esc, frecce e Tab della riga di comando (in qualunque finestra sia).
    fn cmd_keys(&mut self, ctx: &egui::Context) {
        let cmd_id = egui::Id::new(CMD_ID);
        let focus = ctx.memory(|m| m.focused());
        let ours = focus.is_none() || focus == Some(cmd_id);
        let want = self.eng.want();
        // un'espressione LISP aperta: la barra spaziatrice scrive uno spazio, come in AutoCAD
        let lisp_open = lisp_unbalanced(&self.cmd_input);
        let (mut enter, mut esc, mut up, mut down, mut tab) = (false, false, false, false, false);
        ctx.input_mut(|i| {
            if ours {
                enter = i.consume_key(Modifiers::NONE, Key::Enter);
                if want != Want::Text && !lisp_open && i.consume_key(Modifiers::NONE, Key::Space) {
                    enter = true;
                    i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == " "));
                }
                up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
                down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
                tab = i.consume_key(Modifiers::NONE, Key::Tab);
            }
            esc = i.consume_key(Modifiers::NONE, Key::Escape);
        });
        if esc && self.orbit.is_some() && self.eng.is_idle() {
            self.orbit = None;
            self.eng.st.msg("Vista in pianta.");
        }
        if esc {
            // Esc chiude l'anteprima di stampa (la finestra Stampa resta)
            if let Some(d) = self.plot_dlg.as_mut().filter(|d| d.preview.is_some()) {
                d.preview = None;
                return;
            }
            self.grip = None;
            self.dyn_menu = None;
            self.box_start = None;
            self.cmd_input.clear();
            self.eng.cancel();
        }
        if enter {
            let t = std::mem::take(&mut self.cmd_input);
            if !t.trim().is_empty() && self.eng.is_idle() {
                self.cmd_hist.push(t.trim().to_string());
            }
            self.hist_idx = None;
            self.grip = None;
            self.eng.submit(&t);
        }
        if up && !self.cmd_hist.is_empty() {
            let i = self.hist_idx.map(|i| i.saturating_sub(1)).unwrap_or(self.cmd_hist.len() - 1);
            self.hist_idx = Some(i);
            self.cmd_input = self.cmd_hist[i].clone();
        }
        if down {
            if let Some(i) = self.hist_idx {
                if i + 1 < self.cmd_hist.len() {
                    self.hist_idx = Some(i + 1);
                    self.cmd_input = self.cmd_hist[i + 1].clone();
                } else {
                    self.hist_idx = None;
                    self.cmd_input.clear();
                }
            }
        }
        if tab && self.eng.is_idle() {
            if let Some(first) = completions(&self.cmd_input).first() {
                self.cmd_input = first.to_string();
            }
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        // riga di comando nascosta o su un altro monitor: si scrive lo stesso dalla finestra del disegno
        if self.scr.cmd_hidden || self.scr.cmd == Place::Outside {
            let focus = ctx.memory(|m| m.focused());
            if focus.is_none() || focus == Some(egui::Id::new(CMD_ID)) {
                let want_text = self.eng.want() == Want::Text || lisp_unbalanced(&self.cmd_input);
                ctx.input_mut(|i| {
                    for e in &i.events {
                        match e {
                            egui::Event::Text(t) if t != " " || want_text => self.cmd_input.push_str(t),
                            egui::Event::Key { key: Key::Backspace, pressed: true, .. } => {
                                self.cmd_input.pop();
                            }
                            _ => {}
                        }
                    }
                });
            }
        }
        self.cmd_keys(ctx);
        let focus = ctx.memory(|m| m.focused());
        let ours = focus.is_none() || focus == Some(egui::Id::new(CMD_ID));
        if let Some(c) = crate::vbaui::shortcuts(ctx) {
            self.run(c);
        }
        let (f2, f3, f7, f8, f9, f10, undo, redo, save, open, new, del, all) = ctx.input(|i| {
            let c = i.modifiers.command;
            (
                i.key_pressed(Key::F2),
                i.key_pressed(Key::F3),
                i.key_pressed(Key::F7),
                i.key_pressed(Key::F8),
                i.key_pressed(Key::F9),
                i.key_pressed(Key::F10),
                c && i.key_pressed(Key::Z),
                c && i.key_pressed(Key::Y),
                c && i.key_pressed(Key::S),
                c && i.key_pressed(Key::O),
                c && i.key_pressed(Key::N),
                ours && i.key_pressed(Key::Delete),
                c && i.key_pressed(Key::A),
            )
        });
        let m = &mut self.eng.st.modes;
        if f3 {
            m.osnap = !m.osnap;
        }
        if f7 {
            m.grid = !m.grid;
        }
        if f8 {
            m.ortho = !m.ortho;
            if m.ortho {
                m.polar = false;
            }
        }
        if f9 {
            m.snap = !m.snap;
        }
        if f10 {
            m.polar = !m.polar;
            if m.polar {
                m.ortho = false;
            }
        }
        if f2 {
            self.show_help = !self.show_help;
        }
        if ctx.input(|i| i.key_pressed(Key::F12)) {
            self.eng.st.modes.dyn_input = !self.eng.st.modes.dyn_input;
            self.eng.st.msg(if self.eng.st.modes.dyn_input { "<Input dinamico attivato>" } else { "<Input dinamico disattivato>" });
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num0)) {
            self.clean = !self.clean;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num1)) {
            self.show_props = !self.show_props;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num9)) {
            self.screens_request("commandline_toggle");
        }
        if undo {
            self.eng.undo();
        }
        if redo {
            self.eng.redo();
        }
        if save {
            self.save(false);
        }
        if open {
            self.request(ctx, Pending::Open);
        }
        if new {
            self.request(ctx, Pending::New);
        }
        if del {
            self.eng.delete_selection();
        }
        if all && ours && self.cmd_input.is_empty() {
            let ids: Vec<EntityId> = self.eng.st.doc.ents().iter().filter(|e| self.eng.st.doc.is_visible(e)).map(|e| e.id).collect();
            self.eng.add_to_selection(&ids);
        }
    }

    /* ---------------- menu e barre ---------------- */

    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                let mut go: Option<&str> = None;
                // pulsante dell'applicazione e barra di accesso rapido
                // il logo di GB-CAD (come il pulsante dell'applicazione di AutoCAD) e la versione in piccolo
                let logo = self.logo.get_or_insert_with(|| {
                    let img = image::load_from_memory(LOGO_PNG).map(|i| i.to_rgba8()).unwrap_or_default();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    ui.ctx().load_texture("gbcad_logo", ci, egui::TextureOptions::LINEAR)
                });
                let h = 18.0;
                let sz = logo.size_vec2();
                let w = h * sz.x / sz.y.max(1.0);
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w + 8.0, 22.0), Sense::click());
                // sul tema scuro il logo viola sta su un fondo chiaro, così si legge
                let fill = if !self.prefs.light { if resp.hovered() { Color32::from_gray(255) } else { Color32::from_gray(236) } } else if resp.hovered() { Color32::from_black_alpha(20) } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(r, 3.0, fill);
                ui.painter().image(logo.id(), Rect::from_center_size(r.center(), egui::vec2(w, h)), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                if resp.on_hover_text(format!("GB-CAD {VERSION}")).clicked() {
                    go = Some("open");
                }
                ui.add_space(-4.0);
                ui.label(egui::RichText::new(format!("v{VERSION}")).size(9.0).color(crate::ribbon::weak_text()));
                for id in if self.hide_qat { vec![] } else { self.qat.clone() } {
                    let tip = match id.as_str() {
                        "new" => "Nuovo (Ctrl+N)".to_string(),
                        "open" => "Apri (Ctrl+O)".to_string(),
                        "save" => "Salva (Ctrl+S)".to_string(),
                        "undo" => "Annulla (Ctrl+Z)".to_string(),
                        "redo" => "Ripristina (Ctrl+Y)".to_string(),
                        c => crate::settings::QAT_CHOICES.iter().find(|q| q.0 == c).map(|q| q.1.to_string()).unwrap_or_else(|| {
                            let d = gbcad_cmd::alias::description(gbcad_cmd::alias::lookup(c).unwrap_or(c));
                            if d.is_empty() { c.to_uppercase() } else { format!("{d} ({})", c.to_uppercase()) }
                        }),
                    };
                    if crate::ribbon::tool(ui, &id, &tip) {
                        // i nomi della barra sono 'static solo se sono comandi noti: gli altri passano dalla riga di comando
                        match gbcad_cmd::alias::lookup(&id).or(["new", "open", "save", "saveas", "plot", "undo", "redo", "props", "zoomext"].into_iter().find(|x| *x == id)) {
                            Some(c) => go = Some(c),
                            None => self.run(&id),
                        }
                    }
                }
                // freccia a tendina in fondo alla barra, come in AutoCAD
                let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 22.0), Sense::click());
                let c = if resp.hovered() { Color32::WHITE } else { Color32::from_gray(190) };
                let m = r.center();
                ui.painter().line_segment([egui::pos2(r.left() + 3.0, r.top() + 6.0), egui::pos2(r.right() - 3.0, r.top() + 6.0)], Stroke::new(1.0_f32, c));
                ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(m.x - 4.0, m.y - 1.0), egui::pos2(m.x + 4.0, m.y - 1.0), egui::pos2(m.x, m.y + 4.0)], c, Stroke::NONE));
                if resp.on_hover_text("Personalizza la barra di accesso rapido").clicked() {
                    self.show_qat = !self.show_qat;
                }
                ui.separator();
                if self.bars.menubar {
                ui.menu_button("File", |ui| {
                    for (l, c) in [("Nuovo   Ctrl+N", "new"), ("Apri…   Ctrl+O", "open"), ("Salva   Ctrl+S", "save"), ("Salva con nome…", "saveas")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    ui.label("Formato di salvataggio DXF:");
                    ui.radio_value(&mut self.save_r12, false, "AutoCAD 2000 (consigliato)");
                    ui.radio_value(&mut self.save_r12, true, "R12 (massima compatibilità)");
                    ui.separator();
                    ui.label("Formato di salvataggio DWG:");
                    let before = self.save_dwg;
                    for v in crate::dwg::DwgVer::ALL.into_iter().rev() {
                        ui.add_enabled_ui(v.writable(), |ui| ui.radio_value(&mut self.save_dwg, v, v.label())).response.on_disabled_hover_text("Serve GB-CAD con LibreDWG integrata o ODA File Converter (variabile GBCAD_ODA)");
                    }
                    if self.save_dwg != before {
                        crate::settings::save_dwg_version(self.save_dwg);
                    }
                    ui.separator();
                    if ui.button("Esci").clicked() {
                        go = Some("quit");
                        ui.close_menu();
                    }
                });
                ui.menu_button("Edita", |ui| {
                    for (l, c) in [("Annulla   Ctrl+Z", "undo"), ("Ripristina   Ctrl+Y", "redo"), ("Cancella   Canc", "erase")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Visualizza", |ui| {
                    for (l, c) in [("Zoom estensione", "zoomext"), ("Zoom finestra", "zoom"), ("Rigenera", "regen")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                    ui.menu_button("Finestre", |ui| {
                        for (l, c) in VP_CONFIGS {
                            if ui.button(l).clicked() {
                                go = Some(c);
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                    ui.checkbox(&mut self.show_layers, "Pannello Livelli");
                    ui.checkbox(&mut self.show_props, "Pannello Proprietà");
                });
                ui.menu_button("Inserisci", |ui| {
                    for (l, c) in [("Blocco…", "insert"), ("Finestra di layout", "mview")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Formato", |ui| {
                    for (l, c) in [("Livelli…", "layer"), ("Colore", "color"), ("Tipo di linea", "linetype"), ("Scala tipo di linea", "ltscale"), ("Spessore di linea", "lweight")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Strumenti", |ui| {
                    // come in AutoCAD: Carica applicazione… e il sottomenu AutoLISP in cima al menu Strumenti
                    if ui.button("Carica applicazione… (APPLOAD)").clicked() {
                        go = Some("appload");
                        ui.close_menu();
                    }
                    ui.menu_button("AutoLISP", |ui| {
                        if ui.button("Carica applicazione…").on_hover_text("Sceglie un file .lsp e lo carica nel disegno (APPLOAD)").clicked() {
                            go = Some("appload");
                            ui.close_menu();
                        }
                        if ui.button("Editor Visual LISP (VLIDE)").on_hover_text("Console ed editor AutoLISP: si scrive o si apre un programma e lo si carica").clicked() {
                            go = Some("vlide");
                            ui.close_menu();
                        }
                        let recent = crate::settings::recent_lisp();
                        if !recent.is_empty() {
                            ui.separator();
                            ui.label(egui::RichText::new("Caricati di recente").small().weak());
                            for p in recent {
                                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                if ui.button(&name).on_hover_text(p.display().to_string()).clicked() {
                                    self.load_lisp(&p);
                                    ui.close_menu();
                                }
                            }
                        }
                    });
                    // sotto AutoLISP, come in AutoCAD: Strumenti > Macro
                    ui.menu_button("Macro", |ui| crate::vbaui::menu(ui, &mut go));
                    ui.separator();
                    ui.menu_button("Palette", |ui| {
                        ui.checkbox(&mut self.show_props, "Proprietà (Ctrl+1)");
                        ui.checkbox(&mut self.show_layers, "Gestione proprietà layer");
                    });
                    if ui.checkbox(&mut !self.scr.cmd_hidden.clone(), "Riga di comando (Ctrl+9)").clicked() {
                        go = Some(if self.scr.cmd_hidden { "commandline" } else { "commandlinehide" });
                        ui.close_menu();
                    }
                    ui.menu_button("Due monitor", |ui| {
                        ui.label(egui::RichText::new("In una finestra separata, da trascinare sull'altro monitor:").small().weak());
                        for (l, c, on) in [
                            ("Barra multifunzione", "ribbout", self.scr.ribbon_out),
                            ("Barre degli strumenti", "barsonly", self.scr.bars_out),
                            ("Proprietà", "propsout", self.scr.props == Place::Outside),
                            ("Gestione proprietà layer", "layersout", self.scr.layers == Place::Outside),
                            ("Riga di comando", "cmdout", self.scr.cmd == Place::Outside),
                        ] {
                            if ui.checkbox(&mut on.clone(), l).clicked() {
                                if c == "barsonly" {
                                    self.scr.bars_out = !self.scr.bars_out;
                                    if !self.scr.bars_out {
                                        self.scr.closed(OUT_BARS);
                                    }
                                    self.scr.save();
                                } else {
                                    self.screens_request(c);
                                }
                            }
                        }
                        ui.separator();
                        if ui.button(if self.scr.any_outside() { "Riporta tutto nella finestra principale" } else { "Sposta tutto sull'altro monitor (DUEMONITOR)" }).clicked() {
                            self.screens_request("twomonitors");
                            ui.close_menu();
                        }
                        if ui.checkbox(&mut (self.scr.cmd == Place::Floating), "Riga di comando mobile (finestrella)").clicked() {
                            self.screens_request("cmdfloat");
                        }
                    });
                    ui.separator();
                    if ui.button("Opzioni…").clicked() {
                        go = Some("options");
                        ui.close_menu();
                    }
                    if ui.button("Impostazioni snap ad oggetto…").clicked() {
                        self.show_osnap = true;
                        ui.close_menu();
                    }
                    for (l, c) in [("Distanza", "dist"), ("Area", "area"), ("Elenca", "list"), ("Coordinate (ID)", "id")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    ui.menu_button("Aree di lavoro", |ui| self.workspace_menu(ui));
                    ui.menu_button("Barre degli strumenti", |ui| {
                        let mut ch = false;
                        self.bars.context(ui, None, &mut ch);
                        if ch {
                            self.bars.save(&mut self.eng);
                        }
                    });
                    if ui.button("Personalizza barra di accesso rapido…").clicked() {
                        self.show_qat = true;
                        ui.close_menu();
                    }
                    if ui.button("Alias dei comandi…").clicked() {
                        go = Some("aliasedit");
                        ui.close_menu();
                    }
                });
                ui.menu_button("Disegna", |ui| {
                    for (l, c) in [
                        ("Linea", "line"),
                        ("Polilinea", "pline"),
                        ("Poligono", "polygon"),
                        ("Rettangolo", "rect"),
                        ("Arco", "arc"),
                        ("Cerchio", "circle"),
                        ("Spline", "spline"),
                        ("Ellisse", "ellipse"),
                        ("Linea di costruzione", "xline"),
                        ("Raggio", "ray"),
                        ("Anello", "donut"),
                        ("Blocco…", "block"),
                        ("Punto", "point"),
                        ("Punto › Dividi", "divide"),
                        ("Punto › Misura", "measure"),
                        ("Testo", "text"),
                        ("Testo multilinea", "mtext"),
                    ] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Quota", |ui| {
                    for (l, c) in [("Lineare", "dimlinear"), ("Allineata", "dimaligned"), ("Angolare", "dimangular"), ("Raggio", "dimradius"), ("Diametro", "dimdiameter"), ("Linea di base", "dimbaseline"), ("Continua", "dimcontinue")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Modifica", |ui| {
                    for (l, c) in [
                        ("Copia proprietà", "matchprop"),
                        ("Cancella", "erase"),
                        ("Copia", "copy"),
                        ("Specchio", "mirror"),
                        ("Offset", "offset"),
                        ("Serie", "array"),
                        ("Serie lungo un percorso", "arraypath"),
                        ("Sposta", "move"),
                        ("Ruota", "rotate"),
                        ("Scala", "scale"),
                        ("Taglia", "trim"),
                        ("Estendi", "extend"),
                        ("Spezza", "break"),
                        ("Cima", "chamfer"),
                        ("Raccordo", "fillet"),
                        ("Lunghezza", "lengthen"),
                        ("Allinea", "align"),
                        ("Operazioni 3D › Specchio 3D", "mirror3d"),
                        ("Operazioni 3D › Scala 3D", "3dscale"),
                        ("Esplodi", "explode"),
                        ("Elimina oggetti non usati…", "purge"),
                    ] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                for (title, groups) in [("Express", EXPRESS_MENU), ("CadTools", CADTOOLS_MENU)] {
                    ui.menu_button(title, |ui| {
                        for (sub, items) in groups {
                            ui.menu_button(*sub, |ui| {
                                for (l, c) in *items {
                                    if ui.button(*l).clicked() {
                                        go = Some(c);
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                    });
                }
                ui.menu_button("?", |ui| {
                    if ui.button("Elenco dei comandi   F2").clicked() {
                        self.show_help = true;
                        ui.close_menu();
                    }
                    for (l, c) in [("Manuale", "manual"), ("Video di esempio", "video"), ("Collegamenti…", "doclinks")] {
                        if ui.button(l).clicked() {
                            go = Some(c);
                            ui.close_menu();
                        }
                    }
                });
                }
                if let Some(c) = go {
                    self.ribbon_go(c);
                }
            });
        });
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        use crate::ribbon::{self as rb, Tab};
        // schede della barra multifunzione
        egui::TopBottomPanel::top("ribbon_tabs").frame(egui::Frame::none().fill(rb::BG_DARK()).inner_margin(egui::Margin::symmetric(6.0, 0.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // l'editor di blocchi porta la sua scheda contestuale (verde, come in AutoCAD) e la apre
                let bed = self.eng.st.doc.bedit.is_some();
                if bed && !self.bedit_seen {
                    self.tab = Tab::BlockEditor;
                } else if !bed && self.tab == Tab::BlockEditor {
                    self.tab = Tab::Home;
                }
                self.bedit_seen = bed;
                let tabs: Vec<Tab> = Tab::ALL.into_iter().chain(bed.then_some(Tab::BlockEditor)).collect();
                for t in tabs {
                    let sel = self.tab == t;
                    let w = match t {
                        Tab::BlockEditor => 124.0,
                        Tab::Express => 100.0,
                        _ => 82.0,
                    };
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::click());
                    if t == Tab::BlockEditor {
                        ui.painter().rect_filled(r.shrink2(egui::vec2(1.0, 0.0)), egui::Rounding { nw: 3.0, ne: 3.0, sw: 0.0, se: 0.0 }, if sel { Color32::from_rgb(52, 110, 62) } else { Color32::from_rgb(40, 82, 48) });
                    } else if sel {
                        ui.painter().rect_filled(r, egui::Rounding { nw: 3.0, ne: 3.0, sw: 0.0, se: 0.0 }, rb::BG());
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 3.0, rb::HOVER());
                    }
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, t.label(), FontId::proportional(13.0), if sel && crate::ribbon::light() && t != Tab::BlockEditor { rb::TEXT() } else if sel { Color32::WHITE } else if crate::ribbon::light() { Color32::from_gray(60) } else { Color32::from_gray(185) });
                    if resp.clicked() {
                        self.tab = t;
                    }
                }
            });
        });
        egui::TopBottomPanel::top("ribbon").frame(egui::Frame::none().fill(rb::BG()).inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 4.0, bottom: 2.0 })).show(ctx, |ui| {
            let go: std::cell::Cell<Option<&'static str>> = std::cell::Cell::new(None);
            let b = |ui: &mut egui::Ui, id: &'static str, label: &str, tip: &str| {
                if rb::big(ui, id, label, tip) {
                    go.set(Some(id));
                }
            };
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    // le scritte non vanno a capo: se la barra è stretta si scorre
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    let sm = |ui: &mut egui::Ui, go: &mut Option<&'static str>, id: &'static str, label: &str, tip: &str| {
                        if rb::small(ui, id, label, tip, 92.0) {
                            *go = Some(id);
                        }
                    };
                    match self.tab {
                        Tab::Home => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Disegna", |ui| {
                                b(ui, "line", "Linea", "Linea (L)");
                                b(ui, "pline", "Polilinea", "Polilinea (PL)");
                                b(ui, "circle", "Cerchio", "Cerchio (C)");
                                b(ui, "arc", "Arco", "Arco (A)");
                                rb::column(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("rect", "Rettangolo (REC)"), ("polygon", "Poligono (POL)"), ("hatch", "Tratteggio (H)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("ellipse", "Ellisse (EL)"), ("spline", "Spline (SPL)"), ("point", "Punto (PO)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("region", "Regione (REG)"), ("union", "Unione di regioni (UNI)"), ("subtract", "Sottrai regioni (SU)"), ("intersect", "Intersezione di regioni (IN)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("xline", "Linea di costruzione (XL)"), ("ray", "Raggio (RAY)"), ("donut", "Anello (DO)"), ("divide", "Dividi (DIV)"), ("measure", "Misura (ME)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                });
                            });
                            rb::panel(ui, "Modifica", |ui| {
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "move", "Sposta", "Sposta (M)");
                                    sm(ui, &mut g2, "rotate", "Ruota", "Ruota (RO)");
                                    sm(ui, &mut g2, "trim", "Taglia", "Taglia (TR)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "copy", "Copia", "Copia (CO)");
                                    sm(ui, &mut g2, "mirror", "Specchio", "Specchio (MI)");
                                    sm(ui, &mut g2, "fillet", "Raccordo", "Raccordo (F)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "stretch", "Stira", "Stira (S)");
                                    sm(ui, &mut g2, "scale", "Scala", "Scala (SC)");
                                    sm(ui, &mut g2, "array", "Serie", "Serie (AR)");
                                });
                                rb::column(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("erase", "Cancella (E)"), ("explode", "Esplodi (X)"), ("offset", "Offset (O)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("extend", "Estendi (EX)"), ("chamfer", "Cima (CHA)"), ("break", "Spezza (BR)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("join", "Unisci (J)"), ("pedit", "Modifica polilinea (PE)"), ("draworder", "Ordine di visualizzazione (DR)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("lengthen", "Lunghezza (LEN)"), ("align", "Allinea (AL)"), ("purge", "Elimina non usati (PU)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                });
                            });
                            rb::panel(ui, "Annotazione", |ui| {
                                b(ui, "text", "Testo", "Testo multilinea (MT); TESTO a riga singola (T)");
                                b(ui, "dimlinear", "Quota", "Quota lineare (DLI)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dimaligned", "Allineata", "Quota allineata (DAL)");
                                    sm(ui, &mut g2, "dimangular", "Angolare", "Quota angolare (DAN)");
                                    sm(ui, &mut g2, "dimradius", "Raggio", "Quota raggio (DRA)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dimcontinue", "Continua", "Quota continua (DCO)");
                                    sm(ui, &mut g2, "dimbaseline", "Linea di base", "Quota da linea di base (DBA)");
                                });
                            });
                            rb::panel(ui, "Layer", |ui| {
                                b(ui, "layer", "Proprietà\nlayer", "Gestore proprietà layer (LA)");
                                rb::column(ui, |ui| {
                                    panels::layer_combo(ui, &mut self.eng);
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("layoff", "Disattiva layer (LAYOFF)"), ("layiso", "Isola layer (LAYISO)"), ("layfrz", "Congela layer (LAYFRZ)"), ("laythw", "Scongela tutti (LAYTHW)"), ("layon", "Attiva tutti (LAYON)"), ("laycur", "Sposta sul layer corrente (LAYCUR)"), ("laymcur", "Rendi corrente il layer dell'oggetto (LAYMCUR)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for (id, t) in [("laylck", "Blocca il layer di un oggetto (LAYLCK)"), ("layulk", "Sblocca tutti i layer (LAYULK)"), ("laywalk", "Esplora layer (LAYWALK)"), ("laymrg", "Unisci layer (LAYMRG)"), ("laydel", "Elimina layer e oggetti (LAYDEL)"), ("layerstate", "Gestore stati layer (LAYERSTATE)"), ("vpfrz", "Congela nella finestra corrente (VPFRZ)")] {
                                            if rb::tool(ui, id, t) {
                                                g2 = Some(id);
                                            }
                                        }
                                    });
                                });
                            });
                            rb::panel(ui, "Blocco", |ui| {
                                b(ui, "insert", "Inserisci", "Inserisci blocco (I)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "block", "Crea", "Crea blocco (B)");
                                });
                            });
                            rb::panel(ui, "Gruppi", |ui| {
                                b(ui, "group", "Gruppo", "Crea un gruppo (G)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "ungroup", "Separa", "Separa il gruppo (SGRUPPA)");
                                    sm(ui, &mut g2, "groupedit", "Elenco gruppi", "Gruppi del disegno (GRUPPI)");
                                    sm(ui, &mut g2, "pickstyle", "Selezione gruppo", "Selezione per gruppi sì/no (PICKSTYLE)");
                                });
                            });
                            rb::panel(ui, "Proprietà", |ui| {
                                b(ui, "matchprop", "Corrisp.\nproprietà", "Copia proprietà (MA)");
                                rb::column(ui, |ui| {
                                    panels::color_combo(ui, &mut self.eng);
                                    panels::linetype_combo(ui, &mut self.eng);
                                    panels::lweight_combo(ui, &mut self.eng);
                                });
                            });
                            rb::panel(ui, "Utilità", |ui| {
                                b(ui, "dist", "Misura", "Distanza (DI)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "area", "Area", "Area (AA)");
                                    sm(ui, &mut g2, "list", "Elenca", "Elenca (LI)");
                                    sm(ui, &mut g2, "id", "Punto ID", "Coordinate di un punto (ID)");
                                    sm(ui, &mut g2, "qselect", "Selezione rapida", "Selezione rapida per tipo, layer, colore (QSELECT)");
                                });
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                        }
                        Tab::Insert => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Blocco", |ui| {
                                b(ui, "insert", "Inserisci", "Inserisci blocco (I)");
                                b(ui, "block", "Crea", "Crea blocco (B)");
                                b(ui, "bedit", "Editor\nblocchi", "Apre la definizione del blocco nell'editor (BEDIT)");
                                b(ui, "attdef", "Definisci\nattributi", "Definizione attributo (ATT)");
                                b(ui, "attedit", "Modifica\nattributi", "Modifica i valori degli attributi (ATE)");
                            });
                            rb::panel(ui, "Definizione blocchi", |ui| {
                                b(ui, "bmanager", "Gestione\nblocchi", "Elenco dei blocchi: anteprima, istanze, inserisci, modifica, rinomina, elimina");
                                b(ui, "blib", "Libreria", "Libreria di blocchi: una cartella di DXF, un simbolo per file (BLIB)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bdynprop", "Prop. dinamiche", "Allungamento, ribaltamento, serie e stato di un blocco dinamico");
                                    sm(ui, &mut g2, "blkrepl", "Sostituisci", "Sostituisci tutte le istanze di un blocco con un altro (BLOCKREPLACE)");
                                    sm(ui, &mut g2, "bcount", "Conta", "Conta i blocchi (BCOUNT)");
                                });
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                            rb::panel(ui, "Riferimento", |ui| {
                                b(ui, "xref", "Allega", "Allega riferimento esterno DWG o DXF (XA)");
                                b(ui, "xrefmgr", "Riferimenti\nesterni", "Palette dei riferimenti esterni: stato, ricarica, scarica, stacca, unisci (RIFESTERNI)");
                                b(ui, "image", "Immagine", "Allega immagine raster (IMAGEATTACH)");
                                b(ui, "pdfattach", "PDF", "Allega PDF come sottofondo (PDFATTACH)");
                            });
                            rb::panel(ui, "Importa", |ui| {
                                b(ui, "pdfimport", "Importa\nPDF", "Le linee di una pagina PDF diventano oggetti (PDFIMPORT)");
                                b(ui, "open", "Apri", "Apri DXF/DWG (Ctrl+O)");
                            });
                            let mut g4: Option<&'static str> = None;
                            rb::panel(ui, "Dati", |ui| {
                                b(ui, "field", "Campo", "Inserisce un campo che si aggiorna da solo: data, nome file, scala, area… (CAMPO)");
                                b(ui, "dataextraction", "Estrazione\ndati", "Blocchi e attributi in una tabella collegata o in CSV (ESTRAIDATI)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "updatefield", "Aggiorna campi", "Ricalcola i campi (AGGIORNACAMPO)");
                                    sm(ui, &mut g4, "dataextractionupdate", "Aggiorna dati", "Aggiorna le tabelle di estrazione dati (AGGIORNADATI)");
                                    sm(ui, &mut g4, "dwgprops", "Proprietà disegno", "Titolo, autore e proprietà personalizzate (PROPRIETADISEGNO)");
                                });
                            });
                            rb::panel(ui, "Confronta", |ui| {
                                b(ui, "compare", "Confronta\nDWG", "Confronta con un altro disegno: differenze colorate e nuvole (CONFRONTADWG)");
                            });
                            if g4.is_some() {
                                go.set(g4);
                            }
                        }
                        Tab::Annotate => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Testo", |ui| {
                                b(ui, "mtext", "Testo\nmultilinea", "Testo multilinea (MT)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "text", "Riga singola", "Testo a riga singola (T)");
                                    sm(ui, &mut g2, "style", "Stile testo", "Stili di testo (ST)");
                                });
                            });
                            rb::panel(ui, "Quote", |ui| {
                                b(ui, "dimlinear", "Lineare", "Quota lineare (DLI)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dimaligned", "Allineata", "Quota allineata (DAL)");
                                    sm(ui, &mut g2, "dimangular", "Angolare", "Quota angolare (DAN)");
                                    sm(ui, &mut g2, "dimradius", "Raggio", "Quota raggio (DRA)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dimdiameter", "Diametro", "Quota diametro (DDI)");
                                    sm(ui, &mut g2, "dimstyle", "Stile quota", "Stili di quota (D)");
                                });
                            });
                            rb::panel(ui, "Direttrici", |ui| {
                                b(ui, "mleader", "Direttrice\nmultipla", "Direttrice multipla con testo (MLEADER)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "textedit", "Modifica testo", "Modifica il testo di una direttrice o di una cella (DDEDIT)");
                                });
                            });
                            rb::panel(ui, "Tabelle", |ui| {
                                b(ui, "table", "Tabella", "Inserisci una tabella (TABELLA)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "tableedit", "Scrivi celle", "Scrive nelle celle, una dopo l'altra (MODIFICATABELLA)");
                                    sm(ui, &mut g2, "tableexport", "Esporta CSV", "Esporta la tabella in CSV (ESPORTATABELLA)");
                                });
                            });
                            rb::panel(ui, "Revisione", |ui| {
                                b(ui, "revcloud", "Nuvola", "Nuvola di revisione (REVCLOUD)");
                                b(ui, "wipeout", "Copertura", "Copertura che nasconde gli oggetti sotto (WIPEOUT)");
                            });
                            rb::panel(ui, "Tratteggio", |ui| {
                                b(ui, "hatch", "Tratteggio", "Tratteggio (H)");
                                b(ui, "gradient", "Sfumatura", "Riempimento sfumato (GD)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "hatchedit", "Modifica", "Modifica motivo, scala, angolo (HE)");
                                    sm(ui, &mut g2, "gradset", "Imposta sfum.", "Tipo, colori e angolo della sfumatura (IMPOSTASFUMATURA)");
                                });
                            });
                            rb::panel(ui, "Scala annotazione", |ui| {
                                b(ui, "annoscale", "Scala", "Scala di annotazione del modello (CANNOSCALE)");
                                b(ui, "annotative", "Annotativo", "Rende annotativi testi, quote, direttrici, tabelle (ANNOTATIVO)");
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                        }
                        Tab::Parametric => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Geometrico", |ui| {
                                b(ui, "gccoincident", "Coinci-\ndente", "Vincolo coincidente (GCCOINCIDENTE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "gchorizontal", "Orizzontale", "Vincolo orizzontale (GCORIZZONTALE)");
                                    sm(ui, &mut g2, "gcvertical", "Verticale", "Vincolo verticale (GCVERTICALE)");
                                    sm(ui, &mut g2, "gcfix", "Fisso", "Vincolo fisso (GCFISSO)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "gcparallel", "Parallelo", "Vincolo parallelo (GCPARALLELO)");
                                    sm(ui, &mut g2, "gcperpendicular", "Perpendic.", "Vincolo perpendicolare (GCPERPENDICOLARE)");
                                    sm(ui, &mut g2, "gcequal", "Uguale", "Vincolo uguale (GCUGUALE)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "gcconcentric", "Concentrico", "Vincolo concentrico (GCCONCENTRICO)");
                                    sm(ui, &mut g2, "gctangent", "Tangente", "Vincolo tangente (GCTANGENTE)");
                                    sm(ui, &mut g2, "gccollinear", "Collineare", "Vincolo collineare (GCCOLLINEARE)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "gcsymmetric", "Simmetrico", "Vincolo simmetrico rispetto a una linea (GCSIMMETRICO)");
                                    sm(ui, &mut g2, "constraintbar", "Mostra/Nascondi", "Barre dei vincoli (VINCBARRE)");
                                });
                                b(ui, "autoconstrain", "Autovincola", "Vincoli automatici sugli oggetti selezionati (AUTOVINCOLA)");
                            });
                            rb::panel(ui, "Dimensionale", |ui| {
                                b(ui, "dcaligned", "Allineato", "Vincolo di distanza fra due punti (DCALLINEATO)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dchorizontal", "Orizzontale", "Distanza orizzontale (DCORIZZONTALE)");
                                    sm(ui, &mut g2, "dcvertical", "Verticale", "Distanza verticale (DCVERTICALE)");
                                    sm(ui, &mut g2, "dcangular", "Angolare", "Angolo fra due linee (DCANGOLARE)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dcradius", "Raggio", "Raggio di un cerchio o arco (DCRAGGIO)");
                                    sm(ui, &mut g2, "dcdiameter", "Diametro", "Diametro di un cerchio o arco (DCDIAMETRO)");
                                    sm(ui, &mut g2, "dcedit", "Parametri", "Cambia il valore di d1, ang1… (PARAMETRI)");
                                });
                            });
                            rb::panel(ui, "Gestisci", |ui| {
                                b(ui, "delconstraint", "Elimina\nvincoli", "Elimina i vincoli degli oggetti selezionati (ELIMVINC)");
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                        }
                        Tab::BlockEditor => {
                            let mut g2: Option<&'static str> = None;
                            let mut vis_pick: Option<String> = None;
                            rb::panel(ui, "Apri/Salva", |ui| {
                                b(ui, "bedit", "Modifica\nblocco", "Apri un altro blocco (chiude prima questo)");
                                b(ui, "bsave", "Salva\nblocco", "Riscrive la definizione: tutte le istanze si aggiornano (BSAVE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bsaveas", "Salva con nome", "Salva come blocco nuovo (BSAVEAS)");
                                    sm(ui, &mut g2, "bbase", "Punto base", "Punto base del blocco: le istanze restano dove sono (PUNTOBASE)");
                                });
                            });
                            rb::panel(ui, "Geometrico", |ui| {
                                b(ui, "autoconstrain", "Autovincola", "Vincoli automatici (AUTOCONSTRAIN)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "gccoincident", "Coincidente", "Vincolo coincidente");
                                    sm(ui, &mut g2, "gchorizontal", "Orizzontale", "Vincolo orizzontale");
                                    sm(ui, &mut g2, "gcvertical", "Verticale", "Vincolo verticale");
                                });
                            });
                            rb::panel(ui, "Parametri", |ui| {
                                b(ui, "bplinear", "Lineare", "Parametro lineare: una distanza fra due punti (BPARAMETER Lineare)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bppoint", "Punto", "Parametro punto: una posizione (BPARAMETER Punto)");
                                    sm(ui, &mut g2, "bppolar", "Polare", "Parametro polare: distanza e angolo (BPARAMETER Polare)");
                                    sm(ui, &mut g2, "bpxy", "XY", "Parametro XY: distanze orizzontale e verticale (BPARAMETER XY)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bprotation", "Rotazione", "Parametro rotazione: un angolo attorno a un centro (BPARAMETER Rotazione)");
                                    sm(ui, &mut g2, "bpflip", "Ribalta", "Parametro ribalta: specchia attorno a una linea (BPARAMETER Ribalta)");
                                    sm(ui, &mut g2, "bpbase", "Punto base", "Parametro punto base (BPARAMETER puntoBase)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bpvisibility", "Visibilità", "Parametro visibilità: un menu di stati (BPARAMETER Visibilità)");
                                    sm(ui, &mut g2, "bplookup", "Consultazione", "Parametro consultazione: un menu di righe di tabella (BPARAMETER Consultazione)");
                                    sm(ui, &mut g2, "bparam", "Parametri rapidi", "Allungamento, ribaltamento, serie e stati per livello in un solo comando (PARAMETRIDINAMICI)");
                                });
                            });
                            rb::panel(ui, "Azioni", |ui| {
                                b(ui, "bastretch", "Stira", "Azione stira: la cornice decide cosa si allunga (BACTION Stira)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bamove", "Sposta", "Azione sposta (BACTION Sposta)");
                                    sm(ui, &mut g2, "bascale", "Scala", "Azione scala (BACTION Scala)");
                                    sm(ui, &mut g2, "barotate", "Ruota", "Azione ruota (BACTION Ruota)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "baflip", "Ribalta", "Azione ribalta (BACTION Ribalta)");
                                    sm(ui, &mut g2, "baarray", "Serie", "Azione serie: copie a passo fisso (BACTION Serie)");
                                    sm(ui, &mut g2, "baction", "Azione...", "Sceglie parametro e tipo di azione (BACTION)");
                                });
                            });
                            rb::panel(ui, "Visibilità", |ui| {
                                b(ui, "bvstate", "Stati di\nvisibilità", "Crea, rinomina, elimina o rende corrente uno stato (BVSTATE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bvhide", "Nascondi", "Nasconde gli oggetti nello stato corrente (BVHIDE)");
                                    sm(ui, &mut g2, "bvshow", "Mostra", "Mostra gli oggetti nello stato corrente (BVSHOW)");
                                    sm(ui, &mut g2, "bvmode", "Modo visibilità", "Gli oggetti nascosti si vedono sbiaditi o spariscono (BVMODE)");
                                });
                                let st = &self.eng.st;
                                if let Some(d) = st.doc.bedit.as_ref().and_then(|b| b.dynamic.as_ref()).filter(|d| !d.vis.is_empty()) {
                                    let cur = st.doc.bedit.as_ref().map(|b| b.vis_cur.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| d.vis[0].name.clone());
                                    let names: Vec<String> = d.vis.iter().map(|v| v.name.clone()).collect();
                                    rb::column(ui, |ui| {
                                        ui.add_space(4.0);
                                        ui.label(egui::RichText::new("Stato corrente").small());
                                        egui::ComboBox::from_id_salt("bvstate_cur").width(130.0).selected_text(cur.clone()).show_ui(ui, |ui| {
                                            for n in &names {
                                                if ui.selectable_label(*n == cur, n).clicked() && *n != cur {
                                                    vis_pick = Some(n.clone());
                                                }
                                            }
                                        });
                                    });
                                }
                            });
                            rb::panel(ui, "Tabella", |ui| {
                                b(ui, "blookup", "Tabella di\nconsultazione", "Righe con i valori dei parametri (BLOOKUPTABLE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bvalueset", "Insieme di valori", "Lista o incremento dei valori ammessi (BVALUESET)");
                                    sm(ui, &mut g2, "bdelparam", "Elimina", "Elimina un parametro o un'azione");
                                    sm(ui, &mut g2, "blist", "Elenco", "Elenca parametri, azioni, stati e tabelle");
                                });
                                b(ui, "attdef", "Definisci\nattributo", "Aggiunge un attributo al blocco (ATT)");
                            });
                            rb::panel(ui, "Chiudi", |ui| {
                                b(ui, "bclose", "Chiudi editor\nblocchi", "Chiude l'editor e torna al disegno (BCLOSE)");
                            });
                            if let Some(bd) = &self.eng.st.doc.bedit {
                                let u = gbcad_cmd::blocks::uses(&self.eng.st.doc, &bd.name);
                                let dirty = gbcad_cmd::blocks::dirty(&self.eng.st);
                                ui.vertical(|ui| {
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(format!("Blocco: {}", bd.name)).color(Color32::WHITE).strong());
                                    ui.label(egui::RichText::new(format!("{} oggetti · {} istanze · {}", self.eng.st.doc.model.len(), u, if dirty { "da salvare" } else { "salvato" })).color(Color32::from_gray(190)).small());
                                    if bd.dynamic.is_some() {
                                        ui.label(egui::RichText::new("Dinamico").color(Color32::from_rgb(60, 200, 255)).small());
                                    }
                                });
                            }
                            if g2.is_some() {
                                go.set(g2);
                            }
                            if let Some(n) = vis_pick {
                                self.eng.submit("BVSTATE");
                                self.eng.submit("C");
                                self.eng.submit(&n);
                            }
                        }
                        Tab::Express => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Blocchi", |ui| {
                                b(ui, "burst", "Spezza\nblocco", "Esplode tenendo i valori degli attributi come testi (BURST)");
                                b(ui, "ncopy", "Copia\nannidata", "Copia un oggetto da dentro un blocco (NCOPY)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bcount", "Conta blocchi", "Conta i blocchi (BCOUNT)");
                                    sm(ui, &mut g2, "blkrepl", "Sostituisci", "Sostituisci un blocco con un altro (BLOCKREPLACE)");
                                    sm(ui, &mut g2, "bselect", "Seleziona istanze", "Seleziona tutte le istanze di un blocco");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "btrim", "Taglia su blocco", "Taglia usando i bordi dentro un blocco (BTRIM)");
                                    sm(ui, &mut g2, "bextend", "Estendi a blocco", "Estende fino ai contorni dentro un blocco (BEXTEND)");
                                    sm(ui, &mut g2, "xlist", "Elenca annidato", "Proprietà di un oggetto annidato (XLIST)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "bscale", "Scala blocchi", "Scala i blocchi sul punto d'inserimento (BSCALE)");
                                    sm(ui, &mut g2, "gatte", "Attributo glob.", "Cambia un attributo in tutte le istanze (GATTE)");
                                    sm(ui, &mut g2, "blocktoxref", "Blocco in xrif", "Sostituisce un blocco con un riferimento esterno (BLOCKTOXREF)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "attout", "Esporta attributi", "Esporta i valori degli attributi (ATTOUT)");
                                    sm(ui, &mut g2, "attin", "Importa attributi", "Importa i valori degli attributi (ATTIN)");
                                });
                            });
                            rb::panel(ui, "Layer", |ui| {
                                b(ui, "laywalk", "Esplora\nlayer", "Mostra un layer alla volta (LAYWALK)");
                                b(ui, "layerstate", "Stati\nlayer", "Salva, ripristina, elimina stati dei layer (LAYERSTATE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "laymrg", "Unisci", "Unisci layer (LAYMRG)");
                                    sm(ui, &mut g2, "laydel", "Elimina", "Elimina un layer e i suoi oggetti (LAYDEL)");
                                    sm(ui, &mut g2, "laymove", "Cambia layer", "Sposta oggetti su un layer (LAYMCH)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "laylckcur", "Blocca corr.", "Blocca o sblocca il layer corrente");
                                    sm(ui, &mut g2, "layoffothers", "Spegni altri", "Spegne tutti i layer tranne il corrente");
                                    sm(ui, &mut g2, "layreport", "Rapporto CSV", "Elenco dei layer in CSV");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "vpfrz", "Congela in fin.", "Congela layer nella finestra attiva (VPFRZ)");
                                    sm(ui, &mut g2, "vpthw", "Scongela in fin.", "Scongela layer nella finestra attiva (VPTHW)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "layuniso", "Annulla isola", "Riporta i layer a prima di LAYISO (LAYUNISO)");
                                    sm(ui, &mut g2, "copytolayer", "Copia su layer", "Copia oggetti su un altro layer (COPYTOLAYER)");
                                });
                            });
                            rb::panel(ui, "Selezione", |ui| {
                                b(ui, "qselect", "Selezione\nrapida", "Selezione rapida (QSELECT)");
                                b(ui, "inout", "Dentro/\nfuori", "Elimina oggetti dentro o fuori un contorno (DENTROFUORI)");
                                b(ui, "getsel", "Seleziona\nper tipo", "Seleziona per layer e tipo di oggetto (GETSEL)");
                            });
                            rb::panel(ui, "Modifica", |ui| {
                                b(ui, "overkill", "Elimina\nduplicati", "Elimina oggetti doppi e sovrapposti (OVERKILL)");
                                b(ui, "extrim", "Taglia\ntutto", "Taglia tutto da un lato di un contorno (EXTRIM)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "simplify", "Semplifica", "Toglie i vertici inutili (SEMPLIFICA)");
                                    sm(ui, &mut g2, "densify", "Densifica", "Aggiunge vertici a passo fisso (DENSIFICA)");
                                    sm(ui, &mut g2, "reverse", "Inverti", "Inverte il verso (REVERSE)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "multioffset", "Offset multiplo", "Copie parallele su uno o due lati (MULTIOFFSET)");
                                    sm(ui, &mut g2, "bestfit", "Interpola", "Retta o cerchio che meglio approssima i punti (MIGLIORADATT)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "mstretch", "Stira multiplo", "Stira con più finestre (MSTRETCH)");
                                    sm(ui, &mut g2, "mocoro", "Sposta/Copia/Ruota", "Sposta, copia, ruota e scala (MOCORO)");
                                    sm(ui, &mut g2, "exoffset", "Offset avanzato", "Offset con layer e cancellazione (EXOFFSET)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "flatten", "Converti in 2D", "Porta gli oggetti a quota zero (FLATTEN)");
                                    sm(ui, &mut g2, "mpedit", "Polilinee multiple", "Modifica più polilinee (MPEDIT)");
                                    sm(ui, &mut g2, "cdorder", "Ordine colori", "Ordine di visualizzazione per colore (CDORDER)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "superhatch", "Super tratteggio", "Riempie con un blocco o un wipeout (SUPERHATCH)");
                                    sm(ui, &mut g2, "exchprop", "Cambia proprietà", "Cambia una proprietà degli oggetti (EXCHPROP)");
                                    sm(ui, &mut g2, "breakline", "Linea interruz.", "Linea di interruzione (BREAKLINE)");
                                });
                            });
                            rb::panel(ui, "Testo", |ui| {
                                b(ui, "arctext", "Testo\nsu arco", "Dispone un testo lungo un arco (TESTOARCO)");
                                b(ui, "tcase", "Maiuscole", "Maiuscole e minuscole (TCASE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "tjust", "Giustifica", "Cambia l'allineamento senza spostare (TJUST)");
                                    sm(ui, &mut g2, "torient", "Raddrizza", "Raddrizza i testi capovolti (TORIENT)");
                                    sm(ui, &mut g2, "textfit", "Adatta", "Adatta un testo fra due punti (TEXTFIT)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "txtexp", "Spezza", "Paragrafi in righe, righe in lettere (SPEZZATESTO)");
                                    sm(ui, &mut g2, "mtjoin", "Unisci", "Righe di testo in un paragrafo (UNISCITESTO)");
                                    sm(ui, &mut g2, "textonline", "Lungo linea", "Testo lungo una linea (TESTOSURIGA)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "textchars", "Prefisso/suff.", "Aggiunge o toglie caratteri (AGGIUNGICAR)");
                                    sm(ui, &mut g2, "alignleft", "Allinea a sx", "Allinea i testi a sinistra (ALLINEASX)");
                                    sm(ui, &mut g2, "exporttext", "Esporta CSV", "Esporta i testi in CSV (ESPORTATESTI)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "tcount", "Numera", "Numerazione automatica dei testi (TCOUNT)");
                                    sm(ui, &mut g2, "textmask", "Maschera", "Maschera dietro i testi (TEXTMASK)");
                                    sm(ui, &mut g2, "textunmask", "Togli maschera", "Toglie la maschera (TEXTUNMASK)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "rtext", "Testo remoto", "Testo da file o da DIESEL (RTEXT)");
                                    sm(ui, &mut g2, "tframes", "Cornici", "Mostra o nasconde le cornici (TFRAMES)");
                                });
                            });
                            rb::panel(ui, "Layout", |ui| {
                                b(ui, "vpsync", "Allinea\nfinestre", "Allinea le finestre a una principale (VPSYNC)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "finmul", "Finestre multiple", "Crea 2, 3 o 4 finestre (FINESTREMULTIPLE)");
                                    sm(ui, &mut g2, "vpmax", "Ingrandisci fin.", "Finestra a tutto schermo (VPMAX)");
                                    sm(ui, &mut g2, "vpmin", "Riduci fin.", "Torna al layout (VPMIN)");
                                });
                            });
                            rb::panel(ui, "Quote", |ui| {
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "dimupdate", "Aggiorna quote", "Porta le quote allo stile corrente");
                                    sm(ui, &mut g2, "qlattach", "Associa direttrice", "Associa una direttrice a un'annotazione (QLATTACH)");
                                    sm(ui, &mut g2, "qldetachset", "Separa direttrici", "Separa direttrici dalle annotazioni (QLDETACHSET)");
                                });
                            });
                            rb::panel(ui, "Utilità", |ui| {
                                b(ui, "lengths", "Somma\nlunghezze", "Somma delle lunghezze (LUNGHEZZE)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "revert", "Riapri salvato", "Torna all'ultimo salvataggio (REVERT)");
                                    sm(ui, &mut g2, "redir", "Reindirizza", "Cambia i percorsi di xrif, immagini e font (REDIR)");
                                    sm(ui, &mut g2, "rtucs", "Ruota UCS", "Ruota l'UCS attorno a Z (RTUCS)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "mkltype", "Crea tipo linea", "Crea un tipo di linea dal disegno (MKLTYPE)");
                                    sm(ui, &mut g2, "mkshape", "Crea forma", "Crea una forma .shp (MKSHAPE)");
                                    sm(ui, &mut g2, "explan", "Pianta", "Vista in pianta senza cambiare zoom (EXPLAN)");
                                });
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                        }
                        Tab::Survey => {
                            let mut g2: Option<&'static str> = None;
                            rb::panel(ui, "Punti", |ui| {
                                b(ui, "importpoints", "Importa\npunti", "Importa punti N X Y Z da file di testo o CSV (IMPORTAPUNTI)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "point", "Punto", "Punto: digitare x,y,z per la quota (PO)");
                                    sm(ui, &mut g2, "elev", "Quota corrente", "Quota dei nuovi punti (ELEV)");
                                });
                            });
                            rb::panel(ui, "Superficie", |ui| {
                                b(ui, "tin", "Crea\nsuperficie", "Superficie TIN dai punti quotati (SUPERFICIE)");
                                b(ui, "contours", "Curve di\nlivello", "Curve di livello dalla superficie (CURVELIVELLO)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "elevat", "Quota in un punto", "Quota della superficie in un punto (QUOTASUP)");
                                    sm(ui, &mut g2, "3dorbit", "Vista 3D", "Orbita 3D sulla superficie (3DORBITA)");
                                });
                            });
                            rb::panel(ui, "Strumenti superficie", |ui| {
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "surftri", "Reticolo", "Disegna i lati dei triangoli (SUPTRIANGOLI)");
                                    sm(ui, &mut g2, "surfbordo", "Bordo", "Disegna il bordo della superficie (SUPBORDO)");
                                    sm(ui, &mut g2, "surflist", "Elenco", "Elenco delle superfici del disegno (SUPERFICI)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "surfquota", "Quota oggetti", "Quota di punti e blocchi presa dalla superficie (SUPQUOTA)");
                                    sm(ui, &mut g2, "surfpend", "Pendenza", "Pendenza e direzione in un punto (SUPPENDENZA)");
                                    sm(ui, &mut g2, "surfsez", "Sezione 3D", "Polilinea 3D della superficie lungo un percorso (SUPSEZIONE)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "surfdrap", "Drappeggia", "Porta polilinee e punti sulla superficie (DRAPPEGGIA)");
                                });
                            });
                            rb::panel(ui, "Analisi", |ui| {
                                b(ui, "volumes", "Volumi", "Sterro e riporto rispetto a un piano (VOLUMI)");
                                b(ui, "profile", "Profilo", "Profilo longitudinale lungo una linea o polilinea (PROFILO)");
                            });
                            rb::panel(ui, "Quote", |ui| {
                                b(ui, "zquota", "Assegna\nquota", "Dà o somma una quota agli oggetti (QUOTAZ)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "zvert", "Quote vertici", "Quote dei vertici di una polilinea (TABELLAQUOTE)");
                                    sm(ui, &mut g2, "zliv", "Livella", "Quote interpolate fra inizio e fine (LIVELLA)");
                                    sm(ui, &mut g2, "ztxt", "Da testi", "Quote prese dai testi vicini (QUOTEDATESTO)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "zann", "Annota", "Scrive le quote accanto agli oggetti (ANNOTAQUOTA)");
                                    sm(ui, &mut g2, "zfrec", "Frecce", "Frecce di pendenza lungo una polilinea (FRECCEPENDENZA)");
                                    sm(ui, &mut g2, "zpend", "Pendenze", "Pendenze dei tratti di una polilinea (PENDENZE)");
                                });
                            });
                            rb::panel(ui, "Coordinate", |ui| {
                                b(ui, "ctgrid", "Griglia\ncoordinate", "Reticolo con le coordinate (GRIGLIACOORD)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "ctcoord", "Da elenco", "Disegna da un elenco di coordinate (DACOORDINATE)");
                                    sm(ui, &mut g2, "ctannpt", "Annota punto", "Scrive le coordinate di un punto (ANNOTAPUNTO)");
                                    sm(ui, &mut g2, "ctdedup", "Vertici doppi", "Toglie i vertici ripetuti (PULISCIVERTICI)");
                                });
                            });
                            rb::panel(ui, "Strade", |ui| {
                                b(ui, "ctstaz", "Progressive", "Picchettamento di un tracciato (STAZIONA)");
                                b(ui, "veh", "Traiettoria\nveicolo", "Ingombro di un veicolo lungo un percorso (TRAIETTORIA)");
                                b(ui, "scarpata", "Scarpata", "Tacche di scarpata fra testa e piede (SCARPATA)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "ctstablk", "Blocchi prog.", "Blocchi a progressiva e scostamento (STAZIONEBLOCCO)");
                                    sm(ui, &mut g2, "ctstatxt", "Testi prog.", "Testi a progressiva e scostamento (STAZIONETESTO)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g2, "ctchev", "Zebratura", "Zebratura a chevron in un contorno (CHEVRON)");
                                    sm(ui, &mut g2, "ctzebra", "Pedonale", "Attraversamento pedonale (ATTRAVERSAMENTO)");
                                    sm(ui, &mut g2, "ctbike", "Ciclabile", "Pista ciclabile lungo un asse (PISTACICLABILE)");
                                });
                            });
                            if g2.is_some() {
                                go.set(g2);
                            }
                        }
                        Tab::Solid => {
                            let mut g4: Option<&'static str> = None;
                            rb::panel(ui, "Primitive", |ui| {
                                b(ui, "box", "Parallele-\npipedo", "Parallelepipedo (BOX, PARALLELEPIPEDO)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "cylinder", "Cilindro", "Cilindro (CYL, CILINDRO)");
                                    sm(ui, &mut g4, "cone", "Cono", "Cono o tronco di cono (CONE, CONO)");
                                    sm(ui, &mut g4, "sphere", "Sfera", "Sfera (SPHERE, SFERA)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "pyramid", "Piramide", "Piramide (PYR, PIRAMIDE)");
                                    sm(ui, &mut g4, "wedge", "Cuneo", "Cuneo (WE, CUNEO)");
                                    sm(ui, &mut g4, "torus", "Toro", "Toro (TOR, TORO)");
                                });
                            });
                            rb::panel(ui, "Solido", |ui| {
                                b(ui, "extrude", "Estrudi", "Estrude profili chiusi e regioni (EXT, ESTRUDI)");
                                b(ui, "revolve", "Rivoluzione", "Rivoluzione attorno a un asse (REV, RIVOLUZIONE)");
                            });
                            rb::panel(ui, "Editing booleano", |ui| {
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "union", "Unione", "Unione di solidi o regioni (UNI, UNIONE)");
                                    sm(ui, &mut g4, "subtract", "Sottrai", "Sottrazione di solidi o regioni (SU, SOTTRAI)");
                                    sm(ui, &mut g4, "intersect", "Interseca", "Intersezione di solidi o regioni (IN, INTERSEZIONE)");
                                });
                            });
                            rb::panel(ui, "Editing solidi", |ui| {
                                b(ui, "slice", "Seziona", "Taglia i solidi con un piano (SL, SEZIONA)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "section", "Sezione", "Contorni di sezione orizzontale (SEZIONE)");
                                    sm(ui, &mut g4, "movez", "Sposta Z", "Sposta i solidi lungo Z (SPOSTAZ)");
                                    sm(ui, &mut g4, "rotate3d", "Ruota 3D", "Ruota attorno a X, Y o Z (3R, RUOTA3D)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "filletedge", "Raccordo spigolo", "Raccorda gli spigoli dei solidi (RACCORDOSPIGOLO, FILLETEDGE)");
                                    sm(ui, &mut g4, "chamferedge", "Smusso spigolo", "Smussa gli spigoli dei solidi (SMUSSOSPIGOLO, CHAMFEREDGE)");
                                    sm(ui, &mut g4, "mirror3d", "Specchio 3D", "Specchia su un piano XY, YZ o ZX (SPECCHIO3D, MIRROR3D)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "3dscale", "Scala 3D", "Scala anche in Z (SCALA3D, 3DSCALE)");
                                    sm(ui, &mut g4, "align", "Allinea", "Allinea con coppie di punti (AL, ALLINEA)");
                                });
                            });
                            rb::panel(ui, "Analisi e scambio", |ui| {
                                b(ui, "massprop", "Proprietà\nfisiche", "Volume, area e baricentro (PROPFIS, MASSPROP)");
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g4, "stlout", "Esporta STL", "Esporta i solidi per la stampa 3D (ESPORTASTL, STLOUT)");
                                    sm(ui, &mut g4, "stlin", "Importa STL", "Importa un file STL come solido (IMPORTASTL)");
                                });
                            });
                            rb::panel(ui, "Vista", |ui| {
                                b(ui, "3dorbit", "Orbita", "Orbita 3D (3DO)");
                                b(ui, "vs_shade", "Ombreggiato", "Stile di visualizzazione ombreggiato (VS O)");
                                b(ui, "plan", "Pianta", "Torna alla vista in pianta (PIANTA)");
                            });
                            if g4.is_some() {
                                go.set(g4);
                            }
                        }
                        Tab::View => {
                            rb::panel(ui, "Navigazione", |ui| {
                                b(ui, "zoomext", "Estensioni", "Zoom estensioni (ZE)");
                                b(ui, "zoomwin", "Finestra", "Zoom finestra (Z F)");
                                b(ui, "pan", "Pan", "Pan: rotella premuta");
                                b(ui, "regen", "Rigenera", "Rigenera (RE)");
                            });
                            rb::panel(ui, "Interfaccia", |ui| {
                                b(ui, "props", "Proprietà", "Tavolozza Proprietà (Ctrl+1)");
                                b(ui, "layer", "Layer", "Gestore proprietà layer (LA)");
                                b(ui, "osnap", "Snap", "Impostazioni snap ad oggetto (OS)");
                            });
                            let mut gv: Option<&'static str> = None;
                            rb::panel(ui, "Finestre modello", |ui| {
                                ui.vertical(|ui| {
                                    ui.menu_button("▦ Configurazione\n   finestre ▾", |ui| {
                                        for (l, c) in VP_CONFIGS {
                                            if ui.button(l).clicked() {
                                                gv = Some(c);
                                                ui.close_menu();
                                            }
                                        }
                                    })
                                    .response
                                    .on_hover_text("Divide l'area del modello in finestre affiancate (FINESTRE / VPORTS)");
                                });
                            });
                            if gv.is_some() {
                                go.set(gv);
                            }
                            rb::panel(ui, "Finestre", |ui| {
                                b(ui, "mview", "Finestra\nlayout", "Crea una finestra nel layout (MV)");
                                b(ui, "ucs", "UCS", "Sistema di coordinate utente (UCS)");
                            });
                            rb::panel(ui, "Viste 3D", |ui| {
                                b(ui, "3dorbit", "Orbita", "Orbita 3D (3DO)");
                                b(ui, "plan", "Pianta", "Torna alla vista in pianta (PIANTA)");
                                b(ui, "vs_shade", "Ombreggiato", "Stile di visualizzazione ombreggiato (VS O)");
                                b(ui, "vs_wire", "Filo di\nferro", "Stile di visualizzazione filo di ferro (VS F)");
                            });
                        }
                        Tab::Manage => {
                            rb::panel(ui, "Applicazioni", |ui| {
                                b(ui, "appload", "Carica\napplicazione", "Carica ed esegui un file LISP (APPLOAD)");
                                b(ui, "vlide", "Console\nLISP", "Editor e console AutoLISP (VLIDE)");
                                b(ui, "vbarun", "Esegui\nmacro VBA", "Esegui una macro VBA (VBARUN, Alt+F8)");
                                b(ui, "vbaide", "Editor\nVisual Basic", "Editor di Visual Basic (VBAIDE, Alt+F11)");
                            });
                            rb::panel(ui, "Personalizzazione", |ui| {
                                b(ui, "help", "Comandi", "Elenco dei comandi e degli alias (F2)");
                            });
                        }
                        Tab::Output => {
                            rb::panel(ui, "Stampa", |ui| {
                                b(ui, "plot", "Stampa", "Stampa in PDF (PLOT)");
                                b(ui, "publish", "Pubblica", "Layout di più disegni in un PDF multipagina (PUBBLICA)");
                                b(ui, "sheetset", "Gruppo\ndi fogli", "Gestione gruppo di fogli (GESTIONEGRUPPOFOGLI)");
                            });
                            rb::panel(ui, "Esporta", |ui| {
                                b(ui, "pdf", "PDF", "Esporta in PDF vettoriale (EXPORTPDF)");
                                b(ui, "svg", "SVG", "Esporta in SVG (EXPORTSVG)");
                                b(ui, "saveas", "DXF", "Salva con nome (DXF 2000 o R12)");
                            });
                            let mut g3: Option<&'static str> = None;
                            rb::panel(ui, "Esporta dati", |ui| {
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g3, "csvpt", "Punti", "Punti in CSV (PUNTICSV)");
                                    sm(ui, &mut g3, "csvtxt", "Testi", "Testi in CSV (TESTICSV)");
                                    sm(ui, &mut g3, "csvblk", "Blocchi", "Blocchi e attributi in CSV (BLOCCHICSV)");
                                });
                                rb::column(ui, |ui| {
                                    sm(ui, &mut g3, "csvpl", "Polilinee", "Vertici delle polilinee in CSV (POLILINEECSV)");
                                    sm(ui, &mut g3, "csvha", "Tratteggi", "Aree dei tratteggi in CSV (TRATTEGGICSV)");
                                });
                            });
                            if g3.is_some() {
                                go.set(g3);
                            }
                        }
                    }
                });
            });
            if let Some(c) = go.get() {
                self.ribbon_go(c);
            }
        });
    }

    /// Le aree di lavoro (WSCURRENT) con la barra dei menu e le barre degli strumenti.
    fn workspace_menu(&mut self, ui: &mut egui::Ui) {
        use crate::toolbars::Workspace;
        for ws in [Workspace::Ribbon, Workspace::Classic] {
            if ui.radio(self.bars.ws == ws, ws.label()).clicked() {
                self.bars.set_workspace(ws, &mut self.eng);
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.checkbox(&mut self.bars.menubar, "Mostra la barra dei menu").changed() {
            self.bars.save(&mut self.eng);
        }
        if self.bars.ws == Workspace::Ribbon {
            let mut open = !self.bars.ribbon_closed;
            if ui.checkbox(&mut open, "Mostra la barra multifunzione").changed() {
                self.bars.ribbon_closed = !open;
                self.bars.save(&mut self.eng);
            }
        }
        if ui.button("Personalizza barre degli strumenti…").clicked() {
            self.bars.open_editor(0);
            ui.close_menu();
        }
    }

    /// Un comando scelto da un pulsante (barra multifunzione o barra degli strumenti).
    fn ribbon_go(&mut self, c: &str) {
        match c {
            "props" => self.show_props = !self.show_props,
            "zoomwin" => self.run("zoomwin"),
            "pdf" => self.run("exportpdf"),
            "xref" => self.run("xattach"),
            "xrefmgr" => self.run("externalreferences"),
            "image" => self.run("imageattach"),
            "vs_shade" => self.eng.st.panel_request = Some("vs_shade"),
            "vs_wire" => self.eng.st.panel_request = Some("vs_wire"),
            "persp" => self.eng.st.panel_request = Some("persp"),
            "svg" => self.run("exportsvg"),
            c if c.starts_with("vp_") => {
                let keys: &[&str] = match c {
                    "vp_1" => &["SI"],
                    "vp_2v" => &["2", "V"],
                    "vp_2h" => &["2", "O"],
                    "vp_3s" => &["3", "SI"],
                    "vp_3a" => &["3", "SP"],
                    "vp_3b" => &["3", "ST"],
                    "vp_3v" => &["3", "V"],
                    "vp_3h" => &["3", "O"],
                    "vp_4" => &["4"],
                    _ => &["3", "D"],
                };
                self.run("vports");
                for k in keys {
                    self.eng.submit(k);
                }
            }
            c => self.run(c),
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let p = self.eng.st.ucs.to_ucs(self.cursor_world);
                let pr = self.eng.st.doc.header.luprec.clamp(0, 8) as usize;
                ui.monospace(format!("{:>12.pr$}, {:>12.pr$}, {:.pr$}", p.x, p.y, 0.0));
                ui.separator();
                let m = &mut self.eng.st.modes;
                let tog = |ui: &mut egui::Ui, v: &mut bool, label: &str, tip: &str| {
                    if ui.selectable_label(*v, egui::RichText::new(label).monospace()).on_hover_text(tip).clicked() {
                        *v = !*v;
                    }
                };
                tog(ui, &mut m.grid, "GRIGLIA", "Griglia (F7)");
                tog(ui, &mut m.snap, "SNAP", "Snap a griglia (F9)");
                let (o0, p0) = (m.ortho, m.polar);
                tog(ui, &mut m.ortho, "ORTO", "Modo orto (F8)");
                tog(ui, &mut m.polar, "POLARE", "Puntamento polare (F10)");
                if m.ortho && !o0 {
                    m.polar = false;
                }
                if m.polar && !p0 {
                    m.ortho = false;
                }
                tog(ui, &mut m.osnap, "OSNAP", "Snap ad oggetto (F3) — clic destro per le impostazioni");
                tog(ui, &mut m.lwt, "SPESSORI", "Mostra gli spessori di linea");
                tog(ui, &mut m.dyn_input, "DIN", "Input dinamico (F12)");
                if ui.small_button("⚙").on_hover_text("Impostazioni snap ad oggetto").clicked() {
                    self.show_osnap = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // l'ingranaggio delle aree di lavoro, come nella barra di stato di AutoCAD
                    ui.menu_button("⚙ Area di lavoro", |ui| self.workspace_menu(ui)).response.on_hover_text(format!("Area di lavoro corrente: {}", self.bars.ws.label()));
                    ui.separator();
                    if ui.selectable_label(self.clean, "⛶").on_hover_text("Schermo pulito (Ctrl+0)").clicked() {
                        self.clean = !self.clean;
                    }
                    ui.separator();
                    // isolamento degli oggetti: la lampadina della barra di stato di AutoCAD
                    let nh = self.eng.st.doc.hidden.len();
                    let bulb = egui::RichText::new("💡").color(if nh > 0 { Color32::from_rgb(230, 90, 60) } else { Color32::from_rgb(220, 200, 90) });
                    let mut go: Option<&str> = None;
                    ui.menu_button(bulb, |ui| {
                        if ui.button("Isola oggetti").clicked() {
                            go = Some("ISOLAOGGETTI");
                            ui.close_menu();
                        }
                        if ui.button("Nascondi oggetti").clicked() {
                            go = Some("NASCONDIOGGETTI");
                            ui.close_menu();
                        }
                        if ui.add_enabled(nh > 0, egui::Button::new("Termina isolamento oggetti")).clicked() {
                            go = Some("MOSTRAOGGETTI");
                            ui.close_menu();
                        }
                    }).response.on_hover_text(if nh > 0 { format!("Isolamento oggetti: {nh} nascosti") } else { "Isolamento oggetti".to_string() });
                    if let Some(c) = go {
                        self.run(c);
                    }
                    ui.separator();
                    ui.label(if self.eng.st.doc.space == Space::Model { "MODELLO" } else { "CARTA" });
                    ui.separator();
                    ui.label(format!("{} oggetti", self.eng.st.doc.ents().len()));
                });
            });
        });
    }

    fn tabs(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let cur = self.space();
                if ui.selectable_label(cur == Space::Model, "Modello").clicked() && cur != Space::Model {
                    self.switch_space(Space::Model);
                }
                let names: Vec<String> = self.eng.st.doc.layouts.iter().map(|l| l.name.clone()).collect();
                for (i, n) in names.iter().enumerate() {
                    if ui.selectable_label(cur == Space::Layout(i), n).clicked() && cur != Space::Layout(i) {
                        self.switch_space(Space::Layout(i));
                    }
                }
                if ui.small_button("+").on_hover_text("Nuovo layout").clicked() {
                    let n = self.eng.st.doc.layouts.len() + 1;
                    self.eng.st.doc.layouts.push(Layout { name: format!("Layout{n}"), paper_w: 420.0, paper_h: 297.0, entities: vec![] });
                    self.switch_space(Space::Layout(n - 1));
                }
            });
        });
    }

    /// Personalizza la barra di accesso rapido (il menu a tendina "▾" di AutoCAD).
    /// La tavolozza dei motivi di tratteggio con le anteprime, come quella di AutoCAD; si possono
    /// caricare altri motivi da una cartella di file .pat (le cartelle si ricordano).
    fn patterns_window(&mut self, ctx: &egui::Context) {
        let Some(mut filter) = self.show_patterns.take() else { return };
        let mut open = true;
        let mut pick: Option<String> = None;
        let mut load: Option<std::path::PathBuf> = None;
        let cur = self.eng.st.vars.hatch_pattern.clone();
        egui::Window::new("Motivi di tratteggio").open(&mut open).default_size(egui::vec2(560.0, 460.0)).default_pos(egui::pos2(300.0, 120.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Cerca:");
                ui.text_edit_singleline(&mut filter);
                if ui.button("Carica cartella .pat…").clicked() {
                    load = rfd::FileDialog::new().set_title("Cartella con i file .pat").pick_folder();
                }
                if ui.button("Carica file .pat…").clicked() {
                    load = rfd::FileDialog::new().add_filter("Motivi di tratteggio", &["pat", "PAT"]).pick_file();
                }
            });
            ui.label(egui::RichText::new(format!("Motivo corrente: {cur} — clic su un'anteprima per sceglierlo")).weak());
            ui.separator();
            let f = filter.to_ascii_uppercase();
            let pats: Vec<(String, String, String)> = gbcad_core::hatch::all_patterns().into_iter().filter(|p| f.is_empty() || p.0.contains(&f) || p.1.to_ascii_uppercase().contains(&f)).collect();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (name, desc, def) in &pats {
                        let size = egui::vec2(96.0, 112.0);
                        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                        let p = ui.painter_at(rect);
                        let sq = Rect::from_min_size(rect.min + egui::vec2(8.0, 4.0), egui::vec2(80.0, 80.0));
                        let sel = name.eq_ignore_ascii_case(&cur);
                        p.rect_filled(sq, 2.0, Color32::from_rgb(33, 40, 48));
                        draw_pattern_preview(&p, sq, name, def);
                        let border = if sel { Color32::from_rgb(90, 160, 255) } else if resp.hovered() { Color32::from_gray(170) } else { Color32::from_gray(80) };
                        p.rect_stroke(sq, 2.0, Stroke::new(if sel { 2.0_f32 } else { 1.0_f32 }, border));
                        p.text(egui::pos2(rect.center().x, sq.max.y + 12.0), egui::Align2::CENTER_CENTER, name, FontId::proportional(11.0), Color32::from_gray(220));
                        if resp.on_hover_text(desc).clicked() {
                            pick = Some(name.clone());
                        }
                    }
                });
            });
        });
        if let Some(path) = load {
            let names = gbcad_core::hatch::load_pat_path(&path);
            self.eng.st.msg(format!("{} motivi caricati da {}.", names.len(), path.display()));
            if !names.is_empty() {
                crate::settings::remember_pat_path(&path);
            }
        }
        if let Some(n) = pick {
            self.eng.st.msg(format!("Motivo di tratteggio corrente: {n}."));
            self.eng.st.vars.hatch_pattern = n;
        }
        if open {
            self.show_patterns = Some(filter);
        }
    }

    fn spell_window(&mut self, ctx: &egui::Context) {
        use gbcad_cmd::spellchk as sc;
        use gbcad_core::spell;
        let Some(mut u) = self.spell.take() else { return };
        let mut open = true;
        let mut act: Option<&str> = None;
        let mut load: Option<std::path::PathBuf> = None;
        let dicts = spell::dict_names();
        egui::Window::new("Controllo ortografia").open(&mut open).resizable(false).collapsible(false).default_pos(egui::pos2(320.0, 140.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Dove controllare:");
                egui::ComboBox::from_id_salt("spell_where")
                    .selected_text(match u.wh {
                        Where::All => "Intero disegno",
                        Where::Current => "Spazio/layout corrente",
                        Where::Selected => "Oggetti selezionati",
                    })
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut u.wh, Where::All, "Intero disegno");
                        ui.selectable_value(&mut u.wh, Where::Current, "Spazio/layout corrente");
                        ui.selectable_value(&mut u.wh, Where::Selected, "Oggetti selezionati");
                    });
                let label = if u.started { "Ricomincia" } else { "Avvia" };
                if ui.add_enabled(!dicts.is_empty(), egui::Button::new(label).min_size(egui::vec2(100.0, 0.0))).clicked() {
                    act = Some("start");
                }
            });
            if u.wh == Where::Selected && u.sel.is_empty() {
                ui.label(egui::RichText::new("Nessun oggetto selezionato: selezionarli prima di ORTOGRAFIA.").weak());
            }
            ui.separator();
            let has = u.hit.is_some();
            egui::Grid::new("spell_grid").num_columns(2).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label("Non presente nel dizionario:");
                    let w = u.hit.as_ref().map(|h| h.word.clone()).unwrap_or_default();
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut w.clone()).desired_width(260.0));
                    ui.label("Suggerimenti:");
                    ui.add_enabled_ui(has, |ui| ui.add(egui::TextEdit::singleline(&mut u.change).desired_width(260.0)));
                    egui::Frame::none().stroke(Stroke::new(1.0_f32, Color32::from_gray(90))).inner_margin(2.0).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(256.0, 110.0));
                        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                            if has && u.sugg.is_empty() {
                                ui.label(egui::RichText::new("(nessun suggerimento)").weak());
                            }
                            for sg in u.sugg.clone() {
                                let r = ui.selectable_label(u.change == sg, &sg);
                                if r.clicked() {
                                    u.change = sg.clone();
                                }
                                if r.double_clicked() {
                                    u.change = sg;
                                    act = Some("change");
                                }
                            }
                        });
                    });
                });
                ui.vertical(|ui| {
                    let bw = egui::vec2(150.0, 0.0);
                    ui.add_space(16.0);
                    if ui.add_enabled(has, egui::Button::new("Aggiungi al dizionario").min_size(bw)).clicked() {
                        act = Some("add");
                    }
                    if ui.add_enabled(has, egui::Button::new("Ignora").min_size(bw)).clicked() {
                        act = Some("ignore");
                    }
                    if ui.add_enabled(has, egui::Button::new("Ignora tutto").min_size(bw)).clicked() {
                        act = Some("ignoreall");
                    }
                    ui.add_space(26.0);
                    if ui.add_enabled(has && !u.change.is_empty(), egui::Button::new("Cambia").min_size(bw)).clicked() {
                        act = Some("change");
                    }
                    if ui.add_enabled(has && !u.change.is_empty(), egui::Button::new("Cambia tutto").min_size(bw)).clicked() {
                        act = Some("changeall");
                    }
                });
                ui.end_row();
            });
            if let Some(h) = &u.hit {
                // il contesto: la parola evidenziata nella sua riga
                let ls = h.text[..h.a].rfind('\n').map_or(0, |i| i + 1);
                let le = h.text[h.b..].find('\n').map_or(h.text.len(), |i| h.b + i);
                let mut job = egui::text::LayoutJob::default();
                let f = egui::TextFormat { font_id: FontId::proportional(13.0), color: ui.visuals().text_color(), ..Default::default() };
                job.append(&h.text[ls..h.a], 0.0, f.clone());
                job.append(&h.text[h.a..h.b], 0.0, egui::TextFormat { color: Color32::from_rgb(255, 110, 90), underline: Stroke::new(1.0_f32, Color32::from_rgb(255, 110, 90)), ..f.clone() });
                job.append(&h.text[h.b..le], 0.0, f);
                ui.add_space(4.0);
                ui.label(job);
            } else if let Some(m) = &u.status {
                ui.add_space(4.0);
                ui.label(m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Dizionario principale:");
                if dicts.is_empty() {
                    ui.label(egui::RichText::new("nessuno").color(Color32::from_rgb(230, 150, 70)));
                } else {
                    ui.label(dicts.iter().map(|d| d.0.as_str()).collect::<Vec<_>>().join(", "));
                }
                if ui.button("Dizionari…").clicked() {
                    load = rfd::FileDialog::new().set_title("Dizionario Hunspell (.dic con il suo .aff) o elenco di parole").add_filter("Dizionari", &["dic", "DIC", "txt", "TXT"]).pick_file();
                }
            });
            if dicts.is_empty() {
                ui.label(egui::RichText::new("Per controllare l'ortografia serve un dizionario: it_IT.dic e it_IT.aff (quelli di LibreOffice) o un elenco di parole. Si possono anche copiare nella cartella «dizionari» delle impostazioni.").weak().size(11.0));
            }
        });
        if let Some(p) = load {
            match spell::load_dict_file(&p) {
                Some(n) => {
                    crate::settings::remember_dict_path(&p);
                    self.eng.st.msg(format!("Dizionario «{n}» caricato."));
                }
                None => self.eng.st.msg(format!("«{}» non contiene parole.", p.display())),
            }
        }
        let doc = &mut self.eng.st.doc;
        let mut go_next = false;
        match act {
            Some("start") => {
                u.ts = sc::targets(doc, u.wh, &u.sel);
                u.cur = sc::Cursor::default();
                u.started = true;
                u.changed = 0;
                go_next = true;
            }
            Some("ignore") | Some("add") | Some("ignoreall") => {
                if let Some(h) = &u.hit {
                    match act {
                        Some("add") => spell::add_user_word(&h.word),
                        Some("ignoreall") => spell::ignore_word(&h.word),
                        _ => {}
                    }
                    u.cur = sc::after(&u.ts, h, h.b - h.a);
                }
                go_next = true;
            }
            Some("change") | Some("changeall") => {
                if let Some(h) = u.hit.clone() {
                    let new = u.change.clone();
                    self.eng.st.checkpoint("Ortografia");
                    let doc = &mut self.eng.st.doc;
                    let n = if act == Some("changeall") { sc::replace_all(doc, &u.ts, &h.word, &new) } else { usize::from(sc::replace(doc, &h, &new)) };
                    doc.touch();
                    u.changed += n;
                    u.cur = sc::after(&u.ts, &h, new.len());
                }
                go_next = true;
            }
            _ => {}
        }
        if go_next {
            u.hit = sc::next(&self.eng.st.doc, &u.ts, u.cur);
            match &u.hit {
                Some(h) => {
                    u.sugg = spell::suggest(&h.word, 8);
                    u.change = u.sugg.first().cloned().unwrap_or_else(|| h.word.clone());
                    self.eng.st.sel = vec![h.t.id];
                    if h.t.space != self.eng.st.doc.space {
                        self.eng.st.space_request = Some(h.t.space);
                    }
                    let ents = self.eng.st.doc.space_ents(h.t.space);
                    if let Some(e) = ents.iter().find(|e| e.id == h.t.id) {
                        let bb = self.eng.st.doc.entity_bbox(e);
                        if !bb.is_empty() {
                            let size = (bb.width().max(bb.height()) * 0.9).max(1.0);
                            self.eng.st.view_request = Some(ViewRequest::Window(BBox::from_pts(bb.center() - P2::new(size, size * 0.6), bb.center() + P2::new(size, size * 0.6))));
                        }
                    }
                }
                None => {
                    u.sugg.clear();
                    u.change.clear();
                    u.status = Some(if u.changed > 0 { format!("Controllo ortografico completato: {} parole cambiate.", u.changed) } else { "Controllo ortografico completato.".into() });
                    self.eng.st.msg(u.status.clone().unwrap_or_default());
                }
            }
        }
        if open {
            self.spell = Some(u);
        }
    }

    fn qat_window(&mut self, ctx: &egui::Context) {
        if !self.show_qat {
            return;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Personalizza barra di accesso rapido").open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(260.0, 40.0)).show(ctx, |ui| {
            for (id, label) in crate::settings::QAT_CHOICES {
                let mut on = self.qat.iter().any(|q| q == id);
                if ui.checkbox(&mut on, label).changed() {
                    if on {
                        self.qat.push(id.to_string());
                    } else {
                        self.qat.retain(|q| q != id);
                    }
                    changed = true;
                }
            }
            let extra: Vec<String> = self.qat.iter().filter(|q| !crate::settings::QAT_CHOICES.iter().any(|c| c.0 == q.as_str())).cloned().collect();
            if !extra.is_empty() {
                ui.separator();
                for q in extra {
                    ui.horizontal(|ui| {
                        ui.label(q.to_uppercase());
                        if ui.small_button("Togli").clicked() {
                            self.qat.retain(|x| *x != q);
                            changed = true;
                        }
                    });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Altri comandi:");
                ui.add(egui::TextEdit::singleline(&mut self.qat_new).desired_width(110.0).hint_text("es. OFFSET"));
                if ui.button("Aggiungi").clicked() {
                    let c = self.qat_new.trim().to_lowercase();
                    match gbcad_cmd::alias::lookup(&c) {
                        Some(name) if !self.qat.iter().any(|q| q == name) => {
                            self.qat.push(name.to_string());
                            self.qat_new.clear();
                            changed = true;
                        }
                        Some(_) => self.qat_new.clear(),
                        None => self.eng.st.msg(format!("Comando sconosciuto \"{}\".", self.qat_new.trim())),
                    }
                }
            });
            if ui.button("Ripristina la barra di partenza").clicked() {
                self.qat = crate::settings::QAT_DEFAULT.iter().map(|s| s.to_string()).collect();
                changed = true;
            }
        });
        if changed {
            if let Err(e) = crate::settings::save_qat(&self.qat) {
                self.eng.st.msg(format!("Barra non salvata: {e}"));
            }
        }
        if !open {
            self.show_qat = false;
        }
    }

    /// ALIASEDIT: alias personali, salvati in gbcad.pgp.
    fn alias_window(&mut self, ctx: &egui::Context) {
        let Some((list, na, nc, msg)) = &mut self.alias_edit else { return };
        let mut open = true;
        let (mut save, mut cancel) = (false, false);
        egui::Window::new("Alias personali dei comandi").open(&mut open).collapsible(false).resizable(false).default_width(420.0).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(egui::RichText::new("Valgono prima di quelli del programma, come il file acad.pgp di AutoCAD.").color(Color32::from_gray(190)));
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("alg").num_columns(3).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                    ui.label(egui::RichText::new("Alias").strong());
                    ui.label(egui::RichText::new("Comando").strong());
                    ui.label("");
                    ui.end_row();
                    let mut del = None;
                    for (i, (a, c)) in list.iter().enumerate() {
                        ui.label(egui::RichText::new(a).monospace().color(Color32::from_gray(230)));
                        let ok = gbcad_cmd::alias::lookup(c).is_some();
                        ui.label(if ok { egui::RichText::new(c.to_uppercase()).color(Color32::from_gray(230)) } else { egui::RichText::new(format!("{} (sconosciuto)", c.to_uppercase())).color(Color32::from_rgb(240, 150, 110)) });
                        if ui.small_button("Elimina").clicked() {
                            del = Some(i);
                        }
                        ui.end_row();
                    }
                    if let Some(i) = del {
                        list.remove(i);
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(na).desired_width(70.0).hint_text("alias"));
                ui.label("=");
                ui.add(egui::TextEdit::singleline(nc).desired_width(140.0).hint_text("comando"));
                if ui.button("Aggiungi").clicked() {
                    let a = na.trim().to_uppercase();
                    let c = nc.trim().trim_start_matches('*').to_string();
                    if a.is_empty() || a.contains(char::is_whitespace) || c.is_empty() {
                        *msg = "Scrivere un alias senza spazi e il comando.".into();
                    } else if gbcad_cmd::alias::lookup(&c).is_none() {
                        *msg = format!("Il comando «{c}» non esiste.");
                    } else {
                        list.retain(|(x, _)| *x != a);
                        list.push((a, c));
                        na.clear();
                        nc.clear();
                        msg.clear();
                    }
                }
            });
            if !msg.is_empty() {
                ui.colored_label(Color32::from_rgb(240, 150, 110), msg.as_str());
            }
            ui.separator();
            ui.horizontal(|ui| {
                save = ui.button("  Salva  ").clicked();
                cancel = ui.button("Annulla").clicked();
            });
        });
        if save {
            let l = list.clone();
            match crate::settings::save_aliases(&l) {
                Ok(p) => self.eng.st.msg(format!("{} alias personali salvati in {}.", l.len(), p.display())),
                Err(e) => self.eng.st.msg(format!("Alias in uso ma non salvati: {e}")),
            }
            self.eng.st.user_aliases = l;
        }
        if save || cancel || !open {
            self.alias_edit = None;
        }
    }

    fn switch_space(&mut self, s: Space) {
        if self.eng.st.doc.bedit.is_some() && s != Space::Model {
            self.eng.st.msg("Editor di blocchi aperto: i layout si aprono dopo CHIUDIBLOCCO.");
            return;
        }
        self.mspace = None;
        self.eng.cancel();
        self.eng.st.sel.clear();
        self.eng.st.doc.space = s;
        if !self.views.contains_key(&s) {
            self.fit_pending = true;
        }
    }

    /// La riga di comando: agganciata in basso (ridimensionabile trascinando il bordo), mobile in una
    /// finestrella sopra il disegno, oppure in una finestra separata da portare su un altro monitor.
    fn command_line(&mut self, ctx: &egui::Context) {
        if self.scr.cmd_hidden {
            return;
        }
        match self.scr.cmd {
            Place::Docked => {
                let frame = egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 2.0, bottom: 3.0 });
                let h = self.scr.cmd_height.clamp(30.0, (ctx.screen_rect().height() * 0.6).max(30.0));
                let r = egui::TopBottomPanel::bottom("cmdline").frame(frame).resizable(false).exact_height(h).show(ctx, |ui| self.cmd_body(ui)).response.rect;
                // il bordo superiore si trascina per avere più o meno righe di cronologia, come in AutoCAD
                let edge = Rect::from_min_max(egui::pos2(r.left(), r.top() - 3.0), egui::pos2(r.right(), r.top() + 3.0));
                let drag = egui::Area::new(egui::Id::new("cmdline_bordo")).order(egui::Order::Foreground).fixed_pos(edge.min).show(ctx, |ui| ui.allocate_response(edge.size(), Sense::drag())).inner;
                if drag.hovered() || drag.dragged() {
                    ctx.set_cursor_icon(CursorIcon::ResizeVertical);
                }
                if drag.dragged() {
                    self.scr.cmd_height = (h - drag.drag_delta().y).clamp(30.0, 500.0);
                }
                if drag.drag_stopped() {
                    self.scr.save();
                }
            }
            Place::Floating => {
                let mut open = true;
                let r = ctx.screen_rect();
                egui::Window::new(egui::RichText::new("Riga di comando").size(12.0))
                    .id(egui::Id::new("cmdline_mobile"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(true)
                    .default_size(egui::vec2((r.width() * 0.6).max(420.0), 96.0))
                    .default_pos(egui::pos2(r.width() * 0.2, r.bottom() - 190.0))
                    .show(ctx, |ui| self.cmd_body(ui));
                if !open {
                    self.screens_request("commandlinehide");
                }
            }
            Place::Outside => {
                let c = ctx.clone();
                let b = self.scr.builder(OUT_CMD);
                c.show_viewport_immediate(egui::ViewportId::from_hash_of("gbcad_cmd_out"), b, |vctx, _| {
                    // i tasti premuti in questa finestra (Invio, Esc, frecce, Tab) valgono per la riga di comando
                    self.cmd_keys(vctx);
                    egui::CentralPanel::default().frame(egui::Frame::central_panel(&vctx.style()).inner_margin(egui::Margin::symmetric(6.0, 3.0))).show(vctx, |ui| self.cmd_body(ui));
                    self.scr.track(OUT_CMD, vctx);
                    if vctx.input(|i| i.viewport().close_requested()) {
                        self.screens_request("cmdout");
                    }
                });
            }
        }
    }

    /// Il contenuto della riga di comando: la cronologia occupa tutto lo spazio sopra il prompt, senza
    /// righe vuote; i suggerimenti dei comandi compaiono in un elenco sopra il prompt, come in AutoCAD.
    fn cmd_body(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 1.0;
        let line_h = 24.0;
        let hist_h = (ui.available_height() - line_h).max(0.0);
        if hist_h >= 12.0 {
            egui::ScrollArea::vertical().max_height(hist_h).min_scrolled_height(hist_h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                let start = self.eng.st.log.len().saturating_sub(300);
                // poche righe: stanno in basso, attaccate al prompt, senza spazio vuoto in mezzo
                let row = ui.fonts(|f| f.row_height(&FontId::monospace(12.5))) + ui.spacing().item_spacing.y;
                ui.add_space((hist_h - row * (self.eng.st.log.len() - start) as f32 - 2.0).max(0.0));
                for l in &self.eng.st.log[start..] {
                    ui.label(egui::RichText::new(l).monospace().size(12.5).color(crate::ribbon::weak_text()));
                }
            });
        }
        let line = ui.horizontal(|ui| {
            // menu della riga di comando: dove metterla
            let mut place: Option<&'static str> = None;
            ui.menu_button(egui::RichText::new(">_").monospace().size(12.5).color(Color32::from_rgb(120, 170, 255)), |ui| {
                for (l, c, on) in [
                    ("Agganciata in basso", "dock", self.scr.cmd == Place::Docked),
                    ("Mobile (finestrella)", "cmdfloat", self.scr.cmd == Place::Floating),
                    ("In una finestra separata (altro monitor)", "cmdout", self.scr.cmd == Place::Outside),
                ] {
                    if ui.radio(on, l).clicked() {
                        place = Some(c);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Nascondi riga di comando (Ctrl+9)").clicked() {
                    place = Some("commandlinehide");
                    ui.close_menu();
                }
            })
            .response
            .on_hover_text("Personalizza: agganciata, mobile o su un altro monitor");
            if let Some(p) = place {
                if p == "dock" {
                    self.set_cmd_place(Place::Docked);
                } else {
                    self.screens_request(p);
                }
            }
            let pr = self.eng.st.prompt.clone();
            ui.label(egui::RichText::new(&pr.text).monospace().size(13.0));
            let mut kw_click: Option<String> = None;
            if !pr.keywords.is_empty() {
                ui.label("[");
                for (k, label) in &pr.keywords {
                    if ui.add(egui::Label::new(egui::RichText::new(label).monospace().color(Color32::from_rgb(110, 170, 255))).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        kw_click = Some(k.clone());
                    }
                }
                ui.label("]");
            }
            let te = egui::TextEdit::singleline(&mut self.cmd_input).id(egui::Id::new(CMD_ID)).font(FontId::monospace(13.5)).desired_width(f32::INFINITY).hint_text(if self.eng.is_idle() { "Digitare un comando" } else { "" });
            let r = ui.add(te);
            if ctx.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            if let Some(k) = kw_click {
                self.eng.submit(&k);
            }
        });
        // completamento automatico come in AutoCAD: elenco sopra il prompt
        if self.eng.is_idle() && !self.cmd_input.trim().is_empty() {
            let c = completions(&self.cmd_input);
            if !c.is_empty() {
                let at = line.response.rect.left_top() + egui::vec2(22.0, -2.0);
                egui::Area::new(egui::Id::new("cmd_completamento")).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(at).show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for a in c.iter().take(10) {
                            let d = alias::lookup(a).map(alias::description).unwrap_or("");
                            let t = egui::RichText::new(format!("{a:<14} {d}")).monospace().size(12.0);
                            if ui.add(egui::Button::new(t).frame(false)).clicked() {
                                self.cmd_input.clear();
                                self.cmd_hist.push(a.to_string());
                                self.eng.submit(a);
                            }
                        }
                    });
                });
            }
        }
    }

    fn set_cmd_place(&mut self, p: Place) {
        if self.scr.cmd == Place::Outside && p != Place::Outside {
            self.scr.closed(OUT_CMD);
        }
        self.scr.cmd = p;
        self.scr.cmd_hidden = false;
        self.scr.save();
    }

    /// Comandi e voci di menu che spostano riga di comando, palette e barre (anche su un altro monitor).
    fn screens_request(&mut self, p: &str) {
        let s = &mut self.scr;
        let flip = |cur: Place, to: Place| if cur == to { Place::Docked } else { to };
        let msg: String = match p {
            "barsout" => {
                // BARREFUORI: barre e palette insieme in finestre separate (come prima), di nuovo per riportarle
                let out = !(s.bars_out || s.props == Place::Outside || s.layers == Place::Outside);
                s.bars_out = out;
                s.props = if out { Place::Outside } else { Place::Docked };
                s.layers = s.props;
                if out {
                    self.show_props = true;
                    self.show_layers = true;
                }
                if out { "Barre degli strumenti, Proprietà e Livelli in finestre separate: trascinale sull'altro monitor (BARREFUORI di nuovo per riportarle)." } else { "Barre e palette di nuovo nella finestra principale." }.into()
            }
            "ribbout" => {
                s.ribbon_out = !s.ribbon_out;
                if s.ribbon_out { "Barra multifunzione in una finestra separata (NASTROFUORI di nuovo per riportarla)." } else { "Barra multifunzione di nuovo nella finestra principale." }.into()
            }
            "propsout" => {
                s.props = flip(s.props, Place::Outside);
                self.show_props = true;
                if s.props == Place::Outside { "Proprietà in una finestra separata: trascinala sull'altro monitor." } else { "Proprietà di nuovo nella finestra principale." }.into()
            }
            "layersout" => {
                s.layers = flip(s.layers, Place::Outside);
                self.show_layers = true;
                if s.layers == Place::Outside { "Livelli in una finestra separata: trascinala sull'altro monitor." } else { "Livelli di nuovo nella finestra principale." }.into()
            }
            "cmdout" => {
                s.cmd = flip(s.cmd, Place::Outside);
                s.cmd_hidden = false;
                if s.cmd == Place::Outside { "Riga di comando in una finestra separata: si può scrivere anche dalla finestra del disegno." } else { "Riga di comando di nuovo agganciata in basso." }.into()
            }
            "cmdfloat" => {
                s.cmd = flip(s.cmd, Place::Floating);
                s.cmd_hidden = false;
                if s.cmd == Place::Floating { "Riga di comando mobile: trascinala dal titolo (RIGACOMANDOMOBILE di nuovo per agganciarla)." } else { "Riga di comando agganciata in basso." }.into()
            }
            "commandline" => {
                s.cmd_hidden = false;
                "Riga di comando visibile.".into()
            }
            "commandlinehide" => {
                s.cmd_hidden = true;
                "Riga di comando nascosta: si può scrivere lo stesso, Ctrl+9 o COMMANDLINE per riportarla.".into()
            }
            "commandline_toggle" => {
                s.cmd_hidden = !s.cmd_hidden;
                String::new()
            }
            "twomonitors" => {
                let out = s.toggle_two_monitors();
                if out {
                    self.show_props = true;
                    self.show_layers = true;
                }
                if out { "Due monitor: barre, Proprietà, Livelli e riga di comando in finestre separate. Trascinale sull'altro monitor: la posizione resta per le prossime volte. DUEMONITOR di nuovo per riportarle." } else { "Barre, palette e riga di comando di nuovo nella finestra principale." }.into()
            }
            _ => String::new(),
        };
        let s = &mut self.scr;
        for (id, out) in [(OUT_CMD, s.cmd == Place::Outside), (OUT_PROPS, s.props == Place::Outside), (OUT_LAYERS, s.layers == Place::Outside), (OUT_BARS, s.bars_out), (OUT_RIBBON, s.ribbon_out)] {
            if !out {
                s.closed(id);
            }
        }
        s.save();
        if !msg.is_empty() {
            self.eng.st.msg(msg);
        }
    }

    /// Le palette Proprietà e Livelli: agganciate a destra, mobili sopra il disegno o in finestre separate.
    fn palettes(&mut self, ctx: &egui::Context) {
        if self.clean {
            return;
        }
        let docked = |shown: bool, p: Place| shown && p == Place::Docked;
        let (dp, dl) = (docked(self.show_props, self.scr.props), docked(self.show_layers, self.scr.layers));
        if dp || dl {
            egui::SidePanel::right("side").resizable(true).default_width(330.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if dp {
                        egui::CollapsingHeader::new("Proprietà").default_open(true).show(ui, |ui| {
                            self.palette_place(ui, 0);
                            panels::properties(ui, &mut self.eng)
                        });
                    }
                    if dl {
                        egui::CollapsingHeader::new("Gestione proprietà layer").default_open(true).show(ui, |ui| {
                            self.palette_place(ui, 1);
                            panels::layers(ui, &mut self.eng)
                        });
                    }
                });
            });
        }
        for k in 0..2 {
            let (shown, place, id, name) = if k == 0 { (self.show_props, self.scr.props, OUT_PROPS, "Proprietà") } else { (self.show_layers, self.scr.layers, OUT_LAYERS, "Gestione proprietà layer") };
            if !shown {
                continue;
            }
            match place {
                Place::Docked => {}
                Place::Floating => {
                    let mut open = true;
                    let r = ctx.screen_rect();
                    egui::Window::new(egui::RichText::new(name).size(12.0))
                        .id(egui::Id::new(("palette_mobile", id)))
                        .open(&mut open)
                        .collapsible(true)
                        .resizable(true)
                        .default_size(egui::vec2(330.0, 480.0))
                        .default_pos(egui::pos2(r.right() - 360.0 - 340.0 * k as f32, 190.0))
                        .show(ctx, |ui| {
                            self.palette_place(ui, k);
                            egui::ScrollArea::vertical().show(ui, |ui| if k == 0 { panels::properties(ui, &mut self.eng) } else { panels::layers(ui, &mut self.eng) });
                        });
                    if !open {
                        if k == 0 { self.show_props = false } else { self.show_layers = false }
                    }
                }
                Place::Outside => {
                    let c = ctx.clone();
                    let b = self.scr.builder(id);
                    c.show_viewport_immediate(egui::ViewportId::from_hash_of(("gbcad_out", id)), b, |vctx, _| {
                        egui::CentralPanel::default().show(vctx, |ui| {
                            self.palette_place(ui, k);
                            egui::ScrollArea::vertical().show(ui, |ui| if k == 0 { panels::properties(ui, &mut self.eng) } else { panels::layers(ui, &mut self.eng) });
                        });
                        self.scr.track(id, vctx);
                        if vctx.input(|i| i.viewport().close_requested()) {
                            // chiudendo la finestra la palette torna nella finestra principale
                            self.screens_request(if k == 0 { "propsout" } else { "layersout" });
                        }
                    });
                }
            }
        }
    }

    /// Riga in cima a una palette: agganciata, mobile o su un altro monitor.
    fn palette_place(&mut self, ui: &mut egui::Ui, k: usize) {
        let cur = if k == 0 { self.scr.props } else { self.scr.layers };
        let mut to = cur;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (p, l, tip) in [(Place::Docked, "Agganciata", "A destra nella finestra principale"), (Place::Floating, "Mobile", "Finestrella sopra il disegno"), (Place::Outside, "Altro monitor", "Finestra separata da trascinare sull'altro monitor")] {
                if ui.selectable_label(cur == p, egui::RichText::new(l).size(11.0)).on_hover_text(tip).clicked() {
                    to = p;
                }
            }
        });
        if to != cur {
            let id = if k == 0 { OUT_PROPS } else { OUT_LAYERS };
            if cur == Place::Outside {
                self.scr.closed(id);
            }
            if k == 0 { self.scr.props = to } else { self.scr.layers = to }
            self.scr.save();
        }
    }

    /* ---------------- area di disegno ---------------- */

    /// Misura dei tempi (GBCAD_BENCH=N): dopo 20 fotogrammi di riscaldamento, a ogni fotogramma la
    /// vista si sposta e si ingrandisce un poco, come con la rotella e il pan; alla fine scrive la
    /// durata media e mediana di un fotogramma ed esce.
    fn bench_step(&mut self, ctx: &egui::Context) {
        let Some((n, times, last, cpu)) = &mut self.bench else { return };
        let now = Instant::now();
        times.push(now.duration_since(*last).as_secs_f64() * 1000.0);
        *last = now;
        let i = times.len();
        if i == 1 {
            if let Some(t0) = crate::AVVIO.get() {
                eprintln!("GBCAD_BENCH primo fotogramma dopo {:.0} ms dall'avvio", t0.elapsed().as_secs_f64() * 1000.0);
            }
        }
        if i > 20 + *n {
            let mut t: Vec<f64> = times[21..].to_vec();
            let avg = t.iter().sum::<f64>() / t.len() as f64;
            t.sort_by(|a, b| a.total_cmp(b));
            let med = t[t.len() / 2];
            // tempo del programma (senza il disegno della scheda grafica e di egui)
            let c: Vec<f64> = cpu.iter().skip(20).copied().collect();
            let cavg = c.iter().sum::<f64>() / c.len().max(1) as f64;
            eprintln!("GBCAD_BENCH {} oggetti: {} fotogrammi, media {avg:.1} ms, mediana {med:.1} ms, {:.1} fps, GB-CAD {cavg:.1} ms per fotogramma (cache: {} costruzioni, ultima {:.0} ms)", self.eng.st.doc.model.len(), t.len(), 1000.0 / avg, self.dcache.builds, self.dcache.build_ms);
            std::process::exit(0);
        }
        if i == 20 {
            // GBCAD_BENCH_SEL=1: tutto selezionato (=2: e un comando SPOSTA aperto, oggetti tratteggiati)
            if let Some(k) = std::env::var("GBCAD_BENCH_SEL").ok().and_then(|z| z.parse::<u32>().ok()).filter(|k| *k > 0) {
                let ids: Vec<EntityId> = self.eng.st.doc.ents().iter().map(|e| e.id).collect();
                if k == 2 {
                    self.eng.submit("SPOSTA");
                }
                self.eng.add_to_selection(&ids);
            }
            // GBCAD_BENCH_ZOOM=k: si parte da uno zoom k volte più vicino della vista estesa
            if let Some(z) = std::env::var("GBCAD_BENCH_ZOOM").ok().and_then(|z| z.parse::<f64>().ok()) {
                let mut v = self.view();
                v.s *= z;
                self.set_view(v);
            }
        }
        if i > 20 {
            let mut v = self.view();
            let k = i as f64;
            // un po' di pan e uno zoom che va e viene
            v.c = v.c + P2::new(3.0 / v.s, 2.0 / v.s);
            v.s *= if (k / 15.0).floor() as i64 % 2 == 0 { 1.03 } else { 1.0 / 1.03 };
            self.set_view(v);
        }
        ctx.request_repaint();
    }

    /// Prepara le finestre affiancate del modello; true se ce ne sono più di una.
    fn prepare_tiles(&mut self, full: Rect) -> bool {
        let single = self.views.get(&Space::Model).copied().unwrap_or(View { c: P2::new(210.0, 148.5), s: 2.0 });
        let d = &mut self.eng.st.doc;
        if d.tiles.len() == 1 {
            // SINGOLA: la vista della finestra corrente diventa la vista unica
            let t = d.tiles[0];
            if t.h > 0.0 {
                self.views.insert(Space::Model, View { c: t.c, s: full.height().max(1.0) as f64 / t.h });
            }
            d.tiles.clear();
        }
        if d.tiles.len() < 2 {
            return false;
        }
        d.tile_active = d.tile_active.min(d.tiles.len() - 1);
        for t in d.tiles.iter_mut().filter(|t| t.h <= 0.0) {
            let ph = (t.ur.y - t.ll.y) * full.height().max(1.0) as f64;
            t.c = single.c;
            t.h = ph / single.s.max(1e-12);
        }
        self.tiled()
    }

    /// Le finestre non correnti: solo il disegno, con la griglia e l'icona UCS.
    fn draw_inactive_tiles(&self, ui: &egui::Ui) {
        let doc = &self.eng.st.doc;
        let style = render::Style { paper_white: false, lwt: self.eng.st.modes.lwt };
        let bg = if doc.bedit.is_some() { Color32::from_rgb(36, 43, 38) } else { Color32::from_rgb(33, 40, 48) };
        for j in (0..doc.tiles.len()).filter(|j| *j != doc.tile_active) {
            let r = self.tile_rect(j).shrink(1.0);
            let v = self.tile_view(j);
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, bg);
            if self.eng.st.modes.grid {
                render::draw_grid(&p, r, &v, self.eng.st.modes.grid_spacing, true, self.eng.st.ucs.origin, self.eng.st.ucs.angle);
            }
            let m = v.to_screen(r);
            self.dcache.paint(&p, doc, doc.ents(), &m, r, &style);
            render::draw_ucs_icon(&p, r, self.eng.st.ucs.angle, self.eng.st.ucs.is_world());
            ui.painter().rect_stroke(r.expand(1.0), 0.0, Stroke::new(1.0_f32, Color32::from_gray(120)));
        }
    }

    fn canvas_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let (mut rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            self.canvas_full = rect;
            self.canvas = rect;
            // finestre affiancate (FINESTRE): le nuove prendono la vista corrente, una sola torna vista unica
            let mut swallow = false;
            let tiled = self.prepare_tiles(rect);
            self.update_cache(ctx);
            if tiled {
                let hover = ctx.input(|i| i.pointer.hover_pos());
                if let Some(h) = hover.filter(|_| resp.clicked() || resp.secondary_clicked()) {
                    if let Some(j) = (0..self.eng.st.doc.tiles.len()).find(|j| self.tile_rect(*j).contains(h)) {
                        if j != self.eng.st.doc.tile_active {
                            // un clic in un'altra finestra la rende corrente e non fa altro, come in AutoCAD
                            self.eng.st.doc.tile_active = j;
                            swallow = true;
                        }
                    }
                }
                self.draw_inactive_tiles(ui);
                rect = self.tile_rect(self.eng.st.doc.tile_active).shrink(1.0);
                self.canvas = rect;
            }
            if self.fit_pending {
                self.fit_pending = false;
                self.zoom_extents();
                self.view_prev.clear();
            }
            if let Some(mut o) = self.orbit {
                if self.space() != Space::Model {
                    self.orbit = None;
                } else {
                    let painter = ui.painter_at(rect);
                    let (scroll, shift, mid) = ctx.input(|i| (i.raw_scroll_delta.y, i.modifiers.shift, i.pointer.middle_down()));
                    let want = self.eng.want();
                    let d = resp.drag_delta();
                    // come in AutoCAD: rotella premuta = pan, Maiusc + rotella premuta = orbita;
                    // il tasto sinistro trascinato fa orbitare, tranne quando un comando chiede di selezionare
                    // (allora disegna la finestra di selezione)
                    let boxing = self.box_start.is_some();
                    if resp.dragged_by(PointerButton::Middle) {
                        if shift {
                            o.orbit_by(d.x, d.y);
                        } else {
                            o.pan_by(d.x, d.y, rect);
                        }
                    } else if resp.dragged_by(PointerButton::Primary) && !boxing {
                        if shift || mid {
                            o.pan_by(d.x, d.y, rect);
                        } else {
                            o.orbit_by(d.x, d.y);
                        }
                    }
                    if resp.hovered() && scroll != 0.0 {
                        o.zoom_by(scroll / 50.0);
                    }
                    if resp.double_clicked_by(PointerButton::Middle) {
                        o = crate::view3d::Orbit { shaded: o.shaded, persp: o.persp, zscale: o.zscale, ..crate::view3d::Orbit::fit(&self.eng.st.doc) };
                    }
                    crate::view3d::draw(&painter, rect, &self.eng.st.doc, &o);
                    // cubo delle viste: un clic su una faccia o su un angolo cambia la vista
                    let lay = ui.layer_id();
                    let hov = ctx.input(|i| i.pointer.hover_pos()).filter(|h| ctx.layer_id_at(*h).is_none_or(|l| l == lay));
                    let on_cube = self.work_in_3d(ctx, &resp, &painter, rect, &o, hov, want, lay);
                    match crate::view3d::viewcube(&painter, rect, &o, if on_cube { hov } else { None }) {
                        Some(crate::view3d::CubeHit::View(yaw, pitch)) if resp.clicked() => {
                            o.yaw = yaw;
                            o.pitch = pitch;
                            ctx.request_repaint();
                        }
                        Some(crate::view3d::CubeHit::Home) if resp.clicked() => {
                            o = crate::view3d::Orbit { shaded: o.shaded, persp: o.persp, zscale: o.zscale, ..crate::view3d::Orbit::fit(&self.eng.st.doc) };
                            ctx.request_repaint();
                        }
                        Some(_) => ctx.request_repaint(),
                        None => {}
                    }
                    if resp.dragged() || scroll != 0.0 || hov.is_some() {
                        ctx.request_repaint();
                    }
                    self.orbit = Some(o);
                    return;
                }
            }
            let mut view = self.view();
            let painter = ui.painter_at(rect);
            let space = self.space();
            let paper = space != Space::Model;
            // sfondo
            if paper {
                painter.rect_filled(rect, 0.0, Color32::from_rgb(88, 92, 99));
                if let Space::Layout(i) = space {
                    let l = &self.eng.st.doc.layouts[i];
                    let m = view.to_screen(rect);
                    let r = Rect::from_two_pos(render::pos(&m, P2::ZERO), render::pos(&m, P2::new(l.paper_w, l.paper_h)));
                    painter.rect_filled(r.translate(egui::vec2(5.0, 5.0)), 0.0, Color32::from_black_alpha(90));
                    painter.rect_filled(r, 0.0, Color32::WHITE);
                    // margini di stampa
                    let mr = Rect::from_two_pos(render::pos(&m, P2::new(5.0, 5.0)), render::pos(&m, P2::new(l.paper_w - 5.0, l.paper_h - 5.0)));
                    render::dashed_rect(&painter, mr, Stroke::new(1.0_f32, Color32::from_gray(170)));
                }
            } else {
                // l'editor di blocchi ha uno sfondo diverso, così si vede dove si è
                let bg = if self.eng.st.doc.bedit.is_some() { Color32::from_rgb(36, 43, 38) } else { Color32::from_rgb(33, 40, 48) };
                painter.rect_filled(rect, 0.0, bg);
                if self.eng.st.modes.grid {
                    render::draw_grid(&painter, rect, &view, self.eng.st.modes.grid_spacing, true, self.eng.st.ucs.origin, self.eng.st.ucs.angle);
                }
            }

            // input del mouse
            let (hover, scroll, mid_down, mid_dbl, delta, shift) = ctx.input(|i| (i.pointer.hover_pos(), i.raw_scroll_delta.y, i.pointer.middle_down(), i.pointer.button_double_clicked(PointerButton::Middle), i.pointer.delta(), i.modifiers.shift));
            // sopra il disegno solo se non c'è una finestra (comandi, proprietà, dialoghi) sopra il cursore:
            // lì resta la freccia di sistema e il mirino non si disegna sotto la finestra
            let canvas_layer = ui.layer_id();
            // con un menu aperto (barra dei menu, tendine della barra multifunzione, menu contestuale)
            // sul disegno c'è la freccia, come in AutoCAD: il mirino non resta sotto il menu
            // e il clic che chiude il menu non arriva al disegno
            let popup_open = Self::menu_open(ctx);
            if ctx.input(|i| i.pointer.any_pressed()) {
                self.press_in_menu = popup_open;
            }
            let block_click = popup_open || self.press_in_menu;
            let inside = !popup_open && hover.is_some_and(|h| rect.contains(h) && ctx.layer_id_at(h).is_none_or(|l| l == canvas_layer));
            let vp_now = self.vp_affine();
            let in_vp = match (&vp_now, hover) {
                (Some((_, a, b)), Some(h)) => BBox::from_pts(*a, *b).contains(view.to_world(rect, h)),
                _ => false,
            };
            if in_vp && scroll.abs() > 0.0 {
                let pp = view.to_world(rect, hover.unwrap());
                self.vp_zoom_pan(Some(pp), 1.2f64.powf(scroll as f64 / 50.0), P2::ZERO);
            } else if in_vp && mid_down && (resp.hovered() || resp.dragged_by(PointerButton::Middle)) {
                self.vp_zoom_pan(None, 1.0, P2::new(delta.x as f64 / view.s, -delta.y as f64 / view.s));
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else if inside && scroll.abs() > 0.0 {
                let recent = self.last_wheel_push.map(|t| t.elapsed().as_secs_f32() < 0.8).unwrap_or(false);
                if !recent {
                    self.push_view();
                }
                self.last_wheel_push = Some(Instant::now());
                view.zoom_at(rect, hover.unwrap(), 1.2f64.powf(scroll as f64 / 50.0));
            }
            if !in_vp && (mid_down && resp.hovered() || (mid_down && resp.dragged_by(PointerButton::Middle))) {
                view.c = view.c - P2::new(delta.x as f64 / view.s, -delta.y as f64 / view.s);
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            self.set_view(view);
            if inside && mid_dbl {
                self.zoom_extents();
                view = self.view();
            }

            // immagini raster dello spazio visualizzato (le texture si caricano qui, prima di prendere il documento)
            let img_list: Vec<(String, [P2; 5])> = {
                let d = &self.eng.st.doc;
                let ents = match self.mspace {
                    Some((i, _)) => &d.layouts[i].entities,
                    None => d.ents(),
                };
                ents.iter().filter(|e| d.is_visible(e)).filter_map(|e| match &e.geom {
                    Geom::Image { path, .. } => gbcad_core::tess::image_frame(&e.geom).map(|f| (path.clone(), f)),
                    _ => None,
                }).collect()
            };
            let img_tex: Vec<(egui::TextureHandle, [P2; 5])> = img_list.into_iter().filter_map(|(p, f)| self.image_texture(ctx, &p).map(|t| (t, f))).collect();
            let m = view.to_screen(rect);
            let vp_now = self.vp_affine();
            let doc = &self.eng.st.doc;
            let style = render::Style { paper_white: paper, lwt: self.eng.st.modes.lwt };
            // con MSPAZIO si disegnano le entità del layout, ma si lavora nel modello
            let disp_ents: &Vec<Entity> = match self.mspace {
                Some((i, _)) => &doc.layouts[i].entities,
                None => doc.ents(),
            };

            // finestre di layout: il modello in scala dentro il foglio
            if paper {
                for e in disp_ents {
                    if let Geom::Viewport { c, w, h, view_c, view_h, on } = &e.geom {
                        let vr = Rect::from_two_pos(render::pos(&m, *c - P2::new(w / 2.0, h / 2.0)), render::pos(&m, *c + P2::new(w / 2.0, h / 2.0)));
                        if *on && vr.intersects(rect) {
                            let k = h / view_h.max(1e-12);
                            let vm = m.then_pre(Affine::translate(*c)).then_pre(Affine::scale(k, k)).then_pre(Affine::translate(-*view_c));
                            let vp = painter.with_clip_rect(vr.intersect(rect));
                            let frozen = doc.vp_frozen.get(&e.id);
                            doc.anno_vp.set(Some(view_h / h.max(1e-12)));
                            for me in &doc.model {
                                if frozen.is_some_and(|f| f.iter().any(|n| n.eq_ignore_ascii_case(&me.props.layer))) {
                                    continue;
                                }
                                render::draw_entity(&vp, doc, me, &vm, &style, None);
                            }
                            doc.anno_vp.set(None);
                        }
                        let active = self.mspace.map(|(_, id)| id == e.id).unwrap_or(false);
                        let stroke = if active { Stroke::new(3.0_f32, Color32::from_rgb(40, 110, 220)) } else { Stroke::new(1.0_f32, Color32::from_gray(90)) };
                        match doc.vp_clip_pts(e) {
                            // finestra sagomata: fuori dalla sagoma torna il foglio
                            Some(pts) => {
                                let sp: Vec<Pos2> = pts.iter().map(|q| render::pos(&m, *q)).collect();
                                if *on {
                                    render::mask_outside(&painter.with_clip_rect(vr.expand(1.0).intersect(rect)), vr.expand(1.0), &sp, Color32::WHITE);
                                }
                                painter.add(egui::Shape::closed_line(sp, stroke));
                            }
                            None => {
                                painter.rect_stroke(vr, 0.0, stroke);
                            }
                        }
                    }
                }
            }

            for (t, f) in &img_tex {
                let mut mesh = egui::Mesh::with_texture(t.id());
                for (k, (u, v)) in [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].into_iter().enumerate() {
                    mesh.vertices.push(egui::epaint::Vertex { pos: render::pos(&m, f[k]), uv: egui::pos2(u, v), color: Color32::WHITE });
                }
                mesh.indices = vec![0, 1, 2, 0, 2, 3];
                painter.add(egui::Shape::mesh(mesh));
            }
            if paper {
                for e in disp_ents {
                    if matches!(e.geom, Geom::Viewport { .. }) {
                        continue;
                    }
                    render::draw_entity(&painter, doc, e, &m, &style, None);
                }
            } else {
                self.dcache.paint(&painter, doc, disp_ents, &m, rect, &style);
            }
            // da qui in poi le coordinate sono quelle dello spazio in cui si lavora
            let (m, painter) = match &vp_now {
                Some((vm, a, b)) => {
                    let vr = Rect::from_two_pos(render::pos(&m, *a), render::pos(&m, *b));
                    (m.then_pre(*vm), painter.with_clip_rect(vr.intersect(rect)))
                }
                None => (m, painter),
            };
            let minv = m.invert().unwrap_or(Affine::IDENTITY);
            let to_world = |h: Pos2| minv.apply(P2::new(h.x as f64, h.y as f64));
            let px = m.scale_factor().max(1e-12);

            // cursore e snap
            let raw = hover.map(to_world).unwrap_or(self.cursor_world);
            let want = self.eng.want();
            let aperture = 9.0 / px;
            let picktol = (self.prefs.pickbox as f64 / 2.0) / px;
            // gli oggetti vicini al cursore, una volta sola per snap e scelta
            let in_model = self.space() == Space::Model;
            let cand = near_in(&self.dcache, &self.eng.st.doc, self.eng.st.modes.lwt, in_model, raw, aperture.max(picktol));
            let (eff, hit) = if self.grip.is_some() {
                // con un grip attivo lo snap ad oggetto vale come in un comando
                if let Some(h) = gbcad_core::snap::find_snap(doc, &cand, raw, aperture, &self.eng.st.modes.snap_modes, None).filter(|_| self.eng.st.modes.osnap) {
                    (h.p, Some(h))
                } else {
                    (self.eng.constrained(raw), None)
                }
            } else {
                self.eng.effective_point_among(raw, aperture, &cand)
            };
            self.snap_hit = hit;
            if inside {
                self.cursor_world = eff;
                self.eng.st.cursor = eff;
            }
            let hover_id = if inside && matches!(want, Want::Idle | Want::Selection | Want::Entity) && self.grip.is_none() { gbcad_core::snap::pick(doc, &cand, raw, picktol) } else { None };
            drop(cand);

            // confronto (CONFRONTADWG): il resto sbiadito, solo qui in verde, solo nell'altro in rosso, nuvole
            if let (Some(c), false) = (&self.eng.st.compare, paper) {
                let bg = if self.prefs.light { Color32::from_rgba_unmultiplied(255, 255, 255, 170) } else { Color32::from_rgba_unmultiplied(33, 40, 48, 170) };
                painter.rect_filled(rect, 0.0, bg);
                if c.show_a {
                    let set: std::collections::HashSet<gbcad_core::EntityId> = c.diff.only_a.iter().copied().collect();
                    for e in disp_ents.iter().filter(|e| set.contains(&e.id)) {
                        render::draw_entity(&painter, doc, e, &m, &style, Some((Color32::from_rgb(60, 200, 90), 2.0)));
                    }
                }
                if c.show_b {
                    for e in &c.diff.only_b {
                        render::draw_entity(&painter, &c.other, e, &m, &style, Some((Color32::from_rgb(235, 70, 60), 2.0)));
                    }
                }
                if c.show_clouds {
                    for (i, z) in c.diff.zones.iter().enumerate() {
                        let cl = Entity::new(Geom::Polyline { verts: gbcad_core::compare::cloud(z), closed: true, width: 0.0 });
                        let col = if c.cur == Some(i) { Color32::from_rgb(255, 220, 60) } else { Color32::from_rgb(220, 90, 220) };
                        render::draw_entity(&painter, doc, &cl, &m, &style, Some((col, if c.cur == Some(i) { 2.5 } else { 1.5 })));
                    }
                }
            }

            // campi: sfondo grigio come in AutoCAD (FIELDDISPLAY), solo a video
            if !doc.fields.is_empty() {
                let mut last = 0;
                for (id, _) in doc.fields.keys() {
                    if *id == last {
                        continue;
                    }
                    last = *id;
                    if let Some(e) = disp_ents.iter().find(|e| e.id == *id) {
                        let bb = doc.entity_bbox(e);
                        if !bb.is_empty() {
                            let r = Rect::from_two_pos(render::pos(&m, bb.min), render::pos(&m, bb.max)).expand(1.0);
                            if r.intersects(rect) {
                                painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(128, 128, 128, 70));
                            }
                        }
                    }
                }
            }

            // selezione evidenziata e grip
            let accent = Color32::from_rgb(90, 160, 255);
            // senza comando: blu pieno con i grip; durante un comando (COPIA, SPOSTA…): tratteggiati come in AutoCAD
            let in_cmd = !self.eng.is_idle();
            let sel_bg = if paper { Color32::WHITE } else if doc.bedit.is_some() { Color32::from_rgb(36, 43, 38) } else { Color32::from_rgb(33, 40, 48) };
            // selezioni grandi: dalla scheda grafica, tessellate una volta sola
            let sel_gpu = !paper && vp_now.is_none() && self.eng.st.sel.len() >= crate::display::sel_gpu_min() && self.scache.paint(&painter, doc, &self.eng.st.sel, &m, rect, view.c, accent, in_cmd);
            for id in self.eng.st.sel.iter().filter(|_| !sel_gpu) {
                if let Some(e) = doc.get(*id) {
                    if in_cmd {
                        render::draw_entity_dashed(&painter, doc, e, &m, accent, 2.0, sel_bg);
                    } else {
                        render::draw_entity(&painter, doc, e, &m, &style, Some((accent, 2.0)));
                    }
                }
            }
            if let Some(h) = hover_id {
                if let Some(e) = doc.get(h) {
                    render::draw_entity(&painter, doc, e, &m, &style, Some((Color32::from_rgba_unmultiplied(150, 200, 255, 160), 3.0)));
                }
            }
            let mut grip_under: Option<(EntityId, usize)> = None;
            if want == Want::Idle && self.eng.st.sel.len() <= 200 {
                for id in &self.eng.st.sel {
                    if let Some(e) = doc.get(*id) {
                        if doc.is_locked(e) {
                            continue;
                        }
                        let kinds = doc.grip_kinds(&e.geom);
                        for (gi, gp) in doc.grips(&e.geom).iter().enumerate() {
                            let sp = render::pos(&m, *gp);
                            let hot = self.grip == Some((*id, gi));
                            let near = hover.map(|h| (h - sp).length() < 6.0).unwrap_or(false);
                            if near {
                                grip_under = Some((*id, gi));
                            }
                            let col = if hot { Color32::from_rgb(255, 60, 60) } else if near { Color32::from_rgb(255, 140, 120) } else { Color32::from_rgb(40, 110, 255) };
                            let k = kinds.get(gi).copied().unwrap_or(' ');
                            if k == ' ' {
                                painter.rect_filled(Rect::from_center_size(sp, egui::vec2(8.0, 8.0)), 0.0, col);
                                painter.rect_stroke(Rect::from_center_size(sp, egui::vec2(8.0, 8.0)), 0.0, Stroke::new(1.0_f32, Color32::from_gray(230)));
                            } else {
                                // maniglie dinamiche in azzurro, come in AutoCAD: frecce, triangoli e il menu degli stati
                                let col = if hot || near { col } else { Color32::from_rgb(60, 200, 255) };
                                render::draw_dyn_grip(&painter, sp, k, col);
                            }
                        }
                    }
                }
            }

            // anteprima del comando o del grip
            let rubber = if paper { Color32::from_gray(60) } else { Color32::from_gray(215) };
            let mut previews = self.eng.preview(eff);
            if let Some((gid, gi)) = self.grip {
                if let Some(e) = doc.get(gid) {
                    previews.push(doc.move_grip(&e.geom, gi, eff));
                    let gp = doc.grips(&e.geom).get(gi).copied().unwrap_or(eff);
                    previews.push(Geom::Line { a: gp, b: eff });
                }
            }
            for g in &previews {
                let tmp = Entity::with_props(g.clone(), doc.current_props());
                render::draw_entity(&painter, doc, &tmp, &m, &style, Some((rubber, 1.0)));
            }

            // finestra di selezione
            if !matches!(want, Want::Idle | Want::Selection) {
                self.box_start = None;
            }
            if let (Some((_, sp)), Some(h)) = (self.box_start, hover) {
                let r = Rect::from_two_pos(sp, h);
                if h.x >= sp.x {
                    painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 110, 255, 45));
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_rgb(110, 150, 255)));
                } else {
                    painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 200, 90, 45));
                    render::dashed_rect(&painter, r, Stroke::new(1.0_f32, Color32::from_rgb(110, 230, 130)));
                }
            }

            if self.eng.st.vars.show_constraints && !doc.constraints.is_empty() {
                render::draw_constraint_bars(&painter, doc, &m);
            }
            render::draw_ucs_icon_at(&painter, rect, self.eng.st.ucs.angle, self.eng.st.ucs.is_world(), Some(render::pos(&m, self.eng.st.ucs.origin)));
            if let Some(bd) = &self.eng.st.doc.bedit {
                // il punto base del blocco, sempre sopra il disegno
                let q = render::pos(&m, bd.base);
                let c = Color32::from_rgb(226, 163, 59);
                painter.line_segment([q - egui::vec2(11.0, 0.0), q + egui::vec2(11.0, 0.0)], Stroke::new(1.6_f32, c));
                painter.line_segment([q - egui::vec2(0.0, 11.0), q + egui::vec2(0.0, 11.0)], Stroke::new(1.6_f32, c));
                painter.circle_filled(q, 4.0, c);
                painter.text(q + egui::vec2(14.0, -4.0), egui::Align2::LEFT_BOTTOM, "punto base", FontId::proportional(11.0), c);
                if let Some(d) = &bd.dynamic {
                    // i tagli degli allungamenti e gli assi di ribaltamento, tratteggiati
                    let bb = self.eng.st.doc.extents(Space::Model);
                    let (y0, y1, x0, x1) = if bb.is_empty() { (bd.base.y - 10.0, bd.base.y + 10.0, bd.base.x - 10.0, bd.base.x + 10.0) } else { (bb.min.y, bb.max.y, bb.min.x, bb.max.x) };
                    let cy = Color32::from_rgb(60, 200, 255);
                    // le scritte degli allungamenti in cima/a destra, quelle dei ribaltamenti in fondo/a sinistra
                    for (x, lab, top) in [(d.sx, "allunga X", true), (d.fx, "ribalta", false)] {
                        if let Some(x) = x {
                            let (a, b) = (render::pos(&m, P2::new(x, y0)), render::pos(&m, P2::new(x, y1)));
                            render::dashed_line(&painter, a, b, Stroke::new(1.0_f32, cy));
                            if top {
                                painter.text(b + egui::vec2(3.0, -2.0), egui::Align2::LEFT_BOTTOM, lab, FontId::proportional(11.0), cy);
                            } else {
                                painter.text(a + egui::vec2(3.0, 2.0), egui::Align2::LEFT_TOP, lab, FontId::proportional(11.0), cy);
                            }
                        }
                    }
                    for (y, lab, right) in [(d.sy, "allunga Y", true), (d.fy, "ribalta", false)] {
                        if let Some(y) = y {
                            let (a, b) = (render::pos(&m, P2::new(x0, y)), render::pos(&m, P2::new(x1, y)));
                            render::dashed_line(&painter, a, b, Stroke::new(1.0_f32, cy));
                            if right {
                                painter.text(b + egui::vec2(3.0, -2.0), egui::Align2::LEFT_BOTTOM, lab, FontId::proportional(11.0), cy);
                            } else {
                                painter.text(a + egui::vec2(-3.0, -2.0), egui::Align2::RIGHT_BOTTOM, lab, FontId::proportional(11.0), cy);
                            }
                        }
                    }
                    render::draw_block_params(&painter, &m, d);
                }
                painter.text(rect.left_top() + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, format!("Editor di blocchi: {}", bd.name), FontId::proportional(13.0), Color32::from_rgb(150, 220, 160));
            }

            // mirino
            if let (true, Some(h)) = (inside, hover) {
                ctx.set_cursor_icon(CursorIcon::None);
                let pf = &self.prefs;
                let cc = pf.cursor_rgb(paper);
                let pointing = hit.is_some() || want == Want::Point || want == Want::Value;
                let sp = if pointing { render::pos(&m, eff) } else { h };
                let idle = want == Want::Idle && self.grip.is_none();
                // CURSORSIZE: percentuale dello schermo (100 = a tutto schermo)
                let (ax, ay) = (pf.cursor_size / 100.0 * rect.width(), pf.cursor_size / 100.0 * rect.height());
                let (ax, ay) = if pf.cursor_size >= 100.0 { (rect.width() * 2.0, rect.height() * 2.0) } else { (ax.max(8.0), ay.max(8.0)) };
                // «Selezionare oggetti» / «Selezionare oggetto»: solo il quadratino di selezione, come in AutoCAD
                let picking_objects = matches!(want, Want::Selection | Want::Entity) && self.grip.is_none() && hit.is_none();
                if !(idle && pf.idle == crate::prefs::IdleCursor::Box) && !picking_objects {
                    let clip = painter.with_clip_rect(rect);
                    clip.line_segment([sp - egui::vec2(ax, 0.0), sp + egui::vec2(ax, 0.0)], Stroke::new(1.0_f32, cc));
                    clip.line_segment([sp - egui::vec2(0.0, ay), sp + egui::vec2(0.0, ay)], Stroke::new(1.0_f32, cc));
                }
                let selecting = matches!(want, Want::Selection | Want::Entity) || (idle && pf.idle != crate::prefs::IdleCursor::Cross);
                if selecting && self.grip.is_none() {
                    painter.rect_stroke(Rect::from_center_size(h, egui::vec2(pf.pickbox, pf.pickbox)), 0.0, Stroke::new(1.0_f32, cc));
                } else if pointing && pf.aperture > 0.0 {
                    painter.rect_stroke(Rect::from_center_size(sp, egui::vec2(pf.aperture, pf.aperture)), 0.0, Stroke::new(1.0_f32, cc));
                }
                if let Some(sh) = hit {
                    let at = render::pos(&m, sh.p);
                    render::draw_snap_marker(&painter, at, sh.kind);
                    painter.text(at + egui::vec2(12.0, 14.0), egui::Align2::LEFT_TOP, sh.kind.label(), FontId::proportional(12.0), Color32::from_rgb(255, 230, 120));
                }
                // input dinamico (F12): prompt, distanza e angolo, e quello che si sta scrivendo, vicino al cursore
                if self.eng.st.modes.dyn_input && self.grip.is_none() {
                    let pr = self.eng.st.doc.header.luprec.clamp(0, 8) as usize;
                    let mut t = if self.eng.is_idle() {
                        let u = self.eng.st.ucs.to_ucs(eff);
                        format!("{:.pr$}, {:.pr$}", u.x, u.y)
                    } else {
                        self.eng.st.prompt.text.trim_end_matches(':').to_string()
                    };
                    if let (false, Some(b)) = (self.eng.is_idle(), self.eng.st.prompt.base) {
                        let d = eff - b;
                        t = format!("{t}\n{:.pr$} < {:.1}°", d.len(), geom::deg(geom::norm_ang(d.angle())));
                    }
                    if !self.cmd_input.is_empty() {
                        t = if self.eng.is_idle() { format!("{}|", self.cmd_input) } else { format!("{t}\n> {}|", self.cmd_input) };
                    }
                    let gal = painter.layout_no_wrap(t, FontId::proportional(12.0), Color32::from_gray(20));
                    let tp = h + egui::vec2(18.0, 18.0);
                    let br = Rect::from_min_size(tp, gal.size() + egui::vec2(8.0, 4.0));
                    painter.rect_filled(br, 2.0, Color32::from_rgba_unmultiplied(235, 235, 215, 230));
                    painter.galley(tp + egui::vec2(4.0, 2.0), gal, Color32::BLACK);
                }
            }

            if tiled {
                ui.painter().rect_stroke(rect.expand(1.0), 0.0, Stroke::new(2.0_f32, Color32::from_rgb(70, 140, 235)));
                // fuori dalla finestra corrente i clic non arrivano al comando (tranne la fine di una finestra di selezione)
                if swallow || (hover.is_some_and(|h| !rect.contains(h)) && self.box_start.is_none()) {
                    return;
                }
            }

            // clic
            let (lwt, model) = (self.eng.st.modes.lwt, self.space() == Space::Model);
            let picked_at = |p: P2| gbcad_core::snap::pick(&self.eng.st.doc, &near_in(&self.dcache, &self.eng.st.doc, lwt, model, p, picktol), p, picktol);
            if !block_click && resp.clicked_by(PointerButton::Primary) {
                if let Some((gid, gi)) = self.grip.take() {
                    if let Some(e) = self.eng.st.doc.get(gid).cloned() {
                        self.eng.st.checkpoint("Modifica con i grip");
                        let before = self.eng.constrained_snapshot();
                        let ng = self.eng.st.doc.move_grip(&e.geom, gi, eff);
                        self.eng.st.doc.get_mut(gid).unwrap().geom = ng;
                        self.eng.resolve_constraints(before);
                    }
                } else {
                    match want {
                        Want::Point | Want::Value => self.eng.click(eff, None),
                        Want::Entity => {
                            let id = picked_at(raw);
                            self.eng.click(raw, id);
                        }
                        Want::Idle | Want::Selection => {
                            let menu = grip_under.filter(|_| want == Want::Idle && self.box_start.is_none()).and_then(|(id, gi)| {
                                let e = self.eng.st.doc.get(id)?;
                                self.eng.st.doc.dyn_grip_menu(&e.geom, gi).map(|(n, o, c)| (id, gi, n, o, c))
                            });
                            if let (Some((id, gi, n, o, c)), Some(h)) = (menu, hover) {
                                self.dyn_menu = Some((id, gi, h, n, o, c));
                                self.dyn_menu_frame = ui.ctx().cumulative_pass_nr();
                            } else if want == Want::Idle && grip_under.is_some() && self.box_start.is_none() {
                                self.grip = grip_under;
                                self.eng.st.msg("** STIRA ** Specificare punto di stiramento (Esc per annullare):");
                            } else if let Some((sw, _)) = self.box_start.take() {
                                self.finish_box(sw, raw, hover.map(|h| h.x < view_screen_x(&m, sw)).unwrap_or(false));
                            } else if let Some(id) = hover_id.or_else(|| picked_at(raw)) {
                                if shift {
                                    self.eng.remove_from_selection(&[id]);
                                } else {
                                    self.eng.add_to_selection(&[id]);
                                }
                            } else if let Some(h) = hover {
                                self.box_start = Some((raw, h));
                            }
                        }
                        Want::Text => {}
                    }
                }
            }
            // doppio clic su un oggetto: testo e quote si modificano, gli altri aprono le Proprietà
            // doppio clic dentro una finestra del layout: MSPAZIO; fuori dalla finestra attiva: PSPAZIO
            let paper_pt = hover.map(|h| view.to_world(rect, h));
            let mut ms_switch: Option<Option<(usize, EntityId)>> = None;
            if resp.double_clicked_by(PointerButton::Primary) && want == Want::Idle {
                if let (Some(pp), Space::Layout(li)) = (paper_pt, self.space()) {
                    if let Some((_, a, b)) = &vp_now {
                        if !BBox::from_pts(*a, *b).contains(pp) {
                            ms_switch = Some(None);
                        }
                    } else {
                        let hit = self.eng.st.doc.layouts[li].entities.iter().find(|e| match &e.geom {
                            Geom::Viewport { c, w, h, on: true, .. } => BBox::from_pts(*c - P2::new(w / 2.0, h / 2.0), *c + P2::new(w / 2.0, h / 2.0)).contains(pp),
                            _ => false,
                        });
                        // si entra solo se il doppio clic non è su un oggetto di carta
                        let on_paper_obj = gbcad_core::snap::pick(&self.eng.st.doc, self.eng.st.doc.ents(), pp, picktol).map(|id| !matches!(self.eng.st.doc.get(id).map(|e| &e.geom), Some(Geom::Viewport { .. }))).unwrap_or(false);
                        if let (Some(v), false) = (hit, on_paper_obj) {
                            ms_switch = Some(Some((li, v.id)));
                        }
                    }
                }
            }
            if let Some(sw) = ms_switch {
                self.box_start = None;
                match sw {
                    Some((li, id)) => self.enter_mspace(li, id),
                    None => self.exit_mspace(),
                }
            } else if resp.double_clicked_by(PointerButton::Primary) && want == Want::Idle {
                if let Some(id) = gbcad_core::snap::pick(&self.eng.st.doc, &self.near(raw, picktol), raw, picktol) {
                    self.box_start = None;
                    let is_text = matches!(self.eng.st.doc.get(id).map(|e| &e.geom), Some(Geom::Text { .. } | Geom::MText { .. } | Geom::Dim { .. }));
                    self.eng.st.sel = vec![id];
                    if is_text {
                        self.run("textedit");
                    } else {
                        self.show_props = true;
                    }
                }
            }
            if !block_click && resp.drag_started_by(PointerButton::Primary) && matches!(want, Want::Idle | Want::Selection) && self.box_start.is_none() && self.grip.is_none() {
                if let Some(o) = ctx.input(|i| i.pointer.press_origin()) {
                    self.box_start = Some((to_world(o), o));
                }
            }
            if resp.drag_stopped_by(PointerButton::Primary) {
                if let Some((sw, sp)) = self.box_start.take() {
                    let cur = hover.unwrap_or(sp);
                    if (cur - sp).length() > 4.0 {
                        self.finish_box(sw, raw, cur.x < sp.x);
                    }
                }
            }
            if !block_click && resp.clicked_by(PointerButton::Secondary) {
                let pl_grip = grip_under.filter(|(id, _)| self.eng.is_idle() && matches!(self.eng.st.doc.get(*id).map(|e| &e.geom), Some(Geom::Polyline { .. })));
                if self.grip.is_some() {
                    self.grip = None;
                } else if let (Some((id, gi)), Some(h)) = (pl_grip, hover) {
                    self.grip_menu = Some((h, id, gi));
                } else {
                    use crate::prefs::RcAct;
                    let a = if !self.eng.is_idle() { self.prefs.rc_cmd } else if self.eng.st.sel.is_empty() { self.prefs.rc_none } else { self.prefs.rc_sel };
                    match a {
                        RcAct::Menu => self.rc_menu = hover,
                        RcAct::Last | RcAct::Enter => self.eng.enter(),
                        RcAct::Props => self.show_props = true,
                        RcAct::Esc => {
                            self.box_start = None;
                            self.eng.cancel();
                        }
                        RcAct::Nothing => {}
                    }
                }
            }
        });
    }

    /// Lavoro nella vista 3D, come nelle viste 3D di AutoCAD: il mirino segue il piano XY,
    /// i clic danno punti (con lo snap sui vertici e sugli estremi) e scelgono gli oggetti,
    /// la finestra di selezione funziona anche qui. Torna vero se il cursore è sul cubo delle viste.
    #[allow(clippy::too_many_arguments)]
    fn work_in_3d(&mut self, ctx: &egui::Context, resp: &egui::Response, painter: &egui::Painter, rect: Rect, o: &crate::view3d::Orbit, hov: Option<Pos2>, want: Want, lay: egui::LayerId) -> bool {
        let _ = lay;
        let popup_open = Self::menu_open(ctx);
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.press_in_menu = popup_open;
        }
        let block_click = popup_open || self.press_in_menu;
        // il cubo delle viste in alto a destra ha la precedenza
        let cube = Rect::from_center_size(rect.right_top() + egui::vec2(-72.0, 72.0), egui::vec2(150.0, 150.0));
        let Some(h) = hov.filter(|h| rect.contains(*h) && !popup_open) else { return false };
        if cube.contains(h) && self.box_start.is_none() {
            return true;
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        let picktol = (self.prefs.pickbox as f32 / 2.0).max(3.0);
        let doc = &self.eng.st.doc;
        let accent = Color32::from_rgb(90, 160, 255);
        // oggetti selezionati
        for id in &self.eng.st.sel {
            if let Some(e) = doc.get(*id) {
                crate::view3d::highlight(painter, rect, doc, o, e, Stroke::new(2.0_f32, accent));
            }
        }
        // punto sotto il cursore: snap sui vertici, altrimenti il piano XY
        let wants_point = matches!(want, Want::Point | Want::Value);
        let mut snap_sp = None;
        let mut eff = None;
        if wants_point && self.eng.st.modes.osnap {
            if let Some((q, sp)) = crate::view3d::snap(doc, o, rect, h, 10.0) {
                eff = Some(q);
                snap_sp = Some(sp);
            }
        }
        if eff.is_none() {
            eff = o.ground(h, rect).map(|q| if wants_point { self.eng.constrained(q) } else { q });
        }
        if let Some(q) = eff {
            self.cursor_world = q;
            self.eng.st.cursor = q;
        }
        let selecting = matches!(want, Want::Idle | Want::Selection | Want::Entity);
        let hover_id = if selecting && self.box_start.is_none() { crate::view3d::pick(doc, o, rect, h, picktol) } else { None };
        if let Some(e) = hover_id.and_then(|id| doc.get(id)) {
            crate::view3d::highlight(painter, rect, doc, o, e, Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(150, 200, 255, 170)));
        }
        // anteprima del comando (elastico) sul piano XY
        if let Some(q) = eff {
            for g in self.eng.preview(q) {
                crate::view3d::draw_flat(painter, rect, o, &g, Stroke::new(1.0_f32, Color32::from_rgb(230, 230, 230)));
            }
        }
        // mirino 3D: i due bracci seguono gli assi X (rosso) e Y (verde) del piano, come in AutoCAD
        ctx.set_cursor_icon(CursorIcon::None);
        let at = snap_sp.or_else(|| eff.and_then(|q| o.project([q.x, q.y, 0.0], rect).map(|s| s.0))).unwrap_or(h);
        if want != Want::Selection && want != Want::Entity {
            let arm = 40.0 + 0.04 * rect.width();
            if let Some((_, ax, ay)) = eff.and_then(|q| o.axes_at(q, rect)) {
                painter.line_segment([at - ax * arm, at + ax * arm], Stroke::new(1.0_f32, Color32::from_rgb(230, 90, 90)));
                painter.line_segment([at - ay * arm, at + ay * arm], Stroke::new(1.0_f32, Color32::from_rgb(110, 210, 110)));
            } else {
                painter.line_segment([at - egui::vec2(arm, 0.0), at + egui::vec2(arm, 0.0)], Stroke::new(1.0_f32, Color32::from_gray(220)));
                painter.line_segment([at - egui::vec2(0.0, arm), at + egui::vec2(0.0, arm)], Stroke::new(1.0_f32, Color32::from_gray(220)));
            }
        }
        if !wants_point {
            let b = Rect::from_center_size(h, egui::vec2(picktol * 2.0, picktol * 2.0));
            painter.rect_stroke(b, 0.0, Stroke::new(1.0_f32, Color32::from_gray(230)));
        }
        if let Some(sp) = snap_sp {
            painter.rect_stroke(Rect::from_center_size(sp, egui::vec2(11.0, 11.0)), 0.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 200, 40)));
        }
        if let Some(q) = eff.filter(|_| wants_point) {
            painter.text(h + egui::vec2(18.0, 18.0), egui::Align2::LEFT_TOP, format!("{:.4}, {:.4}", q.x, q.y), egui::FontId::proportional(12.0), Color32::from_gray(225));
        }
        // finestra di selezione: blu da sinistra a destra (finestra), verde da destra a sinistra (interseca)
        if let Some((_, sp)) = self.box_start {
            let r = Rect::from_two_pos(sp, h);
            let crossing = h.x < sp.x;
            let (fill, edge) = if crossing { (Color32::from_rgba_unmultiplied(60, 160, 60, 50), Color32::from_rgb(90, 200, 90)) } else { (Color32::from_rgba_unmultiplied(60, 100, 200, 50), Color32::from_rgb(90, 140, 255)) };
            painter.rect_filled(r, 0.0, fill);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, edge));
        }
        let finish_box = |s: &mut Self, sp: Pos2, cur: Pos2| {
            let ids = crate::view3d::select_box(&s.eng.st.doc, o, rect, Rect::from_two_pos(sp, cur), cur.x < sp.x);
            if s.eng.want() == Want::Selection {
                s.eng.st.msg(format!("{} trovati", ids.len()));
            }
            s.eng.add_to_selection(&ids);
        };
        if !block_click && resp.drag_started_by(PointerButton::Primary) && want == Want::Selection && self.box_start.is_none() && !shift {
            if let Some(po) = ctx.input(|i| i.pointer.press_origin()) {
                self.box_start = Some((eff.unwrap_or(P2::ZERO), po));
            }
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            if let Some((_, sp)) = self.box_start.take() {
                if (h - sp).length() > 4.0 {
                    finish_box(self, sp, h);
                }
            }
        }
        if !block_click && resp.clicked_by(PointerButton::Primary) {
            match want {
                Want::Point | Want::Value => {
                    if let Some(q) = eff {
                        self.eng.click(q, None);
                    }
                }
                Want::Entity => self.eng.click(eff.unwrap_or(P2::ZERO), hover_id),
                Want::Idle | Want::Selection => {
                    if let Some((_, sp)) = self.box_start.take() {
                        finish_box(self, sp, h);
                    } else if let Some(id) = hover_id {
                        if shift {
                            self.eng.remove_from_selection(&[id]);
                        } else {
                            self.eng.add_to_selection(&[id]);
                        }
                    } else if want == Want::Selection {
                        self.box_start = Some((eff.unwrap_or(P2::ZERO), h));
                    } else if !shift {
                        // clic nel vuoto senza comando: si deseleziona, come in AutoCAD
                        self.eng.st.sel.clear();
                    }
                }
                Want::Text => {}
            }
        }
        // tasto destro: come nel disegno 2D (Invio durante un comando, secondo le Opzioni)
        if !block_click && resp.clicked_by(PointerButton::Secondary) && !self.eng.is_idle() {
            use crate::prefs::RcAct;
            match self.prefs.rc_cmd {
                RcAct::Esc => {
                    self.box_start = None;
                    self.eng.cancel();
                }
                RcAct::Nothing => {}
                RcAct::Menu => self.rc_menu = Some(h),
                _ => self.eng.enter(),
            }
        }
        false
    }

    /// Menu di scelta rapida del tasto destro, come in AutoCAD.
    /// C'è un menu aperto? Menu, tendine e menu contestuali stanno nel livello Foreground
    /// (le finestre in Middle, i suggerimenti in Tooltip).
    fn menu_open(ctx: &egui::Context) -> bool {
        // il bordo per ridimensionare la riga di comando è un'area sempre visibile in primo piano:
        // non è un menu, altrimenti il disegno non riceverebbe mai i clic
        let bordo = egui::Id::new("cmdline_bordo");
        ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Foreground && l.id != bordo))
    }

    /// Menu del grip di una polilinea, come i grip multifunzione di AutoCAD.
    fn grip_menu_ui(&mut self, ctx: &egui::Context) {
        let Some((at, id, gi)) = self.grip_menu else { return };
        let Some(Geom::Polyline { verts, closed, .. }) = self.eng.st.doc.get(id).map(|e| e.geom.clone()) else {
            self.grip_menu = None;
            return;
        };
        let n = verts.len();
        let segs = gbcad_core::grips::pline_segs(n, closed);
        // grip di vertice o di metà segmento
        let (vertex, seg) = if gi < n { (Some(gi), None) } else { (None, Some(gi - n)) };
        let mut go: Option<&str> = None;
        let area = egui::Area::new(egui::Id::new("grip_menu")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(170.0);
                if ui.button(if vertex.is_some() { "Stira vertice" } else { "Stira" }).clicked() {
                    go = Some("stretch");
                }
                if ui.add_enabled(segs > 0, egui::Button::new("Aggiungi vertice")).clicked() {
                    go = Some("add");
                }
                if vertex.is_some() && ui.add_enabled(n > if closed { 3 } else { 2 }, egui::Button::new("Rimuovi vertice")).clicked() {
                    go = Some("remove");
                }
                if let Some(j) = seg {
                    if verts[j].bulge == 0.0 {
                        if ui.button("Converti in arco").clicked() {
                            go = Some("arc");
                        }
                    } else if ui.button("Converti in linea").clicked() {
                        go = Some("line");
                    }
                }
            });
        });
        let close = area.response.clicked_elsewhere() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let g = self.eng.st.doc.get(id).map(|e| e.geom.clone()).unwrap();
        let set = |app: &mut App, label: &str, ng: Geom| {
            app.eng.st.checkpoint(label);
            if let Some(e) = app.eng.st.doc.get_mut(id) {
                e.geom = ng;
            }
        };
        match go {
            Some("stretch") => {
                self.grip = Some((id, gi));
                self.eng.st.msg("** STIRA ** Specificare punto di stiramento (Esc per annullare):");
            }
            Some("add") => {
                // dopo il vertice (o a metà del segmento): il nuovo vertice segue il puntatore
                let after = vertex.map(|v| if v < segs { v } else { v - 1 }).or(seg).unwrap_or(0);
                let m = gbcad_core::grips::seg_mid(&verts[after], verts[(after + 1) % n].p);
                set(self, "Aggiungi vertice", gbcad_core::grips::pline_add_vertex(&g, after, m));
                self.grip = Some((id, after + 1));
                self.eng.st.msg("** AGGIUNGI VERTICE ** Specificare il nuovo vertice:");
            }
            Some("remove") => {
                if let Some(ng) = vertex.and_then(|v| gbcad_core::grips::pline_remove_vertex(&g, v)) {
                    set(self, "Rimuovi vertice", ng);
                    self.eng.st.msg("Vertice rimosso.");
                }
            }
            Some("arc") => {
                let j = seg.unwrap_or(0);
                set(self, "Converti in arco", gbcad_core::grips::pline_set_bulge(&g, j, 0.4));
                // il grip a metà arco segue il puntatore
                self.grip = Some((id, n + j));
                self.eng.st.msg("** CONVERTI IN ARCO ** Specificare il punto medio dell'arco:");
            }
            Some("line") => {
                set(self, "Converti in linea", gbcad_core::grips::pline_set_bulge(&g, seg.unwrap_or(0), 0.0));
            }
            _ => {}
        }
        if go.is_some() || close {
            self.grip_menu = None;
        }
    }

    fn rc_menu_ui(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rc_menu else { return };
        let mut go: Option<&str> = None;
        let mut close = false;
        let idle = self.eng.is_idle();
        let has_sel = !self.eng.st.sel.is_empty();
        let last = self.eng.last_cmd;
        let area = egui::Area::new(egui::Id::new("rc_menu")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(190.0);
                let mut b = |ui: &mut egui::Ui, l: &str, c: &'static str| {
                    if ui.button(l).clicked() {
                        go = Some(c);
                    }
                };
                if !idle {
                    b(ui, "Invio", "__enter");
                    b(ui, "Annulla", "__esc");
                    ui.separator();
                } else if let Some(l) = last {
                    let lab = format!("Ripeti {}", alias::COMMANDS.iter().find(|c| c.0 == l).map(|c| c.2[0]).unwrap_or(l));
                    b(ui, &lab, l);
                    ui.separator();
                }
                if idle && has_sel {
                    for (l, c) in [("Cancella", "erase"), ("Sposta", "move"), ("Copia selezione", "copy"), ("Scala", "scale"), ("Ruota", "rotate"), ("Specchio", "mirror")] {
                        b(ui, l, c);
                    }
                    let pl = self.eng.st.sel.iter().filter_map(|i| self.eng.st.doc.get(*i)).any(|e| matches!(e.geom, Geom::Polyline { .. }));
                    if pl {
                        b(ui, "Modifica polilinea", "pedit");
                    }
                    ui.separator();
                    b(ui, "Deseleziona tutto", "__desel");
                    b(ui, "Proprietà", "properties");
                    ui.separator();
                }
                b(ui, "Annulla ultima azione", "undo");
                b(ui, "Zoom estensioni", "zoomext");
                b(ui, "Selezione rapida…", "qselect");
                ui.separator();
                b(ui, "Opzioni…", "options");
            });
        });
        if area.response.clicked_elsewhere() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if let Some(c) = go {
            close = true;
            match c {
                "__enter" => self.eng.enter(),
                "__esc" => self.eng.cancel(),
                "__desel" => self.eng.st.sel.clear(),
                c => self.eng.run(c),
            }
        }
        if close {
            self.rc_menu = None;
        }
    }

    fn finish_box(&mut self, a: P2, b: P2, crossing: bool) {
        let bb = BBox::from_pts(a, b);
        let ids = gbcad_core::snap::select_box(&self.eng.st.doc, self.eng.st.doc.ents(), &bb, crossing);
        if self.eng.want() == Want::Selection {
            self.eng.st.msg(format!("{} trovati", ids.len()));
        }
        self.eng.add_to_selection(&ids);
    }
}

fn view_screen_x(m: &Affine, p: P2) -> f32 {
    render::pos(m, p).x
}

fn completions(input: &str) -> Vec<&'static str> {
    let up = input.trim().to_uppercase();
    if up.is_empty() {
        return vec![];
    }
    let mut v: Vec<&'static str> = alias::COMMANDS.iter().flat_map(|c| c.2.iter().copied()).filter(|a| a.starts_with(&up)).collect();
    v.sort_by_key(|a| (a.len(), *a));
    v.dedup();
    v
}

fn gbcad_dxf_default_viewport(doc: &mut Document) {
    let (w, h) = (doc.layouts[0].paper_w, doc.layouts[0].paper_h);
    let mut e = Entity::new(Geom::Viewport { c: P2::new(w / 2.0, h / 2.0), w: w - 20.0, h: h - 20.0, view_c: P2::new(210.0, 148.5), view_h: 297.0, on: true });
    e.id = doc.alloc_id();
    doc.layouts[0].entities.push(e);
}

impl App {
    fn update_app(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.bench_step(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.eng.st.modified && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Pending::Quit);
        }
        self.keys(ctx);
        self.menu(ctx);
        if !self.clean && self.bars.ribbon_visible() {
            if self.scr.ribbon_out {
                let c = ctx.clone();
                let b = self.scr.builder(OUT_RIBBON);
                c.show_viewport_immediate(egui::ViewportId::from_hash_of("gbcad_ribbon_out"), b, |vctx, _| {
                    self.toolbar(vctx);
                    egui::CentralPanel::default().show(vctx, |_| {});
                    self.scr.track(OUT_RIBBON, vctx);
                    if vctx.input(|i| i.viewport().close_requested()) {
                        self.screens_request("ribbout");
                    }
                });
            } else {
                self.toolbar(ctx);
            }
        }
        self.status_bar(ctx);
        self.tabs(ctx);
        self.command_line(ctx);
        if self.scr.bars_out && !self.clean {
            let c = ctx.clone();
            let b = self.scr.builder(OUT_BARS);
            c.show_viewport_immediate(egui::ViewportId::from_hash_of("gbcad_bars_out"), b, |vctx, _| {
                if let Some(c) = self.bars.show(vctx, &mut self.eng) {
                    self.ribbon_go(&c);
                }
                egui::CentralPanel::default().show(vctx, |ui| {
                    // tasto destro: quali barre mostrare (come sul bordo delle barre di AutoCAD)
                    ui.label(egui::RichText::new("Tasto destro qui per scegliere le barre degli strumenti.").small().weak());
                    ui.interact(ui.max_rect(), egui::Id::new("barre_fuori_sfondo"), Sense::click()).context_menu(|ui| {
                        let mut ch = false;
                        self.bars.context(ui, None, &mut ch);
                        if ch {
                            self.bars.save(&mut self.eng);
                        }
                    });
                });
                self.scr.track(OUT_BARS, vctx);
                if vctx.input(|i| i.viewport().close_requested()) {
                    self.scr.bars_out = false;
                    self.scr.closed(OUT_BARS);
                    self.scr.save();
                }
            });
        } else if !self.clean {
            if let Some(c) = self.bars.show(ctx, &mut self.eng) {
                self.ribbon_go(&c);
            }
        }
        self.palettes(ctx);
        self.canvas_ui(ctx);
        self.dyn_menu_ui(ctx);
        // tratteggi associativi: si ricalcolano dopo modifiche con i grip o nelle proprietà
        self.eng.sync_assoc();
        panels::osnap_window(ctx, &mut self.show_osnap, &mut self.eng);
        panels::help_window(ctx, &mut self.show_help, &mut self.eng);
        self.links_window(ctx);
        self.recover_window(ctx);
        self.fields_windows(ctx);
        self.xref_ui(ctx);
        self.compare_bar(ctx);
        self.sheets_ui(ctx);
        if let Some(ps) = &mut self.page_setup {
            match ps.show(ctx, &self.eng.st.doc) {
                Some(Some((w, h))) => {
                    let li = ps.layout;
                    self.page_setup = None;
                    self.eng.st.checkpoint("Imposta pagina");
                    if let Some(l) = self.eng.st.doc.layouts.get_mut(li) {
                        l.paper_w = w;
                        l.paper_h = h;
                    }
                    self.eng.st.msg(format!("Foglio del layout: {w:.0} x {h:.0} mm."));
                    self.fit_pending = true;
                }
                Some(None) => self.page_setup = None,
                None => {}
            }
        }
        if let Some(v) = self.eng.st.savetime_set.take() {
            self.prefs.savetime = v;
            let _ = self.prefs.save(&self.eng.st.modes);
        }
        self.eng.st.savetime = self.prefs.savetime;
        if let Some(m) = self.autosave.tick(&self.eng.st.doc, self.eng.st.modified, self.file.as_deref(), self.prefs.savetime) {
            self.eng.st.msg(m);
        }
        // «Finestra<»: finito il comando, la finestra Stampa torna con l'area scelta
        if self.plot_pick.is_some() && self.eng.is_idle() {
            let mut d = self.plot_pick.take().unwrap();
            if let Some(b) = self.eng.st.plot_window.take() {
                d.window = Some(b);
                d.what = 2;
            }
            self.plot_dlg = Some(d);
        }
        if let Some(dlg) = &mut self.plot_dlg {
            if let Some(r) = dlg.show(ctx, &self.eng.st.doc) {
                let (fmt, settings) = (dlg.fmt, dlg.settings.clone());
                self.plot_tables = Some((dlg.tables.clone(), dlg.table));
                if matches!(r, crate::plotdlg::PlotResult::PickWindow) {
                    self.plot_pick = self.plot_dlg.take();
                    self.eng.st.plot_window = None;
                    self.run("plotwindow");
                    return;
                }
                self.plot_dlg = None;
                if matches!(r, crate::plotdlg::PlotResult::Ok) {
                    let base = self.file.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1".into());
                    if let Some(path) = rfd::FileDialog::new().add_filter(fmt.to_uppercase(), &[fmt]).set_file_name(format!("{base}.{fmt}")).save_file() {
                        self.eng.st.field_info.plot_date = Some(gbcad_cmd::fields::now_secs());
                        self.eng.update_fields();
                        let sheet = gbcad_plot::plot(&self.eng.st.doc, &settings);
                        let res = if fmt == "svg" { std::fs::write(&path, gbcad_plot::write_svg(&sheet)) } else { std::fs::write(&path, gbcad_plot::write_pdf(&sheet)) };
                        match res {
                            Ok(_) => self.eng.st.msg(format!("Stampa salvata in {} ({:.0} x {:.0} mm).", path.display(), sheet.w, sheet.h)),
                            Err(e) => self.eng.st.msg(format!("Errore di stampa: {e}")),
                        }
                    }
                }
            }
        }
        if let Some(dlg) = &mut self.pdf_dlg {
            match dlg.show(ctx) {
                Some(true) if dlg.import => {
                    let (path, page) = (dlg.path.clone(), dlg.page);
                    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let res = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| {
                        let (w, h) = gbcad_plot::pdfin::page_sizes(&b)?.get(page as usize - 1).copied().unwrap_or((0.0, 0.0));
                        gbcad_plot::pdfin::page_paths(&b, page as usize).map(|p| (p, w, h))
                    });
                    match res {
                        Ok((paths, w, h)) => {
                            self.pdf_dlg = None;
                            self.eng.import_pdf(paths, &name, w, h);
                        }
                        Err(e) => dlg.err = Some(format!("Pagina non letta: {e}")),
                    }
                }
                Some(true) => {
                    let (path, page, q) = (dlg.path.clone(), dlg.page, dlg.quality);
                    let res = crate::pdfunder::info(&path, Some(page)).and_then(|(_, w, _)| crate::pdfunder::render(&path, page, q).map(|png| (png, w)));
                    match res.and_then(|(png, w)| image::image_dimensions(&png).map(|d| (png, w, d)).map_err(|e| e.to_string())) {
                        Ok((png, w, (pw, ph))) => {
                            self.pdf_dlg = None;
                            let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                            self.eng.st.msg(format!("PDF «{name}», pagina {page}: {:.1} x {:.1} mm. Indicare il punto di inserimento (angolo in basso a sinistra).", w, w * ph as f64 / pw.max(1) as f64));
                            match crate::pdfunder::write_vectors(&path, page, &png) {
                                Ok(n) => self.eng.st.msg(format!("Snap sul PDF attivo: {n} linee vettoriali.")),
                                Err(e) => self.eng.st.msg(e),
                            }
                            self.eng.attach_pdf(&png.to_string_lossy(), pw, ph, w);
                        }
                        Err(e) => dlg.err = Some(format!("Pagina non disegnata: {e}")),
                    }
                }
                Some(false) => self.pdf_dlg = None,
                None => {}
            }
        }
        self.qat_window(ctx);
        self.patterns_window(ctx);
        self.spell_window(ctx);
        self.options_window(ctx);
        self.rc_menu_ui(ctx);
        self.grip_menu_ui(ctx);
        if self.eng.st.modes != self.saved_modes {
            self.save_prefs();
        }
        self.alias_window(ctx);
        self.bars.editor_window(ctx, &mut self.eng);
        panels::dimstyle_window(ctx, &mut self.show_dimstyle, &mut self.ds_sel, &mut self.eng);
        crate::blockpanels::manager_window(ctx, &mut self.blk_mgr, &mut self.eng);
        crate::blockpanels::library_window(ctx, &mut self.blk_lib, &mut self.eng);
        panels::textstyle_window(ctx, &mut self.show_textstyle, &mut self.ts_sel, &mut self.eng);
        if let Some(p) = panels::lisp_console(ctx, &mut self.show_lisp, &mut self.lisp_buf, &mut self.eng) {
            if p {
                if let Some(path) = rfd::FileDialog::new().add_filter("AutoLISP", &["lsp", "LSP"]).pick_file() {
                    if let Ok(t) = std::fs::read_to_string(&path) {
                        self.lisp_buf = t;
                    }
                }
            }
        }
        if let Some(c) = self.vba.windows(ctx, &mut self.eng) {
            self.run(c);
        }
        if let Some(t) = self.eng.st.alert.clone() {
            egui::Window::new("GB-CAD - Messaggio").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(" ! ").size(22.0).strong().color(Color32::from_rgb(240, 190, 60)));
                    ui.label(&t);
                });
                ui.vertical_centered(|ui| {
                    if ui.button("   OK   ").clicked() {
                        self.eng.st.alert = None;
                    }
                });
            });
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            match ext.as_str() {
                "lsp" => self.load_lisp(&p),
                "dvb" | "bas" | "cls" => crate::vbaui::load_path(&mut self.eng, &p),
                "dxf" | "dwg" => {
                    if !self.eng.st.modified {
                        self.load(p);
                    } else {
                        self.eng.st.msg("Salvare il disegno prima di aprirne un altro.");
                    }
                }
                _ => self.eng.st.msg(format!("Tipo di file non gestito: {}", p.display())),
            }
        }
        if self.eng.want() == Want::Text && self.eng.st.text_default.is_some() {
            let buf = self.text_buf.get_or_insert_with(|| self.eng.st.text_default.clone().unwrap_or_default());
            let mut b = buf.clone();
            let res = panels::text_editor(ctx, &mut b, &mut self.eng);
            self.text_buf = Some(b);
            match res {
                Some(Some(t)) => {
                    self.text_buf = None;
                    self.eng.submit_text_raw(&t);
                }
                Some(None) => {
                    self.text_buf = None;
                    self.eng.cancel();
                }
                None => {}
            }
        } else {
            self.text_buf = None;
        }
        if self.revert_ask {
            let mut go = None;
            egui::Window::new("REVERT").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label("Abbandonare tutte le modifiche e tornare all'ultima versione salvata del disegno?");
                ui.horizontal(|ui| {
                    if ui.button("Sì").clicked() {
                        go = Some(true);
                    }
                    if ui.button("No").clicked() {
                        go = Some(false);
                    }
                });
            });
            if let Some(g) = go {
                self.revert_ask = false;
                if let (true, Some(f)) = (g, self.file.clone()) {
                    self.eng.st.modified = false;
                    self.load(f);
                    self.eng.st.msg("Disegno riaperto dall'ultimo salvataggio.");
                }
            }
        }
        if let Some(p) = self.confirm {
            let mut close = false;
            egui::Window::new("GB-CAD").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label("Salvare le modifiche al disegno?");
                ui.horizontal(|ui| {
                    if ui.button("Sì").clicked() {
                        close = true;
                        if self.save(false) {
                            self.do_pending(ctx, p);
                        }
                    }
                    if ui.button("No").clicked() {
                        close = true;
                        self.eng.st.modified = false;
                        self.do_pending(ctx, p);
                    }
                    if ui.button("Annulla").clicked() {
                        close = true;
                    }
                });
            });
            if close {
                self.confirm = None;
            }
        }
        self.handle_requests(ctx);
        let t = self.title();
        if t != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.last_title = t;
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // posizione delle finestre sugli altri monitor
        self.scr.save();
        // uscita normale: la copia di sicurezza non serve più
        self.autosave.clear();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let t0 = Instant::now();
        // un errore interno non deve far perdere il disegno: copia di sicurezza subito, poi si continua
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.update_app(ctx, frame)));
        if r.is_err() {
            self.eng.cancel();
            let msg = match self.autosave.write_now(&self.eng.st.doc, self.file.as_deref()) {
                Ok(p) => format!("Errore interno: il comando è stato interrotto. Copia di sicurezza del disegno in {} (si ritrova con RECUPERODISEGNI).", p.display()),
                Err(e) => format!("Errore interno: il comando è stato interrotto (copia di sicurezza non riuscita: {e}). Salvare il disegno con un altro nome."),
            };
            self.eng.st.msg(msg.clone());
            self.eng.st.alert = Some(msg);
        }
        if let Some(b) = &mut self.bench {
            b.3.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// Le entità dello spazio corrente vicine a `q`: dalla cache se è aggiornata, altrimenti tutte.
fn near_in<'a>(dc: &crate::display::Cache, doc: &'a Document, lwt: bool, model: bool, q: P2, tol: f64) -> std::borrow::Cow<'a, [Entity]> {
    let st = render::Style { paper_white: false, lwt };
    if model && dc.key() == crate::display::key_of(doc, &st) {
        std::borrow::Cow::Owned(dc.near(doc.ents(), &BBox::from_pts(q, q), tol))
    } else {
        std::borrow::Cow::Borrowed(doc.ents())
    }
}

/// Anteprima di un motivo di tratteggio nel quadrato `sq` (in pixel, scala fissa come nella tavolozza).
#[derive(Default)]
struct SpellUi {
    wh: Where,
    sel: Vec<EntityId>,
    ts: Vec<gbcad_cmd::spellchk::Target>,
    cur: gbcad_cmd::spellchk::Cursor,
    hit: Option<gbcad_cmd::spellchk::Hit>,
    sugg: Vec<String>,
    change: String,
    started: bool,
    changed: usize,
    status: Option<String>,
}

use gbcad_cmd::spellchk::Where;

fn draw_pattern_preview(p: &egui::Painter, sq: Rect, name: &str, def: &str) {
    let col = Color32::from_gray(225);
    if name.eq_ignore_ascii_case("SOLID") {
        p.rect_filled(sq.shrink(6.0), 0.0, col);
        return;
    }
    let poly = vec![vec![P2::new(sq.min.x as f64, sq.min.y as f64), P2::new(sq.max.x as f64, sq.min.y as f64), P2::new(sq.max.x as f64, sq.max.y as f64), P2::new(sq.min.x as f64, sq.max.y as f64)]];
    // la scala si adatta perché il motivo si veda: circa 6 ripetizioni nel quadrato
    let base = gbcad_core::hatch::parse_pat(def, 1.0, 0.0);
    let period = base.iter().map(|l| l.offset.len().max(l.dashes.iter().map(|d| d.abs()).sum::<f64>())).fold(0.0, f64::max).max(0.5);
    let k = (80.0 / 6.0 / period).clamp(0.2, 8.0);
    let lines = gbcad_core::hatch::transform_lines(&gbcad_core::hatch::parse_pat(def, k, 0.0), &Affine::translate(P2::new(sq.min.x as f64, sq.min.y as f64)));
    if let Some(segs) = gbcad_core::hatch::hatch_segments(&poly, &lines, 0.8, 4000) {
        for (a, b) in segs {
            p.line_segment([egui::pos2(a.x as f32, a.y as f32), egui::pos2(b.x as f32, b.y as f32)], Stroke::new(1.0_f32, col));
        }
    }
}


/// Apre un file con il programma predefinito del sistema (o un indirizzo nel browser).
pub fn open_external(target: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", target]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(target).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    r.map(|_| ())
}

/// MANUALE / VIDEO: il file accanto al programma, altrimenti l'indirizzo di riserva.
fn open_doc(eng: &mut Engine, name: &str, fallback: Option<&str>) {
    let local = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).filter(|p| p.exists());
    let target = match (&local, fallback) {
        (Some(p), _) => p.to_string_lossy().to_string(),
        (None, Some(u)) => u.to_string(),
        (None, None) => {
            eng.st.msg(format!("{name} non c'è nella cartella del programma."));
            return;
        }
    };
    match open_external(&target) {
        Ok(_) => eng.st.msg(format!("Apro {target}")),
        Err(e) => eng.st.msg(format!("Impossibile aprire {target}: {e}")),
    }
}

impl App {
    /// CONVERTIVERSIONE: converte i DWG/DXF scelti nella versione data, nella sottocartella "convertiti".
    fn oda_convert(&mut self) {
        let Some((_, args)) = self.eng.st.text_target.take() else { return };
        let ver = crate::dwg::DwgVer::from_year(&args[0]).unwrap_or(crate::dwg::DwgVer::R2018);
        if !ver.writable() {
            self.eng.st.alert = Some(format!("Per salvare in DWG {} serve GB-CAD con LibreDWG integrata o ODA File Converter (variabile GBCAD_ODA).", ver.year()));
            return;
        }
        let Some(files) = rfd::FileDialog::new().add_filter("Disegni", &["dwg", "DWG", "dxf", "DXF"]).set_title("File da convertire").pick_files() else { return };
        let (mut ok, mut bad) = (0, 0);
        for f in files {
            let dxf = if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg")) {
                crate::dwg::dwg_to_dxf(&f).map(|b| String::from_utf8_lossy(&b).into_owned())
            } else {
                std::fs::read(&f).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string())
            };
            let out_dir = f.parent().map(|d| d.join("convertiti")).unwrap_or_else(|| PathBuf::from("convertiti"));
            let _ = std::fs::create_dir_all(&out_dir);
            let out = out_dir.join(f.file_stem().map(|s| format!("{}.dwg", s.to_string_lossy())).unwrap_or_else(|| "disegno.dwg".into()));
            match dxf.and_then(|d| crate::dwg::dxf_to_dwg(&d, &out, ver)) {
                Ok(_) => {
                    ok += 1;
                    self.eng.st.msg(format!("Convertito {} → {}", f.display(), out.display()));
                }
                Err(e) => {
                    bad += 1;
                    self.eng.st.msg(format!("{}: {e}", f.display()));
                }
            }
        }
        self.eng.st.msg(format!("Conversione in AutoCAD {}: {ok} file pronti, {bad} non riusciti.", ver.year()));
    }

    /// COLLEGAMENTI: manuale e video.
    /// Gestione recupero disegni: apre o elimina i salvataggi automatici rimasti.
    fn fields_windows(&mut self, ctx: &egui::Context) {
        if let (Some(d), false) = (&mut self.field_dlg, self.field_picking) {
            match d.show(ctx, &self.eng) {
                Some(crate::fieldsui::FieldAction::Insert(c)) => {
                    self.field_dlg = None;
                    self.eng.insert_field(&c);
                }
                Some(crate::fieldsui::FieldAction::PickObject) => {
                    self.field_picking = true;
                    self.eng.st.sel.clear();
                    self.run("fieldpick");
                }
                Some(crate::fieldsui::FieldAction::Cancel) => self.field_dlg = None,
                None => {}
            }
        }
        if self.field_picking && self.eng.is_idle() && self.eng.st.panel_request.is_none() {
            // scelta annullata con Esc: torna la finestra
            self.field_picking = false;
        }
        if let (Some(d), false) = (&mut self.dx_dlg, self.dx_picking) {
            match d.show(ctx, &self.eng) {
                Some(crate::fieldsui::DxAction::Ok(x, table, csv)) => {
                    self.dx_dlg = None;
                    self.eng.data_extract(x, table, csv);
                }
                Some(crate::fieldsui::DxAction::PickObjects) => {
                    self.dx_picking = true;
                    self.eng.st.sel.clear();
                    self.run("dxpick");
                }
                Some(crate::fieldsui::DxAction::Cancel) => self.dx_dlg = None,
                None => {}
            }
        }
        if self.dx_picking && self.eng.is_idle() && self.eng.st.panel_request.is_none() {
            self.dx_picking = false;
        }
        if let Some(d) = &mut self.props_dlg {
            if let Some(r) = d.show(ctx, &self.eng) {
                self.props_dlg = None;
                if let Some(p) = r {
                    if p != self.eng.st.doc.props {
                        self.eng.st.checkpoint("Proprietà disegno");
                        self.eng.st.doc.props = p;
                        self.eng.st.fields_now = true;
                        self.eng.sync_assoc();
                    }
                }
            }
        }
    }

    fn recover_window(&mut self, ctx: &egui::Context) {
        if !self.show_recover {
            return;
        }
        let mut open = true;
        match crate::recover::show(ctx, &self.recover_list, &mut open) {
            Some(crate::recover::Action::Open(e)) => {
                if self.eng.st.modified {
                    self.eng.st.msg("Salva o chiudi il disegno corrente prima di aprire un disegno recuperato.");
                } else {
                    self.load(e.sv.clone());
                    self.file = e.orig.clone();
                    self.eng.st.modified = true;
                    crate::recover::remove(&e.sv);
                    self.recover_list.retain(|x| x.sv != e.sv);
                    self.eng.st.msg(format!("Recuperato «{}»: salvalo per tenerlo{}.", e.name(), if e.orig.is_some() { " (Salva sostituisce l'originale)" } else { "" }));
                }
            }
            Some(crate::recover::Action::OpenBak(b)) => {
                // il .bak è un DXF o un DWG: si apre come copia, senza sovrascrivere l'originale
                let tmp = std::env::temp_dir().join(format!("{}-recuperato.{}", b.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), if std::fs::read(&b).map(|x| x.starts_with(b"AC10")).unwrap_or(false) { "dwg" } else { "dxf" }));
                if std::fs::copy(&b, &tmp).is_ok() {
                    self.load(tmp);
                    self.file = None;
                    self.eng.st.modified = true;
                    self.eng.st.msg(format!("Aperta la copia {}: salvarla con un nome per tenerla.", b.display()));
                }
            }
            Some(crate::recover::Action::Delete(e)) => {
                crate::recover::remove(&e.sv);
                self.recover_list.retain(|x| x.sv != e.sv);
            }
            None => {}
        }
        self.show_recover = open;
    }

    fn links_window(&mut self, ctx: &egui::Context) {
        if !self.show_links {
            return;
        }
        let mut open = true;
        let mut go = None;
        egui::Window::new("Collegamenti").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            if ui.button("Manuale").on_hover_text("GB-CAD-manuale.html accanto al programma, altrimenti il README del progetto").clicked() {
                go = Some("manual");
            }
            if ui.button("Video di esempio").on_hover_text("GB-CAD-video.mp4 accanto al programma").clicked() {
                go = Some("video");
            }
            if ui.button("Progetto su GitHub").clicked() {
                go = Some("github");
            }
        });
        match go {
            Some("github") => {
                let _ = open_external("https://github.com/gbucciante/gbcad-rust");
            }
            Some(p) => self.eng.st.panel_request = Some(p),
            None => {}
        }
        self.show_links = open && go.is_none();
    }
}
