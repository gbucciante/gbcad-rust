//! I valori VBA: Variant, matrici, oggetti.

use std::cell::RefCell;
use std::rc::Rc;

/// Tipo dichiarato di una variabile (As …).
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Variant,
    Byte,
    Integer,
    Long,
    Single,
    Double,
    Currency,
    Date,
    Str,
    Boolean,
    Object,
    Udt(String),
}

impl Ty {
    pub fn parse(name: &str) -> Ty {
        let up = name.to_uppercase();
        let last = up.rsplit('.').next().unwrap_or(&up).to_string();
        match last.as_str() {
            "VARIANT" | "ANY" => Ty::Variant,
            "BYTE" => Ty::Byte,
            "INTEGER" => Ty::Integer,
            "LONG" | "LONGLONG" | "LONGPTR" => Ty::Long,
            "SINGLE" => Ty::Single,
            "DOUBLE" | "DECIMAL" => Ty::Double,
            "CURRENCY" => Ty::Currency,
            "DATE" => Ty::Date,
            "STRING" => Ty::Str,
            "BOOLEAN" => Ty::Boolean,
            _ => Ty::Object,
        }
    }
    pub fn default_value(&self) -> Value {
        match self {
            Ty::Variant => Value::Empty,
            Ty::Byte | Ty::Integer | Ty::Long => Value::Int(0),
            Ty::Single | Ty::Double | Ty::Currency => Value::Dbl(0.0),
            Ty::Date => Value::Date(0.0),
            Ty::Str => Value::Str(String::new()),
            Ty::Boolean => Value::Bool(false),
            Ty::Object => Value::Nothing,
            Ty::Udt(_) => Value::Empty,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub lb: Vec<i64>,
    pub len: Vec<usize>,
    pub data: Vec<Value>,
    pub ty: Ty,
}

impl Array {
    pub fn new(bounds: &[(i64, i64)], ty: Ty, fill: Value) -> Array {
        let lb: Vec<i64> = bounds.iter().map(|b| b.0).collect();
        let len: Vec<usize> = bounds.iter().map(|b| (b.1 - b.0 + 1).max(0) as usize).collect();
        let n = if len.is_empty() { 0 } else { len.iter().product() };
        Array { lb, len, data: vec![fill; n], ty }
    }
    pub fn from_vec(v: Vec<Value>, ty: Ty) -> Array {
        Array { lb: vec![0], len: vec![v.len()], data: v, ty }
    }
    pub fn dims(&self) -> usize {
        self.len.len()
    }
    pub fn offset(&self, idx: &[i64]) -> Option<usize> {
        if idx.len() != self.len.len() || self.len.is_empty() {
            return None;
        }
        let mut off = 0usize;
        for (k, &i) in idx.iter().enumerate() {
            let r = i - self.lb[k];
            if r < 0 || r as usize >= self.len[k] {
                return None;
            }
            off = off * self.len[k] + r as usize;
        }
        Some(off)
    }
    pub fn bounds(&self) -> Vec<(i64, i64)> {
        self.lb.iter().zip(&self.len).map(|(&l, &n)| (l, l + n as i64 - 1)).collect()
    }
    /// ReDim Preserve: copia gli elementi che esistono in tutte e due le forme.
    pub fn reshape(&self, bounds: &[(i64, i64)]) -> Array {
        let fill = self.ty.default_value();
        let mut a = Array::new(bounds, self.ty.clone(), fill);
        if self.len.is_empty() || self.len.len() != bounds.len() {
            return a;
        }
        let mut idx: Vec<i64> = a.lb.clone();
        if a.data.is_empty() {
            return a;
        }
        loop {
            if let (Some(src), Some(dst)) = (self.offset(&idx), a.offset(&idx)) {
                a.data[dst] = self.data[src].clone();
            }
            // incremento dell'indice (ultima dimensione più veloce)
            let mut k = idx.len();
            loop {
                if k == 0 {
                    return a;
                }
                k -= 1;
                idx[k] += 1;
                if idx[k] <= bounds[k].1 {
                    break;
                }
                idx[k] = bounds[k].0;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Udt {
    pub name: String,
    pub fields: Vec<(String, Value)>,
}

#[derive(Debug, Default)]
pub struct SelSet {
    pub name: String,
    pub ids: Vec<u64>,
}

/// Oggetti: quelli del modello a oggetti di AutoCAD e alcuni di VBA.
#[derive(Debug)]
pub enum Obj {
    App,
    Doc,
    Documents,
    /// false = ModelSpace, true = PaperSpace
    Space(bool),
    Utility,
    Layers,
    Layer(String),
    Blocks,
    Block(String),
    Ent(u64),
    /// attributo di un blocco inserito: (inserimento, etichetta)
    Attr(u64, String),
    SelSets,
    SelSet(RefCell<SelSet>),
    Debug,
    Err,
    Collection(RefCell<Vec<(Option<String>, Value)>>),
    Dict(RefCell<Vec<(Value, Value)>>, RefCell<bool>),
    Preferences,
}

impl Obj {
    pub fn class_name(&self) -> &'static str {
        match self {
            Obj::App => "AcadApplication",
            Obj::Doc => "AcadDocument",
            Obj::Documents => "AcadDocuments",
            Obj::Space(false) => "IAcadModelSpace",
            Obj::Space(true) => "IAcadPaperSpace",
            Obj::Utility => "IAcadUtility",
            Obj::Layers => "IAcadLayers",
            Obj::Layer(_) => "IAcadLayer",
            Obj::Blocks => "IAcadBlocks",
            Obj::Block(_) => "IAcadBlock",
            Obj::Ent(_) => "IAcadEntity",
            Obj::Attr(..) => "IAcadAttributeReference",
            Obj::SelSets => "IAcadSelectionSets",
            Obj::SelSet(_) => "IAcadSelectionSet",
            Obj::Debug => "Debug",
            Obj::Err => "ErrObject",
            Obj::Collection(_) => "Collection",
            Obj::Dict(..) => "Dictionary",
            Obj::Preferences => "IAcadPreferences",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Empty,
    Null,
    Nothing,
    /// argomento Optional non passato
    Missing,
    Bool(bool),
    Int(i64),
    Dbl(f64),
    Date(f64),
    Str(String),
    Arr(Box<Array>),
    Obj(Rc<Obj>),
    Udt(Box<Udt>),
}

impl PartialEq for Value {
    fn eq(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::Obj(a), Value::Obj(b)) => same_obj(a, b),
            (Value::Empty, Value::Empty) | (Value::Null, Value::Null) | (Value::Nothing, Value::Nothing) | (Value::Missing, Value::Missing) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Dbl(a), Value::Dbl(b)) | (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Arr(a), Value::Arr(b)) => a == b,
            (Value::Udt(a), Value::Udt(b)) => a == b,
            _ => false,
        }
    }
}

pub fn same_obj(a: &Rc<Obj>, b: &Rc<Obj>) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }
    match (&**a, &**b) {
        (Obj::Ent(x), Obj::Ent(y)) => x == y,
        (Obj::Layer(x), Obj::Layer(y)) | (Obj::Block(x), Obj::Block(y)) => x.eq_ignore_ascii_case(y),
        (Obj::Attr(x, t), Obj::Attr(y, u)) => x == y && t == u,
        (Obj::App, Obj::App) | (Obj::Doc, Obj::Doc) | (Obj::Utility, Obj::Utility) | (Obj::Layers, Obj::Layers) | (Obj::Blocks, Obj::Blocks) | (Obj::SelSets, Obj::SelSets) | (Obj::Debug, Obj::Debug) | (Obj::Err, Obj::Err) | (Obj::Documents, Obj::Documents) => true,
        (Obj::Space(x), Obj::Space(y)) => x == y,
        _ => false,
    }
}

/// Formatta un numero come fa VBA (15 cifre significative, senza zeri inutili).
pub fn fmt_num(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    let ax = x.abs();
    if !(1e-5..1e15).contains(&ax) {
        let s = format!("{:.14E}", x);
        let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
        let m = m.trim_end_matches('0').trim_end_matches('.');
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{m}E{}{:02}", if e < 0 { "-" } else { "+" }, e.abs());
    }
    let mag = ax.log10().floor() as i32;
    let dec = (14 - mag).clamp(0, 20) as usize;
    let s = format!("{:.*}", dec, x);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/// Converte un testo in numero come VBA (CDbl): spazi ammessi, punto decimale.
pub fn parse_num(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(h) = t.strip_prefix("&H").or_else(|| t.strip_prefix("&h")) {
        return i64::from_str_radix(h, 16).ok().map(|v| v as f64);
    }
    t.parse::<f64>().ok().or_else(|| t.replace(',', ".").parse::<f64>().ok().filter(|_| t.matches(',').count() == 1 && !t.contains('.')))
}

/// Val(): legge le cifre iniziali e si ferma al primo carattere non numerico.
pub fn val_prefix(s: &str) -> f64 {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(h) = t.strip_prefix("&H").or_else(|| t.strip_prefix("&h")) {
        let d: String = h.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        return i64::from_str_radix(&d, 16).map(|v| v as f64).unwrap_or(0.0);
    }
    let mut best = 0.0;
    let mut end = 0;
    let b: Vec<char> = t.chars().collect();
    for k in 1..=b.len() {
        let p: String = b[..k].iter().collect();
        if let Ok(v) = p.parse::<f64>() {
            best = v;
            end = k;
        } else if !(p.ends_with('e') || p.ends_with('E') || p.ends_with('-') || p.ends_with('+') || p.ends_with('.')) && k > end + 2 {
            break;
        }
    }
    best
}

impl Value {
    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }
    pub fn is_obj(&self) -> bool {
        matches!(self, Value::Obj(_) | Value::Nothing)
    }
    pub fn type_name(&self) -> String {
        match self {
            Value::Empty => "Empty".into(),
            Value::Null => "Null".into(),
            Value::Nothing => "Nothing".into(),
            Value::Missing => "Error".into(),
            Value::Bool(_) => "Boolean".into(),
            Value::Int(i) => if (-32768..=32767).contains(i) { "Integer" } else { "Long" }.into(),
            Value::Dbl(_) => "Double".into(),
            Value::Date(_) => "Date".into(),
            Value::Str(_) => "String".into(),
            Value::Arr(a) => format!("{}()", match &a.ty {
                Ty::Variant => "Variant",
                Ty::Double => "Double",
                Ty::Integer => "Integer",
                Ty::Long => "Long",
                Ty::Str => "String",
                Ty::Boolean => "Boolean",
                Ty::Single => "Single",
                _ => "Object",
            }),
            Value::Obj(o) => o.class_name().trim_start_matches('I').to_string(),
            Value::Udt(u) => u.name.clone(),
        }
    }
    pub fn var_type(&self) -> i64 {
        match self {
            Value::Empty => 0,
            Value::Null => 1,
            Value::Int(i) => if (-32768..=32767).contains(i) { 2 } else { 3 },
            Value::Dbl(_) => 5,
            Value::Date(_) => 7,
            Value::Str(_) => 8,
            Value::Obj(_) | Value::Nothing => 9,
            Value::Missing => 10,
            Value::Bool(_) => 11,
            Value::Udt(_) => 36,
            Value::Arr(a) => 8192 + match a.ty {
                Ty::Double => 5,
                Ty::Integer => 2,
                Ty::Long => 3,
                Ty::Str => 8,
                Ty::Boolean => 11,
                Ty::Single => 4,
                Ty::Object => 9,
                _ => 12,
            },
        }
    }
}
