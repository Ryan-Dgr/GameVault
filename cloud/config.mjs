import { readFileSync } from 'node:fs';
import { isIPv4 } from 'node:net';
import { networkInterfaces } from 'node:os';
import { deviceIdPattern } from './library.mjs';

const tokenPattern = /^[a-f0-9]{64}$/;
const ipNumber = ip => ip.split('.').reduce((value, octet) => (value << 8) | Number(octet), 0);

export function loadConfig(path, interfaces = networkInterfaces()) {
  let config;
  try {
    config = JSON.parse(readFileSync(path, 'utf8'));
  } catch {
    throw new Error('Cannot read Cloud configuration JSON.');
  }
  return validateConfig(config, interfaces);
}

export function validateConfig(config, interfaces) {
  const check = (ok, field) => {
    if (!ok) throw new Error(`Invalid Cloud configuration field: ${field}.`);
  };
  check(config && typeof config === 'object', 'config');
  const { operatorToken, agentToken, deviceName, sunshineHost, sunshinePort = 47989, wake, library } = config;
  check(typeof operatorToken === 'string' && tokenPattern.test(operatorToken), 'operatorToken');
  check(typeof agentToken === 'string' && tokenPattern.test(agentToken) && agentToken !== operatorToken, 'agentToken');
  check(typeof deviceName === 'string' && deviceName === deviceName.trim() &&
    deviceName.length > 0 && deviceName.length <= 80 && !/[\u0000-\u001f\u007f]/u.test(deviceName), 'deviceName');
  check(typeof sunshineHost === 'string' && isIPv4(sunshineHost) &&
    (ipNumber(sunshineHost) >>> 22) === (ipNumber('100.64.0.0') >>> 22), 'sunshineHost');
  check(Number.isInteger(sunshinePort) && sunshinePort >= 1024 && sunshinePort <= 65535, 'sunshinePort');
  check(wake && typeof wake === 'object', 'wake');
  const { source, broadcast, mac } = wake;
  check(typeof source === 'string' && isIPv4(source), 'wake.source');
  check(typeof broadcast === 'string' && isIPv4(broadcast), 'wake.broadcast');
  check(typeof mac === 'string' && /^(?:[a-f\d]{2}:){5}[a-f\d]{2}$/i.test(mac) &&
    (Number.parseInt(mac.slice(0, 2), 16) & 1) === 0 && mac !== '00:00:00:00:00:00', 'wake.mac');
  const lan = Object.values(interfaces).flat().find(iface =>
    iface.family === 'IPv4' && !iface.internal && iface.address === source);
  check(lan, 'wake.source (assign this address to the Ubuntu LAN interface)');
  const mask = ipNumber(lan.netmask);
  check((~mask >>> 0) >= 3 && (ipNumber(source) | ~mask) === ipNumber(broadcast), 'wake.broadcast (directed LAN broadcast)');
  const validated = { operatorToken, agentToken, deviceName, sunshineHost, sunshinePort, wake: { source, broadcast, mac } };
  if (library !== undefined) {
    check(library && typeof library.deviceId === 'string' && deviceIdPattern.test(library.deviceId), 'library.deviceId');
    check(typeof library.publisherToken === 'string' && tokenPattern.test(library.publisherToken) &&
      library.publisherToken !== operatorToken && library.publisherToken !== agentToken, 'library.publisherToken');
    check(library.remoteLaunch === undefined || typeof library.remoteLaunch === 'boolean', 'library.remoteLaunch');
    validated.library = { deviceId: library.deviceId, publisherToken: library.publisherToken,
      ...(library.remoteLaunch === true ? { remoteLaunch: true } : {}) };
  }
  return validated;
}
