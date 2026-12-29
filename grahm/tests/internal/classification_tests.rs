// SPDX-License-Identifier: blessing

//! Internal tests for the `classification` module.
//!
//! Included from `classification/mod.rs` via `#[path]`, so tests keep access
//! to the module's items through plain `use crate::classification::...` paths.

use crate::classification::classify_file;
use crate::models::FileClassification;

#[test]
fn test_file_classifications() {
    assert_eq!(
        classify_file("src/main.rs", "main.rs", Some("rs")),
        FileClassification::SourceCode
    );
    assert_eq!(
        classify_file(
            "tests/integration_test.rs",
            "integration_test.rs",
            Some("rs")
        ),
        FileClassification::Tests
    );
    assert_eq!(
        classify_file("README.md", "README.md", Some("md")),
        FileClassification::Documentation
    );
    assert_eq!(
        classify_file("Dockerfile", "Dockerfile", None),
        FileClassification::Infrastructure
    );
    assert_eq!(
        classify_file(".github/workflows/ci.yml", "ci.yml", Some("yml")),
        FileClassification::Deployment
    );
    assert_eq!(
        classify_file("Cargo.toml", "Cargo.toml", Some("toml")),
        FileClassification::BuildSystem
    );
    assert_eq!(
        classify_file("migrations/001_init.sql", "001_init.sql", Some("sql")),
        FileClassification::Database
    );
    assert_eq!(
        classify_file("scripts/setup.sh", "setup.sh", Some("sh")),
        FileClassification::Scripts
    );
    assert_eq!(
        classify_file("public/logo.png", "logo.png", Some("png")),
        FileClassification::Assets
    );
    assert_eq!(
        classify_file("tsconfig.json", "tsconfig.json", Some("json")),
        FileClassification::Configuration
    );
    assert_eq!(
        classify_file("dist/bundle.min.js", "bundle.min.js", Some("js")),
        FileClassification::Generated
    );
    assert_eq!(
        classify_file("node_modules/express/index.js", "index.js", Some("js")),
        FileClassification::Dependencies
    );
    assert_eq!(
        classify_file("random_unknown.xyz", "random_unknown.xyz", Some("xyz")),
        FileClassification::Unknown
    );
}
