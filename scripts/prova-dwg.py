#!/usr/bin/env python3
"""Prova di apertura e salvataggio di DWG veri: per ogni DWG della cartella indicata
  DWG -> DXF (LibreDWG) -> GB-CAD legge (dxfstat) -> GB-CAD riscrive DXF 2000
  -> DWG 2000 (LibreDWG) -> DXF -> GB-CAD rilegge
e confronta: oggetti per tipo, blocchi, layer, estensioni. Stampa una tabella e le differenze.

  python3 scripts/prova-dwg.py CARTELLA_DWG [CARTELLA_LAVORO]

Usa gbcad (con LibreDWG integrata) in target/release o target/debug, oppure GBCAD_EXE.
"""
import json, os, subprocess, sys, tempfile, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
src = pathlib.Path(sys.argv[1])
work = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp(prefix="prova-dwg-"))
work.mkdir(parents=True, exist_ok=True)
exe = os.environ.get("GBCAD_EXE") or next(
    (str(p) for p in [ROOT / "target/release/gbcad", ROOT / "target/debug/gbcad"] if p.is_file()), None)
stat = os.environ.get("DXFSTAT") or str(ROOT / "target/debug/examples/dxfstat")


def conv(op, a, b):
    try:
        r = subprocess.run([exe, op, str(a), str(b)], capture_output=True, timeout=120)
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
    e = conv("--dxf2dwg", w, dwg2) or conv("--dwg2dxf", dwg2, d2)
    if e:
        r["salvataggio"] = e
        results.append(r)
        continue
    b = st(d2)
    r["riletto"] = b
    r["diff"] = diff(a, b) if "errore" not in b else [b["errore"]]
    results.append(r)

(work / "risultati.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
ok = 0
for r in results:
    if "apertura" in r:
        print(f"APERTURA  {r['file']}: {r['apertura']}")
    elif "errore" in r.get("letto", {}):
        print(f"LETTURA   {r['file']}: {r['letto']['errore']}")
    elif "salvataggio" in r:
        print(f"SALVA     {r['file']}: {r['salvataggio']}")
    elif r["diff"]:
        print(f"DIFF      {r['file']}: " + "; ".join(r["diff"][:6]))
    else:
        ok += 1
    sk = r.get("letto", {}).get("saltati")
    if sk:
        print(f"  saltati {r['file']}: {sk}")
print(f"\n{ok}/{len(results)} senza differenze. Dettagli in {work / 'risultati.json'}")
