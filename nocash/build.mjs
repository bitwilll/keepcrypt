// Builds nocash/public, the files of nocash.org, with plain Node (24 or newer) and no packages:
//
//   node build.mjs
//
//   /                        the site (site/)
//   /keepcryptdb/            registry/web's release build: the checking page and the offline checker
//   /keepcryptdb/v1/, /log/  the registry's signed public data (data/)
//
// It refuses to write anything unless the data agrees with the key the checking page pins: with a key, the
// snapshot, the checkpoint and the log's tiles must all be there and verify; without one, there must be no data.
// It also refuses if the policy in vercel.json is not the page's, or if a test key or test marker is anywhere in
// the output. It uses no clock, network, randomness or environment: two builds are byte-identical.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildFiles, cspOf, readConfig } from '../Entropy/registry/web/build.mjs';
import { BadData, chunkRootsHere, verifySnapshot } from '../Entropy/registry/web/src/snapshot.ts';
import { importRegistryKey, verifySignature } from '../Entropy/registry/web/src/crypto.ts';
import { dateText } from '../Entropy/registry/web/src/date.ts';

const HERE = dirname(fileURLToPath(import.meta.url));
const ENTROPY = join(HERE, '..', 'Entropy');
export const RELEASE_CONFIG = join(ENTROPY, 'registry', 'web', 'config.release.json');
export const DATA = join(HERE, 'data');
export const PUBLIC = join(HERE, 'public');
/** The path the devices' QR codes open (core's REGISTRY_ORIGIN). */
const BASE = '/keepcryptdb';

const sha256 = (...parts) => {
  const hash = createHash('sha256');
  for (const part of parts) hash.update(part);
  return hash.digest();
};
const integrity = (data) => `sha384-${createHash('sha384').update(data).digest('base64')}`;

/** Every file under `dir`, as path to bytes, in order; `dir` may hold plain files and directories alone. */
function readTree(dir, prefix = '') {
  const files = new Map();
  if (!existsSync(join(dir, prefix))) return files;
  const listed = readdirSync(join(dir, prefix), { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1));
  for (const item of listed) {
    const path = prefix === '' ? item.name : `${prefix}/${item.name}`;
    if (item.isDirectory()) for (const [name, data] of readTree(dir, path)) files.set(name, data);
    else if (item.isFile()) files.set(path, readFileSync(join(dir, path)));
    else throw new Error(`${path}: neither a file nor a directory`);
  }
  return files;
}

const leafHash = (entry) => sha256(Buffer.of(0), entry);
const nodeHash = (left, right) => sha256(Buffer.of(1), left, right);

/** RFC 6962's tree hash. */
function treeHash(leaves) {
  if (leaves.length === 0) return sha256();
  if (leaves.length === 1) return leaves[0];
  let split = 1;
  while (split * 2 < leaves.length) split *= 2;
  return nodeHash(treeHash(leaves.slice(0, split)), treeHash(leaves.slice(split)));
}

/** A tile's number as tlog-tiles writes it: 1234067 is x001/x234/067. */
function tileNumber(n) {
  const groups = [String(n % 1000).padStart(3, '0')];
  for (let rest = Math.floor(n / 1000); rest > 0; rest = Math.floor(rest / 1000)) {
    groups.unshift(`x${String(rest % 1000).padStart(3, '0')}`);
  }
  return groups.join('/');
}

/** The tiles of one row: path after `log/tile/<kind>/` to its items. */
function* rowTiles(items) {
  for (let i = 0; i * 256 < items.length; i++) {
    const part = items.slice(i * 256, (i + 1) * 256);
    yield [part.length === 256 ? tileNumber(i) : `${tileNumber(i)}.p/${part.length}`, part];
  }
}

/** Every tile of a log of these 36-byte entries (registry/README.md, "Log"). */
export function logTiles(entries) {
  const tiles = new Map();
  const length = Buffer.from([0, 36]);
  for (const [name, part] of rowTiles(entries)) {
    tiles.set(`log/tile/entries/${name}`, Buffer.concat(part.flatMap((entry) => [length, entry])));
  }
  let row = entries.map(leafHash);
  for (let level = 0; row.length > 0; level++) {
    for (const [name, part] of rowTiles(row)) tiles.set(`log/tile/${level}/${name}`, Buffer.concat(part));
    const above = [];
    for (let i = 0; (i + 1) * 256 <= row.length; i++) above.push(treeHash(row.slice(i * 256, (i + 1) * 256)));
    row = above;
  }
  return tiles;
}

/** The entries in the bundles among `files`, in order. */
function readEntries(files) {
  const bundles = [...files].filter(([path]) => path.startsWith('log/tile/entries/'));
  const at = ([path]) => Number(path.slice('log/tile/entries/'.length).replace(/\.p\/\d+$/, '').replace(/[x/]/g, ''));
  bundles.sort((a, b) => at(a) - at(b));
  const entries = [];
  for (const [path, data] of bundles) {
    if (data.length % 38 !== 0) throw new Error(`${path}: not a bundle`);
    for (let i = 0; i < data.length; i += 38) {
      if (data.readUInt16BE(i) !== 36) throw new Error(`${path}: not a bundle`);
      entries.push(data.subarray(i + 2, i + 38));
    }
  }
  return entries;
}

/** Checks a signed checkpoint (registry/core/src/note.rs): its size and root. */
async function readCheckpoint(note, origin, key, keyBytes) {
  const match = /^([^\n]+)\n(\d+)\n([A-Za-z0-9+/]{43}=)\n\n— ([^\n ]+) ([A-Za-z0-9+/]{91}=)\n$/.exec(note.toString('utf8'));
  const bad = (why) => new Error(`checkpoint: ${why}`);
  if (match === null) throw bad('its form');
  const [, name, size, root, signer, line] = match;
  if (name !== origin || signer !== origin) throw bad(`its origin is not ${origin}`);
  if (String(BigInt(size)) !== size || BigInt(size) > BigInt(Number.MAX_SAFE_INTEGER)) throw bad('its size');
  const [rootBytes, raw] = [root, line].map((text) => Buffer.from(text, 'base64'));
  if (rootBytes.toString('base64') !== root || raw.toString('base64') !== line) throw bad('its base64');
  const id = sha256(origin, Buffer.from([0x0a, 0x01]), keyBytes).subarray(0, 4);
  const text = Buffer.from(`${name}\n${size}\n${root}\n`);
  if (!raw.subarray(0, 4).equals(id) || !(await verifySignature(key, text, Uint8Array.from(raw.subarray(4))))) {
    throw bad('its signature');
  }
  return { size: Number(size), root: rootBytes };
}

/** Verifies the data against the pinned key; returns the snapshot's header, or null with neither key nor data. */
async function checkData(config, data, rooter) {
  if (config.key === null) {
    if (data.size > 0) throw new Error('data/ holds files, and the checking page pins no key to verify them with');
    return null;
  }
  for (const path of ['latest.kcr', 'checkpoint']) {
    if (!data.has(path)) throw new Error(`the checking page pins a key, and data/${path} is missing`);
  }
  const keyBytes = Buffer.from(config.key, 'hex');
  const key = await importRegistryKey(Uint8Array.from(keyBytes));
  let snapshot;
  try {
    snapshot = await verifySnapshot(Uint8Array.from(data.get('latest.kcr')), key, rooter);
  } catch (e) {
    throw e instanceof BadData ? new Error(`data/latest.kcr does not verify: ${e.code}`) : e;
  }
  const checkpoint = await readCheckpoint(data.get('checkpoint'), `${config.host}/log`, key, keyBytes);

  const entries = readEntries(data);
  if (entries.length !== checkpoint.size) throw new Error('the log’s entries are not the checkpoint’s number');
  if (!treeHash(entries.map(leafHash)).equals(checkpoint.root)) throw new Error('the log’s root is not the checkpoint’s');
  const tiles = logTiles(entries);
  for (const [path, tile] of tiles) {
    if (!data.has(path) || !data.get(path).equals(tile)) throw new Error(`data/${path} is missing or not the log’s`);
  }
  for (const path of data.keys()) {
    if (path !== 'latest.kcr' && path !== 'checkpoint' && !tiles.has(path)) throw new Error(`data/${path}: not the registry’s`);
  }
  const counts = new Map();
  for (const entry of entries) {
    const tag = entry.toString('hex', 0, 16);
    counts.set(tag, Math.min(65_535, (counts.get(tag) ?? 0) + 1));
  }
  const body = Buffer.from(snapshot.body);
  for (let at = 0; at < body.length; at += 18) {
    if (counts.get(body.toString('hex', at, at + 16)) !== body.readUInt16BE(at + 16)) {
      throw new Error('the snapshot’s counts are not the log’s');
    }
  }
  if (counts.size !== body.length / 18) throw new Error('the snapshot’s counts are not the log’s');
  return snapshot.header;
}

/** Throws if a test key (vectors/kcr.json), its seed or a test marker is in any output file, in any usual form. */
export function refuseTestKeys(files) {
  const { keys } = JSON.parse(readFileSync(join(ENTROPY, 'vectors', 'kcr.json'), 'utf8'));
  const secrets = Object.values(keys).flatMap(({ label, public_key_hex }) => [Buffer.from(public_key_hex, 'hex'), sha256(label)]);
  if (secrets.length < 4) throw new Error('vectors/kcr.json: no test keys');
  const texts = secrets.flatMap((bytes) => [bytes.toString('hex'), ...['base64', 'base64url'].map((form) => bytes.toString(form).slice(0, 42))]);
  for (const [path, data] of files) {
    const text = data.toString('latin1');
    const lower = text.toLowerCase();
    const found =
      /KC_TEST_[A-Z_]*DO_NOT_SHIP/.test(text) ||
      secrets.some((bytes) => data.includes(bytes)) ||
      texts.some((form) => text.includes(form) || lower.includes(form));
    if (found) throw new Error(`${path}: a test key or a test marker`);
  }
}

/** vercel.json's policy must be the page's, with frame-ancestors, so a registration origin is in both or neither. */
function checkPolicy(config) {
  const { headers } = JSON.parse(readFileSync(join(HERE, 'vercel.json'), 'utf8'));
  const policies = headers.flatMap((rule) => rule.headers.filter((h) => h.key === 'Content-Security-Policy').map((h) => h.value));
  if (policies.join() !== `${cspOf(config)}; frame-ancestors 'none'`) {
    throw new Error('vercel.json’s Content-Security-Policy is not the checking page’s');
  }
}

/** What the site says of the registry’s state: never more than this build holds. */
function stateLines(config, header) {
  const lines =
    header === null
      ? ['<li><strong>No production key yet.</strong> Until there is one, every check answers “Cannot check”.</li>']
      : [`<li><strong>Latest signed snapshot:</strong> No. ${header.number}, dated ${dateText(header.date)}, registered seals: ${header.count}.</li>`];
  if (config.register === null) lines.push('<li><strong>Registration is not open.</strong> No seal can be added yet.</li>');
  return lines.join('\n');
}

/**
 * Every file of the site, as path to bytes. `allowTestKeys` is the tests’ alone (no command reaches it): it
 * lets a build with the public test key be looked at in a browser.
 */
export async function siteFiles({ configPath = RELEASE_CONFIG, dataDir = DATA, rooter = chunkRootsHere, allowTestKeys = false } = {}) {
  const config = readConfig(configPath);
  if (config.base !== BASE) throw new Error(`the checking page’s base is not ${BASE}`);
  if (config.checks !== 'snapshot') throw new Error('a static host answers no bucket proofs: checks must be "snapshot"');
  if (config.register === '') throw new Error('a static host takes no registration');
  checkPolicy(config);
  const data = readTree(dataDir);
  data.delete('README.md');
  const header = await checkData(config, data, rooter);

  const files = new Map();
  const site = (name) => readFileSync(join(HERE, 'site', name));
  const css = site('site.css');
  const stylePath = `site-${sha256(css).toString('hex').slice(0, 16)}.css`;
  files.set(stylePath, css);
  const values = {
    CSP: cspOf(config),
    STYLE: `/${stylePath}`,
    STYLE_INTEGRITY: integrity(css),
    STATE: stateLines(config, header),
  };
  for (const name of ['index.html', '404.html']) {
    const filled = site(name).toString('utf8').replace(/\{\{(\w+)\}\}/g, (_, value) => {
      if (!Object.hasOwn(values, value)) throw new Error(`${name}: ${value}`);
      return values[value];
    });
    files.set(name, Buffer.from(filled));
  }
  for (const [name, { data: bytes }] of buildFiles(configPath)) files.set(`keepcryptdb/${name}`, bytes);
  for (const [name, bytes] of data) files.set(`keepcryptdb/${name === 'latest.kcr' ? 'v1/snapshot/latest' : name === 'checkpoint' ? 'log/checkpoint' : name}`, bytes);
  if (!allowTestKeys) refuseTestKeys(files);
  return new Map([...files].sort(([a], [b]) => (a < b ? -1 : 1)));
}

/** Builds into `out`, replacing an earlier build alone. */
export async function build(out, options) {
  const files = await siteFiles(options);
  if (existsSync(out)) {
    if (readdirSync(out).length > 0 && !existsSync(join(out, 'keepcryptdb', 'dist-manifest.json'))) {
      throw new Error(`${out}: not a build`);
    }
    rmSync(out, { recursive: true });
  }
  for (const [path, data] of files) {
    mkdirSync(dirname(join(out, path)), { recursive: true });
    writeFileSync(join(out, path), data);
  }
  return files;
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv.length > 2) throw new Error('usage: node build.mjs');
  for (const [path, data] of await build(PUBLIC)) console.log(`${sha256(data).toString('hex')}  ${path}`);
}
