// SPDX-License-Identifier: blessing
//! In-memory mediation between dgrep's chunk-level hits and grahm's symbol graph.
//!
//! This module is the Stage 2 join: it maps search-hit locations (`path` + line
//! range) onto grahm symbols and architecture-graph nodes, and expands hits with
//! graph neighbors (callers, callees, siblings, module context). Nothing here
//! prints; rendering lives in `crate::render`.
//!
//! Line conventions (deliberately kept apart, never mixed):
//!
//! - dgrep `SearchResult` lines are **0-based, end-exclusive** (chunker convention).
//! - grahm `SourceSpan` lines are **1-based, end-inclusive**.
//! - Everything this module exposes to consumers uses **1-based, end-inclusive**
//!   lines, converted once at the boundary in [`Location::from_search_result`].

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

// Leading `::` disambiguates the extern crates from the `crate::grahm` /
// `crate::dgrep` wrapper modules imported below (same names).
use ::dgrep::chunker::Chunk;
use ::dgrep::paths::Paths;
use ::grahm::architecture::ArchitectureAnalysisBundle;
use ::grahm::graph::{
    default_traversal_kinds, normalize_file_id, ArchitectureGraph, EdgeKind, GraphNode,
};
use ::grahm::symbols::{Symbol, SymbolIndex};

use crate::dgrep::{self, SearchRequest, SearchResult};
use crate::grahm::{self, ScanRequest};

/// A source location on a 1-based, end-inclusive line range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    /// Repo-relative, forward-slash file path.
    pub path: String,
    /// 1-based first line of the range.
    pub start_line: usize,
    /// 1-based last line of the range (inclusive).
    pub end_line: usize,
}

impl Location {
    /// Convert a dgrep `SearchResult` location into the unified convention.
    pub fn from_search_result(r: &SearchResult) -> Self {
        Self {
            path: normalize_rel_path(&r.path),
            // dgrep chunk lines are 0-based with an exclusive end.
            start_line: r.start_line.saturating_add(1),
            end_line: r.end_line.max(r.start_line.saturating_add(1)),
        }
    }

    /// Whether this location contains `line` (1-based).
    pub fn contains_line(&self, line: usize) -> bool {
        self.start_line <= line && line <= self.end_line
    }
}

/// Normalize a chunk/store path to a repo-relative, forward-slash join key.
///
/// Chunk paths are relative to whatever root was walked at index time and may
/// carry `./` prefixes or backslashes; both sides of the join go through this.
pub fn normalize_rel_path(path: &str) -> String {
    let p = path.trim_start_matches("./");
    p.replace('\\', "/")
}

/// The innermost symbol whose span contains `line`, if any.
///
/// Nesting resolves by smallest span; equal spans keep index order, so results
/// stay deterministic.
pub fn symbol_at<'a>(index: &'a SymbolIndex, path: &str, line: usize) -> Option<&'a Symbol> {
    let path = normalize_rel_path(path);
    let mut best: Option<&Symbol> = None;
    for sym in index.iter() {
        if normalize_rel_path(&sym.file_path.to_string_lossy()) != path {
            continue;
        }
        if sym.span.start_line > line || sym.span.end_line < line {
            continue;
        }
        let better = match best {
            None => true,
            Some(b) => {
                (sym.span.end_line - sym.span.start_line) < (b.span.end_line - b.span.start_line)
            }
        };
        if better {
            best = Some(sym);
        }
    }
    best
}

/// The deterministic architecture-graph node id for a symbol (`sym:{symbol.id}`).
pub fn symbol_node_id(sym: &Symbol) -> String {
    format!("sym:{}", sym.id)
}

/// The deterministic architecture-graph node id for a file.
pub fn file_node_id(path: &str) -> String {
    normalize_file_id(Path::new(path))
}

/// A caller, callee, or sibling discovered around a search hit.
#[derive(Debug, Clone, Serialize)]
pub struct Neighbor {
    /// Symbol name.
    pub name: String,
    /// `calls`, `called_by`, or `sibling`.
    pub relation: &'static str,
    /// File the neighbor is declared in, repo-relative.
    pub path: String,
    /// 1-based declaration line, when resolvable.
    pub line: Option<usize>,
    /// Graph node kind (`function`, `class`, ...).
    pub kind: String,
    /// Graph node id (`sym:...`), stable for follow-up traversal.
    pub node_id: String,
}

/// Lightweight reference to a grahm symbol.
#[derive(Debug, Clone, Serialize)]
pub struct SymbolRef {
    pub id: String,
    pub name: String,
    pub qualified_name: String,
    pub kind: String,
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub signature: Option<String>,
    /// Transitively impacted node count (graph blast radius).
    pub blast_radius: usize,
}

impl SymbolRef {
    fn from_symbol(sym: &Symbol, graph: &ArchitectureGraph) -> Self {
        let blast_radius = graph
            .blast_radius(&symbol_node_id(sym), None)
            .map(|r| r.total_impacted_nodes)
            .unwrap_or(0);
        Self {
            id: sym.id.clone(),
            name: sym.name.clone(),
            qualified_name: sym.qualified_name.clone(),
            kind: sym.kind.as_str().to_string(),
            path: normalize_rel_path(&sym.file_path.to_string_lossy()),
            start_line: sym.span.start_line,
            end_line: sym.span.end_line,
            signature: sym.signature.clone(),
            blast_radius,
        }
    }
}

/// Reference to a file-level graph node.
#[derive(Debug, Clone, Serialize)]
pub struct FileRef {
    pub node_id: String,
    pub name: String,
    pub path: String,
    /// Modules/packages this file imports (outgoing `Imports` edges).
    pub imports: Vec<String>,
}

/// Graph context attached to one search hit.
#[derive(Debug, Clone, Serialize)]
pub struct HitContext {
    /// Unified 1-based location of the hit.
    pub location: Location,
    /// Innermost symbol the hit overlaps.
    pub symbol: SymbolRef,
    /// Symbols called by the hit's symbol (heuristic `Calls` edges).
    pub callees: Vec<Neighbor>,
    /// Symbols that call the hit's symbol (incoming `Calls` edges).
    pub callers: Vec<Neighbor>,
    /// Symbols sharing the hit's parent (class/module) or file.
    pub siblings: Vec<Neighbor>,
    /// Top-level container symbol (e.g. the enclosing class or module), if nested.
    pub parent: Option<SymbolRef>,
    /// File node the hit lives in.
    pub file: Option<FileRef>,
}

/// JSON shape of a search hit (mirrors `render::search_json`'s result schema).
#[derive(Debug, Clone, Serialize)]
pub struct HitResultJson {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub kind: String,
    pub content: String,
    pub score: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

impl From<&SearchResult> for HitResultJson {
    fn from(r: &SearchResult) -> Self {
        Self {
            path: r.path.clone(),
            start_line: r.start_line,
            end_line: r.end_line,
            kind: r.kind.clone(),
            content: r.content.clone(),
            score: r.score,
            signature: r.signature.clone(),
        }
    }
}

/// A search hit joined with its graph context.
#[derive(Debug, Clone, Serialize)]
pub struct ExpandedHit {
    /// The underlying dgrep hit.
    #[serde(flatten)]
    pub result: HitResultJson,
    /// Joined graph context; `None` when no symbol covers this location.
    pub context: Option<HitContext>,
}

/// Holds both product sets and performs the joins.
pub struct JoinedIndex {
    bundle: ArchitectureAnalysisBundle,
    /// Normalized repo-relative path -> symbols declared in that file.
    symbols_by_file: HashMap<String, Vec<Symbol>>,
    /// Symbol id -> symbols sharing the same parent (nesting siblings).
    siblings_by_parent: HashMap<String, Vec<Symbol>>,
    /// Canonical repo root; chunk paths are absolute and must be relativized
    /// against it before joining.
    root: PathBuf,
}

impl std::fmt::Debug for JoinedIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinedIndex")
            .field("symbols", &self.bundle.symbol_index.len())
            .field("files_with_symbols", &self.symbols_by_file.len())
            .finish()
    }
}

impl JoinedIndex {
    /// Run the grahm Stage 01+02 pipeline over `repo` and index its symbols.
    pub async fn load(repo: &Path) -> Result<Self> {
        let root = repo
            .canonicalize()
            .with_context(|| format!("could not resolve '{}'", repo.display()))?;
        let req = ScanRequest {
            repository: root.clone(),
            arch: true,
            ..ScanRequest::new(repo)
        };
        let products = grahm::analyze(&req).await?;
        let bundle = products
            .architecture
            .ok_or_else(|| anyhow::anyhow!("architecture bundle missing despite arch=true"))?;
        Self::from_bundle(bundle, &root)
    }

    /// Build the join from an already-analyzed bundle (tests, reuse).
    /// `root` canonicalizes chunk paths that are absolute.
    pub fn from_bundle(bundle: ArchitectureAnalysisBundle, root: &Path) -> Result<Self> {
        let mut symbols_by_file: HashMap<String, Vec<Symbol>> = HashMap::new();
        let mut siblings_by_parent: HashMap<String, Vec<Symbol>> = HashMap::new();
        for sym in bundle.symbol_index.iter() {
            let key = normalize_rel_path(&sym.file_path.to_string_lossy());
            symbols_by_file.entry(key).or_default().push(sym.clone());
            if let Some(parent) = &sym.parent_id {
                siblings_by_parent
                    .entry(parent.clone())
                    .or_default()
                    .push(sym.clone());
            }
        }
        Ok(Self {
            bundle,
            symbols_by_file,
            siblings_by_parent,
            root: root.to_path_buf(),
        })
    }

    /// Relativize a chunk path (absolute or repo-relative) onto the join key:
    /// repo-relative, forward-slash.
    fn rel(&self, path: &str) -> String {
        let p = Path::new(path);
        if p.is_absolute() {
            if let Ok(rel) = p.strip_prefix(&self.root) {
                return normalize_rel_path(&rel.to_string_lossy());
            }
        }
        normalize_rel_path(path)
    }

    /// The underlying architecture bundle (graph, reports, parsed files).
    pub fn bundle(&self) -> &ArchitectureAnalysisBundle {
        &self.bundle
    }

    /// Symbols declared in a repo-relative file path.
    pub fn symbols_in_file(&self, path: &str) -> &[Symbol] {
        self.symbols_by_file
            .get(&self.rel(path))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The innermost symbol containing a 1-based line of `path`.
    pub fn symbol_at(&self, path: &str, line: usize) -> Option<&Symbol> {
        symbol_at(&self.bundle.symbol_index, &self.rel(path), line)
    }

    /// Join one search hit with its graph context.
    pub fn expand_hit(&self, result: &SearchResult) -> ExpandedHit {
        let location = Location::from_search_result(result);
        let context = self.build_hit_context(&location);
        ExpandedHit {
            result: HitResultJson::from(result),
            context,
        }
    }

    /// Join every search hit, preserving order.
    pub fn expand_all(&self, results: &[SearchResult]) -> Vec<ExpandedHit> {
        results.iter().map(|r| self.expand_hit(r)).collect()
    }

    /// Build the graph context for a location: innermost symbol, callers,
    /// callees, siblings, parent, and file node.
    fn build_hit_context(&self, location: &Location) -> Option<HitContext> {
        let sym = self.symbol_at(&location.path, location.start_line)?;
        let node_id = symbol_node_id(sym);

        let callees = self.call_neighbors(&node_id, false, "calls");
        let callers = self.call_neighbors(&node_id, true, "called_by");
        let siblings = self.sibling_neighbors(sym);
        let parent = sym.parent_id.as_deref().and_then(|pid| {
            self.bundle
                .symbol_index
                .get_by_id(pid)
                .map(|p| SymbolRef::from_symbol(p, &self.bundle.graph))
        });
        let file = self.file_ref(&location.path);

        Some(HitContext {
            location: location.clone(),
            symbol: SymbolRef::from_symbol(sym, &self.bundle.graph),
            callees,
            callers,
            siblings,
            parent,
            file,
        })
    }

    /// Callers (`incoming = true`) or callees of a symbol via `Calls` edges.
    fn call_neighbors(
        &self,
        node_id: &str,
        incoming: bool,
        relation: &'static str,
    ) -> Vec<Neighbor> {
        let edges = if incoming {
            self.bundle.graph.incoming_edges(node_id)
        } else {
            self.bundle.graph.outgoing_edges(node_id)
        };
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (node, edge) in edges {
            if edge.kind != EdgeKind::Calls || !seen.insert(node.id.clone()) {
                continue;
            }
            out.push(self.neighbor(node, relation));
        }
        out.sort_by(|a, b| a.node_id.cmp(&b.node_id));
        out
    }

    /// Siblings of a symbol: same parent when nested, otherwise same file.
    fn sibling_neighbors(&self, sym: &Symbol) -> Vec<Neighbor> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let candidates: &[Symbol] = match sym.parent_id {
            Some(ref parent) => self
                .siblings_by_parent
                .get(parent)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            None => self.symbols_in_file(&sym.file_path.to_string_lossy()),
        };
        for other in candidates {
            if other.id == sym.id || !seen.insert(other.id.clone()) {
                continue;
            }
            out.push(Neighbor {
                name: other.name.clone(),
                relation: "sibling",
                path: normalize_rel_path(&other.file_path.to_string_lossy()),
                line: Some(other.span.start_line),
                kind: other.kind.as_str().to_string(),
                node_id: symbol_node_id(other),
            });
        }
        out.sort_by(|a, b| a.node_id.cmp(&b.node_id));
        out
    }

    /// File-level graph node with its outgoing `Imports` neighbors.
    fn file_ref(&self, path: &str) -> Option<FileRef> {
        let node = self.bundle.graph.get_node(&file_node_id(path))?;
        let mut imports: Vec<String> = self
            .bundle
            .graph
            .outgoing_edges(&node.id)
            .into_iter()
            .filter(|(_, edge)| edge.kind == EdgeKind::Imports)
            .map(|(n, _)| n.name.clone())
            .collect();
        imports.sort();
        imports.dedup();
        Some(FileRef {
            node_id: node.id.clone(),
            name: node.name.clone(),
            path: normalize_rel_path(path),
            imports,
        })
    }

    fn neighbor(&self, node: &GraphNode, relation: &'static str) -> Neighbor {
        Neighbor {
            name: node.name.clone(),
            relation,
            path: node
                .file_path
                .as_ref()
                .map(|p| normalize_rel_path(&p.to_string_lossy()))
                .unwrap_or_default(),
            line: self.node_line(node),
            kind: node.kind.to_string(),
            node_id: node.id.clone(),
        }
    }

    /// Declared line of a graph node, resolved back through the symbol index.
    fn node_line(&self, node: &GraphNode) -> Option<usize> {
        let sym_id = node.id.strip_prefix("sym:")?;
        self.bundle
            .symbol_index
            .get_by_id(sym_id)
            .map(|s| s.span.start_line)
    }
}

// ---------------------------------------------------------------------------
// Search-seeded traversal (Stage 2.3)
// ---------------------------------------------------------------------------

/// One seed of a [`trace`] traversal.
#[derive(Debug, Clone, Serialize)]
pub struct TraceSeed {
    /// Where the seed came from: `search` or `entry_point`.
    pub origin: &'static str,
    /// Human-readable label (hit location or entry-point description).
    pub label: String,
    /// Graph node id the traversal starts from.
    pub node_id: String,
    pub name: String,
    pub kind: String,
    /// Direct dependents: what breaks immediately if this changes.
    pub direct_dependents: Vec<ImpactedNode>,
    /// Transitively impacted node count (blast radius).
    pub total_impacted: usize,
}

/// A graph node inside a traversal result.
#[derive(Debug, Clone, Serialize)]
pub struct ImpactedNode {
    pub node_id: String,
    pub name: String,
    /// Graph node kind (`function`, `class`, ...).
    pub kind: String,
    pub path: Option<String>,
    /// Shortest distance (in edges) from any seed.
    pub depth: usize,
    /// Edges that reached this node, one entry per kind with its distance;
    /// empty for seeds.
    pub via: Vec<ViaEdge>,
}

/// One reaching edge kind with the distance it implies.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ViaEdge {
    pub kind: String,
    /// Distance (in edges) from the seed along this kind.
    pub depth: usize,
}

/// Products of a search-seeded traversal.
#[derive(Debug, Clone, Serialize)]
pub struct TraceProducts {
    /// The natural-language query the seeds came from.
    pub query: String,
    /// Seeds actually resolved to graph nodes.
    pub seeds: Vec<TraceSeed>,
    /// Union of dependents across all seeds: nodes that require the seeds.
    #[serde(rename = "required_by")]
    pub required_by: Vec<ImpactedNode>,
    /// Nodes the seeds require: reachable following outgoing dependency edges.
    #[serde(rename = "depends_on")]
    pub depends_on: Vec<ImpactedNode>,
}

/// How a traversal is seeded and how far it walks.
///
/// Build one with [`TraceQuery::new`] plus the consuming setters, then run it with
/// [`TraceQuery::trace`] (search-seeded) or [`TraceQuery::trace_results`] (results
/// already in hand).
#[derive(Debug, Clone)]
pub struct TraceQuery<'a> {
    /// The natural-language query the seeds came from.
    query: &'a str,
    /// Repository to load the graph from.
    repo: &'a Path,
    /// Also seed from the repository's detected entry points.
    seed_entry_points: bool,
    /// Maximum traversal depth; `None` walks every depth.
    depth: Option<usize>,
    /// Edge kinds the traversal may follow; default (all but `contains`) when `None`.
    via: Option<HashSet<EdgeKind>>,
}

impl<'a> TraceQuery<'a> {
    /// A traversal for `query` over `repo`, with defaults: no depth limit, default edge
    /// kinds, and no entry-point seeds.
    pub fn new(query: &'a str, repo: &'a Path) -> Self {
        Self {
            query,
            repo,
            seed_entry_points: false,
            depth: None,
            via: None,
        }
    }

    /// Restrict the traversal to `via` edge kinds; `None` keeps the default
    /// (every kind except `contains`).
    pub fn via(mut self, via: Option<HashSet<EdgeKind>>) -> Self {
        self.via = via;
        self
    }

    /// Cap the traversal depth; `None` walks every depth.
    pub fn depth(mut self, depth: Option<usize>) -> Self {
        self.depth = depth;
        self
    }

    /// Also seed from the repository's detected entry points.
    pub fn seeds_at_entry_points(mut self, seed: bool) -> Self {
        self.seed_entry_points = seed;
        self
    }

    /// Trace the blast radius of graph seeds derived from a search (Stage 2.3).
    ///
    /// Seeds come from two places: the symbols matched by the `self.query` search hits,
    /// and the repository's detected entry points when [`seeds_at_entry_points`] is set.
    /// The `required_by` traversal follows incoming edges (dependents): "what breaks if
    /// this changes"; the `depends_on` traversal follows outgoing edges.
    pub async fn trace(
        &self,
        max_results: usize,
        model: Option<::dgrep::embed::ModelType>,
        paths: &Paths,
    ) -> Result<TraceProducts> {
        let req = SearchRequest {
            query: self.query.to_string(),
            max_results,
            model,
            ..SearchRequest::new(self.query)
        };
        let products = dgrep::search(&req, paths, false).await?;
        self.trace_results(&products.results).await
    }

    /// Trace the blast radius of `results`, skipping the search step.
    pub async fn trace_results(&self, results: &[SearchResult]) -> Result<TraceProducts> {
        // `None` means "every kind that can express a dependency".
        let allow = self.via.clone().unwrap_or_else(default_traversal_kinds);
        let joined = JoinedIndex::load(self.repo).await?;
        let graph = &joined.bundle.graph;

        // Seed 1: symbols matched by the search hits.
        let mut seeds: Vec<(&str, String, String)> = Vec::new(); // (origin, node_id, label)
        let mut seen_seeds = HashSet::new();
        for r in results {
            let location = Location::from_search_result(r);
            let Some(sym) = joined.symbol_at(&location.path, location.start_line) else {
                continue;
            };
            let node_id = symbol_node_id(sym);
            if seen_seeds.insert(node_id.clone()) {
                seeds.push((
                    "search",
                    node_id,
                    format!(
                        "{}:{}-{}",
                        location.path, location.start_line, location.end_line
                    ),
                ));
            }
        }

        // Seed 2: detected entry points (file- or symbol-level).
        if self.seed_entry_points {
            for ep in &joined.bundle.report.entry_points {
                let path = normalize_rel_path(&ep.file_path.to_string_lossy());
                let node_id = match &ep.symbol_name {
                    Some(name) => joined
                        .symbols_in_file(&path)
                        .iter()
                        .find(|s| &s.name == name)
                        .map(symbol_node_id),
                    None => Some(file_node_id(&path)),
                };
                if let Some(node_id) = node_id {
                    if graph.contains_node(&node_id) && seen_seeds.insert(node_id.clone()) {
                        seeds.push(("entry_point", node_id, ep.description.clone()));
                    }
                }
            }
        }

        let mut seed_out = Vec::new();
        let mut required_by: HashMap<String, ImpactedNode> = HashMap::new();
        let mut depends_on: HashMap<String, ImpactedNode> = HashMap::new();

        for (origin, node_id, label) in seeds {
            let Some(node) = graph.get_node(&node_id) else {
                continue;
            };
            let report = graph.blast_radius_with_kinds(&node_id, self.depth, &allow);

            seed_out.push(TraceSeed {
                origin,
                label,
                node_id: node_id.clone(),
                name: node.name.clone(),
                kind: node.kind.to_string(),
                direct_dependents: report
                    .as_ref()
                    .map(|r| nodes_at(graph, &r.direct_dependents, 1, &allow))
                    .unwrap_or_default(),
                total_impacted: report.as_ref().map(|r| r.total_impacted_nodes).unwrap_or(0),
            });

            // Impacted closure: the seed plus its transitive dependents.
            merge_node(&mut required_by, 0, node, &[]);
            if let Some(r) = &report {
                // Direct dependents sit at depth 1; `blast_radius` reports them separately
                // from `transitive_dependents`, so both must be merged or direct callers are
                // silently dropped from `required_by`.
                for id in &r.direct_dependents {
                    if let Some(n) = graph.get_node(id) {
                        merge_node(&mut required_by, 1, n, &outgoing_kinds(graph, id, &allow));
                    }
                }
                for id in &r.transitive_dependents {
                    if let Some(n) = graph.get_node(id) {
                        merge_node(&mut required_by, 1, n, &outgoing_kinds(graph, id, &allow));
                    }
                }
            }

            // Dependency closure: BFS over outgoing edges the allow set admits.
            let mut frontier = vec![(node_id.clone(), 0usize)];
            let mut visited: HashSet<String> = HashSet::new();
            visited.insert(node_id.clone());
            let mut i = 0;
            while i < frontier.len() {
                let (id, d) = frontier[i].clone();
                i += 1;
                if self.depth.is_some_and(|max| d >= max) {
                    continue;
                }
                for (n, edge) in graph.outgoing_edges(&id) {
                    if !allow.contains(&edge.kind) || !visited.insert(n.id.clone()) {
                        continue;
                    }
                    merge_node(
                        &mut depends_on,
                        d + 1,
                        n,
                        &[ViaEdge {
                            kind: edge.kind.to_string(),
                            depth: d + 1,
                        }],
                    );
                    frontier.push((n.id.clone(), d + 1));
                }
            }
        }

        let mut required_by: Vec<ImpactedNode> = required_by.into_values().collect();
        required_by.sort_by(|a, b| a.node_id.cmp(&b.node_id));
        let mut depends_on: Vec<ImpactedNode> = depends_on.into_values().collect();
        depends_on.sort_by(|a, b| a.node_id.cmp(&b.node_id));

        Ok(TraceProducts {
            query: self.query.to_string(),
            seeds: seed_out,
            required_by,
            depends_on,
        })
    }
}

/// Trace from already-computed search results (usable without a database).
///
/// Convenience form of [`TraceQuery::trace_results`] for callers that already hold
/// the query, repository, and options.
pub async fn trace_from_results(
    repo: &Path,
    query: &str,
    results: &[SearchResult],
    depth: Option<usize>,
    include_entry_points: bool,
    via: Option<HashSet<EdgeKind>>,
) -> Result<TraceProducts> {
    TraceQuery::new(query, repo)
        .via(via)
        .depth(depth)
        .seeds_at_entry_points(include_entry_points)
        .trace_results(results)
        .await
}

fn nodes_at(
    graph: &ArchitectureGraph,
    ids: &[String],
    depth: usize,
    allow: &HashSet<EdgeKind>,
) -> Vec<ImpactedNode> {
    ids.iter()
        .filter_map(|id| graph.get_node(id))
        .map(|n| impacted_node(n, depth, &outgoing_kinds(graph, &n.id, allow)))
        .collect()
}

/// Sorted, deduplicated outgoing edges from `id` that `allow` admits, one entry
/// per kind at the closure distance (1) used by the impacted traversal.
///
/// For a `required_by` (dependent) node this is the dependency evidence: the edge by which
/// the node reaches the seed's closure (e.g. `main -Calls-> process_batch`), not edges that
/// merely point into the node.
fn outgoing_kinds(graph: &ArchitectureGraph, id: &str, allow: &HashSet<EdgeKind>) -> Vec<ViaEdge> {
    let mut kinds: Vec<String> = graph
        .outgoing_edges(id)
        .into_iter()
        .filter(|(_, e)| allow.contains(&e.kind))
        .map(|(_, e)| e.kind.to_string())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
        .into_iter()
        .map(|kind| ViaEdge { kind, depth: 1 })
        .collect()
}

fn impacted_node(node: &GraphNode, depth: usize, via: &[ViaEdge]) -> ImpactedNode {
    ImpactedNode {
        node_id: node.id.clone(),
        name: node.name.clone(),
        kind: node.kind.to_string(),
        path: node
            .file_path
            .as_ref()
            .map(|p| normalize_rel_path(&p.to_string_lossy())),
        depth,
        via: via.to_vec(),
    }
}

fn merge_node(
    into: &mut HashMap<String, ImpactedNode>,
    depth: usize,
    node: &GraphNode,
    via: &[ViaEdge],
) {
    let entry = into
        .entry(node.id.clone())
        .or_insert_with(|| impacted_node(node, depth, via));
    entry.depth = entry.depth.min(depth);
    for k in via {
        // Keep the shallowest distance seen per kind.
        match entry.via.iter_mut().find(|e| e.kind == k.kind) {
            Some(existing) => existing.depth = existing.depth.min(k.depth),
            None => entry.via.push(k.clone()),
        }
    }
    entry
        .via
        .sort_by(|a, b| (&a.kind, a.depth).cmp(&(&b.kind, b.depth)));
}

// ---------------------------------------------------------------------------
// Enriched indexing (Stage 2.4)
// ---------------------------------------------------------------------------

/// Products of [`enrich_chunks`].
#[derive(Debug, Default, Clone)]
pub struct EnrichStats {
    /// Chunks that received at least one graph-derived field.
    pub enriched: usize,
    /// Chunks whose symbol context came from nesting (parent chain).
    pub nested: usize,
}

/// Feed grahm symbol context into dgrep chunks before embedding (Stage 2.4).
///
/// For each chunk, the innermost grahm symbol overlapping the chunk's first
/// line is attached: its signature fills a missing chunk signature, its
/// qualified name and doc comment are appended to the context breadcrumbs,
/// and its graph blast radius becomes a `Graph: N dependents` breadcrumb.
/// The embedding text is composed from `context`/`signature`/`docstring`, so
/// this changes what gets embedded — indexes built with and without
/// enrichment are not interchangeable; re-index when toggling.
pub fn enrich_chunks(chunks: &mut [Chunk], index: &JoinedIndex) -> EnrichStats {
    let mut stats = EnrichStats::default();
    for chunk in chunks.iter_mut() {
        let Some(ctx) = enrich_chunk(chunk, index) else {
            continue;
        };
        stats.enriched += 1;
        if ctx {
            stats.nested += 1;
        }
    }
    stats
}

/// Enrich a single chunk; returns whether the match was a nested symbol.
fn enrich_chunk(chunk: &mut Chunk, index: &JoinedIndex) -> Option<bool> {
    // Chunk lines are 0-based; grahm spans are 1-based.
    let line = chunk.start_line.saturating_add(1);
    let sym = index.symbol_at(&chunk.path, line)?;

    let mut nested = false;
    if chunk.signature.is_none() {
        if let Some(sig) = &sym.signature {
            chunk.signature = Some(sig.clone());
        }
    }

    // Breadcrumb: qualified name, e.g. "Symbol: api.app::health_check".
    let qual = format!("Symbol: {}", sym.qualified_name);
    if !chunk.context.contains(&qual) {
        chunk.context.push(qual);
    }

    // Breadcrumb: enclosing container, e.g. "Container: AuthService".
    if let Some(parent_id) = &sym.parent_id {
        if let Some(parent) = index.bundle().symbol_index.get_by_id(parent_id) {
            let container = format!("Container: {}", parent.qualified_name);
            if !chunk.context.contains(&container) {
                chunk.context.push(container);
            }
            nested = true;
        }
    }

    if chunk.docstring.is_none() {
        if let Some(doc) = &sym.doc_comment {
            chunk.docstring = Some(doc.clone());
        }
    }

    let dependents = index
        .bundle()
        .graph
        .blast_radius(&symbol_node_id(sym), None)
        .map(|r| r.total_impacted_nodes)
        .unwrap_or(0);
    let graph_crumb = format!("Graph: {dependents} dependents");
    if !chunk.context.contains(&graph_crumb) {
        chunk.context.push(graph_crumb);
    }

    Some(nested)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_chunk_paths() {
        assert_eq!(normalize_rel_path("./src/main.rs"), "src/main.rs");
        assert_eq!(normalize_rel_path("src\\main.rs"), "src/main.rs");
        assert_eq!(normalize_rel_path("src/main.rs"), "src/main.rs");
    }

    #[test]
    fn search_result_lines_become_1_based_inclusive() {
        let r = test_result("./src/auth.py", 6, 8);
        let loc = Location::from_search_result(&r);
        assert_eq!(loc.path, "src/auth.py");
        assert_eq!(loc.start_line, 7);
        assert_eq!(loc.end_line, 8);
        assert!(loc.contains_line(7));
        assert!(loc.contains_line(8));
        assert!(!loc.contains_line(9));
    }

    fn test_result(path: &str, start_line: usize, end_line: usize) -> SearchResult {
        SearchResult {
            id: 0,
            content: String::new(),
            path: path.to_string(),
            start_line,
            end_line,
            kind: "Function".to_string(),
            signature: None,
            docstring: None,
            context: None,
            hash: String::new(),
            distance: 0.0,
            score: 0.5,
            context_prev: None,
            context_next: None,
        }
    }
}
