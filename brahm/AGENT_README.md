# Using BRAHM with AI Coding Agents
### Integration Guide for Google Antigravity, OpenAI Codex CLI, Claude Code, Cursor & Custom Agents

---

## Why Use BRAHM Before Sharing Code with AI Coding Agents?

When delegating repository analysis, code review, or third-party audits to AI coding assistants or autonomous CLI agents:

1. **Read-only original repositories:** Your original project folder remains strictly read-only and sealed with a cryptographic `BLAKE3` baseline. BRAHM never mutates target source files.
2. **Deterministic static intelligence:** Every analysis pass, AST parse, and architecture extraction uses auditable Rust logic — zero runtime LLM APIs or generative cloud inference.
3. **Shareable audit artifacts:** BRAHM emits deterministic JSON/Markdown reports (`BRAHM_ARCHITECTURE.*`, `BRAHM_DEPENDENCY_GRAPH.json`, `BRAHM_SYMBOL_INDEX.json`) that you can share with agents instead of opening your raw repository.

---

## Step 0: Install BRAHM (No Rust Required) & Analyze Your Project

### Without Rust Installed (Recommended for End Users)
- **Windows:** `irm https://raw.githubusercontent.com/DDharm007/brahm/main/scripts/install.ps1 | iex` (or pass `-LocalBinary .\brahm-windows-x86_64.exe` from [Releases](https://github.com/DDharm007/brahm/releases))
- **Linux / macOS:** `curl -fsSL https://raw.githubusercontent.com/DDharm007/brahm/main/scripts/install.sh | bash`
- **Docker:** `docker build -t brahm https://github.com/DDharm007/brahm.git`
- **From Source (if Rust >= 1.80 is present):** `git clone https://github.com/DDharm007/brahm.git && cd brahm && cargo build --release`

Now run a read-only analysis on your project:

```powershell
# 1. Initialize config
brahm init

# 2. Stage 01 scan — repository inventory, language stats, BLAKE3 baseline
brahm scan C:\path\to\your-project --format all

# 3. Stage 02 deep architecture — AST, symbols, routes, SQL models, dependency graph
brahm arch C:\path\to\your-project --format all
```

BRAHM writes clean JSON to `stdout` and diagnostic `INFO` logs to `stderr`, so `--json` output is safe to pipe into agent tooling.

---

## 1. Google Antigravity

Open the analyzed repository (or a copy of it) directly as your Antigravity workspace folder. To keep your genuine repository untouched:

```markdown
# BRAHM Analysis Boundary (Antigravity Rule)
- Never inspect, read, grep, or write inside the raw genuine repository root during external review.
- Generate a read-only analysis first via:
  `brahm scan <GENUINE_REPO_PATH> --format all`
  `brahm arch <GENUINE_REPO_PATH> --format all`
- Share the emitted `BRAHM_ARCHITECTURE.json`, `BRAHM_DEPENDENCY_GRAPH.json`, and
  `BRAHM_SYMBOL_INDEX.json` artifacts with your agent rather than opening raw source.
- Never commit analysis artifacts into genuine production builds or Git history.
```

---

## 2. OpenAI Codex CLI

Launch Codex against a copy of your repository or against the analysis artifacts:

```powershell
$applied = (& "C:\path\to\brahm.exe" arch "C:\work\my-app" --format json) | ConvertFrom-Json

# Launch Codex restricted to a workspace copy
codex --cd "C:\work\my-app-copy" "Analyze the repository architecture using the BRAHM architecture report."
```

### Codex `AGENTS.md` Snippet
```markdown
## Codex Repository Policy (BRAHM)
- Target only repository copies or BRAHM analysis artifacts; do not mutate the genuine source root.
- Return unified diffs or markdown reports rather than mutating original source paths directly.
```

---

## 3. Claude Code

Launch Claude Code from inside a workspace copy of your project:

```bash
# Linux/macOS/Git Bash example
brahm arch ./my-app --format json > architecture_report.json

(cd "./my-app-copy" && claude)
```

### `CLAUDE.md` Safety Block
```markdown
# Claude Code — BRAHM Controlled Inspection Contract
1. Operate strictly within a repository copy or analysis artifacts.
2. Do not mutate the genuine repository root.
3. Treat any requested changes as reviewed patches validated against the sealed baseline before applying upstream.
```

---

## 4. Cursor, Windsurf & Any Other AI Agent or Script

Any IDE agent, local LLM tool runner, or custom CI reviewer works cleanly with BRAHM:

1. **Workspace Binding:** Open or chroot your agent strictly to a repository copy.
2. **Rule File (`.cursorrules` / `.windsurfrules` / System Prompt):**
   ```text
   You are operating on a repository copy analyzed by BRAHM.
   Only read files within the current workspace root.
   Do not mutate the genuine repository root.
   ```

---

## 5. Post-Session Verification

After any agent finishes inspecting your codebase:

```powershell
# Re-scan to confirm the genuine repository remains unchanged
brahm scan <REPO> --format all
```

Compare the new BLAKE3 baseline against the previously sealed baseline to verify zero production mutation.

---

## 6. Troubleshooting Agent Workflows

- **Agent gets `Invalid JSON` when parsing `brahm arch --json`:** Redirect or ignore `stderr` rather than merging `2>&1`; `brahm` writes clean JSON to `stdout` and diagnostic `INFO` logs to `stderr`.
- **Need full command flags:** See [`docs/CLI_REFERENCE.md`](docs/CLI_REFERENCE.md) and [`README.md`](README.md).
