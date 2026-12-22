fn main() {
    println!("cargo:rerun-if-changed=res/mismari.rc");
    println!("cargo:rerun-if-changed=../../data/mismari.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("res/mismari.rc", embed_resource::NONE);
    }
}
