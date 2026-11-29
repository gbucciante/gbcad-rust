//! Esportazione dei solidi in formati 3D: glTF binario (.glb), OBJ, 3MF e STEP (AP214, B-rep a
//! facce piane). Ogni solido porta nome e colore; le coordinate sono nelle unità del disegno.

use crate::solid::{cross, len, norm, sub, Mesh3};
use std::fmt::Write;

/// Un solido da esportare: mesh, colore RGB, nome.
pub type Item<'a> = (&'a Mesh3, [u8; 3], &'a str);

fn num(v: f64) -> String {
    let s = format!("{v:.9}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" { "0".into() } else { s }
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/* ---------------- OBJ ---------------- */

/// OBJ con i colori nei vertici (`v x y z r g b`, letti da Blender e MeshLab) e un oggetto per solido.
pub fn obj(items: &[Item]) -> Vec<u8> {
    let mut s = String::from("# GB-CAD: solidi esportati in OBJ (unità del disegno, Z in alto)\n");
    let mut base = 1usize;
    for (m, c, name) in items {
        let _ = writeln!(s, "o {}", name.replace(char::is_whitespace, "_"));
        let (r, g, b) = (c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0);
        for p in &m.pts {
            let _ = writeln!(s, "v {} {} {} {} {} {}", num(p[0]), num(p[1]), num(p[2]), num(r), num(g), num(b));
        }
        for f in &m.faces {
            s.push('f');
            for i in f {
                let _ = write!(s, " {}", base + *i as usize);
            }
            s.push('\n');
        }
        base += m.pts.len();
    }
    s.into_bytes()
}

/* ---------------- glTF ---------------- */

/// glTF 2.0 binario: una mesh per solido, facce piatte (vertici ripetuti per triangolo con la
/// normale della faccia), materiale col colore dell'oggetto. Il glTF ha Y in alto: (x, z, -y).
pub fn glb(items: &[Item]) -> Vec<u8> {
    let mut bin: Vec<u8> = vec![];
    let mut meshes = vec![];
    let mut accessors = vec![];
    let mut views = vec![];
    let mut materials = vec![];
    let mut nodes = vec![];
    for (k, (m, c, name)) in items.iter().enumerate() {
        let tris = m.triangles();
        let mut pos: Vec<[f32; 3]> = Vec::with_capacity(tris.len() * 3);
        let mut nor: Vec<[f32; 3]> = Vec::with_capacity(tris.len() * 3);
        for t in &tris {
            let (a, b, cc) = (m.pts[t[0] as usize], m.pts[t[1] as usize], m.pts[t[2] as usize]);
            let n = norm(cross(sub(b, a), sub(cc, a)));
            for p in [a, b, cc] {
                pos.push([p[0] as f32, p[2] as f32, -p[1] as f32]);
                nor.push([n[0] as f32, n[2] as f32, -n[1] as f32]);
            }
        }
        let mut mn = [f32::MAX; 3];
        let mut mx = [f32::MIN; 3];
        for p in &pos {
            for i in 0..3 {
                mn[i] = mn[i].min(p[i]);
                mx[i] = mx[i].max(p[i]);
            }
        }
        if pos.is_empty() {
            mn = [0.0; 3];
            mx = [0.0; 3];
        }
        for (data, is_pos) in [(&pos, true), (&nor, false)] {
            let off = bin.len();
            for v in data.iter() {
                for x in v {
                    bin.extend_from_slice(&x.to_le_bytes());
                }
            }
            views.push(format!(r#"{{"buffer":0,"byteOffset":{off},"byteLength":{},"target":34962}}"#, data.len() * 12));
            let g = |v: f32| num(v as f64);
            let mm = if is_pos { format!(r#","min":[{},{},{}],"max":[{},{},{}]"#, g(mn[0]), g(mn[1]), g(mn[2]), g(mx[0]), g(mx[1]), g(mx[2])) } else { String::new() };
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"{mm}}}"#, views.len() - 1, data.len()));
        }
        // colore sRGB → lineare per il fattore di base
        let lin = |v: u8| (v as f64 / 255.0).powf(2.2);
        materials.push(format!(r#"{{"name":"{}","pbrMetallicRoughness":{{"baseColorFactor":[{},{},{},1],"metallicFactor":0,"roughnessFactor":0.8}}}}"#, json_esc(name), num(lin(c[0])), num(lin(c[1])), num(lin(c[2]))));
        meshes.push(format!(r#"{{"name":"{}","primitives":[{{"attributes":{{"POSITION":{},"NORMAL":{}}},"material":{k}}}]}}"#, json_esc(name), accessors.len() - 2, accessors.len() - 1));
        nodes.push(format!(r#"{{"name":"{}","mesh":{k}}}"#, json_esc(name)));
    }
    let node_ids: Vec<String> = (0..nodes.len()).map(|i| i.to_string()).collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"GB-CAD"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
        node_ids.join(","),
        nodes.join(","),
        meshes.join(","),
        materials.join(","),
        accessors.join(","),
        views.join(","),
        bin.len()
    );
    let mut jb = json.into_bytes();
    while jb.len() % 4 != 0 {
        jb.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn json_esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/* ---------------- 3MF ---------------- */

/// 3MF (per la stampa 3D): un oggetto per solido, colori come materiali di base, millimetri.
pub fn three_mf(items: &[Item]) -> Vec<u8> {
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="it-IT" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <metadata name="Application">GB-CAD</metadata>
 <resources>
  <basematerials id="1">
"#);
    for (_, c, name) in items {
        let _ = writeln!(x, r##"   <base name="{}" displaycolor="#{:02X}{:02X}{:02X}"/>"##, esc_xml(name), c[0], c[1], c[2]);
    }
    x.push_str("  </basematerials>\n");
    for (k, (m, _, name)) in items.iter().enumerate() {
        let _ = writeln!(x, r#"  <object id="{}" type="model" name="{}" pid="1" pindex="{k}">"#, k + 2, esc_xml(name));
        x.push_str("   <mesh>\n    <vertices>\n");
        for p in &m.pts {
            let _ = writeln!(x, r#"     <vertex x="{}" y="{}" z="{}"/>"#, num(p[0]), num(p[1]), num(p[2]));
        }
        x.push_str("    </vertices>\n    <triangles>\n");
        for t in m.triangles() {
            let _ = writeln!(x, r#"     <triangle v1="{}" v2="{}" v3="{}"/>"#, t[0], t[1], t[2]);
        }
        x.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    x.push_str(" </resources>\n <build>\n");
    for k in 0..items.len() {
        let _ = writeln!(x, r#"  <item objectid="{}"/>"#, k + 2);
    }
    x.push_str(" </build>\n</model>\n");
    let types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>
"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>
"#;
    zip_stored(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", rels.as_bytes()), ("3D/3dmodel.model", x.as_bytes())])
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c = table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// Archivio ZIP senza compressione (basta per 3MF).
pub fn zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = vec![];
    let mut central = vec![];
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        le32(&mut out, 0x0403_4b50);
        le16(&mut out, 20);
        le16(&mut out, 0);
        le16(&mut out, 0);
        le16(&mut out, 0);
        le16(&mut out, 0x21);
        le32(&mut out, crc);
        le32(&mut out, data.len() as u32);
        le32(&mut out, data.len() as u32);
        le16(&mut out, name.len() as u16);
        le16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        le32(&mut central, 0x0201_4b50);
        le16(&mut central, 20);
        le16(&mut central, 20);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0x21);
        le32(&mut central, crc);
        le32(&mut central, data.len() as u32);
        le32(&mut central, data.len() as u32);
        le16(&mut central, name.len() as u16);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, 0);
        le32(&mut central, off);
        central.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    let cd_len = central.len() as u32;
    out.extend_from_slice(&central);
    le32(&mut out, 0x0605_4b50);
    le16(&mut out, 0);
    le16(&mut out, 0);
    le16(&mut out, files.len() as u16);
    le16(&mut out, files.len() as u16);
    le32(&mut out, cd_len);
    le32(&mut out, cd_off);
    le16(&mut out, 0);
    out
}

/* ---------------- STEP ---------------- */

/// STEP AP214: ogni solido è un MANIFOLD_SOLID_BREP con facce piane (ADVANCED_FACE su PLANE),
/// spigoli rettilinei condivisi fra le facce. Si apre in FreeCAD, Fusion, SolidWorks, Inventor.
pub fn step(items: &[Item], name: &str) -> Vec<u8> {
    let mut d: Vec<String> = vec![];
    let add = |d: &mut Vec<String>, s: String| -> usize {
        d.push(s);
        d.len()
    };
    let nm = name.replace('\'', "");
    let ctx = add(&mut d, "APPLICATION_CONTEXT('core data for automotive mechanical design processes')".into());
    add(&mut d, format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{ctx})"));
    let pctx = add(&mut d, format!("PRODUCT_CONTEXT('',#{ctx},'mechanical')"));
    let prod = add(&mut d, format!("PRODUCT('{nm}','{nm}','',(#{pctx}))"));
    let pdf = add(&mut d, format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
    let pdc = add(&mut d, format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{ctx},'design')"));
    let pd = add(&mut d, format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = add(&mut d, format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    add(&mut d, format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{prod}))"));
    let lu = add(&mut d, "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let au = add(&mut d, "(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let su = add(&mut d, "(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let unc = add(&mut d, format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{lu},'distance_accuracy_value','confusion accuracy')"));
    let gctx = add(&mut d, format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{lu},#{au},#{su}))REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'))"));
    let o = add(&mut d, "CARTESIAN_POINT('',(0.,0.,0.))".into());
    let dz = add(&mut d, "DIRECTION('',(0.,0.,1.))".into());
    let dx = add(&mut d, "DIRECTION('',(1.,0.,0.))".into());
    let ax = add(&mut d, format!("AXIS2_PLACEMENT_3D('',#{o},#{dz},#{dx})"));
    let f = |v: f64| {
        let s = num(v);
        if s.contains('.') || s.contains('E') { s } else { format!("{s}.") }
    };
    let mut breps = vec![];
    for (m, _, sname) in items {
        let pt: Vec<usize> = m.pts.iter().map(|p| add(&mut d, format!("CARTESIAN_POINT('',({},{},{}))", f(p[0]), f(p[1]), f(p[2])))).collect();
        let vx: Vec<usize> = pt.iter().map(|p| add(&mut d, format!("VERTEX_POINT('',#{p})"))).collect();
        let mut edges: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
        let mut faces = vec![];
        for (fi, fv) in m.faces.iter().enumerate() {
            let mut oes = vec![];
            for i in 0..fv.len() {
                let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
                if a == b {
                    continue;
                }
                let key = (a.min(b), a.max(b));
                let e = match edges.get(&key) {
                    Some(e) => *e,
                    None => {
                        let (pa, pb) = (m.pts[key.0 as usize], m.pts[key.1 as usize]);
                        let v = sub(pb, pa);
                        let l = len(v).max(1e-12);
                        let dir = add(&mut d, format!("DIRECTION('',({},{},{}))", f(v[0] / l), f(v[1] / l), f(v[2] / l)));
                        let vec = add(&mut d, format!("VECTOR('',#{dir},{})", f(l)));
                        let line = add(&mut d, format!("LINE('',#{},#{vec})", pt[key.0 as usize]));
                        let e = add(&mut d, format!("EDGE_CURVE('',#{},#{},#{line},.T.)", vx[key.0 as usize], vx[key.1 as usize]));
                        edges.insert(key, e);
                        e
                    }
                };
                let same = a < b;
                oes.push(add(&mut d, format!("ORIENTED_EDGE('',*,*,#{e},{})", if same { ".T." } else { ".F." })));
            }
            if oes.len() < 3 {
                continue;
            }
            let list: Vec<String> = oes.iter().map(|i| format!("#{i}")).collect();
            let lp = add(&mut d, format!("EDGE_LOOP('',({}))", list.join(",")));
            let bound = add(&mut d, format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
            let n = norm(m.normal(fi));
            let p0 = m.pts[fv[0] as usize];
            let e1 = sub(m.pts[fv[1] as usize], p0);
            let r = norm(sub(e1, crate::solid::mul(n, crate::solid::dot(e1, n))));
            let nd = add(&mut d, format!("DIRECTION('',({},{},{}))", f(n[0]), f(n[1]), f(n[2])));
            let rd = add(&mut d, format!("DIRECTION('',({},{},{}))", f(r[0]), f(r[1]), f(r[2])));
            let pa = add(&mut d, format!("AXIS2_PLACEMENT_3D('',#{},#{nd},#{rd})", pt[fv[0] as usize]));
            let pl = add(&mut d, format!("PLANE('',#{pa})"));
            faces.push(add(&mut d, format!("ADVANCED_FACE('',(#{bound}),#{pl},.T.)")));
        }
        let list: Vec<String> = faces.iter().map(|i| format!("#{i}")).collect();
        let sh = add(&mut d, format!("CLOSED_SHELL('',({}))", list.join(",")));
        breps.push(add(&mut d, format!("MANIFOLD_SOLID_BREP('{}',#{sh})", sname.replace('\'', ""))));
    }
    let mut items_l: Vec<String> = vec![format!("#{ax}")];
    items_l.extend(breps.iter().map(|i| format!("#{i}")));
    let rep = add(&mut d, format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',({}),#{gctx})", items_l.join(",")));
    add(&mut d, format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    let mut s = String::from("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('GB-CAD solids'),'2;1');\n");
    let _ = writeln!(s, "FILE_NAME('{nm}.step','2026-01-01T00:00:00',(''),(''),'GB-CAD','GB-CAD','');");
    s.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
    for (i, l) in d.iter().enumerate() {
        let _ = writeln!(s, "#{}={};", i + 1, l);
    }
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    s.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::make_box;

    fn cube() -> Mesh3 {
        make_box([0.0, 0.0, 0.0], [10.0, 20.0, 30.0])
    }

    #[test]
    fn obj_e_glb() {
        let m = cube();
        let o = String::from_utf8(obj(&[(&m, [255, 0, 0], "A"), (&m, [0, 255, 0], "B")])).unwrap();
        assert_eq!(o.lines().filter(|l| l.starts_with("v ")).count(), 16);
        assert!(o.lines().any(|l| l.starts_with("f ") && l.contains(" 9")));
        assert!(o.contains("v 10 20 30 1 0 0"));
        let g = glb(&[(&m, [255, 0, 0], "A")]);
        assert_eq!(&g[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(g[8..12].try_into().unwrap()) as usize, g.len());
        let jl = u32::from_le_bytes(g[12..16].try_into().unwrap()) as usize;
        let json = std::str::from_utf8(&g[20..20 + jl]).unwrap();
        assert!(json.contains(r#""count":36"#), "{json}");
        // la Y del glTF è la Z del disegno
        assert!(json.contains(r#""max":[10,30,0]"#), "{json}");
        let bl = u32::from_le_bytes(g[20 + jl..24 + jl].try_into().unwrap()) as usize;
        assert_eq!(bl, 36 * 12 * 2);
    }

    #[test]
    fn tre_mf_zip_valido() {
        let m = cube();
        let z = three_mf(&[(&m, [10, 20, 30], "pezzo")]);
        assert_eq!(&z[0..4], &[0x50, 0x4b, 0x03, 0x04]);
        let s = String::from_utf8_lossy(&z);
        assert!(s.contains("3D/3dmodel.model") && s.contains("<triangle v1=") && s.contains("#0A141E"));
        // CRC noto
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // la directory centrale è alla fine
        let e = z.len() - 22;
        assert_eq!(&z[e..e + 4], &[0x50, 0x4b, 0x05, 0x06]);
    }

    #[test]
    fn step_brep_coerente() {
        let m = cube();
        let s = String::from_utf8(step(&[(&m, [0, 0, 0], "cubo")], "prova")).unwrap();
        assert!(s.starts_with("ISO-10303-21;") && s.trim_end().ends_with("END-ISO-10303-21;"));
        assert_eq!(s.matches("ADVANCED_FACE").count(), 6);
        assert_eq!(s.matches("EDGE_CURVE").count(), 12);
        assert_eq!(s.matches("VERTEX_POINT").count(), 8);
        // ogni spigolo è usato due volte, una per verso
        assert_eq!(s.matches("ORIENTED_EDGE").count(), 24);
        assert_eq!(s.matches(",.T.)").count() - s.matches("EDGE_CURVE").count() - s.matches("FACE_OUTER_BOUND").count() - s.matches("ADVANCED_FACE").count(), 12);
        // tutti i riferimenti #n esistono
        let n = s.lines().filter(|l| l.starts_with('#')).count();
        for cap in s.split('#').skip(1) {
            let id: String = cap.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(i) = id.parse::<usize>() {
                assert!(i >= 1 && i <= n, "#{i}");
            }
        }
    }
}
