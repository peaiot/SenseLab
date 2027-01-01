use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir.parent().unwrap().parent().unwrap();
    let common = root.join("common");
    let sdk = root.join("clients/sdk");
    println!("cargo:rerun-if-changed={}", sdk.display());
    let shim = manifest_dir.join("c_shim/senselab_ffi.c");

    println!("cargo:rerun-if-changed={}", shim.display());
    println!("cargo:rerun-if-changed={}", common.display());

    let mut build = cc::Build::new();
    build
        .std("c17")
        .include(common.join("include"))
        .flag_if_supported("-Wall")
        .flag_if_supported("-Wextra")
        .flag_if_supported("-Werror")
        .include(sdk.join("include"))
        .file(sdk.join("replay.c"))
        .file(sdk.join("protocol.c"))
        .file(&shim);

    for name in [
        "ble",
        "codec",
        "crc16",
        "modbus_rtu",
        "pkg_format",
        "plan",
        "sha256",
        "sku",
        "stats",
        "status",
    ] {
        build.file(common.join("src").join(format!("{name}.c")));
    }

    let mono = root.join("third_party/monocypher");
    println!("cargo:rerun-if-changed={}", mono.display());
    build.file(mono.join("monocypher.c"));
    build.compile("senselab_core_ffi");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "linux" {
        println!("cargo:rustc-link-lib=m");
    }
}
