---
name: gamevault-release
description: Use for GameVault app version bumps, release preparation, changelogs and building or verifying the Windows NSIS installer. Run release checks and prepare artifacts for publication.
---

# Prepare a GameVault release

Apply the workflow level, PR rules and publication approval in `AGENTS.md`. Desktop `vX.Y.Z` uses Tauri signing. For Cloud `cloud-vX.Y.Z`, use `gamevault-cloud-deploy` and its separate signing and publication workflow.

1. Read `docs/UPDATER.md` and the relevant CI and release workflows. Identify the previous desktop tag and inspect the complete candidate diff. Use `reviewer` or `qa_tester` for distinct review or verification gaps. Share valid results and coordinate builds that share output directories.
2. Verify the intended version in `package.json`, its root entries in `package-lock.json`, the GameVault package in `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Use the verified changes to write `docs/releases/vX.Y.Z.md`, which the release workflow also uses in the updater manifest.
3. Verify the full desktop CI suite for the release candidate. Reuse valid results for the same inputs, run missing checks, and rerun affected checks after fixes.
4. Build the Windows NSIS installer using the repository's `npm run tauri -- build --bundles nsis --ci`. Follow `docs/UPDATER.md` for signing. Keep credentials out of source and logs. If a disposable key is used for a local packaging check, label the result as a test artifact. Verify the installer in `src-tauri/target/release/bundle/nsis` and the matching updater signature and manifest when available. The workflow uses `scripts/write-updater-manifest.mjs` for the manifest.
5. Deliver the reviewed candidate through a feature-branch PR. After required CI passes, the PR merges and the user explicitly approves stable publication, tag the reviewed desktop release revision and monitor GitHub Actions through publication. Verify the published installer, signature and updater manifest, and report the release URL and any outstanding verification.
