---
name: gamevault-cloud
description: Use for GameVault Cloud design, development and verification, including the self-hosted backend, private Tailscale networking, Windows gaming PC control, library sync and Sunshine or Moonlight integration.
---

# Build GameVault Cloud

Use `gamevault-cloud-deploy` for stable Cloud publication, deployment, migration and signed operational updates. Read its workflow before preparing deployment changes.

## Architecture and constraints

- Run a lightweight self-hosted backend in Docker on Ubuntu Server. Use the private Tailscale network for connectivity. Keep sensitive APIs and administration interfaces inaccessible from the public internet. Verify effective interfaces, port publishing and network access rules.
- The Windows gaming PC runs the games and makes the stream available through Sunshine. Moonlight is the streaming client. Keep the server responsible for coordination and metadata, with no game execution, rendering, encoding or video relay.
- Cover PC status, Wake-on-LAN, shutdown, game-library synchronization and remote game launching within the requested scope. Validate the Wake-on-LAN path on the target LAN with an authorized test host. Treat offline, asleep and unreachable states distinctly where evidence permits.
- Preserve local GameVault features and the desktop's ability to work without the server. Read `docs/ARCHITECTURE.md` and, for data synchronization, `docs/CLOUD-CONTRACT.md`. Preserve local history and existing identifiers. Define retry, reconciliation and compatibility behavior before changing persistent data.
- Require authenticated, authorized requests for sensitive operations even on the private network. Use fixed remote actions and server-validated game IDs, per-device permissions, and bounded retries. Reuse the desktop's validated launch paths. Keep real credentials, tokens and keys out of GitHub, fixtures and logs.
- Use local or disposable test infrastructure for experimental changes. Deploy to the production server only with explicit authorization for that deployment. Check the destination branch or tag for CI or GitOps deployment triggers before pushing. Apply the delivery rules in `AGENTS.md` using a ref without a production deployment trigger unless that deployment is authorized.

## Coordinate and verify

1. Read `AGENTS.md` and inspect existing boundaries before changing code. For architecture and integration, ask `cloud_architect` for an implementation plan, API boundaries, measurable acceptance criteria and open assumptions. For regressions and unexpected integration behavior, ask `debugger` to trace the cause.
2. Keep edits with the main agent. Request an independent review from `security_reviewer` before settling changes that affect authentication, networking, secrets or remote PC control. Share acceptance criteria and the design or diff. Have it recheck the final version after fixes.
3. Ask `reviewer` to check correctness, compatibility and resource use. Ask `qa_tester` to validate the acceptance criteria and run automated regressions. Use independent parallel reviews when feasible. Test authentication and authorization, malformed requests, offline hosts, duplicate or retried commands, sync compatibility, and local desktop behavior where relevant. Exercise remote actions against mocks or disposable hosts by default.
4. Resolve blocking findings and rerun affected checks. Report exact executed tests, review findings, subagents used, and checks that still require real hardware or a deployment environment. If a named agent is unavailable, use an equivalent available agent. Report any missing independent security review as an outstanding verification requirement.
