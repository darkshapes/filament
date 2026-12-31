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

`filament `is a software substitute for a task that massive, generalized, and expensive software-as-a-service would perform. These services rely on the private space of someone else's datacenter and intent, performing at the maximum speed of your connection. Their results trend towards stochastic using deep learning, GPUs, and unfathomable amounts of code and text datasets to create results through an opaque process that is challenging to replicate and impossible to reproduce over time.

All solutions are a trade-off.

### Design Approach

`filament` is a read-only code analysis tool, a hybrid of ast parsing, vector search, m25, rerank fusion, graphing, and machine learning. The project is named after [_galaxy filaments_](https://en.wikipedia.org/wiki/Galaxy_filament), the thread shapes of superclustered galaxies spanning the known universe.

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

### Prior Art Comparison

Chart of differences between code analysis tools. Best attempts at impartiality.

> [!NOTE]
> Key:
>
> - WAN: network use other than model download
> - D/L: model download during runtime
> - RLOC: Rust lines of code (in thousands)
> - \*LOC All lines of code (in thousands)

#### Similar Purpose and Category

| Name      | Lang | Pattern | Semantic | Graph | MCP | Plugin | WAN | D/L | RLOC | \*LOC | Notes                               | GitHub URL           |
| --------- | ---- | ------- | -------- | ----- | --- | ------ | --- | --- | ---- | ----- | ----------------------------------- | -------------------- |
| filament  | rust | ✓       | ✓        | ✓     |     |        |     |     | 40   |       | CLI + code only local scan          | darkshapes/filament  |
| ripwire   | c++  | ✓       |          | ✓     | ✓   |        | ✓   |     |      | 50    | spiritual siblings                  | redhat-et/ripwire    |
| codeseek  | rust | ✓       | ✓        | ✓     | ✓   | ✓      | ✓   | ✓   | 45   |       | claude code only                    | CodeBendKit/codeseek |
| anvil     | ts   | ✓       | ✓        | ✓     | ✓   | ✓      | ✓   | ✓   |      | 41    | unmaintained, hardcoded LLM prompts | Mirrowel/Anvil/      |
| ck        | rust | ✓       | ✓        |       | ✓   |        | ✓   | ✓   | 25   |       | vs code extension TUI/IDE           | BeaconBay/ck         |
| demongrep | rust | ✓       | ✓        |       | ✓   | ✓      |     | ✓   | 12   |       | smaller scope, no graph             | yxanul/demongrep     |
| osgrep    | ts   | ✓       | ✓        |       | ✓   | ✓      |     | ✓   |      | 12    | indie `mgrep`, not hybrid BM25/RRF  | Ryandonofrio3/osgrep |
| mgrep     | ts   | ✓       | ✓        |       | ✓   | ✓      | ✓   | ✓   |      | 4     | cloud, web search, web acct req     | mixedbread-ai/mgrep  |

#### Similar Purpose and Category but Different Scale

| Name           | Lang   | Pat | Sem | Graph | MCP | Plug | WAN | D/L | RLOC | \*LOC | Notes                              | GitHub URL              |
| -------------- | ------ | --- | --- | ----- | --- | ---- | --- | --- | ---- | ----- | ---------------------------------- | ----------------------- |
| ast-grep       | rust   | ✓   |     |       | ✓   | ✓    |     |     | 49   | 104   | for rewriting operations           | ast-grep/ast-grep       |
| graphify       | python | ✓   |     | ✓     | ✓   | ✓    | ✓   | ✓   |      | 352   | multimedia, hosted tiers           | Graphify-Labs/graphify  |
| codesearch     | rust   | ✓   | ✓   |       | ✓   | ✓    |     | ✓   | 201  | 250   | multi-repo fan, bigger models      | flupkede/codesearch     |
| zvec-grep (zg) | rust   | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   | ✓   | 226  | 313   | suite, multimedia, no blast radius | zvec-ai/zvec-grep       |
| lemoncrow      | py/ts  | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   | ✓   |      | 678   | suite, benches, hosted tiers       | lemoncrow-lab/lemoncrow |

#### Similar Purpose but Categorically Different

| Name                | Lang  | Pat | Sem | Graph | MCP | Plug | WAN | D/L | RLOC | \*LOC    | Notes                        | GitHub URL                   |
| ------------------- | ----- | --- | --- | ----- | --- | ---- | --- | --- | ---- | -------- | ---------------------------- | ---------------------------- |
| codesearch          | c#    | ✓   |     |       |     |      |     |     |      | 4        | regex only                   | torunf/CodeSearch            |
| anvil               | ts    | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   | ✓   |      | 285      | dashboard, llm suite         | esanmohammad/Anvil/          |
| codegraph           | ts    | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   |     | 148  | 400      | agent editor integration     | colbymchenry/codegraph       |
| gitnexus            | ts    | ✓   |     | ✓     | ✓   | ✓    | ✓   |     |      | 663      | local web-ui?, agent suite   | abhigyanpatwari/GitNexus     |
| atomic              | rust  | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   | ✓   | 783  |          | SCM ver ctrl, semantic graph | atomicdotdev/atomic          |
| repowise            | py/ts | ✓   | ✓   | ✓     | ✓   | ✓    | ✓   | ✓   |      | 2267     | Agent-intelligence platform  | repowise-dev/repowise        |
| codebase-memory-mcp | c/ts  | ✓   |     | ✓     | ✓   | ✓    | ✓   | ✓   |      | 754/5000 | LSP typing, infa trace       | DeusData/codebase-memory-mcp |
