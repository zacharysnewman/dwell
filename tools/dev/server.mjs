#!/usr/bin/env node
// Talks to a running dwell-server's dev control (docs/DEV_TOOLS.md "The server's dev control"; owner, 2026-12-18:
// "talk directly to the server and review its logs"). Start the server with `--dev-control PORT`, then:
//   node tools/dev/server.mjs PORT status
//   node tools/dev/server.mjs PORT log 100
//   node tools/dev/server.mjs PORT scene build shared/water/scenarios/dump_pit.json
// With no command it reads commands from stdin, one a line. 127.0.0.1 only.
import net from 'node:net';
import readline from 'node:readline';

const [port, ...rest] = process.argv.slice(2);
if (!port) {
  console.error('usage: node tools/dev/server.mjs PORT [command …]');
  process.exit(2);
}
const sock = net.connect(Number(port), '127.0.0.1');
sock.setEncoding('utf8');
let buf = '';
let waiting = 0;
const lines = rest.length ? [rest.join(' ')] : null;
sock.on('data', (d) => {
  buf += d;
  let i;
  while ((i = buf.indexOf('\n\n')) >= 0) {
    console.log(buf.slice(0, i));
    buf = buf.slice(i + 2);
    waiting -= 1;
    if (lines && waiting === 0) sock.end();
  }
});
sock.on('error', (e) => {
  console.error(`dev control 127.0.0.1:${port}: ${e.message}`);
  process.exit(1);
});
sock.on('connect', () => {
  if (lines) {
    waiting = 1;
    sock.write(`${lines[0]}\n`);
    return;
  }
  const rl = readline.createInterface({ input: process.stdin });
  rl.on('line', (l) => {
    if (l.trim()) {
      waiting += 1;
      sock.write(`${l}\n`);
    }
  });
  rl.on('close', () => {
    const wait = setInterval(() => {
      if (waiting <= 0) {
        clearInterval(wait);
        sock.end();
      }
    }, 20);
  });
});
