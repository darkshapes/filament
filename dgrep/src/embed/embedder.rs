use crate::info_print;
use anyhow::{anyhow, Result};
use fastembed::{EmbeddingModel as FastEmbedModel, InitOptions, TextEmbedding};
use ort::ep::CPU as CPUExecutionProvider;
use std::str::FromStr;

use crate::embed::providers;
use crate::paths::Paths;

use super::announce;
use super::batching::{self, BatchPlan, BatchTuning};

/// Available embedding models
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelType {
    // === MiniLM Family ===
    /// All-MiniLM-L6-v2 - 384 dimensions, fast and efficient
    AllMiniLML6V2,
    /// Quantized All-MiniLM-L6-v2 - 384 dimensions, faster
    #[default]
    AllMiniLML6V2Q,
    /// All-MiniLM-L12-v2 - 384 dimensions, better quality than L6
    AllMiniLML12V2,
    /// Quantized All-MiniLM-L12-v2 - 384 dimensions
    AllMiniLML12V2Q,
    /// Paraphrase-MiniLM-L6-v2 - 384 dimensions
    ParaphraseMLMiniLML12V2,

    // === BGE Family ===
    /// BGE Small EN v1.5 - 384 dimensions, good balance (DEFAULT)
    BGESmallENV15,
    /// Quantized BGE Small EN v1.5 - 384 dimensions, faster
    BGESmallENV15Q,
    /// BGE Base EN v1.5 - 768 dimensions, higher quality
    BGEBaseENV15,
    /// BGE Large EN v1.5 - 1024 dimensions, best BGE quality
    BGELargeENV15,

    // === Nomic Family ===
    /// Nomic Embed Text v1 - 768 dimensions
    NomicEmbedTextV1,
    /// Nomic Embed Text v1.5 - 768 dimensions, improved
    NomicEmbedTextV15,
    /// Quantized Nomic Embed Text v1.5 - 768 dimensions
    NomicEmbedTextV15Q,

    // === Specialized Models ===
    /// Jina Embeddings v2 Base Code - 768 dimensions, optimized for code
    JinaEmbeddingsV2BaseCode,
    /// Multilingual E5 Small - 384 dimensions, multilingual support
    MultilingualE5Small,
    /// MxBai Embed Large v1 - 1024 dimensions, high quality
    MxbaiEmbedLargeV1,
    /// ModernBERT Embed Large - 1024 dimensions, latest architecture
    ModernBertEmbedLarge,

    // === Gemma Family ===
    /// EmbeddingGemma 300M - 768 dimensions, compact multilingual model
    EmbeddingGemma300M,
    /// Quantized (4-bit) EmbeddingGemma 300M - 768 dimensions
    EmbeddingGemma300MQ4,
}

/// Version of the query/document prefix scheme, stored in index metadata.
/// Indexes with an older version may need re-indexing for models with document prefixes.
pub const PREFIX_VERSION: u64 = 1;

impl ModelType {
    pub fn to_fastembed_model(self) -> FastEmbedModel {
        match self {
            // MiniLM Family
            Self::AllMiniLML6V2 => FastEmbedModel::AllMiniLML6V2,
            Self::AllMiniLML6V2Q => FastEmbedModel::AllMiniLML6V2Q,
            Self::AllMiniLML12V2 => FastEmbedModel::AllMiniLML12V2,
            Self::AllMiniLML12V2Q => FastEmbedModel::AllMiniLML12V2Q,
            Self::ParaphraseMLMiniLML12V2 => FastEmbedModel::ParaphraseMLMiniLML12V2,
            // BGE Family
            Self::BGESmallENV15 => FastEmbedModel::BGESmallENV15,
            Self::BGESmallENV15Q => FastEmbedModel::BGESmallENV15Q,
            Self::BGEBaseENV15 => FastEmbedModel::BGEBaseENV15,
            Self::BGELargeENV15 => FastEmbedModel::BGELargeENV15,
            // Nomic Family
            Self::NomicEmbedTextV1 => FastEmbedModel::NomicEmbedTextV1,
            Self::NomicEmbedTextV15 => FastEmbedModel::NomicEmbedTextV15,
            Self::NomicEmbedTextV15Q => FastEmbedModel::NomicEmbedTextV15Q,
            // Specialized
            Self::JinaEmbeddingsV2BaseCode => FastEmbedModel::JinaEmbeddingsV2BaseCode,
            Self::MultilingualE5Small => FastEmbedModel::MultilingualE5Small,
            Self::MxbaiEmbedLargeV1 => FastEmbedModel::MxbaiEmbedLargeV1,
            Self::ModernBertEmbedLarge => FastEmbedModel::ModernBertEmbedLarge,
            Self::EmbeddingGemma300M => FastEmbedModel::EmbeddingGemma300M,
            Self::EmbeddingGemma300MQ4 => FastEmbedModel::EmbeddingGemma300MQ4,
        }
    }

    pub fn dimensions(&self) -> usize {
        match self {
            // 384 dimensions
            Self::AllMiniLML6V2
            | Self::AllMiniLML6V2Q
            | Self::AllMiniLML12V2
            | Self::AllMiniLML12V2Q
            | Self::ParaphraseMLMiniLML12V2
            | Self::BGESmallENV15
            | Self::BGESmallENV15Q
            | Self::MultilingualE5Small => 384,
            // 768 dimensions
            Self::BGEBaseENV15
            | Self::NomicEmbedTextV1
            | Self::NomicEmbedTextV15
            | Self::NomicEmbedTextV15Q
            | Self::JinaEmbeddingsV2BaseCode
            | Self::EmbeddingGemma300M
            | Self::EmbeddingGemma300MQ4 => 768,
            // 1024 dimensions
            Self::BGELargeENV15 | Self::MxbaiEmbedLargeV1 | Self::ModernBertEmbedLarge => 1024,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::AllMiniLML6V2 => "sentence-transformers/all-MiniLM-L6-v2",
            Self::AllMiniLML6V2Q => "sentence-transformers/all-MiniLM-L6-v2 (quantized)",
            Self::AllMiniLML12V2 => "sentence-transformers/all-MiniLM-L12-v2",
            Self::AllMiniLML12V2Q => "sentence-transformers/all-MiniLM-L12-v2 (quantized)",
            Self::ParaphraseMLMiniLML12V2 => "sentence-transformers/paraphrase-MiniLM-L6-v2",
            Self::BGESmallENV15 => "BAAI/bge-small-en-v1.5",
            Self::BGESmallENV15Q => "BAAI/bge-small-en-v1.5 (quantized)",
            Self::BGEBaseENV15 => "BAAI/bge-base-en-v1.5",
            Self::BGELargeENV15 => "BAAI/bge-large-en-v1.5",
            Self::NomicEmbedTextV1 => "nomic-ai/nomic-embed-text-v1",
            Self::NomicEmbedTextV15 => "nomic-ai/nomic-embed-text-v1.5",
            Self::NomicEmbedTextV15Q => "nomic-ai/nomic-embed-text-v1.5 (quantized)",
            Self::JinaEmbeddingsV2BaseCode => "jinaai/jina-embeddings-v2-base-code",
            Self::MultilingualE5Small => "intfloat/multilingual-e5-small",
            Self::MxbaiEmbedLargeV1 => "mixedbread-ai/mxbai-embed-large-v1",
            Self::ModernBertEmbedLarge => "lightonai/modernbert-embed-large",
            Self::EmbeddingGemma300M => "onnx-community/embeddinggemma-300m-ONNX",
            Self::EmbeddingGemma300MQ4 => "onnx-community/embeddinggemma-300m-ONNX (quantized)",
        }
    }

    /// Prefix the model expects in front of search queries.
    ///
    /// Several retrieval models are trained asymmetrically and perform noticeably
    /// worse when queries/documents are embedded without their task prefix.
    ///
    /// EmbeddingGemma carries no dgrep-side prefix: fastembed 5.17 does not
    /// inject Gemma's task prefixes either (no prefix logic in its embed path),
    /// so both directions stay "" and existing indexes remain valid.
    pub fn query_prefix(&self) -> &'static str {
        match self {
            Self::NomicEmbedTextV1
            | Self::NomicEmbedTextV15
            | Self::NomicEmbedTextV15Q
            | Self::ModernBertEmbedLarge => "search_query: ",
            Self::MultilingualE5Small => "query: ",
            Self::BGESmallENV15
            | Self::BGESmallENV15Q
            | Self::BGEBaseENV15
            | Self::BGELargeENV15
            | Self::MxbaiEmbedLargeV1 => {
                "Represent this sentence for searching relevant passages: "
            }
            _ => "",
        }
    }

    /// Prefix the model expects in front of indexed documents (code chunks).
    ///
    /// Changing this for a model invalidates existing indexes built with it,
    /// so bump `PREFIX_VERSION` whenever a document prefix changes.
    pub fn document_prefix(&self) -> &'static str {
        match self {
            Self::NomicEmbedTextV1
            | Self::NomicEmbedTextV15
            | Self::NomicEmbedTextV15Q
            | Self::ModernBertEmbedLarge => "search_document: ",
            Self::MultilingualE5Small => "passage: ",
            _ => "",
        }
    }

    /// Check if model is quantized (faster but slightly less accurate)
    pub fn is_quantized(&self) -> bool {
        matches!(
            self,
            Self::AllMiniLML6V2Q
                | Self::AllMiniLML12V2Q
                | Self::BGESmallENV15Q
                | Self::NomicEmbedTextV15Q
                | Self::EmbeddingGemma300MQ4
        )
    }

    /// Get a short identifier for the model (for filenames, etc.)
    pub fn short_name(&self) -> &'static str {
        match self {
            Self::AllMiniLML6V2 => "minilm-l6",
            Self::AllMiniLML6V2Q => "minilm-l6-q",
            Self::AllMiniLML12V2 => "minilm-l12",
            Self::AllMiniLML12V2Q => "minilm-l12-q",
            Self::ParaphraseMLMiniLML12V2 => "paraphrase-minilm",
            Self::BGESmallENV15 => "bge-small",
            Self::BGESmallENV15Q => "bge-small-q",
            Self::BGEBaseENV15 => "bge-base",
            Self::BGELargeENV15 => "bge-large",
            Self::NomicEmbedTextV1 => "nomic-v1",
            Self::NomicEmbedTextV15 => "nomic-v1.5",
            Self::NomicEmbedTextV15Q => "nomic-v1.5-q",
            Self::JinaEmbeddingsV2BaseCode => "jina-code",
            Self::MultilingualE5Small => "e5-multilingual",
            Self::MxbaiEmbedLargeV1 => "mxbai-large",
            Self::ModernBertEmbedLarge => "modernbert-large",
            Self::EmbeddingGemma300M => "gemma-300m",
            Self::EmbeddingGemma300MQ4 => "gemma-300m-q4",
        }
    }

    /// List all available models
    pub fn all() -> &'static [ModelType] {
        &[
            Self::AllMiniLML6V2,
            Self::AllMiniLML6V2Q,
            Self::AllMiniLML12V2,
            Self::AllMiniLML12V2Q,
            Self::ParaphraseMLMiniLML12V2,
            Self::BGESmallENV15,
            Self::BGESmallENV15Q,
            Self::BGEBaseENV15,
            Self::BGELargeENV15,
            Self::NomicEmbedTextV1,
            Self::NomicEmbedTextV15,
            Self::NomicEmbedTextV15Q,
            Self::JinaEmbeddingsV2BaseCode,
            Self::MultilingualE5Small,
            Self::MxbaiEmbedLargeV1,
            Self::ModernBertEmbedLarge,
            Self::EmbeddingGemma300M,
            Self::EmbeddingGemma300MQ4,
        ]
    }

    /// Parse model from string (for CLI)
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "minilm-l6" | "allminiml6v2" => Some(Self::AllMiniLML6V2),
            "minilm-l6-q" | "allminiml6v2q" => Some(Self::AllMiniLML6V2Q),
            "minilm-l12" | "allminiml12v2" => Some(Self::AllMiniLML12V2),
            "minilm-l12-q" | "allminiml12v2q" => Some(Self::AllMiniLML12V2Q),
            "paraphrase-minilm" => Some(Self::ParaphraseMLMiniLML12V2),
            "bge-small" | "bgesmallenv15" => Some(Self::BGESmallENV15),
            "bge-small-q" | "bgesmallenv15q" => Some(Self::BGESmallENV15Q),
            "bge-base" | "bgebaseenv15" => Some(Self::BGEBaseENV15),
            "bge-large" | "bgelargeenv15" => Some(Self::BGELargeENV15),
            "nomic-v1" | "nomicembedtextv1" => Some(Self::NomicEmbedTextV1),
            "nomic-v1.5" | "nomicembedtextv15" => Some(Self::NomicEmbedTextV15),
            "nomic-v1.5-q" | "nomicembedtextv15q" => Some(Self::NomicEmbedTextV15Q),
            "jina-code" | "jinaembeddingsv2basecode" => Some(Self::JinaEmbeddingsV2BaseCode),
            "e5-multilingual" | "multilinguale5small" => Some(Self::MultilingualE5Small),
            "mxbai-large" | "mxbaiembedlargev1" => Some(Self::MxbaiEmbedLargeV1),
            "modernbert-large" | "modernbertembedlarge" => Some(Self::ModernBertEmbedLarge),
            "gemma-300m" | "embeddinggemma300m" => Some(Self::EmbeddingGemma300M),
            "gemma-300m-q4" | "embeddinggemma300mq4" => Some(Self::EmbeddingGemma300MQ4),
            _ => None,
        }
    }
}

impl FromStr for ModelType {
    type Err = ();

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        // Default is quantized MiniLM-L6: fastest with best accuracy on benchmarks
        Self::parse(s).ok_or(())
    }
}

/// Fast embedding model using fastembed library
pub struct FastEmbedder {
    model: TextEmbedding,
    model_type: ModelType,
    batch_plan: BatchPlan,
}

impl FastEmbedder {
    /// Create a new embedder with default model
    pub fn new() -> Result<Self> {
        Self::with_model(ModelType::default())
    }

    /// Create a new embedder with specified model
    pub fn with_model(model_type: ModelType) -> Result<Self> {
        Self::with_model_and_paths(model_type, &Paths::from_env(), &BatchTuning::default())
    }

    /// Create a new embedder with specified model, resolving the model cache
    /// from the given `Paths`.
    pub fn with_model_and_paths(
        model_type: ModelType,
        paths: &Paths,
        tuning: &BatchTuning,
    ) -> Result<Self> {
        // One process, one session: the banner announces the first load only, so a
        // command that shares one service across search and sync prints it once.
        let announce = announce::first_load();
        if announce {
            info_print!("⧖ Loading embedding model: {}", model_type.name());
            info_print!("   Dimensions: {}", model_type.dimensions());
        }

        // Accelerator EPs from build features; CPU-with-arena only when none are
        // configured (ort falls back to CPU silently otherwise).
        let eps = providers::execution_providers();
        if announce {
            let names = providers::provider_names();
            if names.is_empty() {
                info_print!("   Execution provider: CPU (arena allocator)");
            } else {
                info_print!(
                    "   Attempting execution providers: {} (falling back to CPU if unavailable)",
                    names.join(", ")
                );
            }
        }
        let eps = if eps.is_empty() {
            vec![CPUExecutionProvider::default()
                .with_arena_allocator(true)
                .build()]
        } else {
            eps
        };

        let model = TextEmbedding::try_new(
            InitOptions::new(model_type.to_fastembed_model())
                .with_cache_dir(paths.model_cache().to_path_buf())
                .with_show_download_progress(true)
                .with_execution_providers(eps),
        )
        .map_err(|e| anyhow!("Failed to initialize embedding model: {}", e))?;

        if announce {
            info_print!("Model loaded successfully");
        }

        // The `///` line is picked up by docs-gen as the env-var purpose
        // (nearest preceding doc line); rustdoc ignores it inside the block.
        let env_size = {
            /// Batch size: `DGREP_BATCH_SIZE` env > `fila.toml` `[index]` `batching_size` > RAM-adaptive equation.
            #[allow(unused_doc_comments)]
            std::env::var("DGREP_BATCH_SIZE").ok()
        };
        let batch_plan = batching::resolve_batch_plan(
            tuning,
            model_type.dimensions(),
            env_size.as_deref(),
            batching::available_memory_mb(),
        );
        if announce {
            info_print!("   Batch size: {} ({})", batch_plan.size, batch_plan.source);
        }

        Ok(Self {
            model,
            model_type,
            batch_plan,
        })
    }

    /// Embed a batch of texts, processed in mini-batches of the resolved size.
    /// Batch size precedence: `DGREP_BATCH_SIZE` env (fixed size; invalid or
    /// zero values warn and fall through) > `fila.toml` `[index] batching_size` >
    /// RAM-adaptive equation (model dimensions and available memory).
    pub fn embed_batch(&mut self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        self.embed_batch_chunked(texts, self.batch_plan.size)
    }

    /// Embed a batch of texts with configurable mini-batch size
    pub fn embed_batch_chunked(
        &mut self,
        texts: Vec<String>,
        batch_size: usize,
    ) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }

        let mut all_embeddings = Vec::with_capacity(texts.len());

        // Process in mini-batches to avoid OOM with large models
        for chunk in texts.chunks(batch_size) {
            let text_refs: Vec<&str> = chunk.iter().map(|s| s.as_str()).collect();

            // No retry: ONNX inference failures here are deterministic (bad input or
            // broken model). Retrying cannot help.
            let embeddings = self
                .model
                .embed(text_refs, None)
                .map_err(|e| anyhow!("Failed to generate embeddings: {}", e))?;

            all_embeddings.extend(embeddings);
        }

        Ok(all_embeddings)
    }

    /// Embed a single text
    pub fn embed_one(&mut self, text: &str) -> Result<Vec<f32>> {
        let embeddings = self.embed_batch(vec![text.to_string()])?;
        embeddings
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("No embedding generated"))
    }

    /// Get the dimensionality of embeddings
    pub fn dimensions(&self) -> usize {
        self.model_type.dimensions()
    }

    /// Get the model name
    pub fn model_name(&self) -> &str {
        self.model_type.name()
    }

    /// Get the model type
    pub fn model_type(&self) -> ModelType {
        self.model_type
    }

    /// The resolved batch plan this embedder was built with. The batch layer owns
    /// its mini-batch slicing, so it takes the size from here instead of keeping
    /// its own constant.
    pub fn batch_plan(&self) -> BatchPlan {
        self.batch_plan
    }
}

impl Default for FastEmbedder {
    fn default() -> Self {
        Self::new().expect("Failed to create default embedder")
    }
}
