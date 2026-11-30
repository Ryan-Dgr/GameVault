---
name: gamevault-cloud
description: Use for GameVault Cloud design, development and verification, including the self-hosted backend, private Tailscale networking, Windows gaming PC control, library sync and Sunshine or Moonlight integration.
---

# Build GameVault Cloud

Apply the workflow level and PR rules in `AGENTS.md`. Use `gamevault-cloud-deploy` for signed Cloud release preparation, publication, deployment and migration.

## Architecture and constraints

- Run a lightweight self-hosted backend in Docker on Ubuntu Server. Use the private Tailscale network for connectivity. Keep sensitive APIs and administration interfaces inaccessible from the public internet. Verify effective interfaces, port publishing and network access rules.
- The Windows gaming PC runs the games and makes the stream available through Sunshine. Moonlight is the streaming client. Keep the server responsible for coordination and metadata, with no game execution, rendering, encoding or video relay.
- Cover PC status, Wake-on-LAN, shutdown, game-library synchronization and remote game launching within the requested scope. Validate the Wake-on-LAN path on the target LAN with an authorized test host. Treat offline, asleep and unreachable states distinctly where evidence permits.
- Preserve local GameVault features and the desktop's ability to work without the server. Read `docs/ARCHITECTURE.md` and, for data synchronization, `docs/CLOUD-CONTRACT.md`. Preserve local history and existing identifiers. Define retry, reconciliation and compatibility behavior before changing persistent data.
- Require authenticated, authorized requests for sensitive operations even on the private network. Use fixed remote actions and server-validated game IDs, per-device permissions, and bounded retries. Reuse the desktop's validated launch paths. Keep real credentials, tokens and keys out of GitHub, fixtures and logs.
- Use local or disposable infrastructure for verification. Follow the production approval and trigger rules in `AGENTS.md`.

## Coordinate and verify

1. Inspect the affected interfaces and set observable acceptance criteria. Use `cloud_architect` for unresolved design boundaries or `debugger` for a distinct regression investigation when needed.
2. Require independent `security_reviewer` review for changes affecting authentication, networking, secrets or remote PC control. Have the reviewer recheck affected paths after fixes. Use an equivalent independent reviewer if needed and treat missing review as outstanding.
3. Test the relevant authorization, malformed input, offline host, retry, sync compatibility and desktop cases. Exercise remote actions against mocks or disposable hosts by default. Use `reviewer` or `qa_tester` only for a distinct remaining gap. Resolve blockers and report executed checks and any outstanding live verification.
