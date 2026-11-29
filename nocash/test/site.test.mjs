// nocash.org's build and its host rules.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { CSP } from '../../Entropy/registry/web/build.mjs';
import { build, logTiles, refuseTestKeys, RELEASE_CONFIG, siteFiles } from '../build.mjs';
import {
  answer,
  checkpointOf,
  dataOf,
  headersOf,
  hex,
  kcr,
  logOf,
  MARKER,
  named,
  quickRooter,
  rootOf,
  sourcePattern,
  testConfig,
  TEST_KEY_HEX,
  vercel,
  writeFiles,
} from './helper.mjs';

const scratch = mkdtempSync(join(tmpdir(), 'nocash-'));
test.after(() => rmSync(scratch, { recursive: true }));
let made = 0;
const fresh = () => join(scratch, String(made++));
const emptyData = writeFiles(fresh(), new Map([['README.md', 'x']]));
const write = (name, text) => {
  const path = join(scratch, name);
  writeFileSync(path, text);
  return path;
};
const sha256 = (data) => createHash('sha256').update(data).digest('hex');

// The committed configuration without its key, so these tests stay true once it has one.
const keyless = write('keyless.json', JSON.stringify({ ...JSON.parse(readFileSync(RELEASE_CONFIG, 'utf8')), key: null }));
const without = { configPath: keyless, dataDir: emptyData };
const release = await siteFiles(without);
const text = (files, name) => files.get(name).toString();
const keyed = write('keyed.json', JSON.stringify(testConfig));
const snapshot = hex(named(kcr.snapshots, 'with-dice-50').kcr_hex);
const withData = (files, extra = {}) =>
  siteFiles({ configPath: keyed, dataDir: writeFiles(fresh(), files), rooter: quickRooter, allowTestKeys: true, ...extra });

test('two builds are byte-identical, replace only a build, and hold exactly these files', async () => {
  const [a, b] = [fresh(), fresh()];
  await build(a, without);
  await build(b, without);
  await build(b, without);
  const list = (dir) =>
    readdirSync(dir, { recursive: true, withFileTypes: true })
      .filter((f) => f.isFile())
      .map((f) => join(f.parentPath, f.name).slice(dir.length + 1))
      .sort();
  assert.deepEqual(list(a), list(b));
  for (const path of list(a)) assert.deepEqual(readFileSync(join(a, path)), readFileSync(join(b, path)), path);
  assert.deepEqual(list(a), [...release.keys()]);
  const plain = [...release.keys()].map((path) => path.replace(/-[0-9a-f]{16}\./, '-#.'));
  assert.deepEqual(plain, [
    '404.html',
    'index.html',
    'keepcryptdb/app-#.js',
    'keepcryptdb/app.webmanifest',
    'keepcryptdb/dist-manifest.json',
    'keepcryptdb/icon.svg',
    'keepcryptdb/index.html',
    'keepcryptdb/style-#.css',
    'keepcryptdb/sw.js',
    'keepcryptdb/worker-#.js',
    'site-#.css',
  ]);
  await assert.rejects(build(scratch, without), /not a build/);
  assert.ok(existsSync(emptyData));
});

test('the committed configuration and data build as they are, and the site claims nothing they do not give', async () => {
  const committed = await siteFiles();
  const { key } = JSON.parse(readFileSync(RELEASE_CONFIG, 'utf8'));
  assert.equal(committed.has('keepcryptdb/v1/snapshot/latest'), key !== null);
  assert.equal(/No production key yet/.test(text(committed, 'index.html')), key === null);
  assert.equal(existsSync(new URL('../data/README.md', import.meta.url)), true);
  assert.match(text(release, 'index.html'), /No production key yet/);
  assert.match(text(release, 'index.html'), /Registration is not open/);
  assert.match(text(release, 'index.html'), /Not yet audited/);
});

test('vercel.json: no install, Node’s build, no redirects, and the rewrites of the page’s paths', () => {
  assert.deepEqual(
    Object.keys(vercel).sort(),
    ['buildCommand', 'cleanUrls', 'framework', 'headers', 'ignoreCommand', 'installCommand', 'outputDirectory', 'rewrites'],
  );
  assert.deepEqual([vercel.framework, vercel.installCommand, vercel.buildCommand, vercel.outputDirectory], [null, '', 'node build.mjs', 'public']);
  // Neither cleanUrls nor trailingSlash: each would answer some path with a redirect.
  assert.equal(vercel.cleanUrls, false);
  for (const path of ['/keepcryptdb', '/keepcryptdb/', '/keepcryptdb/check', '/keepcryptdb/register']) {
    const got = answer(release, path);
    assert.deepEqual([got.status, got.name], [200, 'keepcryptdb/index.html'], path);
  }
  for (const path of ['/check', '/keepcryptdb/check/', '/keepcryptdb/checks', '/keepcryptdb/v1/snapshot/latest', '/keepcryptdb/v1/register', '/x']) {
    assert.equal(answer(release, path).status, 404, path);
  }
  for (const { source } of vercel.rewrites) assert.match(source, /^\/keepcryptdb(\/|\/check|\/register)?$/);
  const packages = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  assert.equal(packages.engines.node, '24.x');
  for (const name of ['dependencies', 'devDependencies', 'optionalDependencies']) assert.equal(name in packages, false);
  for (const name of ['package-lock.json', 'node_modules']) assert.equal(existsSync(new URL(`../${name}`, import.meta.url)), false);
});

test('every kind of path has the strict headers once, and its own type and caching', () => {
  const strict = [
    'Content-Security-Policy',
    'X-Content-Type-Options',
    'Referrer-Policy',
    'Permissions-Policy',
    'Cross-Origin-Opener-Policy',
    'Cross-Origin-Resource-Policy',
    'Strict-Transport-Security',
  ];
  // The server's own values (registry/server/src/api.rs), so the two hosts of the page cannot drift apart.
  const api = readFileSync(new URL('../../Entropy/registry/server/src/api.rs', import.meta.url), 'utf8').replace(/\\\n\s*/g, '');
  const files = [...release.keys()].map((name) => `/${name}`);
  const others = ['/', '/nothing', '/keepcryptdb', '/keepcryptdb/', '/keepcryptdb/check', '/keepcryptdb/register'];
  others.push('/keepcryptdb/v1/snapshot/latest', '/keepcryptdb/log/checkpoint', '/keepcryptdb/log/tile/0/000', '/keepcryptdb/log/tile/entries/x001/000.p/7');
  let immutable = 0;
  for (const path of [...files, ...others]) {
    const pairs = headersOf(path);
    const headers = Object.fromEntries(pairs);
    assert.equal(pairs.length, Object.keys(headers).length, `${path}: a header twice`);
    for (const key of strict) assert.ok(key in headers, `${path} ${key}`);
    assert.equal(headers['Content-Security-Policy'], `${CSP}; frame-ancestors 'none'`);
    for (const key of strict.slice(0, -1)) assert.ok(api.includes(`"${headers[key]}"`), key);
    const hashed = /-[0-9a-f]{16}\.(js|css)$/.test(path);
    assert.equal(headers['Cache-Control'], hashed ? 'public, max-age=31536000, immutable' : 'no-cache', path);
    if (hashed) immutable++;
  }
  assert.equal(immutable, 4);
  const type = (path) => headersOf(path).find(([key]) => key === 'Content-Type')?.[1];
  assert.equal(type('/keepcryptdb/v1/snapshot/latest'), 'application/octet-stream');
  assert.equal(type('/keepcryptdb/log/checkpoint'), 'text/plain; charset=utf-8');
  assert.equal(type('/keepcryptdb/log/tile/0/000'), 'application/octet-stream');
  // A name that only looks hashed is not kept for ever.
  for (const path of ['/keepcryptdb/sw.js', '/keepcryptdb/app-0123.js', '/keepcryptdb/other-0123456789abcdef.js', '/keepcryptdb/x/app-0123456789abcdef.js', '/app-0123456789abcdef.js', '/keepcryptdb/app-0123456789abcdef.js/x']) {
    assert.equal(Object.fromEntries(headersOf(path))['Cache-Control'], 'no-cache', path);
  }
});

test('the pattern reader reads only what it knows', () => {
  for (const bad of ['/:a', '/a*', '/((a)b)', '/(?!a)', '/{a}']) assert.throws(() => sourcePattern(bad), bad);
  assert.ok(sourcePattern('/a.b').test('/a.b'));
  assert.equal(sourcePattern('/a.b').test('/axb'), false);
});

test('no inline script or style, no script at all on the site, and no other host but the GitHub link', () => {
  for (const [name, data] of release) {
    const body = data.toString();
    if (name.endsWith('.html')) {
      assert.equal(/\sstyle=|\son[a-z]+=|<style|javascript:|<(input|textarea|select|form|iframe)\b/.test(body), false, name);
      for (const [script] of body.matchAll(/<script[\s\S]*?<\/script>/g)) assert.match(script, /^<script src="\/keepcryptdb\/app-[^"]*" integrity="sha384-[^"]*" defer><\/script>$/);
      for (const [link] of body.matchAll(/<link rel="stylesheet"[^>]*>/g)) assert.match(link, /integrity="sha384-/);
      assert.ok(body.includes(`content="${CSP}"`), name);
    }
    if (!name.startsWith('keepcryptdb/')) assert.equal(body.includes('<script'), false, name);
    const urls = new Set([...body.matchAll(/\b(?:https?|wss?):\/\/[^\s'"`<>)]*/g)].map(String));
    urls.delete('http://www.w3.org/2000/svg'); // the name of SVG's elements; nothing fetches it
    assert.deepEqual([...urls], name === 'index.html' ? ['https://github.com/bitwilll/keepcrypt'] : [], name);
    assert.equal(/(?:src|href)="\/\//.test(body), false, name);
  }
  const [, sheet, hash] = /<link rel="stylesheet" href="\/([^"]*)" integrity="([^"]*)">/.exec(text(release, 'index.html'));
  assert.equal(hash, `sha384-${createHash('sha384').update(release.get(sheet)).digest('base64')}`);
  // Every link on the site leads to something.
  for (const name of ['index.html', '404.html']) {
    for (const [, href] of text(release, name).matchAll(/href="(\/[^"]*)"/g)) assert.equal(answer(release, href).status, 200, href);
  }
});

test('the checking page’s hashes are its manifest’s', () => {
  const { files } = JSON.parse(text(release, 'keepcryptdb/dist-manifest.json'));
  for (const { path, urls, sha256: wanted } of files) {
    assert.equal(sha256(release.get(`keepcryptdb/${path}`)), wanted, path);
    for (const url of urls) assert.equal(answer(release, url).name, `keepcryptdb/${path}`, url);
  }
});

test('a test key, its seed or a test marker anywhere fails the build', async () => {
  refuseTestKeys(release);
  const key = hex(TEST_KEY_HEX);
  const seed = createHash('sha256').update(kcr.keys.test_registry.label).digest();
  const shapes = [
    TEST_KEY_HEX,
    TEST_KEY_HEX.toUpperCase(),
    kcr.keys.other.public_key_hex,
    Buffer.from(key),
    Buffer.from(key).toString('base64'),
    Buffer.concat([hex('302a300506032b6570032100'), key]),
    seed,
    seed.toString('hex'),
    MARKER,
    'KC_TEST_SOURCE_DO_NOT_SHIP',
  ];
  for (const shape of shapes) {
    const body = Buffer.concat([Buffer.from('before '), Buffer.from(shape), Buffer.from(' after')]);
    assert.throws(() => refuseTestKeys(new Map([...release, ['x', body]])), /a test key or a test marker/);
  }
  // A build with the test key is refused as a whole, even with data that verifies.
  await assert.rejects(withData(dataOf(snapshot), { allowTestKeys: false }), /a test key or a test marker/);
});

test('a key without data, data without a key, and data that does not verify each fail the build', async () => {
  const good = dataOf(snapshot);
  const files = await withData(good);
  assert.deepEqual(files.get('keepcryptdb/v1/snapshot/latest'), good.get('latest.kcr'));
  assert.deepEqual(files.get('keepcryptdb/log/checkpoint'), good.get('checkpoint'));
  assert.match(text(files, 'index.html'), /No\. 4, dated 2026-03-01, registered seals: 7\./);
  assert.equal(/No production key/.test(text(files, 'index.html')), false);
  for (const path of ['/keepcryptdb/v1/snapshot/latest', '/keepcryptdb/log/checkpoint']) assert.equal(answer(files, path).status, 200);

  await assert.rejects(siteFiles({ ...without, dataDir: writeFiles(fresh(), good) }), /pins no key/);
  await assert.rejects(siteFiles({ ...without, dataDir: writeFiles(fresh(), new Map([['stray', 'x']])) }), /pins no key/);
  const changed = (change) => {
    const copy = new Map(good);
    change(copy);
    return withData(copy);
  };
  await assert.rejects(withData(new Map()), /data\/latest\.kcr is missing/);
  await assert.rejects(changed((d) => d.delete('checkpoint')), /data\/checkpoint is missing/);
  for (const { name, kcr_hex, expect } of kcr.snapshots) {
    if (expect.ok) continue;
    await assert.rejects(changed((d) => d.set('latest.kcr', Buffer.from(kcr_hex, 'hex'))), { message: `data/latest.kcr does not verify: ${expect.error}` }, name);
  }
  const entries = logOf(snapshot);
  const note = good.get('checkpoint').toString();
  const notes = {
    'its origin': checkpointOf(entries, 'nocash.org/keepcryptdb/log'),
    'its form': Buffer.from(`${note}\n`),
    'its signature': Buffer.from(note.replace(/(.)(.{20})\n$/, (_, c, rest) => `${c === 'A' ? 'B' : 'A'}${rest}\n`)),
    'the checkpoint’s number': checkpointOf(entries.slice(1)),
    'the checkpoint’s': checkpointOf(entries, undefined, rootOf(entries.slice(1))),
  };
  for (const [why, bytes] of Object.entries(notes)) await assert.rejects(changed((d) => d.set('checkpoint', bytes)), new RegExp(why), why);
  const bundle = [...good.keys()].find((path) => path.startsWith('log/tile/entries/'));
  const tile = [...good.keys()].find((path) => path.startsWith('log/tile/0/'));
  await assert.rejects(changed((d) => d.delete(bundle)), /the checkpoint’s number/);
  await assert.rejects(changed((d) => d.set(bundle, Buffer.from(d.get(bundle)).fill(1, 5, 6))), /the checkpoint’s$/);
  await assert.rejects(changed((d) => d.delete(tile)), /missing or not the log’s/);
  await assert.rejects(changed((d) => d.set(tile, Buffer.alloc(32))), /missing or not the log’s/);
  await assert.rejects(changed((d) => d.set('log/tile/0/001.p/3', Buffer.alloc(96))), /not the registry’s/);
  await assert.rejects(changed((d) => d.set('secret.pem', Buffer.from('x'))), /not the registry’s/);
  // A log that verifies, and is not this snapshot's.
  const more = [...entries, entries[0]];
  await assert.rejects(withData(dataOf(snapshot, more)), /counts are not the log’s/);
  await assert.rejects(withData(dataOf(snapshot, entries.slice(0, -1))), /counts are not the log’s/);
});

test('an empty log and snapshot build with no tiles', async () => {
  const empty = hex(named(kcr.snapshots, 'empty').kcr_hex);
  const data = dataOf(empty);
  assert.deepEqual([...data.keys()], ['latest.kcr', 'checkpoint']);
  assert.match(text(await withData(data), 'index.html'), /registered seals: 0\./);
});

test('the tiles of a longer log are C2SP’s', () => {
  const entries = Array.from({ length: 66_000 }, (_, i) => {
    const entry = Buffer.alloc(36);
    entry.writeUInt32BE(i);
    return entry;
  });
  const tiles = logTiles(entries);
  // 257 full and one partial tile of level 0 and of entries; one full and one partial of level 1; one of level 2.
  const count = (kind) => [...tiles.keys()].filter((path) => path.startsWith(`log/tile/${kind}/`)).length;
  assert.deepEqual(['entries', 0, 1, 2, 3].map(count), [258, 258, 2, 1, 0]);
  assert.equal(tiles.get('log/tile/entries/257.p/208').length, 208 * 38);
  assert.equal(tiles.get('log/tile/1/001.p/1').length, 32);
  assert.deepEqual(tiles.get('log/tile/1/001.p/1'), rootOf(entries.slice(65_536, 65_792)));
  assert.deepEqual(tiles.get('log/tile/2/000.p/1'), rootOf(entries.slice(0, 65_536)));
});

test('a configuration a static host cannot serve fails the build', async () => {
  const bad = async (values, why) =>
    assert.rejects(siteFiles({ configPath: write('bad.json', JSON.stringify({ ...testConfig, key: null, marker: null, ...values })), dataDir: emptyData }), why);
  await bad({ checks: 'proof' }, /no bucket proofs/);
  await bad({ register: '' }, /takes no registration/);
  await bad({ base: '' }, /base is not/);
  await bad({ register: 'https://r.example' }, /Content-Security-Policy is not/);
});

test('a push to a branch other than main builds nothing: main is what nocash.org shows', () => {
  const run = (env) => spawnSync('sh', ['-c', vercel.ignoreCommand], { env: { PATH: process.env.PATH, ...env } }).status;
  // Vercel skips the build on 0 and builds on 1.
  assert.equal(run({ VERCEL_ENV: 'preview', VERCEL_GIT_COMMIT_REF: 'm9-registry' }), 0);
  assert.equal(run({ VERCEL_ENV: 'production', VERCEL_GIT_COMMIT_REF: 'main' }), 1);
  assert.equal(run({ VERCEL_ENV: 'preview' }), 1);
});
