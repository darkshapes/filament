# BRAHM Security Model & Ethical Engineering Guarantees

## 1. Non-Negotiable Core Guarantees

1. **Pure Deterministic Execution (Zero Runtime AI):** BRAHM uses zero runtime LLM APIs or generative cloud inference. Every parse, classification, and integrity verification uses auditable Rust logic.
2. **Read-Only Original Repositories:** Target repositories scanned by Stage 01–02 are never mutated, executed, or contaminated.
3. **Secret Stripping & Telemetry Data Minimization:** `.env`, `.env.*`, `*.pem`, `*.key`, and private key files are excluded from hashing and AST parsing.
4. **GitHub & Network Discipline:** GitHub URL inputs reject embedded plaintext credentials (`token@github.com`) and shell characters.
5. **No Actor Attribution Claim:** BRAHM observes static repository structure only and does not attempt to attribute human vs. AI identity.

---

## 2. Explicit Scope Boundaries & Technical Honesty

- **No Prevention Claim:** BRAHM performs static read-only analysis; it does not prevent reverse engineering or unauthorized copying.
- **No Public GitHub Stealth Selective Serving:** Selective inspection views are not provided through deceptive public GitHub multiplexing.
