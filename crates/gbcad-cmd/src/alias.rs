//! Alias dei comandi: inglesi (come acad.pgp) e italiani (come GB-CAD / AutoCAD in italiano).

/// (nome interno, descrizione, alias…). Il primo alias è quello mostrato nell'elenco.
pub const COMMANDS: &[(&str, &str, &[&str])] = &[
    // disegno
    ("line", "Linea", &["L", "LINE", "LINEA"]),
    ("pline", "Polilinea", &["PL", "PLINE", "POLILINEA"]),
    (
        "rect",
        "Rettangolo",
        &["REC", "RECT", "RECTANG", "RECTANGLE", "RETTANGOLO"],
    ),
    (
        "polygon",
        "Poligono regolare",
        &["POL", "POLYGON", "POLIGONO"],
    ),
    ("circle", "Cerchio", &["C", "CIRCLE", "CERCHIO"]),
    ("arc", "Arco", &["A", "ARC", "ARCO"]),
    ("ellipse", "Ellisse", &["EL", "ELLIPSE", "ELLISSE"]),
    ("spline", "Spline per punti", &["SPL", "SPLINE"]),
    ("point", "Punto", &["PO", "POINT", "PUNTO"]),
    (
        "text",
        "Testo su una riga",
        &["T", "DT", "TEXT", "DTEXT", "TESTO"],
    ),
    (
        "mtext",
        "Testo multilinea",
        &["MT", "MTEXT", "TESTOM", "TESTOMULTILINEA"],
    ),
    (
        "dimlinear",
        "Quota lineare",
        &["DLI", "DIMLIN", "DIMLINEAR", "QUOTALINEARE", "QLI"],
    ),
    (
        "dimaligned",
        "Quota allineata",
        &["DAL", "DIMALI", "DIMALIGNED", "QUOTAALLINEATA", "QAL"],
    ),
    (
        "dimradius",
        "Quota raggio",
        &["DRA", "DIMRAD", "DIMRADIUS", "QUOTARAGGIO", "QRA"],
    ),
    (
        "dimdiameter",
        "Quota diametro",
        &["DDI", "DIMDIA", "DIMDIAMETER", "QUOTADIAMETRO", "QDI"],
    ),
    (
        "dimangular",
        "Quota angolare",
        &["DAN", "DIMANG", "DIMANGULAR", "QUOTAANGOLARE", "QAN"],
    ),
    (
        "dimstyle",
        "Stile di quota",
        &["D", "DST", "DIMSTY", "DIMSTYLE", "DIMSTILE", "STILEQUOTA"],
    ),
    ("style", "Stile di testo", &["ST", "STYLE", "STILE"]),
    (
        "properties",
        "Proprietà",
        &["PR", "PROPS", "PROPERTIES", "PROPRIETA", "CH", "MO"],
    ),
    ("stretch", "Stira", &["S", "STRETCH", "STIRA"]),
    ("join", "Unisci", &["J", "JOIN", "UNISCI"]),
    ("pedit", "Modifica polilinea", &["PE", "PEDIT", "EDITPL"]),
    (
        "draworder",
        "Ordine di visualizzazione",
        &["DR", "DRAWORDER", "ORDINE"],
    ),
    (
        "hatchtoback",
        "Tratteggi dietro",
        &["HATCHTOBACK", "TRATTEGGIDIETRO"],
    ),
    (
        "textedit",
        "Modifica testo",
        &["ED", "DDEDIT", "TEXTEDIT", "EDITTESTO"],
    ),
    ("plot", "Stampa", &["PLOT", "STAMPA", "PRINT"]),
    (
        "region",
        "Regione da oggetti chiusi",
        &["REG", "REGION", "REGIONE"],
    ),
    ("union", "Unione di regioni", &["UNI", "UNION", "UNIONE"]),
    (
        "subtract",
        "Sottrazione di regioni",
        &["SU", "SUBTRACT", "SOTTRAI"],
    ),
    (
        "intersect",
        "Intersezione di regioni",
        &["IN", "INTERSECT", "INTERSEZIONE"],
    ),
    (
        "ucs",
        "Sistema di coordinate utente",
        &["UCS", "UCSO", "SCU"],
    ),
    (
        "appload",
        "Carica applicazioni LISP",
        &["AP", "APPLOAD", "CARICAAPP", "LISP"],
    ),
    (
        "vlide",
        "Console ed editor LISP",
        &["VLIDE", "VLISP", "CONSOLELISP"],
    ),
    (
        "exportpdf",
        "Esporta PDF",
        &["EXPORTPDF", "ESPORTAPDF", "PDF"],
    ),
    (
        "exportsvg",
        "Esporta SVG",
        &["EXPORTSVG", "ESPORTASVG", "SVG"],
    ),
    // attributi
    (
        "attdef",
        "Definizione attributo",
        &["ATT", "ATTDEF", "DEFATT", "DEFINISCIATTRIBUTO"],
    ),
    (
        "attedit",
        "Modifica attributi",
        &["ATE", "ATTEDIT", "EATTEDIT", "EDITATT", "MODIFICAATTRIBUTI"],
    ),
    // vincoli geometrici
    (
        "gchorizontal",
        "Vincolo orizzontale",
        &["GCHORIZONTAL", "VINCORIZ", "GCORIZZONTALE"],
    ),
    (
        "gcvertical",
        "Vincolo verticale",
        &["GCVERTICAL", "VINCVERT", "GCVERTICALE"],
    ),
    (
        "gcparallel",
        "Vincolo parallelo",
        &["GCPARALLEL", "VINCPAR", "GCPARALLELO"],
    ),
    (
        "gcperpendicular",
        "Vincolo perpendicolare",
        &["GCPERPENDICULAR", "VINCPERP", "GCPERPENDICOLARE"],
    ),
    (
        "gccoincident",
        "Vincolo coincidente",
        &["GCCOINCIDENT", "VINCCOINC", "GCCOINCIDENTE"],
    ),
    ("gcfix", "Vincolo fisso", &["GCFIX", "VINCFISSO", "GCFISSO"]),
    (
        "gcequal",
        "Vincolo uguale",
        &["GCEQUAL", "VINCUGUALE", "GCUGUALE"],
    ),
    (
        "gcconcentric",
        "Vincolo concentrico",
        &["GCCONCENTRIC", "VINCCONC", "GCCONCENTRICO"],
    ),
    (
        "delconstraint",
        "Elimina vincoli",
        &["DELCON", "DELCONSTRAINT", "ELIMVINC"],
    ),
    (
        "constraintbar",
        "Barre dei vincoli",
        &["CBAR", "CONSTRAINTBAR", "VINCBARRE"],
    ),
    // immagini e riferimenti esterni
    (
        "imageattach",
        "Collega immagine raster",
        &["IMMAGINE", "IMAGEATTACH", "IAT", "IMM"],
    ),
    (
        "xattach",
        "Collega riferimento esterno",
        &["XA", "XATTACH", "XRIFALLEGA"],
    ),
    (
        "xref",
        "Gestione riferimenti esterni",
        &["XR", "XREF", "XRIF", "RIFERIMENTI"],
    ),
    // vista 3D
    (
        "3dorbit",
        "Orbita 3D",
        &["3DO", "3DORBIT", "3DORBITA", "ORBITA"],
    ),
    ("plan", "Vista in pianta", &["PLAN", "PIANTA"]),
    (
        "vscurrent",
        "Stile di visualizzazione",
        &["VS", "VSCURRENT", "STILEVIS"],
    ),
    (
        "vports",
        "Finestre affiancate nel modello",
        &["VPORTS", "-VPORTS", "FINESTRE", "-FINESTRE"],
    ),
    (
        "persp",
        "Prospettiva sì/no",
        &["PERSPECTIVE", "PROSPETTIVA"],
    ),
    // terreno
    ("elev", "Quota corrente", &["ELEV", "QUOTACORRENTE"]),
    (
        "importpoints",
        "Importa punti da file",
        &["IMPORTAPUNTI", "IMPORTPOINTS", "IP"],
    ),
    (
        "tin",
        "Superficie TIN dai punti",
        &["SUPERFICIE", "TIN", "CREASUPERFICIE"],
    ),
    (
        "contours",
        "Curve di livello",
        &["CURVELIVELLO", "CONTOURS", "CL"],
    ),
    (
        "volumes",
        "Volumi sterro/riporto",
        &["VOLUMI", "VOLUMES", "STERRORIPORTO"],
    ),
    (
        "elevat",
        "Quota su superficie",
        &["QUOTASUP", "ELEVAT", "QS"],
    ),
    (
        "profile",
        "Profilo longitudinale",
        &["PROFILO", "PROFILE", "PROF"],
    ),
    (
        "mspace",
        "Spazio modello nella finestra",
        &["MS", "MSPACE", "MSPAZIO"],
    ),
    ("pspace", "Spazio carta", &["PS", "PSPACE", "PSPAZIO"]),
    (
        "hatch",
        "Tratteggio",
        &["H", "BH", "HATCH", "TRATTEGGIO", "TRAT"],
    ),
    ("block", "Crea blocco", &["B", "BL", "BLOCK", "BLOCCO"]),
    (
        "insert",
        "Inserisci blocco",
        &["I", "INS", "INSERT", "INSERISCI"],
    ),
    (
        "mview",
        "Finestra di layout",
        &["MV", "VP", "MVIEW", "VPORT", "FINESTRA"],
    ),
    // modifica
    ("erase", "Cancella", &["E", "ERASE", "CANCELLA", "DEL"]),
    ("move", "Sposta", &["M", "MOVE", "SPOSTA"]),
    ("copy", "Copia", &["CO", "CP", "COPY", "COPIA"]),
    ("rotate", "Ruota", &["RO", "ROTATE", "RUOTA"]),
    ("scale", "Scala", &["SC", "SCALE", "SCALA"]),
    ("mirror", "Specchio", &["MI", "MIRROR", "SPECCHIO"]),
    ("offset", "Offset", &["O", "OFFSET"]),
    ("trim", "Taglia", &["TR", "TRIM", "TAGLIA"]),
    ("extend", "Estendi", &["EX", "EXTEND", "ESTENDI"]),
    ("fillet", "Raccordo", &["F", "FILLET", "RACCORDO"]),
    ("chamfer", "Cima", &["CHA", "CHAMFER", "CIMA", "CIMATURA"]),
    ("explode", "Esplodi", &["X", "EXPLODE", "ESPLODI"]),
    ("array", "Serie", &["AR", "ARRAY", "SERIE"]),
    ("break", "Spezza", &["BR", "BREAK", "SPEZZA"]),
    (
        "matchprop",
        "Copia proprietà",
        &["MA", "MATCHPROP", "COPIAPROPRIETA"],
    ),
    // interrogazione
    ("dist", "Distanza", &["DI", "DIST", "DISTANZA", "MISURA"]),
    ("area", "Area", &["AA", "AREA"]),
    ("list", "Elenca", &["LI", "LS", "LIST", "LISTA", "ELENCA"]),
    ("id", "Coordinate di un punto", &["ID"]),
    // livelli e proprietà
    (
        "layer",
        "Gestione livelli",
        &["LA", "LAYER", "LIVELLO", "LIVELLI"],
    ),
    (
        "layercl",
        "Livelli da riga di comando",
        &["-LAYER", "-LA", "-LIVELLO"],
    ),
    (
        "laycur",
        "Rende corrente il livello dell'oggetto",
        &["LAYCUR", "LIVCORR"],
    ),
    (
        "laymcur",
        "Livello dell'oggetto come corrente",
        &["LAYMCUR"],
    ),
    (
        "layiso",
        "Isola i livelli degli oggetti",
        &["LAYISO", "ISOLALIVELLO"],
    ),
    (
        "layon",
        "Accende tutti i livelli",
        &["LAYON", "ACCENDILIVELLI"],
    ),
    (
        "layoff",
        "Spegne il livello dell'oggetto",
        &["LAYOFF", "SPEGNILIVELLO"],
    ),
    (
        "layfrz",
        "Congela il livello dell'oggetto",
        &["LAYFRZ", "CONGELA"],
    ),
    (
        "laythw",
        "Scongela tutti i livelli",
        &["LAYTHW", "SCONGELA"],
    ),
    (
        "color",
        "Colore corrente",
        &["COL", "COLOR", "COLOUR", "COLORE"],
    ),
    (
        "linetype",
        "Tipo di linea corrente",
        &["LT", "LINETYPE", "TIPOLINEA", "-LINETYPE"],
    ),
    (
        "ltscale",
        "Scala del tipo di linea",
        &["LTS", "LTSCALE", "SCALATL"],
    ),
    (
        "lweight",
        "Spessore di linea corrente",
        &["LW", "LWEIGHT", "SPESSORE"],
    ),
    // vista
    ("zoom", "Zoom", &["Z", "ZOOM"]),
    ("zoomext", "Zoom estensione", &["ZE", "ZOOMESTENSIONE"]),
    ("pan", "Pan", &["P", "PAN"]),
    ("regen", "Rigenera", &["RE", "REGEN", "RIGENERA"]),
    // impostazioni
    (
        "osnap",
        "Impostazioni snap ad oggetto",
        &["OS", "OSNAP", "AGGANCI", "OSMODE"],
    ),
    ("ortho", "Modo orto", &["ORTHO", "ORTO"]),
    ("grid", "Griglia", &["GRID", "GRIGLIA"]),
    ("snap", "Snap a griglia", &["SN", "SNAP", "SCATTO"]),
    ("polar", "Puntamento polare", &["POLAR", "POLARE"]),
    // file e cronologia
    ("new", "Nuovo disegno", &["NEW", "NUOVO"]),
    ("open", "Apri", &["OPEN", "APRI"]),
    ("save", "Salva", &["QSAVE", "SAVE", "SALVA"]),
    (
        "saveas",
        "Salva con nome",
        &["SAVEAS", "SALVACOME", "SALVACON"],
    ),
    ("undo", "Annulla", &["U", "UNDO", "ANNULLA"]),
    ("redo", "Ripristina", &["REDO", "RIPRISTINA", "RIPETI"]),
    (
        "laylck",
        "Blocca il livello di un oggetto",
        &[
            "LAYLCK",
            "LAYLOCK",
            "BLOCCALIVELLO",
            "BLOCCALAYER",
            "LUCCHETTO",
        ],
    ),
    (
        "layulk",
        "Sblocca il livello di un oggetto",
        &["LAYULK", "LAYUNLOCK", "SBLOCCALIVELLO", "SBLOCCALAYER"],
    ),
    (
        "laylckcur",
        "Blocca il livello corrente",
        &["LAYLOCKCUR", "BLOCCACORRENTE"],
    ),
    (
        "layoffothers",
        "Spegne tutti gli altri livelli",
        &["LAYOFFOTHERS", "SPEGNIALTRI"],
    ),
    (
        "laydel",
        "Elimina un livello e i suoi oggetti",
        &["LAYDEL", "ELIMINALIVELLO"],
    ),
    (
        "laymrg",
        "Unisce livelli in uno solo",
        &["LAYMRG", "UNISCILIVELLI"],
    ),
    (
        "laymove",
        "Sposta oggetti su un livello",
        &["LAYMCH", "LAYMOVE", "SPOSTASULIVELLO"],
    ),
    (
        "layreport",
        "Rapporto livelli in CSV",
        &["LAYREPORT", "LIVELLICSV", "REPORTLIVELLI"],
    ),
    (
        "laywalk",
        "Sfoglia i livelli uno alla volta",
        &["LAYWALK", "SFOGLIALIVELLI"],
    ),
    (
        "layerstate",
        "Gestore stati dei livelli",
        &["LAYERSTATE", "LMAN", "STATILIVELLI"],
    ),
    (
        "lssave",
        "Salva lo stato dei livelli",
        &["LSSAVE", "SALVASTATO"],
    ),
    (
        "lsrestore",
        "Ripristina uno stato dei livelli",
        &["LSRESTORE", "RIPRISTINASTATO"],
    ),
    (
        "lsdelete",
        "Elimina uno stato dei livelli",
        &["LSDELETE", "ELIMINASTATO"],
    ),
    (
        "vpfrz",
        "Congela livelli nella finestra attiva",
        &["VPFRZ", "LAYVPI", "VPCONGELA", "CONGELAFIN", "VPLAYER"],
    ),
    (
        "vpthw",
        "Scongela livelli nella finestra attiva",
        &["VPTHW", "VPSCONGELA", "SCONGELAFIN"],
    ),
    ("group", "Crea un gruppo", &["GROUP", "G", "GRUPPO"]),
    ("ungroup", "Scioglie un gruppo", &["UNGROUP", "SGRUPPA"]),
    (
        "groupedit",
        "Aggiunge o toglie oggetti da un gruppo",
        &["GROUPEDIT", "MODIFICAGRUPPO", "GRUPPI"],
    ),
    (
        "pickstyle",
        "Selezione per gruppi sì/no",
        &["PICKSTYLE", "SELGRUPPI"],
    ),
    (
        "qselect",
        "Selezione rapida per tipo, livello, colore",
        &[
            "QSELECT",
            "FILTER",
            "FILTRO",
            "SELEZIONERAPIDA",
            "SELEZRAP",
            "SR",
        ],
    ),
    (
        "overkill",
        "Elimina duplicati e sovrapposizioni",
        &["OVERKILL", "ELIMINADUPLICATI", "DUPLICATI"],
    ),
    (
        "extrim",
        "Taglia tutto da un lato di un contorno",
        &["EXTRIM", "TAGLIATUTTO"],
    ),
    (
        "simplify",
        "Semplifica polilinee",
        &["SIMPLIFY", "SEMPLIFICA"],
    ),
    (
        "densify",
        "Infittisce i vertici delle polilinee",
        &["DENSIFY", "DENSIFICA"],
    ),
    (
        "reverse",
        "Inverte il verso di linee e polilinee",
        &["REVERSE", "INVERTI"],
    ),
    (
        "multioffset",
        "Offset su entrambi i lati",
        &["MULTIOFFSET", "OFFSETMULTIPLO", "DOPPIOOFFSET"],
    ),
    (
        "inout",
        "Seleziona oggetti dentro o fuori un contorno",
        &["INOUT", "DENTROFUORI"],
    ),
    (
        "bestfit",
        "Retta o cerchio che meglio approssima dei punti",
        &["BESTFIT", "MIGLIORADATT", "INTERPOLA"],
    ),
    (
        "lengths",
        "Somma delle lunghezze",
        &["LENGTHS", "CALCOLOLUNGH", "LUNGHEZZE", "TLEN"],
    ),
    (
        "exporttext",
        "Esporta i testi in CSV",
        &["EXPORTTEXT", "ESPORTATESTI", "ESPORTA"],
    ),
    (
        "alignleft",
        "Incolonna i testi a sinistra",
        &["ALIGNLEFT", "ALLINEASX", "INCOLONNA"],
    ),
    (
        "mleader",
        "Direttrice multipla",
        &[
            "MLEADER",
            "MLD",
            "LEADER",
            "LE",
            "QLEADER",
            "DIRETTRICE",
            "DIRMULTIPLA",
        ],
    ),
    ("table", "Tabella", &["TABLE", "TB", "TABELLA"]),
    (
        "tableedit",
        "Scrive nelle celle di una tabella",
        &["TABLEEDIT", "MODIFICATABELLA", "TABEDIT"],
    ),
    (
        "tableexport",
        "Esporta una tabella in CSV",
        &["TABLEEXPORT", "ESPORTATABELLA"],
    ),
    (
        "revcloud",
        "Nuvola di revisione",
        &["REVCLOUD", "NUVOLA", "NUVOLAREV"],
    ),
    (
        "wipeout",
        "Copertura",
        &["WIPEOUT", "COPERTURA", "COPRENTE", "WIPE"],
    ),
    (
        "gradient",
        "Riempimento sfumato",
        &["GRADIENT", "GD", "SFUMATURA", "GRADIENTE"],
    ),
    (
        "gradset",
        "Impostazioni della sfumatura",
        &["GRADSET", "IMPOSTASFUMATURA"],
    ),
    (
        "hatchedit",
        "Modifica tratteggio",
        &["HATCHEDIT", "HE", "MODIFTRATT", "MODIFICATRATTEGGIO"],
    ),
    (
        "annoscale",
        "Scala di annotazione",
        &["CANNOSCALE", "ANNOSCALE", "SCALAANNOTAZIONE", "ANNSC"],
    ),
    (
        "annotative",
        "Rende annotativi testi e quote",
        &["ANNOTATIVE", "ANNOTATIVO", "ANNTOG"],
    ),
    (
        "tcase",
        "Maiuscole e minuscole",
        &["TCASE", "MAIUSCOLEMINUSCOLE", "MAIUSCOLE"],
    ),
    (
        "tjust",
        "Giustifica testo senza spostarlo",
        &["TJUST", "GIUSTIFICA", "GIUSTIFICATESTO"],
    ),
    (
        "torient",
        "Raddrizza i testi capovolti",
        &["TORIENT", "RADDRIZZATESTO", "RADDRIZZA"],
    ),
    (
        "textfit",
        "Adatta un testo fra due punti",
        &["TEXTFIT", "ADATTATESTO"],
    ),
    (
        "txtexp",
        "Spezza testi in righe o lettere",
        &["TXTEXP", "SPEZZATESTO"],
    ),
    (
        "mtjoin",
        "Unisce righe di testo in un paragrafo",
        &["MTJOIN", "TXT2MTXT", "UNISCITESTO", "UNISCITESTI"],
    ),
    (
        "arctext",
        "Testo lungo un arco",
        &["ARCTEXT", "TESTOARCO", "TESTOSUARCO"],
    ),
    (
        "textonline",
        "Testo lungo una linea",
        &["TESTOSURIGA", "TESTOLINEA"],
    ),
    (
        "textchars",
        "Aggiunge o toglie caratteri ai testi",
        &["AGGIUNGICAR", "PREFISSO"],
    ),
    (
        "gctangent",
        "Vincolo tangente",
        &["GCTANGENT", "GCTANGENTE"],
    ),
    (
        "gccollinear",
        "Vincolo collineare",
        &["GCCOLLINEAR", "GCCOLLINEARE"],
    ),
    (
        "gcsymmetric",
        "Vincolo simmetrico",
        &["GCSYMMETRIC", "GCSIMMETRICO"],
    ),
    (
        "autoconstrain",
        "Vincoli automatici",
        &["AUTOCONSTRAIN", "AUTOVINCOLA", "AUTOVINCOLI"],
    ),
    (
        "dcaligned",
        "Vincolo dimensionale allineato",
        &["DCALIGNED", "DCALLINEATO", "DCLINEAR", "DCLINEARE"],
    ),
    (
        "dchorizontal",
        "Vincolo dimensionale orizzontale",
        &["DCHORIZONTAL", "DCORIZZONTALE"],
    ),
    (
        "dcvertical",
        "Vincolo dimensionale verticale",
        &["DCVERTICAL", "DCVERTICALE"],
    ),
    (
        "dcangular",
        "Vincolo dimensionale angolare",
        &["DCANGULAR", "DCANGOLARE"],
    ),
    (
        "dcradius",
        "Vincolo dimensionale raggio",
        &["DCRADIUS", "DCRAGGIO"],
    ),
    (
        "dcdiameter",
        "Vincolo dimensionale diametro",
        &["DCDIAMETER", "DCDIAMETRO"],
    ),
    (
        "dcedit",
        "Cambia il valore di un vincolo dimensionale",
        &[
            "PARAMETERS",
            "PARAMETRI",
            "PAR",
            "DCEDIT",
            "MODIFICAVINCOLO",
        ],
    ),
    // blocchi
    (
        "bedit",
        "Editor di blocchi",
        &[
            "BE",
            "BED",
            "BEDIT",
            "BLOCKEDIT",
            "EDITABLOCCO",
            "EDITORBLOCCHI",
            "MODIFICABLOCCO",
        ],
    ),
    (
        "bsave",
        "Salva blocco (editor di blocchi)",
        &["BSAVE", "SALVABLOCCO"],
    ),
    (
        "bsaveas",
        "Salva blocco con nome",
        &["BSAVEAS", "SALVABLOCCOCOME"],
    ),
    (
        "bclose",
        "Chiudi l'editor di blocchi",
        &["BC", "BCLOSE", "CHIUDIBLOCCO", "CHIUDIEDITOR", "ESCIBLOCCO"],
    ),
    (
        "bbase",
        "Punto base del blocco (editor)",
        &["BBASE", "PUNTOBASE", "BASEBLOCCO"],
    ),
    (
        "bparam",
        "Parametri del blocco dinamico (editor)",
        &["BPARAM", "BPARAMETER", "PARAMETRIDINAMICI"],
    ),
    (
        "bdynprop",
        "Proprietà dinamiche di un'istanza",
        &["BDYN", "PROPDIN", "PROPRIETADINAMICHE", "DYNPROP"],
    ),
    ("bcount", "Conta blocchi", &["BCOUNT", "CONTABLOCCHI"]),
    (
        "burst",
        "Spezza blocco (attributi come testi)",
        &["BURST", "SPEZZABLOCCO"],
    ),
    ("ncopy", "Copia annidata", &["NCOPY", "COPIANNIDATA"]),
    (
        "blkrepl",
        "Sostituisci blocco",
        &["BLOCKREPLACE", "SOSTITUISCIBLOCCO", "CAMBIABLOCCO"],
    ),
    ("brename", "Rinomina blocco", &["BRENAME", "RINOMINABLOCCO"]),
    (
        "bdelete",
        "Elimina blocco e istanze",
        &["BDELETE", "ELIMINABLOCCO"],
    ),
    (
        "bselect",
        "Seleziona le istanze di un blocco",
        &["BSELECT", "SELEZIONABLOCCHI"],
    ),
    (
        "blib",
        "Libreria di blocchi (cartella di DXF)",
        &[
            "BLIB",
            "LIBRERIA",
            "LIBRERIABLOCCHI",
            "SIMBOLI",
            "BLOCKLIB",
            "TOOLPALETTES",
            "TP",
        ],
    ),
    (
        "bmanager",
        "Gestione blocchi",
        &["BMANAGER", "BLOCCHI", "GESTIONEBLOCCHI", "BLOCKS"],
    ),
    (
        "surftri",
        "Superficie TIN da punti e polilinee 3D",
        &["SURFTRI", "SUPTRIANGOLI"],
    ),
    (
        "surfbordo",
        "Bordo della superficie",
        &["SURFBORDO", "SUPBORDO"],
    ),
    (
        "surflist",
        "Elenco delle superfici",
        &["SURFLIST", "SUPERFICI"],
    ),
    (
        "surfquota",
        "Quota sulla superficie",
        &["SURFQUOTA", "SUPQUOTA"],
    ),
    (
        "surfpend",
        "Pendenza sulla superficie",
        &["SURFPEND", "SUPPENDENZA"],
    ),
    (
        "surfsez",
        "Sezione della superficie lungo un percorso",
        &["SURFSEZ", "SUPSEZIONE"],
    ),
    (
        "surfdrap",
        "Drappeggia oggetti sulla superficie",
        &["SURFDRAP", "DRAPPEGGIA", "DRAPE"],
    ),
    ("zquota", "Imposta la quota Z", &["ZQUOTA", "QUOTAZ"]),
    (
        "zvert",
        "Tabella delle quote dei vertici",
        &["ZVERT", "TABELLAQUOTE"],
    ),
    (
        "zliv",
        "Livella le quote di una polilinea",
        &["ZLIV", "LIVELLA"],
    ),
    ("ztxt", "Quote dai testi vicini", &["ZTXT", "QUOTEDATESTO"]),
    ("zann", "Annota le quote", &["ZANN", "ANNOTAQUOTA"]),
    ("zfrec", "Frecce di pendenza", &["ZFREC", "FRECCEPENDENZA"]),
    ("zpend", "Pendenze dei tratti", &["ZPEND", "PENDENZE"]),
    (
        "ctgrid",
        "Griglia di coordinate",
        &["CTGRID", "GRIGLIACOORD"],
    ),
    (
        "ctcoord",
        "Disegna da elenco di coordinate",
        &["CTCOORD", "DACOORDINATE"],
    ),
    (
        "ctstablk",
        "Blocchi a progressiva",
        &["CTSTABLK", "STAZIONEBLOCCO"],
    ),
    (
        "ctstatxt",
        "Testi a progressiva",
        &["CTSTATXT", "STAZIONETESTO"],
    ),
    (
        "ctstaz",
        "Progressiva e scostamento di un punto",
        &["CTSTAZ", "STAZIONA", "STATION"],
    ),
    (
        "ctannpt",
        "Annota coordinate del punto",
        &["CTANNPT", "ANNOTAPUNTO"],
    ),
    (
        "ctdedup",
        "Togli vertici doppi",
        &["CTDEDUP", "PULISCIVERTICI"],
    ),
    ("ctchev", "Zebrature a chevron", &["CTCHEV", "CHEVRON"]),
    (
        "ctzebra",
        "Attraversamento pedonale",
        &["CTZEBRA", "ATTRAVERSAMENTO", "ZEBRA"],
    ),
    ("ctbike", "Pista ciclabile", &["CTBIKE", "PISTACICLABILE"]),
    (
        "scarpata",
        "Simbolo di scarpata",
        &["SCARPATA", "SLOPE", "TACCHE"],
    ),
    ("csvtxt", "Esporta testi in CSV", &["CSVTXT", "TESTICSV"]),
    ("csvpt", "Esporta punti in CSV", &["CSVPT", "PUNTICSV"]),
    (
        "csvpl",
        "Esporta polilinee in CSV",
        &["CSVPL", "POLILINEECSV"],
    ),
    (
        "csvha",
        "Esporta tratteggi in CSV",
        &["CSVHA", "TRATTEGGICSV"],
    ),
    (
        "csvblk",
        "Esporta blocchi in CSV",
        &["CSVBLK", "BLOCCHICSV"],
    ),
    (
        "veh",
        "Traiettoria di un veicolo",
        &["VEH", "TRAIETTORIA", "VEICOLO", "INGOMBRO", "SWEPT"],
    ),
    (
        "dimex",
        "Esporta stili di quota (.dim)",
        &["DIMEX", "ESPORTASTILIQUOTA"],
    ),
    (
        "dimim",
        "Importa stili di quota (.dim)",
        &["DIMIM", "IMPORTASTILIQUOTA"],
    ),
    (
        "pdfattach",
        "Inserisci PDF come sottoposto",
        &["PDFATTACH", "PDFIMPORT", "INSERISCIPDF", "ALLEGAPDF"],
    ),
    (
        "zoomin",
        "Zoom avanti (ingrandisci)",
        &["ZI", "ZOOMIN", "INGRANDISCI"],
    ),
    (
        "zoomout",
        "Zoom indietro (riduci)",
        &["ZO", "ZOOMOUT", "RIDUCI"],
    ),
    (
        "zoomprev",
        "Vista precedente",
        &["ZP", "ZOOMPREV", "VISTAPRECEDENTE"],
    ),
    (
        "zoomsel",
        "Zoom sugli oggetti selezionati",
        &["ZS", "ZOOMSEL", "ZOOMOGGETTI", "ZOOMOBJECT"],
    ),
    ("circle2", "Cerchio per 2 punti", &["C2", "CERCHIO2P"]),
    ("circle3", "Cerchio per 3 punti", &["C3", "CERCHIO3P"]),
    (
        "xor",
        "Esclusione di regioni (parti non in comune)",
        &["XOR", "ESCLUSIONE"],
    ),
    ("ucsg", "UCS globale", &["UCSG", "UCSW", "UCSGLOBALE"]),
    (
        "model",
        "Scheda Modello",
        &["MODEL", "MODELLO", "TILEMODE1"],
    ),
    (
        "layout",
        "Layout: nuovo, copia, rinomina, elimina, imposta",
        &["LO", "LAYOUT"],
    ),
    (
        "units",
        "Unità del disegno",
        &["UN", "UNITS", "UNITA", "UNITÀ", "DDUNITS"],
    ),
    (
        "lwdisplay",
        "Mostra o nasconde gli spessori di linea",
        &["LWDISPLAY", "LWD", "MOSTRASPESSORI"],
    ),
    (
        "scalavp",
        "Scala delle finestre di layout",
        &["SCALAVP", "VPSCALE", "SCALAFINESTRE"],
    ),
    (
        "scaladoc",
        "Scala tutto il disegno",
        &["SCALADIS", "SCALADISEGNO", "SCALEDRAWING"],
    ),
    (
        "cleanscreen",
        "Schermo pulito (Ctrl+0)",
        &[
            "CLEANSCREEN",
            "CLEANSCREENON",
            "CLEANSCREENOFF",
            "SCHERMOPULITO",
        ],
    ),
    (
        "dynmode",
        "Input dinamico (F12)",
        &["DYNMODE", "DINAMICO", "INPUTDINAMICO"],
    ),
    (
        "aliasedit",
        "Alias personali dei comandi",
        &["ALIASEDIT", "ALIAS", "ALIASPERSONALI", "PGP"],
    ),
    (
        "qatcust",
        "Personalizza la barra di accesso rapido",
        &["CUI", "QAT", "PERSONALIZZA", "BARRARAPIDA"],
    ),
    (
        "wscurrent",
        "Area di lavoro corrente",
        &["WSCURRENT", "AREALAVORO", "WORKSPACE", "AREADILAVORO"],
    ),
    (
        "wsclassic",
        "Area di lavoro classica",
        &["CLASSICA", "WSCLASSIC"],
    ),
    (
        "toolbar",
        "Barre degli strumenti",
        &["TOOLBAR", "TO", "-TOOLBAR", "BARRA", "BARRE"],
    ),
    (
        "ribbon",
        "Barra multifunzione",
        &["RIBBON", "MULTIFUNZIONE"],
    ),
    (
        "ribbonclose",
        "Chiude la barra multifunzione",
        &["RIBBONCLOSE", "CHIUDIMULTIFUNZIONE"],
    ),
    ("menubar", "Barra dei menu", &["MENUBAR", "BARRAMENU"]),
    (
        "box",
        "Parallelepipedo (solido 3D)",
        &["BOX", "PARALLELEPIPEDO", "PARAL"],
    ),
    ("wedge", "Cuneo (solido 3D)", &["WEDGE", "WE", "CUNEO"]),
    (
        "cylinder",
        "Cilindro (solido 3D)",
        &["CYLINDER", "CYL", "CILINDRO", "CIL"],
    ),
    ("cone", "Cono (solido 3D)", &["CONE", "CONO"]),
    ("sphere", "Sfera (solido 3D)", &["SPHERE", "SFERA"]),
    ("torus", "Toro (solido 3D)", &["TORUS", "TOR", "TORO"]),
    (
        "pyramid",
        "Piramide (solido 3D)",
        &["PYRAMID", "PYR", "PIRAMIDE"],
    ),
    (
        "extrude",
        "Estrudi un profilo chiuso",
        &["EXTRUDE", "EXT", "ESTRUDI", "ESTR"],
    ),
    (
        "revolve",
        "Rivoluzione di un profilo attorno a un asse",
        &["REVOLVE", "REV", "RIVOLUZIONE", "RIVOL"],
    ),
    (
        "slice",
        "Taglia i solidi con un piano",
        &["SLICE", "SL", "SEZIONA", "TAGLIASOLIDO"],
    ),
    (
        "section",
        "Sezione orizzontale dei solidi (regioni)",
        &["SECTION", "SEZIONE", "SEC"],
    ),
    (
        "massprop",
        "Proprietà fisiche dei solidi",
        &["MASSPROP", "PROPFIS", "VOLUME"],
    ),
    ("movez", "Sposta i solidi lungo Z", &["SPOSTAZ", "MOVEZ"]),
    (
        "rotate3d",
        "Ruota i solidi attorno a X, Y o Z",
        &["ROTATE3D", "3DROTATE", "3R", "RUOTA3D"],
    ),
    (
        "stlout",
        "Esporta i solidi in STL",
        &["STLOUT", "ESPORTASTL", "EXPORTSTL"],
    ),
    (
        "stlin",
        "Importa un file STL come solido",
        &["STLIN", "IMPORTASTL", "IMPORTSTL"],
    ),
    (
        "help",
        "Elenco dei comandi",
        &["?", "HELP", "COMANDI", "COMMANDS", "AIUTO"],
    ),
    ("quit", "Esci", &["QUIT", "EXIT", "ESCI", "CHIUDI"]),
];

/// Il nome interno di un comando dato quello digitato.
pub fn lookup(typed: &str) -> Option<&'static str> {
    let up = typed.trim().trim_start_matches('_').to_uppercase();
    if up.is_empty() {
        return None;
    }
    for (name, _, al) in COMMANDS {
        if al.iter().any(|a| *a == up) || name.eq_ignore_ascii_case(&up) {
            return Some(name);
        }
    }
    None
}

pub fn description(name: &str) -> &'static str {
    COMMANDS
        .iter()
        .find(|c| c.0 == name)
        .map(|c| c.1)
        .unwrap_or("")
}

/// Suggerimenti per un comando non riconosciuto (stessa iniziale, come fa GB-CAD).
pub fn suggest(typed: &str) -> Vec<&'static str> {
    let up = typed.trim().to_uppercase();
    let pre: String = up.chars().take(3).collect();
    let mut out: Vec<&'static str> = COMMANDS
        .iter()
        .flat_map(|c| c.2.iter().copied())
        .filter(|a| a.starts_with(&pre))
        .collect();
    out.sort();
    out.dedup();
    out.truncate(6);
    out
}
