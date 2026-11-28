#!/usr/bin/env bash
# Compila gli strumenti dwg2dxf e dxf2dwg di LibreDWG (GPL-3) e li mette in dist/libredwg/,
# da copiare accanto all'eseguibile gbcad: GB-CAD li trova da solo e li avvia come programmi
# separati, quindi la licenza GPL resta a quegli strumenti e non si estende a GB-CAD.
#
#   scripts/libredwg.sh            # versione predefinita
#   LIBREDWG_VER=0.13.3 scripts/libredwg.sh
#
# Su Windows: usare MSYS2 (pacchetti mingw-w64 gcc, make) con lo stesso script, oppure lo zip
# win64 pubblicato fra le release di LibreDWG, copiando dwg2dxf.exe, dxf2dwg.exe e le DLL in
# libredwg\bin accanto a gbcad.exe.
set -euo pipefail
VER="${LIBREDWG_VER:-0.13.3}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/target/libredwg-build"
DEST="$ROOT/dist/libredwg"
mkdir -p "$WORK" "$DEST/bin"
cd "$WORK"
if [ ! -f "libredwg-$VER.tar.xz" ]; then
  curl -fL -o "libredwg-$VER.tar.xz" "https://github.com/LibreDWG/libredwg/releases/download/$VER/libredwg-$VER.tar.xz"
fi
rm -rf "libredwg-$VER" && tar xf "libredwg-$VER.tar.xz"
cd "libredwg-$VER"
./configure --disable-shared --enable-static --disable-bindings --disable-python --disable-docs \
  --prefix="$WORK/inst" > ../configure.log
make -j"$(nproc 2>/dev/null || echo 4)" > ../make.log
make install > ../install.log
for t in dwg2dxf dxf2dwg; do
  cp "$WORK/inst/bin/$t"* "$DEST/bin/"
done
strip "$DEST/bin/"* 2>/dev/null || true
cp COPYING "$DEST/COPYING"
cat > "$DEST/LEGGIMI.txt" <<TXT
Strumenti LibreDWG $VER (https://www.gnu.org/software/libredwg/), licenza GPL-3 (vedi COPYING).
GB-CAD li usa come programmi esterni per aprire e salvare i file DWG.
Sorgenti: https://github.com/LibreDWG/libredwg/releases/tag/$VER
TXT
echo "Pronto: $DEST (copiare la cartella libredwg accanto a gbcad)"
