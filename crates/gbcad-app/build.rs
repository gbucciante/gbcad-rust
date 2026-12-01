//! Su Windows mette l'icona di GB-CAD (assets/gbcad.ico) dentro gbcad.exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/gbcad.rc");
    println!("cargo:rerun-if-changed=assets/gbcad.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/gbcad.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
