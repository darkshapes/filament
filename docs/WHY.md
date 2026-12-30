---
language:
  - en
library_name: filament
license_name: blessing
description: Justification for the software's existence
---

# Why

## Built Different

`filament` is a small, specializd and independent free software CLI command. It runs in the private space of your powered personal computer and performs at the maximum speed of your processors, memory, disk, and bus. Its results are as deterministic as possible using a [heuristic-first approach](https://anvaka.github.io/rules-of-ml/) to create reproducible results from transparent and predictable behavior.

`filament `is a substitute for a task that massive, generalized, and expensive software-as-a-service would perform. These services rely on the private space of someone else's datacenter and intent, performing at the maximum speed of your connection. Their results trend towards stochastic using deep learning, GPUs, and unfathomable amounts of code and text datasets to create results through an opaque process that is challenging to replicate and impossible to reproduce over time.

All solutions are a trade-off.

## Design Approach

`filament` is a read-only code analysis tool, a hybrid of ast parsing, vector search, m25, graphing, and machine learning. The project is named after [_galaxy filaments_](https://en.wikipedia.org/wiki/Galaxy_filament), the thread shapes of superclustered galaxies spanning the known universe.

The "Plasma" logo represents the [_filament_](https://en.wikipedia.org/wiki/Incandescent_light_bulb) concept of a thin heated element central to lightbulbs,
the phenomeon known as a [_solar filament_](https://en.wikipedia.org/wiki/Solar_prominence), the [_thermoplastics_](https://en.wikipedia.org/wiki/3D_printing_filament) used for 3d printing,
and other similar representations of filament. The form also suggests the computational ideas of recursion, repetition, and heirarchial structures.

As such, core philosophy is externalized. Explicitly:

```text
- thinness      : minimalism, focused objectives, trim unnecessary features
- resilience    : work extremely fast and repeatably (heat as the source/by-product of activity)
- immensity     : chart and search extraordinarily large code bases, or multiple repositories
- eternality    : few dependencies, offline operation, no provider or harness plugin allegiances
```

## Prior Art Comparison

A chart of differences between code analysis tools (and an attempt at non-judgemental impartiality)
Pat: pattern
Sem: Semantic
Net: network use other than model download
D/L: model download during runtime

| Name           | Language   | Pat | Sem | Graph | MCP | Plugins | Net | D/L | `.rs`k | `\*` k | Notes                                    | GitHub URL             |
| -------------- | ---------- | --- | --- | ----- | --- | ------- | --- | --- | ------ | ------ | ---------------------------------------- | ---------------------- |
| filament       | rust       | ✓   | ✓   | ✓     |     |         |     |     | 40     |        | this package                             | darkshapes/filament    |
| demongrep      | rust       | ✓   | ✓   |       | ✓   | ✓       |     | ✓   | 12     |        | included in filament `dgrep`             | yxanul/demongrep       |
| osgrep         | typescript | ✓   | ✓   |       | ✓   | ✓       |     | ✓   |        | 12     | vendor unlocked `mgrep`                  | Ryandonofrio3/osgrep   |
| mgrep          | typescript | ✓   | ✓   |       | ✓   | ✓       | ✓   | ✓   |        | 4      | cloud, web search, web acct              | mixedbread-ai/mgrep    |
| zvec-grep (zg) | rust       | ✓   | ✓   | ✓     | ✓   | ✓       | ✓   | ✓   | 230    | 508    | similar, diff goals,                     | zvec-ai/zvec-grep      |
| anvil          | typescript | ✓   | ✓   | ✓     | ✓   | ✓       | ✓   | ✓   |        | 41     | project inspo, hardcode prompts          | Mirrowel/Anvil/        |
| codesearch     | rust       | ✓   | ✓   |       | ✓   | ✓       |     | ✓   | 201    | 250    | bigger models, multi-repo, token compact | flupkede/codesearch    |
| codesearch     | c#         | ✓   |     |       |     |         |     |     |        | 3.9    | regex only, ephemeral                    | torunf/CodeSearch      |
| ast-grep       | rust       | ✓   |     |       | ✓   | ✓       |     |     | 49     | 104    | for rewriting operations                 | ast-grep/ast-grep      |
| anvil          | typescript | ✓   | ✓   | ✓     | ✓   | ✓       | ✓   | ✓   |        | 285    | dashboard, llm orchestration pipe        | esanmohammad/Anvil/    |
| codegraph      | typescript | ✓   | ✓   | ✓     | ✓   | ✓       | ✓   |     | 148    | 400    | agent editor integration                 | colbymchenry/codegraph |

abhigyanpatwari/GitNexus
ripwire
lemoncrow
atomic
lsp-agent
ripwire
