use super::*;

fn run(src: &str) -> String {
    let mut it = Interp::new(Box::new(NullHost::default()));
    match it.eval_str(src) {
        Ok(v) => show(&v, true),
        Err(e) => format!("ERR {}", e.msg),
    }
}

#[test]
fn arithmetic_and_printing() {
    assert_eq!(run("(+ 1 2 3)"), "6");
    assert_eq!(run("(/ 7 2)"), "3");
    assert_eq!(run("(/ 7 2.0)"), "3.5");
    assert_eq!(run("(* 2 1.5)"), "3.0");
    assert_eq!(run("(- 5)"), "-5");
    assert_eq!(run("(sqrt 2)"), "1.41421");
    assert_eq!(run("(rtos 3.14159 2 2)"), "\"3.14\"");
    assert_eq!(run("(angtos (/ pi 4) 0 0)"), "\"45\"");
    assert_eq!(run("(/ 1 0)"), "ERR divisione per zero");
    assert_eq!(run("(rem 7 3)"), "1");
    assert_eq!(run("(fix 3.9)"), "3");
    assert_eq!(run("(atof \"2.5mm\")"), "2.5");
}

#[test]
fn lists_and_strings() {
    assert_eq!(run("(cons 1 2)"), "(1 . 2)");
    assert_eq!(run("(append '(1 2) '(3) nil '(4))"), "(1 2 3 4)");
    assert_eq!(
        run("(cdr (assoc 8 '((0 . \"LINE\") (8 . \"MURI\"))))"),
        "\"MURI\""
    );
    assert_eq!(run("(mapcar '+ '(1 2 3) '(10 20 30))"), "(11 22 33)");
    assert_eq!(
        run("(mapcar (function (lambda (x) (* x x))) '(1 2 3))"),
        "(1 4 9)"
    );
    assert_eq!(run("(vl-sort '(3 1 2 3) '<)"), "(1 2 3)");
    assert_eq!(run("(subst 9 2 '(1 2 3))"), "(1 9 3)");
    assert_eq!(run("(strcat \"a\" \"b\")"), "\"ab\"");
    assert_eq!(run("(substr \"GB-CAD\" 4)"), "\"CAD\"");
    assert_eq!(run("(strcase \"Muro\")"), "\"MURO\"");
    assert_eq!(run("(wcmatch \"MURI-EST\" \"MUR*,FIN*\")"), "T");
    assert_eq!(run("(wcmatch \"A12\" \"@##\")"), "T");
    assert_eq!(run("(vl-string-search \"CAD\" \"GB-CAD\")"), "3");
    assert_eq!(run("(nth 1 '(a b c))"), "B");
    assert_eq!(run("(last '(1 2 3))"), "3");
    assert_eq!(run("(member 2 '(1 2 3))"), "(2 3)");
    assert_eq!(
        run("'(a 'b)"),
        "(A (QUOTE B))"
            .replace("(QUOTE B)", "'B")
            .as_str()
            .to_string()
    );
}

#[test]
fn defun_dynamic_scope_and_errors() {
    let src = "(setq x 1)
               (defun f (a / x) (setq x (* a 10)) (g))
               (defun g () x)
               (list (f 4) x)";
    assert_eq!(run(src), "(40 1)");
    let src = "(defun fact (n) (if (<= n 1) 1 (* n (fact (1- n))))) (fact 10)";
    assert_eq!(run(src), "3628800");
    let src = "(setq r 0) (foreach i '(1 2 3) (setq r (+ r i))) (repeat 2 (setq r (1+ r))) r";
    assert_eq!(run(src), "8");
    let src = "(setq e (vl-catch-all-apply '/ '(1 0))) (vl-catch-all-error-message e)";
    assert_eq!(run(src), "\"divisione per zero\"");
    assert_eq!(run("(pippo 1)"), "ERR funzione non definita: PIPPO");
    assert_eq!(run("(cond ((= 1 2) 'a) ((= 1 1) 'b))"), "B");
    let mut it = Interp::new(Box::new(NullHost::default()));
    it.eval_str("(defun c:Ciao () (princ \"ciao\") (princ))")
        .unwrap();
    assert_eq!(it.commands, vec!["CIAO".to_string()]);
}

#[test]
fn polar_inters_distance() {
    assert_eq!(run("(polar '(0 0) 0 10)"), "(10.0 0.0)");
    assert_eq!(run("(distance '(0 0) '(3 4))"), "5.0");
    assert_eq!(
        run("(inters '(0 0) '(10 10) '(0 10) '(10 0))"),
        "(5.0 5.0 0.0)"
    );
    assert_eq!(run("(angle '(0 0) '(0 5))"), "1.5708");
}
