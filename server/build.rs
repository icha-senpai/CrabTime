fn main() {
    println!("cargo:rerun-if-env-changed=CRABTIME_SCHEMA_RS");
    if std::env::var_os("CARGO_FEATURE_BROWSER_SCHEMA").is_none() {
        return;
    }
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("schema.rs");
    if let Some(source) = std::env::var_os("CRABTIME_SCHEMA_RS") {
        println!(
            "cargo:rerun-if-changed={}",
            std::path::Path::new(&source).display()
        );
        std::fs::copy(source, output).expect("copy reviewed schema input");
    } else {
        std::fs::write(output, "pub(super) const SOURCES: &[super::Source] = &[];")
            .expect("write empty schema catalog");
    }
}
