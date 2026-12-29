// SPDX-License-Identifier: blessing
//! Explicit model acquisition (`fila model`): list, download, and cache preflight.
//!
//! Downloads and cache-presence checks bypass dgrep's `FastEmbedder` (which prints
//! progress and always constructs the ONNX session) and talk to `hf-hub` directly:
//!
//! - **Download** uses hf-hub's `ApiRepo::get`, which fetches from the network only
//!   on a cache miss, into the cache root the caller injects — the exact layout
//!   fastembed reads from.
//! - **Preflight** ([`ensure_cached`]) checks the same cache via hf-hub's pure-filesystem
//!   `CacheRepo::get` (never downloads) before index/search load a model, so a cache
//!   miss fails fast with "run `fila model download …`" instead of an implicit
//!   multi-hundred-MB fetch.
//!
//! Note: the plan's original `HF_HUB_OFFLINE=1` mechanism does not exist in the
//! hf-hub 0.5.0 the lockfile pins (verified in its source: only `HF_HOME`,
//! `HF_ENDPOINT`, `HF_TOKEN` are read). The cache preflight is the enforcement;
//! it is stronger anyway, since it reports *which* files are missing.
//!
//! The reranker (`--rerank`, jina-reranker-v1-turbo-en) downloads through the same
//! fastembed cache, so it is a first-class entry here ([`ModelKind::Reranker`]).

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use fastembed::{RerankerModel, TextRerank};
use hf_hub::{Cache, Repo};

use dgrep::paths::Paths;

/// Anything `fila model` can list or download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelKind {
    /// An embedding model from dgrep's `ModelType`.
    Embed(dgrep::embed::ModelType),
    /// The cross-encoder behind `fila search --rerank`.
    Reranker(RerankerModel),
}

impl ModelKind {
    /// Wrap a dgrep embedding model.
    pub fn embed(model: dgrep::embed::ModelType) -> Self {
        Self::Embed(model)
    }

    /// Short CLI name (`fila model download <name>`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Embed(m) => m.short_name(),
            Self::Reranker(RerankerModel::JINARerankerV1TurboEn) => "reranker-jina-turbo",
            Self::Reranker(other) => reranker_short_name(other),
        }
    }

    /// HuggingFace repo id fastembed pulls this model from.
    pub fn repo(&self) -> &'static str {
        match self {
            Self::Embed(m) => fastembed_model_info(m)
                .map(|info| info.model_code.as_str())
                .unwrap_or("<unknown>"),
            Self::Reranker(_) => static_str(RERANKER_JINA_REPO),
        }
    }

    /// Embedding dimensions, if this kind is an embedding model.
    pub fn dimensions(&self) -> Option<usize> {
        match self {
            Self::Embed(m) => Some(m.dimensions()),
            Self::Reranker(_) => None,
        }
    }

    /// Resolve a CLI name (embedding short name or `reranker-jina-turbo`).
    pub fn from_name(name: &str) -> Option<Self> {
        if name == "reranker-jina-turbo" {
            return Some(Self::Reranker(RerankerModel::JINARerankerV1TurboEn));
        }
        dgrep::embed::ModelType::parse(name).map(Self::Embed)
    }

    /// Every model `fila model` manages, in display order.
    pub fn all() -> Vec<Self> {
        let mut kinds: Vec<Self> = dgrep::embed::ModelType::all()
            .iter()
            .copied()
            .map(Self::Embed)
            .collect();
        kinds.push(Self::Reranker(RerankerModel::JINARerankerV1TurboEn));
        kinds
    }
}

impl fmt::Display for ModelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

impl From<dgrep::embed::ModelType> for ModelKind {
    fn from(model: dgrep::embed::ModelType) -> Self {
        Self::Embed(model)
    }
}

fn reranker_short_name(model: &RerankerModel) -> &'static str {
    match model {
        RerankerModel::BGERerankerBase => "reranker-bge-base",
        RerankerModel::BGERerankerV2M3 => "reranker-bge-v2-m3",
        RerankerModel::JINARerankerV1TurboEn => "reranker-jina-turbo",
        RerankerModel::JINARerankerV2BaseMultiligual => "reranker-jina-v2",
    }
}

/// The reranker dgrep's `NeuralReranker` loads (jinaai/jina-reranker-v1-turbo-en).
const RERANKER_JINA_REPO: &str = "jinaai/jina-reranker-v1-turbo-en";

/// The reranker repo id, leaked to `'static` so `ModelKind::repo` can return it
/// without depending on fastembed's internal `RerankerModelInfo` lifetimes.
fn static_str(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// fastembed's model info for a dgrep `ModelType`, cloned and leaked to `'static`
/// for the `'static str` fields the CLI surfaces. Called once per process at most,
/// so the leak is deliberate and bounded.
fn fastembed_model_info(
    model: &dgrep::embed::ModelType,
) -> Option<&'static fastembed::ModelInfo<fastembed::EmbeddingModel>> {
    let fe_model = model.to_fastembed_model();
    let info = fastembed::TextEmbedding::get_model_info(&fe_model).ok()?;
    Some(Box::leak(Box::new(info.clone())))
}

/// The effective model cache root, mirroring fastembed's resolution:
/// `$HF_HOME/hub` wins, else the injected cache root
/// (`$FILAMENT_MODEL_CACHE`, else `~/.cache/huggingface/hub`).
pub fn effective_cache_dir(paths: &Paths) -> PathBuf {
    if let Some(hf_home) = std::env::var("HF_HOME").ok().filter(|v| !v.is_empty()) {
        return PathBuf::from(hf_home).join("hub");
    }
    paths.model_cache().to_path_buf()
}

/// Repo cache root for a `model_code` (e.g. `Xenova/all-MiniLM-L6-v2`):
/// `<cache>/models--Xenova--all-MiniLM-L6-v2`. Must match hf-hub's layout.
pub fn repo_cache_dir(cache_dir: &Path, repo: &str) -> PathBuf {
    cache_dir.join(format!("models--{}", repo.replace('/', "--")))
}

/// A row of `fila model show`.
#[derive(Debug)]
pub struct ModelEntry {
    pub kind: ModelKind,
    pub cached: bool,
    /// On-disk size of the cached repo, when cached.
    pub bytes: u64,
}

/// List every managed model with its cache state. Never touches the network and
/// never creates the cache directory.
pub fn list(paths: &Paths) -> Result<Vec<ModelEntry>> {
    let cache_dir = effective_cache_dir(paths);
    Ok(ModelKind::all()
        .into_iter()
        .map(|kind| {
            let bytes = dir_size(&repo_cache_dir(&cache_dir, kind.repo()));
            ModelEntry {
                kind,
                cached: bytes > 0,
                bytes,
            }
        })
        .collect())
}

/// Delete the cached repo directory for `kind` (`fila model init --force`).
/// A missing cache entry is not an error.
pub fn remove_cached(kind: &ModelKind, paths: &Paths) -> Result<()> {
    let dir = repo_cache_dir(&effective_cache_dir(paths), kind.repo());
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .with_context(|| format!("could not remove the cache for '{}'", kind.name()))?;
    }
    Ok(())
}

/// Download `kind` into the filament cache, then verify the cache entry.
/// Returns the cache root and total size on disk afterwards.
///
/// Always re-fetches: hf-hub writes to a temp file and renames into place, so a
/// corrupt partial blob is repaired. A fully cached model is one fast metadata
/// request plus local renames, no bulk transfer.
///
/// This is the only `fila` path that goes online.
pub fn download(kind: ModelKind, paths: &Paths) -> Result<(PathBuf, u64)> {
    let repo_id = kind.repo();
    let cache_dir = effective_cache_dir(paths);
    let repo = Repo::model(repo_id.to_string());

    let api = hf_hub::api::sync::ApiBuilder::new()
        .with_cache_dir(cache_dir.clone())
        .with_progress(false)
        .build()
        .context("could not build the HuggingFace API client")?;
    let api_repo = api.repo(repo);

    let name = kind.name();
    for filename in model_info(&kind)?.required_files() {
        // Plain lines to stderr: no escape codes, so `--format json` stdout stays
        // a single clean document and CI logs stay readable.
        eprintln!("fetching {name} … {filename}");
        api_repo
            .download(&filename)
            .with_context(|| format!("could not download '{filename}' for '{name}'"))?;
    }

    let bytes = dir_size(&repo_cache_dir(&cache_dir, repo_id));
    Ok((cache_dir, bytes))
}

/// Files fastembed retrieves per model: the ONNX file plus tokenizer inputs.
struct ModelFiles {
    onnx: &'static str,
    additional: Vec<String>,
}

fn model_info(kind: &ModelKind) -> Result<ModelFiles> {
    match kind {
        ModelKind::Embed(m) => {
            let info = fastembed_model_info(m)
                .ok_or_else(|| anyhow!("no fastembed model info for '{}'", m.short_name()))?;
            let mut additional = info.additional_files.clone();
            additional.extend(tokenizer_files());
            Ok(ModelFiles {
                onnx: Box::leak(info.model_file.clone().into_boxed_str()),
                additional,
            })
        }
        ModelKind::Reranker(m) => {
            let info = TextRerank::get_model_info(m);
            let mut additional = info.additional_files.clone();
            additional.extend(tokenizer_files());
            Ok(ModelFiles {
                onnx: Box::leak(info.model_file.clone().into_boxed_str()),
                additional,
            })
        }
    }
}

fn tokenizer_files() -> Vec<String> {
    [
        "tokenizer.json",
        "config.json",
        "special_tokens_map.json",
        "tokenizer_config.json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl ModelFiles {
    fn required_files(&self) -> Vec<String> {
        let mut files = vec![self.onnx.to_string()];
        files.extend(self.additional.iter().cloned());
        files
    }
}

/// Fail fast when `kind` is not fully cached: check every file fastembed would
/// retrieve against the local hf-hub cache (pure filesystem, never downloads).
/// Returns `Ok(())` when the model is ready to load offline.
pub fn ensure_cached(kind: ModelKind, paths: &Paths) -> Result<()> {
    let cache_dir = effective_cache_dir(paths);
    let repo_id = kind.repo();
    let name = kind.name();
    let cache = Cache::new(cache_dir.clone());
    let repo = cache.repo(Repo::model(repo_id.to_string()));
    let files = model_info(&kind)?;

    let required = files.required_files();
    let missing: Vec<&str> = required
        .iter()
        .map(|f| f.as_str())
        .filter(|f| repo.get(f).is_none())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }

    let cache_root = repo_cache_dir(&cache_dir, repo_id);
    let shown: Vec<&str> = missing.iter().copied().take(3).collect();
    Err(anyhow!(
        "model '{}' is not downloaded ({} missing file(s): {}); \
         run `fila model download {}` (cache: {})",
        name,
        missing.len(),
        shown.join(", "),
        name,
        cache_root.display(),
    ))
}

/// Recursive on-disk size; `0` when the path does not exist.
fn dir_size(path: &Path) -> u64 {
    fn walk(path: &Path, total: &mut u64) {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => walk(&entry.path(), total),
                Ok(meta) => *total += meta.len(),
                Err(_) => {}
            }
        }
    }
    let mut total = 0;
    walk(path, &mut total);
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Env vars are process-wide; serialize the tests that touch them.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                std::env::remove_var("HF_HOME");
                std::env::remove_var("FILAMENT_MODEL_CACHE");
            }
        }
    }

    #[test]
    fn effective_cache_dir_prefers_hf_home_then_injected_cache() {
        let tmp = tempfile::tempdir().unwrap();

        let cache = tmp.path().join("models");
        let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());

        assert_eq!(effective_cache_dir(&paths), cache);

        let hf_home = tmp.path().join("hf");
        let _guard = EnvGuard {
            _lock: ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
        };
        unsafe { std::env::set_var("HF_HOME", &hf_home) };
        assert_eq!(effective_cache_dir(&paths), hf_home.join("hub"));
    }

    #[test]
    fn repo_cache_dir_matches_hf_hub_layout() {
        let dir = repo_cache_dir(Path::new("/cache"), "Xenova/all-MiniLM-L6-v2");
        assert_eq!(
            dir,
            PathBuf::from("/cache/models--Xenova--all-MiniLM-L6-v2")
        );
    }

    #[test]
    fn all_kinds_have_unique_names_and_repos() {
        let kinds = ModelKind::all();
        assert_eq!(kinds.len(), 19, "18 embedding models + the reranker");
        let mut names: Vec<_> = kinds.iter().map(|k| k.name()).collect();
        names.sort_unstable();
        let unique = names.len();
        names.dedup();
        assert_eq!(unique, names.len(), "duplicate short names: {names:?}");
    }

    #[test]
    fn from_name_round_trips_every_kind() {
        for kind in ModelKind::all() {
            let name = kind.name();
            assert_eq!(
                ModelKind::from_name(name),
                Some(kind),
                "round trip failed for {name}"
            );
        }
        assert_eq!(ModelKind::from_name("nope"), None);
    }

    #[test]
    fn ensure_cached_fails_on_empty_cache_without_creating_it() {
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("empty-cache");
        let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());
        let _guard = EnvGuard { _lock: lock };

        let kind = ModelKind::Embed(dgrep::embed::ModelType::default());
        let name = kind.name();
        let err = ensure_cached(kind, &paths).expect_err("empty cache must fail the preflight");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("fila model download"),
            "error must name the fix: {msg}"
        );
        assert!(msg.contains(name), "error must name the model: {msg}");
        assert!(!cache.exists(), "preflight must never create the cache dir");
    }

    #[test]
    fn list_is_empty_and_side_effect_free_on_a_fresh_cache() {
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("fresh-cache");
        let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());
        let _guard = EnvGuard { _lock: lock };

        let entries = list(&paths).unwrap();
        assert_eq!(entries.len(), 19);
        assert!(entries.iter().all(|e| !e.cached && e.bytes == 0));
        assert!(!cache.exists(), "listing must not create the cache dir");
    }

    #[test]
    fn gemma_required_files_include_external_data_sibling() {
        let kind = ModelKind::Embed(dgrep::embed::ModelType::EmbeddingGemma300MQ4);
        let files = model_info(&kind).unwrap();
        let required = files.required_files();
        assert!(required.contains(&"onnx/model_q4.onnx".to_string()));
        assert!(required.contains(&"onnx/model_q4.onnx_data".to_string()));
    }

    #[test]
    fn dir_size_sums_files_recursively() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(tmp.path().join("one"), vec![0u8; 10]).unwrap();
        std::fs::write(nested.join("two"), vec![0u8; 15]).unwrap();
        assert_eq!(dir_size(tmp.path()), 25);
        assert_eq!(dir_size(&tmp.path().join("missing")), 0);
    }
}
