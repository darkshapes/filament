# ref:search-config

These settings live in `[search]` in `fila.toml`. The matching CLI flags override
them for one run only; nothing a flag sets is written back to the file.

| Config key    | Type  | CLI flag  | Meaning                                  |
| ------------- | ----- | --------- | ---------------------------------------- |
| `max_results` | int   | `-m`      | Maximum total results per search         |
| `rerank`      | bool  | `-r`      | Neural reranking (slower, more accurate) |
| `rerank_top`  | int   | `-t`      | Number of top results to rerank          |
| `rrf_k`       | float | `--rrf-k` | RRF k parameter for score fusion         |
| `vector_only` | bool  | `-o`      | Vector-only search (disable hybrid FTS)  |