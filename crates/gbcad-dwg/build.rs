//! Collega LibreDWG se la trova: LIBREDWG_DIR (cartella d'installazione con lib/ e include/) e
//! LIBREDWG_SRC (sorgenti già configurati, per gli header interni), oppure quello che prepara
//! `scripts/libredwg.sh` in target/libredwg-build. Se non c'è, GB-CAD si compila lo stesso e per i
//! DWG usa ODA File Converter o gli strumenti esterni: `gbcad_dwg::linked()` lo dice.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(libredwg)");
    println!("cargo:rerun-if-env-changed=LIBREDWG_DIR");
    println!("cargo:rerun-if-env-changed=LIBREDWG_SRC");
    println!("cargo:rerun-if-env-changed=GBCAD_NO_LIBREDWG");
    println!("cargo:rerun-if-changed=src/shim.c");
    if std::env::var_os("GBCAD_NO_LIBREDWG").is_some() {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ws = manifest.parent().and_then(Path::parent).unwrap().to_path_buf();
    let build = ws.join("target").join("libredwg-build");
    let inst = std::env::var_os("LIBREDWG_DIR").map(PathBuf::from).unwrap_or_else(|| build.join("inst"));
    let src = std::env::var_os("LIBREDWG_SRC").map(PathBuf::from).or_else(|| newest_src(&build));
    let lib_dir = inst.join("lib");
    let has_lib = ["libredwg.a", "redwg.lib", "libredwg.dll.a"].iter().any(|f| lib_dir.join(f).is_file());
    // se manca, si ricontrolla a ogni compilazione (dopo scripts/libredwg.sh la si trova)
    println!("cargo:rerun-if-changed={}", lib_dir.display());
    let Some(src) = src.filter(|s| s.join("src").join("out_dxf.h").is_file() && s.join("src").join("config.h").is_file()) else {
        println!("cargo:warning=LibreDWG non trovata: GB-CAD userà ODA File Converter o gli strumenti esterni per i DWG (vedi scripts/libredwg.sh)");
        return;
    };
    if !has_lib {
        println!("cargo:warning=LibreDWG: manca la libreria in {}", lib_dir.display());
        return;
    }
    let ver = src.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("libredwg-")).unwrap_or("?").to_string();
    for f in ["libredwg.a", "redwg.lib"] {
        println!("cargo:rerun-if-changed={}", lib_dir.join(f).display());
    }
    cc::Build::new()
        .file("src/shim.c")
        .include(src.join("include"))
        .include(src.join("src"))
        .define("GBDWG_VER", Some(format!("\"{ver}\"").as_str()))
        .warnings(false)
        .compile("gbdwgshim");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=redwg");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target != "windows" {
        println!("cargo:rustc-link-lib=m");
    }
    if target == "windows" {
        // con MinGW LibreDWG usa anche iconv se c'era al momento della compilazione
        for l in ["iconv"] {
            if lib_dir.join(format!("lib{l}.a")).is_file() {
                println!("cargo:rustc-link-lib=static={l}");
            }
        }
    }
    println!("cargo:rustc-cfg=libredwg");
    println!("cargo:rustc-env=GBCAD_LIBREDWG_VER={ver}");
}

/// La cartella dei sorgenti di LibreDWG più recente in target/libredwg-build.
fn newest_src(build: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(build).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("libredwg-"))).collect();
    v.sort();
    v.pop()
}
