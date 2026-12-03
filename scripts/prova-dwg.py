#!/usr/bin/env python3
"""Prova di apertura e salvataggio di DWG veri: per ogni DWG della cartella indicata
  DWG -> DXF (LibreDWG) -> GB-CAD legge (dxfstat) -> GB-CAD riscrive DXF 2000
  -> DWG della versione scelta (LibreDWG) -> DXF -> GB-CAD rilegge
e confronta: oggetti per tipo, blocchi, layer, estensioni. Stampa una tabella e le differenze.

  python3 scripts/prova-dwg.py CARTELLA_DWG [CARTELLA_LAVORO]

Usa gbcad (con LibreDWG integrata) in target/release o target/debug, oppure GBCAD_EXE.
DWG_VERSIONI=2000,2004,2007,2010,2013,2018 sceglie le versioni da scrivere (predefinita: tutte).
DWG_LETTORE=programma aggiunge una lettura indipendente da LibreDWG: chiamato con un DWG deve stampare
una riga JSON {"modello":{TIPO:n},"carta":{...},"nomi_layer":[...]} (scripts/dwgstat-libdxfrw.cpp,
con la libdxfrw di LibreCAD). Apre il DWG originale e quello salvato da GB-CAD e li confronta.
"""
import json, os, subprocess, sys, tempfile, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
src = pathlib.Path(sys.argv[1])
work = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp(prefix="prova-dwg-"))
work.mkdir(parents=True, exist_ok=True)
exe = os.environ.get("GBCAD_EXE") or next(
    (str(p) for p in [ROOT / "target/release/gbcad", ROOT / "target/debug/gbcad"] if p.is_file()), None)
stat = os.environ.get("DXFSTAT") or str(ROOT / "target/debug/examples/dxfstat")
versions = [v.strip() for v in os.environ.get("DWG_VERSIONI", "2000,2004,2007,2010,2013,2018").split(",") if v.strip()]
reader = os.environ.get("DWG_LETTORE")


def conv(op, a, b, *extra):
    try:
        r = subprocess.run([exe, op, str(a), str(b), *extra], capture_output=True, timeout=180)
    except subprocess.TimeoutExpired:
        return "tempo scaduto"
    if r.returncode != 0 or not pathlib.Path(b).is_file():
        tail = r.stderr.decode("utf8", "replace").strip().splitlines()[-1:] or [f"codice {r.returncode}"]
        return tail[0][:120]
    return None


def st(dxf, out=None):
    args = [stat, str(dxf)] + ([str(out)] if out else [])
    try:
        r = subprocess.run(args, capture_output=True, timeout=120)
    except subprocess.TimeoutExpired:
        return {"errore": "tempo scaduto"}
    if r.returncode != 0:
        return {"errore": "crash: " + r.stderr.decode("utf8", "replace").strip()[-200:]}
    try:
        return json.loads(r.stdout.decode("utf8", "replace").strip().splitlines()[-1])
    except Exception as e:
        return {"errore": f"json: {e}"}


def diff(a, b):
    out = []
    for k in ("modello", "carta", "in_blocchi"):
        ka, kb = a.get(k, {}), b.get(k, {})
        for t in sorted(set(ka) | set(kb)):
            if ka.get(t, 0) != kb.get(t, 0):
                out.append(f"{k}.{t}: {ka.get(t, 0)} -> {kb.get(t, 0)}")
    # i layer dei riferimenti esterni (NOME|LAYER) non si salvano: tornano col riferimento
    la = sorted(set(n for n in a.get("nomi_layer", []) if "|" not in n))
    lb = sorted(set(n for n in b.get("nomi_layer", []) if "|" not in n))
    if la != lb:
        out.append(f"layer: {sorted(set(la) - set(lb))} -> {sorted(set(lb) - set(la))}")
    for k in ("blocchi", "layout", "stili_testo", "tipi_linea"):
        if a.get(k) != b.get(k):
            out.append(f"{k}: {a.get(k)} -> {b.get(k)}")
    ea, eb = a.get("est") or [0] * 4, b.get("est") or [0] * 4
    size = max(abs(ea[2] - ea[0]), abs(ea[3] - ea[1]), 1.0)
    if any(abs(x - y) > size * 1e-6 for x, y in zip(ea, eb)):
        out.append(f"estensioni: {ea} -> {eb}")
    return out


MAGIC = {"2000": b"AC1015", "2004": b"AC1018", "2007": b"AC1021", "2010": b"AC1024", "2013": b"AC1027", "2018": b"AC1032"}
# tipi che il lettore indipendente (libdxfrw) conosce: gli altri non si contano
KNOWN = {"LINE", "CIRCLE", "ARC", "ELLIPSE", "POINT", "LWPOLYLINE", "POLYLINE", "SPLINE", "TEXT", "MTEXT", "INSERT", "SOLID", "3DFACE", "HATCH", "DIMENSION", "LEADER", "RAY", "XLINE", "TRACE", "IMAGE", "VIEWPORT"}


def read_other(dwg, _dxf=None):
    """Il DWG aperto da un lettore diverso da LibreDWG: il riassunto JSON (come dxfstat) o l'errore."""
    try:
        r = subprocess.run([reader, str(dwg)], capture_output=True, timeout=120)
    except subprocess.TimeoutExpired:
        return {"errore": "tempo scaduto"}
    if r.returncode < 0:
        return {"errore": f"il lettore si è interrotto (segnale {-r.returncode})"}
    try:
        return json.loads(r.stdout.decode("utf8", "replace").strip().splitlines()[-1])
    except Exception:
        return {"errore": (r.stdout + r.stderr).decode("utf8", "replace").strip()[-160:] or f"codice {r.returncode}"}


def independent(dwg, dxf, ref, ctrl):
    """Confronto del DWG salvato, aperto con libdxfrw, con quello che GB-CAD aveva in memoria (ref).
    Un tipo conta solo fin dove libdxfrw lo legge anche nel DWG originale (ctrl)."""
    b = read_other(dwg, dxf)
    if "errore" in b:
        return b
    out = []
    for k in ("modello", "carta"):
        ka, kb, kc = ref.get(k, {}), b.get(k, {}), (ctrl or {}).get(k)
        for t in sorted(set(ka) & KNOWN):
            want = ka.get(t, 0) if kc is None else min(ka.get(t, 0), kc.get(t, 0))
            if kb.get(t, 0) < want:
                out.append(f"{k}.{t}: {want} -> {kb.get(t, 0)}")
    la = set(n for n in ref.get("nomi_layer", []) if "|" not in n)
    if ctrl:
        la &= set(ctrl.get("nomi_layer", []))
    lost = sorted(la - set(b.get("nomi_layer", [])))
    if lost:
        out.append(f"layer persi: {lost[:5]}")
    return {"diff": out, "oggetti": sum(b.get("modello", {}).values()) + sum(b.get("carta", {}).values())}


files = sorted(p for p in src.rglob("*") if p.suffix.lower() == ".dwg")
results = []
for f in files:
    rel = f.relative_to(src)
    tag = str(rel).replace("/", "_").replace(" ", "_")[:-4]
    d1, w, dwg2, d2 = (work / f"{tag}.1.dxf", work / f"{tag}.w.dxf", work / f"{tag}.2.dwg", work / f"{tag}.2.dxf")
    r = {"file": str(rel)}
    e = conv("--dwg2dxf", f, d1)
    if e:
        r["apertura"] = e
        results.append(r)
        continue
    a = st(d1, w)
    r["letto"] = a
    if "errore" in a:
        results.append(r)
        continue
    r["versioni"] = {}
    ctrl = None
    if reader:
        c = read_other(f, work / f"{tag}.orig.rw.dxf")
        r["lettore_originale"] = c.get("errore", "ok")
        ctrl = None if "errore" in c else c
    for v in versions:
        dwg2, d2, d3 = work / f"{tag}.{v}.dwg", work / f"{tag}.{v}.dxf", work / f"{tag}.{v}.rw.dxf"
        rv = {}
        e = conv("--dxf2dwg", w, dwg2, v)
        if not e and dwg2.read_bytes()[:6] != MAGIC[v]:
            e = f"intestazione {dwg2.read_bytes()[:6]!r}, attesa {MAGIC[v]!r}"
        e = e or conv("--dwg2dxf", dwg2, d2)
        if e:
            rv["salvataggio"] = e
        else:
            b = st(d2)
            rv["diff"] = diff(a, b) if "errore" not in b else [b["errore"]]
            if reader:
                rv["lettore"] = independent(dwg2, d3, a, ctrl)
        r["versioni"][v] = rv
    results.append(r)

(work / "risultati.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
tot = {v: [0, 0, 0, 0] for v in versions}  # salvati e riletti uguali, errori di scrittura, differenze, lettore indipendente ok
for r in results:
    if "apertura" in r:
        print(f"APERTURA  {r['file']}: {r['apertura']}")
        continue
    if "errore" in r.get("letto", {}):
        print(f"LETTURA   {r['file']}: {r['letto']['errore']}")
        continue
    for v, rv in r["versioni"].items():
        if "salvataggio" in rv:
            tot[v][1] += 1
            print(f"SALVA {v} {r['file']}: {rv['salvataggio']}")
            continue
        if rv["diff"]:
            tot[v][2] += 1
            print(f"DIFF  {v} {r['file']}: " + "; ".join(rv["diff"][:6]))
        else:
            tot[v][0] += 1
        li = rv.get("lettore")
        if li is not None:
            if "errore" in li:
                print(f"LETTORE {v} {r['file']}: {li['errore']}")
            elif li["diff"]:
                print(f"LETTORE {v} {r['file']}: " + "; ".join(li["diff"][:4]))
            else:
                tot[v][3] += 1
n_read = sum(1 for r in results if "versioni" in r)
print(f"\n{len(results)} DWG, {n_read} aperti da GB-CAD. Per versione salvata:")
for v, (ok, bad, dif, ind) in tot.items():
    extra = f", il lettore indipendente li apre senza perdite: {ind}" if reader else ""
    print(f"  DWG {v}: {ok} riletti identici, {dif} con differenze, {bad} non salvati{extra}")
print(f"Dettagli in {work / 'risultati.json'}")
