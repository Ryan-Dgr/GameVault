---
name: gamevault-bugfix
description: Use for GameVault bug reports, broken behavior, crashes and regressions. Reproduce and diagnose the problem, implement the fix and verify the affected behavior.
---

# Fix a GameVault bug

1. Start with the repository's `AGENTS.md`, the current Git status and the failing path. Reproduce the behavior when possible. Record the steps, launch mode, actual behavior and expected result. Use Git history to identify meaningful changes when the problem is a regression.
2. For complex or cross-layer bugs, delegate independent investigation to `debugger`. Give it the original symptoms and the relevant paths. Use its evidence to confirm the cause and write observable acceptance criteria.
3. Keep the application edits with the main agent. Fix the cause and add focused regression coverage when automation can reproduce it. Use the checks in `AGENTS.md` and a disposable GameVault profile for tests that write data.
4. For complex fixes, delegate independent diff review to `reviewer` and acceptance checks to `qa_tester`. Send the current diff, acceptance criteria and relevant paths. Run their work in parallel when they can operate independently. If a role is unavailable, use an available subagent with the equivalent brief, or perform the check directly and report how it was verified.
5. Resolve confirmed findings and rerun affected checks. Stop when the acceptance criteria and blocking findings are resolved or a specific blocker prevents further progress. Report the cause, the changes, commands and results, and any checks that still need a physical controller, an installed game or user interaction.
6. Once the fix is tested and reviewed, apply the Git and GitHub rules in `AGENTS.md`: commit as the configured author with the Codex trailer, push normally and verify GitHub co-authorship.
