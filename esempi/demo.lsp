;;; demo.lsp - esempio di programma AutoLISP per GB-CAD
;;; Comandi: FORATURA (fila di fori su un piatto), ETICHETTE (numera i cerchi)

(defun c:FORATURA (/ p0 n passo r i)
  (setq p0 (getpoint "\nPunto iniziale della fila: "))
  (initget 7)
  (setq n (getint "\nNumero di fori: "))
  (initget 7)
  (setq passo (getdist p0 "\nPasso: "))
  (setq r (/ passo 6.0) i 0)
  (repeat n
    (entmake (list '(0 . "CIRCLE") (cons 10 (polar p0 0 (* i passo))) (cons 40 r) '(8 . "FORI") '(62 . 1)))
    (setq i (1+ i)))
  (princ (strcat "\n" (itoa n) " fori creati."))
  (princ))

(defun c:ETICHETTE (/ ss i e c)
  (if (setq ss (ssget "X" '((0 . "CIRCLE"))))
    (progn
      (setq i 0)
      (repeat (sslength ss)
        (setq e (entget (ssname ss i)) c (cdr (assoc 10 e)))
        (entmake (list '(0 . "TEXT") (cons 10 (polar c (/ pi 2) (* 1.6 (cdr (assoc 40 e)))))
                       '(40 . 4.0) (cons 1 (itoa (1+ i))) '(72 . 1) (cons 11 (polar c (/ pi 2) (* 1.6 (cdr (assoc 40 e))))) '(8 . "TESTI")))
        (setq i (1+ i)))
      (princ (strcat "\nEtichettati " (itoa i) " cerchi.")))
    (princ "\nNessun cerchio nel disegno."))
  (princ))

(princ "\ndemo.lsp caricato: FORATURA, ETICHETTE")
(princ)
