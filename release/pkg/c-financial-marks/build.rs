use std::{env, fs, path::PathBuf};

use emon_financial_marks::FinancialEmbedding;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=EMON_FINANCIAL_PACK_DIR");
    if env::var_os("CARGO_FEATURE_BUNDLED_PACK").is_none() {
        return;
    }

    let pack = PathBuf::from(env::var_os("EMON_FINANCIAL_PACK_DIR").expect(
        "set EMON_FINANCIAL_PACK_DIR to the shared model directory for a bundled-pack build",
    ));
    let manifest = pack.join("manifest.json");
    let weights = pack.join("weights.i8");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", weights.display());
    let manifest = fs::read(&manifest).expect("reading the bundled financial mark manifest");
    let weights = fs::read(&weights).expect("reading the bundled financial mark weights");
    assert!(
        manifest.len() + weights.len() <= 100_000,
        "financial embedding exceeds 100 KB"
    );
    FinancialEmbedding::load(&manifest, &weights)
        .expect("validating the bundled financial embedding");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    fs::write(out.join("manifest.json"), manifest).expect("embedding the financial mark manifest");
    fs::write(out.join("weights.i8"), weights).expect("embedding the financial mark weights");
}
