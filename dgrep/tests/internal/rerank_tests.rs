// SPDX-License-Identifier: blessing

//! Internal tests for the `rerank` module (RRF fusion and result projection).
//!
//! Included from `rerank/mod.rs` via `#[path]`.

use crate::fts::FtsResult;
use crate::rerank::{rrf_fusion, vector_only, SearchResult};

fn make_vector_result(id: u32, score: f32) -> SearchResult {
    SearchResult {
        id,
        content: format!("content {}", id),
        path: format!("file_{}.rs", id),
        start_line: 1,
        end_line: 10,
        kind: "function".to_string(),
        signature: None,
        docstring: None,
        context: None,
        hash: format!("hash_{}", id),
        distance: 1.0 - score,
        score,
        context_prev: None,
        context_next: None,
    }
}

fn make_fts_result(id: u32, score: f32) -> FtsResult {
    FtsResult {
        chunk_id: id,
        score,
    }
}

#[test]
fn test_rrf_fusion_basic() {
    let vector_results = vec![
        make_vector_result(1, 0.9),
        make_vector_result(2, 0.8),
        make_vector_result(3, 0.7),
    ];

    let fts_results = vec![
        make_fts_result(2, 10.0), // ID 2 is top in FTS
        make_fts_result(1, 8.0),
        make_fts_result(4, 6.0), // ID 4 only in FTS
    ];

    let fused = rrf_fusion(&vector_results, &fts_results, 20.0);

    // ID 2 should be top (rank 1 in FTS, rank 2 in vector)
    // ID 1 should be second (rank 1 in vector, rank 2 in FTS)
    assert!(!fused.is_empty());

    // Find IDs 1 and 2
    let id1 = fused.iter().find(|r| r.chunk_id == 1).unwrap();
    let id2 = fused.iter().find(|r| r.chunk_id == 2).unwrap();

    // Both should have contributions from both sources
    assert!(id1.vector_rank.is_some());
    assert!(id1.fts_rank.is_some());
    assert!(id2.vector_rank.is_some());
    assert!(id2.fts_rank.is_some());

    // ID 4 should only be in FTS
    let id4 = fused.iter().find(|r| r.chunk_id == 4).unwrap();
    assert!(id4.vector_rank.is_none());
    assert!(id4.fts_rank.is_some());
}

#[test]
fn test_rrf_score_calculation() {
    // With k=20:
    // Rank 1: 1/(20+1) = 0.0476
    // Rank 2: 1/(20+2) = 0.0454
    let vector_results = vec![make_vector_result(1, 0.9)];
    let fts_results = vec![make_fts_result(1, 10.0)];

    let fused = rrf_fusion(&vector_results, &fts_results, 20.0);

    assert_eq!(fused.len(), 1);
    let result = &fused[0];

    // Should be sum of both contributions
    let expected = 1.0 / 21.0 + 1.0 / 21.0;
    assert!((result.rrf_score - expected).abs() < 0.0001);
}

#[test]
fn test_vector_only() {
    let vector_results = vec![make_vector_result(1, 0.9), make_vector_result(2, 0.8)];

    let results = vector_only(&vector_results);

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].chunk_id, 1);
    assert_eq!(results[0].rrf_score, 0.9);
    assert!(results[0].fts_score.is_none());
}
