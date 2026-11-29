---
name: gamevault-cloud-deploy
description: Use for GameVault Cloud stable publication, Ubuntu or Portainer migration, and signed Windows shutdown agent or library publisher updates and rollbacks.
---

# Release and update GameVault Cloud

Read [Cloud deployment and migration](../../../docs/CLOUD-DEPLOY.md) for the selected operation. Use `gamevault-cloud` for changes to Cloud behavior and `gamevault-release` for the desktop installer.

- Separate preparation, publication, and deployment approvals. Branch CI uses disposable infrastructure. Only dispatch `.github/workflows/cloud-release.yml` for an explicitly authorized stable `cloud-vX.Y.Z` on the exact reviewed `main` revision. The protected `cloud-release` environment controls signing and publication. GitHub Actions has no production host access.
- Verify the signed manifest with the independently pinned Cloud public certificate. Retain its exact Windows ZIP hash and GHCR image digest. A mutable image tag or an unsigned release download does not authorize an update. Keep Cloud signing separate from desktop Tauri signing.
- Verify that the approved host, version, and operation match the user's authorization before changing the real deployment. Use the local updater, preserve the bind mounts and Windows tasks, and keep private Tailscale Serve, the loopback listener, and the existing credentials. The Windows publisher remains in the gaming user's context.
- Validate readiness, backups, recovery, and rollback on disposable infrastructure first. If a journal is pending, run the documented recovery before choosing a rollback. Preserve the previous image and data. Stop after a failed rollback so backups remain available for investigation.
- Ask the Cloud architect for migration assumptions, the security reviewer to check the trust boundaries, and the QA tester to verify release and recovery paths. Report exact checks and identify live Tailscale or hardware checks that remain.
