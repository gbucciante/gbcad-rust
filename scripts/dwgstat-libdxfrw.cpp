// Lettore indipendente per scripts/prova-dwg.py (DWG_LETTORE): apre un DWG con libdxfrw (LibreCAD)
// e stampa una riga JSON come dxfstat: oggetti per tipo in modello e carta, layer, blocchi.
// Compilazione: g++ -std=c++17 -O1 -I libdxfrw/src -I libdxfrw/dwg2dxf scripts/dwgstat-libdxfrw.cpp
//   libdxfrw/dwg2dxf/dx_iface.cpp -L libdxfrw/build -ldxfrw -o dwgstat
#include <cstdio>
#include <map>
#include <string>
#include <algorithm>
#include "dx_iface.h"
#include "dx_data.h"

static const char *tname(DRW::ETYPE t) {
    switch (t) {
    case DRW::E3DFACE: return "3DFACE"; case DRW::E3DSOLID: return "3DSOLID"; case DRW::ARC: return "ARC";
    case DRW::CIRCLE: return "CIRCLE"; case DRW::DIMENSION: case DRW::DIMALIGNED: case DRW::DIMLINEAR:
    case DRW::DIMRADIAL: case DRW::DIMDIAMETRIC: case DRW::DIMANGULAR: case DRW::DIMANGULAR3P:
    case DRW::DIMORDINATE: case DRW::DIMARC: return "DIMENSION";
    case DRW::ELLIPSE: return "ELLIPSE"; case DRW::HATCH: return "HATCH"; case DRW::IMAGE: return "IMAGE";
    case DRW::INSERT: return "INSERT"; case DRW::LEADER: return "LEADER"; case DRW::LINE: return "LINE";
    case DRW::LWPOLYLINE: return "LWPOLYLINE"; case DRW::MTEXT: return "MTEXT"; case DRW::POINT: return "POINT";
    case DRW::POLYLINE: return "POLYLINE"; case DRW::RAY: return "RAY"; case DRW::SOLID: return "SOLID";
    case DRW::SPLINE: return "SPLINE"; case DRW::TEXT: return "TEXT"; case DRW::DXF_TRACE: return "TRACE";
    case DRW::VIEWPORT: return "VIEWPORT"; case DRW::XLINE: return "XLINE"; case DRW::MLINE: return "MLINE";
    case DRW::ATTDEF: return "ATTDEF"; case DRW::REGION: return "REGION"; case DRW::TOLERANCE: return "TOLERANCE";
    default: return "ALTRO";
    }
}

static std::string js(const std::map<std::string, int> &m) {
    std::string s = "{";
    for (auto &kv : m) { if (s.size() > 1) s += ","; s += "\"" + kv.first + "\":" + std::to_string(kv.second); }
    return s + "}";
}

static std::string esc(const std::string &v) {
    std::string o;
    for (char c : v) { if (c == '"' || c == '\\') o += '\\'; if ((unsigned char)c >= 32) o += c; }
    return o;
}

int main(int argc, char **argv) {
    if (argc < 2) { std::fprintf(stderr, "uso: dwgstat file.dwg\n"); return 2; }
    dx_data d;
    dx_iface in;
    if (!in.fileImport(argv[1], &d, false)) { std::printf("{\"errore\":\"libdxfrw non legge il file\"}\n"); return 1; }
    std::map<std::string, int> model, paper;
    int nblk = 0;
    auto add = [](std::map<std::string, int> &m, const std::list<DRW_Entity *> &l) { for (auto *e : l) m[tname(e->eType)]++; };
    add(model, d.mBlock->ent);
    for (auto *b : d.blocks) {
        std::string n = b->name;
        std::transform(n.begin(), n.end(), n.begin(), ::toupper);
        if (n == "*MODEL_SPACE") add(model, b->ent);
        else if (n.rfind("*PAPER_SPACE", 0) == 0) add(paper, b->ent);
        else nblk++;
    }
    std::string layers;
    for (auto &l : d.layers) { if (!layers.empty()) layers += ","; layers += "\"" + esc(l.name) + "\""; }
    std::printf("{\"modello\":%s,\"carta\":%s,\"blocchi\":%d,\"nomi_layer\":[%s]}\n", js(model).c_str(), js(paper).c_str(), nblk, layers.c_str());
    return 0;
}
