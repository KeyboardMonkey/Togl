fn main() {
    println!("cargo:rerun-if-changed=assets/togl.rc");
    println!("cargo:rerun-if-changed=assets/togl.ico");
    println!("cargo:rerun-if-changed=assets/togl.manifest");

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Windows resolves the DLLs Togl imports from System32 only, so a file
        // planted beside the exe is never loaded.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // No build time or build path ends up in the exe.
        println!("cargo:rustc-link-arg-bins=/Brepro");
        println!("cargo:rustc-link-arg-bins=/PDBALTPATH:%_PDB%");
    }

    let result = embed_resource::compile("assets/togl.rc", embed_resource::NONE);
    if cfg!(windows) {
        // A native build must carry the icon and the manifest.
        result.manifest_required().unwrap();
    } else {
        result.manifest_optional().unwrap();
    }
}
