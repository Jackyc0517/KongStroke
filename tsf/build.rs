fn main() {
    let resource = "assets/brand-v2/KongStroke-res.obj";
    println!("cargo:rerun-if-changed={resource}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
    {
        let path = std::path::Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(resource);
        assert!(path.is_file(), "Missing native branding resource: {}", path.display());
        println!("cargo:rustc-link-arg-cdylib={}", path.display());
    }
}
