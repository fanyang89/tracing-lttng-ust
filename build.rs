fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        panic!(
            "LTTng-UST requires a Linux target, got {}",
            std::env::var("TARGET").unwrap()
        );
    }
    println!("cargo:rerun-if-changed=native/provider.c");
    println!("cargo:rerun-if-changed=native/rust_tracing.h");
    let mut config = pkg_config::Config::new();
    config.atleast_version("2.14").statik(false);
    let ust = config
        .cargo_metadata(false)
        .probe("lttng-ust")
        .expect("install lttng-ust >= 2.14 development files");
    cc::Build::new()
        .include("native")
        .includes(ust.include_paths)
        .file("native/provider.c")
        .compile("rust_tracing");
    // Emit the full pkg-config linker flags after the archive that needs them.
    config.cargo_metadata(true).probe("lttng-ust").unwrap();
}
