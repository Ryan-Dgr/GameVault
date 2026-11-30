---
name: gamevault-feature
description: Use for requested new GameVault features and improvements to working behavior. Define acceptance criteria, implement the capability and verify it against existing workflows.
---

# Implement a GameVault feature

Apply the workflow level and PR rules in `AGENTS.md`.

1. Define observable acceptance criteria for the feature, affected workflows and data compatibility. Inspect relevant entry points and cross-layer contracts. For background work, identify lifecycle and idle CPU and RAM costs.
2. Reuse existing logic and verify new behavior and relevant failure paths with focused checks. Follow the disposable profile guidance in `AGENTS.md`.
3. At STANDARD or DEEP, use `reviewer` for a distinct correctness gap or `qa_tester` for uncovered acceptance checks when needed. Resolve blocking findings, rerun affected checks and report results and any remaining manual verification.
