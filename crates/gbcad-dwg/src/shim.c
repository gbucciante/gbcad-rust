/* Ponte fra GB-CAD e LibreDWG (GPL-3): le stesse operazioni di dwg2dxf e dxf2dwg, come funzioni. */
#include <stdio.h>
#include <string.h>
#include "dwg.h"
#include "bits.h"
#include "out_dxf.h"

const char *gbdwg_version (void) { return GBDWG_VER; }

/* DWG -> DXF. Ritorna il codice d'errore di LibreDWG (>= 128 = grave). */
int gbdwg_dwg_to_dxf (const char *in, const char *out, int do_free)
{
  Dwg_Data dwg;
  Bit_Chain dat;
  int err;
  memset (&dwg, 0, sizeof (Dwg_Data));
  memset (&dat, 0, sizeof (Bit_Chain));
  dwg.opts = 0;
  err = dwg_read_file (in, &dwg);
  if (err >= DWG_ERR_CRITICAL)
    {
      if (do_free)
        dwg_free (&dwg);
      return err;
    }
  dat.version = dwg.header.version;
  dat.from_version = dwg.header.from_version;
  dat.fh = fopen (out, "wb");
  if (!dat.fh)
    {
      if (do_free)
        dwg_free (&dwg);
      return DWG_ERR_IOERROR;
    }
  err |= dwg_write_dxf (&dat, &dwg);
  fclose (dat.fh);
  if (do_free)
    dwg_free (&dwg);
  return err;
}

/* DXF -> DWG (LibreDWG scrive bene fino ad AutoCAD 2000). */
int gbdwg_dxf_to_dwg (const char *in, const char *out, int do_free)
{
  Dwg_Data dwg;
  int err;
  memset (&dwg, 0, sizeof (Dwg_Data));
  dwg.opts = 0;
  dwg.header.version = R_2000;
  err = dxf_read_file (in, &dwg);
  if (err >= DWG_ERR_CRITICAL)
    {
      if (do_free)
        dwg_free (&dwg);
      return err;
    }
  if (dwg.header.from_version < R_13b1 || dwg.header.from_version >= R_2004)
    dwg.header.version = R_2000;
  if (dwg.header.from_version == R_INVALID)
    dwg.header.from_version = dwg.header.version;
  if (dwg.header.version == R_INVALID)
    dwg.header.version = dwg.header.from_version;
  remove (out);
  err |= dwg_write_file (out, &dwg);
  if (do_free)
    dwg_free (&dwg);
  return err;
}
