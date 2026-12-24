//! Compiles the Blood trial's own spinner, unchanged, so that both sides turn the same layer.
fn main() {
    let native = "../../../spikes/screen/native";
    cc::Build::new()
        .files([format!("{native}/spinner.m"), "src/window.m".to_owned()])
        .include(native)
        .flag("-fobjc-arc")
        .compile("spinner");
    // cc names only the environment, and cargo then looks at nothing else.
    println!("cargo::rerun-if-changed=src/window.m");
    println!("cargo::rerun-if-changed={native}");
    for framework in ["AppKit", "QuartzCore"] {
        println!("cargo::rustc-link-lib=framework={framework}");
    }
}
