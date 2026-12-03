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

Prove (136 controlli: geometria, DXF, stampa, LISP, terreno, vincoli, blocchi, comandi digitati come da una persona):

    cargo test --workspace

Su Linux servono le librerie grafiche di sistema (`libxkbcommon-x11`, `libGL`/`libEGL`,
più un portale XDG o GTK per le finestre Apri/Salva). Su Windows e macOS non serve nulla.

## DWG con LibreDWG integrata

GB-CAD apre e salva i DWG da solo: [LibreDWG](https://www.gnu.org/software/libredwg/) è collegata
dentro il programma (crate `gbcad-dwg`). La conversione gira in un processo figlio dello stesso
`gbcad`, così un DWG danneggiato che fa cadere LibreDWG non chiude il disegno aperto.

- **Aprire**: tutte le versioni che LibreDWG legge (R13…2018). Se non ci riesce e c'è ODA File Converter,
  si riprova con quello.
- **Salvare**: in DWG AutoCAD 2000, 2004, 2007, 2010, 2013 o 2018, tutto con LibreDWG 0.15 integrata
  (dalla 0.14 LibreDWG scrive il formato 2004+, dalla 0.15 anche il 2007). Come in AutoCAD la versione
  si sceglie in *Salva con nome*, nel *Tipo file* della stessa finestra del nome (su Windows; su Linux e
  macOS la finestra di sistema non dice il tipo scelto e vale la predefinita), e quella predefinita in
  *OPZIONI > Apri e salva* o nel menu *File*. «Salva» riusa la versione scelta con Salva con nome per quel
  file. La predefinita è AutoCAD 2018, come in AutoCAD. ODA File Converter (facoltativo, `GBCAD_ODA`)
  resta solo il ripiego se LibreDWG non ci riesce.
  Da riga di comando: `gbcad --dxf2dwg disegno.dxf disegno.dwg 2013`.

Per compilare con LibreDWG:

    scripts/libredwg.sh          # scarica e compila LibreDWG 0.15 in target/libredwg-build
    cargo build --release        # build.rs la trova e la collega

Lo script applica a LibreDWG le correzioni in `scripts/libredwg-patch` (GPL-3 come LibreDWG):
rotazione delle quote ruotate nei DWG salvati, e niente tabella VX nei DWG 2004+ fatti da un DXF 2000
(i lettori la trovano orfana e rifiutano il file). Le altre correzioni fatte per la 0.13.3 (testi
multilinea, blocco delle quote, velocità coi DXF grandi) sono già dentro la 0.15. Chi compila LibreDWG
a mano le applica con `patch -p1 < file.patch` nella cartella dei sorgenti.

Prova con DWG veri: `scripts/prova-dwg.py CARTELLA_DWG` apre ogni DWG, lo risalva in DWG in tutte le
versioni (o in quelle di `DWG_VERSIONI=2000,2018`), lo riapre e confronta oggetti, blocchi, layer ed
estensioni. Con `DWG_LETTORE` aggiunge un secondo lettore indipendente da LibreDWG:
`scripts/dwgstat-libdxfrw.cpp` con la libdxfrw di LibreCAD (con `scripts/libdxfrw-prova.patch`, due
correzioni alla libdxfrw: i riferimenti relativi agli attributi dei blocchi e le finestre nei DWG 2004).
Con i 142 DWG di prova dei sorgenti di LibreDWG (`test/test-data`) vedi i risultati nella PR. Non si
leggono ancora i solidi e le regioni ACIS (3DSOLID, REGION), le linee infinite (XLINE, RAY) e le
tolleranze geometriche (TOLERANCE).

Si può indicare un'altra installazione con `LIBREDWG_DIR` (cartella con `lib/libredwg.a`) e
`LIBREDWG_SRC` (sorgenti già configurati, per gli header interni). Se LibreDWG non c'è, GB-CAD si
compila lo stesso con un avviso. Per i DWG usa allora ODA File Converter o gli strumenti `dwg2dxf` e `dxf2dwg`
in `libredwg/bin` accanto al programma (o in `GBCAD_LIBREDWG`). `GBCAD_NO_LIBREDWG=1` forza questa
versione senza LibreDWG.

Su Windows si compila con la toolchain GNU di Rust (`x86_64-pc-windows-gnu`) e MSYS2 (pacchetti
`mingw-w64-x86_64-gcc` e `make`): `scripts/libredwg.sh` va lanciato dalla shell MINGW64, poi
`cargo build --release --target x86_64-pc-windows-gnu`.

### Installer per Windows

`scripts/pacchetto-windows.sh` compila da Linux la versione per Windows (con LibreDWG) e prepara
l'installer `GB-CAD-Rust-<data>-<commit>-Windows-x64.msi` e lo zip senza installazione. Servono
`mingw-w64`, `msitools` (wixl) e `rustup target add x86_64-pc-windows-gnu`. L'installer
(`packaging/windows/gbcad.wxs`, va bene anche per WiX 3 su Windows) mette GB-CAD in
`C:\Program Files\GB-CAD` con i collegamenti nel menu Start e sul desktop, e associa i file .dwg e
.dxf: GB-CAD compare sempre in «Apri con» e diventa il programma predefinito solo se non ce n'è già
un altro (per esempio AutoCAD). Una versione nuova sostituisce quella vecchia; si disinstalla da
Impostazioni > App.

## Programmi esterni (facoltativi)

| funzione | programmi | dove li cerca |
|---|---|---|
| DWG che LibreDWG non riesce a leggere o scrivere (ripiego) | ODA File Converter | `GBCAD_ODA`, poi i percorsi d'installazione abituali |

- I PDF (INSERISCIPDF, PDFIMPORT) si leggono dentro GB-CAD con la libreria `hayro` (Rust puro):
  Poppler non serve più.

## Impostazioni dell'utente

Nella cartella di configurazione (Windows `%APPDATA%\GB-CAD`, altrove `~/.config/gbcad`, oppure
`GBCAD_CONFIG`):

- `gbcad.pgp`: alias personali (ALIASEDIT), nello stesso formato di `acad.pgp` (`PP, *PLINE`);
- `barra-rapida.txt`: i comandi della barra di accesso rapido (menu ▾ accanto alle icone, o CUI);
- `barre.txt`: area di lavoro corrente e barre degli strumenti (quali, dove, con quali comandi);
- `motivi/` e `cartelle-motivi.txt`: motivi di tratteggio .pat caricati all'avvio (MOTIVI, CARICAMOTIVI);
- `dizionari/`, `dizionari.txt` e `dizionario-utente.txt`: dizionari per ORTOGRAFIA (Hunspell `.dic`
  con il suo `.aff`, oppure elenchi di parole) e parole aggiunte dall'utente;
- `formato-dwg.txt`: la versione DWG scelta per il salvataggio;
- `opzioni.txt`: le impostazioni della finestra OPZIONI (puntatore, mirino, tasto destro, icona UCS,
  scala dell'interfaccia, tema chiaro o scuro, icone a colori o monocromatiche, salvataggio
  automatico, snap e modi di disegno). Dalla scheda File si esporta e si importa tutta la
  configurazione in un solo file.

![Finestra Opzioni](docs/schermata-opzioni.png)

- `formati-carta.txt`: i formati di foglio personalizzati (Stampa e IMPOSTAPAGINA);
- `autosalvataggi/`: le copie del salvataggio automatico (`*.sv$`, ogni SAVETIME minuti). Se il
  programma si chiude male, al riavvio si apre la Gestione recupero disegni (RECUPERODISEGNI).

![Tema chiaro con icone monocromatiche](docs/schermata-tema-chiaro.png)

`GBCAD_PICK=percorso` (aprire) e `GBCAD_SAVE=percorso` (Salva con nome, con `GBCAD_SAVE_TIPO=2013` o `dxf` per il tipo) saltano le finestre di scelta file: serve solo alle prove automatiche dell'interfaccia.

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

Disegni grandi "come quelli veri" (molti livelli, blocchi annidati, quote, tratteggi):

- gli oggetti si trovano per id con una ricerca binaria e i livelli per nome con un indice, invece di
  scorrere tutto il disegno: SPOSTA, CANCELLA e COPIA di 100.000 oggetti durano decimi di secondo;
- ANNULLA tiene intera solo l'ultima istantanea; le altre sono differenze (gli oggetti cambiati);
- le selezioni grandi (più di 1.500 oggetti, `GBCAD_SEL_GPU=n` cambia la soglia) si evidenziano dalla
  scheda grafica come il disegno in cache; l'anteprima di SPOSTA/COPIA/RUOTA mostra al massimo 3.000 oggetti.

Per misurare: `cargo run --release -p gbcad-dxf --example disegno_reale -- reale.dxf` crea il disegno
(100.000 oggetti su 300 livelli), `cargo run --release -p gbcad-cmd --example prestazioni -- reale.dxf`
misura lettura, selezione, SPOSTA, CANCELLA, COPIA, ANNULLA, memoria e salvataggio senza interfaccia;
con l'interfaccia `GBCAD_BENCH=60 GBCAD_BENCH_SEL=1` misura zoom e pan con tutto selezionato, e scrive
anche il tempo dall'avvio al primo fotogramma e il tempo di GB-CAD per fotogramma (senza la scheda grafica).

## Com'è fatto

| crate | cosa contiene | corrisponde nel JS a |
|---|---|---|
| `gbcad-core` | geometria, bulge, solidi 3D (poliedri, booleane BSP, estrusione, rivoluzione, STL), entità, livelli, tipi di linea, blocchi e attributi, riferimenti esterni, layout, snap, selezione, grip, modifiche (OFFSET, TAGLIA, RACCORDO, STIRA, UNISCI…), quote e stili, tratteggi con motivi `.pat`, regioni e booleane 2D, superfici TIN e calcoli del terreno, vincoli geometrici e risolutore, annulla | lo script `core` |
| `gbcad-dxf` | lettura DXF ASCII R10…2018+ (anche layout, stili, tratteggi, quote Z); scrittura DXF 2000 con handle e OBJECTS, oppure R12; file `.dim` degli stili di quota | `parseDXF`, `writeR12`, `writeR2000`, `dimFileRead/Write` |
| `gbcad-cmd` | motore della riga di comando: prompt, parole chiave, coordinate `@x,y` `@d<a` nell'UCS corrente, circa 250 comandi con alias italiani e inglesi (e alias personali), collegamento al LISP | `ALIAS`, `runInput`, `startCmd`, `lispHost` |
| `gbcad-lisp` | interprete AutoLISP (porting di GB-LISP), su un thread suo | lo script `lisp` (`GBLisp`) |
| `gbcad-vba` | interprete VBA con il modello a oggetti di AutoCAD, lettura dei progetti `.dvb` | (nuovo) |
| `gbcad-plot` | stampa: layout o estensioni del modello in PDF vettoriale e SVG, spessori, tabelle stili di stampa CTB/STB/PCP | `plotLayout`, `exportPDF`, `exportSVG`, `ctbParse` |
| `gbcad-app` | interfaccia egui/eframe: barra multifunzione, barra di accesso rapido, canvas, riga di comando, tavolozze Livelli e Proprietà, finestre DIMSTILE/STILE/Stampa/Console LISP, schede Modello/Layout, barra di stato | il resto dello script `ui` |

Il motore dei comandi non dipende dalla finestra: ogni comando si prova "digitando"
(vedi `crates/gbcad-cmd/src/tests.rs`), come facevano le suite Playwright di GB-CAD.

AutoLISP: `APPLOAD` (o trascinare un `.lsp` sulla finestra) carica un programma; i comandi
`(defun c:NOME …)` si lanciano scrivendo NOME; sulla riga di comando si può scrivere
direttamente `(espressione)` o `!variabile`; `VLIDE` apre la console. Esempio in `docs/demo.lsp`.
Le stesse voci sono nel menu **Strumenti** (Carica applicazione…, AutoLISP > Editor Visual LISP, e
gli ultimi file LISP caricati).

Due monitor: riga di comando, palette Proprietà e Livelli, barre degli strumenti e barra multifunzione
possono andare ognuna in una finestra separata da trascinare sull'altro schermo (menu Strumenti >
Due monitor, oppure DUEMONITOR, PROPRIETAFUORI, LIVELLIFUORI, RIGACOMANDOFUORI, BARREFUORI, NASTROFUORI).
Le palette hanno in cima *Agganciata / Mobile / Altro monitor*; la riga di comando ha lo stesso menu sotto
`>_`, si ridimensiona trascinando il bordo superiore, diventa mobile con RIGACOMANDOMOBILE e si nasconde
con Ctrl+9 (COMMANDLINE / COMMANDLINEHIDE). Con la riga di comando fuori o nascosta si scrive lo stesso
dalla finestra del disegno. Posizioni e misure restano in `finestre.txt` nella cartella di configurazione.

Visual Basic (VBA): menu **Strumenti > Macro** o scheda **Gestisci**. `VBALOAD` carica un modulo `.bas`/`.cls`
o un progetto `.dvb` di AutoCAD (si leggono i moduli di codice e ThisDrawing; UserForm e moduli di classe no);
`VBARUN` (Alt+F8) apre la finestra Macro, `-VBARUN` esegue una macro per nome, `VBAIDE` (Alt+F11) apre
l'editor con la finestra Immediata, `VBAMAN` la gestione dei progetti, `VBASTMT` esegue un'istruzione.
Le macro usano il modello a oggetti di AutoCAD (ThisDrawing, ModelSpace.AddLine/AddCircle…, Utility.GetPoint,
Layers, SelectionSets, SendCommand) e si annullano con un solo ANNULLA. Esempio in `docs/demo.bas`.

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

Funzioni prese da G-BIM, con i nomi di AutoCAD: LOFT, SWEEP, SVUOTA, PREMITIRA, SERIE3D, SPOSTA3D,
SEZIONEPOLILINEA, il cubo delle viste in 3DORBITA, NASCONDI/ISOLA/MOSTRAOGGETTI, EDITSPLINE (punti di
adattamento ↔ vertici di controllo), MOTIVI con le anteprime dei .pat, ESPORTA3D (glTF, OBJ, 3MF, STEP),
ORTOGRAFIA, ATTEXT, BREAKLINE e MLEADEREDIT.

![Cubo delle viste](docs/schermata-cubo-viste.png)
![Controllo ortografia](docs/schermata-ortografia.png)

Express Tools (scheda **Express Tools** e menu **Express**, come in AutoCAD): oltre a TXTEXP, TXT2MTXT,
ARCTEXT, TCASE, TORIENT, TEXTFIT, BURST, NCOPY, BCOUNT, BLOCKREPLACE, OVERKILL, EXTRIM, BREAKLINE e ai
comandi LAY*, ci sono FLATTEN, MPEDIT, MSTRETCH, EXOFFSET, BTRIM, BEXTEND, MOCORO, CDORDER, SUPERHATCH
(blocco o wipeout), TCOUNT, TFRAMES, TEXTMASK/TEXTUNMASK, RTEXT (file o espressione DIESEL), LAYUNISO,
COPYTOLAYER, GETSEL, EXCHPROP, BSCALE, GATTE, ATTOUT/ATTIN, BLOCKTOXREF, XLIST, REVERT, SAVEALL, CLOSEALL,
QQUIT, REDIR/REDIRMODE, VPSYNC, RTUCS, QLATTACH/QLATTACHSET/QLDETACHSET, MKLTYPE, MKSHAPE, EXPLAN.
Le barre **Express** e **CadTools** (topografia e strade, come nella versione web) e il menu **CadTools**
si accendono dalla barra dei menu. Dalla versione web: AGGIORNAQUOTE, FINESTREMULTIPLE, FINESTRAMAX/VPMIN,
VISTAG, MOSTRAVINCOLI, WIPEOUTFRAME, BARREFUORI e NASTROFUORI (barre o barra multifunzione in una finestra
a parte, per il secondo schermo), PULSANTI, MANUALE, VIDEO, COLLEGAMENTI, CONVERTIVERSIONE (DWG
2000-2018), SCOLLEGA, INVERTIPL.

![Express Tools](docs/schermata-express-tools.png)

Dalla versione web di GB-CAD sono arrivate anche:

- tratteggi associativi: seguono il contorno quando lo si modifica (MODIFTRATT → ASsociativo per
  attivarli o toglierli); l'associatività si conserva nel DXF;
- grip a metà dei segmenti delle polilinee e menu del tasto destro sul grip: aggiungi o rimuovi
  vertice, converti in arco o in linea;
- grip sui quattro angoli delle immagini, che le ridimensionano a proporzioni bloccate;
- snap ad oggetto sulle linee dei PDF sottoposti, e PDFIMPORT che le trasforma in oggetti;
- finestra Stampa come quella di AutoCAD (area Estensioni/Visualizza/Finestra, offset, scala,
  orientamento, capovolta, anteprima) ed editor delle tabelle stili di stampa CTB e STB; gli stili
  denominati si assegnano ai layer (colonna «Stile di stampa», o -LAYER → Stile di stampa);
- finestre di layout sagomate: MVIEW → Oggetto o Poligonale, e VPCLIP (RITAGLIAFINESTRA); si
  stampano ritagliate e si salvano nel DXF;
- FINMUL con tutte le disposizioni (1, 2, 3 con una grande, 4, griglia), distanza fra le finestre
  e adattamento al foglio;
- formati di foglio personalizzati e IMPOSTAPAGINA per il foglio dei layout;
- tema chiaro e icone monocromatiche (OPZIONI → Interfaccia, o il comando TEMA);
- salvataggio automatico e recupero dei disegni.

![Finestra di layout sagomata](docs/schermata-finestra-sagomata.png)

Il piano completo del porting, la mappa delle funzioni e cosa integrare dalle librerie
Rust esistenti sono in [docs/PIANO.md](docs/PIANO.md).

## Licenza

GB-CAD è software libero, distribuito con la **GNU General Public License versione 3 o successiva**
(file [LICENSE](LICENSE)). La licenza è GPL perché il programma collega LibreDWG, che è GPL-3.
Chi distribuisce `gbcad` deve renderne disponibili i sorgenti alle stesse condizioni.
ODA File Converter resta un programma separato, con la sua licenza.
