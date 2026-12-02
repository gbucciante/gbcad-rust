#!/usr/bin/env bash
# Pacchetti di GB-CAD per Windows x64, compilando da Linux:
#   - GB-CAD-Rust-<data>-<commit>-Windows-x64.msi   installer (menu Start, desktop, file .dwg e .dxf)
#   - GB-CAD-Rust-<data>-<commit>-Windows-x64.zip   la stessa cosa senza installazione
# Servono: mingw-w64, msitools (wixl), il target Rust x86_64-pc-windows-gnu
#   apt install mingw-w64 msitools && rustup target add x86_64-pc-windows-gnu
# LibreDWG per Windows si compila la prima volta (scripts/libredwg.sh con LIBREDWG_HOST).
#
#   scripts/pacchetto-windows.sh [CARTELLA_DI_USCITA]      (predefinita: target/pacchetti)
#
# Su Windows lo stesso installer si fa con WiX 3:
#   candle -dVersion=0.1.0 -dSrcDir=... -dIcoFile=... -arch x64 packaging\windows\gbcad.wxs
#   light -o GB-CAD.msi gbcad.wixobj
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/target/pacchetti}"
HOST=x86_64-w64-mingw32
TARGET=x86_64-pc-windows-gnu
LIBDIR="$ROOT/target/libredwg-build-$HOST"
cd "$ROOT"

if [ ! -f "$LIBDIR/inst/lib/libredwg.a" ]; then
  LIBREDWG_HOST=$HOST scripts/libredwg.sh
fi
SRC_DIR="$(ls -d "$LIBDIR"/libredwg-*/ | head -1)"
LIBREDWG_DIR="$LIBDIR/inst" LIBREDWG_SRC="$SRC_DIR" cargo build --release -p gbcad-app --target $TARGET
EXE="$ROOT/target/$TARGET/release/gbcad.exe"

COMMIT="$(git rev-parse --short HEAD)"
DATE="$(date +%Y-%m-%d)"
# versione MSI: maggiore.minore del programma, poi i giorni dal 1/1/2026 (ogni giorno una più nuova)
VER="$(sed -n 's/^version = "\([0-9]*\)\.\([0-9]*\)\..*/\1.\2/p' Cargo.toml | head -1)"
DAYS=$(( ( $(date +%s) - $(date -d 2026-01-01 +%s) ) / 86400 ))
MSIVER="$VER.$DAYS"

STAGE="$ROOT/target/pacchetto-windows/GB-CAD"
rm -rf "$ROOT/target/pacchetto-windows" && mkdir -p "$STAGE/esempi" "$OUT"
cp "$EXE" "$STAGE/gbcad.exe"
x86_64-w64-mingw32-strip "$STAGE/gbcad.exe" 2>/dev/null || true
cp LICENSE "$STAGE/LICENSE"
cp README.md "$STAGE/README.md"
cp "$SRC_DIR/COPYING" "$STAGE/LibreDWG-COPYING.txt"
cp esempi/* "$STAGE/esempi/" 2>/dev/null || true
LIBVER="$(basename "$SRC_DIR" | sed 's/libredwg-//')"
cat > "$STAGE/LEGGIMI.txt" <<TXT
GB-CAD Rust - versione $DATE-$COMMIT ($(date +%d/%m/%Y))

Installazione: doppio clic su GB-CAD-Rust-$DATE-$COMMIT-Windows-x64.msi. GB-CAD va in
C:\\Program Files\\GB-CAD, con il collegamento nel menu Start e sul desktop, e i file .dwg e .dxf
si aprono con un doppio clic. Si disinstalla da Impostazioni > App.
Senza installare: dallo zip, doppio clic su gbcad.exe.
Se compare "PC protetto da Windows": "Ulteriori informazioni" e poi "Esegui comunque".
I DWG si aprono e si salvano direttamente (LibreDWG è dentro il programma).
In esempi\\ ci sono disegni DXF, uno script LISP e una macro VBA di prova.

Licenza: GNU GPL v3 (file LICENSE), perché il programma contiene LibreDWG $LIBVER.
Sorgenti di GB-CAD: https://github.com/gbucciante/gbcad-rust (commit $COMMIT)
Sorgenti di LibreDWG: https://github.com/LibreDWG/libredwg/releases/tag/$LIBVER
(con le correzioni di GB-CAD in scripts/libredwg-patch)
TXT
# a capo di Windows per i file di testo
for f in LEGGIMI.txt LICENSE LibreDWG-COPYING.txt; do sed -i 's/\r*$/\r/' "$STAGE/$f"; done

# gli esempi nell'installer: un componente per file
WXS="$ROOT/target/pacchetto-windows/gbcad.wxs"
COMP="" REFS="" i=0
for f in "$STAGE"/esempi/*; do
  [ -f "$f" ] || continue
  i=$((i + 1))
  n="$(basename "$f")"
  g="$(printf 'd5a1f3c4-6a0e-4a3e-9b52-%012x' $((0x1f7f2f0e7b00 + i)))"
  COMP+="      <Component Id=\"Esempio$i\" Guid=\"$g\" Win64=\"yes\"><File Id=\"Esempio$i\" Name=\"$n\" Source=\"\$(var.SrcDir)/esempi/$n\" KeyPath=\"yes\" /></Component>\n"
  REFS+="      <ComponentRef Id=\"Esempio$i\" />\n"
done
python3 - "$ROOT/packaging/windows/gbcad.wxs" "$WXS" "$COMP" "$REFS" <<'PY'
import sys
s = open(sys.argv[1], encoding="utf-8").read()
comp, refs = sys.argv[3].replace("\\n", "\n"), sys.argv[4].replace("\\n", "\n")
s = s.replace("    <!--ESEMPI-->", '    <DirectoryRef Id="EsempiDir">\n' + comp + "    </DirectoryRef>" if comp else "")
s = s.replace("      <!--ESEMPI_REF-->", refs.rstrip("\n"))
open(sys.argv[2], "w", encoding="utf-8").write(s)
PY
MSI="$OUT/GB-CAD-Rust-$DATE-$COMMIT-Windows-x64.msi"
# wixl non conosce le condizioni dei componenti e le ricerche del valore predefinito nel
# registro: si tolgono qui e si scrivono dopo nelle tabelle dell'MSI (Component, RegLocator)
grep -v "<Condition>" "$WXS" > "$WXS.wixl"
wixl -a x64 -D Version="$MSIVER" -D SrcDir="$STAGE" -D IcoFile="$ROOT/crates/gbcad-app/assets/gbcad.ico" -o "$MSI" "$WXS.wixl" 2> >(grep -v "reg_locator_add\|^$" >&2)
for x in "Dwg .dwg" "Dxf .dxf"; do
  set -- $x
  msibuild "$MSI" -q "INSERT INTO \`RegLocator\` (\`Signature_\`, \`Root\`, \`Key\`, \`Name\`, \`Type\`) VALUES ('Cerca$1', 0, '$2', '', 18)"
  msibuild "$MSI" -q "UPDATE \`Component\` SET \`Condition\` = 'NOT ${1^^}_ESISTENTE' WHERE \`Component\` = 'Predefinito$1'"
done
ZIP="$OUT/GB-CAD-Rust-$DATE-$COMMIT-Windows-x64.zip"
rm -f "$ZIP"
(cd "$ROOT/target/pacchetto-windows" && zip -qr9 "$ZIP" GB-CAD)
echo "Pronti: $MSI (versione $MSIVER) e $ZIP"
