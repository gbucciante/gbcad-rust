//! Il modello a oggetti di AutoCAD visto da VBA: Application, ThisDrawing, ModelSpace,
//! Utility, Layers, SelectionSets e gli oggetti del disegno (AcadLine, AcadCircle…).
//!
//! Gli oggetti del disegno si leggono e si scrivono con le stesse richieste di AutoLISP
//! (ENTGET / ENTMOD / ENTMAKE), più alcune richieste "Ext" per ciò che LISP non ha.

use std::cell::RefCell;
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

use gbcad_lisp::{InKind, Req, DV};

use crate::value::*;
use crate::vm::*;

type Out = (Value, Vec<(usize, Value)>);

pub fn pt_val(x: f64, y: f64, z: f64) -> Value {
    Value::Arr(Box::new(Array::from_vec(vec![Value::Dbl(x), Value::Dbl(y), Value::Dbl(z)], Ty::Double)))
}
fn dbl_arr(v: Vec<f64>) -> Value {
    let mut a = Array::from_vec(v.into_iter().map(Value::Dbl).collect(), Ty::Double);
    if a.data.is_empty() {
        a.len = vec![0];
    }
    Value::Arr(Box::new(a))
}
fn obj_arr(v: Vec<Value>) -> Value {
    Value::Arr(Box::new(Array::from_vec(v, Ty::Object)))
}
fn ent(id: u64) -> Value {
    Value::Obj(Rc::new(Obj::Ent(id)))
}
fn dvp(x: f64, y: f64, z: f64) -> DV {
    DV::pt(x, y, z)
}
fn ok(v: Value) -> R<Out> {
    Ok((v, vec![]))
}
fn arg(a: &[Value], i: usize) -> Option<&Value> {
    match a.get(i) {
        None | Some(Value::Missing) => None,
        Some(v) => Some(v),
    }
}
fn no_member<T>(cls: &str, m: &str) -> R<T> {
    err(438, format!("{} ({cls}.{})", std_msg(438), title_case(m)))
}
fn title_case(m: &str) -> String {
    let mut c = m.chars();
    match c.next() {
        Some(f) => f.to_string() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}
fn norm_ang(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if (r - TAU).abs() < 1e-12 {
        0.0
    } else {
        r
    }
}

/// (codice, tipo) delle proprietà semplici, per tipo di oggetto DXF.
#[derive(Clone, Copy, PartialEq)]
enum PK {
    S,
    F,
    I,
    P,
    Closed,
}

fn prop_code(kind: &str, p: &str) -> Option<(i64, PK)> {
    use PK::*;
    Some(match (kind, p) {
        (_, "LAYER") => (8, S),
        (_, "LINETYPE") => (6, S),
        (_, "COLOR") => (62, I),
        (_, "LINEWEIGHT") => (370, I),
        (_, "LINETYPESCALE") => (48, F),
        (_, "HANDLE") => (5, S),
        ("LINE", "STARTPOINT") => (10, P),
        ("LINE", "ENDPOINT") => (11, P),
        ("CIRCLE" | "ARC" | "ELLIPSE", "CENTER") => (10, P),
        ("CIRCLE" | "ARC", "RADIUS") => (40, F),
        ("ARC", "STARTANGLE") => (50, F),
        ("ARC", "ENDANGLE") => (51, F),
        ("TEXT" | "MTEXT" | "ATTDEF", "TEXTSTRING") => (1, S),
        ("TEXT" | "MTEXT" | "ATTDEF" | "INSERT" | "IMAGE", "INSERTIONPOINT") => (10, P),
        ("TEXT" | "MTEXT" | "ATTDEF", "HEIGHT") => (40, F),
        ("TEXT" | "MTEXT" | "ATTDEF" | "INSERT" | "IMAGE", "ROTATION") => (50, F),
        ("TEXT" | "MTEXT" | "ATTDEF", "STYLENAME") => (7, S),
        ("TEXT", "SCALEFACTOR") => (41, F),
        ("TEXT", "TEXTALIGNMENTPOINT") => (11, P),
        ("MTEXT", "WIDTH") => (41, F),
        ("MTEXT", "ATTACHMENTPOINT") => (71, I),
        ("ATTDEF", "TAGSTRING") => (2, S),
        ("ATTDEF", "PROMPTSTRING") => (3, S),
        ("INSERT", "NAME") | ("INSERT", "EFFECTIVENAME") => (2, S),
        ("INSERT", "XSCALEFACTOR") => (41, F),
        ("INSERT", "YSCALEFACTOR") => (42, F),
        ("INSERT", "ZSCALEFACTOR") => (43, F),
        ("POINT", "COORDINATES") => (10, P),
        ("ELLIPSE", "MAJORAXIS") => (11, P),
        ("ELLIPSE", "RADIUSRATIO") => (40, F),
        ("ELLIPSE", "STARTPARAMETER") => (41, F),
        ("ELLIPSE", "ENDPARAMETER") => (42, F),
        ("LWPOLYLINE", "CONSTANTWIDTH") => (43, F),
        ("LWPOLYLINE", "CLOSED") => (70, Closed),
        ("HATCH", "PATTERNNAME") => (2, S),
        ("HATCH", "PATTERNSCALE") => (41, F),
        ("HATCH", "PATTERNANGLE") => (52, F),
        ("DIMENSION", "TEXTOVERRIDE") => (1, S),
        ("DIMENSION", "STYLENAME") => (3, S),
        ("DIMENSION", "TEXTPOSITION") => (10, P),
        ("IMAGE", "IMAGEFILE") => (1, S),
        ("IMAGE", "WIDTH") => (40, F),
        ("IMAGE", "HEIGHT") => (41, F),
        _ => return None,
    })
}

fn class_of(kind: &str) -> &'static str {
    match kind {
        "LINE" => "AcDbLine",
        "CIRCLE" => "AcDbCircle",
        "ARC" => "AcDbArc",
        "LWPOLYLINE" | "POLYLINE" => "AcDbPolyline",
        "TEXT" => "AcDbText",
        "MTEXT" => "AcDbMText",
        "INSERT" => "AcDbBlockReference",
        "POINT" => "AcDbPoint",
        "ELLIPSE" => "AcDbEllipse",
        "SPLINE" => "AcDbSpline",
        "HATCH" => "AcDbHatch",
        "DIMENSION" => "AcDbDimension",
        "SOLID" | "TRACE" => "AcDbTrace",
        "ATTDEF" => "AcDbAttributeDefinition",
        "IMAGE" => "AcDbRasterImage",
        "MULTILEADER" | "LEADER" => "AcDbMLeader",
        "ACAD_TABLE" => "AcDbTable",
        "WIPEOUT" => "AcDbWipeout",
        "VIEWPORT" => "AcDbViewport",
        "REGION" => "AcDbRegion",
        "3DSOLID" => "AcDb3dSolid",
        _ => "AcDbEntity",
    }
}
/// Il nome della classe VBA (TypeOf … Is AcadLine).
fn vba_class(kind: &str) -> &'static str {
    match kind {
        "LINE" => "ACADLINE",
        "CIRCLE" => "ACADCIRCLE",
        "ARC" => "ACADARC",
        "LWPOLYLINE" | "POLYLINE" => "ACADLWPOLYLINE",
        "TEXT" => "ACADTEXT",
        "MTEXT" => "ACADMTEXT",
        "INSERT" => "ACADBLOCKREFERENCE",
        "POINT" => "ACADPOINT",
        "ELLIPSE" => "ACADELLIPSE",
        "SPLINE" => "ACADSPLINE",
        "HATCH" => "ACADHATCH",
        "DIMENSION" => "ACADDIMENSION",
        "SOLID" | "TRACE" => "ACADSOLID",
        "ATTDEF" => "ACADATTRIBUTE",
        "IMAGE" => "ACADRASTERIMAGE",
        "MULTILEADER" | "LEADER" => "ACADMLEADER",
        "ACAD_TABLE" => "ACADTABLE",
        "REGION" => "ACADREGION",
        "3DSOLID" => "ACAD3DSOLID",
        _ => "ACADENTITY",
    }
}

fn groups(l: &DV) -> Vec<(i64, DV)> {
    l.items().into_iter().filter_map(|x| x.as_group().map(|(c, v)| (c, v.clone()))).collect()
}
fn gget(g: &[(i64, DV)], c: i64) -> Option<&DV> {
    g.iter().find(|x| x.0 == c).map(|x| &x.1)
}
fn gset(g: &mut Vec<(i64, DV)>, c: i64, v: DV) {
    match g.iter_mut().find(|x| x.0 == c) {
        Some(x) => x.1 = v,
        None => g.push((c, v)),
    }
}
fn to_list(g: Vec<(i64, DV)>) -> DV {
    DV::list(g.into_iter().map(|(c, v)| DV::group(c, v)).collect())
}
fn dv_xyz(d: &DV) -> Option<(f64, f64, f64)> {
    d.point()
}

impl Vm {
    /* ---------------- conversioni ---------------- */

    pub(crate) fn val_pt(&self, v: &Value) -> R<(f64, f64, f64)> {
        match v {
            Value::Arr(a) if a.data.len() >= 2 => {
                let x = self.to_f(&a.data[0])?;
                let y = self.to_f(&a.data[1])?;
                let z = if a.data.len() > 2 { self.to_f(&a.data[2])? } else { 0.0 };
                Ok((x, y, z))
            }
            _ => err(5, "Serve un punto: una matrice di 3 Double (es. Dim p(0 To 2) As Double)"),
        }
    }
    fn arg_pt(&self, a: &[Value], i: usize) -> R<(f64, f64, f64)> {
        match arg(a, i) {
            Some(v) => self.val_pt(v),
            None => std_err(449),
        }
    }
    fn arg_f(&self, a: &[Value], i: usize) -> R<f64> {
        match arg(a, i) {
            Some(v) => self.to_f(v),
            None => std_err(449),
        }
    }
    fn arg_s(&self, a: &[Value], i: usize) -> R<String> {
        match arg(a, i) {
            Some(v) => self.to_s(v),
            None => std_err(449),
        }
    }
    fn flat(&self, v: &Value) -> R<Vec<f64>> {
        match v {
            Value::Arr(a) => a.data.iter().map(|x| self.to_f(x)).collect(),
            _ => std_err(13),
        }
    }
    pub(crate) fn dv_val(&self, d: &DV) -> Value {
        match d {
            DV::Nil => Value::Empty,
            DV::T => Value::Bool(true),
            DV::Int(i) => Value::Int(*i),
            DV::Real(x) => Value::Dbl(*x),
            DV::Str(s) | DV::Sym(s) => Value::Str(s.clone()),
            DV::Ename(id) => ent(*id),
            DV::Ss(ids) => obj_arr(ids.iter().map(|i| ent(*i)).collect()),
            DV::Pair(..) => match d.point() {
                Some((x, y, z)) => pt_val(x, y, z),
                None => Value::Arr(Box::new(Array::from_vec(d.items().into_iter().map(|x| self.dv_val(x)).collect(), Ty::Variant))),
            },
        }
    }
    pub(crate) fn val_dv(&self, v: &Value) -> R<DV> {
        Ok(match v {
            Value::Empty | Value::Missing | Value::Null | Value::Nothing => DV::Nil,
            Value::Bool(b) => DV::Int(if *b { 1 } else { 0 }),
            Value::Int(i) => DV::Int(*i),
            Value::Dbl(x) | Value::Date(x) => DV::Real(*x),
            Value::Str(s) => DV::Str(s.clone()),
            Value::Arr(a) => {
                if a.data.len() <= 3 && a.data.iter().all(|x| matches!(x, Value::Int(_) | Value::Dbl(_))) {
                    let (x, y, z) = self.val_pt(v)?;
                    dvp(x, y, z)
                } else {
                    DV::list(a.data.iter().map(|x| self.val_dv(x)).collect::<R<_>>()?)
                }
            }
            Value::Obj(o) => match &**o {
                Obj::Ent(id) => DV::Ename(*id),
                _ => return std_err(13),
            },
            Value::Udt(_) => return std_err(13),
        })
    }
    fn ids_of(&self, v: &Value) -> R<Vec<u64>> {
        match v {
            Value::Arr(a) => a.data.iter().map(|x| self.id_of(x)).collect(),
            v => Ok(vec![self.id_of(v)?]),
        }
    }
    fn id_of(&self, v: &Value) -> R<u64> {
        match v {
            Value::Obj(o) => match &**o {
                Obj::Ent(id) => Ok(*id),
                _ => std_err(13),
            },
            Value::Nothing => std_err(91),
            _ => std_err(424),
        }
    }

    /* ---------------- richieste al CAD ---------------- */

    fn entget(&mut self, id: u64) -> R<Vec<(i64, DV)>> {
        let l = self.req(Req::EntGet(id))?;
        if l.is_nil() {
            return err(-2145386420, "L'oggetto è stato cancellato");
        }
        Ok(groups(&l))
    }
    fn entmod(&mut self, g: Vec<(i64, DV)>) -> R<()> {
        let r = self.req(Req::EntMod(to_list(g)))?;
        if r.is_nil() {
            return err(-2145386493, "Valore della proprietà non valido");
        }
        Ok(())
    }
    fn make(&mut self, paper: bool, g: Vec<(i64, DV)>) -> R<Value> {
        let r = self.ext("MAKE", vec![DV::Int(paper as i64), to_list(g)])?;
        match r {
            DV::Ename(id) => Ok(ent(id)),
            _ => err(-2145386493, "Impossibile creare l'oggetto"),
        }
    }
    fn ss_val(&self, d: &DV) -> Vec<u64> {
        match d {
            DV::Ss(v) => v.clone(),
            DV::Ename(e) => vec![*e],
            _ => d.items().into_iter().filter_map(|x| if let DV::Ename(e) = x { Some(*e) } else { None }).collect(),
        }
    }
    fn getvar(&mut self, n: &str) -> R<Value> {
        let v = self.req(Req::GetVar(n.to_uppercase()))?;
        Ok(self.dv_val(&v))
    }

    /* ---------------- dispatch ---------------- */

    pub(crate) fn obj_call(&mut self, o: &Rc<Obj>, m: &str, a: Vec<Value>) -> R<Out> {
        match &**o {
            Obj::App => self.app_call(m, a),
            Obj::Documents => match m {
                "COUNT" => ok(Value::Int(1)),
                "ITEM" | "" => ok(self.single("doc", || Obj::Doc)),
                _ => no_member("AcadDocuments", m),
            },
            Obj::Doc => self.doc_call(m, a),
            Obj::Space(paper) => self.space_call(*paper, m, a),
            Obj::Utility => self.util_call(m, a),
            Obj::Layers => self.layers_call(m, a),
            Obj::Layer(n) => self.layer_call(n, m, a),
            Obj::Blocks => self.blocks_call(m, a),
            Obj::Block(n) => match m {
                "NAME" => ok(Value::Str(n.clone())),
                "ISLAYOUT" => ok(Value::Bool(n.starts_with('*'))),
                "ISXREF" | "ISDYNAMICBLOCK" => ok(Value::Bool(false)),
                _ => no_member("AcadBlock", m),
            },
            Obj::Ent(id) => self.ent_call(*id, m, a),
            Obj::Attr(id, tag) => self.attr_call(*id, tag, m, a),
            Obj::SelSets => self.selsets_call(m, a),
            Obj::SelSet(s) => self.selset_call(o, s, m, a),
            Obj::Debug => match m {
                "PRINT" => {
                    let s = a.iter().map(|v| self.to_s_lossy(v)).collect::<Vec<_>>().join(" ");
                    self.debug_print(&s, true)?;
                    ok(Value::Empty)
                }
                "ASSERT" => {
                    if let Some(v) = a.first() {
                        if !self.truthy(v)? {
                            return Err(Ctl::End(Some("Debug.Assert: condizione falsa".into())));
                        }
                    }
                    ok(Value::Empty)
                }
                _ => no_member("Debug", m),
            },
            Obj::Err => match m {
                "NUMBER" | "" => ok(Value::Int(self.err.num)),
                "DESCRIPTION" => ok(Value::Str(self.err.desc.clone())),
                "SOURCE" => ok(Value::Str(self.err.source.clone())),
                "HELPFILE" | "HELPCONTEXT" | "LASTDLLERROR" => ok(Value::Int(0)),
                "CLEAR" => {
                    self.err = ErrInfo::default();
                    ok(Value::Empty)
                }
                "RAISE" => {
                    let n = match arg(&a, 0) {
                        Some(v) => self.to_i(v)?,
                        None => return std_err(449),
                    };
                    let d = match arg(&a, 2) {
                        Some(v) => self.to_s(v)?,
                        None => std_msg(n).to_string(),
                    };
                    err(n, d)
                }
                _ => no_member("ErrObject", m),
            },
            Obj::Collection(c) => self.coll_call(c, m, a),
            Obj::Dict(d, cmp) => self.dict_call(d, cmp, m, a),
            Obj::Preferences => ok(Value::Empty),
        }
    }

    pub(crate) fn obj_let(&mut self, o: &Rc<Obj>, m: &str, a: Vec<Value>, v: Value) -> R<()> {
        match &**o {
            Obj::Doc => match m {
                "ACTIVELAYER" => {
                    let name = match &v {
                        Value::Obj(l) => match &**l {
                            Obj::Layer(n) => n.clone(),
                            _ => return std_err(13),
                        },
                        v => self.to_s(v)?,
                    };
                    self.req(Req::SetVar("CLAYER".into(), DV::Str(name)))?;
                    Ok(())
                }
                "ACTIVESPACE" => {
                    let paper = self.to_i(&v)? == 0;
                    self.ext("SETSPACE", vec![DV::Int(paper as i64)])?;
                    Ok(())
                }
                "ELEVATIONMODELSPACE" | "ELEVATIONPAPERSPACE" => {
                    let x = self.to_f(&v)?;
                    self.req(Req::SetVar("ELEVATION".into(), DV::Real(x)))?;
                    Ok(())
                }
                _ => no_member("AcadDocument", m),
            },
            Obj::Layer(n) => {
                let val = self.val_dv(&v)?;
                self.ext("LAYERSET", vec![DV::Str(n.clone()), DV::Str(m.to_string()), val])?;
                Ok(())
            }
            Obj::Ent(id) => self.ent_let(*id, m, a, v),
            Obj::Attr(id, tag) => match m {
                "TEXTSTRING" => {
                    let s = self.to_s(&v)?;
                    self.ext("ATTRSET", vec![DV::Ename(*id), DV::Str(tag.clone()), DV::Str(s)])?;
                    Ok(())
                }
                _ => no_member("AcadAttributeReference", m),
            },
            Obj::Err => {
                match m {
                    "NUMBER" | "" => self.err.num = self.to_i(&v)?,
                    "DESCRIPTION" => self.err.desc = self.to_s(&v)?,
                    "SOURCE" => self.err.source = self.to_s(&v)?,
                    _ => return no_member("ErrObject", m),
                }
                Ok(())
            }
            Obj::Dict(d, cmp) => match m {
                "ITEM" | "" => {
                    let k = a.first().cloned().unwrap_or(Value::Empty);
                    let text = *cmp.borrow();
                    let mut d = d.borrow_mut();
                    match d.iter_mut().find(|x| self.key_eq(&x.0, &k, text)) {
                        Some(x) => x.1 = v,
                        None => d.push((k, v)),
                    }
                    Ok(())
                }
                "COMPAREMODE" => {
                    *cmp.borrow_mut() = self.to_i(&v)? == 1;
                    Ok(())
                }
                _ => no_member("Dictionary", m),
            },
            Obj::App | Obj::Preferences => Ok(()),
            other => err(438, format!("{} ({}.{})", std_msg(438), other.class_name(), title_case(m))),
        }
    }

    pub(crate) fn obj_items(&mut self, o: &Rc<Obj>) -> R<Vec<Value>> {
        match &**o {
            Obj::Space(paper) => {
                let r = self.ext("SPACEENTS", vec![DV::Int(*paper as i64)])?;
                Ok(self.ss_val(&r).into_iter().map(ent).collect())
            }
            Obj::Layers => {
                let r = self.ext("LAYERS", vec![])?;
                Ok(r.items().into_iter().filter_map(|x| x.as_str()).map(|n| Value::Obj(Rc::new(Obj::Layer(n.to_string())))).collect())
            }
            Obj::Blocks => {
                let r = self.ext("BLOCKS", vec![])?;
                Ok(r.items().into_iter().filter_map(|x| x.as_str()).map(|n| Value::Obj(Rc::new(Obj::Block(n.to_string())))).collect())
            }
            Obj::SelSets => Ok(self.selsets.iter().map(|s| Value::Obj(s.clone())).collect()),
            Obj::SelSet(s) => Ok(s.borrow().ids.iter().map(|i| ent(*i)).collect()),
            Obj::Collection(c) => Ok(c.borrow().iter().map(|x| x.1.clone()).collect()),
            Obj::Dict(d, _) => Ok(d.borrow().iter().map(|x| x.0.clone()).collect()),
            Obj::Documents => Ok(vec![self.single("doc", || Obj::Doc)]),
            _ => err(438, "L'oggetto non è un insieme: For Each non si può usare"),
        }
    }

    pub(crate) fn ent_kind(&mut self, id: u64) -> R<String> {
        let g = self.entget(id)?;
        Ok(gget(&g, 0).and_then(|v| v.as_str()).unwrap_or("").to_string())
    }

    pub(crate) fn type_is_ent(&mut self, id: u64, t: &str) -> bool {
        if matches!(t, "ACADENTITY" | "ACADOBJECT" | "OBJECT") {
            return true;
        }
        let k = self.ent_kind(id).unwrap_or_default();
        let c = vba_class(&k);
        c == t || (t == "ACADPOLYLINE" && c == "ACADLWPOLYLINE") || (t == "ACADDIMALIGNED" || t == "ACADDIMROTATED") && c == "ACADDIMENSION"
    }

    /* ---------------- Application ---------------- */

    fn app_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        match m {
            "ACTIVEDOCUMENT" => ok(self.single("doc", || Obj::Doc)),
            "DOCUMENTS" => ok(self.single("docs", || Obj::Documents)),
            "APPLICATION" => ok(self.single("app", || Obj::App)),
            "NAME" | "CAPTION" => ok(Value::str("GB-CAD")),
            "VERSION" => ok(Value::str("24.0s (GB-CAD)")),
            "FULLNAME" => ok(Value::Str(std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default())),
            "PATH" => ok(Value::Str(std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_string_lossy().to_string())).unwrap_or_default())),
            "VISIBLE" => ok(Value::Bool(true)),
            "WINDOWSTATE" => ok(Value::Int(3)),
            "LOCALEID" => ok(Value::Int(1040)),
            "PREFERENCES" => ok(self.single("prefs", || Obj::Preferences)),
            "UPDATE" => ok(Value::Empty),
            "ZOOMEXTENTS" | "ZOOMALL" | "ZOOMPREVIOUS" => {
                self.ext("ZOOM", vec![DV::Str(m[4..].to_string())])?;
                ok(Value::Empty)
            }
            "ZOOMWINDOW" => {
                let (x1, y1, z1) = self.arg_pt(&a, 0)?;
                let (x2, y2, z2) = self.arg_pt(&a, 1)?;
                self.ext("ZOOM", vec![DV::Str("WINDOW".into()), dvp(x1, y1, z1), dvp(x2, y2, z2)])?;
                ok(Value::Empty)
            }
            "ZOOMSCALED" => {
                let k = self.arg_f(&a, 0)?;
                self.ext("ZOOM", vec![DV::Str("SCALED".into()), DV::Real(k)])?;
                ok(Value::Empty)
            }
            "ZOOMCENTER" => {
                let (x, y, z) = self.arg_pt(&a, 0)?;
                let h = self.arg_f(&a, 1)?;
                self.ext("ZOOM", vec![DV::Str("CENTER".into()), dvp(x, y, z), DV::Real(h)])?;
                ok(Value::Empty)
            }
            "ZOOMPICKWINDOW" => {
                self.req(Req::Command(vec![DV::Str("_ZOOM".into()), DV::Str("_W".into()), DV::Str("\\".into()), DV::Str("\\".into())]))?;
                ok(Value::Empty)
            }
            "RUNMACRO" => {
                let n = self.arg_s(&a, 0)?;
                let Some((mi, p)) = self.find_proc(&n, 0) else {
                    return err(-2147352573, format!("Macro non trovata: {n}"));
                };
                self.run_proc(mi, p, a[1..].iter().cloned().map(Some).collect())?;
                ok(Value::Empty)
            }
            "LOADDVB" | "UNLOADDVB" | "LOADARX" | "UNLOADARX" => {
                let p = self.arg_s(&a, 0)?;
                self.ext(m, vec![DV::Str(p)])?;
                ok(Value::Empty)
            }
            "GETINTERFACEOBJECT" => err(429, std_msg(429)),
            "EVAL" => {
                let s = self.arg_s(&a, 0)?;
                if let Err(e) = self.exec_stmts(&s) {
                    return Err(Ctl::Err(e));
                }
                ok(Value::Empty)
            }
            "QUIT" => err(5, "Application.Quit non è consentito da una macro"),
            _ => no_member("AcadApplication", m),
        }
    }

    /* ---------------- Document ---------------- */

    fn doc_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        match m {
            "MODELSPACE" => ok(self.single("ms", || Obj::Space(false))),
            "PAPERSPACE" => ok(self.single("ps", || Obj::Space(true))),
            "UTILITY" => ok(self.single("util", || Obj::Utility)),
            "LAYERS" => ok(self.single("layers", || Obj::Layers)),
            "BLOCKS" => ok(self.single("blocks", || Obj::Blocks)),
            "SELECTIONSETS" => ok(self.single("selsets", || Obj::SelSets)),
            "APPLICATION" => ok(self.single("app", || Obj::App)),
            "DATABASE" | "DOCUMENT" => ok(self.single("doc", || Obj::Doc)),
            "ACTIVELAYER" => {
                let n = self.getvar("CLAYER")?;
                let n = self.to_s(&n)?;
                ok(Value::Obj(Rc::new(Obj::Layer(n))))
            }
            "ACTIVESPACE" => {
                let t = self.getvar("TILEMODE")?;
                ok(Value::Int(if self.to_i(&t)? != 0 { 1 } else { 0 }))
            }
            "MSPACE" => ok(Value::Bool(false)),
            "NAME" => ok(self.getvar("DWGNAME")?),
            "PATH" => {
                let p = self.getvar("DWGPREFIX")?;
                let p = self.to_s(&p)?;
                ok(Value::Str(p.trim_end_matches(['/', '\\']).to_string()))
            }
            "FULLNAME" => {
                let p = self.getvar("DWGPREFIX")?;
                let n = self.getvar("DWGNAME")?;
                let p = self.to_s(&p)?;
                if p.is_empty() {
                    return ok(Value::str(""));
                }
                ok(Value::Str(format!("{p}{}", self.to_s(&n)?)))
            }
            "SAVED" => {
                let d = self.getvar("DBMOD")?;
                ok(Value::Bool(self.to_i(&d)? == 0))
            }
            "READONLY" => ok(Value::Bool(false)),
            "ACTIVESELECTIONSET" | "PICKFIRSTSELECTIONSET" => {
                let r = self.req(Req::SsGetFirst)?;
                let ids = self.ss_val(&r);
                ok(Value::Obj(Rc::new(Obj::SelSet(RefCell::new(SelSet { name: if m == "ACTIVESELECTIONSET" { "*ACTIVE".into() } else { "PICKFIRST".into() }, ids })))))
            }
            "SENDCOMMAND" => {
                let s = self.arg_s(&a, 0)?;
                self.send_command(&s)?;
                ok(Value::Empty)
            }
            "POSTCOMMAND" => {
                let s = self.arg_s(&a, 0)?;
                self.send_command(&s)?;
                ok(Value::Empty)
            }
            "GETVARIABLE" => {
                let n = self.arg_s(&a, 0)?;
                ok(self.getvar(&n)?)
            }
            "SETVARIABLE" => {
                let n = self.arg_s(&a, 0)?;
                let v = match arg(&a, 1) {
                    Some(v) => self.val_dv(v)?,
                    None => return std_err(449),
                };
                self.req(Req::SetVar(n.to_uppercase(), v))?;
                ok(Value::Empty)
            }
            "REGEN" => {
                self.ext("REGEN", vec![])?;
                ok(Value::Empty)
            }
            "HANDLETOOBJECT" => {
                let h = self.arg_s(&a, 0)?;
                match self.req(Req::Handent(h))? {
                    DV::Ename(id) => ok(ent(id)),
                    _ => err(-2145386484, "Handle non valido"),
                }
            }
            "OBJECTIDTOOBJECT" | "OBJECTIDTOOBJECT32" => {
                let id = match arg(&a, 0) {
                    Some(v) => self.to_i(v)? as u64,
                    None => return std_err(449),
                };
                self.entget(id)?;
                ok(ent(id))
            }
            "SAVE" => {
                self.req(Req::Command(vec![DV::Str("_QSAVE".into())]))?;
                ok(Value::Empty)
            }
            "ACTIVATE" | "STARTUNDOMARK" | "ENDUNDOMARK" | "AUDITINFO" | "PURGEALL" | "WBLOCK" => ok(Value::Empty),
            "SAVEAS" | "CLOSE" | "EXPORT" | "IMPORT" | "NEW" | "OPEN" => err(5, format!("ThisDrawing.{} non è disponibile da una macro in GB-CAD: usa SendCommand", title_case(m))),
            "ELEVATIONMODELSPACE" | "ELEVATIONPAPERSPACE" => ok(self.getvar("ELEVATION")?),
            "LIMITS" => {
                let a = self.getvar("EXTMIN")?;
                let b = self.getvar("EXTMAX")?;
                let (x1, y1, _) = self.val_pt(&a).unwrap_or((0.0, 0.0, 0.0));
                let (x2, y2, _) = self.val_pt(&b).unwrap_or((0.0, 0.0, 0.0));
                ok(dbl_arr(vec![x1, y1, x2, y2]))
            }
            _ => no_member("AcadDocument", m),
        }
    }

    /// SendCommand: lo spazio e l'a capo valgono Invio, come in AutoCAD.
    fn send_command(&mut self, s: &str) -> R<()> {
        let mut toks = Vec::new();
        let mut cur = String::new();
        let mut in_q = false;
        for c in s.chars() {
            match c {
                '"' => in_q = !in_q,
                ' ' | '\n' | '\r' if !in_q => {
                    if c == '\n' && s.contains("\r\n") {
                        continue;
                    }
                    toks.push(DV::Str(std::mem::take(&mut cur)));
                }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() {
            toks.push(DV::Str(cur));
        }
        // (command …) vuoto annulla: si passano solo gli argomenti
        if toks.is_empty() {
            return Ok(());
        }
        // un Invio in testa (comando ripetuto) non si può dare a (command): si toglie
        while matches!(toks.first(), Some(DV::Str(s)) if s.is_empty()) {
            toks.remove(0);
        }
        if toks.is_empty() {
            return Ok(());
        }
        self.req(Req::Command(toks))?;
        Ok(())
    }

    /* ---------------- ModelSpace / PaperSpace ---------------- */

    fn space_call(&mut self, paper: bool, m: &str, a: Vec<Value>) -> R<Out> {
        let p3 = |x: (f64, f64, f64)| dvp(x.0, x.1, x.2);
        let base = |k: &str| vec![(0i64, DV::Str(k.into()))];
        match m {
            "NAME" => ok(Value::str(if paper { "*Paper_Space" } else { "*Model_Space" })),
            "COUNT" => {
                let r = self.ext("SPACEENTS", vec![DV::Int(paper as i64)])?;
                ok(Value::Int(self.ss_val(&r).len() as i64))
            }
            "ITEM" | "" => {
                let r = self.ext("SPACEENTS", vec![DV::Int(paper as i64)])?;
                let ids = self.ss_val(&r);
                let i = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                match ids.get(i as usize) {
                    Some(id) if i >= 0 => ok(ent(*id)),
                    _ => std_err(9),
                }
            }
            "ADDLINE" => {
                let p1 = self.arg_pt(&a, 0)?;
                let p2 = self.arg_pt(&a, 1)?;
                let mut g = base("LINE");
                g.push((10, p3(p1)));
                g.push((11, p3(p2)));
                ok(self.make(paper, g)?)
            }
            "ADDCIRCLE" => {
                let c = self.arg_pt(&a, 0)?;
                let r = self.arg_f(&a, 1)?;
                if r <= 0.0 {
                    return err(5, "Il raggio deve essere positivo");
                }
                let mut g = base("CIRCLE");
                g.push((10, p3(c)));
                g.push((40, DV::Real(r)));
                ok(self.make(paper, g)?)
            }
            "ADDARC" => {
                let c = self.arg_pt(&a, 0)?;
                let r = self.arg_f(&a, 1)?;
                let s = self.arg_f(&a, 2)?;
                let e = self.arg_f(&a, 3)?;
                let mut g = base("ARC");
                g.push((10, p3(c)));
                g.push((40, DV::Real(r)));
                g.push((50, DV::Real(norm_ang(s))));
                g.push((51, DV::Real(norm_ang(e))));
                ok(self.make(paper, g)?)
            }
            "ADDPOINT" => {
                let p = self.arg_pt(&a, 0)?;
                let mut g = base("POINT");
                g.push((10, p3(p)));
                ok(self.make(paper, g)?)
            }
            "ADDTEXT" => {
                let s = self.arg_s(&a, 0)?;
                let p = self.arg_pt(&a, 1)?;
                let h = self.arg_f(&a, 2)?;
                let mut g = base("TEXT");
                g.push((1, DV::Str(s)));
                g.push((10, p3(p)));
                g.push((40, DV::Real(h)));
                ok(self.make(paper, g)?)
            }
            "ADDMTEXT" => {
                let p = self.arg_pt(&a, 0)?;
                let w = self.arg_f(&a, 1)?;
                let s = self.arg_s(&a, 2)?;
                let mut g = base("MTEXT");
                g.push((10, p3(p)));
                g.push((41, DV::Real(w)));
                g.push((1, DV::Str(s)));
                ok(self.make(paper, g)?)
            }
            "ADDLIGHTWEIGHTPOLYLINE" | "ADDPOLYLINE" | "ADD3DPOLY" => {
                let v = match arg(&a, 0) {
                    Some(v) => self.flat(v)?,
                    None => return std_err(449),
                };
                let step = if m == "ADDLIGHTWEIGHTPOLYLINE" { 2 } else { 3 };
                if v.len() < 2 * step || v.len() % step != 0 {
                    return err(5, format!("Le coordinate devono essere {}: (x, y{}) ripetute almeno due volte", if step == 2 { "coppie" } else { "terne" }, if step == 2 { "" } else { ", z" }));
                }
                let mut g = base("LWPOLYLINE");
                g.push((90, DV::Int((v.len() / step) as i64)));
                g.push((70, DV::Int(0)));
                for c in v.chunks(step) {
                    g.push((10, DV::list(vec![DV::Real(c[0]), DV::Real(c[1])])));
                }
                ok(self.make(paper, g)?)
            }
            "ADDELLIPSE" => {
                let c = self.arg_pt(&a, 0)?;
                let ax = self.arg_pt(&a, 1)?;
                let r = self.arg_f(&a, 2)?;
                let mut g = base("ELLIPSE");
                g.push((10, p3(c)));
                g.push((11, p3(ax)));
                g.push((40, DV::Real(r)));
                g.push((41, DV::Real(0.0)));
                g.push((42, DV::Real(TAU)));
                ok(self.make(paper, g)?)
            }
            "ADDSPLINE" => {
                let v = match arg(&a, 0) {
                    Some(v) => self.flat(v)?,
                    None => return std_err(449),
                };
                if v.len() < 6 || v.len() % 3 != 0 {
                    return err(5, "I punti della spline devono essere terne (x, y, z)");
                }
                let mut g = base("SPLINE");
                g.push((71, DV::Int(3)));
                for c in v.chunks(3) {
                    g.push((11, dvp(c[0], c[1], c[2])));
                }
                ok(self.make(paper, g)?)
            }
            "ADDSOLID" | "ADDTRACE" => {
                let mut g = base("SOLID");
                for k in 0..4 {
                    let p = self.arg_pt(&a, k)?;
                    g.push((10 + k as i64, p3(p)));
                }
                ok(self.make(paper, g)?)
            }
            "ADDDIMALIGNED" | "ADDDIMROTATED" => {
                let p1 = self.arg_pt(&a, 0)?;
                let p2 = self.arg_pt(&a, 1)?;
                let t = self.arg_pt(&a, 2)?;
                let rot = if m == "ADDDIMROTATED" { self.arg_f(&a, 3)? } else { 0.0 };
                let r = self.ext("MAKEDIM", vec![DV::Int(paper as i64), DV::Str(if m == "ADDDIMROTATED" { "RO" } else { "AL" }.into()), p3(p1), p3(p2), p3(t), DV::Real(rot)])?;
                match r {
                    DV::Ename(id) => ok(ent(id)),
                    _ => err(-2145386493, "Impossibile creare la quota"),
                }
            }
            "INSERTBLOCK" => {
                let p = self.arg_pt(&a, 0)?;
                let name = self.arg_s(&a, 1)?;
                let sx = match arg(&a, 2) {
                    Some(v) => self.to_f(v)?,
                    None => 1.0,
                };
                let sy = match arg(&a, 3) {
                    Some(v) => self.to_f(v)?,
                    None => sx,
                };
                let rot = match arg(&a, 5) {
                    Some(v) => self.to_f(v)?,
                    None => 0.0,
                };
                let name = std::path::Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name);
                let blocks = self.ext("BLOCKS", vec![])?;
                if !blocks.items().into_iter().filter_map(|x| x.as_str()).any(|b| b.eq_ignore_ascii_case(&name)) {
                    return err(-2145386476, format!("Il blocco «{name}» non esiste nel disegno"));
                }
                let mut g = base("INSERT");
                g.push((2, DV::Str(name)));
                g.push((10, p3(p)));
                g.push((41, DV::Real(sx)));
                g.push((42, DV::Real(sy)));
                g.push((50, DV::Real(rot)));
                ok(self.make(paper, g)?)
            }
            "ADDHATCH" => {
                // AddHatch(tipo, motivo, associativo): il contorno arriva con AppendOuterLoop
                let pat = self.arg_s(&a, 1)?;
                let r = self.ext("MAKEHATCH", vec![DV::Int(paper as i64), DV::Str(pat), DV::Real(1.0), DV::Real(0.0), DV::Ss(vec![])])?;
                match r {
                    DV::Ename(id) => ok(ent(id)),
                    _ => err(-2145386493, "Impossibile creare il tratteggio"),
                }
            }
            "ADDRAY" | "ADDXLINE" => {
                // semiretta / retta: si disegna una linea lunga lungo la direzione
                let p1 = self.arg_pt(&a, 0)?;
                let p2 = self.arg_pt(&a, 1)?;
                let (dx, dy) = (p2.0 - p1.0, p2.1 - p1.1);
                let l = (dx * dx + dy * dy).sqrt().max(1e-12);
                let k = 1e6 / l;
                let a0 = if m == "ADDXLINE" { (p1.0 - dx * k, p1.1 - dy * k) } else { (p1.0, p1.1) };
                let mut g = base("LINE");
                g.push((10, dvp(a0.0, a0.1, 0.0)));
                g.push((11, dvp(p1.0 + dx * k, p1.1 + dy * k, 0.0)));
                ok(self.make(paper, g)?)
            }
            "ADDBOX" | "ADDCYLINDER" | "ADDSPHERE" | "ADDCONE" | "ADDWEDGE" | "ADDTORUS" => {
                // solidi: si passa per i comandi di GB-CAD
                let c = self.arg_pt(&a, 0)?;
                let ctr = format!("{},{},{}", c.0, c.1, c.2);
                let nums: Vec<String> = a.iter().skip(1).map(|v| self.to_f(v).map(|x| x.to_string())).collect::<R<_>>()?;
                let toks: Vec<String> = match m {
                    "ADDBOX" => vec!["_BOX".into(), "_C".into(), ctr, "_L".into(), nums.first().cloned().unwrap_or_default(), nums.get(1).cloned().unwrap_or_default(), nums.get(2).cloned().unwrap_or_default()],
                    "ADDSPHERE" => vec!["_SPHERE".into(), ctr, nums.first().cloned().unwrap_or_default()],
                    "ADDCYLINDER" => vec!["_CYLINDER".into(), ctr, nums.first().cloned().unwrap_or_default(), nums.get(1).cloned().unwrap_or_default()],
                    "ADDCONE" => vec!["_CONE".into(), ctr, nums.first().cloned().unwrap_or_default(), nums.get(1).cloned().unwrap_or_default()],
                    "ADDTORUS" => vec!["_TORUS".into(), ctr, nums.first().cloned().unwrap_or_default(), nums.get(1).cloned().unwrap_or_default()],
                    _ => vec!["_WEDGE".into(), "_C".into(), ctr, "_L".into(), nums.first().cloned().unwrap_or_default(), nums.get(1).cloned().unwrap_or_default(), nums.get(2).cloned().unwrap_or_default()],
                };
                self.req(Req::Command(toks.into_iter().map(DV::Str).collect()))?;
                match self.req(Req::EntLast)? {
                    DV::Ename(id) => ok(ent(id)),
                    _ => err(-2145386493, "Impossibile creare il solido"),
                }
            }
            _ => no_member(if paper { "AcadPaperSpace" } else { "AcadModelSpace" }, m),
        }
    }

    /* ---------------- Utility ---------------- */

    fn take_initget(&mut self) -> (i64, Vec<String>) {
        match self.initget.take() {
            Some((b, k)) => (b, k.split_whitespace().map(|s| s.to_string()).collect()),
            None => (0, vec![]),
        }
    }

    fn get_input(&mut self, kind: InKind, prompt: String, base: Option<(f64, f64, f64)>) -> R<Option<DV>> {
        let (bits, kws) = self.take_initget();
        let r = self.req(Req::Input { kind: kind.clone(), prompt, base, kws: kws.clone(), bits })?;
        match &r {
            DV::Nil => err(-2147467259, "Nessun valore immesso"),
            DV::Str(s) if !matches!(kind, InKind::Str(_) | InKind::Kword) => {
                // parola chiave: in AutoCAD si ottiene con GetInput dopo l'errore
                self.last_input = s.clone();
                err(-2145320928, "L'input dell'utente è una parola chiave")
            }
            _ => Ok(Some(r)),
        }
    }

    fn util_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        let prompt = |vm: &Vm, i: usize| -> R<String> {
            match arg(&a, i) {
                Some(v) => vm.to_s(v),
                None => Ok(String::new()),
            }
        };
        match m {
            "PROMPT" => {
                let s = self.arg_s(&a, 0)?;
                self.print(&s.replace("\r\n", "\n"));
                ok(Value::Empty)
            }
            "INITIALIZEUSERINPUT" => {
                let b = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => 0,
                };
                let k = match arg(&a, 1) {
                    Some(v) => self.to_s(v)?,
                    None => String::new(),
                };
                self.initget = Some((b, k));
                ok(Value::Empty)
            }
            "GETINPUT" => ok(Value::Str(self.last_input.clone())),
            "GETPOINT" | "GETCORNER" => {
                let base = match arg(&a, 0) {
                    Some(v) => Some(self.val_pt(v)?),
                    None => None,
                };
                let p = prompt(self, 1)?;
                let r = self.get_input(if m == "GETCORNER" { InKind::Corner } else { InKind::Point }, p, base)?.unwrap_or(DV::Nil);
                let (x, y, z) = dv_xyz(&r).unwrap_or((0.0, 0.0, 0.0));
                ok(pt_val(x, y, z))
            }
            "GETDISTANCE" | "GETANGLE" | "GETORIENTATION" => {
                let base = match arg(&a, 0) {
                    Some(v) => Some(self.val_pt(v)?),
                    None => None,
                };
                let p = prompt(self, 1)?;
                let r = self.get_input(if m == "GETDISTANCE" { InKind::Dist } else { InKind::Angle }, p, base)?.unwrap_or(DV::Nil);
                ok(Value::Dbl(r.num().unwrap_or(0.0)))
            }
            "GETREAL" | "GETINTEGER" => {
                let p = prompt(self, 0)?;
                let r = self.get_input(if m == "GETREAL" { InKind::Real } else { InKind::Int }, p, None)?.unwrap_or(DV::Nil);
                ok(if m == "GETREAL" { Value::Dbl(r.num().unwrap_or(0.0)) } else { Value::Int(r.num().unwrap_or(0.0) as i64) })
            }
            "GETSTRING" => {
                let spaces = match arg(&a, 0) {
                    Some(v) => self.to_b(v)?,
                    None => false,
                };
                let p = prompt(self, 1)?;
                let r = self.get_input(InKind::Str(spaces), p, None)?.unwrap_or(DV::Nil);
                ok(Value::Str(r.as_str().unwrap_or("").to_string()))
            }
            "GETKEYWORD" => {
                let p = prompt(self, 0)?;
                let r = self.get_input(InKind::Kword, p, None);
                match r {
                    Ok(r) => ok(Value::Str(r.and_then(|d| d.as_str().map(|s| s.to_string())).unwrap_or_default())),
                    Err(Ctl::Err(e)) if e.num == -2147467259 => ok(Value::str("")),
                    Err(e) => Err(e),
                }
            }
            "GETENTITY" | "GETSUBENTITY" => {
                // GetEntity oggetto, punto, [prompt]: i primi due argomenti sono di ritorno
                let p = prompt(self, 2)?;
                let r = self.get_input(InKind::EntSel, p, None)?.unwrap_or(DV::Nil);
                let it = r.items();
                let id = match it.first() {
                    Some(DV::Ename(id)) => *id,
                    _ => return err(-2147352567, "Nessun oggetto selezionato"),
                };
                let (x, y, z) = it.get(1).and_then(|d| dv_xyz(d)).unwrap_or((0.0, 0.0, 0.0));
                Ok((Value::Empty, vec![(0, ent(id)), (1, pt_val(x, y, z))]))
            }
            "POLARPOINT" => {
                let (x, y, z) = self.arg_pt(&a, 0)?;
                let ang = self.arg_f(&a, 1)?;
                let d = self.arg_f(&a, 2)?;
                ok(pt_val(x + d * ang.cos(), y + d * ang.sin(), z))
            }
            "ANGLEFROMXAXIS" => {
                let (x1, y1, _) = self.arg_pt(&a, 0)?;
                let (x2, y2, _) = self.arg_pt(&a, 1)?;
                ok(Value::Dbl(norm_ang((y2 - y1).atan2(x2 - x1))))
            }
            "TRANSLATECOORDINATES" => {
                let p = arg(&a, 0).cloned().ok_or(()).or_else(|_| std_err(449))?;
                ok(p)
            }
            "REALTOSTRING" | "DISTANCETOSTRING" => {
                let x = self.arg_f(&a, 0)?;
                let prec = match arg(&a, 2) {
                    Some(v) => self.to_i(v)?.clamp(0, 15) as usize,
                    None => 4,
                };
                ok(Value::Str(format!("{:.*}", prec, x)))
            }
            "ANGLETOSTRING" => {
                let x = self.arg_f(&a, 0)?;
                let unit = match arg(&a, 1) {
                    Some(v) => self.to_i(v)?,
                    None => 0,
                };
                let prec = match arg(&a, 2) {
                    Some(v) => self.to_i(v)?.clamp(0, 15) as usize,
                    None => 0,
                };
                ok(Value::Str(match unit {
                    3 => format!("{:.*}r", prec, x),
                    2 => format!("{:.*}g", prec, x * 200.0 / PI),
                    _ => format!("{:.*}", prec, x.to_degrees()),
                }))
            }
            "ANGLETOREAL" => {
                let s = self.arg_s(&a, 0)?;
                let unit = match arg(&a, 1) {
                    Some(v) => self.to_i(v)?,
                    None => 0,
                };
                let x = parse_num(s.trim_end_matches(['r', 'g', 'd'])).ok_or(()).or_else(|_| std_err(5))?;
                ok(Value::Dbl(match unit {
                    3 => x,
                    2 => x * PI / 200.0,
                    _ => x.to_radians(),
                }))
            }
            "DISTANCETOREAL" => {
                let s = self.arg_s(&a, 0)?;
                ok(Value::Dbl(parse_num(&s).ok_or(()).or_else(|_| std_err(5))?))
            }
            "CREATETYPEDARRAY" => {
                // CreateTypedArray varArr, vbDouble, 1, 2, 3
                let vals: Vec<Value> = a.iter().skip(2).cloned().collect();
                let ty = match arg(&a, 1).map(|v| self.to_i(v)).transpose()? {
                    Some(2) => Ty::Integer,
                    Some(3) => Ty::Long,
                    Some(8) => Ty::Str,
                    Some(9) => Ty::Object,
                    Some(5) | Some(4) => Ty::Double,
                    _ => Ty::Variant,
                };
                let vals = vals.into_iter().map(|v| self.coerce(v, &ty)).collect::<R<Vec<_>>>()?;
                Ok((Value::Empty, vec![(0, Value::Arr(Box::new(Array::from_vec(vals, ty))))]))
            }
            "ISURL" => ok(Value::Bool(false)),
            _ => no_member("AcadUtility", m),
        }
    }

    /* ---------------- Layers ---------------- */

    fn layer_names(&mut self) -> R<Vec<String>> {
        let r = self.ext("LAYERS", vec![])?;
        Ok(r.items().into_iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
    }

    fn layers_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        match m {
            "COUNT" => ok(Value::Int(self.layer_names()?.len() as i64)),
            "ITEM" | "" => {
                let names = self.layer_names()?;
                let n = match arg(&a, 0) {
                    Some(Value::Str(s)) => names.iter().find(|x| x.eq_ignore_ascii_case(s)).cloned().ok_or(()).or_else(|_| err(-2145386476, format!("Il livello «{s}» non esiste")))?,
                    Some(v) => {
                        let i = self.to_i(v)?;
                        names.get(i as usize).cloned().ok_or(()).or_else(|_| std_err(9))?
                    }
                    None => return std_err(449),
                };
                ok(Value::Obj(Rc::new(Obj::Layer(n))))
            }
            "ADD" => {
                let n = self.arg_s(&a, 0)?;
                if n.trim().is_empty() {
                    return err(5, "Nome di livello non valido");
                }
                self.ext("LAYERADD", vec![DV::Str(n.clone())])?;
                ok(Value::Obj(Rc::new(Obj::Layer(n))))
            }
            "GENERATEUSAGEDATA" => ok(Value::Empty),
            _ => no_member("AcadLayers", m),
        }
    }

    fn layer_call(&mut self, name: &str, m: &str, a: Vec<Value>) -> R<Out> {
        let _ = a;
        if m == "DELETE" {
            self.ext("LAYERDEL", vec![DV::Str(name.to_string())])?;
            return ok(Value::Empty);
        }
        let info = self.ext("LAYER", vec![DV::Str(name.to_string())])?;
        let it: Vec<DV> = info.items().into_iter().cloned().collect();
        if it.is_empty() {
            return err(-2145386420, format!("Il livello «{name}» non esiste più"));
        }
        let b = |k: usize| Value::Bool(matches!(it.get(k), Some(DV::Int(x)) if *x != 0));
        ok(match m {
            "NAME" => self.dv_val(&it[0]),
            "COLOR" => self.dv_val(&it[1]),
            "LINETYPE" => self.dv_val(&it[2]),
            "LINEWEIGHT" => self.dv_val(&it[3]),
            "LAYERON" => b(4),
            "FREEZE" => b(5),
            "LOCK" => b(6),
            "PLOTTABLE" => b(7),
            "DESCRIPTION" => Value::str(""),
            "USED" => Value::Bool(true),
            "HANDLE" => Value::Str(format!("L{name}")),
            "OBJECTNAME" => Value::str("AcDbLayerTableRecord"),
            _ => return no_member("AcadLayer", m),
        })
    }

    fn blocks_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        let r = self.ext("BLOCKS", vec![])?;
        let names: Vec<String> = r.items().into_iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
        match m {
            "COUNT" => ok(Value::Int(names.len() as i64)),
            "ITEM" | "" => {
                let n = match arg(&a, 0) {
                    Some(Value::Str(s)) => names.iter().find(|x| x.eq_ignore_ascii_case(s)).cloned().ok_or(()).or_else(|_| err(-2145386476, format!("Il blocco «{s}» non esiste")))?,
                    Some(v) => {
                        let i = self.to_i(v)?;
                        names.get(i as usize).cloned().ok_or(()).or_else(|_| std_err(9))?
                    }
                    None => return std_err(449),
                };
                ok(Value::Obj(Rc::new(Obj::Block(n))))
            }
            "ADD" => err(5, "Per creare blocchi da una macro usa SendCommand \"_-BLOCK …\""),
            _ => no_member("AcadBlocks", m),
        }
    }

    /* ---------------- SelectionSets ---------------- */

    fn selsets_call(&mut self, m: &str, a: Vec<Value>) -> R<Out> {
        let find = |vm: &Vm, n: &str| vm.selsets.iter().find(|s| matches!(&***s, Obj::SelSet(x) if x.borrow().name.eq_ignore_ascii_case(n))).cloned();
        match m {
            "COUNT" => ok(Value::Int(self.selsets.len() as i64)),
            "ADD" => {
                let n = self.arg_s(&a, 0)?;
                if find(self, &n).is_some() {
                    return err(-2145386475, format!("Il gruppo di selezione «{n}» esiste già"));
                }
                let s = Rc::new(Obj::SelSet(RefCell::new(SelSet { name: n, ids: vec![] })));
                self.selsets.push(s.clone());
                ok(Value::Obj(s))
            }
            "ITEM" | "" => match arg(&a, 0) {
                Some(Value::Str(n)) => match find(self, n) {
                    Some(s) => ok(Value::Obj(s)),
                    None => err(-2145386476, format!("Gruppo di selezione «{n}» non trovato")),
                },
                Some(v) => {
                    let i = self.to_i(v)?;
                    match self.selsets.get(i as usize) {
                        Some(s) => ok(Value::Obj(s.clone())),
                        None => std_err(9),
                    }
                }
                None => std_err(449),
            },
            _ => no_member("AcadSelectionSets", m),
        }
    }

    fn filter_dv(&self, a: &[Value], ft: usize) -> R<DV> {
        let (Some(t), Some(d)) = (arg(a, ft), arg(a, ft + 1)) else { return Ok(DV::Nil) };
        let codes: Vec<i64> = match t {
            Value::Arr(x) => x.data.iter().map(|v| self.to_i(v)).collect::<R<_>>()?,
            v => vec![self.to_i(v)?],
        };
        let vals: Vec<Value> = match d {
            Value::Arr(x) => x.data.clone(),
            v => vec![v.clone()],
        };
        let mut out = Vec::new();
        for (c, v) in codes.iter().zip(vals.iter()) {
            out.push(DV::group(*c, self.val_dv(v)?));
        }
        Ok(DV::list(out))
    }

    fn selset_call(&mut self, me: &Rc<Obj>, s: &RefCell<SelSet>, m: &str, a: Vec<Value>) -> R<Out> {
        match m {
            "NAME" => ok(Value::Str(s.borrow().name.clone())),
            "COUNT" => {
                // gli oggetti cancellati nel frattempo non contano
                let ids = s.borrow().ids.clone();
                let mut alive = Vec::new();
                for id in ids {
                    if !self.req(Req::EntGet(id))?.is_nil() {
                        alive.push(id);
                    }
                }
                let n = alive.len();
                s.borrow_mut().ids = alive;
                ok(Value::Int(n as i64))
            }
            "ITEM" | "" => {
                let i = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                match s.borrow().ids.get(i as usize) {
                    Some(id) if i >= 0 => ok(ent(*id)),
                    _ => std_err(9),
                }
            }
            "SELECTONSCREEN" => {
                let f = self.filter_dv(&a, 0)?;
                let r = self.req(Req::SsGet { mode: None, a: DV::Nil, b: DV::Nil, filter: f })?;
                let ids = self.ss_val(&r);
                let mut ss = s.borrow_mut();
                for id in ids {
                    if !ss.ids.contains(&id) {
                        ss.ids.push(id);
                    }
                }
                ok(Value::Empty)
            }
            "SELECT" => {
                let mode = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let f = self.filter_dv(&a, 3)?;
                let pa = match arg(&a, 1) {
                    Some(v) => self.val_dv(v)?,
                    None => DV::Nil,
                };
                let pb = match arg(&a, 2) {
                    Some(v) => self.val_dv(v)?,
                    None => DV::Nil,
                };
                let md = match mode {
                    0 => "W",
                    1 => "C",
                    2 => "F",
                    3 => "P",
                    4 => "L",
                    5 => "X",
                    6 => "WP",
                    7 => "CP",
                    _ => return std_err(5),
                };
                let r = self.req(Req::SsGet { mode: Some(md.into()), a: pa, b: pb, filter: f })?;
                let ids = self.ss_val(&r);
                let mut ss = s.borrow_mut();
                for id in ids {
                    if !ss.ids.contains(&id) {
                        ss.ids.push(id);
                    }
                }
                ok(Value::Empty)
            }
            "SELECTATPOINT" => {
                let (x, y, z) = self.arg_pt(&a, 0)?;
                let f = self.filter_dv(&a, 1)?;
                let r = self.req(Req::SsGet { mode: Some(".".into()), a: dvp(x, y, z), b: DV::Nil, filter: f })?;
                let ids = self.ss_val(&r);
                s.borrow_mut().ids.extend(ids);
                ok(Value::Empty)
            }
            "SELECTBYPOLYGON" => {
                let mode = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let v = match arg(&a, 1) {
                    Some(v) => self.flat(v)?,
                    None => return std_err(449),
                };
                let pts = DV::list(v.chunks(3).map(|c| dvp(c[0], c.get(1).copied().unwrap_or(0.0), c.get(2).copied().unwrap_or(0.0))).collect());
                let f = self.filter_dv(&a, 2)?;
                let md = match mode {
                    2 => "F",
                    6 => "WP",
                    _ => "CP",
                };
                let r = self.req(Req::SsGet { mode: Some(md.into()), a: pts, b: DV::Nil, filter: f })?;
                let ids = self.ss_val(&r);
                s.borrow_mut().ids.extend(ids);
                ok(Value::Empty)
            }
            "ADDITEMS" => {
                let ids = match arg(&a, 0) {
                    Some(v) => self.ids_of(v)?,
                    None => return std_err(449),
                };
                let mut ss = s.borrow_mut();
                for id in ids {
                    if !ss.ids.contains(&id) {
                        ss.ids.push(id);
                    }
                }
                ok(Value::Empty)
            }
            "REMOVEITEMS" => {
                let ids = match arg(&a, 0) {
                    Some(v) => self.ids_of(v)?,
                    None => return std_err(449),
                };
                s.borrow_mut().ids.retain(|i| !ids.contains(i));
                ok(Value::Empty)
            }
            "CLEAR" => {
                s.borrow_mut().ids.clear();
                ok(Value::Empty)
            }
            "ERASE" => {
                let ids = std::mem::take(&mut s.borrow_mut().ids);
                for id in ids {
                    self.req(Req::EntDel(id))?;
                }
                ok(Value::Empty)
            }
            "DELETE" => {
                s.borrow_mut().ids.clear();
                self.selsets.retain(|x| !Rc::ptr_eq(x, me));
                ok(Value::Empty)
            }
            "HIGHLIGHT" | "UPDATE" => ok(Value::Empty),
            _ => no_member("AcadSelectionSet", m),
        }
    }

    /* ---------------- Collection / Dictionary ---------------- */

    fn key_eq(&self, a: &Value, b: &Value, text: bool) -> bool {
        match (a, b) {
            (Value::Str(x), Value::Str(y)) => {
                if text {
                    x.eq_ignore_ascii_case(y)
                } else {
                    x == y
                }
            }
            (Value::Obj(x), Value::Obj(y)) => same_obj(x, y),
            (x, y) => match (self.to_f(x), self.to_f(y)) {
                (Ok(p), Ok(q)) => p == q && !matches!(x, Value::Str(_)) && !matches!(y, Value::Str(_)),
                _ => false,
            },
        }
    }

    fn coll_index(&self, c: &RefCell<Vec<(Option<String>, Value)>>, k: &Value) -> R<usize> {
        let c = c.borrow();
        match k {
            Value::Str(s) => c.iter().position(|x| x.0.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(s))).ok_or(()).or_else(|_| std_err(5)),
            v => {
                let i = self.to_i(v)?;
                if i < 1 || i as usize > c.len() {
                    std_err(9)
                } else {
                    Ok(i as usize - 1)
                }
            }
        }
    }

    fn coll_call(&mut self, c: &RefCell<Vec<(Option<String>, Value)>>, m: &str, a: Vec<Value>) -> R<Out> {
        match m {
            "COUNT" => ok(Value::Int(c.borrow().len() as i64)),
            "ITEM" | "" => {
                let k = arg(&a, 0).cloned().ok_or(()).or_else(|_| std_err(449))?;
                let i = self.coll_index(c, &k)?;
                ok(c.borrow()[i].1.clone())
            }
            "ADD" => {
                let item = a.first().cloned().unwrap_or(Value::Empty);
                let key = match arg(&a, 1) {
                    Some(v) => Some(self.to_s(v)?),
                    None => None,
                };
                if let Some(k) = &key {
                    if c.borrow().iter().any(|x| x.0.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(k))) {
                        return std_err(457);
                    }
                }
                let pos = if let Some(b) = arg(&a, 2) {
                    self.coll_index(c, b)?
                } else if let Some(af) = arg(&a, 3) {
                    self.coll_index(c, af)? + 1
                } else {
                    c.borrow().len()
                };
                c.borrow_mut().insert(pos, (key, item));
                ok(Value::Empty)
            }
            "REMOVE" => {
                let k = arg(&a, 0).cloned().ok_or(()).or_else(|_| std_err(449))?;
                let i = self.coll_index(c, &k)?;
                c.borrow_mut().remove(i);
                ok(Value::Empty)
            }
            _ => no_member("Collection", m),
        }
    }

    fn dict_call(&mut self, d: &RefCell<Vec<(Value, Value)>>, cmp: &RefCell<bool>, m: &str, a: Vec<Value>) -> R<Out> {
        let text = *cmp.borrow();
        let key = arg(&a, 0).cloned();
        let pos = |vm: &Vm, k: &Value| d.borrow().iter().position(|x| vm.key_eq(&x.0, k, text));
        match m {
            "COUNT" => ok(Value::Int(d.borrow().len() as i64)),
            "ADD" => {
                let k = key.ok_or(()).or_else(|_| std_err(449))?;
                if pos(self, &k).is_some() {
                    return std_err(457);
                }
                d.borrow_mut().push((k, a.get(1).cloned().unwrap_or(Value::Empty)));
                ok(Value::Empty)
            }
            "ITEM" | "" => {
                let k = key.ok_or(()).or_else(|_| std_err(449))?;
                match pos(self, &k) {
                    Some(i) => ok(d.borrow()[i].1.clone()),
                    None => {
                        // come Scripting.Dictionary: leggere una chiave che non c'è la crea vuota
                        d.borrow_mut().push((k, Value::Empty));
                        ok(Value::Empty)
                    }
                }
            }
            "EXISTS" => {
                let k = key.ok_or(()).or_else(|_| std_err(449))?;
                ok(Value::Bool(pos(self, &k).is_some()))
            }
            "KEYS" => ok(Value::Arr(Box::new(Array::from_vec(d.borrow().iter().map(|x| x.0.clone()).collect(), Ty::Variant)))),
            "ITEMS" => ok(Value::Arr(Box::new(Array::from_vec(d.borrow().iter().map(|x| x.1.clone()).collect(), Ty::Variant)))),
            "REMOVE" => {
                let k = key.ok_or(()).or_else(|_| std_err(449))?;
                match pos(self, &k) {
                    Some(i) => {
                        d.borrow_mut().remove(i);
                        ok(Value::Empty)
                    }
                    None => std_err(5),
                }
            }
            "REMOVEALL" => {
                d.borrow_mut().clear();
                ok(Value::Empty)
            }
            "COMPAREMODE" => ok(Value::Int(text as i64)),
            _ => no_member("Dictionary", m),
        }
    }

    /* ---------------- oggetti del disegno ---------------- */

    fn ent_call(&mut self, id: u64, m: &str, a: Vec<Value>) -> R<Out> {
        // metodi comuni
        match m {
            "DELETE" => {
                self.entget(id)?;
                self.req(Req::EntDel(id))?;
                return ok(Value::Empty);
            }
            "UPDATE" | "HIGHLIGHT" => return ok(Value::Empty),
            "OBJECTID" | "OBJECTID32" => return ok(Value::Int(id as i64)),
            "OWNERID" | "OWNERID32" => return ok(Value::Int(0)),
            "DOCUMENT" => return ok(self.single("doc", || Obj::Doc)),
            "APPLICATION" => return ok(self.single("app", || Obj::App)),
            "MOVE" => {
                let (x1, y1, z1) = self.arg_pt(&a, 0)?;
                let (x2, y2, z2) = self.arg_pt(&a, 1)?;
                self.ext("XFORM", vec![DV::Ss(vec![id]), DV::Str("MOVE".into()), dvp(x1, y1, z1), dvp(x2, y2, z2)])?;
                return ok(Value::Empty);
            }
            "ROTATE" => {
                let (x, y, z) = self.arg_pt(&a, 0)?;
                let ang = self.arg_f(&a, 1)?;
                self.ext("XFORM", vec![DV::Ss(vec![id]), DV::Str("ROTATE".into()), dvp(x, y, z), DV::Real(ang)])?;
                return ok(Value::Empty);
            }
            "SCALEENTITY" => {
                let (x, y, z) = self.arg_pt(&a, 0)?;
                let k = self.arg_f(&a, 1)?;
                if k <= 0.0 {
                    return err(5, "Il fattore di scala deve essere positivo");
                }
                self.ext("XFORM", vec![DV::Ss(vec![id]), DV::Str("SCALE".into()), dvp(x, y, z), DV::Real(k)])?;
                return ok(Value::Empty);
            }
            "MIRROR" => {
                let (x1, y1, z1) = self.arg_pt(&a, 0)?;
                let (x2, y2, z2) = self.arg_pt(&a, 1)?;
                let r = self.ext("XFORM", vec![DV::Ss(vec![id]), DV::Str("MIRROR".into()), dvp(x1, y1, z1), dvp(x2, y2, z2)])?;
                let ids = self.ss_val(&r);
                return ok(ids.first().map(|i| ent(*i)).unwrap_or(Value::Nothing));
            }
            "COPY" => {
                let r = self.ext("XFORM", vec![DV::Ss(vec![id]), DV::Str("COPY".into())])?;
                let ids = self.ss_val(&r);
                return ok(ids.first().map(|i| ent(*i)).unwrap_or(Value::Nothing));
            }
            "OFFSET" => {
                let d = self.arg_f(&a, 0)?;
                let r = self.ext("OFFSET", vec![DV::Ename(id), DV::Real(d)])?;
                let ids = self.ss_val(&r);
                if ids.is_empty() {
                    return err(-2145386493, "Impossibile fare l'offset di questo oggetto");
                }
                return ok(obj_arr(ids.into_iter().map(ent).collect()));
            }
            "EXPLODE" => {
                let r = self.ext("EXPLODE", vec![DV::Ename(id)])?;
                let ids = self.ss_val(&r);
                return ok(obj_arr(ids.into_iter().map(ent).collect()));
            }
            "ARRAYPOLAR" => {
                let n = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let fill = self.arg_f(&a, 1)?;
                let (x, y, z) = self.arg_pt(&a, 2)?;
                let r = self.ext("ARRAY", vec![DV::Ename(id), DV::Str("POLAR".into()), DV::Int(n), DV::Real(fill), dvp(x, y, z)])?;
                return ok(obj_arr(self.ss_val(&r).into_iter().map(ent).collect()));
            }
            "ARRAYRECTANGULAR" => {
                let rows = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let cols = match arg(&a, 1) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let dr = self.arg_f(&a, 3)?;
                let dc = self.arg_f(&a, 4)?;
                let r = self.ext("ARRAY", vec![DV::Ename(id), DV::Str("RECT".into()), DV::Int(rows), DV::Int(cols), DV::Real(dr), DV::Real(dc)])?;
                return ok(obj_arr(self.ss_val(&r).into_iter().map(ent).collect()));
            }
            "INTERSECTWITH" => {
                let other = match arg(&a, 0) {
                    Some(v) => self.id_of(v)?,
                    None => return std_err(449),
                };
                let ext = match arg(&a, 1) {
                    Some(v) => self.to_i(v)?,
                    None => 0,
                };
                let r = self.ext("INTERS", vec![DV::Ename(id), DV::Ename(other), DV::Int(ext)])?;
                let mut v = Vec::new();
                for p in r.items() {
                    if let Some((x, y, z)) = p.point() {
                        v.extend([x, y, z]);
                    }
                }
                return ok(dbl_arr(v));
            }
            "GETBOUNDINGBOX" => {
                let r = self.ext("PROPS", vec![DV::Ename(id)])?;
                let it = r.items();
                let (x1, y1, _) = it.get(2).and_then(|d| d.point()).unwrap_or((0.0, 0.0, 0.0));
                let (x2, y2, _) = it.get(3).and_then(|d| d.point()).unwrap_or((0.0, 0.0, 0.0));
                return Ok((Value::Empty, vec![(0, pt_val(x1, y1, 0.0)), (1, pt_val(x2, y2, 0.0))]));
            }
            "GETATTRIBUTES" | "GETCONSTANTATTRIBUTES" => {
                if m == "GETCONSTANTATTRIBUTES" {
                    return ok(obj_arr(vec![]));
                }
                let r = self.ext("ATTRS", vec![DV::Ename(id)])?;
                let v: Vec<Value> = r.items().into_iter().filter_map(|p| p.as_group().map(|_| p)).filter_map(|p| if let DV::Pair(t, _) = p { t.as_str().map(|s| Value::Obj(Rc::new(Obj::Attr(id, s.to_string())))) } else { None }).collect();
                return ok(obj_arr(v));
            }
            "HASATTRIBUTES" => {
                let r = self.ext("ATTRS", vec![DV::Ename(id)])?;
                return ok(Value::Bool(!r.is_nil()));
            }
            "APPENDOUTERLOOP" | "APPENDINNERLOOP" => {
                let ids = match arg(&a, 0) {
                    Some(v) => self.ids_of(v)?,
                    None => return std_err(449),
                };
                self.ext("HATCHLOOP", vec![DV::Ename(id), DV::Ss(ids)])?;
                return ok(Value::Empty);
            }
            "EVALUATE" | "SETPATTERN" => return ok(Value::Empty),
            _ => {}
        }
        let g = self.entget(id)?;
        let kind = gget(&g, 0).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let geti = |c: i64, d: i64| gget(&g, c).and_then(|v| v.num()).map(|x| x as i64).unwrap_or(d);
        let getf = |c: i64, d: f64| gget(&g, c).and_then(|v| v.num()).unwrap_or(d);
        let getp = |c: i64| gget(&g, c).and_then(|v| v.point()).unwrap_or((0.0, 0.0, 0.0));
        match m {
            "OBJECTNAME" | "ENTITYNAME" => {
                let last100 = g.iter().rev().find(|x| x.0 == 100).and_then(|x| x.1.as_str()).filter(|s| *s != "AcDbEntity").map(|s| s.to_string());
                return ok(Value::Str(last100.unwrap_or_else(|| class_of(&kind).to_string())));
            }
            "ENTITYTYPE" => return ok(Value::Int(0)),
            "VISIBLE" => return ok(Value::Bool(true)),
            "LAYER" => return ok(Value::Str(gget(&g, 8).and_then(|v| v.as_str()).unwrap_or("0").to_string())),
            "LINETYPE" => return ok(Value::Str(gget(&g, 6).and_then(|v| v.as_str()).unwrap_or("ByLayer").to_string())),
            "COLOR" => return ok(Value::Int(geti(62, 256))),
            "LINEWEIGHT" => return ok(Value::Int(geti(370, -1))),
            "LINETYPESCALE" => return ok(Value::Dbl(getf(48, 1.0))),
            "THICKNESS" => return ok(Value::Dbl(getf(39, 0.0))),
            "MATERIAL" | "PLOTSTYLENAME" => return ok(Value::str("ByLayer")),
            "NORMAL" => return ok(pt_val(0.0, 0.0, 1.0)),
            "TRUECOLOR" => return ok(Value::Int(geti(62, 256))),
            _ => {}
        }
        // proprietà calcolate
        match (kind.as_str(), m) {
            ("LINE", "LENGTH") | ("LINE", "ANGLE") | ("LINE", "DELTA") => {
                let (x1, y1, z1) = getp(10);
                let (x2, y2, z2) = getp(11);
                return ok(match m {
                    "LENGTH" => Value::Dbl(((x2 - x1).powi(2) + (y2 - y1).powi(2) + (z2 - z1).powi(2)).sqrt()),
                    "ANGLE" => Value::Dbl(norm_ang((y2 - y1).atan2(x2 - x1))),
                    _ => pt_val(x2 - x1, y2 - y1, z2 - z1),
                });
            }
            ("CIRCLE" | "ARC", "DIAMETER") => return ok(Value::Dbl(2.0 * getf(40, 0.0))),
            ("CIRCLE", "CIRCUMFERENCE") => return ok(Value::Dbl(TAU * getf(40, 0.0))),
            ("ARC", "STARTPOINT") | ("ARC", "ENDPOINT") => {
                let (cx, cy, cz) = getp(10);
                let r = getf(40, 0.0);
                let ang = getf(if m == "STARTPOINT" { 50 } else { 51 }, 0.0);
                return ok(pt_val(cx + r * ang.cos(), cy + r * ang.sin(), cz));
            }
            ("ARC", "TOTALANGLE") | ("ARC", "ARCLENGTH") => {
                let mut sweep = getf(51, 0.0) - getf(50, 0.0);
                if sweep <= 0.0 {
                    sweep += TAU;
                }
                return ok(Value::Dbl(if m == "TOTALANGLE" { sweep } else { sweep * getf(40, 0.0) }));
            }
            ("ELLIPSE", "MAJORRADIUS") | ("ELLIPSE", "MINORRADIUS") => {
                let (x, y, _) = getp(11);
                let r = (x * x + y * y).sqrt();
                return ok(Value::Dbl(if m == "MAJORRADIUS" { r } else { r * getf(40, 1.0) }));
            }
            ("ELLIPSE", "STARTANGLE") => return ok(Value::Dbl(getf(41, 0.0))),
            ("ELLIPSE", "ENDANGLE") => return ok(Value::Dbl(getf(42, TAU))),
            ("LWPOLYLINE", "COORDINATES") => {
                let v: Vec<f64> = g.iter().filter(|x| x.0 == 10).filter_map(|x| x.1.point()).flat_map(|(x, y, _)| [x, y]).collect();
                return ok(dbl_arr(v));
            }
            ("LWPOLYLINE", "COORDINATE") => {
                let i = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let pts: Vec<(f64, f64, f64)> = g.iter().filter(|x| x.0 == 10).filter_map(|x| x.1.point()).collect();
                return match pts.get(i as usize) {
                    Some(p) if i >= 0 => ok(dbl_arr(vec![p.0, p.1])),
                    _ => std_err(9),
                };
            }
            ("LWPOLYLINE", "GETBULGE") => {
                let i = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let b: Vec<f64> = g.iter().filter(|x| x.0 == 42).filter_map(|x| x.1.num()).collect();
                return match b.get(i as usize) {
                    Some(x) => ok(Value::Dbl(*x)),
                    None => std_err(9),
                };
            }
            ("LWPOLYLINE", "SETBULGE") | ("LWPOLYLINE", "ADDVERTEX") => {
                let i = match arg(&a, 0) {
                    Some(v) => self.to_i(v)?,
                    None => return std_err(449),
                };
                let val = a.get(1).cloned().unwrap_or(Value::Empty);
                self.poly_edit(id, g, m, i, val)?;
                return ok(Value::Empty);
            }
            ("LWPOLYLINE", "ELEVATION") => return ok(Value::Dbl(getf(38, 0.0))),
            ("DIMENSION", "MEASUREMENT") => return ok(Value::Dbl(getf(42, 0.0))),
            ("INSERT", "INSUNITS") => return ok(Value::str("")),
            (_, "LENGTH") | (_, "AREA") | (_, "CIRCUMFERENCE") => {
                let r = self.ext("PROPS", vec![DV::Ename(id)])?;
                let it = r.items();
                let k = if m == "AREA" { 1 } else { 0 };
                return ok(Value::Dbl(it.get(k).and_then(|x| x.num()).unwrap_or(0.0)));
            }
            _ => {}
        }
        if let Some((code, pk)) = prop_code(&kind, m) {
            let v = gget(&g, code);
            return ok(match pk {
                PK::S => Value::Str(v.and_then(|x| x.as_str()).unwrap_or("").to_string()),
                PK::F => Value::Dbl(v.and_then(|x| x.num()).unwrap_or(if matches!(code, 41 | 42 | 43) && kind == "INSERT" { 1.0 } else { 0.0 })),
                PK::I => Value::Int(v.and_then(|x| x.num()).unwrap_or(0.0) as i64),
                PK::P => {
                    let (x, y, z) = v.and_then(|x| x.point()).unwrap_or((0.0, 0.0, 0.0));
                    pt_val(x, y, z)
                }
                PK::Closed => Value::Bool(v.and_then(|x| x.num()).unwrap_or(0.0) as i64 & 1 != 0),
            });
        }
        if kind == "TEXT" && m == "ALIGNMENT" {
            let h = geti(72, 0);
            let v = geti(73, 0);
            return ok(Value::Int(match (h, v) {
                (h, 0) => h,
                (h, 3) => 6 + h,
                (h, 2) => 9 + h,
                (h, 1) => 12 + h,
                _ => 0,
            }));
        }
        no_member(&format!("Acad{}", title_case(&kind)), m)
    }

    fn poly_edit(&mut self, id: u64, g: Vec<(i64, DV)>, m: &str, i: i64, val: Value) -> R<()> {
        // si ricostruisce la lista dei vertici
        let head: Vec<(i64, DV)> = g.iter().filter(|x| !matches!(x.0, 10 | 40 | 41 | 42 | 90 | -1)).cloned().collect();
        let mut verts: Vec<((f64, f64), f64)> = Vec::new();
        let mut cur: Option<((f64, f64), f64)> = None;
        for (c, v) in &g {
            match c {
                10 => {
                    if let Some(x) = cur.take() {
                        verts.push(x);
                    }
                    let (x, y, _) = v.point().unwrap_or((0.0, 0.0, 0.0));
                    cur = Some(((x, y), 0.0));
                }
                42 => {
                    if let Some(x) = cur.as_mut() {
                        x.1 = v.num().unwrap_or(0.0);
                    }
                }
                _ => {}
            }
        }
        if let Some(x) = cur.take() {
            verts.push(x);
        }
        let iu = i as usize;
        if m == "SETBULGE" {
            if i < 0 || iu >= verts.len() {
                return std_err(9);
            }
            verts[iu].1 = self.to_f(&val)?;
        } else {
            let (x, y, _) = self.val_pt(&val)?;
            if i < 0 || iu > verts.len() {
                return std_err(9);
            }
            verts.insert(iu, ((x, y), 0.0));
        }
        self.write_poly(id, head, verts)
    }

    fn write_poly(&mut self, id: u64, head: Vec<(i64, DV)>, verts: Vec<((f64, f64), f64)>) -> R<()> {
        let mut out = vec![(-1, DV::Ename(id))];
        out.extend(head.into_iter().filter(|x| x.0 != -1));
        out.push((90, DV::Int(verts.len() as i64)));
        for ((x, y), b) in verts {
            out.push((10, DV::list(vec![DV::Real(x), DV::Real(y)])));
            out.push((42, DV::Real(b)));
        }
        self.entmod(out)
    }

    fn ent_let(&mut self, id: u64, m: &str, a: Vec<Value>, v: Value) -> R<()> {
        let mut g = self.entget(id)?;
        let kind = gget(&g, 0).and_then(|v| v.as_str()).unwrap_or("").to_string();
        match (kind.as_str(), m) {
            (_, "VISIBLE") | (_, "MATERIAL") | (_, "PLOTSTYLENAME") | (_, "NORMAL") | (_, "THICKNESS") => return Ok(()),
            (_, "COLOR") | (_, "TRUECOLOR") => {
                let c = self.to_i(&v)?;
                gset(&mut g, 62, DV::Int(c));
                g.retain(|x| x.0 != 420);
                return self.entmod(g);
            }
            ("LWPOLYLINE", "COORDINATES") => {
                let f = self.flat(&v)?;
                if f.len() < 4 || f.len() % 2 != 0 {
                    return err(5, "Le coordinate devono essere coppie (x, y)");
                }
                let head: Vec<(i64, DV)> = g.iter().filter(|x| !matches!(x.0, 10 | 40 | 41 | 42 | 90 | -1)).cloned().collect();
                let verts = f.chunks(2).map(|c| ((c[0], c[1]), 0.0)).collect();
                return self.write_poly(id, head, verts);
            }
            ("LWPOLYLINE", "COORDINATE") => {
                let i = match arg(&a, 0) {
                    Some(x) => self.to_i(x)?,
                    None => return std_err(449),
                };
                let (x, y, _) = self.val_pt(&v)?;
                let mut k = -1i64;
                for item in g.iter_mut() {
                    if item.0 == 10 {
                        k += 1;
                        if k == i {
                            item.1 = DV::list(vec![DV::Real(x), DV::Real(y)]);
                        }
                    }
                }
                if i < 0 || i > k {
                    return std_err(9);
                }
                return self.entmod(g);
            }
            ("LWPOLYLINE", "CONSTANTWIDTH") => {
                let w = self.to_f(&v)?;
                for item in g.iter_mut() {
                    if matches!(item.0, 40 | 41 | 43) {
                        item.1 = DV::Real(w);
                    }
                }
                gset(&mut g, 43, DV::Real(w));
                return self.entmod(g);
            }
            ("CIRCLE" | "ARC", "DIAMETER") => {
                let d = self.to_f(&v)?;
                gset(&mut g, 40, DV::Real(d / 2.0));
                return self.entmod(g);
            }
            ("CIRCLE", "AREA") => {
                let ar = self.to_f(&v)?;
                gset(&mut g, 40, DV::Real((ar / PI).sqrt()));
                return self.entmod(g);
            }
            ("CIRCLE", "CIRCUMFERENCE") => {
                let c = self.to_f(&v)?;
                gset(&mut g, 40, DV::Real(c / TAU));
                return self.entmod(g);
            }
            ("ARC", "STARTANGLE") | ("ARC", "ENDANGLE") => {
                let x = norm_ang(self.to_f(&v)?);
                gset(&mut g, if m == "STARTANGLE" { 50 } else { 51 }, DV::Real(x));
                return self.entmod(g);
            }
            ("TEXT", "ALIGNMENT") => {
                let al = self.to_i(&v)?;
                let (h, vv) = match al {
                    0..=5 => (al, 0),
                    6..=8 => (al - 6, 3),
                    9..=11 => (al - 9, 2),
                    12..=14 => (al - 12, 1),
                    _ => return std_err(5),
                };
                gset(&mut g, 72, DV::Int(h));
                gset(&mut g, 73, DV::Int(vv));
                return self.entmod(g);
            }
            ("LINE", "LENGTH") => {
                // cambia la lunghezza lasciando fermo il punto iniziale
                let l = self.to_f(&v)?;
                let (x1, y1, z1) = gget(&g, 10).and_then(|d| d.point()).unwrap_or_default();
                let (x2, y2, _) = gget(&g, 11).and_then(|d| d.point()).unwrap_or_default();
                let ang = (y2 - y1).atan2(x2 - x1);
                gset(&mut g, 11, dvp(x1 + l * ang.cos(), y1 + l * ang.sin(), z1));
                return self.entmod(g);
            }
            _ => {}
        }
        let Some((code, pk)) = prop_code(&kind, m) else {
            return no_member(&format!("Acad{}", title_case(&kind)), m);
        };
        if code == 5 {
            return err(-2145386493, "La proprietà Handle è di sola lettura");
        }
        let val = match pk {
            PK::S => DV::Str(self.to_s(&v)?),
            PK::F => DV::Real(self.to_f(&v)?),
            PK::I => DV::Int(self.to_i(&v)?),
            PK::P => {
                let (x, y, z) = self.val_pt(&v)?;
                dvp(x, y, z)
            }
            PK::Closed => {
                let old = gget(&g, 70).and_then(|x| x.num()).unwrap_or(0.0) as i64;
                DV::Int(if self.to_b(&v)? { old | 1 } else { old & !1 })
            }
        };
        if kind == "TEXT" && code == 10 {
            // spostando il punto di inserimento si sposta anche quello di allineamento
            if let (Some((x0, y0, _)), Some((x1, y1, z1)), Some((nx, ny, _))) = (gget(&g, 10).and_then(|d| d.point()), gget(&g, 11).and_then(|d| d.point()), val.point()) {
                gset(&mut g, 11, dvp(x1 + nx - x0, y1 + ny - y0, z1));
            }
        }
        gset(&mut g, code, val);
        self.entmod(g)
    }

    fn attr_call(&mut self, id: u64, tag: &str, m: &str, _a: Vec<Value>) -> R<Out> {
        let r = self.ext("ATTRS", vec![DV::Ename(id)])?;
        let val = r.items().into_iter().find_map(|p| if let DV::Pair(t, v) = p { if t.as_str() == Some(tag) { v.as_str().map(|s| s.to_string()) } else { None } } else { None });
        match m {
            "TAGSTRING" => ok(Value::Str(tag.to_string())),
            "TEXTSTRING" => ok(Value::Str(val.unwrap_or_default())),
            "OBJECTNAME" => ok(Value::str("AcDbAttribute")),
            "INVISIBLE" | "CONSTANT" => ok(Value::Bool(false)),
            "UPDATE" => ok(Value::Empty),
            _ => no_member("AcadAttributeReference", m),
        }
    }
}
