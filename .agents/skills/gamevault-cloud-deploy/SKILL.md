---
name: gamevault-cloud-deploy
description: Use for GameVault Cloud stable publication, Ubuntu or Portainer migration, and signed Windows shutdown agent or library publisher updates and rollbacks.
---

# Release and update GameVault Cloud

Apply the workflow level and PR rules in `AGENTS.md`. Read [Cloud deployment and migration](../../../docs/CLOUD-DEPLOY.md) for the selected operation. Use `gamevault-cloud` for Cloud behavior and `gamevault-release` for desktop packaging.

- Prepare through a feature branch and PR with successful required checks. For explicitly approved publication, a repository administrator creates the protected `cloud-vX.Y.Z` tag on the reviewed, merged `main` revision. Dispatch `.github/workflows/cloud-release.yml` for that tag and obtain manual `cloud-release` environment approval. GitHub Actions publishes artifacts and has no production host access.
- Verify the signed manifest with the independently pinned Cloud public certificate. Retain its exact Windows ZIP hash and GHCR image digest. A mutable image tag or an unsigned release download does not authorize an update. Keep Cloud signing separate from desktop Tauri signing.
- Verify that the approved host, version, and operation match the user's authorization before changing the real deployment. Use the local updater, preserve the bind mounts and Windows tasks, and keep private Tailscale Serve, the loopback listener, and the existing credentials. The Windows publisher remains in the gaming user's context.
- Validate readiness, backups, recovery, and rollback on disposable infrastructure first. If a journal is pending, run the documented recovery before choosing a rollback. Preserve the previous image and data. Stop after a failed rollback so backups remain available for investigation.
- Require independent `security_reviewer` review of the signed publication and updater trust boundaries for stable release preparation and changes that affect them. Use `cloud_architect` or `qa_tester` only for a distinct design or verification gap. Report exact checks and any remaining live verification.
