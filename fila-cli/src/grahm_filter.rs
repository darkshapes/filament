// SPDX-License-Identifier: blessing
//! Post-scan filtering of a grahm Stage 01 report by path prefix and glob patterns.
//!
//! [`filter_report`] keeps files whose `relative_path` starts with an optional
//! prefix (after trimming `./`, mirroring `dgrep::apply_path_filter`) and, when a
//! globset is given, matches against the same trimmed path. Surviving files drive
//! a recomputed `statistics`/`languages`; directories are pruned to ancestors of
//! surviving files. `excluded_paths` and `warnings` are scan facts and untouched.

use anyhow::Result;
use grahm::analysis::analyze_repository;
use grahm::models::RepositoryReport;

#[cfg(test)]
#[path = "../tests/internal/grahm_filter_tests.rs"]
mod tests;

/// Keep files matching `prefix` (after `./` trim) and the glob set; rebuild
/// derived statistics. Returns nothing when both filters are absent.
pub fn filter_report(
    report: &mut RepositoryReport,
    prefix: Option<&str>,
    globs: Option<&globset::GlobSet>,
) -> Result<()> {
    if prefix.is_none() && globs.is_none() {
        return Ok(());
    }
    report
        .files
        .retain(|f| keep_file(&f.relative_path, prefix, globs));

    report.directories.retain(|d| {
        let dir = d.relative_path.trim_end_matches('/');
        report.files.iter().any(|f| {
            let path = f.relative_path.as_str();
            dir == "." || path.starts_with(&format!("{dir}/"))
        })
    });

    report.statistics = analyze_repository(
        &report.files,
        report.directories.len(),
        report.statistics.excluded_paths_count,
        report.statistics.warnings_count,
    );
    report.languages = report.statistics.language_distribution.clone();
    Ok(())
}

/// A file survives when it starts with `prefix` and matches every glob set.
fn keep_file(relative_path: &str, prefix: Option<&str>, globs: Option<&globset::GlobSet>) -> bool {
    let path = relative_path.trim_start_matches("./");
    if let Some(prefix) = prefix {
        if !path.starts_with(prefix.trim_start_matches("./")) {
            return false;
        }
    }
    match globs {
        None => true,
        Some(set) => set.is_match(path),
    }
}
