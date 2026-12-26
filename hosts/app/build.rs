//! On Windows, the exe's icon and manifest (win/ravel.rc): the common controls' look, the screen's own pixels
fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        println!("cargo:rerun-if-changed=src/win/ravel.rc");
        println!("cargo:rerun-if-changed=src/win/ravel.manifest");
        println!("cargo:rerun-if-changed=src/win/ravel.ico");
        embed_resource::compile("src/win/ravel.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
