//! Exports the generated contract artefacts.
//!
//! `ts-rs` and `schemars` both generate through a test rather than a build
//! script, which keeps generated output out of the crate's compile graph. The
//! cost is that nothing runs unless a test runs, so this file makes the export
//! explicit and gives it a single place to fail loudly.
//!
//! Three representations come out of the twelve Rust types:
//!
//! ```text
//!                 ┌──> platform/contract-trial/generated/trial-v1.schema.json
//! Rust contract ─┼──> platform/contract-trial/generated/trial.ts
//!     types      │
//!                 └──> JSON, on the wire, via serde
//! ```
//!
//! The OpenAPI document is *not* in that list.
//! `boundary-trial/openapi/trial-v1.json` remains the pre-existing public
//! contract and is compared against the schema by
//! `boundary-trial/tests/contract_parity.rs`.

use std::fs;
use std::path::PathBuf;

use bij_contract_trial::export::{exported_schemas, exported_typescript};

fn generated_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("generated")
}

/// Write every JSON Schema and TypeScript artefact.
///
/// Run deliberately rather than as a side effect of the test suite, because it
/// writes files:
///
/// ```text
/// cargo test -p bij-contract-trial -- --ignored export_generated_artefacts
/// ```
#[test]
#[ignore = "writes generated artefacts; run deliberately"]
fn export_generated_artefacts() {
    let dir = generated_dir();
    fs::create_dir_all(&dir).expect("generated directory is creatable");

    let schemas = exported_schemas();
    let mut definitions = serde_json::Map::new();
    for (name, schema) in &schemas {
        definitions.insert((*name).to_owned(), schema.as_value().clone());
    }
    let document = serde_json::json!({
        "$schema": "https://json-schema.org/draft-04/schema#",
        "title": "BijMantra trial cell wire contract",
        "definitions": definitions,
    });
    fs::write(
        dir.join("trial-v1.schema.json"),
        serde_json::to_string_pretty(&document).expect("schema serializes") + "\n",
    )
    .expect("schema is writable");

    let declarations = exported_typescript();
    let mut typescript = String::from(
        "// Generated from platform/contract-trial/src/lib.rs. Do not edit.\n\
         //\n\
         // Field names are the frozen trial contract: camelCase, cell-owned\n\
         // shapes, never BrAPI-shaped. Regenerate with:\n\
         //   cargo test -p bij-contract-trial -- --ignored export_generated_artefacts\n\n",
    );
    for (name, declaration) in &declarations {
        typescript.push_str("// --- ");
        typescript.push_str(name);
        typescript.push_str(" ---\n");
        typescript.push_str(declaration);
        typescript.push_str("\n\n");
    }
    fs::write(dir.join("trial.ts"), typescript).expect("typescript is writable");

    println!(
        "wrote {} schemas and {} typescript declarations into {}",
        schemas.len(),
        declarations.len(),
        dir.display()
    );
}

/// The export must have run before the parity test reads the artefacts.
///
/// Without this, a stale artefact on disk would be reported as a contract
/// violation rather than as a missing export, which sends the reader looking in
/// entirely the wrong place.
#[test]
fn generated_artefacts_are_present() {
    let dir = generated_dir();
    for name in ["trial-v1.schema.json", "trial.ts"] {
        let path = dir.join(name);
        assert!(
            path.exists(),
            "{name} is missing. Run:\n  \
             cargo test -p bij-contract-trial -- --ignored export_generated_artefacts"
        );
        assert!(
            fs::metadata(&path).expect("artefact is readable").len() > 0,
            "{name} is empty; the export produced nothing"
        );
    }
}
