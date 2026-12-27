//! Builds AMD's C drivers for the `rfdc` and `hdmi` features, with clang for any target.

fn main() {
    #[cfg(feature = "rfdc")]
    rfdc();
    #[cfg(feature = "hdmi")]
    hdmi();
}

/// A clang build that needs no C library of the target: `<dir>/include` declares the little the
/// driver uses, and Rust links the library.
#[cfg(any(feature = "rfdc", feature = "hdmi"))]
fn clang(dir: &str) -> cc::Build {
    println!("cargo:rerun-if-changed={dir}");
    println!("cargo:rerun-if-env-changed=URYNQ_CLANG");
    let mut build = cc::Build::new();
    build.compiler(std::env::var("URYNQ_CLANG").unwrap_or_else(|_| "clang".into()));
    let resource = std::process::Command::new(build.get_compiler().path())
        .arg("-print-resource-dir")
        .output()
        .expect("the rfdc and hdmi features need clang; set URYNQ_CLANG to use another than `clang`");
    let resource = String::from_utf8(resource.stdout).expect("a path").trim().to_owned();
    build
        .flag("-nostdinc")
        .flag("-isystem")
        .flag(format!("{dir}/include"))
        .flag("-isystem")
        .flag(format!("{resource}/include"))
        .warnings(false);
    build
}

#[cfg(feature = "rfdc")]
fn rfdc() {
    let mut build = clang("rfdc");
    build.include("rfdc/src").include("rfdc").define("__BAREMETAL__", None).file("rfdc/glue.c");
    for file in ["xrfdc", "xrfdc_ap", "xrfdc_clock", "xrfdc_dp", "xrfdc_mb", "xrfdc_mixer", "xrfdc_mts"] {
        build.file(format!("rfdc/src/{file}.c"));
    }
    build.compile("urynq_rfdc");
}

#[cfg(feature = "hdmi")]
fn hdmi() {
    let mut build = clang("hdmi");
    build.file("hdmi/glue.c").file("hdmi/pynq/hdmi_functions.c");
    let drivers: [(&str, &[&str]); 8] = [
        ("v_hdmi_common", &["xv_hdmic", "xv_hdmic_vsif"]),
        ("v_hdmirxss", &["xv_hdmirxss", "xv_hdmirxss_coreinit", "xv_hdmirxss_log", "xv_hdmirxss_sinit"]),
        ("v_hdmirx", &["xv_hdmirx", "xv_hdmirx_intr", "xv_hdmirx_sinit"]),
        ("v_hdmitxss", &["xv_hdmitxss", "xv_hdmitxss_coreinit", "xv_hdmitxss_log", "xv_hdmitxss_sinit"]),
        ("v_hdmitx", &["xv_hdmitx", "xv_hdmitx_intr", "xv_hdmitx_sinit", "xv_hdmitx_vsif"]),
        ("video_common", &["xvidc", "xvidc_edid", "xvidc_timings_table"]),
        (
            "vphy",
            &[
                "xvphy",
                "xvphy_gthe4",
                "xvphy_hdmi",
                "xvphy_hdmi_intr",
                "xvphy_i",
                "xvphy_intr",
                "xvphy_log",
                "xvphy_mmcme4",
                "xvphy_sinit",
            ],
        ),
        ("vtc", &["xvtc", "xvtc_sinit"]),
    ];
    build.include("hdmi/src/bsp");
    for (driver, files) in drivers {
        build.include(format!("hdmi/src/{driver}"));
        for file in files {
            build.file(format!("hdmi/src/{driver}/{file}.c"));
        }
    }
    build.compile("urynq_hdmi");
}
