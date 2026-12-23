---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Justification for the software's existence
---

# Why

## Built Different

`filament` is a small, specializd and independent free software CLI command. It runs in the private space of your powered personal computer and performs at the maximum speed of your processors, memory, disk, and bus. Its results are as deterministic as possible using a [heuristic-first approach](https://anvaka.github.io/rules-of-ml/) to create reproducible results from transparent and predictable behavior.

`filament `is a substitute for a task that massive, generalized, and expensive software-as-a-service would perform. These services rely on the private space of someone else's datacenter and intent, performing at the maximum speed of your connection. Their results trend towards stochastic using deep learning, GPUs, and unfathomable amounts of code and text datasets to create results through an opaque process that is challenging to replicate and impossible to reproduce over time.

All solutions are a trade-off.

## Prior Art Comparison

| name       | language   | difference                           | url                                       |
| ---------- | ---------- | ------------------------------------ | ----------------------------------------- |
|            |            |                                      | https://github.com/zvec-ai/zvec-grep/     |
| codesearch | rust       | just vector search, larger models    | https://github.com/flupkede/codesearch    |
| demongrep  | rust       | just vector search, mcp              | https://github.com/yxanul/demongrep       |
| anvil      | typescript | mostly reprompts to external llms    | https://github.com/Mirrowel/Anvil/        |
| anvil      | typescript | limited chunking                     | https://github.com/esanmohammad/Anvil/    |
| osgrep     | typescript | just vector search                   | https://github.com/Ryandonofrio3/osgrep   |
| mgrep      | typescript | just vector search, locked into mxai | https://github.com/mixedbread-ai/mgrep    |
| codegraph  | typescript | just graphing                        | https://github.com/colbymchenry/codegraph |
