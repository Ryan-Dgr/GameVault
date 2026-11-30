import { createSocket } from 'node:dgram';
import { createConnection } from 'node:net';

export function magicPacket(mac) {
  const address = Buffer.from(mac.replaceAll(':', ''), 'hex');
  const packet = Buffer.alloc(102, 0xff);
  for (let offset = 6; offset < packet.length; offset += 6) address.copy(packet, offset);
  return packet;
}

export function wakePC({ source, broadcast, mac }) {
  return new Promise((resolve) => {
    const socket = createSocket('udp4');
    let finished = false;
    const finish = (sent) => {
      if (finished) return;
      finished = true;
      socket.close();
      resolve(sent);
    };
    socket.on('error', () => finish(false));
    socket.bind(0, source, () => {
      try {
        socket.setBroadcast(true);
        socket.send(magicPacket(mac), 9, broadcast, error => finish(!error));
      } catch {
        finish(false);
      }
    });
  });
}

export function probeSunshine(host, port) {
  return new Promise((resolve) => {
    const socket = createConnection({ host, port, family: 4 });
    const finish = (reachable) => {
      socket.destroy();
      resolve(reachable);
    };
    socket.setTimeout(1500);
    socket.once('connect', () => finish(true));
    socket.once('timeout', () => finish(false));
    socket.once('error', () => finish(false));
  });
}
