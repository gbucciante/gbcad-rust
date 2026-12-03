#!/usr/bin/env bash
# Compila LibreDWG (GPL-3) come libreria statica in target/libredwg-build: la collega dentro
# GB-CAD il build.rs del crate gbcad-dwg (per questo GB-CAD è GPL-3). Mette anche gli strumenti
# dwg2dxf e dxf2dwg in dist/libredwg, utili solo alle versioni di GB-CAD compilate senza LibreDWG.
#
#   scripts/libredwg.sh            # versione predefinita
#   LIBREDWG_VER=0.13.3 scripts/libredwg.sh
#   LIBREDWG_HOST=x86_64-w64-mingw32 scripts/libredwg.sh   # per Windows, compilando da Linux
#       (va in target/libredwg-build-x86_64-w64-mingw32; poi LIBREDWG_DIR/LIBREDWG_SRC, vedi
#       scripts/pacchetto-windows.sh)
#
# Su Windows: lanciarlo dalla shell MINGW64 di MSYS2 (pacchetti mingw-w64-x86_64-gcc, make) e
# compilare GB-CAD con la toolchain Rust x86_64-pc-windows-gnu.
set -euo pipefail
VER="${LIBREDWG_VER:-0.13.3}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HOST="${LIBREDWG_HOST:-}"
WORK="$ROOT/target/libredwg-build${HOST:+-$HOST}"
DEST="$ROOT/dist/libredwg${HOST:+-$HOST}"
mkdir -p "$WORK" "$DEST/bin"
cd "$WORK"
if [ ! -f "libredwg-$VER.tar.xz" ]; then
  curl -fL -o "libredwg-$VER.tar.xz" "https://github.com/LibreDWG/libredwg/releases/download/$VER/libredwg-$VER.tar.xz"
fi
rm -rf "libredwg-$VER" && tar xf "libredwg-$VER.tar.xz"
cd "libredwg-$VER"
# correzioni di GB-CAD alla LibreDWG (scripts/libredwg-patch/*.patch, stessa licenza GPL-3)
for pf in "$ROOT"/scripts/libredwg-patch/*.patch; do
  [ -f "$pf" ] && patch -p1 -s < "$pf"
done
./configure ${HOST:+--host=$HOST} --disable-shared --enable-static --disable-bindings --disable-python --disable-docs \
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
Servono solo alle versioni di GB-CAD compilate senza LibreDWG integrata.
Sorgenti: https://github.com/LibreDWG/libredwg/releases/tag/$VER
TXT
echo "Pronto: libreria in $WORK/inst/lib (cargo build la collega), strumenti in $DEST"
