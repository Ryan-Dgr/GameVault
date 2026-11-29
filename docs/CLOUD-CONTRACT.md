# Future session ingestion contract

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
