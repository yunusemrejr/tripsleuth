fn main() {
    let include = std::env::var_os("DEP_PLANTBENCH_INCLUDE")
        .expect("plantbench must supply its include directory");
    // The learning code calls the core, and a static linker resolves symbols
    // left to right: the library that uses comes before the one that provides.
    cc::Build::new()
        .cpp(true)
        .file("ml/tripsleuth_ml.cpp")
        .include(&include)
        .std("c++17")
        .warnings(true)
        .extra_warnings(true)
        .compile("tripsleuth_ml");
    cc::Build::new()
        .file("core/tripsleuth_core.c")
        .file("core/freeze.c")
        .file("core/noise.c")
        .include(include)
        .flag_if_supported("-std=c99")
        .warnings(true)
        .extra_warnings(true)
        .compile("tripsleuth_core");
    println!("cargo:rerun-if-changed=core");
    println!("cargo:rerun-if-changed=ml");
}
