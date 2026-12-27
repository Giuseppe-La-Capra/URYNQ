//! Builds AMD's RF data converter driver for the `rfdc` feature, with clang for any target.

fn main() {
    #[cfg(feature = "rfdc")]
    rfdc();
}

#[cfg(feature = "rfdc")]
fn rfdc() {
    println!("cargo:rerun-if-changed=rfdc");
    let mut build = cc::Build::new();
    build.compiler(std::env::var("URYNQ_CLANG").unwrap_or_else(|_| "clang".into()));
    // The C library of the target is not needed: `rfdc/include` declares the little the driver uses,
    // and Rust links the library.
    let resource = std::process::Command::new(build.get_compiler().path())
        .arg("-print-resource-dir")
        .output()
        .expect("the rfdc feature needs clang; set URYNQ_CLANG to use another than `clang`");
    let resource = String::from_utf8(resource.stdout).expect("a path").trim().to_owned();
    build
        .flag("-nostdinc")
        .flag("-isystem")
        .flag("rfdc/include")
        .flag("-isystem")
        .flag(format!("{resource}/include"))
        .include("rfdc/src")
        .include("rfdc")
        .define("__BAREMETAL__", None)
        .warnings(false)
        .file("rfdc/glue.c");
    for file in ["xrfdc", "xrfdc_ap", "xrfdc_clock", "xrfdc_dp", "xrfdc_mb", "xrfdc_mixer", "xrfdc_mts"] {
        build.file(format!("rfdc/src/{file}.c"));
    }
    build.compile("urynq_rfdc");
}
