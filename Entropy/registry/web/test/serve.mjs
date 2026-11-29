// A mock registry for looking at the page in a browser (test code; 127.0.0.1 only, the test build only):
//
//   node build.mjs --config config.test.json --out dist && node test/serve.mjs [port]
//
// It serves dist by its manifest and answers the API from a snapshot signed with the public test key, in which
// vectors' dice-50-words12 seal is registered once. GET /mock/<state> changes what it does: up, error (500),
// cut (no answer), tampered, stale, older, big (1,000,000 entries).
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CSP } from '../build.mjs';
import { dateOfClock, dateToNumber } from '../src/date.ts';
import { powHolds } from '../src/pow.ts';
import { buildKcp1 } from '../src/proof.ts';
import { kcr, makeBody, makeRecord, makeSnapshot, named, quickRooter } from './helper.mjs';

const dist = fileURLToPath(new URL('../dist', import.meta.url));
const { files } = JSON.parse(readFileSync(join(dist, 'dist-manifest.json'), 'utf8'));
const pages = new Map(files.flatMap((file) => file.urls.map((url) => [url, { file, data: readFileSync(join(dist, file.path)) }])));
for (const { file, data } of pages.values()) {
  if (createHash('sha256').update(data).digest('hex') !== file.sha256) throw new Error(file.path);
}

const dice = named(kcr.seeds, 'dice-50-words12').seal_tag_hex;
const daysAgo = (days) => dateToNumber(dateOfClock(Date.now() - 86_400_000 * days));
async function snapshot(body, number, days) {
  const file = await makeSnapshot(body, number, daysAgo(days));
  return { file, roots: await quickRooter(body) };
}
const small = makeBody(1_000, [[dice.slice(0, 32), 1]]);
const twice = makeBody(1_000, [[dice.slice(0, 32), 2]]);
const snapshots = {
  up: await snapshot(small, 10, 0),
  stale: await snapshot(twice, 11, 45),
  older: await snapshot(small, 2, 60),
};
let state = 'up';
const counts = new Map();
const spent = new Set();

const send = (response, status, type, body, extra = {}) =>
  response
    .writeHead(status, {
      'Content-Type': type,
      'Content-Security-Policy': `${CSP}; frame-ancestors 'none'`,
      'Referrer-Policy': 'no-referrer',
      'X-Content-Type-Options': 'nosniff',
      ...extra,
    })
    .end(body);

function register(body) {
  const { code, day, nonce } = JSON.parse(body);
  const head = Buffer.alloc(4);
  head.writeUInt32BE(day);
  const digest = createHash('sha256').update('KCE/v1/register-pow').update(head).update(code).update(Buffer.from(nonce, 'hex')).digest();
  if (!powHolds(digest) || Math.abs(day - daysAgo(0)) > 1) return null;
  if (!spent.has(digest.toString('hex'))) counts.set(code, (counts.get(code) ?? 0) + 1);
  spent.add(digest.toString('hex'));
  return counts.get(code);
}

const port = Number(process.argv[2] ?? 8123);
createServer(async (request, response) => {
  const path = request.url;
  if (path.startsWith('/mock/')) {
    state = path.slice('/mock/'.length);
    if (state === 'big') snapshots.big ??= await snapshot(makeBody(1_000_000), 12, 0);
    return send(response, 200, 'text/plain', state);
  }
  if (path.startsWith('/v1/')) {
    console.log(`${request.method} ${path}`);
    if (state === 'cut') return request.socket.destroy();
    if (state === 'error') return send(response, 500, 'text/plain', '');
    const { file, roots } = snapshots[state] ?? snapshots.up;
    const proof = /^\/v1\/proof\/([0-9a-f]{5})$/.exec(path);
    if (proof !== null) {
      const record = makeRecord(await buildKcp1(file, roots, Number.parseInt(proof[1], 16)), 2048);
      if (state === 'tampered') record[100] ^= 1;
      return send(response, 200, 'application/octet-stream', record);
    }
    if (path === '/v1/snapshot/latest') return send(response, 200, 'application/octet-stream', file);
    if (path === '/v1/register' && request.method === 'POST') {
      let body = '';
      for await (const part of request) body += part;
      const count = register(body);
      return count === null ? send(response, 403, 'text/plain', '') : send(response, 200, 'application/json', JSON.stringify({ count }));
    }
  }
  const page = pages.get(path);
  if (page === undefined) return send(response, 404, 'text/plain', '');
  if (state === 'cut') return request.socket.destroy();
  return send(response, 200, page.file.type, page.data, path === '/sw.js' ? { 'Cache-Control': 'no-cache' } : {});
}).listen(port, '127.0.0.1', () => console.log(`http://127.0.0.1:${port}/`));
