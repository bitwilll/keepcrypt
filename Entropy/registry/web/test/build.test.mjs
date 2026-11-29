// The build: determinism, integrity hashes, the manifest, the release's refusal, and a scan of the sources.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { build, buildFiles, CSP, cspOf, readConfig } from '../build.mjs';
import { CONFIG } from '../src/config.ts';
import { pinnedKey } from '../src/decide.ts';
import { kcr, TEST_KEY_HEX } from './helper.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const config = (name) => join(root, `config.${name}.json`);
const hash = (algorithm, data, encoding) => createHash(algorithm).update(data).digest(encoding);
const integrity = (data) => `sha384-${hash('sha384', data, 'base64')}`;

const scratch = mkdtempSync(join(tmpdir(), 'kc-web-'));
test.after(() => rmSync(scratch, { recursive: true }));

test('two builds are byte-identical, and hold exactly the manifest’s files', () => {
  for (const name of ['test', 'release']) {
    const [a, b] = ['a', 'b'].map((dir) => join(scratch, name + dir));
    build(config(name), a);
    build(config(name), b);
    const files = readdirSync(a).sort();
    assert.deepEqual(readdirSync(b).sort(), files);
    for (const file of files) assert.deepEqual(readFileSync(join(a, file)), readFileSync(join(b, file)), file);
    const { files: listed } = JSON.parse(readFileSync(join(a, 'dist-manifest.json'), 'utf8'));
    assert.deepEqual([...listed.map((f) => f.path), 'dist-manifest.json'].sort(), files);
    const urls = listed.flatMap((f) => f.urls);
    assert.equal(new Set(urls).size, urls.length);
    const { base } = readConfig(config(name));
    for (const url of ['/', '/check', '/register', '/sw.js', '/app.webmanifest', '/icon.svg']) assert.ok(urls.includes(base + url));
    for (const url of urls) assert.ok(url.startsWith(`${base}/`));
    for (const { path, sha256, bytes, type } of listed) {
      const data = readFileSync(join(a, path));
      assert.equal(hash('sha256', data, 'hex'), sha256, path);
      assert.equal(data.length, bytes, path);
      assert.match(type, /^(text\/(html|css|javascript); charset=utf-8|image\/svg\+xml|application\/manifest\+json)$/);
    }
    assert.throws(() => build(config(name), root), /not a build/);
  }
});

test('every script and style is in the HTML or the page script with its sha384, and no other is there', () => {
  const files = buildFiles(config('test'));
  const text = (name) => files.get(name).data.toString();
  const name = (pattern) => [...files.keys()].find((path) => pattern.test(path));
  const html = text('index.html');
  const [app, style, worker] = [name(/^app-.*\.js$/), name(/^style-.*\.css$/), name(/^worker-.*\.js$/)];
  assert.deepEqual([...html.matchAll(/<script[^>]*>/g)].map(String), [
    `<script src="/${app}" integrity="${integrity(files.get(app).data)}" defer>`,
  ]);
  assert.deepEqual([...html.matchAll(/<link rel="stylesheet"[^>]*>/g)].map(String), [
    `<link rel="stylesheet" href="/${style}" integrity="${integrity(files.get(style).data)}">`,
  ]);
  assert.ok(html.includes(`<script src="/${app}" integrity="${integrity(files.get(app).data)}" defer></script>`));
  assert.equal(/\sstyle=|\son\w+=|<style|javascript:/.test(html), false);
  assert.ok(html.includes(`content="${CSP}"`));
  assert.equal(/<(input|textarea|select|form)\b/.test(html), false);
  assert.ok(text(app).includes(`"workerUrl":"/${worker}","workerIntegrity":"${integrity(files.get(worker).data)}"`));
  for (const stem of [app, style, worker]) {
    assert.ok(stem.includes(`-${hash('sha256', files.get(stem).data, 'hex').slice(0, 16)}.`));
  }
  // Each script parses as one classic script.
  for (const path of [app, worker, 'sw.js']) new vm.Script(text(path), { filename: path });
  // The service worker lists every file but itself and the manifest, each with its hash.
  const { files: listed } = JSON.parse(text('dist-manifest.json'));
  for (const { path, urls } of listed) {
    if (path === 'sw.js') continue;
    assert.ok(text('sw.js').includes(`{"url":"${urls[0]}","integrity":"${integrity(files.get(path).data)}"}`), path);
    for (const url of urls) assert.ok(text('sw.js').includes(`"${url}":"${urls[0]}"`), url);
  }
});

test('the service worker caches and answers its exact paths alone', async () => {
  const files = buildFiles(config('test'));
  const handlers = {};
  const cached = new Map();
  const added = [];
  const context = {
    URL,
    Object,
    Request: class {
      constructor(url, init) {
        Object.assign(this, { url, ...init });
      }
    },
    location: { origin: 'https://registry.test' },
    addEventListener: (name, handler) => (handlers[name] = handler),
    fetch: () => assert.fail('network'),
    caches: {
      open: async (name) => ({
        addAll: async (requests) => {
          for (const request of requests) {
            added.push(request);
            cached.set(request.url, `${name} ${request.url}`);
          }
        },
        match: async (url) => cached.get(url),
      }),
      keys: async () => ['keepcrypt-page-old', 'keepcrypt-snapshot-v1', 'another'],
      delete: async (name) => deleted.push(name),
    },
  };
  const deleted = [];
  vm.runInNewContext(files.get('sw.js').data.toString(), context);
  const wait = async (name) => {
    let work;
    handlers[name]({ waitUntil: (w) => (work = w) });
    await work;
  };
  await wait('install');
  assert.equal(added.length, files.size - 2);
  for (const request of added) {
    assert.match(request.integrity, /^sha384-/);
    assert.equal(request.cache, 'no-store');
  }
  await wait('activate');
  assert.deepEqual(deleted, ['keepcrypt-page-old']);
  const answer = async (url, method = 'GET') => {
    let response = null;
    handlers.fetch({ request: { url, method }, respondWith: (r) => (response = r) });
    return response === null ? null : (await response).split(' ')[1];
  };
  const origin = 'https://registry.test';
  for (const path of ['/', '/check', '/register', '/check#t=00']) assert.equal(await answer(origin + path), '/');
  assert.equal(await answer(`${origin}/icon.svg`), '/icon.svg');
  for (const path of ['/v1/proof/2b810', '/v1/snapshot/latest', '/log/checkpoint', '/sw.js', '/check?x=1', '/check/', '/toString', '/index.html']) {
    assert.equal(await answer(origin + path), null, path);
  }
  assert.equal(await answer('https://other.test/check'), null);
  assert.equal(await answer(`${origin}/check`, 'POST'), null);
});

test('a base path goes before every path of the page, the manifest and the service worker', () => {
  const files = buildFiles(config('release'));
  const text = (name) => files.get(name).data.toString();
  const html = text('index.html');
  const urls = [...html.matchAll(/(?:href|src)="([^"]*)"/g)].map((m) => m[1]);
  assert.equal(urls.length, 4);
  for (const url of urls) assert.ok(url.startsWith('/keepcryptdb/'), url);
  const manifest = JSON.parse(text('app.webmanifest'));
  assert.deepEqual([manifest.start_url, manifest.scope, manifest.icons[0].src], ['/keepcryptdb/', '/keepcryptdb/', '/keepcryptdb/icon.svg']);
  const paths = JSON.parse(/const PAGE_PATHS = (.*);/.exec(text('sw.js'))[1]);
  assert.deepEqual(['/keepcryptdb/', '/keepcryptdb/check', '/keepcryptdb/register'].map((p) => paths[p]), Array(3).fill('/keepcryptdb/'));
  for (const path of Object.keys(paths)) assert.ok(path.startsWith('/keepcryptdb/'), path);
  const app = [...files.keys()].find((path) => path.startsWith('app-'));
  assert.match(text(app), /"workerUrl":"\/keepcryptdb\/worker-[0-9a-f]{16}\.js"/);
  // No path in a script starts at the root: each is `${base}/...`, or the synthetic key of the saved copy.
  const rooted = [...text(app).matchAll(/['"`]\/[a-z][^'"`]*/g)].map(String);
  assert.deepEqual(rooted.filter((path) => !path.startsWith('"/keepcryptdb')), ["'/saved-snapshot"]);
});

test('a registration elsewhere is the one origin the policy adds', () => {
  assert.equal(cspOf({ register: '' }), CSP);
  assert.equal(cspOf({ register: null }), CSP);
  assert.equal(cspOf({ register: 'https://r.example' }), CSP.replace("connect-src 'self'", "connect-src 'self' https://r.example"));
});

test('the release pins no key and no test marker; the test build shows its marker', async () => {
  const all = (name) => [...buildFiles(config(name)).values()].map((f) => f.data.toString('latin1')).join('\n');
  const release = all('release');
  assert.ok(
    release.includes('{"host":"nocash.org","base":"/keepcryptdb","checks":"snapshot","register":null,"key":null,"marker":null,'),
  );
  for (const banned of [TEST_KEY_HEX, 'KC_TEST', kcr.keys.other.public_key_hex]) assert.equal(release.includes(banned), false);
  assert.ok(all('test').includes('KC_TEST_REGISTRY_DO_NOT_SHIP'));
  assert.equal(CONFIG.key, null);
  assert.deepEqual(await pinnedKey(null), { why: 'no-key' });
  const plain = { host: 'a.example', base: '', checks: 'proof', register: '', key: 'ab'.repeat(32), marker: null };
  const write = (values) => {
    const path = join(scratch, 'one.json');
    writeFileSync(path, JSON.stringify(values));
    return path;
  };
  const bad = (values) => assert.throws(() => buildFiles(write({ ...plain, ...values })));
  buildFiles(write(plain));
  buildFiles(write({ ...plain, base: '/a/b-1', checks: 'snapshot', register: 'https://r.example:8443', key: null }));
  bad({ base: '/' });
  bad({ base: '/a/' });
  bad({ base: 'a' });
  bad({ base: '/..' });
  bad({ base: null });
  bad({ checks: 'both' });
  bad({ register: 'http://r.example' });
  bad({ register: 'https://r.example/' });
  bad({ register: 'https://r.example; img-src *' });
  bad({ register: undefined });
  bad({ host: 'a.example', key: TEST_KEY_HEX, marker: null });
  bad({ host: 'a.example', key: 'ab'.repeat(32), marker: 'KC_TEST_REGISTRY_DO_NOT_SHIP' });
  bad({ host: 'a.example', key: 'AB'.repeat(32), marker: null });
  bad({ host: null, key: 'ab'.repeat(32), marker: null });
  bad({ host: 'a.example/"', key: 'ab'.repeat(32), marker: null });
  bad({ host: undefined });
});

test('the sources hold no randomness, markup strings, storage, cookies or other hosts', () => {
  const banned = [
    /Math\s*\.\s*random/,
    // In two parts, as scripts/banned-api-check.sh reads this file too.
    new RegExp(`getRandom${'Values'}|random${'UUID'}|generateKey`),
    /innerHTML|outerHTML|insertAdjacentHTML|document\.write|DOMParser|createContextualFragment/,
    /\beval\b|new Function|setTimeout\(\s*['"`]/,
    /localStorage|sessionStorage|indexedDB/,
    /\bcookie\b(?!s, no accounts)/,
    /sendBeacon|WebSocket|EventSource|XMLHttpRequest|RTCPeer/,
    /clipboard/i,
    /console\./,
    /unsafe-inline|unsafe-eval/,
  ];
  const sources = readdirSync(join(root, 'src')).map((name) => [name, readFileSync(join(root, 'src', name), 'utf8')]);
  for (const build of ['test', 'release']) {
    for (const [name, { data }] of buildFiles(config(build))) sources.push([`${build}/${name}`, data.toString()]);
  }
  assert.ok(sources.length > 30);
  for (const [name, text] of sources) {
    const code = text.replace(/^\s*(\/\/|\*|\/\*\*).*$/gm, '');
    for (const pattern of banned) assert.equal(pattern.test(code), false, `${name}: ${pattern}`);
    // The one absolute URL is SVG's namespace name, which nothing fetches.
    const urls = [...code.matchAll(/\b(?:https?|wss?):\/\/[^\s'"`<>]*/g)].map(String);
    for (const url of urls) assert.equal(url, 'http://www.w3.org/2000/svg', name);
    assert.equal(/['"`(]\/\/[a-z]/i.test(code), false, name);
  }
  const view = sources.find(([name]) => name === 'view.ts')[1];
  assert.equal(/'(input|textarea|select|form|iframe|script|style)'/.test(view + sources.find(([n]) => n === 'main.ts')[1]), false);
});
