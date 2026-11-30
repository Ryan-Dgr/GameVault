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

## Workflow levels

Select and briefly announce the workflow level and applicable skills. Honor an explicit LIGHT, STANDARD or DEEP request while retaining required security reviews, release verification and CI checks.

| Level | Use | Work and verification |
| --- | --- | --- |
| LIGHT | Small fixes, UI changes and simple edits | Inspect relevant files and run targeted checks. Skip subagents, architecture analysis and full builds by default. |
| STANDARD | Default for normal features and bug fixes | Use focused regression checks and at most two subagents when they fill distinct gaps. Add expertise only when the task genuinely requires it. |
| DEEP | Complex architecture, authentication, security-sensitive changes, remote PC control, signed updates and major integrations | Use specialists as needed. Preserve independent security review and release verification. Iterate on failures and blocking findings. |

Keep application edits with the main agent. Delegate narrow, distinct tasks with relevant paths, acceptance criteria and already completed checks. Use economical supported models or lower reasoning effort for routine delegated work when appropriate. Read only relevant paths and exclude unrelated generated files, build outputs, dependencies and logs. Reuse test results when later changes leave their coverage valid. Avoid duplicate investigations, reviews and expensive builds. Keep updates and reports brief, report who checked what, and stop once measurable acceptance criteria are met. Keep refactoring and speculative improvements outside the task.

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

Use `gamevault-cloud` for Cloud behavior and its independent security review requirements. Use `gamevault-cloud-deploy` for signed Cloud preparation, publication and deployment, and `gamevault-release` for desktop packaging and releases. Announce additional skills when switching phases.

## Git and GitHub

- The main agent owns Git mutations. Work on a scoped feature branch and never push directly to protected `main`. Automatically commit and push completed, tested and reviewed changes to the feature branch, then create or update a pull request targeting `main` when ready for integration. Inspect the complete outgoing range, including pre-existing commits, and resolve blocking findings before pushing.
- Require successful `cloud-container` and `windows` checks on the current PR revision and satisfy GitHub's remaining requirements before merging. Respect explicit stop points. Never bypass branch, tag or environment protections, force-push or rewrite history. Integrate upstream through an ordinary merge when needed.
- Use the configured Git identity as the primary author. Include this exact trailer in every new commit containing Codex contributions, separated from the commit text by a blank line:

  ```text
  Co-authored-by: chatgpt-codex-connector[bot] <199175422+chatgpt-codex-connector[bot]@users.noreply.github.com>
  ```

- Verify the author and trailer locally before pushing. After pushing, use the authenticated GitHub CLI to verify that GitHub attributes the commit to the primary author and recognizes Codex as a co-author. Query the commit's GraphQL `authors` field for resolved GitHub identities if needed. Report unresolved attribution and preserve existing history.
- Check CLI authentication with `gh auth status --hostname github.com` and confirm the repository, target branch and workflow triggers before pushing. Use a ref without a production deployment trigger unless that deployment is authorized.

## Releases

Require the user's explicit approval before stable publication and separate explicit approval before production deployment. Keep credentials, tokens and signing keys out of repository files and logs.

- **Desktop** uses its existing `vX.Y.Z` tag, Tauri signing, NSIS installer, signature and `latest.json` updater channel. Follow `gamevault-release`.
- **Cloud** uses its signed deployment workflow. Only repository administrators can create protected `cloud-v*` tags, and the protected `cloud-release` environment requires manual approval. Follow `gamevault-cloud-deploy`.

See [architecture](docs/ARCHITECTURE.md), [tracking and performance](docs/PERFORMANCE.md) and [the updater](docs/UPDATER.md) for details.
