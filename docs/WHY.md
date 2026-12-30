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
>
> - WAN: network use other than model download
> - D/L: model download during runtime
> - RLOC: Rust lines of code (in thousands)
> - \*LOC All lines of code (in thousands)

#### Similar Purpose And Category

| Name           | Language   | Pattern | Semantic | Graph | MCP | Plugins | WAN | D/L | RLOC | \*LOC | Notes                                   | GitHub URL              |
| -------------- | ---------- | ------- | -------- | ----- | --- | ------- | --- | --- | ---- | ----- | --------------------------------------- | ----------------------- |
| filament       | rust       | ✓       | ✓        | ✓     |     |         |     |     | 40   |       | this package, `fila`, code only scan    | darkshapes/filament     |
| ripwire        | c++        | ✓       |          | ✓     | ✓   |         | ✓   |     |      | 50    | spiritual siblings                      | redhat-et/ripwire       |
| demongrep      | rust       | ✓       | ✓        |       | ✓   | ✓       |     | ✓   | 12   |       | smaller scope, no graph                 | yxanul/demongrep        |
| ast-grep       | rust       | ✓       |          |       | ✓   | ✓       |     |     | 49   | 104   | for rewriting operations                | ast-grep/ast-grep       |
| osgrep         | typescript | ✓       | ✓        |       | ✓   | ✓       |     | ✓   |      | 12    | indie `mgrep`, not hybrid BM25/RRF      | Ryandonofrio3/osgrep    |
| zvec-grep (zg) | rust       | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   | ✓   | 226  | 313   | suite-esque, all files, no blast radius | zvec-ai/zvec-grep       |
| mgrep          | typescript | ✓       | ✓        |       | ✓   | ✓       | ✓   | ✓   |      | 4     | cloud, web search, web acct             | mixedbread-ai/mgrep     |
| lemoncrow      | python/ts  | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   | ✓   |      | 678   | hosted, agent suite, benches            | lemoncrow-lab/lemoncrow |
| codesearch     | rust       | ✓       | ✓        |       | ✓   | ✓       |     | ✓   | 201  | 250   | big models, multi-repo fan              | flupkede/codesearch     |

#### Similar Purpose, Categorically Different

| Name       | Language   | Pattern | Semantic | Graph | MCP | Plugins | WAN | D/L | RLOC | \*LOC | Notes                        | GitHub URL               |
| ---------- | ---------- | ------- | -------- | ----- | --- | ------- | --- | --- | ---- | ----- | ---------------------------- | ------------------------ |
| codesearch | c#         | ✓       |          |       |     |         |     |     |      | 4     | regex only                   | torunf/CodeSearch        |
| anvil      | typescript | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   | ✓   |      | 41    | inspo, hardcoded prompts     | Mirrowel/Anvil/          |
| anvil      | typescript | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   | ✓   |      | 285   | dashboard, llm suite         | esanmohammad/Anvil/      |
| codegraph  | typescript | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   |     | 148  | 400   | agent editor integration     | colbymchenry/codegraph   |
| gitnexus   | typescript | ✓       |          | ✓     | ✓   | ✓       | ✓   |     |      | 663   | local web-ui?, agent suite   | abhigyanpatwari/GitNexus |
| atomic     | rust       | ✓       | ✓        | ✓     | ✓   | ✓       | ✓   | ✓   | 783  | 783   | SCM ver ctrl, semantic graph | atomicdotdev/atomic      |
