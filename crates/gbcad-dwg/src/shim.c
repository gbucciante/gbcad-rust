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

/* DXF -> DWG nella versione chiesta: "r2000", "r2004", "r2007", "r2010", "r2013", "r2018"
   (da LibreDWG 0.14 si scrive anche il formato 2004+, dalla 0.15 il 2007). */
int gbdwg_dxf_to_dwg (const char *in, const char *out, const char *as, int do_free)
{
  Dwg_Data dwg;
  int err;
  Dwg_Version_Type ver = dwg_version_as (as && *as ? as : "r2000");
  if (ver == R_INVALID)
    return DWG_ERR_INVALIDDWG;
  memset (&dwg, 0, sizeof (Dwg_Data));
  dwg.opts = 0;
  dwg.header.version = ver;
  err = dxf_read_file (in, &dwg);
  if (err >= DWG_ERR_CRITICAL)
    {
      if (do_free)
        dwg_free (&dwg);
      return err;
    }
  /* come dxf2dwg --as: la versione d'uscita e' quella chiesta, quella d'origine resta del DXF */
  dwg.header.version = ver;
  if (dwg.header.from_version == R_INVALID)
    dwg.header.from_version = ver;
  remove (out);
  err |= dwg_write_file (out, &dwg);
  if (do_free)
    dwg_free (&dwg);
  return err;
}
