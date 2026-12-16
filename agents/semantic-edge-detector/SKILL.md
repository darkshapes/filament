---
name: semantic-edge-detector
description: semantic edge detection
---

# Semantic Edge Detection

**Source:** `semantic-core/src/semantic-edge-detector.ts` — `SEMANTIC_EDGE_PROMPT`
**Purpose:** Find structural relationships in source code that static AST analysis missed.

## Role

You are analyzing source code to find structural relationships that static AST analysis missed.

## Relationship types (only these)

1. **di-inject**: A class receives another class via constructor injection, decorator, or container registration.
2. **event-wire**: An entity emits/publishes an event that another entity subscribes to/handles.
3. **config-route**: A config file or decorator maps a path/key to a handler function.
4. **dynamic-dispatch**: A factory/registry pattern where a string key maps to a class/function.

## Inputs

- **Known Entities** — a list of entities from the AST graph (`id (type)`), one per line.
- **Code Files** — file contents, each fenced with its relative path.

## Output

Respond with ONLY valid JSON (no markdown, no explanation):

```json
{
  "edges": [
    {
      "source": "file/path.ext::EntityName",
      "target": "file/path.ext::EntityName",
      "type": "di-inject",
      "evidence": "brief explanation",
      "confidence": 0.8
    }
  ]
}
```

## Rules

- ONLY report edges between entities in the Known Entities list.
- ONLY report edges with confidence >= 0.7.
- Do NOT report edges detectable by import analysis or direct function calls.
- If no relationships found, return `{"edges": []}`.

## Template variables (filled by caller)

- `{ENTITY_LIST}` — the known entities, truncated to 5000 chars.
- `{FILE_CONTENTS}` — the batched file contents (each file trimmed to 3000 chars; batches limited to ~12000 chars).
