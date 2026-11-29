---
name: gamevault-release
description: Use for GameVault app version bumps, release preparation, changelogs and building or verifying the Windows NSIS installer. Run release checks and prepare artifacts for publication.
---

# Prepare a GameVault release

This workflow covers the desktop `vX.Y.Z` releases and Tauri signing. For an independent Cloud `cloud-vX.Y.Z` release, apply `gamevault-cloud-deploy` and use its separate GitHub Actions workflow and signing key.

1. Read `AGENTS.md`, `docs/UPDATER.md` and the CI and release workflows in `.github/workflows/`. Check Git status, identify the previous release tag and inspect the complete candidate diff, including intended local changes. Ask `reviewer` to check correctness, regressions and CPU/RAM risk. Ask `qa_tester` to run the checks and verify release artifacts independently. Coordinate build commands that share output directories.
2. Verify the intended version in `package.json`, its root entries in `package-lock.json`, the GameVault package in `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Use the verified changes to write `docs/releases/vX.Y.Z.md`, which the release workflow also uses in the updater manifest.
3. Run the full frontend and Rust suites, type check, production frontend build, Rust formatting, tracker build and Clippy as defined in `.github/workflows/ci.yml`. Fix blocking findings in scope and rerun the affected checks. Report any blocked checks accurately.
4. Build the Windows NSIS installer using the repository's `npm run tauri -- build --bundles nsis --ci`. Follow `docs/UPDATER.md` for signing. Keep credentials out of source and logs. If a disposable key is used for a local packaging check, label the result as a test artifact. Verify the installer in `src-tauri/target/release/bundle/nsis` and the matching updater signature and manifest when available. The workflow uses `scripts/write-updater-manifest.mjs` for the manifest.
5. On a release request, apply the Git and GitHub rules in `AGENTS.md`: commit as the configured author with the Codex trailer, push the reviewed and tested release commit and matching tag, and monitor GitHub Actions through publication. Verify GitHub co-authorship and the published installer, signature and updater manifest. Report the release URL, installer location, signing status, exact checks and results, and any remaining manual verification.
