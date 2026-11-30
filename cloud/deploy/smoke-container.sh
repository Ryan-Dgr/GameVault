#!/usr/bin/env bash
set -euo pipefail

# This fixture uses the real mount paths on an empty hosted Linux runner.
: "${RUNNER_TEMP:?Use a disposable CI runner}"
test ! -e /etc/gamevault/cloud.json
test ! -e /var/lib/gamevault
export GAMEVAULT_CLOUD_IMAGE="${1:?Pass the locally built candidate image}"
trap 'docker compose --project-name gamevault-cloud-smoke -f cloud/compose.yaml logs; docker compose --project-name gamevault-cloud-smoke -f cloud/compose.yaml down' EXIT

node --input-type=module > "$RUNNER_TEMP/cloud.json" <<'NODE'
import { randomBytes, randomUUID } from 'node:crypto';
import { networkInterfaces } from 'node:os';
const { address, netmask } = Object.values(networkInterfaces()).flat()
  .find(({ family, internal }) => family === 'IPv4' && !internal);
const mask = netmask.split('.').map(Number);
const broadcast = address.split('.').map((octet, i) => Number(octet) | (255 ^ mask[i])).join('.');
console.log(JSON.stringify({
  operatorToken: randomBytes(32).toString('hex'),
  agentToken: randomBytes(32).toString('hex'),
  deviceName: 'Disposable CI PC', sunshineHost: '100.64.0.12',
  wake: { source: address, broadcast, mac: '02:00:00:00:00:01' },
  library: { deviceId: randomUUID(), publisherToken: randomBytes(32).toString('hex') }
}));
NODE
sudo install -d -o root -g 10001 -m 0750 /etc/gamevault
sudo install -d -o 10001 -g 10001 -m 0700 /var/lib/gamevault
sudo install -o root -g 10001 -m 0440 "$RUNNER_TEMP/cloud.json" /etc/gamevault/cloud.json
docker compose --project-name gamevault-cloud-smoke -f cloud/compose.yaml up -d
http_status=$(curl --silent --show-error --output /dev/null --write-out '%{http_code}' \
  --max-time 2 --retry 8 --retry-connrefused http://127.0.0.1:8787/v1/status)
test "$http_status" = 401
curl --silent --show-error --fail --max-time 2 http://127.0.0.1:8787/health/ready | grep -q '"ready":true'
curl --silent --show-error --fail --max-time 2 http://127.0.0.1:8787/ | grep -q 'Sign in to GameVault Cloud'
test "$(ss -H -ltn 'sport = :8787' | awk '{ print $4 }')" = 127.0.0.1:8787
node --input-type=module <<'NODE'
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const { library } = JSON.parse(readFileSync(process.env.RUNNER_TEMP + '/cloud.json'));
const result = await fetch('http://127.0.0.1:8787/v1/agent/library', {
  method: 'PUT',
  headers: { Authorization: 'Bearer ' + library.publisherToken, 'Content-Type': 'application/json' },
  body: JSON.stringify({ schemaVersion: 1, deviceId: library.deviceId, revision: 1,
    completePlatforms: ['steam'], games: [
      { gameId: 'steam:42', name: 'Fixture game', platform: 'steam', installed: true, cover: null }
    ] }),
});
assert.equal(result.status, 200);
NODE
docker compose --project-name gamevault-cloud-smoke -f cloud/compose.yaml restart
curl --silent --output /dev/null --max-time 2 --retry 8 --retry-connrefused http://127.0.0.1:8787/
node --input-type=module <<'NODE'
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const { operatorToken } = JSON.parse(readFileSync(process.env.RUNNER_TEMP + '/cloud.json'));
const result = await fetch('http://127.0.0.1:8787/v1/library', {
  headers: { Authorization: 'Bearer ' + operatorToken },
});
assert.equal(result.status, 200);
const catalog = await result.json();
assert.equal(catalog.revision, 1);
assert.equal(catalog.games[0].name, 'Fixture game');
NODE
