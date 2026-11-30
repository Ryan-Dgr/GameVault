---
name: gamevault-bugfix
description: Use for GameVault bug reports, broken behavior, crashes and regressions. Reproduce and diagnose the problem, implement the fix and verify the affected behavior.
---

# Fix a GameVault bug

Apply the workflow level and PR rules in `AGENTS.md`.

1. Reproduce the failing path when possible. Record expected behavior, observed behavior and launch mode. Use relevant Git history for regressions. At STANDARD or DEEP, delegate to `debugger` if independent diagnosis would resolve a specific uncertainty.
2. Fix the cause and add focused regression coverage where automation can reproduce it. Use a disposable GameVault profile for checks that write data.
3. Use `reviewer` for a distinct review gap or `qa_tester` for acceptance checks the main agent has yet to cover. Resolve blocking findings and rerun affected checks. Report the cause, results and any outstanding manual verification.
