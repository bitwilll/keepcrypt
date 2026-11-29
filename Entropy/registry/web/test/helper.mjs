// Shared by the tests: the repository's vectors, and snapshots signed with the public test registry key.
import { createHash, createPrivateKey, hash as hashOnce, sign } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { importRegistryKey } from '../src/crypto.ts';
import { bucketAt, CHUNK_BITS, CHUNKS, ENTRY_BYTES } from '../src/merkle.ts';

export const vectors = (name) => JSON.parse(readFileSync(new URL(`../../../vectors/${name}`, import.meta.url), 'utf8'));
export const kcr = vectors('kcr.json');
export const sealVectors = vectors('seal.json').vectors;

export const hex = (text) => Uint8Array.from(Buffer.from(text, 'hex'));
export const sha256 = (data) => Uint8Array.from(createHash('sha256').update(data).digest());
export const named = (list, name) => list.find((x) => x.name === name);

export const TEST_KEY_HEX = kcr.keys.test_registry.public_key_hex;
export const testKey = () => importRegistryKey(hex(TEST_KEY_HEX));

/** The public test key's private half: its seed is SHA-256 of the label in vectors/kcr.json, so it is no secret. */
const testSigner = createPrivateKey({
  key: Buffer.concat([hex('302e020100300506032b657004220420'), sha256(kcr.keys.test_registry.label)]),
  format: 'der',
  type: 'pkcs8',
});

/** Signs with the public test key. */
export const testSign = (message) => sign(null, message, testSigner);

/** An ascending body of `count` made-up entries, and of `extra` [tag hex, count]. */
export function makeBody(count, extra = []) {
  const entries = [];
  for (let i = 0; i < count; i++) {
    const entry = Buffer.alloc(ENTRY_BYTES);
    createHash('sha256').update(`made-up ${i}`).digest().copy(entry, 0, 0, 16);
    entry.writeUInt16BE(1, 16);
    entries.push(entry);
  }
  for (const [tag, times] of extra) {
    const entry = Buffer.alloc(ENTRY_BYTES);
    Buffer.from(tag, 'hex').copy(entry, 0, 0, 16);
    entry.writeUInt16BE(times, 16);
    entries.push(entry);
  }
  entries.sort(Buffer.compare);
  return Uint8Array.from(Buffer.concat(entries));
}

// The bucket tree over node:crypto's one-shot hash, apart from src/merkle.ts: it signs the snapshots made here
// and spares the tests a WebCrypto pass over 2^20 buckets for each vector.
const digest = (data) => hashOnce('sha256', data, 'buffer');

function chunkRoot(body, chunk) {
  const first = chunk << CHUNK_BITS;
  const inBucket = new Map();
  for (let at = 0; at < body.length; at += ENTRY_BYTES) {
    const bucket = bucketAt(body, at);
    if (bucket >> CHUNK_BITS === chunk) inBucket.set(bucket, [...(inBucket.get(bucket) ?? []), body.subarray(at, at + ENTRY_BYTES)]);
  }
  let level = [];
  for (let bucket = first; bucket < first + (1 << CHUNK_BITS); bucket++) {
    const head = Buffer.from(`\0KCE/v1/bucket${'\0'.repeat(3)}`, 'latin1');
    head.writeUIntBE(bucket, 14, 3);
    level.push(digest(Buffer.concat([head, ...(inBucket.get(bucket) ?? [])])));
  }
  while (level.length > 1) level = pairs(level);
  return level[0];
}

function pairs(level) {
  const out = [];
  for (let i = 0; i < level.length; i += 2) out.push(digest(Buffer.concat([Buffer.of(1), level[i], level[i + 1]])));
  return out;
}

let emptyChunks = null;

/** A `ChunkRooter` (src/snapshot.ts) that hashes only the chunks with entries, and the empty ones once. */
export async function quickRooter(body) {
  emptyChunks ??= Array.from({ length: CHUNKS }, (_, chunk) => chunkRoot(new Uint8Array(), chunk));
  const parts = new Map();
  for (let at = 0; at < body.length; at += ENTRY_BYTES) {
    const chunk = bucketAt(body, at) >> CHUNK_BITS;
    if (!parts.has(chunk)) parts.set(chunk, []);
    parts.get(chunk).push(body.subarray(at, at + ENTRY_BYTES));
  }
  const roots = emptyChunks.map((root, chunk) => (parts.has(chunk) ? chunkRoot(Buffer.concat(parts.get(chunk)), chunk) : root));
  return Uint8Array.from(Buffer.concat(roots));
}

async function rootOf(body) {
  const roots = await quickRooter(body);
  let level = Array.from({ length: CHUNKS }, (_, i) => Buffer.from(roots.subarray(32 * i, 32 * i + 32)));
  while (level.length > 1) level = pairs(level);
  return level[0];
}

/** A whole .kcr over `body`, signed with the test key. */
export async function makeSnapshot(body, number, date) {
  const header = Buffer.alloc(58);
  header.write('KCR1', 0, 'latin1');
  header.writeUInt16BE(1, 4);
  header.writeBigUInt64BE(BigInt(number), 6);
  header.writeUInt32BE(date, 14);
  header.writeBigUInt64BE(BigInt(body.length / ENTRY_BYTES), 18);
  (await rootOf(body)).copy(header, 26);
  return Uint8Array.from(Buffer.concat([header, sign(null, header, testSigner), body]));
}

/** KCP1 bytes in a padded record of `size` bytes (the smallest by default). */
export function makeRecord(kcp1, size = 1024 * Math.ceil((4 + kcp1.length) / 1024)) {
  const record = new Uint8Array(size);
  new DataView(record.buffer).setUint32(0, kcp1.length);
  record.set(kcp1, 4);
  return record;
}

/** A CacheStorage of plain maps. */
export function fakeCaches() {
  const stores = new Map();
  return {
    stores,
    async has(name) {
      return stores.has(name);
    },
    async open(name) {
      if (!stores.has(name)) stores.set(name, new Map());
      const store = stores.get(name);
      return {
        async match(url) {
          return store.has(url) ? new Response(store.get(url)) : undefined;
        },
        async put(url, response) {
          store.set(url, new Uint8Array(await response.arrayBuffer()));
        },
      };
    },
  };
}
