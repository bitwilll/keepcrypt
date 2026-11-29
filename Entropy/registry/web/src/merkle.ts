// The bucket tree behind a snapshot's signed root (core/src/seal/merkle.rs; CLAUDE.md "Bucket proof"):
// leaf(i) = SHA-256(0x00 || "KCE/v1/bucket" || i as 3 bytes || bucket i's entries), node = SHA-256(0x01 ||
// left || right), over all 2^20 buckets in index order.
//
// The tree is computed in chunks of 2^10 buckets. A chunk's root is the node at level 10, so the 1,024 chunk
// roots hold the top half of the tree, and any bucket's path needs only its own chunk's leaves and those roots.
import { ascii, concat } from './bytes.ts';
import { sha256 } from './crypto.ts';

export const BUCKET_BITS = 20;
export const BUCKETS = 1 << BUCKET_BITS;
export const ENTRY_BYTES = 18;
export const CHUNK_BITS = 10;
export const CHUNK_BUCKETS = 1 << CHUNK_BITS;
export const CHUNKS = 1 << (BUCKET_BITS - CHUNK_BITS);

const LEAF_PREFIX = concat(Uint8Array.of(0x00), ascii('KCE/v1/bucket'));
const LEAF_HEAD_BYTES = LEAF_PREFIX.length + 3;

/** The bucket of the tag or entry that starts at `at`: its first 20 bits. */
export function bucketAt(bytes: Uint8Array, at: number): number {
  return (bytes[at] << 12) | (bytes[at + 1] << 4) | (bytes[at + 2] >> 4);
}

function leafInput(index: number, entries: Uint8Array): Uint8Array {
  const input = new Uint8Array(LEAF_HEAD_BYTES + entries.length);
  input.set(LEAF_PREFIX);
  input[LEAF_HEAD_BYTES - 3] = index >> 16;
  input[LEAF_HEAD_BYTES - 2] = index >> 8;
  input[LEAF_HEAD_BYTES - 1] = index;
  input.set(entries, LEAF_HEAD_BYTES);
  return input;
}

export function leaf(index: number, entries: Uint8Array): Promise<Uint8Array> {
  return sha256(leafInput(index, entries));
}

export function node(left: Uint8Array, right: Uint8Array): Promise<Uint8Array> {
  const input = new Uint8Array(65);
  input[0] = 0x01;
  input.set(left, 1);
  input.set(right, 33);
  return sha256(input);
}

/** Every level of the tree over `hashes` (a power of two of them), the hashes first and the root last. */
async function levelsOver(hashes: Uint8Array[]): Promise<Uint8Array[][]> {
  const levels = [hashes];
  let below = hashes;
  while (below.length > 1) {
    const work: Promise<Uint8Array>[] = [];
    for (let i = 0; i < below.length; i += 2) work.push(node(below[i], below[i + 1]));
    below = await Promise.all(work);
    levels.push(below);
  }
  return levels;
}

/** The first entry of `body` (ascending) whose bucket is `bucket` or above. */
export function firstEntryFrom(body: Uint8Array, bucket: number): number {
  let low = 0;
  let high = body.length / ENTRY_BYTES;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if (bucketAt(body, middle * ENTRY_BYTES) < bucket) low = middle + 1;
    else high = middle;
  }
  return low;
}

/** Bucket `bucket`'s entries in an ascending body. */
export function entriesOfBucket(body: Uint8Array, bucket: number): Uint8Array {
  const from = firstEntryFrom(body, bucket) * ENTRY_BYTES;
  return body.subarray(from, firstEntryFrom(body, bucket + 1) * ENTRY_BYTES);
}

async function chunkLevels(body: Uint8Array, chunk: number): Promise<Uint8Array[][]> {
  const first = chunk << CHUNK_BITS;
  let at = firstEntryFrom(body, first) * ENTRY_BYTES;
  const work: Promise<Uint8Array>[] = [];
  for (let index = first; index < first + CHUNK_BUCKETS; index++) {
    const start = at;
    while (at < body.length && bucketAt(body, at) === index) at += ENTRY_BYTES;
    work.push(leaf(index, body.subarray(start, at)));
  }
  return levelsOver(await Promise.all(work));
}

/** The roots of chunks `from` up to `to`, 32 bytes each; `body` holds at least every entry of those chunks. */
export async function chunkRoots(body: Uint8Array, from: number, to: number): Promise<Uint8Array> {
  const out = new Uint8Array(32 * (to - from));
  for (let chunk = from; chunk < to; chunk++) {
    const levels = await chunkLevels(body, chunk);
    out.set(levels[CHUNK_BITS][0], 32 * (chunk - from));
  }
  return out;
}

function split32(bytes: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  for (let at = 0; at < bytes.length; at += 32) out.push(bytes.subarray(at, at + 32));
  return out;
}

/** The root over the 1,024 chunk roots. */
export async function rootOfChunks(roots: Uint8Array): Promise<Uint8Array> {
  if (roots.length !== 32 * CHUNKS) throw new Error('chunk roots');
  const levels = await levelsOver(split32(roots));
  return levels[levels.length - 1][0];
}

/** The 20 siblings of `bucket`'s path, leaf level first, from the body and its chunk roots. */
export async function pathOf(body: Uint8Array, bucket: number, roots: Uint8Array): Promise<Uint8Array> {
  const lower = await chunkLevels(body, bucket >> CHUNK_BITS);
  const upper = await levelsOver(split32(roots));
  const siblings: Uint8Array[] = [];
  for (let level = 0; level < CHUNK_BITS; level++) {
    siblings.push(lower[level][((bucket & (CHUNK_BUCKETS - 1)) >> level) ^ 1]);
  }
  for (let level = CHUNK_BITS; level < BUCKET_BITS; level++) {
    siblings.push(upper[level - CHUNK_BITS][(bucket >> level) ^ 1]);
  }
  return concat(...siblings);
}

/** The root a bucket's leaf and its 20 siblings (640 bytes) give. */
export async function rootOfPath(bucket: number, entries: Uint8Array, siblings: Uint8Array): Promise<Uint8Array> {
  let hash = await leaf(bucket, entries);
  for (let level = 0; level < BUCKET_BITS; level++) {
    const sibling = siblings.subarray(32 * level, 32 * level + 32);
    hash = ((bucket >> level) & 1) === 1 ? await node(sibling, hash) : await node(hash, sibling);
  }
  return hash;
}
