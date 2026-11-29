# GameVault project instructions

GameVault is a lightweight Windows x64 game launcher built with React, TypeScript, Vite and Tauri 2. Preserve existing behavior and user data while keeping CPU use and memory overhead low.

## Where to work

- `src/App.tsx` owns desktop navigation, fullscreen transitions and launch feedback. Controller polling and input mapping live in `src/hooks/useController.ts` and `src/services/controller.ts`.
- `src-tauri/src/commands.rs` exposes the desktop commands. `launching.rs` and `low_ram.rs` handle launch and exit. `tracking.rs`, `bin/tracker.rs` and `database.rs` handle process observation and session history.
- `src/services/models.ts` is generated from Rust. When changing shared DTOs, run `cargo test --manifest-path src-tauri/Cargo.toml --lib export_frontend_types -- --ignored` and verify the frontend contract test.

## Behavior to preserve

- Keep keyboard, mouse and controller usable together. When changing input behavior, check focus, fullscreen transitions, controller reconnects and listener or polling cleanup.
- **Keep GameVault open** records sessions and leaves the window open. **Low RAM + Tracking** closes the UI after handoff and leaves a session-scoped helper. **Strict Low RAM** closes the UI without starting a helper. Keep Steam, Epic and game processes independent of launcher cleanup.
- Preserve saved preferences, library entries, artwork and session data. Use an absolute disposable `GAMEVAULT_DATA_DIR` for tests that write data or create synthetic sessions.
- Trace bugs to their cause before editing. Add focused coverage for reproducible regressions where automation can exercise them. Keep unrelated edits and dependency changes out of the patch.

## Run and verify

Run these commands from the repository root in PowerShell. Use `npm ci` to install locked frontend dependencies.

| Scope | Commands |
| --- | --- |
| Windows desktop | `npm run tauri dev` builds the sidecar and opens the desktop app. `npm run dev` starts the frontend preview. |
| Frontend | `npm test`, `npx tsc --noEmit`, `npm run build` |
| Rust | `cargo fmt --manifest-path src-tauri/Cargo.toml --check`, `node scripts/build-tracker.mjs`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` |
| Launch lifecycle | Build the release sidecar with `node scripts/build-tracker.mjs --release`, then run `./scripts/Test-TrackingLifecycle.ps1 -Configuration release` on Windows. |

Run the checks relevant to the change. For changes across IPC or the launch lifecycle, verify both the frontend and Rust. Report the checks actually run and distinguish simulated input from a physical controller and fixture processes from real games.

## Automatic skill selection

Select and read the applicable GameVault skill based on the requested work. A skill mention is optional.

| Request | Skill |
| --- | --- |
| Design, implement or verify GameVault Cloud, its self-hosted backend, private networking or remote PC and streaming integration | `gamevault-cloud` |
| Publish a stable Cloud build, migrate or update the Docker deployment, or update and roll back Windows Cloud tools | `gamevault-cloud-deploy` |
| Diagnose or fix broken behavior, bugs or regressions | `gamevault-bugfix` |
| Add a feature or improve existing behavior that works as designed | `gamevault-feature` |
| Bump the app version, prepare a release, or build or verify a Windows installer | `gamevault-release` |

For a request that covers implementation and release preparation, use the bugfix or feature skill for the implementation and the release skill for packaging and release verification. Read the applicable `.agents/skills/<skill>/SKILL.md` before starting that phase.

For GameVault Cloud work, use `gamevault-cloud` as the primary skill and follow its cloud architecture and independent security review workflow. Use `gamevault-release` for desktop packaging or release phases in the same task. Production server deployment requires separate, explicit authorization. Before pushing, check for deployment triggers on the destination branch or tag. Use a destination without a production deployment trigger unless the deployment is authorized.

At the start of each task, briefly name the selected skill and report any subagents already invoked. Announce additional skills when switching phases. Follow each skill's delegation instructions for `debugger`, `reviewer` and `qa_tester`, with application edits owned by the main agent. In the result, list the subagents actually invoked and the checks they performed. Report checks done directly when no subagent took them on.

## Git and GitHub

- The main agent owns Git mutations. Automatically commit and push completed, tested and reviewed GameVault changes to the appropriate GitHub branch. Keep the commit scoped to the completed work. Resolve blocking review findings and rerun affected checks first. Inspect the full range of commits that the push would send, including pre-existing local commits. Never push failed, unreviewed or out-of-scope changes.
- Use the configured Git identity as the primary author. Include this exact trailer in every new commit containing Codex contributions, separated from the commit text by a blank line:

  ```text
  Co-authored-by: chatgpt-codex-connector[bot] <199175422+chatgpt-codex-connector[bot]@users.noreply.github.com>
  ```

- Verify the author and trailer locally before pushing. After pushing, use the authenticated GitHub CLI to verify that GitHub attributes the commit to the primary author and recognizes Codex as a co-author. Query the commit's GraphQL `authors` field for resolved GitHub identities if needed. Report unresolved attribution and preserve existing history.
- Check CLI authentication with `gh auth status --hostname github.com` and confirm the repository and target branch before pushing. Use ordinary, non-force pushes. Never force-push or rewrite existing history. If the remote rejects a push, inspect the branch state and follow the repository's normal integration procedure.

## Releases

Match the version in both manifests, both lockfiles and `src-tauri/tauri.conf.json`. Add `docs/releases/vX.Y.Z.md`. An explicit request to release a version authorizes publication. A version bump, installer build or release-preparation request alone stops at preparation. On a release request, automatically push the reviewed and tested release commit, then create and push its matching version tag. Follow the existing GitHub Actions workflow through Windows checks, signing, upload and publication. Verify the published release has the Windows NSIS installer, its `.sig` file and `latest.json`. Keep signing secrets out of the repo and logs.

See [architecture](docs/ARCHITECTURE.md), [tracking and performance](docs/PERFORMANCE.md) and [the updater](docs/UPDATER.md) for details.
