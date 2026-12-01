Attribute VB_Name = "Demo"
' Macro VBA di esempio per GB-CAD: VBALOAD docs/demo.bas, poi VBARUN (Alt+F8).
Option Explicit

Public Sub Griglia()
    Dim n As Integer, i As Integer, j As Integer
    Dim passo As Double
    Dim c As AcadCircle
    n = ThisDrawing.Utility.GetInteger(vbCrLf & "Numero di cerchi per lato <5>: ")
    If n <= 0 Then n = 5
    passo = 10
    For i = 0 To n - 1
        For j = 0 To n - 1
            Dim centro(0 To 2) As Double
            centro(0) = i * passo: centro(1) = j * passo: centro(2) = 0
            Set c = ThisDrawing.ModelSpace.AddCircle(centro, passo / 3)
            c.Color = (i + j) Mod 7 + 1
        Next j
    Next i
    ThisDrawing.Application.ZoomExtents
    MsgBox n * n & " cerchi disegnati.", vbInformation, "GB-CAD"
End Sub

Public Sub ContaOggetti()
    Dim e As AcadEntity, linee As Long, cerchi As Long
    For Each e In ThisDrawing.ModelSpace
        If TypeOf e Is AcadLine Then linee = linee + 1
        If TypeOf e Is AcadCircle Then cerchi = cerchi + 1
    Next
    ThisDrawing.Utility.Prompt vbCrLf & "Linee: " & linee & ", cerchi: " & cerchi & vbCrLf
End Sub
