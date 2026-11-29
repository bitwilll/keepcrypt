// The duplicate-seed drill (docs/build-plan.md, "Duplicate-seed drill"; M9's gate), end to end on one computer:
// the real server over HTTP, the real signer, the checking page's own modules, and keepcrypt-core's own session as
// the device (server/examples/drill_device.rs, what the Pi, Android and iPhone apps run). With the test registry key
// and public vector seeds alone. From registry/:
//   cargo build --locked -p kcr-server -p kcr-signer --bins --examples && node drill/drill.mjs TARGET_DIR/debug
// Exit 0 and "drill: N checks passed", or the first check that failed.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { build } from '../web/build.mjs';
import { answerCheck } from '../web/src/decide.ts';
import { parseCheck, parseRegister } from '../web/src/fragment.ts';
import { fetchProof, fetchSnapshot, postRegistration } from '../web/src/net.ts';
import { searchPow, startNonce } from '../web/src/pow.ts';
import { savedProof, updateSaved } from '../web/src/saved.ts';
import { pinnedKey } from '../web/src/decide.ts';
import { chunkRootsHere } from '../web/src/snapshot.ts';
import { kcr, TEST_KEY_HEX } from '../web/test/helper.mjs';

const bin = resolve(process.argv[2] ?? '');
const dir = mkdtempSync(join(tmpdir(), 'kcr-drill.'));
const data = join(dir, 'data');
const ORIGIN = 'drill.invalid/log';
const seed = (name) => kcr.seeds.find((s) => s.name === name);
const now = new Date();
const today = { year: now.getUTCFullYear(), month: now.getUTCMonth() + 1, day: now.getUTCDate() };
const dayNumber = today.year * 10_000 + today.month * 100 + today.day;
let checks = 0;
const check = (what, got, want) => {
  assert.deepEqual(got, want, what);
  checks += 1;
  console.log(`ok ${checks}: ${what}`);
};

function tool(name, ...args) {
  const done = spawnSync(join(bin, name), args, { encoding: 'utf8' });
  assert.equal(done.status, 0, `${name} ${args[0]}: ${done.stderr}`);
}

/** The device: a child that answers a command with a line. */
function device(name) {
  const child = spawn(join(bin, 'examples', 'drill_device'), [seed(name).rolls], { stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const line = async () => (await lines.next()).value;
  return { line, tell: (text) => (child.stdin.write(`${text}\n`), line()), end: () => child.kill() };
}

/** The Cache API's few calls the page's saved copy uses, in memory. */
function memoryCaches() {
  const stores = new Map();
  return {
    has: async (name) => stores.has(name),
    open: async (name) => {
      if (!stores.has(name)) stores.set(name, new Map());
      const store = stores.get(name);
      return {
        match: async (key) => store.get(key)?.clone(),
        put: async (key, response) => void store.set(key, response.clone()),
      };
    },
  };
}

const freePort = () =>
  new Promise((done) => {
    const probe = createServer().listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => done(port));
    });
  });

let server;
try {
  mkdirSync(data);
  // The public test key as the PKCS#8 PEM the signer takes: its seed is SHA-256 of a published label.
  const der = Buffer.concat([
    Buffer.from('302e020100300506032b657004220420', 'hex'),
    createHash('sha256').update(kcr.keys.test_registry.label).digest(),
  ]);
  const pem = join(dir, 'test-key.pem');
  writeFileSync(pem, `-----BEGIN PRIVATE KEY-----\n${der.toString('base64')}\n-----END PRIVATE KEY-----\n`);
  const pages = join(dir, 'pages');
  await build(new URL('../web/config.test.json', import.meta.url), pages);

  tool('kcr-server', 'init', '--data', data, '--origin', ORIGIN);
  const port = await freePort();
  const at = `http://127.0.0.1:${port}`;
  server = spawn(
    join(bin, 'kcr-server'),
    ['serve', '--data', data, '--key', TEST_KEY_HEX, '--pages', pages, '--listen', `127.0.0.1:${port}`],
    { stdio: 'inherit' },
  );
  for (let i = 0; ; i++) {
    try {
      await fetch(`${at}/`);
      break;
    } catch (e) {
      if (i === 100) throw e;
      await new Promise((r) => setTimeout(r, 50));
    }
  }
  const fetcher = (path, init) => fetch(at + path, { ...init, mode: 'cors' });
  const offline = () => Promise.reject(new TypeError('offline'));

  const register = async (url) => {
    const code = parseRegister(new URL(url).hash);
    const nonce = await searchPow(dayNumber, code, startNonce(Date.now()), () => {});
    return postRegistration(fetcher, '/v1/register', code, dayNumber, nonce);
  };
  /** The operator's day: export, sign offline; the signed directory and its snapshot file. */
  const publish = (name) => {
    const out = join(dir, `out-${name}`);
    const signed = join(dir, `signed-${name}`);
    tool('kcr-server', 'export', '--data', data, out);
    tool('kcr-signer', 'sign', '--key', pem, '--origin', ORIGIN, '--in', out, '--out', signed, '--first');
    return [join(signed, readdirSync(signed).find((n) => n.endsWith('.kcr'))), signed];
  };
  const install = async (signed) => {
    tool('kcr-server', 'install', '--data', data, '--key', TEST_KEY_HEX, signed);
    server.kill('SIGHUP');
    await new Promise((r) => setTimeout(r, 1500));
  };
  const page = (url, caches, from = fetcher, checksBy = 'proof') =>
    answerCheck(parseCheck(new URL(url).hash), {
      keyHex: TEST_KEY_HEX,
      today,
      asking:
        checksBy === 'proof'
          ? { checks: 'proof', fetchProof: (prefix) => fetchProof(from, '', prefix) }
          : { checks: 'snapshot', fetchSnapshot: () => fetchSnapshot(from, ''), rooter: chunkRootsHere },
      savedProof: (bucket) => savedProof(caches, bucket),
    });
  const urlOf = async (d) => {
    assert.match(await d.line(), /^minimum \d+$/);
    return (await d.line()).replace(/^check /, '');
  };

  // 1. The first owner of the seed registers it.
  const DUP = 'dice-50-words12';
  const CLEAR = 'dice-99-words12';
  const dupCode = seed(DUP).seal_code_hashed;
  check('the first registration of the seed', await register(`${at}/register#c=${dupCode}`), { kind: 'count', count: 1 });
  const [kcrFile, signed] = publish('first');
  await install(signed);

  // 2. The same seed again, on another device, stopped by each of the three ways, its words never shown.
  let d = device(DUP);
  let url = await urlOf(d);
  check('the device\'s check URL is the registry\'s', url.startsWith('https://nocash.org/keepcryptdb/check#t='), true);
  check('a loaded snapshot stops it', (await d.tell(`snapshot ${kcrFile}`)).startsWith('collision report https://'), true);
  check('the next ceremony needs 99 rolls', await d.line(), 'minimum 99');

  for (const [how, caches, from, by] of [
    ['the website (bucket proof)', null, fetcher, 'proof'],
    ['the website (whole snapshot, as nocash.org)', null, fetcher, 'snapshot'],
  ]) {
    d = device(DUP);
    url = await urlOf(d);
    const answer = await page(url, caches, from, by);
    check(`${how} says Stop, with no code and no QR`, [answer.kind, answer.code, answer.qrText], ['stop', undefined, undefined]);
    check(`${how}: Match found destroys the seed`, (await d.tell('match')).startsWith('collision report https://'), true);
    check(`${how}: the next ceremony needs 99 rolls`, await d.line(), 'minimum 99');
  }

  const caches = memoryCaches();
  const key = await pinnedKey(TEST_KEY_HEX);
  const saved = await updateSaved(caches, key, await fetchSnapshot(fetcher, ''), today, chunkRootsHere);
  check('the offline checker saves the verified snapshot', saved.kind, 'saved');
  d = device(DUP);
  url = await urlOf(d);
  let answer = await page(url, caches, offline);
  check('the offline checker app says Stop', [answer.kind, answer.facts?.source, answer.code], ['stop', 'saved', undefined]);
  const report = (await d.tell('match')).replace(/^collision report /, '');
  await d.line();

  // 3. A clear seed is shown its words by each way, and by nothing else.
  for (const how of ['snapshot', 'code', 'qr', 'offline code', 'offline qr']) {
    d = device(CLEAR);
    url = await urlOf(d);
    if (how === 'snapshot') {
      check('a clear seed: the loaded snapshot reveals the words', await d.tell(`snapshot ${kcrFile}`), 'revealed 12 words');
    } else {
      answer = await page(url, how.startsWith('offline') ? caches : null, how.startsWith('offline') ? offline : fetcher);
      check(`a clear seed, ${how}: the page says Go ahead`, answer.kind, 'go');
      check(`a clear seed, ${how}: a wrong code is refused`, await d.tell('code ZZZZ-ZZZZ'), 'refused');
      const go = how.endsWith('code') ? `code ${answer.code}` : `qr ${answer.qrText}`;
      check(`a clear seed, ${how}: it reveals the words`, await d.tell(go), 'revealed 12 words');
    }
    d.end();
  }

  // 4. A go-ahead is for one seal and one check: another device's code, and a clear proof for the duplicate, do nothing.
  const a = device(CLEAR);
  const b = device(CLEAR);
  const answerA = await page(await urlOf(a), null);
  await urlOf(b);
  check('a code from another check is refused', await b.tell(`code ${answerA.code}`), 'refused');
  a.end();
  b.end();
  d = device(DUP);
  await urlOf(d);
  check('a clear seed\'s QR does not free the duplicate', await d.tell(`qr ${answerA.qrText}`), 'refused');
  d.end();

  // 5. The collision report raises the count, and the first owner's re-check shows it.
  check('the collision report raises the count', await register(report), { kind: 'count', count: 2 });
  const [nextFile] = publish('next');
  const recheck = `${at}/check#t=${seed(DUP).seal_tag_hex}`;
  answer = await page(recheck, null, async () => new Response(readFileSync(nextFile)), 'snapshot');
  check('the owner\'s re-check from the next list shows 2', [answer.kind, answer.count, answer.code], ['count', 2, undefined]);

  // 6. Nothing about who asked is stored, and no code.
  const stored = readdirSync(data, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile())
    .map((f) => readFileSync(join(f.parentPath, f.name)).toString('latin1'))
    .join('');
  check('the stored data was read', stored.length > 10_000, true);
  for (const word of [dupCode, '127.0.0.1', 'undici', 'User-Agent']) {
    check(`nothing stored holds "${word === dupCode ? 'the seal code' : word}"`, stored.includes(word), false);
  }
  console.log(`drill: ${checks} checks passed`);
} finally {
  server?.kill();
  rmSync(dir, { recursive: true, force: true });
}
