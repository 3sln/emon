use std::{env, fs, path::PathBuf};

// Staging vendors the same sources, so a published build needs only Cargo.
fn main() {
    let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let vendor = package.join("kin");
    let (generated, port, label) = if vendor.is_dir() {
        (vendor.clone(), vendor.join("port.rs"), vendor.join("label.rs"))
    } else {
        let root = package.join("../../..");
        (root.join("gen/rust/emon"), root.join("host/marks/port.rs"), root.join("host/rust/src/label.rs"))
    };
    let mut modules = String::from("#[allow(warnings)] mod emon {\n");
    for name in include_str!("kin-modules.txt").split_whitespace() {
        let path = generated.join(format!("{name}.rs")).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", path.display());
        modules.push_str(&format!("#[path = {path:?}] pub mod {name};\n"));
    }
    modules.push_str("}\n");
    for (name, path) in [("port", port), ("label", label)] {
        let path = path.canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", path.display());
        modules.push_str(&format!("#[allow(dead_code)] #[path = {path:?}] mod {name};\n"));
    }
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("marks_kin.rs"), modules).unwrap();
}
