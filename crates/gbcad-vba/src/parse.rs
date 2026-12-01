//! Analisi sintattica: il codice di un modulo diventa procedure fatte di istruzioni "piatte"
//! (con salti), così GoTo, On Error GoTo e Resume Next sono semplici.

use std::collections::HashMap;
use std::rc::Rc;

use crate::lex::{lex, Tok, Token};
use crate::value::{Ty, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IDiv,
    Mod,
    Pow,
    Cat,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Is,
    Like,
    And,
    Or,
    Xor,
    Eqv,
    Imp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    /// negazione logica (per Until): vero se il valore è falso
    LNot,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Lit(Value),
    Id(String),
    Member(Box<Expr>, String),
    /// .Nome dentro With
    WithMember(String),
    Call(Box<Expr>, Vec<Arg>),
    Paren(Box<Expr>),
    Un(UnOp, Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    New(String),
    TypeOf(Box<Expr>, String),
}

#[derive(Clone, Debug)]
pub enum Arg {
    Pos(Expr),
    Named(String, Expr),
    Missing,
}

#[derive(Clone, Debug)]
pub struct DimVar {
    pub name: String,
    /// None = scalare; Some(vec![]) = matrice dinamica; altrimenti (inferiore, superiore)
    pub bounds: Option<Vec<(Option<Expr>, Expr)>>,
    pub ty: Ty,
    pub new: bool,
}

#[derive(Clone, Debug)]
pub enum CaseCond {
    Eq(Expr),
    Range(Expr, Expr),
    Is(BinOp, Expr),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Dim(Vec<DimVar>, bool),
    ReDim(bool, Vec<DimVar>),
    Const(Vec<(String, Expr)>),
    Assign(Expr, Expr, bool),
    Call(Expr, Vec<Arg>),
    Print(Vec<(Option<Expr>, char)>),
    Erase(Vec<Expr>),
    OnErrorNext,
    OnErrorGoto(usize),
    OnErrorZero,
    ResumeNext,
    Resume,
    ResumeAt(usize),
    Randomize(Option<Expr>),
    End,
    Nop,
}

#[derive(Clone, Debug)]
pub enum Op {
    S(Stmt),
    JmpIfNot(Expr, usize),
    Jmp(usize),
    ForInit { var: Expr, from: Expr, to: Expr, step: Option<Expr>, slot: usize, exit: usize },
    ForNext { var: Expr, slot: usize, body: usize },
    EachInit { var: Expr, coll: Expr, slot: usize, exit: usize },
    EachNext { var: Expr, slot: usize, body: usize },
    SelEval(Expr, usize),
    Case(usize, Vec<CaseCond>, usize),
    WithPush(Expr),
    WithPop,
    Ret,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProcKind {
    Sub,
    Function,
    PropGet,
    PropLet,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub byval: bool,
    pub optional: bool,
    pub default: Option<Expr>,
    pub paramarray: bool,
    pub ty: Ty,
    pub array: bool,
}

#[derive(Debug)]
pub struct Proc {
    pub name: String,
    pub key: String,
    pub kind: ProcKind,
    pub public: bool,
    pub params: Vec<Param>,
    pub ret: Ty,
    pub ops: Vec<Op>,
    pub lines: Vec<u32>,
    pub nslots: usize,
}

#[derive(Debug, Default)]
pub struct Module {
    pub name: String,
    pub procs: HashMap<String, Rc<Proc>>,
    /// ordine di definizione (per l'elenco delle macro)
    pub order: Vec<String>,
    pub decls: Vec<(DimVar, bool)>,
    pub consts: Vec<(String, Expr, bool)>,
    pub types: HashMap<String, Vec<(String, Ty, Option<Vec<(Option<Expr>, Expr)>>)>>,
    pub enums: Vec<(String, i64)>,
    pub explicit: bool,
    pub base1: bool,
    pub compare_text: bool,
}

#[derive(Debug)]
pub struct PErr {
    pub line: u32,
    pub msg: String,
}

type PR<T> = Result<T, PErr>;

struct LoopCtx {
    kind: &'static str,
    exits: Vec<usize>,
    with_depth: usize,
}

struct Parser {
    t: Vec<Token>,
    p: usize,
    // stato della procedura in compilazione
    ops: Vec<Op>,
    lines: Vec<u32>,
    loops: Vec<LoopCtx>,
    labels: HashMap<String, usize>,
    gotos: Vec<(usize, String)>,
    slots: usize,
    with_depth: usize,
}

fn up(s: &str) -> String {
    s.to_uppercase()
}

const KEYWORDS: &[&str] = &[
    "IF", "THEN", "ELSE", "ELSEIF", "END", "FOR", "NEXT", "TO", "STEP", "DO", "LOOP", "WHILE", "WEND", "UNTIL", "SELECT", "CASE", "WITH", "DIM", "REDIM", "SET", "LET", "CALL", "EXIT", "SUB", "FUNCTION", "AND", "OR", "NOT", "XOR", "MOD", "IS", "NEW", "GOTO", "ON", "RESUME", "CONST", "EACH", "IN", "PRIVATE", "PUBLIC", "STATIC", "PROPERTY",
];

impl Parser {
    fn peek(&self) -> &Tok {
        &self.t[self.p].t
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.t[(self.p + k).min(self.t.len() - 1)].t
    }
    fn line(&self) -> u32 {
        self.t[self.p].line
    }
    fn err<T>(&self, msg: impl Into<String>) -> PR<T> {
        Err(PErr { line: self.line(), msg: msg.into() })
    }
    fn next(&mut self) -> Tok {
        let t = self.t[self.p].t.clone();
        if self.p < self.t.len() - 1 {
            self.p += 1;
        }
        t
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Id(s) if s.eq_ignore_ascii_case(k))
    }
    fn is_kw_at(&self, off: usize, k: &str) -> bool {
        matches!(self.peek_at(off), Tok::Id(s) if s.eq_ignore_ascii_case(k))
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn expect_kw(&mut self, k: &str) -> PR<()> {
        if self.eat_kw(k) {
            Ok(())
        } else {
            self.err(format!("Previsto: {k}"))
        }
    }
    fn is_op(&self, o: &str) -> bool {
        matches!(self.peek(), Tok::Op(x) if *x == o)
    }
    fn eat_op(&mut self, o: &str) -> bool {
        if self.is_op(o) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn expect_op(&mut self, o: &str) -> PR<()> {
        if self.eat_op(o) {
            Ok(())
        } else {
            self.err(format!("Previsto: {o}"))
        }
    }
    fn ident(&mut self) -> PR<String> {
        match self.next() {
            Tok::Id(s) => Ok(s),
            t => {
                self.p -= 1;
                self.err(format!("Previsto un identificatore invece di {}", show_tok(&t)))
            }
        }
    }
    fn at_end(&self) -> bool {
        matches!(self.peek(), Tok::Nl | Tok::Eof) || self.is_op(":")
    }
    fn end_stmt(&mut self) -> PR<()> {
        match self.peek() {
            Tok::Nl | Tok::Eof => Ok(()),
            Tok::Op(":") => Ok(()),
            _ => {
                let t = self.peek().clone();
                self.err(format!("Prevista fine dell'istruzione, trovato {}", show_tok(&t)))
            }
        }
    }
    fn skip_seps(&mut self) {
        while matches!(self.peek(), Tok::Nl) || self.is_op(":") {
            self.p += 1;
        }
    }
    fn skip_line(&mut self) {
        while !matches!(self.peek(), Tok::Nl | Tok::Eof) {
            self.p += 1;
        }
    }

    fn emit(&mut self, op: Op, line: u32) -> usize {
        self.ops.push(op);
        self.lines.push(line);
        self.ops.len() - 1
    }
    fn here(&self) -> usize {
        self.ops.len()
    }
    fn patch(&mut self, at: usize, to: usize) {
        match &mut self.ops[at] {
            Op::JmpIfNot(_, t) | Op::Jmp(t) | Op::Case(_, _, t) => *t = to,
            Op::ForInit { exit, .. } | Op::EachInit { exit, .. } => *exit = to,
            Op::S(Stmt::OnErrorGoto(t)) | Op::S(Stmt::ResumeAt(t)) => *t = to,
            _ => {}
        }
    }
    fn slot(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }

    /* ---------------- espressioni ---------------- */

    fn expr(&mut self) -> PR<Expr> {
        self.imp()
    }
    fn imp(&mut self) -> PR<Expr> {
        let mut a = self.eqv()?;
        while self.eat_kw("IMP") {
            let b = self.eqv()?;
            a = Expr::Bin(BinOp::Imp, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn eqv(&mut self) -> PR<Expr> {
        let mut a = self.xor()?;
        while self.eat_kw("EQV") {
            let b = self.xor()?;
            a = Expr::Bin(BinOp::Eqv, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn xor(&mut self) -> PR<Expr> {
        let mut a = self.or()?;
        while self.eat_kw("XOR") {
            let b = self.or()?;
            a = Expr::Bin(BinOp::Xor, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn or(&mut self) -> PR<Expr> {
        let mut a = self.and()?;
        while self.eat_kw("OR") {
            let b = self.and()?;
            a = Expr::Bin(BinOp::Or, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn and(&mut self) -> PR<Expr> {
        let mut a = self.not()?;
        while self.eat_kw("AND") {
            let b = self.not()?;
            a = Expr::Bin(BinOp::And, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn not(&mut self) -> PR<Expr> {
        if self.eat_kw("NOT") {
            let a = self.not()?;
            return Ok(Expr::Un(UnOp::Not, Box::new(a)));
        }
        self.cmp()
    }
    fn cmp(&mut self) -> PR<Expr> {
        let mut a = self.cat()?;
        loop {
            let op = match self.peek() {
                Tok::Op("=") => BinOp::Eq,
                Tok::Op("<>") => BinOp::Ne,
                Tok::Op("<") => BinOp::Lt,
                Tok::Op(">") => BinOp::Gt,
                Tok::Op("<=") => BinOp::Le,
                Tok::Op(">=") => BinOp::Ge,
                Tok::Id(s) if s.eq_ignore_ascii_case("IS") => BinOp::Is,
                Tok::Id(s) if s.eq_ignore_ascii_case("LIKE") => BinOp::Like,
                _ => return Ok(a),
            };
            self.p += 1;
            // "=<" e "=>" scritti al contrario
            let b = self.cat()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
    }
    fn cat(&mut self) -> PR<Expr> {
        let mut a = self.add()?;
        while self.eat_op("&") {
            let b = self.add()?;
            a = Expr::Bin(BinOp::Cat, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn add(&mut self) -> PR<Expr> {
        let mut a = self.modulo()?;
        loop {
            let op = if self.eat_op("+") {
                BinOp::Add
            } else if self.eat_op("-") {
                BinOp::Sub
            } else {
                return Ok(a);
            };
            let b = self.modulo()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
    }
    fn modulo(&mut self) -> PR<Expr> {
        let mut a = self.idiv()?;
        while self.eat_kw("MOD") {
            let b = self.idiv()?;
            a = Expr::Bin(BinOp::Mod, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn idiv(&mut self) -> PR<Expr> {
        let mut a = self.mul()?;
        while self.eat_op("\\") {
            let b = self.mul()?;
            a = Expr::Bin(BinOp::IDiv, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn mul(&mut self) -> PR<Expr> {
        let mut a = self.unary()?;
        loop {
            let op = if self.eat_op("*") {
                BinOp::Mul
            } else if self.eat_op("/") {
                BinOp::Div
            } else {
                return Ok(a);
            };
            let b = self.unary()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
    }
    fn unary(&mut self) -> PR<Expr> {
        if self.eat_op("-") {
            let a = self.unary()?;
            return Ok(Expr::Un(UnOp::Neg, Box::new(a)));
        }
        if self.eat_op("+") {
            return self.unary();
        }
        self.pow()
    }
    fn pow(&mut self) -> PR<Expr> {
        let mut a = self.postfix(false)?;
        while self.eat_op("^") {
            let b = if self.eat_op("-") { Expr::Un(UnOp::Neg, Box::new(self.postfix(false)?)) } else { self.postfix(false)? };
            a = Expr::Bin(BinOp::Pow, Box::new(a), Box::new(b));
        }
        Ok(a)
    }

    fn args(&mut self) -> PR<Vec<Arg>> {
        // già consumata "("
        let mut out = Vec::new();
        if self.eat_op(")") {
            return Ok(out);
        }
        loop {
            if self.is_op(",") {
                out.push(Arg::Missing);
            } else if self.is_op(")") {
                out.push(Arg::Missing);
            } else {
                out.push(self.arg()?);
            }
            if self.eat_op(",") {
                continue;
            }
            self.expect_op(")")?;
            return Ok(out);
        }
    }
    fn arg(&mut self) -> PR<Arg> {
        if let (Tok::Id(n), Tok::Op(":=")) = (self.peek().clone(), self.peek_at(1).clone()) {
            self.p += 2;
            return Ok(Arg::Named(up(&n), self.expr()?));
        }
        self.eat_kw("BYVAL");
        Ok(Arg::Pos(self.expr()?))
    }

    fn primary(&mut self) -> PR<Expr> {
        let line = self.line();
        match self.next() {
            Tok::Int(i) => Ok(Expr::Lit(Value::Int(i))),
            Tok::Num(x) => Ok(Expr::Lit(Value::Dbl(x))),
            Tok::Str(s) => Ok(Expr::Lit(Value::Str(s))),
            Tok::Date(s) => Ok(Expr::Lit(Value::Date(crate::builtins::parse_date(&s).unwrap_or(0.0)))),
            Tok::Op("(") => {
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(Expr::Paren(Box::new(e)))
            }
            Tok::Op(".") | Tok::Op("!") => {
                let n = self.ident()?;
                Ok(Expr::WithMember(up(&n)))
            }
            Tok::Id(s) => {
                let u = up(&s);
                match u.as_str() {
                    "TRUE" => Ok(Expr::Lit(Value::Bool(true))),
                    "FALSE" => Ok(Expr::Lit(Value::Bool(false))),
                    "NOTHING" => Ok(Expr::Lit(Value::Nothing)),
                    "EMPTY" => Ok(Expr::Lit(Value::Empty)),
                    "NULL" => Ok(Expr::Lit(Value::Null)),
                    "NEW" => {
                        let mut n = self.ident()?;
                        while self.eat_op(".") {
                            n = self.ident()?;
                        }
                        Ok(Expr::New(up(&n)))
                    }
                    "TYPEOF" => {
                        let e = self.postfix(false)?;
                        self.expect_kw("IS")?;
                        let mut n = self.ident()?;
                        while self.eat_op(".") {
                            n = self.ident()?;
                        }
                        Ok(Expr::TypeOf(Box::new(e), up(&n)))
                    }
                    "ADDRESSOF" => Err(PErr { line, msg: "AddressOf non è supportato".into() }),
                    _ => Ok(Expr::Id(u)),
                }
            }
            t => {
                self.p -= 1;
                Err(PErr { line, msg: format!("Espressione prevista, trovato {}", show_tok(&t)) })
            }
        }
    }

    /// Espressione con accessi a membri e chiamate. `stmt`: in testa a un'istruzione,
    /// dove `Foo (a), b` significa chiamare Foo con argomenti.
    fn postfix(&mut self, stmt: bool) -> PR<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.is_op(".") && (!self.t[self.p].sp || matches!(e, Expr::Call(..))) {
                self.p += 1;
                let n = self.ident()?;
                e = Expr::Member(Box::new(e), up(&n));
            } else if self.is_op("!") && matches!(self.peek_at(1), Tok::Id(_)) && !self.t[self.p].sp {
                // coll!chiave = coll("chiave")
                self.p += 1;
                let n = self.ident()?;
                e = Expr::Call(Box::new(e), vec![Arg::Pos(Expr::Lit(Value::Str(n)))]);
            } else if self.is_op("(") && !(stmt && self.t[self.p].sp) {
                self.p += 1;
                let a = self.args()?;
                e = Expr::Call(Box::new(e), a);
            } else {
                return Ok(e);
            }
        }
    }

    /* ---------------- istruzioni ---------------- */

    fn dim_var(&mut self) -> PR<DimVar> {
        let name = up(&self.ident()?);
        let mut bounds = None;
        if self.eat_op("(") {
            let mut b = Vec::new();
            if !self.eat_op(")") {
                loop {
                    let a = self.expr()?;
                    if self.eat_kw("TO") {
                        let c = self.expr()?;
                        b.push((Some(a), c));
                    } else {
                        b.push((None, a));
                    }
                    if self.eat_op(",") {
                        continue;
                    }
                    self.expect_op(")")?;
                    break;
                }
            }
            bounds = Some(b);
        }
        let mut ty = Ty::Variant;
        let mut new = false;
        if self.eat_kw("AS") {
            new = self.eat_kw("NEW");
            let mut tn = self.ident()?;
            while self.eat_op(".") {
                tn = format!("{tn}.{}", self.ident()?);
            }
            ty = Ty::parse(&tn);
            if ty == Ty::Object && !new && !is_object_type(&tn) {
                ty = Ty::Udt(up(&tn));
            }
            if new {
                ty = Ty::Udt(format!("NEW:{}", up(tn.rsplit('.').next().unwrap_or(&tn))));
            }
            if self.eat_op("*") {
                self.expr()?; // String * n
            }
        }
        Ok(DimVar { name, bounds, ty, new })
    }
    fn dim_list(&mut self) -> PR<Vec<DimVar>> {
        let mut v = vec![self.dim_var()?];
        while self.eat_op(",") {
            v.push(self.dim_var()?);
        }
        Ok(v)
    }
    fn const_list(&mut self) -> PR<Vec<(String, Expr)>> {
        let mut v = Vec::new();
        loop {
            let n = up(&self.ident()?);
            if self.eat_kw("AS") {
                self.ident()?;
            }
            self.expect_op("=")?;
            v.push((n, self.expr()?));
            if !self.eat_op(",") {
                return Ok(v);
            }
        }
    }

    /// Analizza istruzioni fino a una di quelle che chiudono il blocco; restituisce quale.
    fn block(&mut self, terms: &[&str]) -> PR<String> {
        loop {
            self.skip_seps();
            if matches!(self.peek(), Tok::Eof) {
                return self.err(format!("Manca {}", terms.first().unwrap_or(&"End")));
            }
            if let Some(t) = self.at_term(terms) {
                return Ok(t);
            }
            self.statement()?;
        }
    }
    fn at_term(&self, terms: &[&str]) -> Option<String> {
        let a = match self.peek() {
            Tok::Id(s) => up(s),
            _ => return None,
        };
        let b = match self.peek_at(1) {
            Tok::Id(s) => up(s),
            _ => String::new(),
        };
        for t in terms {
            let mut it = t.split(' ');
            let t1 = it.next().unwrap_or("");
            match it.next() {
                Some(t2) => {
                    if a == t1 && b == t2 {
                        return Some(t.to_string());
                    }
                }
                None => {
                    if a == t1 {
                        return Some(t.to_string());
                    }
                }
            }
        }
        None
    }

    fn exit_loop(&mut self, kind: &str, line: u32) -> PR<()> {
        let Some(k) = self.loops.iter().rposition(|l| l.kind == kind) else {
            return self.err(format!("Exit {kind} fuori da un ciclo {kind}"));
        };
        let pops = self.with_depth - self.loops[k].with_depth;
        for _ in 0..pops {
            self.emit(Op::WithPop, line);
        }
        let j = self.emit(Op::Jmp(0), line);
        self.loops[k].exits.push(j);
        Ok(())
    }
    fn close_loop(&mut self) {
        let l = self.loops.pop().unwrap();
        let h = self.here();
        for j in l.exits {
            self.patch(j, h);
        }
    }

    fn statement(&mut self) -> PR<()> {
        let line = self.line();
        // etichette: "Nome:" o un numero di riga in testa alla riga
        let line_start = self.p == 0 || matches!(self.t[self.p - 1].t, Tok::Nl);
        if line_start {
            if let (Tok::Id(n), Tok::Op(":")) = (self.peek().clone(), self.peek_at(1).clone()) {
                if !KEYWORDS.contains(&up(&n).as_str()) && !self.t[self.p + 1].sp {
                    self.labels.insert(up(&n), self.here());
                    self.p += 2;
                    return Ok(());
                }
            }
            if let Tok::Int(n) = self.peek().clone() {
                self.labels.insert(n.to_string(), self.here());
                self.p += 1;
                return Ok(());
            }
        }
        let kw = match self.peek() {
            Tok::Id(s) => up(s),
            _ => String::new(),
        };
        match kw.as_str() {
            "DIM" | "STATIC" => {
                self.p += 1;
                let v = self.dim_list()?;
                self.emit(Op::S(Stmt::Dim(v, kw == "STATIC")), line);
                self.end_stmt()
            }
            "REDIM" => {
                self.p += 1;
                let pres = self.eat_kw("PRESERVE");
                let v = self.dim_list()?;
                self.emit(Op::S(Stmt::ReDim(pres, v)), line);
                self.end_stmt()
            }
            "CONST" => {
                self.p += 1;
                let v = self.const_list()?;
                self.emit(Op::S(Stmt::Const(v)), line);
                self.end_stmt()
            }
            "PRIVATE" | "PUBLIC" if self.is_kw_at(1, "CONST") => {
                self.p += 2;
                let v = self.const_list()?;
                self.emit(Op::S(Stmt::Const(v)), line);
                self.end_stmt()
            }
            "SET" | "LET" => {
                self.p += 1;
                let target = self.postfix(false)?;
                self.expect_op("=")?;
                let v = self.expr()?;
                self.emit(Op::S(Stmt::Assign(target, v, kw == "SET")), line);
                self.end_stmt()
            }
            "CALL" => {
                self.p += 1;
                let e = self.postfix(false)?;
                self.emit(Op::S(Stmt::Call(e, vec![])), line);
                self.end_stmt()
            }
            "IF" => self.if_stmt(),
            "SELECT" => self.select_stmt(),
            "FOR" => self.for_stmt(),
            "DO" => self.do_stmt(),
            "WHILE" => {
                self.p += 1;
                let top = self.here();
                let c = self.expr()?;
                let j = self.emit(Op::JmpIfNot(c, 0), line);
                self.loops.push(LoopCtx { kind: "DO", exits: vec![], with_depth: self.with_depth });
                self.block(&["WEND"])?;
                self.p += 1;
                self.emit(Op::Jmp(top), line);
                let h = self.here();
                self.patch(j, h);
                self.close_loop();
                Ok(())
            }
            "WITH" => {
                self.p += 1;
                let e = self.expr()?;
                self.emit(Op::WithPush(e), line);
                self.with_depth += 1;
                self.block(&["END WITH"])?;
                self.p += 2;
                self.with_depth -= 1;
                self.emit(Op::WithPop, line);
                Ok(())
            }
            "EXIT" => {
                self.p += 1;
                let what = up(&self.ident()?);
                match what.as_str() {
                    "SUB" | "FUNCTION" | "PROPERTY" => {
                        self.emit(Op::Ret, line);
                    }
                    "FOR" => self.exit_loop("FOR", line)?,
                    "DO" => self.exit_loop("DO", line)?,
                    _ => return self.err(format!("Exit {what} non valido")),
                }
                self.end_stmt()
            }
            "GOTO" => {
                self.p += 1;
                let l = match self.next() {
                    Tok::Id(s) => up(&s),
                    Tok::Int(n) => n.to_string(),
                    _ => return self.err("Etichetta prevista"),
                };
                let j = self.emit(Op::Jmp(0), line);
                self.gotos.push((j, l));
                self.end_stmt()
            }
            "ON" if self.is_kw_at(1, "ERROR") => {
                self.p += 2;
                if self.eat_kw("RESUME") {
                    self.expect_kw("NEXT")?;
                    self.emit(Op::S(Stmt::OnErrorNext), line);
                } else {
                    self.expect_kw("GOTO")?;
                    match self.next() {
                        Tok::Int(0) => {
                            self.emit(Op::S(Stmt::OnErrorZero), line);
                        }
                        Tok::Op("-") => {
                            self.next();
                            self.emit(Op::S(Stmt::OnErrorZero), line);
                        }
                        Tok::Id(s) => {
                            let j = self.emit(Op::S(Stmt::OnErrorGoto(0)), line);
                            self.gotos.push((j, up(&s)));
                        }
                        Tok::Int(n) => {
                            let j = self.emit(Op::S(Stmt::OnErrorGoto(0)), line);
                            self.gotos.push((j, n.to_string()));
                        }
                        _ => return self.err("Etichetta prevista"),
                    }
                }
                self.end_stmt()
            }
            "RESUME" => {
                self.p += 1;
                if self.eat_kw("NEXT") {
                    self.emit(Op::S(Stmt::ResumeNext), line);
                } else if self.at_end() {
                    self.emit(Op::S(Stmt::Resume), line);
                } else {
                    let l = match self.next() {
                        Tok::Id(s) => up(&s),
                        Tok::Int(n) => n.to_string(),
                        _ => return self.err("Etichetta prevista"),
                    };
                    let j = self.emit(Op::S(Stmt::ResumeAt(0)), line);
                    self.gotos.push((j, l));
                }
                self.end_stmt()
            }
            "ERASE" => {
                self.p += 1;
                let mut v = vec![self.postfix(false)?];
                while self.eat_op(",") {
                    v.push(self.postfix(false)?);
                }
                self.emit(Op::S(Stmt::Erase(v)), line);
                self.end_stmt()
            }
            "RANDOMIZE" => {
                self.p += 1;
                let e = if self.at_end() { None } else { Some(self.expr()?) };
                self.emit(Op::S(Stmt::Randomize(e)), line);
                self.end_stmt()
            }
            "END" => {
                self.p += 1;
                self.emit(Op::S(Stmt::End), line);
                self.end_stmt()
            }
            "STOP" => {
                self.p += 1;
                self.emit(Op::S(Stmt::End), line);
                self.end_stmt()
            }
            "OPTION" | "ATTRIBUTE" | "DEFINT" | "DEFDBL" | "DEFLNG" | "DEFSTR" | "BEEP" | "DOEVENTS" => {
                self.skip_line();
                Ok(())
            }
            "OPEN" | "CLOSE" | "PRINT" | "WRITE" | "INPUT" | "LINE" | "GET" | "PUT" | "LOAD" | "UNLOAD" if self.looks_like_file_io() => self.err(format!("L'istruzione {kw} (file o UserForm) non è supportata da GB-CAD")),
            _ => self.simple(line),
        }
    }

    fn looks_like_file_io(&self) -> bool {
        // Open … For, Close #1, Print #1, Line Input #1, Unload Me
        match self.peek_at(1) {
            Tok::Op("#") => true,
            Tok::Id(s) if s.eq_ignore_ascii_case("INPUT") || s.eq_ignore_ascii_case("ME") => true,
            Tok::Str(_) => self.is_kw("OPEN"),
            Tok::Nl | Tok::Eof => self.is_kw("CLOSE"),
            _ => self.is_kw("UNLOAD") || self.is_kw("LOAD") || self.is_kw("OPEN") && self.t[self.p..].iter().take_while(|t| t.t != Tok::Nl).any(|t| matches!(&t.t, Tok::Id(s) if s.eq_ignore_ascii_case("FOR"))),
        }
    }

    fn simple(&mut self, line: u32) -> PR<()> {
        let target = self.postfix(true)?;
        if self.eat_op("=") {
            let v = self.expr()?;
            self.emit(Op::S(Stmt::Assign(target, v, false)), line);
            return self.end_stmt();
        }
        // Debug.Print a; b, c
        if let Expr::Member(b, m) = &target {
            if m == "PRINT" && matches!(&**b, Expr::Id(x) if x == "DEBUG") {
                let mut items = Vec::new();
                while !self.at_end() {
                    if self.eat_op(";") {
                        items.push((None, ';'));
                        continue;
                    }
                    if self.eat_op(",") {
                        items.push((None, ','));
                        continue;
                    }
                    let e = self.expr()?;
                    let sep = if self.eat_op(";") {
                        ';'
                    } else if self.eat_op(",") {
                        ','
                    } else {
                        '\n'
                    };
                    items.push((Some(e), sep));
                }
                self.emit(Op::S(Stmt::Print(items)), line);
                return self.end_stmt();
            }
        }
        let mut args = Vec::new();
        if !self.at_end() {
            loop {
                if self.is_op(",") {
                    args.push(Arg::Missing);
                } else {
                    args.push(self.arg()?);
                }
                if !self.eat_op(",") {
                    break;
                }
                if self.at_end() {
                    args.push(Arg::Missing);
                    break;
                }
            }
        }
        if args.is_empty() && !matches!(target, Expr::Id(_) | Expr::Member(..) | Expr::Call(..) | Expr::WithMember(_)) {
            return self.err("Istruzione non valida");
        }
        self.emit(Op::S(Stmt::Call(target, args)), line);
        self.end_stmt()
    }

    fn if_stmt(&mut self) -> PR<()> {
        let line = self.line();
        self.p += 1;
        let c = self.expr()?;
        self.expect_kw("THEN")?;
        if !matches!(self.peek(), Tok::Nl | Tok::Eof) {
            // If su una riga: If c Then a: b Else c
            let j = self.emit(Op::JmpIfNot(c, 0), line);
            self.single_line_stmts()?;
            if self.eat_kw("ELSE") {
                let je = self.emit(Op::Jmp(0), line);
                let h = self.here();
                self.patch(j, h);
                self.single_line_stmts()?;
                let h = self.here();
                self.patch(je, h);
            } else {
                let h = self.here();
                self.patch(j, h);
            }
            return Ok(());
        }
        let mut ends = Vec::new();
        let mut j = self.emit(Op::JmpIfNot(c, 0), line);
        loop {
            let t = self.block(&["ELSEIF", "ELSE", "END IF"])?;
            match t.as_str() {
                "ELSEIF" => {
                    ends.push(self.emit(Op::Jmp(0), line));
                    let h = self.here();
                    self.patch(j, h);
                    self.p += 1;
                    let l2 = self.line();
                    let c = self.expr()?;
                    self.expect_kw("THEN")?;
                    j = self.emit(Op::JmpIfNot(c, 0), l2);
                }
                "ELSE" => {
                    ends.push(self.emit(Op::Jmp(0), line));
                    let h = self.here();
                    self.patch(j, h);
                    j = usize::MAX;
                    self.p += 1;
                    self.block(&["END IF"])?;
                    self.p += 2;
                    break;
                }
                _ => {
                    self.p += 2;
                    break;
                }
            }
        }
        let h = self.here();
        if j != usize::MAX {
            self.patch(j, h);
        }
        for e in ends {
            self.patch(e, h);
        }
        Ok(())
    }

    fn single_line_stmts(&mut self) -> PR<()> {
        loop {
            if matches!(self.peek(), Tok::Nl | Tok::Eof) || self.is_kw("ELSE") {
                return Ok(());
            }
            // in un If su una riga "Else" chiude le istruzioni
            let save = self.p;
            let line = self.line();
            if matches!(self.peek(), Tok::Int(_)) {
                // If c Then 100  (GoTo implicito)
                if let Tok::Int(n) = self.next() {
                    let j = self.emit(Op::Jmp(0), line);
                    self.gotos.push((j, n.to_string()));
                }
            } else {
                self.statement_single()?;
            }
            if self.p == save {
                return self.err("Istruzione non valida");
            }
            if !self.eat_op(":") {
                return Ok(());
            }
        }
    }
    fn statement_single(&mut self) -> PR<()> {
        // come statement(), ma "Else" a metà riga termina l'istruzione
        let start = self.p;
        let mut depth = 0;
        let mut k = self.p;
        while !matches!(self.t[k].t, Tok::Nl | Tok::Eof) {
            match &self.t[k].t {
                Tok::Id(s) if s.eq_ignore_ascii_case("IF") => depth += 1,
                Tok::Id(s) if s.eq_ignore_ascii_case("ELSE") && depth == 0 && k > start => break,
                Tok::Op(":") if depth == 0 => break,
                _ => {}
            }
            k += 1;
        }
        // si sostituisce temporaneamente la fine con un a capo
        let saved = self.t[k].t.clone();
        let is_else = matches!(&saved, Tok::Id(s) if s.eq_ignore_ascii_case("ELSE"));
        if is_else {
            self.t[k].t = Tok::Nl;
        }
        let r = self.statement();
        if is_else {
            self.t[k].t = saved;
        }
        r
    }

    fn select_stmt(&mut self) -> PR<()> {
        let line = self.line();
        self.p += 1;
        self.expect_kw("CASE")?;
        let e = self.expr()?;
        let slot = self.slot();
        self.emit(Op::SelEval(e, slot), line);
        self.skip_seps();
        let mut ends = Vec::new();
        let mut pending: Option<usize> = None;
        loop {
            self.skip_seps();
            if self.at_term(&["END SELECT"]).is_some() {
                self.p += 2;
                break;
            }
            if !self.eat_kw("CASE") {
                return self.err("Previsto Case");
            }
            if let Some(pj) = pending.take() {
                let h = self.here();
                self.patch(pj, h);
            }
            let l2 = self.line();
            if self.eat_kw("ELSE") {
                self.block(&["END SELECT"])?;
                continue;
            }
            let mut conds = Vec::new();
            loop {
                if self.eat_kw("IS") {
                    let op = match self.next() {
                        Tok::Op("=") => BinOp::Eq,
                        Tok::Op("<>") => BinOp::Ne,
                        Tok::Op("<") => BinOp::Lt,
                        Tok::Op(">") => BinOp::Gt,
                        Tok::Op("<=") => BinOp::Le,
                        Tok::Op(">=") => BinOp::Ge,
                        _ => return self.err("Operatore di confronto previsto"),
                    };
                    conds.push(CaseCond::Is(op, self.expr()?));
                } else {
                    let a = self.expr()?;
                    if self.eat_kw("TO") {
                        conds.push(CaseCond::Range(a, self.expr()?));
                    } else {
                        conds.push(CaseCond::Eq(a));
                    }
                }
                if !self.eat_op(",") {
                    break;
                }
            }
            let j = self.emit(Op::Case(slot, conds, 0), l2);
            self.block(&["CASE", "END SELECT"])?;
            ends.push(self.emit(Op::Jmp(0), l2));
            pending = Some(j);
        }
        let h = self.here();
        if let Some(pj) = pending {
            self.patch(pj, h);
        }
        for e in ends {
            self.patch(e, h);
        }
        Ok(())
    }

    fn for_stmt(&mut self) -> PR<()> {
        let line = self.line();
        self.p += 1;
        let slot = self.slot();
        if self.eat_kw("EACH") {
            let var = self.postfix(false)?;
            self.expect_kw("IN")?;
            let coll = self.expr()?;
            let init = self.emit(Op::EachInit { var: var.clone(), coll, slot, exit: 0 }, line);
            self.loops.push(LoopCtx { kind: "FOR", exits: vec![init], with_depth: self.with_depth });
            self.block(&["NEXT"])?;
            self.p += 1;
            self.skip_next_vars();
            self.emit(Op::EachNext { var, slot, body: init + 1 }, line);
            self.close_loop();
            return Ok(());
        }
        let var = self.postfix(false)?;
        self.expect_op("=")?;
        let from = self.expr()?;
        self.expect_kw("TO")?;
        let to = self.expr()?;
        let step = if self.eat_kw("STEP") { Some(self.expr()?) } else { None };
        let init = self.emit(Op::ForInit { var: var.clone(), from, to, step, slot, exit: 0 }, line);
        self.loops.push(LoopCtx { kind: "FOR", exits: vec![init], with_depth: self.with_depth });
        let t = self.block(&["NEXT"])?;
        let _ = t;
        self.p += 1;
        // "Next j, i" chiude due cicli: caso raro, si accetta solo il primo nome
        self.skip_next_vars();
        self.emit(Op::ForNext { var, slot, body: init + 1 }, line);
        self.close_loop();
        Ok(())
    }
    fn skip_next_vars(&mut self) {
        if let Tok::Id(_) = self.peek() {
            self.p += 1;
        }
    }

    fn do_stmt(&mut self) -> PR<()> {
        let line = self.line();
        self.p += 1;
        let top = self.here();
        let mut pre = None;
        if self.eat_kw("WHILE") {
            let c = self.expr()?;
            pre = Some(self.emit(Op::JmpIfNot(c, 0), line));
        } else if self.eat_kw("UNTIL") {
            let c = self.expr()?;
            pre = Some(self.emit(Op::JmpIfNot(Expr::Un(UnOp::LNot, Box::new(c)), 0), line));
        }
        self.loops.push(LoopCtx { kind: "DO", exits: vec![], with_depth: self.with_depth });
        self.block(&["LOOP"])?;
        let l2 = self.line();
        self.p += 1;
        if self.eat_kw("WHILE") {
            let c = self.expr()?;
            self.emit(Op::JmpIfNot(Expr::Un(UnOp::LNot, Box::new(c)), top), l2);
        } else if self.eat_kw("UNTIL") {
            let c = self.expr()?;
            self.emit(Op::JmpIfNot(c, top), l2);
        } else {
            self.emit(Op::Jmp(top), l2);
        }
        let h = self.here();
        if let Some(j) = pre {
            self.patch(j, h);
        }
        self.close_loop();
        Ok(())
    }

    /* ---------------- modulo ---------------- */

    fn params(&mut self) -> PR<Vec<Param>> {
        let mut out = Vec::new();
        if !self.eat_op("(") {
            return Ok(out);
        }
        if self.eat_op(")") {
            return Ok(out);
        }
        loop {
            let optional = self.eat_kw("OPTIONAL");
            let mut byval = false;
            if self.eat_kw("BYVAL") {
                byval = true;
            } else {
                self.eat_kw("BYREF");
            }
            let paramarray = self.eat_kw("PARAMARRAY");
            let name = up(&self.ident()?);
            let mut array = false;
            if self.eat_op("(") {
                self.expect_op(")")?;
                array = true;
            }
            let mut ty = Ty::Variant;
            if self.eat_kw("AS") {
                let mut tn = self.ident()?;
                while self.eat_op(".") {
                    tn = format!("{tn}.{}", self.ident()?);
                }
                ty = Ty::parse(&tn);
                if ty == Ty::Object && !is_object_type(&tn) {
                    ty = Ty::Udt(up(&tn));
                }
            }
            let default = if self.eat_op("=") { Some(self.expr()?) } else { None };
            out.push(Param { name, byval, optional, default, paramarray, ty, array });
            if self.eat_op(",") {
                continue;
            }
            self.expect_op(")")?;
            return Ok(out);
        }
    }

    fn procedure(&mut self, public: bool) -> PR<Proc> {
        let kw = up(&self.ident()?);
        let kind = match kw.as_str() {
            "SUB" => ProcKind::Sub,
            "FUNCTION" => ProcKind::Function,
            "PROPERTY" => {
                let k = up(&self.ident()?);
                match k.as_str() {
                    "GET" => ProcKind::PropGet,
                    _ => ProcKind::PropLet,
                }
            }
            _ => return self.err("Previsto Sub o Function"),
        };
        let name = self.ident()?;
        let params = self.params()?;
        let mut ret = Ty::Variant;
        if self.eat_kw("AS") {
            let mut tn = self.ident()?;
            while self.eat_op(".") {
                tn = format!("{tn}.{}", self.ident()?);
            }
            ret = Ty::parse(&tn);
            if self.eat_op("(") {
                self.expect_op(")")?;
            }
        }
        self.end_stmt()?;
        self.ops.clear();
        self.lines.clear();
        self.loops.clear();
        self.labels.clear();
        self.gotos.clear();
        self.slots = 0;
        self.with_depth = 0;
        let end = match kind {
            ProcKind::Sub => "END SUB",
            ProcKind::Function => "END FUNCTION",
            _ => "END PROPERTY",
        };
        self.block(&[end])?;
        let l = self.line();
        self.p += 2;
        self.emit(Op::Ret, l);
        for (j, lab) in std::mem::take(&mut self.gotos) {
            match self.labels.get(&lab) {
                Some(&t) => self.patch(j, t),
                None => return Err(PErr { line: self.lines[j], msg: format!("Etichetta non definita: {lab}") }),
            }
        }
        let key = match kind {
            ProcKind::PropLet => format!("LET:{}", up(&name)),
            _ => up(&name),
        };
        Ok(Proc { name, key, kind, public, params, ret, ops: std::mem::take(&mut self.ops), lines: std::mem::take(&mut self.lines), nslots: self.slots })
    }

    fn module(&mut self, name: &str) -> PR<Module> {
        let mut m = Module { name: name.to_string(), ..Default::default() };
        loop {
            self.skip_seps();
            let line = self.line();
            let kw = match self.peek() {
                Tok::Eof => break,
                Tok::Id(s) => up(s),
                _ => return self.err("Dichiarazione prevista"),
            };
            match kw.as_str() {
                "ATTRIBUTE" | "VERSION" | "IMPLEMENTS" | "EVENT" | "DECLARE" | "DEFINT" | "DEFDBL" | "DEFLNG" | "DEFSTR" | "DEFBOOL" | "DEFVAR" => {
                    if kw == "DECLARE" {
                        return self.err("Declare (funzioni di Windows) non è supportato");
                    }
                    self.skip_line();
                }
                "BEGIN" => {
                    // intestazione dei file .frm/.cls: Begin … End
                    let mut depth = 0;
                    loop {
                        if self.is_kw("BEGIN") || self.is_kw("BEGINPROPERTY") {
                            depth += 1;
                        } else if self.is_kw("END") && matches!(self.peek_at(1), Tok::Nl) || self.is_kw("ENDPROPERTY") {
                            depth -= 1;
                        }
                        self.skip_line();
                        self.skip_seps();
                        if depth <= 0 || matches!(self.peek(), Tok::Eof) {
                            break;
                        }
                    }
                }
                "OPTION" => {
                    self.p += 1;
                    let o = up(&self.ident()?);
                    match o.as_str() {
                        "EXPLICIT" => m.explicit = true,
                        "BASE" => {
                            if let Tok::Int(n) = self.next() {
                                m.base1 = n == 1;
                            }
                        }
                        "COMPARE" => {
                            let c = up(&self.ident()?);
                            m.compare_text = c == "TEXT";
                        }
                        _ => {}
                    }
                    self.skip_line();
                }
                _ => {
                    let mut public = true;
                    let mut scoped = false;
                    if matches!(kw.as_str(), "PUBLIC" | "PRIVATE" | "GLOBAL" | "FRIEND") {
                        public = kw != "PRIVATE";
                        scoped = true;
                        self.p += 1;
                    }
                    self.eat_kw("STATIC");
                    let k2 = match self.peek() {
                        Tok::Id(s) => up(s),
                        _ => String::new(),
                    };
                    match k2.as_str() {
                        "SUB" | "FUNCTION" | "PROPERTY" => {
                            let p = self.procedure(public)?;
                            if m.procs.contains_key(&p.key) {
                                return Err(PErr { line, msg: format!("Nome duplicato: {}", p.name) });
                            }
                            m.order.push(p.key.clone());
                            m.procs.insert(p.key.clone(), Rc::new(p));
                        }
                        "CONST" => {
                            self.p += 1;
                            for (n, e) in self.const_list()? {
                                m.consts.push((n, e, public));
                            }
                            self.end_stmt()?;
                        }
                        "DIM" => {
                            self.p += 1;
                            for v in self.dim_list()? {
                                m.decls.push((v, public && scoped));
                            }
                            self.end_stmt()?;
                        }
                        "TYPE" => {
                            self.p += 1;
                            let tn = up(&self.ident()?);
                            let mut fields = Vec::new();
                            loop {
                                self.skip_seps();
                                if self.at_term(&["END TYPE"]).is_some() {
                                    self.p += 2;
                                    break;
                                }
                                let v = self.dim_var()?;
                                fields.push((v.name, v.ty, v.bounds));
                                self.end_stmt()?;
                            }
                            m.types.insert(tn, fields);
                        }
                        "ENUM" => {
                            self.p += 1;
                            self.ident()?;
                            let mut next = 0i64;
                            loop {
                                self.skip_seps();
                                if self.at_term(&["END ENUM"]).is_some() {
                                    self.p += 2;
                                    break;
                                }
                                let n = up(&self.ident()?);
                                if self.eat_op("=") {
                                    let neg = self.eat_op("-");
                                    match self.next() {
                                        Tok::Int(v) => next = if neg { -v } else { v },
                                        _ => return self.err("Valore intero previsto"),
                                    }
                                }
                                m.enums.push((n, next));
                                next += 1;
                                self.end_stmt()?;
                            }
                        }
                        "DECLARE" => return self.err("Declare (funzioni di Windows) non è supportato"),
                        "EVENT" => self.skip_line(),
                        _ if scoped => {
                            // Public x As Long
                            for v in self.dim_list()? {
                                m.decls.push((v, public));
                            }
                            self.end_stmt()?;
                        }
                        _ => {
                            return self.err(format!("Fuori dalle procedure sono ammesse solo dichiarazioni (trovato {})", if kw.is_empty() { "?".into() } else { kw }));
                        }
                    }
                }
            }
        }
        Ok(m)
    }
}

fn is_object_type(tn: &str) -> bool {
    let u = up(tn);
    let last = u.rsplit('.').next().unwrap_or(&u);
    last.starts_with("ACAD") || last.starts_with("IACAD") || matches!(last, "OBJECT" | "COLLECTION" | "DICTIONARY" | "ERROBJECT" | "APPLICATION" | "DOCUMENT" | "FILESYSTEMOBJECT")
}

fn show_tok(t: &Tok) -> String {
    match t {
        Tok::Id(s) => format!("'{s}'"),
        Tok::Int(i) => i.to_string(),
        Tok::Num(x) => x.to_string(),
        Tok::Str(s) => format!("\"{s}\""),
        Tok::Date(s) => format!("#{s}#"),
        Tok::Op(o) => format!("'{o}'"),
        Tok::Nl => "fine riga".into(),
        Tok::Eof => "fine del file".into(),
    }
}

fn new_parser(src: &str) -> PR<Parser> {
    let t = lex(src).map_err(|(line, msg)| PErr { line, msg })?;
    Ok(Parser { t, p: 0, ops: vec![], lines: vec![], loops: vec![], labels: HashMap::new(), gotos: vec![], slots: 0, with_depth: 0 })
}

pub fn parse_module(name: &str, src: &str) -> PR<Module> {
    new_parser(src)?.module(name)
}

/// Istruzioni sciolte (VBASTMT, finestra Immediata): diventano una procedura senza nome.
pub fn parse_stmts(src: &str) -> PR<Proc> {
    // "? espressione" come nella finestra Immediata
    let src: String = src
        .lines()
        .map(|l| match l.trim_start().strip_prefix('?') {
            Some(r) => format!("Debug.Print {r}"),
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut p = new_parser(&src)?;
    loop {
        p.skip_seps();
        if matches!(p.peek(), Tok::Eof) {
            break;
        }
        p.statement()?;
    }
    let l = p.line();
    p.emit(Op::Ret, l);
    for (j, lab) in std::mem::take(&mut p.gotos) {
        match p.labels.get(&lab) {
            Some(&t) => p.patch(j, t),
            None => return Err(PErr { line: 1, msg: format!("Etichetta non definita: {lab}") }),
        }
    }
    Ok(Proc { name: "Immediata".into(), key: "\u{1}IMMEDIATA".into(), kind: ProcKind::Sub, public: false, params: vec![], ret: Ty::Variant, nslots: p.slots, ops: p.ops, lines: p.lines })
}
