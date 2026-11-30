# GameVault Cloud contract

## Phase 1 API

Requests go to the Tailscale Serve HTTPS origin. Send `Authorization: Bearer <token>`. Phase 1 serves one operator-configured Windows PC, and each token authorizes only the routes for its role. All requests use empty bodies.

| Route | Credential | Response |
| --- | --- | --- |
| `GET /v1/status` | Operator | 200 with `apiVersion: 1`, `deviceName`, `pc`, `agentOnline`, `sunshine` and `moonlightHost`. |
| `POST /v1/power/wake` | Operator | 202 with `{"result":"wakeSent"}` after UDP dispatch. |
| `POST /v1/power/shutdown` | Operator | 202 with `{"result":"shutdownQueued"}` after queuing a shutdown for the current worker. |
| `POST /v1/agent/heartbeat` | Agent | 200 with `{"command":null}` or `{"command":"shutdown"}`. Include `GameVault-Agent-Run` with a UUID v4 created at worker startup. |

`pc` and `sunshine` use `reachable` or `unreachable`. The PC is reachable when the Windows worker checked in during the preceding 30 seconds or the Sunshine TCP probe succeeds. `agentOnline` reports just the check-in evidence. The probe is demand-driven and shared for two seconds. A failed probe can reflect service, routing, firewall or power state. `moonlightHost` is the configured Windows Tailscale IPv4 address for manual Moonlight pairing.

Power requests require a UUID v4 `Idempotency-Key`. Accepted or attempted dispatches with the same key and action return the same receipt for two minutes within the running server. Reusing an active key for a different action returns 409. Power dispatches have a 30-second cooldown. Shutdown requires a fresh worker check-in and expires after 20 seconds. A heartbeat from the current worker consumes it once, and a new worker cancels it. Server restarts clear receipts, cooldown and pending shutdown. A lost response can leave the result unknown. Refresh status before submitting a new action. Power receipts express dispatch or queuing, and stream and shutdown outcomes must be observed independently.

Errors use `{"error":"<code>"}` and an HTTP status. Common statuses are 400 for invalid requests, 401 for invalid credentials, 403 for credential role mismatch, 409 for action conflicts or incompatible PC state, 429 for cooldown and 503 for UDP dispatch failure.

`GET /health/ready` returns `{"ready":true}` when the server is ready, or 503 with `{"ready":false}` when enrolled catalog storage is unavailable. The loopback container probe uses this credential-free endpoint. It never checks power or streams and discloses no catalog or credential data.

## Library synchronization

The one-way catalog uses the existing Steam, Epic and manual detection paths. The optional server `library` configuration enrolls the gaming user's existing device UUID and a separate publisher bearer credential. Phase 1 credentials and routes use the same contract. All routes use the same Tailscale HTTPS origin.

| Route | Credential | Purpose |
| --- | --- | --- |
| `GET /v1/library` | Operator | Read persisted `schemaVersion`, `deviceId`, `revision`, `updatedAt` and `games`. |
| `POST /v1/library` | Operator | Request a sync from the available interactive publisher. Empty body. Returns 202 with a refresh `id`, 409 when unavailable, or 429 during cooldown. |
| `GET /v1/agent/library` | Publisher | Read the current `revision`. Zero means the device has yet to publish. |
| `PUT /v1/agent/library` | Publisher | Submit an `application/json` snapshot with a fixed Content-Length. On success, get `revision` and `missingCovers`. |
| `PUT /v1/agent/library/covers/<sha256>` | Publisher | Upload a referenced baseline JPEG as `image/jpeg` with a fixed Content-Length. |
| `GET /v1/library/covers/<sha256>` | Operator | Download a stored cover. |

A snapshot specifies `schemaVersion: 1`, the enrolled `deviceId`, the current `revision + 1`, `completePlatforms`, and an array of entries. Each entry carries its exact stored `gameId`, `name`, `platform` (`steam`, `epic` or `manual`), `installed` boolean and `cover` (a lowercase SHA-256 digest or null). Unknown fields are ignored. Requests are capped at 1.5 MB for metadata and 96 KiB per JPEG. The catalog holds up to 1,000 entries.

An unchanged snapshot or identical retry returns the existing revision and any covers still needed. Older, skipped or conflicting revisions receive 409. The next sign-in or requested pass checks the latest server revision and converges after an interrupted upload or server rollback. The operator catalog uses null for covers whose bytes have yet to arrive. Catalog changes and cover pruning are committed together, and each validated cover is committed separately. The result stays available from SQLite across server restarts and PC outages.

After the sign-in sync, the publisher makes an authenticated long poll on `GET /v1/agent/library` with a process-scoped UUID v4 in `GameVault-Publisher-Run`. The response is `{"command":null}` after up to 25 seconds of idle time or `{"command":"<refresh-id>"}` for one sync. The publisher acknowledges the command on the same route using that ID in `GameVault-Library-Refresh` and `started` in `GameVault-Library-Result`. The server replies `{"started":true}` for an active command. The next poll can report the same ID with `complete` or `failed`. Older calls without a run header still return the revision. The operator can check a request by adding `GameVault-Library-Refresh` to `GET /v1/library` to read `{"result":"pending|complete|failed|expired"}` instead of the catalog.

The server holds one in-memory refresh at a time and returns the same ID for concurrent requests. Delivery is bound to the waiting publisher process and expires after eight seconds without acknowledgment or four minutes after acknowledgment. The publisher bounds each scan to 210 seconds. A request is never replayed or saved for a later sign-in. A 30-second cooldown bounds repeated requests. Automatic dashboard reads fetch the cached catalog and do not request new scans.

Games missing from a complete platform scan become uninstalled. Absences in an incomplete scan preserve last-known entries while still accepting positively detected games. Older uninstalled entries may be discarded to make room. A manual game's installation status reflects its saved executable. The catalog is scoped by device, and cloud synchronization leaves the original desktop catalog and session history in place.

## Remote play

Remote play is opt-in on the server and publisher. The catalog carries no executable paths or arguments. Its `installed` flag is a prerequisite for requesting a launch. The publisher resolves the exact ID again against the locally installed library before requesting a dispatch grant.

| Route | Credential | Request and response |
| --- | --- | --- |
| `GET /v1/status` | Operator | Adds `launchEpoch` when remote play is enabled. |
| `POST /v1/launch` | Operator | Requires `GameVault-Launch-Id` (UUID v4), `GameVault-Launch-Epoch` from status and a JSON body containing only `deviceId` and `gameId`. Returns 202 with `id` and `state`. |
| `GET /v1/launch` | Operator | Reads the receipt for `GameVault-Launch-Id`. |
| `DELETE /v1/launch` | Operator | Cancels an unclaimed launch identified by `GameVault-Launch-Id`. Returns its receipt or 409 if dispatch has already been claimed. |
| `GET /v1/agent/launch` | Publisher | Requires `GameVault-Device-Id`, `GameVault-Publisher-Run` (process UUID v4) and `GameVault-Session` (`ready`, `locked` or `unavailable`). An idle poll waits up to 20 seconds. Returns `{"command":null}` or a command with `id`, `deviceId` and `gameId`. |
| `POST /v1/agent/launch` | Publisher | Requires the same device and run headers plus `GameVault-Launch-Id` and `GameVault-Launch-Result`. `claim` consumes the one-time grant. The same run may then report `complete`, `alreadyRunning`, `notInstalled`, `locked` or `failed`. Success returns `{"accepted":true}`. |

One launch may wait for up to three minutes. The Cloud server can send one wake request using the existing power controls if no recent evidence shows the PC online. It offers the command only to a ready publisher when Sunshine is reachable. Offers expire after 15 seconds and are never reassigned. The server checks readiness and Sunshine again at claim, and the publisher checks the active unlocked Windows console immediately before local dispatch. A launch acknowledgement reports the local handoff or an already-running match. Moonlight reports the actual streaming outcome in the client.

Repeating the same launch ID and game within the current server epoch returns the current receipt. A different game with that ID conflicts. A restart clears pending launches and receipts and changes the epoch. If a submission or dispatch acknowledgement is lost, check the existing receipt and inspect the PC before issuing a new launch. A missing result becomes `unknown` 15 seconds after claim. Closing the dashboard leaves a pending launch eligible until it is cancelled or expires. The server applies a 30-second cooldown and excludes conflicting shutdowns during launch.

## Future session ingestion

This document defines a proposed `POST /v1/sessions` payload. The desktop app stores these fields locally. Authentication, upload, sync scheduling and server implementation are outside v0.4.1.

A session ID is a stable UUID v4. The server should accept retries for the same ID and identical payload as the same session. A conflicting payload for an existing ID returns HTTP 409. A device ID is created once per data directory and survives upgrades. It is an identifier for this installation and carries no authentication authority.

Upload only finished records with status `completed`, `interrupted`, `notDetected` or `handoffFailed`. Include an interrupted attempt that never detected gameplay as a zero-duration record with null start and end times.

Steam and Epic IDs identify games across installations. Manual IDs are installation-specific. The server must scope those IDs to the device and support explicit linking to a shared game before combining statistics across devices. Titles and executable paths are unsuitable as shared identifiers.

Timestamps are Unix seconds in UTC and can contain fractional seconds. `tzOffsetMinutes` is the local UTC offset of the observed start, or of the attempt when no start was observed. Starting with v0.4.4, the v2 migration calculates it using the recorded timestamp and the computer's time-zone rules. Earlier migrations approximated it using the offset at migration time. Compute the session's calendar date using its saved offset. `durationSeconds` sums observed gameplay intervals. An attempt with a null `startedAt` has zero observed seconds and must be excluded from gameplay counts and playtime. Unknown summary values are null.

`/v1` clients may add optional fields at the top level or in summaries. Receivers validate the known fields and ignore unknown fields, including when comparing retries of the known payload. Changes to required fields, meanings or the status enum require a new API version.

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "required": [
    "id", "deviceId", "gameId", "gameName", "platform", "status", "startedAt",
    "endedAt", "durationSeconds", "tzOffsetMinutes", "trackingMethod", "summaries"
  ],
  "properties": {
    "id": { "type": "string", "format": "uuid" },
    "deviceId": { "type": "string", "format": "uuid" },
    "gameId": { "type": "string", "minLength": 1 },
    "gameName": { "type": "string", "minLength": 1 },
    "platform": { "enum": ["steam", "epic", "manual"] },
    "status": { "enum": ["completed", "interrupted", "notDetected", "handoffFailed"] },
    "startedAt": { "type": ["number", "null"] },
    "endedAt": { "type": ["number", "null"] },
    "durationSeconds": { "type": "number", "minimum": 0 },
    "tzOffsetMinutes": { "type": "integer", "minimum": -720, "maximum": 840 },
    "trackingMethod": { "enum": ["exactExecutable", "installDirectory"] },
    "summaries": {
      "type": "object",
      "required": ["avgCpuPercent", "peakRamBytes", "avgGpuPercent", "avgFps", "lowFps", "endedNormally"],
      "properties": {
        "avgCpuPercent": { "type": ["number", "null"], "minimum": 0 },
        "peakRamBytes": { "type": ["number", "null"], "minimum": 0 },
        "avgGpuPercent": { "type": ["number", "null"], "minimum": 0 },
        "avgFps": { "type": ["number", "null"], "minimum": 0 },
        "lowFps": { "type": ["number", "null"], "minimum": 0 },
        "endedNormally": { "type": ["boolean", "null"] }
      }
    }
  },
  "allOf": [
    {
      "if": { "properties": { "startedAt": { "const": null } } },
      "then": { "properties": { "durationSeconds": { "const": 0 }, "endedAt": { "const": null } } }
    }
  ]
}
```

```json
{
  "id": "369aebd9-c9f4-48f6-8737-564ccb22959e",
  "deviceId": "d31cb162-685f-4018-875c-7b2c4c4cc730",
  "gameId": "steam:413150",
  "gameName": "Stardew Valley",
  "platform": "steam",
  "status": "completed",
  "startedAt": 1795951200,
  "endedAt": 1795952395.5,
  "durationSeconds": 1188.4,
  "tzOffsetMinutes": 60,
  "trackingMethod": "installDirectory",
  "summaries": {
    "avgCpuPercent": 9.3,
    "peakRamBytes": 312475648,
    "avgGpuPercent": null,
    "avgFps": null,
    "lowFps": null,
    "endedNormally": null
  }
}
```

`updated_at` tracks local changes and `synced_at` is reserved for future sync bookkeeping. The request schema carries neither field.
