//! Disegno in cache per i disegni grandi.
//!
//! Le linee (segmenti, archi, cerchi, polilinee, tipi di linea, blocchi esplosi) si tessellano una
//! volta sola e vanno nella scheda grafica: con zoom e pan cambia solo la matrice, come nella
//! visualizzazione accelerata di AutoCAD. Testi, punti, pieni e linee con spessore restano disegnati
//! da egui, ma solo quelli che cadono nella vista (riquadro di ogni oggetto in cache).
//! La cache si rifà quando il documento cambia o, a vista ferma, quando lo zoom si è allontanato
//! troppo da quello di costruzione; durante il movimento si usa il disegno già pronto.

use crate::render::{self, Style};
use eframe::egui::{self, Painter, Rect};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use gbcad_core::*;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Sotto questo numero di oggetti in vista si disegna direttamente (preciso a ogni zoom).
/// GBCAD_DIRETTO=n lo cambia (0 = sempre la scheda grafica, per le prove).
fn direct_max() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("GBCAD_DIRETTO").ok().and_then(|v| v.parse().ok()).unwrap_or(3000))
}
/// Oltre questo numero di pieni in mezzo alle linee non si rispetta l'ordine di disegno di ognuno:
/// pieni sotto, linee, poi il resto (come HPDRAWORDER «dietro il contorno»).
const MAX_GROUPS: usize = 64;

/// Un tratto del buffer di linee seguito dagli oggetti disegnati da egui che vengono dopo.
/// Le linee del tratto sono divise in celle (riquadro, primo vertice, fine): si disegnano solo
/// quelle in vista.
struct Group {
    chunks: Vec<(BBox, i32, i32)>,
    cpu: Vec<u32>,
}

/// Lato della griglia di celle sull'estensione del disegno.
const GRID: f64 = 32.0;

/// Dati da mandare alla scheda e oggetti GL (creati al primo disegno).
#[derive(Default)]
struct Gpu {
    data: Arc<Vec<u8>>,
    gen: u64,
    up_gen: u64,
    gl: Option<GlObjs>,
    failed: bool,
}

struct GlObjs {
    prog: glow::Program,
    vao: Option<glow::VertexArray>,
    vbo: glow::Buffer,
    ux: Option<glow::UniformLocation>,
    uy: Option<glow::UniformLocation>,
}

/// Byte per vertice: x, y (f32, relativi all'origine) e colore RGBA.
const STRIDE: i32 = 12;

impl Gpu {
    unsafe fn ensure(&mut self, gl: &glow::Context) -> bool {
        if self.failed {
            return false;
        }
        if self.gl.is_none() {
            match make_gl(gl) {
                Ok(o) => self.gl = Some(o),
                Err(e) => {
                    eprintln!("GB-CAD: disegno accelerato non disponibile ({e}), si usa quello normale");
                    self.failed = true;
                    return false;
                }
            }
        }
        let o = self.gl.as_ref().unwrap();
        if self.up_gen != self.gen {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(o.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &self.data, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            self.up_gen = self.gen;
        }
        true
    }

    unsafe fn draw(&self, gl: &glow::Context, ux: [f32; 3], uy: [f32; 3], runs: &[(i32, i32)]) {
        let Some(o) = &self.gl else { return };
        gl.use_program(Some(o.prog));
        gl.uniform_3_f32(o.ux.as_ref(), ux[0], ux[1], ux[2]);
        gl.uniform_3_f32(o.uy.as_ref(), uy[0], uy[1], uy[2]);
        if let Some(v) = o.vao {
            gl.bind_vertex_array(Some(v));
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(o.vbo));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, STRIDE, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, STRIDE, 8);
        for (a, b) in runs {
            gl.draw_arrays(glow::LINES, *a, b - a);
        }
        gl.disable_vertex_attrib_array(0);
        gl.disable_vertex_attrib_array(1);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        if o.vao.is_some() {
            gl.bind_vertex_array(None);
        }
    }
}

unsafe fn make_gl(gl: &glow::Context) -> Result<GlObjs, String> {
    let sv = egui_glow::ShaderVersion::get(gl);
    let (i, o) = if sv.is_new_shader_interface() { ("in", "out") } else { ("attribute", "varying") };
    let vs = format!(
        "{}\n#ifdef GL_ES\nprecision highp float;\n#endif\n{i} vec2 a_pos;\n{i} vec4 a_col;\n{o} vec4 v_col;\nuniform vec3 u_x;\nuniform vec3 u_y;\nvoid main() {{\n  vec3 p = vec3(a_pos, 1.0);\n  gl_Position = vec4(dot(u_x, p), dot(u_y, p), 0.0, 1.0);\n  v_col = a_col;\n}}\n",
        sv.version_declaration()
    );
    let fs = if sv.is_new_shader_interface() {
        format!("{}\n#ifdef GL_ES\nprecision mediump float;\n#endif\nin vec4 v_col;\nout vec4 f_col;\nvoid main() {{ f_col = v_col; }}\n", sv.version_declaration())
    } else {
        format!("{}\n#ifdef GL_ES\nprecision mediump float;\n#endif\nvarying vec4 v_col;\nvoid main() {{ gl_FragColor = v_col; }}\n", sv.version_declaration())
    };
    let prog = gl.create_program()?;
    let mut shaders = vec![];
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
        let sh = gl.create_shader(kind)?;
        gl.shader_source(sh, &src);
        gl.compile_shader(sh);
        if !gl.get_shader_compile_status(sh) {
            return Err(gl.get_shader_info_log(sh));
        }
        gl.attach_shader(prog, sh);
        shaders.push(sh);
    }
    gl.bind_attrib_location(prog, 0, "a_pos");
    gl.bind_attrib_location(prog, 1, "a_col");
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) {
        return Err(gl.get_program_info_log(prog));
    }
    for sh in shaders {
        gl.detach_shader(prog, sh);
        gl.delete_shader(sh);
    }
    let vao = gl.create_vertex_array().ok();
    let vbo = gl.create_buffer()?;
    Ok(GlObjs { ux: gl.get_uniform_location(prog, "u_x"), uy: gl.get_uniform_location(prog, "u_y"), prog, vao, vbo })
}

/// Il disegno in cache delle entità dello spazio corrente.
pub struct Cache {
    key: u64,
    /// Pixel per unità con cui si è tessellato.
    pub k: f64,
    origin: P2,
    max_rel: f64,
    /// Riquadro di ogni entità di `doc.ents()`, nello stesso ordine (vuoto se non ha geometria).
    pub bbs: Vec<BBox>,
    /// Oggetti disegnati da egui (già esplosi), col loro riquadro.
    cpu: Vec<(BBox, Entity)>,
    /// Pieni da disegnare prima delle linee (solo quando sono troppi per l'ordine esatto).
    pre: Vec<u32>,
    groups: Vec<Group>,
    gpu: Arc<Mutex<Gpu>>,
    /// Ultima costruzione: durata e numero di costruzioni fatte.
    pub build_ms: f64,
    pub builds: usize,
}

struct HashWrite<'a>(&'a mut std::collections::hash_map::DefaultHasher);
impl std::fmt::Write for HashWrite<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

/// Impronta di quello che cambia il disegno: revisione delle entità, livelli, tipi di linea,
/// variabili, stile. Costa pochi microsecondi anche su un disegno grande.
pub fn key_of(doc: &Document, st: &Style) -> u64 {
    use std::fmt::Write;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    doc.rev.0.hash(&mut h);
    (doc.ents().as_ptr() as usize).hash(&mut h);
    doc.ents().len().hash(&mut h);
    doc.bedit.is_some().hash(&mut h);
    doc.blocks.len().hash(&mut h);
    doc.anno_scale.to_bits().hash(&mut h);
    st.lwt.hash(&mut h);
    st.paper_white.hash(&mut h);
    let _ = write!(HashWrite(&mut h), "{:?}{:?}{:?}{:?}", doc.layers, doc.linetypes, doc.header, doc.text_styles);
    h.finish()
}

fn is_cpu(doc: &Document, f: &Entity, st: &Style) -> bool {
    match &f.geom {
        Geom::XLine { .. } | Geom::Text { .. } | Geom::MText { .. } | Geom::Solid { .. } | Geom::Point { .. } | Geom::Hatch { .. } | Geom::Wipeout { .. } | Geom::Image { .. } => true,
        Geom::Polyline { width, .. } if *width > 0.0 => true,
        _ => st.lwt && doc.lineweight_mm(f) * 3.78 > 1.0,
    }
}

fn is_fill(g: &Geom) -> bool {
    matches!(g, Geom::Solid { .. } | Geom::Hatch { .. } | Geom::Wipeout { .. })
}

impl Cache {
    pub fn new() -> Self {
        Cache { key: 0, k: 0.0, origin: P2::ZERO, max_rel: 0.0, bbs: vec![], cpu: vec![], pre: vec![], groups: vec![], gpu: Arc::new(Mutex::new(Gpu::default())), build_ms: 0.0, builds: 0 }
    }

    pub fn key(&self) -> u64 {
        if self.builds == 0 { 0 } else { self.key }
    }

    /// Va rifatta? `k` è lo zoom attuale, `idle` se la vista è ferma.
    pub fn stale(&self, key: u64, k: f64, idle: bool) -> bool {
        if self.builds == 0 || key != self.key {
            return true;
        }
        let r = k / self.k.max(1e-300);
        idle && !(0.25..=4.0).contains(&r) && self.bbs.len() > direct_max()
    }

    /// Ritessella tutte le entità di `doc.ents()` per lo zoom `k` (pixel per unità).
    pub fn build(&mut self, doc: &Document, st: &Style, key: u64, k: f64, view_c: P2) {
        let t0 = Instant::now();
        let k = k.max(1e-12);
        let tol = 0.35 / k;
        let ents = doc.ents();
        // l'origine sta al centro della vista: le coordinate relative in f32 restano precise
        let o = view_c;
        let mut data: Vec<u8> = Vec::with_capacity(ents.len() * 64);
        let mut bbs = Vec::with_capacity(ents.len());
        let mut cpu: Vec<(BBox, Entity)> = Vec::new();
        let mut groups: Vec<Group> = vec![Group { chunks: vec![], cpu: vec![] }];
        // pezzi di linee di un'entità dentro un tratto: (tratto, riquadro, primo vertice, fine)
        let mut pieces: Vec<(u32, BBox, i32, i32)> = Vec::with_capacity(ents.len());
        let mut max_rel = 0.0f64;
        let mut flat = Vec::new();
        let mut nv: i32 = 0;
        let push = |data: &mut Vec<u8>, q: P2, col: [u8; 4], max_rel: &mut f64| {
            let (x, y) = (q.x - o.x, q.y - o.y);
            *max_rel = max_rel.max(x.abs()).max(y.abs());
            data.extend_from_slice(&(x as f32).to_le_bytes());
            data.extend_from_slice(&(y as f32).to_le_bytes());
            data.extend_from_slice(&col);
        };
        for e in ents {
            flat.clear();
            doc.flatten(e, &mut flat, 0);
            let mut bb = BBox::EMPTY;
            let (mut ps, mut pb) = (nv, BBox::EMPTY);
            for f in &flat {
                if matches!(f.geom, Geom::Viewport { .. }) {
                    continue;
                }
                let vis = doc.is_visible(f);
                if is_cpu(doc, f, st) {
                    let fb = doc.entity_bbox(f);
                    bb.union(&fb);
                    if vis {
                        groups.last_mut().unwrap().cpu.push(cpu.len() as u32);
                        cpu.push((fb, f.clone()));
                        if is_fill(&f.geom) {
                            if nv > ps {
                                pieces.push(((groups.len() - 1) as u32, pb, ps, nv));
                            }
                            (ps, pb) = (nv, BBox::EMPTY);
                            groups.push(Group { chunks: vec![], cpu: vec![] });
                        }
                    }
                    continue;
                }
                let pattern = if vis { doc.pattern_of(f) } else { vec![] };
                let c = render::display_color(doc.rgb_of(f), st.paper_white).to_array();
                for pl in tess::tessellate(&f.geom, tol) {
                    for q in &pl {
                        bb.add(*q);
                    }
                    if !vis {
                        continue;
                    }
                    for piece in pattern::apply_pattern(&pl, &pattern, 4.0 / k) {
                        for w in piece.windows(2) {
                            pb.add(w[0]);
                            pb.add(w[1]);
                            push(&mut data, w[0], c, &mut max_rel);
                            push(&mut data, w[1], c, &mut max_rel);
                            nv += 2;
                        }
                    }
                }
                if let Geom::Circle { c: cc, r } = &f.geom {
                    bb.add(*cc - p2(*r, *r));
                    bb.add(*cc + p2(*r, *r));
                }
            }
            if nv > ps {
                pieces.push(((groups.len() - 1) as u32, pb, ps, nv));
            }
            bbs.push(bb);
        }
        let mut pre = vec![];
        if groups.len() > MAX_GROUPS {
            // troppi pieni sparsi: pieni sotto, poi tutte le linee, poi testi, coperture e il resto
            let all: Vec<u32> = groups.iter().flat_map(|g| g.cpu.iter().copied()).collect();
            let (p, rest): (Vec<u32>, Vec<u32>) = all.into_iter().partition(|i| matches!(cpu[*i as usize].1.geom, Geom::Solid { .. } | Geom::Hatch { .. }));
            pre = p;
            groups = vec![Group { chunks: vec![], cpu: rest }];
            pieces.iter_mut().for_each(|p| p.0 = 0);
        }
        // indice spaziale: i pezzi di ogni tratto si riordinano per cella della griglia
        let mut ext = BBox::EMPTY;
        pieces.iter().for_each(|p| ext.union(&p.1));
        let cs = (ext.width().max(ext.height()) / GRID).max(1e-9);
        let cell = |b: &BBox| -> u32 {
            let c = b.center();
            let gx = (((c.x - ext.min.x) / cs) as u32).min(GRID as u32 - 1);
            let gy = (((c.y - ext.min.y) / cs) as u32).min(GRID as u32 - 1);
            gy * GRID as u32 + gx
        };
        let mut order: Vec<(u32, u32, usize)> = pieces.iter().enumerate().map(|(i, p)| (p.0, cell(&p.1), i)).collect();
        order.sort_unstable();
        let mut sorted: Vec<u8> = Vec::with_capacity(data.len());
        let mut at: i32 = 0;
        for w in order.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
            let mut cb = BBox::EMPTY;
            let v0 = at;
            for (_, _, i) in w {
                let (_, b, a, z) = pieces[*i];
                cb.union(&b);
                sorted.extend_from_slice(&data[a as usize * STRIDE as usize..z as usize * STRIDE as usize]);
                at += z - a;
            }
            groups[w[0].0 as usize].chunks.push((cb, v0, at));
        }
        let data = sorted;
        groups.retain(|g| !g.chunks.is_empty() || !g.cpu.is_empty());
        {
            let mut g = self.gpu.lock().unwrap();
            g.data = Arc::new(data);
            g.gen += 1;
        }
        self.key = key;
        self.k = k;
        self.origin = o;
        self.max_rel = max_rel;
        self.bbs = bbs;
        self.cpu = cpu;
        self.pre = pre;
        self.groups = groups;
        self.builds += 1;
        self.build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    }

    /// Gli oggetti il cui riquadro (allargato di `tol`) tocca `probe`: candidati per la scelta e lo snap.
    pub fn near(&self, ents: &[Entity], probe: &BBox, tol: f64) -> Vec<Entity> {
        if self.bbs.len() != ents.len() {
            return ents.to_vec();
        }
        ents.iter().zip(&self.bbs).filter(|(_, b)| !b.is_empty() && b.inflate(tol).intersects(probe)).map(|(e, _)| e.clone()).collect()
    }

    /// Disegna le entità `ents` (le stesse della costruzione) con l'affine schermo←disegno `m`.
    /// Restituisce quanti oggetti erano in vista e se si è usata la scheda grafica.
    pub fn paint(&self, p: &Painter, doc: &Document, ents: &[Entity], m: &Affine, rect: Rect, st: &Style) -> (usize, bool) {
        let Some(inv) = m.invert() else { return (0, false) };
        let clip = p.clip_rect().intersect(rect);
        let mut view = BBox::EMPTY;
        for c in [clip.left_top(), clip.right_top(), clip.left_bottom(), clip.right_bottom()] {
            view.add(inv.apply(P2::new(c.x as f64, c.y as f64)));
        }
        let px = m.scale_factor().max(1e-12);
        let view = view.inflate(2.0 / px);
        let same = self.bbs.len() == ents.len();
        let visible = if same { self.bbs.iter().filter(|b| b.intersects(&view)).count() } else { ents.len() };
        // pochi oggetti in vista, o coordinate troppo grandi per la precisione della scheda: diretto
        let precise = self.max_rel * px * 1.2e-7 < 0.25;
        let gpu_ok = !self.gpu.lock().unwrap().failed;
        if !same || (visible <= direct_max() && direct_max() > 0) || !precise || !gpu_ok {
            for (i, e) in ents.iter().enumerate() {
                if matches!(e.geom, Geom::Viewport { .. }) || (same && !self.bbs[i].intersects(&view)) {
                    continue;
                }
                render::draw_entity(p, doc, e, m, st, None);
            }
            return (visible, false);
        }
        let draw_cpu = |i: &u32| {
            let (b, f) = &self.cpu[*i as usize];
            if b.intersects(&view) {
                render::draw_entity(p, doc, f, m, st, None);
            }
        };
        self.pre.iter().for_each(draw_cpu);
        // schermo = m(o + rel); NDC dal rettangolo del callback
        let q0 = m.apply(self.origin);
        let (w, h) = (rect.width().max(1.0) as f64, rect.height().max(1.0) as f64);
        let ux = [(2.0 * m.a / w) as f32, (2.0 * m.c / w) as f32, (2.0 * (q0.x - rect.min.x as f64) / w - 1.0) as f32];
        let uy = [(-2.0 * m.b / h) as f32, (-2.0 * m.d / h) as f32, (1.0 - 2.0 * (q0.y - rect.min.y as f64) / h) as f32];
        for g in &self.groups {
            // le celle in vista, unite quando sono contigue nel buffer
            let mut runs: Vec<(i32, i32)> = vec![];
            for (b, v0, v1) in &g.chunks {
                if !b.intersects(&view) {
                    continue;
                }
                match runs.last_mut() {
                    Some(r) if r.1 == *v0 => r.1 = *v1,
                    _ => runs.push((*v0, *v1)),
                }
            }
            if !runs.is_empty() {
                let gpu = self.gpu.clone();
                let cb = egui_glow::CallbackFn::new(move |_info, painter| {
                    let gl = painter.gl();
                    let mut s = gpu.lock().unwrap();
                    unsafe {
                        if s.ensure(gl) {
                            s.draw(gl, ux, uy, &runs);
                        }
                    }
                });
                p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
            }
            g.cpu.iter().for_each(draw_cpu);
        }
        (visible, true)
    }
}

/// Oltre questo numero di oggetti selezionati l'evidenziazione va nella scheda grafica.
/// GBCAD_SEL_GPU=n lo cambia.
pub fn sel_gpu_min() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("GBCAD_SEL_GPU").ok().and_then(|v| v.parse().ok()).unwrap_or(1500))
}

/// Evidenziazione delle selezioni grandi (Ctrl+A su un disegno grande): le linee degli oggetti
/// scelti si tessellano una volta, nel colore di evidenziazione (tratteggiate durante un comando),
/// e si ridisegnano dalla scheda grafica a ogni fotogramma, come il disegno in cache.
pub struct SelCache {
    key: u64,
    k: f64,
    origin: P2,
    max_rel: f64,
    nv: i32,
    gpu: Arc<Mutex<Gpu>>,
    pub build_ms: f64,
}

impl SelCache {
    pub fn new() -> Self {
        SelCache { key: 0, k: 0.0, origin: P2::ZERO, max_rel: 0.0, nv: 0, gpu: Arc::new(Mutex::new(Gpu::default())), build_ms: 0.0 }
    }

    /// Disegna l'evidenziazione di `ids`; false se non si può (niente scheda grafica, coordinate
    /// troppo grandi): allora si disegna oggetto per oggetto come prima.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, p: &Painter, doc: &Document, ids: &[EntityId], m: &Affine, rect: Rect, view_c: P2, col: egui::Color32, dashed: bool) -> bool {
        if self.gpu.lock().unwrap().failed {
            return false;
        }
        let px = m.scale_factor().max(1e-12);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        doc.rev.0.hash(&mut h);
        (doc.ents().as_ptr() as usize).hash(&mut h);
        doc.ents().len().hash(&mut h);
        ids.hash(&mut h);
        col.to_array().hash(&mut h);
        dashed.hash(&mut h);
        let key = h.finish();
        let r = px / self.k.max(1e-300);
        if key != self.key || !(0.25..=4.0).contains(&r) {
            self.build(doc, ids, px, view_c, col, dashed);
            self.key = key;
        }
        if self.max_rel * px * 1.2e-7 >= 0.25 {
            return false;
        }
        if self.nv == 0 {
            return true;
        }
        let q0 = m.apply(self.origin);
        let (w, hh) = (rect.width().max(1.0) as f64, rect.height().max(1.0) as f64);
        let ux = [(2.0 * m.a / w) as f32, (2.0 * m.c / w) as f32, (2.0 * (q0.x - rect.min.x as f64) / w - 1.0) as f32];
        let uy = [(-2.0 * m.b / hh) as f32, (-2.0 * m.d / hh) as f32, (1.0 - 2.0 * (q0.y - rect.min.y as f64) / hh) as f32];
        let runs = vec![(0, self.nv)];
        let gpu = self.gpu.clone();
        let cb = egui_glow::CallbackFn::new(move |_info, painter| {
            let gl = painter.gl();
            let mut s = gpu.lock().unwrap();
            unsafe {
                if s.ensure(gl) {
                    s.draw(gl, ux, uy, &runs);
                }
            }
        });
        p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
        true
    }

    fn build(&mut self, doc: &Document, ids: &[EntityId], k: f64, o: P2, col: egui::Color32, dashed: bool) {
        let t0 = Instant::now();
        let tol = 0.35 / k;
        let c = col.to_array();
        let dash = if dashed { vec![8.0 / k, -5.0 / k] } else { vec![] };
        let mut data: Vec<u8> = Vec::with_capacity(ids.len() * 48);
        let mut max_rel = 0.0f64;
        let mut nv = 0;
        let mut flat = Vec::new();
        for id in ids {
            let Some(e) = doc.get(*id) else { continue };
            flat.clear();
            doc.flatten(e, &mut flat, 0);
            for f in &flat {
                if matches!(f.geom, Geom::Viewport { .. }) || !doc.is_visible(f) {
                    continue;
                }
                // testi e riempimenti: si evidenzia il contorno
                let polys = match &f.geom {
                    g @ (Geom::Text { .. } | Geom::MText { .. }) => tess::text_frame(g).map(|fr| vec![vec![fr[0], fr[1], fr[2], fr[3], fr[0]]]).unwrap_or_default(),
                    g => tess::tessellate(g, tol),
                };
                for pl in polys {
                    for piece in pattern::apply_pattern(&pl, &dash, 0.0) {
                        for w in piece.windows(2) {
                            for q in [w[0], w[1]] {
                                let (x, y) = (q.x - o.x, q.y - o.y);
                                max_rel = max_rel.max(x.abs()).max(y.abs());
                                data.extend_from_slice(&(x as f32).to_le_bytes());
                                data.extend_from_slice(&(y as f32).to_le_bytes());
                                data.extend_from_slice(&c);
                            }
                            nv += 2;
                        }
                    }
                }
            }
        }
        {
            let mut g = self.gpu.lock().unwrap();
            g.data = Arc::new(data);
            g.gen += 1;
        }
        self.k = k;
        self.origin = o;
        self.max_rel = max_rel;
        self.nv = nv;
        self.build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style { paper_white: false, lwt: false }
    }

    fn quadrato(d: &mut Document, x: f64) {
        let p = |a: f64, b: f64| Vertex { p: p2(a, b), bulge: 0.0 };
        d.add(Geom::Hatch { loops: vec![vec![p(x, 0.0), p(x + 1.0, 0.0), p(x + 1.0, 1.0), p(x, 1.0)]], pattern: "SOLID".into(), scale: 1.0, angle: 0.0, solid: true, lines: vec![], grad: None });
    }

    #[test]
    fn riquadri_e_vicini() {
        let mut d = Document::new();
        for i in 0..100 {
            d.add(Geom::Line { a: p2(i as f64 * 10.0, 0.0), b: p2(i as f64 * 10.0 + 5.0, 5.0) });
        }
        d.add(Geom::Circle { c: p2(500.0, 100.0), r: 7.0 });
        let mut c = Cache::new();
        let st = style();
        c.build(&d, &st, key_of(&d, &st), 1.0, p2(500.0, 0.0));
        assert_eq!(c.bbs.len(), 101);
        assert!((c.bbs[100].min.x - 493.0).abs() < 1e-9 && (c.bbs[100].max.y - 107.0).abs() < 1e-9);
        // vicino a (302,2) c'è solo la linea 30
        let v = c.near(d.ents(), &BBox::from_pts(p2(302.0, 2.0), p2(302.0, 2.0)), 0.5);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, d.ents()[30].id);
        // le linee vanno tutte nella scheda: 2 vertici per segmento, divise in celle
        let n: i32 = c.groups.iter().flat_map(|g| g.chunks.iter()).map(|ch| ch.2 - ch.1).sum();
        assert!(n >= 202, "{n}");
        assert!(c.groups[0].chunks.len() > 1);
        // ogni cella contiene davvero i suoi vertici
        let data = c.gpu.lock().unwrap().data.clone();
        for (b, v0, v1) in c.groups.iter().flat_map(|g| g.chunks.iter()) {
            for i in *v0..*v1 {
                let o = i as usize * STRIDE as usize;
                let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap()) as f64 + 500.0;
                let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap()) as f64;
                assert!(b.inflate(1e-3).contains(p2(x, y)), "{x},{y} fuori da {b:?}");
            }
        }
    }

    #[test]
    fn la_chiave_cambia_con_il_documento() {
        let mut d = Document::new();
        let st = style();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(1.0, 1.0) });
        let k0 = key_of(&d, &st);
        assert_eq!(k0, key_of(&d, &st));
        // una modifica in posto (stesso numero di oggetti) cambia la chiave
        let id = d.ents()[0].id;
        d.get_mut(id).unwrap().geom = Geom::Line { a: p2(0.0, 0.0), b: p2(2.0, 2.0) };
        let k1 = key_of(&d, &st);
        assert_ne!(k0, k1);
        // spegnere un livello la cambia
        d.layer_mut("0").unwrap().on = false;
        assert_ne!(k1, key_of(&d, &st));
        d.layer_mut("0").unwrap().on = true;
        // annulla: il documento salvato torna con la sua chiave
        let mut h = History::new();
        h.push("x", &mut d);
        let k2 = key_of(&d, &st);
        d.touch();
        d.add(Geom::Circle { c: P2::ZERO, r: 1.0 });
        assert_ne!(k2, key_of(&d, &st));
        h.undo(&mut d);
        assert_eq!(d.ents().len(), 1);
        // lo spessore di linea cambia la chiave
        assert_ne!(key_of(&d, &st), key_of(&d, &Style { paper_white: false, lwt: true }));
    }

    #[test]
    fn ritessella_solo_a_vista_ferma_e_lontana() {
        let mut d = Document::new();
        for i in 0..5000 {
            d.add(Geom::Circle { c: p2(i as f64, 0.0), r: 0.4 });
        }
        let st = style();
        let key = key_of(&d, &st);
        let mut c = Cache::new();
        assert!(c.stale(key, 1.0, false));
        c.build(&d, &st, key, 1.0, P2::ZERO);
        assert!(!c.stale(key, 1.0, true));
        assert!(!c.stale(key, 3.0, true));
        // zoom 10x: in movimento si usa la cache, a vista ferma si rifà
        assert!(!c.stale(key, 10.0, false));
        assert!(c.stale(key, 10.0, true));
        assert!(c.stale(key + 1, 1.0, false));
    }

    #[test]
    fn ordine_con_i_pieni() {
        let mut d = Document::new();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(10.0, 0.0) });
        quadrato(&mut d, 0.0);
        d.add(Geom::Line { a: p2(0.0, 0.5), b: p2(10.0, 0.5) });
        let st = style();
        let mut c = Cache::new();
        c.build(&d, &st, key_of(&d, &st), 10.0, P2::ZERO);
        // linea, pieno, poi la seconda linea sopra il pieno
        assert_eq!(c.groups.len(), 2);
        assert_eq!(c.groups[0].cpu.len(), 1);
        assert!(c.pre.is_empty());
        // tanti pieni sparsi: pieni sotto, linee sopra, un solo tratto
        let mut d = Document::new();
        for i in 0..100 {
            d.add(Geom::Line { a: p2(i as f64 * 3.0, 0.0), b: p2(i as f64 * 3.0, 2.0) });
            quadrato(&mut d, i as f64 * 3.0);
        }
        c.build(&d, &st, key_of(&d, &st), 10.0, P2::ZERO);
        assert_eq!(c.groups.len(), 1);
        assert_eq!(c.pre.len(), 100);
    }
}
