---
name: gamevault-feature
description: Use for requested new GameVault features and improvements to working behavior. Define acceptance criteria, implement the capability and verify it against existing workflows.
---

# Implement a GameVault feature

1. Read the repository's `AGENTS.md` and inspect the existing entry points, data flow and tests before changing code. Check related React, Tauri IPC and Rust interfaces where the feature crosses layers. For unfamiliar or complex paths, ask `debugger` to trace architecture and edge cases before implementation.
2. Define observable acceptance criteria from the request. Include relevant existing workflows and data compatibility. For background work, identify when it starts and stops, what it costs while idle, and how to verify that cost.
3. Keep application edits with the main agent. Reuse existing logic and keep CPU and RAM overhead low. Add focused automated tests for the new behavior and its supported failure paths. Use the commands and disposable profile guidance in `AGENTS.md`.
4. For substantial or cross-layer features, ask `qa_tester` to exercise the acceptance criteria and `reviewer` to independently review the diff. Run them in parallel when independent. Resolve confirmed findings and rerun affected checks until the automated criteria pass or a specific blocker prevents progress.
5. Report what changed, the exact checks run and their results, review findings and any verification that needs real hardware or user interaction. If a named role is unavailable, use an equivalent available subagent or identify the checks you performed directly.
6. Once the feature is tested and reviewed, apply the Git and GitHub rules in `AGENTS.md`: commit as the configured author with the Codex trailer, push normally and verify GitHub co-authorship.
