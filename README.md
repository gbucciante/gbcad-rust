# GB-CAD (Rust)

Porting in Rust di GB-CAD: un CAD 2D con il flusso di lavoro di AutoCAD
(riga di comando, alias, snap ad oggetto, orto/polare, livelli, grip, spazio modello e layout, DXF).
Nessun marchio, icona o risorsa di Autodesk: i nomi dei comandi sono quelli d'uso comune.

![Schermata](docs/schermata.png)

## Avvio

    cargo run --release -p gbcad-app                 # disegno vuoto
    cargo run --release -p gbcad-app -- pianta.dxf   # apre un DXF

Disegno di prova costruito solo con la riga di comando:

    cargo run -p gbcad-app --example demo -- demo.dxf

Prove (58 controlli: geometria, DXF, stampa, LISP, terreno, vincoli, comandi digitati come da una persona):

    cargo test --workspace

Su Linux servono le librerie grafiche di sistema (`libxkbcommon-x11`, `libGL`/`libEGL`,
più un portale XDG o GTK per le finestre Apri/Salva). Su Windows e macOS non serve nulla.

## Com'è fatto

| crate | cosa contiene | corrisponde nel JS a |
|---|---|---|
| `gbcad-core` | geometria, bulge, entità, livelli, tipi di linea, blocchi e attributi, riferimenti esterni, layout, snap, selezione, grip, modifiche (OFFSET, TAGLIA, RACCORDO, STIRA, UNISCI…), quote e stili, tratteggi con motivi `.pat`, regioni e booleane 2D, superfici TIN e calcoli del terreno, vincoli geometrici e risolutore, annulla | lo script `core` |
| `gbcad-dxf` | lettura DXF ASCII R10…2018+ (anche layout, stili, tratteggi); scrittura DXF 2000 con handle e OBJECTS, oppure R12 | `parseDXF`, `writeR12`, `writeR2000` |
| `gbcad-cmd` | motore della riga di comando: prompt, parole chiave, coordinate `@x,y` `@d<a` nell'UCS corrente, ~100 comandi con alias italiani e inglesi, collegamento al LISP | `ALIAS`, `runInput`, `startCmd`, `lispHost` |
| `gbcad-lisp` | interprete AutoLISP (porting di GB-LISP), su un thread suo | lo script `lisp` (`GBLisp`) |
| `gbcad-plot` | stampa: layout o estensioni del modello in PDF vettoriale e SVG, monocromatica, spessori | `plotLayout`, `exportPDF`, `exportSVG` |
| `gbcad-app` | interfaccia egui/eframe: barra multifunzione, barra di accesso rapido, canvas, riga di comando, tavolozze Livelli e Proprietà, finestre DIMSTILE/STILE/Stampa/Console LISP, schede Modello/Layout, barra di stato | il resto dello script `ui` |

Il motore dei comandi non dipende dalla finestra: ogni comando si prova "digitando"
(vedi `crates/gbcad-cmd/src/tests.rs`), come facevano le suite Playwright di GB-CAD.

AutoLISP: `APPLOAD` (o trascinare un `.lsp` sulla finestra) carica un programma; i comandi
`(defun c:NOME …)` si lanciano scrivendo NOME; sulla riga di comando si può scrivere
direttamente `(espressione)` o `!variabile`; `VLIDE` apre la console. Esempio in `docs/demo.lsp`.

Terreno: IMPORTAPUNTI (o PUNTO con `x,y,z`), poi SUPERFICIE, CURVELIVELLO, VOLUMI, QUOTASUP, PROFILO,
e 3DORBITA per vederlo in 3D (scheda **Rilievo**). Vincoli geometrici dalla scheda **Parametrico**
(GCORIZZONTALE, GCPARALLELO… o VINCORIZ, VINCPAR…). Attributi: ATTDEF, poi BLOCCO e INSERISCI;
ATTEDIT per cambiarli. Immagini: IMMAGINE. Riferimenti esterni: XRIF.

![Terreno in 3D](docs/schermata-3d.png)
![Vincoli](docs/schermata-vincoli.png)

Il piano completo del porting, la mappa delle funzioni e cosa integrare dalle librerie
Rust esistenti sono in [docs/PIANO.md](docs/PIANO.md).
