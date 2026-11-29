// The offline checker's saved snapshot: the one thing the page stores, in the Cache API, and only on an
// explicit press. The record is the 1,024 chunk roots and then the whole signed file, put in one write. The
// chunk roots save rehashing the whole tree for each check; they are not trusted: a proof built with them is
// verified against the signed root like any other (proof.ts).
import { concat, equalBytes } from './bytes.ts';
import { type RegistryKey } from './crypto.ts';
import { type RegistryDate, ageInDays } from './date.ts';
import { CHUNKS } from './merkle.ts';
import type { Fetched } from './net.ts';
import { buildKcp1 } from './proof.ts';
import { type ChunkRooter, type DataError, type Header, SIGNED_BYTES, BadData, readHeader, verifySnapshot } from './snapshot.ts';

export const SNAPSHOT_CACHE = 'keepcrypt-snapshot-v1';
const SNAPSHOT_KEY = '/saved-snapshot';
const ROOTS_BYTES = 32 * CHUNKS;

export interface SavedCopy {
  readonly roots: Uint8Array;
  readonly file: Uint8Array;
}

/** The saved record, unverified, or null when none is held. */
export async function loadSaved(caches: CacheStorage): Promise<SavedCopy | null> {
  if (!(await caches.has(SNAPSHOT_CACHE))) return null;
  const cache = await caches.open(SNAPSHOT_CACHE);
  const response = await cache.match(SNAPSHOT_KEY);
  if (response === undefined) return null;
  const bytes = new Uint8Array(await response.arrayBuffer());
  return { roots: bytes.slice(0, ROOTS_BYTES), file: bytes.subarray(ROOTS_BYTES) };
}

/** The saved copy's header, its signature verified; null when none is held. Throws on a damaged copy. */
export async function savedHeader(caches: CacheStorage, key: RegistryKey): Promise<Header | null> {
  const saved = await loadSaved(caches);
  if (saved === null) return null;
  if (saved.file.length < SIGNED_BYTES) throw new BadData('TooShort');
  return readHeader(saved.file.subarray(0, SIGNED_BYTES), key);
}

export type SavedProof =
  | { readonly kind: 'none' }
  | { readonly kind: 'proof'; readonly kcp1: Uint8Array }
  | { readonly kind: 'broken' };

/** One bucket's KCP1 bytes from the saved copy, still to be verified. */
export async function savedProof(caches: CacheStorage | null, bucket: number): Promise<SavedProof> {
  if (caches === null) return { kind: 'none' };
  try {
    const saved = await loadSaved(caches);
    if (saved === null) return { kind: 'none' };
    return { kind: 'proof', kcp1: await buildKcp1(saved.file, saved.roots, bucket) };
  } catch {
    return { kind: 'broken' };
  }
}

export type UpdateResult =
  | { readonly kind: 'saved'; readonly header: Header }
  | { readonly kind: 'same'; readonly header: Header }
  | { readonly kind: 'older'; readonly held: Header; readonly offered: Header }
  | { readonly kind: 'differs'; readonly held: Header }
  | { readonly kind: 'future'; readonly offered: Header }
  | { readonly kind: 'bad'; readonly code: DataError }
  | { readonly kind: 'not-stored' }
  | { readonly kind: 'fetch'; readonly fetched: Fetched };

/**
 * Verifies a fetched snapshot whole, then stores it unless it is older than the one held, differs from it
 * under the same number, or is dated more than a day after this device's clock.
 */
export async function updateSaved(
  caches: CacheStorage,
  key: RegistryKey,
  fetched: Fetched,
  today: RegistryDate,
  rooter: ChunkRooter,
): Promise<UpdateResult> {
  if (fetched.kind !== 'bytes') return { kind: 'fetch', fetched };
  let held: Header | null;
  try {
    held = await savedHeader(caches, key);
  } catch (e) {
    // A damaged copy answers nothing, so a verified snapshot replaces it.
    if (!(e instanceof BadData)) throw e;
    held = null;
  }
  try {
    const snapshot = await verifySnapshot(fetched.bytes, key, rooter);
    const offered = snapshot.header;
    if (ageInDays(offered.date, today) < -1) return { kind: 'future', offered };
    if (held !== null && offered.number < held.number) return { kind: 'older', held, offered };
    if (held !== null && offered.number === held.number && !equalBytes(offered.bytes, held.bytes)) {
      return { kind: 'differs', held };
    }
    const record = concat(snapshot.chunkRoots, snapshot.file);
    try {
      const cache = await caches.open(SNAPSHOT_CACHE);
      await cache.put(SNAPSHOT_KEY, new Response(record, { headers: { 'Content-Type': 'application/octet-stream' } }));
    } catch {
      return { kind: 'not-stored' };
    }
    return { kind: held !== null && held.number === offered.number ? 'same' : 'saved', header: offered };
  } catch (e) {
    if (e instanceof BadData) return { kind: 'bad', code: e.code };
    throw e;
  }
}
