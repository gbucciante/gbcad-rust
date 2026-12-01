use std::cell::RefCell;
use std::rc::Rc;

use gbcad_lisp::{Host, Req, Resp, DV};

use crate::{Value, Vm};

struct TestHost {
    out: Rc<RefCell<Vec<String>>>,
}
impl Host for TestHost {
    fn print(&mut self, s: &str) {
        self.out.borrow_mut().push(s.to_string());
    }
    fn call(&mut self, r: Req) -> Resp {
        if let Req::Ext(op, a) = &r {
            if op == "DEBUG" {
                self.out.borrow_mut().push(a[0].as_str().unwrap_or("").to_string());
            }
            if op == "MSGBOX" {
                return Ok(DV::Int(6));
            }
        }
        Ok(DV::Nil)
    }
}

fn vm() -> (Vm, Rc<RefCell<Vec<String>>>) {
    let out = Rc::new(RefCell::new(vec![]));
    (Vm::new(Box::new(TestHost { out: out.clone() })), out)
}

fn run(src: &str, mac: &str) -> Vec<String> {
    let (mut v, out) = vm();
    v.load_module("Modulo1", src).unwrap();
    if let Err(e) = v.run_macro(mac) {
        panic!("{}", e.describe());
    }
    let r = out.borrow().clone();
    r
}

fn eval(src: &str, f: &str) -> Value {
    let (mut v, _) = vm();
    v.load_module("Modulo1", src).unwrap();
    v.call_function(f, vec![]).unwrap_or_else(|e| panic!("{}", e.describe()))
}

#[test]
fn cicli_e_condizioni() {
    let out = run(
        r#"
Option Explicit
Sub Prova()
    Dim i As Integer, s As Long
    For i = 1 To 10 Step 2
        s = s + i
    Next i
    Debug.Print "somma"; s
    Dim k As Integer
    Do While k < 3
        k = k + 1
    Loop
    If k = 3 Then Debug.Print "k3" Else Debug.Print "no"
    Select Case s
        Case 1 To 10: Debug.Print "piccolo"
        Case Is > 20: Debug.Print "grande"
        Case Else
            Debug.Print "medio"
    End Select
End Sub
"#,
        "Prova",
    );
    assert_eq!(out, vec!["somma 25 ", "k3", "grande"]);
}

#[test]
fn funzioni_byref_e_matrici() {
    let v = eval(
        r#"
Function Doppio(ByVal x As Double) As Double
    Doppio = x * 2
End Function
Sub Incrementa(n As Long)
    n = n + 1
End Sub
Function Prova() As Double
    Dim p(0 To 2) As Double
    p(0) = 1.5: p(1) = 2: p(2) = Doppio(p(1))
    Dim n As Long
    Incrementa n
    Call Incrementa(n)
    Dim v As Variant
    v = Array(1, 2, 3)
    ReDim Preserve v(4)
    v(4) = 10
    Prova = p(0) + p(2) + n + UBound(v) + v(4)
End Function
"#,
        "Prova",
    );
    assert_eq!(v, Value::Dbl(1.5 + 4.0 + 2.0 + 4.0 + 10.0));
}

#[test]
fn testo_e_formattazione() {
    let out = run(
        r##"
Sub T()
    Dim s As String
    s = "Ciao " & "mondo"
    Debug.Print UCase(Left(s, 4)), Len(s), InStr(s, "mondo")
    Debug.Print Format(3.14159, "0.00"); " "; Format(1234567.891, "#,##0.0")
    Debug.Print Replace("a-b-c", "-", "/") & " " & Join(Split("x y z"), ",")
    Debug.Print Mid$("abcdef", 2, 3), Trim("  x  ") & "|"
    Debug.Print CStr(0.1 + 0.2), 7 \ 2, 7 Mod 3, 2 ^ 10
    Debug.Print "abc" Like "a*", TypeName(1.5), IIf(1 > 2, "si", "no")
End Sub
"##,
        "T",
    );
    assert_eq!(out[0], "CIAO\t 10 \t 6 ");
    assert_eq!(out[1], "3.14 1,234,567.9");
    assert_eq!(out[2], "a/b/c x,y,z");
    assert_eq!(out[3], "bcd\tx|");
    assert_eq!(out[4], "0.3\t 3 \t 1 \t 1024 ");
    assert_eq!(out[5], "True\tDouble\tno");
}

#[test]
fn errori_on_error() {
    let out = run(
        r#"
Sub E()
    Dim x As Double
    On Error Resume Next
    x = 1 / 0
    Debug.Print Err.Number
    Err.Clear
    On Error GoTo Gestore
    Err.Raise 1000, , "mio errore"
    Debug.Print "non qui"
    Exit Sub
Gestore:
    Debug.Print "preso " & Err.Number & " " & Err.Description
    Resume Fine
Fine:
    Debug.Print "fine"
End Sub
"#,
        "E",
    );
    assert_eq!(out, vec![" 11 ", "preso 1000 mio errore", "fine"]);
}

#[test]
fn errore_non_gestito_con_riga() {
    let (mut v, _) = vm();
    v.load_module("M", "Sub X()\n  Dim a(2)\n  a(5) = 1\nEnd Sub\n").unwrap();
    let e = v.run_macro("X").unwrap_err();
    assert_eq!(e.num, 9);
    assert_eq!(e.loc.as_ref().unwrap().2, 3);
}

#[test]
fn collezioni_tipi_with() {
    let out = run(
        r#"
Type Punto
    X As Double
    Y As Double
End Type
Sub C()
    Dim c As New Collection
    c.Add "uno", "a"
    c.Add "due"
    Dim it As Variant
    For Each it In c
        Debug.Print it
    Next
    Debug.Print c("a"), c.Count
    Dim p As Punto
    p.X = 3: p.Y = 4
    With p
        Debug.Print Sqr(.X ^ 2 + .Y ^ 2)
    End With
    Dim d As Object
    Set d = CreateObject("Scripting.Dictionary")
    d("k") = 5
    Debug.Print d.Exists("k"), d("k")
End Sub
"#,
        "C",
    );
    assert_eq!(out, vec!["uno", "due", "uno\t 2 ", " 5 ", "True\t 5 "]);
}

#[test]
fn elenco_macro_e_istruzioni() {
    let (mut v, out) = vm();
    let m = v.load_module("Disegni", "Public Sub Uno()\nEnd Sub\nPrivate Sub Nascosta()\nEnd Sub\nFunction F(x)\nEnd Function\nSub Due(Optional a = 1)\nEnd Sub\n").unwrap();
    assert_eq!(m, vec!["Disegni.Uno", "Disegni.Due"]);
    v.exec_stmts("x = 2 + 3\n? x * 2").unwrap();
    assert_eq!(out.borrow().last().unwrap(), " 10 ");
    assert!(v.load_module("Rotto", "Sub A()\n If x Then\nEnd Sub\n").is_err());
}

#[test]
fn decompressione_ovba() {
    // esempio della specifica MS-OVBA 3.2.2
    let comp: Vec<u8> = vec![0x01, 0x2F, 0xB0, 0x00, 0x23, 0x61, 0x61, 0x61, 0x62, 0x63, 0x64, 0x65, 0x82, 0x66, 0x00, 0x70, 0x61, 0x67, 0x68, 0x69, 0x6A, 0x01, 0x38, 0x08, 0x61, 0x6B, 0x6C, 0x00, 0x30, 0x6D, 0x6E, 0x6F, 0x70, 0x06, 0x71, 0x02, 0x70, 0x04, 0x10, 0x72, 0x73, 0x74, 0x75, 0x76, 0x10, 0x77, 0x78, 0x79, 0x7A, 0x00, 0x3C];
    let d = crate::dvb::decompress(&comp).unwrap();
    assert_eq!(String::from_utf8(d).unwrap(), "#aaabcdefaaaaghijaaaaaklaaamnopqaaaaaaaaaaaarstuvwxyzaaa");
}
