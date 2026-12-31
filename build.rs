fn main() {
    println!("cargo:rerun-if-changed=engine/include/vectordraw_engine.h");
    println!("cargo:rerun-if-changed=engine/src/vectordraw_engine.cpp");

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .file("engine/src/vectordraw_engine.cpp")
        .include("engine/include");

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        build.flag("/std:c++17");
    } else {
        build.flag("-std=c++17");
    }

    build.compile("vectordraw_engine");
}
