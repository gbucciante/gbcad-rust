//! Prove delle macro VBA: modello a oggetti, input dell'utente, comandi.

use super::*;

fn eng() -> Engine {
    let mut e = Engine::new();
    e.st.modes.osnap = false;
    e.st.modes.polar = false;
    e
}

fn load(e: &mut Engine, src: &str) {
    e.vba_load_bytes("Prova.bas", src.as_bytes());
}

#[test]
fn vba_modelspace_proprieta_e_livelli() {
    let mut e = eng();
    load(
        &mut e,
        r#"Attribute VB_Name = "Disegno"
Option Explicit

Public Sub Disegna()
    Dim p1(0 To 2) As Double, p2(0 To 2) As Double
    p2(0) = 100: p2(1) = 50
    Dim lin As AcadLine
    Set lin = ThisDrawing.ModelSpace.AddLine(p1, p2)
    Dim lay As AcadLayer
    Set lay = ThisDrawing.Layers.Add("ASSI")
    lay.Color = acRed
    lin.Layer = "ASSI"
    lin.Color = acBlue
    Dim c As AcadCircle
    Set c = ThisDrawing.ModelSpace.AddCircle(p2, 10)
    c.Radius = c.Radius * 2
    Debug.Print Format(lin.Length, "0.000"); " "; lin.ObjectName; " "; c.Radius
    Dim pts(0 To 7) As Double
    pts(2) = 10: pts(4) = 10: pts(5) = 10: pts(7) = 10
    Dim pl As AcadLWPolyline
    Set pl = ThisDrawing.ModelSpace.AddLightWeightPolyline(pts)
    pl.Closed = True
    Debug.Print "area"; pl.Area; ThisDrawing.ModelSpace.Count
    Dim o As AcadEntity, n As Integer
    For Each o In ThisDrawing.ModelSpace
        If TypeOf o Is AcadCircle Then n = n + 1
    Next
    Debug.Print "cerchi"; n
End Sub
"#,
    );
    assert_eq!(e.vba_macros(), vec!["Disegno.Disegna".to_string()]);
    e.submit("-VBARUN");
    e.submit("Disegna");
    assert!(e.is_idle(), "{:?}", e.st.log);
    assert_eq!(e.st.doc.model.len(), 3, "{:?}", e.st.log);
    let l = &e.st.doc.model[0];
    assert_eq!(l.props.layer, "ASSI");
    assert_eq!(l.props.color, Color::Aci(5));
    assert_eq!(e.st.doc.layer("ASSI").unwrap().color, Color::Aci(1));
    match e.st.doc.model[1].geom {
        Geom::Circle { r, .. } => assert!((r - 20.0).abs() < 1e-9),
        _ => panic!(),
    }
    assert!(e.vba_log.contains(&"111.803 AcDbLine  20 ".to_string()), "{:?}", e.vba_log);
    assert!(e.vba_log.contains(&"area 100  3 ".to_string()), "{:?}", e.vba_log);
    assert!(e.vba_log.contains(&"cerchi 1 ".to_string()), "{:?}", e.vba_log);
    // tutta la macro si annulla in un colpo
    e.submit("U");
    assert_eq!(e.st.doc.model.len(), 0);
}

#[test]
fn vba_getpoint_aspetta_il_clic_e_sendcommand() {
    let mut e = eng();
    load(
        &mut e,
        r#"
Sub Punti()
    Dim a As Variant, b As Variant
    a = ThisDrawing.Utility.GetPoint(, "Primo punto: ")
    b = ThisDrawing.Utility.GetPoint(a, "Secondo punto: ")
    ThisDrawing.ModelSpace.AddLine a, b
    ThisDrawing.SendCommand "_CIRCLE 0,0 5 "
    Dim r As Double
    r = ThisDrawing.Utility.GetDistance(, "Raggio: ")
    ThisDrawing.ModelSpace.AddCircle b, r
End Sub
"#,
    );
    e.vba_run("Punti");
    assert_eq!(e.st.prompt.text, "Primo punto:");
    e.click(p2(1.0, 2.0), None);
    assert_eq!(e.st.prompt.text, "Secondo punto:");
    e.submit("@10,0");
    assert_eq!(e.st.prompt.text, "Raggio:");
    e.submit("3");
    assert!(e.is_idle(), "{:?}", e.st.log);
    assert_eq!(e.st.doc.model.len(), 3, "{:?}", e.st.log);
    match e.st.doc.model[0].geom {
        Geom::Line { a, b } => {
            assert!(a.approx_eq(p2(1.0, 2.0), 1e-9));
            assert!(b.approx_eq(p2(11.0, 2.0), 1e-9));
        }
        _ => panic!(),
    }
    assert!(matches!(e.st.doc.model[1].geom, Geom::Circle { r, .. } if (r - 5.0).abs() < 1e-9));
    assert!(matches!(e.st.doc.model[2].geom, Geom::Circle { r, .. } if (r - 3.0).abs() < 1e-9));
}

#[test]
fn vba_esc_interrompe_e_errori_mostrati() {
    let mut e = eng();
    load(
        &mut e,
        r#"
Sub Chiede()
    Dim p As Variant
    p = ThisDrawing.Utility.GetPoint(, "Punto: ")
    Debug.Print "non arriva"
End Sub
Sub Sbaglia()
    Dim x As Integer
    x = 40000
End Sub
Sub Gestisce()
    On Error Resume Next
    Dim p As Variant
    p = ThisDrawing.Utility.GetPoint(, "Punto: ")
    If Err.Number <> 0 Then Debug.Print "annullato"
End Sub
"#,
    );
    e.vba_run("Chiede");
    assert!(!e.is_idle());
    e.cancel();
    assert!(e.is_idle());
    assert!(!e.vba_busy());
    assert!(!e.vba_log.iter().any(|l| l.contains("non arriva")));
    e.vba_run("Sbaglia");
    assert!(e.st.alert.as_deref().unwrap_or("").contains("Overflow"), "{:?}", e.st.alert);
    assert!(e.st.alert.as_deref().unwrap_or("").contains("riga 9"), "{:?}", e.st.alert);
    e.st.alert = None;
    e.vba_run("Gestisce");
    e.cancel();
    assert!(e.vba_log.contains(&"annullato".to_string()), "{:?} {:?}", e.vba_log, e.st.log);
}

#[test]
fn vba_selezioni_msgbox_e_vbastmt() {
    let mut e = eng();
    load(
        &mut e,
        r#"
Sub Pulisci()
    Dim ss As AcadSelectionSet
    On Error Resume Next
    ThisDrawing.SelectionSets("TMP").Delete
    On Error GoTo 0
    Set ss = ThisDrawing.SelectionSets.Add("TMP")
    Dim ft(0) As Integer, fd(0) As Variant
    ft(0) = 0: fd(0) = "CIRCLE"
    ss.Select acSelectionSetAll, , , ft, fd
    If MsgBox("Cancello " & ss.Count & " cerchi?", vbYesNo + vbQuestion) = vbYes Then
        ss.Erase
    End If
    ss.Delete
End Sub
"#,
    );
    e.submit("VBASTMT");
    e.submit("Dim c(2) As Double: ThisDrawing.ModelSpace.AddCircle c, 1: ThisDrawing.ModelSpace.AddCircle c, 2: ThisDrawing.ModelSpace.AddLine c, c");
    assert_eq!(e.st.doc.model.len(), 3, "{:?}", e.st.log);
    e.vba_run("Pulisci");
    let mb = e.st.msgbox.clone().expect("MsgBox aperto");
    assert_eq!(mb.text, "Cancello 2 cerchi?");
    assert_eq!(mb.choices[0].1, "Sì");
    e.submit("S");
    assert!(e.st.msgbox.is_none());
    assert!(e.is_idle());
    assert_eq!(e.st.doc.model.len(), 1, "{:?}", e.st.log);
}

#[test]
fn vba_progetti_carica_scarica() {
    let mut e = eng();
    e.vba_new_project();
    assert_eq!(e.vba_projects.len(), 1);
    assert_eq!(e.vba_macros(), vec!["Modulo1.Macro1".to_string()]);
    // modifica nell'editor: si ricarica prima di eseguire
    e.vba_projects[0].modules[0].text = "Sub Macro2()\n Debug.Print \"due\"\nEnd Sub\n".into();
    e.vba_run("Macro2");
    assert_eq!(e.vba_log.last().map(|s| s.as_str()), Some("due"));
    e.submit("VBAUNLOAD");
    e.submit("Progetto1");
    assert!(e.vba_projects.is_empty());
    assert!(e.vba_macros().is_empty());
}

#[test]
fn vba_demo_della_documentazione() {
    let mut e = eng();
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/demo.bas")).unwrap();
    load(&mut e, &src);
    assert_eq!(e.vba_macros(), vec!["Demo.Griglia".to_string(), "Demo.ContaOggetti".to_string()]);
    e.vba_run("Griglia");
    e.submit("3");
    assert!(e.st.msgbox.is_some(), "{:?} {:?}", e.st.alert, e.vba_log);
    e.submit("");
    assert!(e.st.msgbox.is_none());
    assert_eq!(e.st.doc.model.len(), 9);
    e.vba_run("ContaOggetti");
    assert!(e.st.log.iter().any(|l| l.contains("Linee: 0, cerchi: 9")), "{:?}", e.st.log);
}
