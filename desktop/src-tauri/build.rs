fn main() {
    println!("cargo:rustc-check-cfg=cfg(freefall_packaged_opencode)");
    println!("cargo:rerun-if-env-changed=FREEFALL_OPENCODE_MANIFEST");
    if (matches!(std::env::var("CARGO_CFG_TARGET_OS").as_deref(),Ok("linux")|Ok("windows")) && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref()==Ok("x86_64")) || (std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("macos") && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref()==Ok("aarch64")) {
        if let Some(path)=std::env::var_os("FREEFALL_OPENCODE_MANIFEST") {
            let path=std::path::PathBuf::from(path).canonicalize().expect("Verified companion manifest missing");
            let root=std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("resources/opencode-companion").canonicalize().expect("Verified companion resource missing");
            assert!(path.is_file()&&!path.starts_with(&root),"Companion manifest must be outside its resource tree");
            println!("cargo:rerun-if-changed={}",path.display());
            println!("cargo:rustc-cfg=freefall_packaged_opencode");
            println!("cargo:rustc-env=FREEFALL_OPENCODE_MANIFEST={}",path.display());
            println!("cargo:rustc-env=FREEFALL_OPENCODE_RESOURCE={}",root.display());
        }
    }
    tauri_build::build()
}
