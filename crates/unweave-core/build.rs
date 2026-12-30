//! Builds the time stretcher, which is C++. See vendor/signalsmith.

fn main() {
    #[cfg(feature = "stretch")]
    {
        println!("cargo::rerun-if-changed=vendor");
        cc::Build::new()
            .cpp(true)
            .std("c++14")
            .file("vendor/stretch.cpp")
            .include("vendor/signalsmith")
            // Its speed matters while playing, also in a debug build.
            .opt_level(2)
            .define("_USE_MATH_DEFINES", None)
            .flag_if_supported("/EHsc")
            .warnings(false)
            .compile("unweave_stretch");
    }
}
