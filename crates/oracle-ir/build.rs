//! Generate typed traversal once with the independently pinned type package.
#[allow(dead_code)]
#[path = "src/declarations.rs"]
mod declarations;
#[path = "src/frozen_schema_build.rs"]
mod frozen_schema_build;
#[path = "src/ir_schema/parse.rs"]
mod schema_parse;
#[allow(dead_code)]
#[path = "src/ir_schema/wire.rs"]
mod schema_wire;
#[path = "src/tree_build.rs"]
mod tree_build;
#[path = "src/visit_spec.rs"]
mod visit_spec;
/// The path `schema_parse` names its types by, as in the library.
mod ir_schema {
    pub use crate::schema_wire::{Fields, Schema, Ty, TypeDef};
}
fn main() {
    println!("cargo:rerun-if-changed=src/declarations.rs");
    for source in declarations::SOURCES {
        println!("cargo:rerun-if-changed={}", source.path);
    }
    println!("cargo:rerun-if-changed=src/vocabulary");
    println!("cargo:rerun-if-changed=src/ir_schema/parse.rs");
    println!("cargo:rerun-if-changed=src/ir_schema/wire.rs");
    println!("cargo:rerun-if-changed=src/visit_spec.rs");
    println!("cargo:rerun-if-changed=src/tree_build.rs");
    let source = declarations::traversal_text();
    let generated = format!(
        "{}\n{}",
        visit_spec::generate(&source),
        visit_spec::generate_mut(&source)
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo output"));
    std::fs::write(out.join("ir_visit.rs"), generated).expect("typed traversal");
    println!("cargo:rerun-if-changed=schema/history");
    frozen_schema_build::expand(&out).expect("frozen schema history");
    generate_schemas(&out.join("generated-schema")).expect("schema tables");
    std::fs::write(out.join("ir_tree.rs"), tree_conversions()).expect("tree conversions");
}

/// The module each declaration's public types are named from.
fn module_path(path: &str) -> String {
    let stem = path.trim_start_matches("src/").trim_end_matches(".rs");
    match stem.split_once('/') {
        Some(("vocabulary", _)) => "crate::vocabulary".into(),
        Some((parent, child)) => format!("crate::{parent}::{child}"),
        None => format!("crate::{stem}"),
    }
}

fn tree_conversions() -> String {
    let mut vocabulary: Vec<_> = std::fs::read_dir("src/vocabulary")
        .expect("vocabulary sources")
        .map(|entry| entry.expect("vocabulary source").path())
        .collect();
    vocabulary.sort();
    let mut files: Vec<(String, String)> = declarations::SOURCES
        .iter()
        .map(|source| (module_path(source.path), source.text.to_string()))
        .collect();
    for path in vocabulary {
        let text = std::fs::read_to_string(&path).expect("vocabulary source");
        files.push(("crate::vocabulary".into(), text));
    }
    let modules: Vec<_> = files
        .iter()
        .map(|(path, text)| tree_build::Module { path, text })
        .collect();
    tree_build::generate(&modules)
}

/// Read the declarations once here, so no build of the library parses Rust at run time.
fn generate_schemas(dir: &std::path::Path) -> Result<(), String> {
    let every: Vec<&str> = declarations::SOURCES
        .iter()
        .map(|source| source.text)
        .collect();
    let mut authoring = schema_parse::from_sources(&declarations::authoring_texts())?;
    schema_parse::serde_variant_names(&mut authoring, &every)?;
    let tables = [
        (
            "current.json",
            schema_parse::from_sources(&declarations::wire_texts())?,
        ),
        ("authoring.json", authoring),
        (
            "source-vocabulary.json",
            schema_parse::from_sources(&[declarations::SOURCE_VOCABULARY])?,
        ),
    ];
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (name, schema) in tables {
        // Sorted, so the same declarations always give the same bytes.
        let types: std::collections::BTreeMap<_, _> = schema.types.iter().collect();
        let json = serde_json::to_string(&serde_json::json!({ "types": types }))
            .map_err(|e| e.to_string())?;
        std::fs::write(dir.join(name), json).map_err(|e| e.to_string())?;
    }
    Ok(())
}
