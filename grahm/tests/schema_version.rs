//! Pins the `ARCHITECTURE.json` schema version: the constant in
//! `grahm::architecture::ARCHITECTURE_SCHEMA_VERSION` and the version stamped on
//! every generated document must agree, so `fila search --use-candidates` can
//! trust the check instead of reading a decorative string.
//!
//! Hermetic: no repository scan, the report is built in memory.

use std::fs;

use grahm::architecture::{
    ArchitecturalLayer, ArchitecturalPatternSummary, ArchitectureAnalysisBundle,
    ArchitectureMetrics, ArchitectureReport, ARCHITECTURE_SCHEMA_VERSION,
};
use grahm::graph::{ArchitectureGraph, GraphExport, GraphSummary};
use grahm::models::RepositoryMetadata;
use grahm::reporting::{dispatch_architecture_reports, OutputFormat};
use grahm::symbols::SymbolIndex;
use tempfile::tempdir;

fn graph_export() -> GraphExport {
    GraphExport {
        version: "1.0".into(),
        generated_at: String::new(),
        summary: GraphSummary {
            total_nodes: 0,
            total_edges: 0,
            is_dag: true,
            density: 0.0,
            cyclic_components_count: 0,
            node_counts_by_kind: Default::default(),
            edge_counts_by_kind: Default::default(),
            top_central_nodes: vec![],
        },
        nodes: vec![],
        edges: vec![],
        blast_radius_index: Default::default(),
    }
}

/// A minimal report; only the fields the JSON artifact path touches are set.
fn report(generated_at: chrono::DateTime<chrono::Utc>) -> ArchitectureReport {
    ArchitectureReport {
        schema_version: ARCHITECTURE_SCHEMA_VERSION.to_string(),
        grahm_version: env!("CARGO_PKG_VERSION").to_string(),
        generated_at,
        analysis_duration_ms: 0,
        repository: RepositoryMetadata {
            name: "fixture".into(),
            root_path: "/fixture".into(),
            canonical_path: "/fixture".into(),
        },
        pattern: ArchitecturalPatternSummary {
            primary_pattern: "Unknown".into(),
            confidence: "Low".into(),
            detected_frameworks: vec![],
            languages_parsed: vec![],
            rationale: vec![],
        },
        metrics: ArchitectureMetrics::default(),
        layers: vec![ArchitecturalLayer {
            name: "Core".into(),
            role: "core".into(),
            directory_paths: vec!["src".into()],
            file_count: 1,
            symbol_count: 0,
            route_count: 0,
        }],
        entry_points: vec![],
        api_routes: vec![],
        data_models: vec![],
        dependencies: Default::default(),
        hotspots: vec![],
        confidence_breakdown: Default::default(),
        warnings: vec![],
    }
}

fn bundle() -> ArchitectureAnalysisBundle {
    // One fixed timestamp: `generated_at` is wall-clock, so the round-trip test
    // needs the same instant on both sides.
    let generated_at = chrono::DateTime::from_timestamp(0, 0).unwrap();
    ArchitectureAnalysisBundle {
        report: report(generated_at),
        graph: ArchitectureGraph::default(),
        graph_export: graph_export(),
        symbol_index: SymbolIndex::new(),
        parsed_files: vec![],
    }
}

#[test]
fn the_generated_document_carries_the_pinned_schema_version() {
    let out = tempdir().unwrap();
    dispatch_architecture_reports(&bundle(), OutputFormat::Json, Some(out.path())).unwrap();

    let raw = fs::read_to_string(out.path().join("ARCHITECTURE.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        doc["schema_version"].as_str(),
        Some(ARCHITECTURE_SCHEMA_VERSION),
        "ARCHITECTURE.json must stamp the pinned schema version"
    );
}

#[test]
fn the_generated_document_round_trips_into_the_report_type() {
    let out = tempdir().unwrap();
    dispatch_architecture_reports(&bundle(), OutputFormat::Json, Some(out.path())).unwrap();

    let raw = fs::read_to_string(out.path().join("ARCHITECTURE.json")).unwrap();
    let parsed: ArchitectureReport = serde_json::from_str(&raw).expect("artifact must parse");
    assert_eq!(
        parsed,
        report(parsed.generated_at),
        "artifact must round-trip losslessly"
    );
}