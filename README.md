# GB-CAD (Rust)

Porting in Rust di GB-CAD: un CAD 2D (con solidi 3D) con il flusso di lavoro di AutoCAD
(riga di comando, alias, snap ad oggetto, orto/polare, livelli, grip, spazio modello e layout, DXF).
Nessun marchio, icona o risorsa di Autodesk: i nomi dei comandi sono quelli d'uso comune.

![Schermata](docs/schermata.png)

## Avvio

    cargo run --release -p gbcad-app                 # disegno vuoto
    cargo run --release -p gbcad-app -- pianta.dxf   # apre un DXF

Disegno di prova costruito solo con la riga di comando:

    cargo run -p gbcad-app --example demo -- demo.dxf

Prove (98 controlli: geometria, DXF, stampa, LISP, terreno, vincoli, blocchi, comandi digitati come da una persona):

    cargo test --workspace

Su Linux servono le librerie grafiche di sistema (`libxkbcommon-x11`, `libGL`/`libEGL`,
più un portale XDG o GTK per le finestre Apri/Salva). Su Windows e macOS non serve nulla.

## Programmi esterni (facoltativi)

Due funzioni usano programmi a parte, avviati come processi separati: così le loro licenze GPL
non si estendono a GB-CAD.

| funzione | programmi | dove li cerca |
|---|---|---|
| aprire e salvare **DWG** | `dwg2dxf`, `dxf2dwg` di LibreDWG (oppure ODA File Converter) | `GBCAD_LIBREDWG`, poi `libredwg/bin` accanto a `gbcad`, poi il PATH |
| **INSERISCIPDF** (PDF sottoposto) | `pdfinfo`, `pdftoppm` di Poppler | `GBCAD_POPPLER`, poi `poppler/bin` (o `poppler/Library/bin`) accanto a `gbcad`, poi il PATH |

- LibreDWG: `scripts/libredwg.sh` li compila in `dist/libredwg`; su Windows si usa il pacchetto win64
  delle release di LibreDWG, copiando `dwg2dxf.exe`, `dxf2dwg.exe` e le DLL in `libredwg\bin`.
- Poppler: su Linux è il pacchetto `poppler-utils`, su macOS `brew install poppler`; su Windows si
  scompatta lo zip delle release di *poppler-windows* in una cartella `poppler` accanto a `gbcad.exe`
  (dentro ci sarà `Library\bin\pdftoppm.exe`).

## Impostazioni dell'utente

Nella cartella di configurazione (Windows `%APPDATA%\GB-CAD`, altrove `~/.config/gbcad`, oppure
`GBCAD_CONFIG`):

- `gbcad.pgp`: alias personali (ALIASEDIT), nello stesso formato di `acad.pgp` (`PP, *PLINE`);
- `barra-rapida.txt`: i comandi della barra di accesso rapido (menu ▾ accanto alle icone, o CUI);
- `barre.txt`: area di lavoro corrente e barre degli strumenti (quali, dove, con quali comandi).

`GBCAD_PICK=percorso` salta le finestre di scelta file: serve solo alle prove automatiche dell'interfaccia.

## Disegni grandi

Lo spazio modello si disegna da una cache (`gbcad-app/src/display.rs`), come la visualizzazione
accelerata di AutoCAD:

- linee, archi, cerchi, polilinee, tipi di linea e blocchi esplosi si tessellano una volta sola e vanno
  nella scheda grafica; zoom e pan cambiano solo la matrice;
- le linee sono divise in celle di una griglia e ogni oggetto ha il suo riquadro: si disegna solo quello
  che cade nella vista, e la scelta degli oggetti e lo snap guardano solo quelli vicini al cursore;
- testi, punti, pieni e linee con spessore restano disegnati da egui, ma solo quelli in vista;
- con pochi oggetti in vista (meno di 3.000) si disegna direttamente, preciso a ogni zoom;
- la cache si rifà quando il disegno cambia; durante il movimento si usa quella pronta e, a vista ferma,
  si ritessella se lo zoom è cambiato più di quattro volte.

Per misurare: `cargo run --release -p gbcad-dxf --example disegno_grande -- grande.dxf` crea un disegno
con 100.000 oggetti, poi `GBCAD_BENCH=60 target/release/gbcad grande.dxf` fa 60 fotogrammi di zoom e pan
automatici e scrive il tempo medio (`GBCAD_BENCH_ZOOM=8` parte da uno zoom più vicino).
`GBCAD_DIRETTO=0` usa sempre la scheda grafica (per confrontare i due disegni).

## Com'è fatto

| crate | cosa contiene | corrisponde nel JS a |
|---|---|---|
| `gbcad-core` | geometria, bulge, solidi 3D (poliedri, booleane BSP, estrusione, rivoluzione, STL), entità, livelli, tipi di linea, blocchi e attributi, riferimenti esterni, layout, snap, selezione, grip, modifiche (OFFSET, TAGLIA, RACCORDO, STIRA, UNISCI…), quote e stili, tratteggi con motivi `.pat`, regioni e booleane 2D, superfici TIN e calcoli del terreno, vincoli geometrici e risolutore, annulla | lo script `core` |
| `gbcad-dxf` | lettura DXF ASCII R10…2018+ (anche layout, stili, tratteggi, quote Z); scrittura DXF 2000 con handle e OBJECTS, oppure R12; file `.dim` degli stili di quota | `parseDXF`, `writeR12`, `writeR2000`, `dimFileRead/Write` |
| `gbcad-cmd` | motore della riga di comando: prompt, parole chiave, coordinate `@x,y` `@d<a` nell'UCS corrente, circa 250 comandi con alias italiani e inglesi (e alias personali), collegamento al LISP | `ALIAS`, `runInput`, `startCmd`, `lispHost` |
| `gbcad-lisp` | interprete AutoLISP (porting di GB-LISP), su un thread suo | lo script `lisp` (`GBLisp`) |
| `gbcad-plot` | stampa: layout o estensioni del modello in PDF vettoriale e SVG, spessori, tabelle stili di stampa CTB/STB/PCP | `plotLayout`, `exportPDF`, `exportSVG`, `ctbParse` |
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

Blocchi: editor di blocchi (BEDIT) con parametri dinamici (allunga, ribalta, serie, visibilità),
gestione e libreria dei blocchi, BCOUNT, BURST, NCOPY. Strade e terreno (scheda **Rilievo**): strumenti
di superficie, quote Z, progressive, scarpate, segnaletica, traiettoria di 30 veicoli, esportazioni CSV.
Stampa con tabelle `.ctb`/`.stb`; stili di quota da e verso `.dim` (DIMEX/DIMIM); PDF come sottoposto.

Aree di lavoro (ingranaggio in basso a destra, o AREALAVORO/WSCURRENT): **Disegno e annotazione** con la
barra multifunzione, oppure **GB-CAD classico** con menu e barre degli strumenti (Standard, Livelli,
Proprietà, Disegna, Modifica, Quota, Modellazione…), agganciate in alto, a sinistra, a destra o mobili.
Clic destro su una barra per sceglierle; BARRA/TOOLBAR per personalizzarle o crearne di nuove.
MULTIFUNZIONE/CHIUDIMULTIFUNZIONE e BARRAMENU come RIBBON, RIBBONCLOSE e MENUBAR.

Solidi 3D (scheda **Solido**): PARALLELEPIPEDO, CILINDRO, CONO, SFERA, CUNEO, TORO, PIRAMIDE,
ESTRUDI (anche regioni con fori), RIVOLUZIONE, UNIONE/SOTTRAI/INTERSEZIONE, SEZIONA, SEZIONE, SPOSTAZ,
RUOTA3D, PROPFIS, RACCORDOSPIGOLO/FILLETEDGE (anche con Catena, per il bordo di un foro) e
SMUSSOSPIGOLO/CHAMFEREDGE: gli spigoli si scelgono in pianta, quelli vivi perdono materiale e le gole
lo guadagnano; dove due raccordi si incontrano gli spigoli si incrociano (gli angoli non sono le sfere
di un vero modellatore B-rep). Nel DXF si salvano come mesh polifaccia (AutoCAD le apre e le converte in solidi con
CONVTOSOLID); ESPORTASTL e IMPORTASTL per la stampa 3D. In pianta si vedono gli spigoli, con 3DORBITA
ombreggiati e con le linee nascoste. Esempio in `esempi/solidi-3d.dxf`.

Finestre affiancate nel modello: FINESTRE/-VPORTS (Singola, 2, 3, 4, con le disposizioni di AutoCAD),
anche da Visualizza > Finestre e dalla scheda **Vista**; un clic in una finestra la rende corrente e ogni
finestra ha il suo zoom. La disposizione si salva nel DXF (tabella VPORT). Le immagini raster si
salvano come IMAGE con IMAGEDEF (le apre AutoCAD), i vincoli nei dati estesi. I comandi a domande
(cerchio per 2 e 3 punti, TABELLA, TESTOADATTA) mostrano l'anteprima mentre si muove il cursore.

![Area di lavoro classica](docs/schermata-area-classica.png)
![Finestre affiancate](docs/schermata-finestre-affiancate.png)
![Raccordi e smussi sui solidi](docs/schermata-raccordi-solidi.png)
![Solidi 3D](docs/schermata-solidi-3d.png)
![Terreno in 3D](docs/schermata-3d.png)
![Terreno e strade](docs/schermata-terreno-strade.png)
![Editor di blocchi](docs/schermata-editor-blocchi.png)
![Vincoli](docs/schermata-vincoli.png)

Il piano completo del porting, la mappa delle funzioni e cosa integrare dalle librerie
Rust esistenti sono in [docs/PIANO.md](docs/PIANO.md).
