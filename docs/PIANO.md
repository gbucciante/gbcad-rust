# GB-CAD in Rust — analisi, piano a fasi, cosa integrare

## 1. Che cosa è GB-CAD oggi (v93, JavaScript)

GB-CAD è un unico file HTML (5,6 MB) che contiene:

| parte | dimensione | contenuto |
|---|---|---|
| script `core` | 4 578 righe, ~300 KB | geometria, polilinee con bulge, snap, intersezioni, TAGLIA/ESTENDI/OFFSET/RACCORDO, tratteggi, quote e stili di quota, blocchi (anche dinamici) e attributi, tabelle, nuvole, maschere, lettura DXF (R10…2018+), scrittura DXF R12 e R2000, SVG, PDF, strumenti civili (stazionamenti, superfici TIN, curve di livello, volumi, profili), traiettorie dei veicoli |
| script `ui` | 9 729 righe, ~790 KB | interfaccia, oltre 300 comandi con alias italiani e inglesi, nastro e barre personalizzabili, gestori (livelli, stili di quota, blocchi, gruppi, xrif), layout e finestre, UCS, vincoli geometrici, stampa CTB/STB |
| script `lisp` | ~35 KB | interprete AutoLISP (sottoinsieme esteso) |
| `dwgwasm` | 3,2 MB | LibreDWG 0.13.3 compilato in WebAssembly (GPL-3.0) |
| `pdfjs` | 1,4 MB | pdf.js per inserire PDF come sottofondo |
| `polyclip` | 29 KB | polygon-clipping (MIT) per UNI/SOT/INTERS/XOR |

Lavorazione: ogni versione è `stage(N) + patchN.py → stage(N+1)`; 37 suite Playwright (~1 200 controlli).
Il manuale (32 capitoli) descrive: comandi, polilinee, tratteggi, riempimenti, ordine di visualizzazione,
booleane, immagini, spazio modello/carta, blocchi, PDF, AutoLISP, UCS, scale, stili, vincoli, quote,
livelli, selezione e proprietà, mouse e tastiera, configurazione, stampa ed esportazione.

## 2. Architettura Rust

```
gbcad-core   geometria, entità, documento, snap, grip, modifiche, quote, tratteggi, booleane   (→ geo)
gbcad-dxf    DXF in lettura e scrittura (R12 e 2000)                                       (→ core)
gbcad-lisp   interprete AutoLISP, senza dipendenze dal disegno                             (nessuna)
gbcad-cmd    motore della riga di comando, comandi, ospite del LISP                        (→ core, lisp)
gbcad-plot   stampa in PDF e SVG                                                           (→ core)
gbcad-app    interfaccia egui/eframe                                                       (→ tutto)
```

Scelte:
- **Il motore dei comandi è separato dall'interfaccia.** Riceve clic, testo, Invio ed Esc e restituisce
  prompt, parole chiave cliccabili e anteprime. Ogni comando si prova senza finestra.
- **Le geometrie sono un `enum`** (LINE, CIRCLE, ARC, LWPOLYLINE con bulge, ELLIPSE, SPLINE, POINT, TEXT,
  MTEXT, INSERT, SOLID, DIMENSION, HATCH, REGION, VIEWPORT) con una trasformazione affine unica.
- **Il LISP gira su un thread suo** e parla col disegno solo con richieste di dati semplici (`Req`):
  ENTGET, COMMAND, SSGET… hanno risposta subito; GETPOINT, GETINT… mettono in attesa un comando "lisp"
  e la risposta parte al clic o all'Invio. Così il disegno resta reattivo e Esc interrompe.
- **Annulla a istantanee**; un programma LISP intero si annulla con un solo ANNULLA.

## 3. Fatto

**Fase 1 — base.** Riga di comando con prompt italiani e opzioni cliccabili, coordinate `@`, distanza
diretta, override di snap, F3/F7/F8/F9/F10, selezione a finestra e interseca, grip, livelli, Modello/Layout,
~60 comandi di disegno e modifica, lettura DXF di tutte le versioni, scrittura R12.

**Fase 2 — file e annotazione.** Scrittura DXF 2000 (handle, tabelle, BLOCK_RECORD, LAYOUT, colori veri,
spessori; verificata con `ezdxf audit`: 0 errori); DWG tramite ODA File Converter o `dwg2dxf` esterni;
TRATTEGGIO con punto interno (isole comprese) e 19 motivi `.pat`; editor TESTOM; STILE e DIMSTILE;
quote angolari, di raggio e di diametro; STIRA, UNISCI, EDITPL, ORDINE DI VISUALIZZAZIONE, EDITTESTO.

**Barra multifunzione** con le schede Inizio, Inserisci, Annota, Parametrico, Vista, Gestisci, Output, Rilievo, pannelli col
titolo in basso, icone vettoriali disegnate da zero, barra di accesso rapido, tema scuro.

**Fase 3 — carta e stampa.** STAMPA in PDF vettoriale e SVG (layout o estensioni, formati A4–A0, scala o
adatta, monocromatico, spessori), esportazione diretta; MSPAZIO/PSPAZIO con doppio clic dentro e fuori
dalla finestra, zoom e pan dentro la finestra, scala standard 1:N dalla tavolozza Proprietà.

**Fase 4 — programmabilità.**
- AutoLISP: liste, simboli, `defun`/`lambda` con scope dinamico come AutoLISP, `setq`, `cond`, `while`,
  `repeat`, `foreach`, `mapcar`, `apply`, `vl-sort`, `vl-catch-all-apply`, `*error*` locale, stringhe,
  `wcmatch`, `rtos`/`angtos`/`distof`, `polar`/`inters`/`distance`; e per il disegno `command` (anche con
  `pause`), `entget`/`entmod`/`entmake`/`entdel`/`entnext`/`entlast`/`handent`, `ssget` con modi
  (X, W, C, L, P, I) e filtri, `ssadd`/`ssname`/`sslength`, `getpoint`/`getdist`/`getangle`/`getint`/
  `getreal`/`getstring`/`getkword` con `initget`, `entsel`, `getvar`/`setvar` (~50 variabili),
  `tblsearch`/`tblnext`, `alert`, `load`. Comandi APPLOAD e VLIDE (console), trascinamento dei `.lsp`.
- REGIONE da oggetti chiusi o da linee e archi che si chiudono; UNIONE, SOTTRAI, INTERSEZIONE con fori.
- UCS: origine, asse X, Z, Oggetto, Precedente, Globale; coordinate digitate, orto, polare, snap e griglia
  seguono l'UCS; icona UCS ruotata con il quadratino del WCS; coordinate della barra di stato nell'UCS.

**Fase 4 (completamento) e fase 5.**
- Punti con quota Z: `x,y,z` digitato, ELEV, IMPORTAPUNTI da file di testo/CSV (`N X Y Z descrizione`
  o `X Y Z`, separatori spazio, virgola, punto e virgola, tabulazione) con etichette su PUNTI-ETICHETTE.
- Terreno: SUPERFICIE (TIN di Delaunay con `spade`, lato massimo), CURVELIVELLO (equidistanza, principali
  ogni N con etichette allineate, livelli CURVE-PRINCIPALI/SECONDARIE), VOLUMI (sterro/riporto rispetto a un
  piano), QUOTASUP, PROFILO (longitudinale con griglia, progressive, quote ed esagerazione verticale).
  Nel DXF la TIN è una serie di 3DFACE, riletta come superficie.
- Attributi: ATTDEF, INSERISCI chiede i valori, ATTEDIT/EATTEDIT; DXF con ATTDEF, ATTRIB e SEQEND.
- Vincoli geometrici: orizzontale, verticale, parallelo, perpendicolare, coincidente, fisso, uguale,
  concentrico (comandi GC… e VINC…), ELIMVINC, VINCBARRE. Risolutore iterativo nostro (proiezioni
  successive): dopo ogni comando o grip l'oggetto modificato guida e gli altri si adattano; i conflitti
  vengono segnalati. Barre dei vincoli disegnate accanto agli oggetti, come in AutoCAD.
- IMMAGINE: PNG/JPG/BMP collegati, mostrati come texture e ruotabili.
- XRIF/XATTACH/XREF: un DXF esterno diventa un blocco esterno con livelli `nome|livello`; ricaricato a
  ogni apertura, salvato come blocco con flag 4 e percorso (contenuto non copiato, come in AutoCAD).
- Vista 3D: 3DORBITA (trascinare = orbita, Maiusc = pan, rotella = zoom), prospettiva/parallela,
  stili Ombreggiato e Filo di ferro (VS), PIANTA per tornare. Superfici colorate per quota e
  ombreggiate; le linee 2D che cadono sulla TIN vi si appoggiano.
- Barra multifunzione: nuove schede **Parametrico** e **Rilievo**, pannelli Viste 3D e attributi.

## 4. Cosa resta

| | contenuto | note |
|---|---|---|
| **4 (resto)** | blocchi dinamici; libreria di blocchi; traiettorie dei veicoli; vincoli dimensionali | |
| **3 (resto)** | PDF come sottofondo, congelamento per finestra, tabelle | |
| **2 (resto)** | direttrici (MLEADER), gruppi, annulla a differenze per disegni grandi | |
| **5 (resto)** | solidi 3D (manifold/truck), esportazione STL/glTF, backend wgpu per modelli grandi | la vista 3D attuale disegna con egui |
| limiti noti | i vincoli non si salvano nel DXF (AutoCAD li tiene in oggetti proprietari ACAD_ASSOC*); le immagini nel DXF sono una cornice con il percorso nei dati estesi GBCAD (non un IMAGE con IMAGEDEF); le REGIONI si salvano come polilinee chiuse; il ponte DWG non è stato provato qui | |

## 5. Cosa integrare dalla ricerca precedente

Dalla ricerca "CAD open source in Rust" (wgpu+egui, manifold, crate per STL/3MF/glTF/DXF, modello
parametrico in casa, truck come nucleo intercambiabile, Fornjot chiuso, SolidCraft concorrente MIT/Apache):

| cosa | decisione per GB-CAD | quando |
|---|---|---|
| **egui / eframe** | già usato. Si passa al backend **wgpu** quando servono disegni da decine di migliaia di oggetti (oggi: OpenGL via glow, più portabile) | fase 2–3 |
| **lyon** (tassellazione) | per tratteggi pieni, polilinee con spessore e testi a contorno | fase 2 |
| **dxf** (crate) | utile per la *scrittura* DXF 2000+ con handle e OBJECTS, che è la parte più lunga; la *lettura* resta la nostra, già tarata sui file reali di GB-CAD | fase 2, da provare su file AutoCAD reali |
| **DWG** | **fatto come processo esterno**: ODA File Converter (variabile `GBCAD_ODA` o percorso standard) oppure `dwg2dxf`/`dxf2dwg` di LibreDWG, così il programma non diventa GPL | da provare su una macchina con il convertitore |
| **booleane 2D** (`geo`, che usa `i_overlay`) | **integrato**: UNIONE/SOTTRAI/INTERSEZIONE fra regioni | fatto |
| **ezpz** (risolutore di vincoli di Zoo) | non usato: per i vincoli geometrici è bastato un risolutore iterativo nostro; resta il candidato per i vincoli dimensionali | dopo |
| **spade** | **integrato**: triangolazione delle superfici TIN | fatto |
| **pdfium-render / krilla / printpdf** | la stampa PDF è scritta in casa (crate `gbcad-plot`, nessuna dipendenza); pdfium resta il candidato per il PDF come sottofondo | sottofondo: da fare |
| **manifold, truck, stl_io, threemf, gltf** | servono solo se si apre la fase 3D: nucleo dietro un'interfaccia nostra, come raccomandato | fase 5 |
| **SolidCraft** | è 3D parametrico, non un clone di AutoCAD: non è una base, ma il suo codice MIT/Apache per vista e camera wgpu si può studiare | fase 5 |
| **Fornjot** | archiviato: non usarlo | — |

## 6. Mappa delle funzioni (JS → Rust)

| GB-CAD (JS) | Rust |
|---|---|
| `mkEnt`, entità `{t:'LINE'…}` | `gbcad_core::entity::{Entity, Geom}` |
| `bulArc`, `bulPts`, `bulFrom3`, `bulFromTan`, `plMeasure` | `geom::bulge_arc`, `geom::bulge_from_3`, `geom::bulge_from_tangent`, `Geom::length/area` |
| `ACI`, `hsv2hex`, `nearestACI` | `color::aci_table`, `color::nearest_aci` |
| `snapPts`, `plSnaps`, `interPts` | `snap::find_snap`, `intersect::prim_prim` |
| `trimEnt`, `extendEnt`, `offsetEnt`, `filletLines`, `explodeEnt`, `arrayRect`, `arrayPolar` | `modify::trim`, `extend`, `offset`, `fillet_lines`, `chamfer_lines`, `explode`, `array_rect`, `array_polar` |
| `insExpand`, `insBB` | `Document::explode_insert`, `Document::flatten`, `entity_bbox` |
| `parseDXF`, `writeR12`, `decodeDXFText`, `cleanMText` | `gbcad_dxf::read_dxf`, `write_dxf_r12`, `decode_dxf_text`, `text::clean_mtext` |
| `ALIAS`, `TOOLINFO`, `runInput` | `gbcad_cmd::alias::COMMANDS`, `Engine::submit` |
| `snapshot` (annulla) | `document::History` |
| `GBLisp`, `lispHost`, `lispSsget`, `lispGetInput` | `gbcad_lisp::Interp`, `gbcad_cmd::lisp` (`lisp_handle`, `LispWait`) |
| `hatchSegs`, `pickBoundary` | `hatch::hatch_segments`, `hatch::find_boundary` |
| `plotLayout`, `exportPDF`, `exportSVG` | `gbcad_plot::plot`, `write_pdf`, `write_svg` |
| `writeR2000` | `gbcad_dxf::write_dxf_2000` |
