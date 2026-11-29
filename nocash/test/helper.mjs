// Shared by the tests: vercel.json's rules interpreted as Vercel documents them, and registry data signed with
// the public test key (Entropy/registry/web/test/helper.mjs).
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { hex, kcr, named, quickRooter, sha256, TEST_KEY_HEX, testSign } from '../../Entropy/registry/web/test/helper.mjs';
import { logTiles } from '../build.mjs';

export { hex, kcr, named, quickRooter, TEST_KEY_HEX };
export const vercel = JSON.parse(readFileSync(new URL('../vercel.json', import.meta.url), 'utf8'));
export const MARKER = 'KC_TEST_REGISTRY_DO_NOT_SHIP';

/** A `source` pattern (path-to-regexp, strict and case-sensitive) as a whole-path expression: literals and groups. */
export function sourcePattern(source) {
  let out = '';
  for (let i = 0; i < source.length; ) {
    if (source[i] !== '(') {
      if (/[:*+?{}\\]/.test(source[i])) throw new Error(`${source}: syntax the tests do not read`);
      out += source[i].replace(/[.$^|[\]]/, '\\$&');
      i++;
      continue;
    }
    if (source[i + 1] === '?') throw new Error(`${source}: a group may not start with ?`);
    let depth = 0;
    const start = i;
    do {
      if (source[i] === '\\') i++;
      else if (source[i] === '(') {
        if (depth > 0 && source[i + 1] !== '?') throw new Error(`${source}: no capturing group inside a group`);
        depth++;
      } else if (source[i] === ')') depth--;
      i++;
    } while (depth > 0);
    out += source.slice(start, i);
  }
  return new RegExp(`^${out}$`);
}

const TYPES = {
  html: 'text/html; charset=utf-8',
  css: 'text/css; charset=utf-8',
  js: 'application/javascript; charset=utf-8',
  json: 'application/json; charset=utf-8',
  svg: 'image/svg+xml',
  webmanifest: 'application/manifest+json; charset=utf-8',
};

/** Every header rule that matches `path`, as [key, value] pairs. */
export function headersOf(path) {
  return vercel.headers.filter((rule) => sourcePattern(rule.source).test(path)).flatMap((rule) => rule.headers.map((h) => [h.key, h.value]));
}

/** What the host answers for a path: a file first, then a rewrite, else 404.html. */
export function answer(files, path) {
  const file = (name) => (files.has(name) ? name : null);
  let name = file(path.slice(1)) ?? (path === '/' ? 'index.html' : null);
  if (name === null) {
    const rewrite = vercel.rewrites.find((rule) => sourcePattern(rule.source).test(path));
    if (rewrite !== undefined) name = file(rewrite.destination.slice(1));
  }
  const status = name === null ? 404 : 200;
  name ??= '404.html';
  const extension = /\.([a-z]+)$/.exec(name)?.[1];
  const headers = { 'Content-Type': TYPES[extension] ?? 'application/octet-stream', ...Object.fromEntries(headersOf(path)) };
  return { status, name, data: files.get(name), headers };
}

/** A log whose counts are a snapshot's: each entry's tag as often as its count, the tag's last 16 bytes zero. */
export function logOf(snapshot) {
  const entries = [];
  for (let at = 122; at < snapshot.length; at += 18) {
    const entry = Buffer.alloc(36);
    Buffer.from(snapshot.subarray(at, at + 16)).copy(entry);
    entry.writeUInt32BE(20260301, 32);
    const times = new DataView(snapshot.buffer, snapshot.byteOffset).getUint16(at + 16);
    for (let i = 0; i < times; i++) entries.push(entry);
  }
  return entries;
}

const node = (left, right) => Buffer.from(sha256(Buffer.concat([Buffer.of(1), left, right])));

/** RFC 6962's root, as a running list of peaks: apart from build.mjs's. */
export function rootOf(entries) {
  const peaks = [];
  for (const entry of entries) {
    let hash = Buffer.from(sha256(Buffer.concat([Buffer.of(0), entry])));
    let level = 0;
    while (peaks.length > 0 && peaks.at(-1)[0] === level) {
      hash = node(peaks.pop()[1], hash);
      level++;
    }
    peaks.push([level, hash]);
  }
  if (peaks.length === 0) return createHash('sha256').digest();
  return peaks.map((p) => p[1]).reduceRight((right, left) => node(left, right));
}

/** A checkpoint of `entries`, signed with the test key. */
export function checkpointOf(entries, origin = 'nocash.org/log', root = rootOf(entries)) {
  const text = `${origin}\n${entries.length}\n${root.toString('base64')}\n`;
  const id = Buffer.from(sha256(Buffer.concat([Buffer.from(origin), Buffer.of(0x0a, 0x01), hex(TEST_KEY_HEX)]))).subarray(0, 4);
  return Buffer.from(`${text}\n— ${origin} ${Buffer.concat([id, testSign(Buffer.from(text))]).toString('base64')}\n`);
}

/** The data/ files of a snapshot, as path to bytes. */
export function dataOf(snapshot, entries = logOf(snapshot)) {
  return new Map([['latest.kcr', Buffer.from(snapshot)], ['checkpoint', checkpointOf(entries)], ...logTiles(entries)]);
}

export function writeFiles(dir, files) {
  for (const [path, data] of files) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), data);
  }
  return dir;
}

/** The release configuration with the test key in it. */
export const testConfig = { host: 'nocash.org', base: '/keepcryptdb', checks: 'snapshot', register: null, key: TEST_KEY_HEX, marker: MARKER };
