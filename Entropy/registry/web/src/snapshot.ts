// Signed registry snapshots, `.kcr` (core/src/seal/snapshot.rs): the same checks in the same order, the first
// failure winning.
import { ascii, equalBytes, viewOf } from './bytes.ts';
import { type RegistryKey, verifySignature } from './crypto.ts';
import { type RegistryDate, dateFromNumber } from './date.ts';
import { CHUNKS, ENTRY_BYTES, bucketAt, chunkRoots, entriesOfBucket, rootOfChunks } from './merkle.ts';

export const HEADER_BYTES = 58;
export const SIGNED_BYTES = HEADER_BYTES + 64;
export const MAX_ENTRIES = 1 << 22;
export const MAX_SNAPSHOT_BYTES = SIGNED_BYTES + ENTRY_BYTES * MAX_ENTRIES;

export type DataError =
  | 'TooShort'
  | 'BadMagic'
  | 'BadVersion'
  | 'BadSignature'
  | 'BadDate'
  | 'TooManyEntries'
  | 'BadLength'
  | 'Unsorted'
  | 'Duplicate'
  | 'ZeroCount'
  | 'RootMismatch'
  | 'BucketOutOfRange'
  | 'EntryOutsideBucket'
  | 'ProofCount'
  | 'BadRecord';

/** Data that failed a check. */
export class BadData extends Error {
  readonly code: DataError;
  constructor(code: DataError) {
    super(code);
    this.code = code;
  }
}

export interface Header {
  readonly number: bigint;
  readonly date: RegistryDate;
  readonly count: number;
  readonly root: Uint8Array;
  /** The 58 signed bytes. */
  readonly bytes: Uint8Array;
}

/** The header checks a snapshot and a proof share, over the header and its signature (122 bytes). */
export async function readHeader(signed: Uint8Array, key: RegistryKey): Promise<Header> {
  const bytes = signed.slice(0, HEADER_BYTES);
  const view = viewOf(bytes);
  if (!equalBytes(bytes.subarray(0, 4), ascii('KCR1'))) throw new BadData('BadMagic');
  if (view.getUint16(4) !== 1) throw new BadData('BadVersion');
  if (!(await verifySignature(key, bytes, signed.slice(HEADER_BYTES, SIGNED_BYTES)))) throw new BadData('BadSignature');
  const date = dateFromNumber(view.getUint32(14));
  if (date === null) throw new BadData('BadDate');
  const count = view.getBigUint64(18);
  if (count > BigInt(MAX_ENTRIES)) throw new BadData('TooManyEntries');
  return { number: view.getBigUint64(6), date, count: Number(count), root: bytes.slice(26, 58), bytes };
}

/**
 * The pass over a body's entries, in order: each in `bucket` (a proof's, when given), above the one before,
 * with a count of at least 1.
 */
export function checkEntries(body: Uint8Array, bucket: number | null): void {
  const view = viewOf(body);
  let [a, b, c, d] = [0, 0, 0, 0];
  for (let at = 0; at < body.length; at += ENTRY_BYTES) {
    if (bucket !== null && bucketAt(body, at) !== bucket) throw new BadData('EntryOutsideBucket');
    const [e, f, g, h] = [view.getUint32(at), view.getUint32(at + 4), view.getUint32(at + 8), view.getUint32(at + 12)];
    if (at > 0) {
      const order = e - a || f - b || g - c || h - d;
      if (order === 0) throw new BadData('Duplicate');
      if (order < 0) throw new BadData('Unsorted');
    }
    if (view.getUint16(at + 16) === 0) throw new BadData('ZeroCount');
    [a, b, c, d] = [e, f, g, h];
  }
}

/** The registration count of a tag among one bucket's verified entries, or null. */
export function findCount(entries: Uint8Array, tag: Uint8Array): number | null {
  for (let at = 0; at < entries.length; at += ENTRY_BYTES) {
    if (equalBytes(entries.subarray(at, at + 16), tag.subarray(0, 16))) return viewOf(entries).getUint16(at + 16);
  }
  return null;
}

/** Computes a body's 1,024 chunk roots: here, or shared among workers (workers.ts). */
export type ChunkRooter = (body: Uint8Array) => Promise<Uint8Array>;

export const chunkRootsHere: ChunkRooter = (body) => chunkRoots(body, 0, CHUNKS);

export interface VerifiedSnapshot {
  readonly header: Header;
  /** The whole file. */
  readonly file: Uint8Array;
  readonly body: Uint8Array;
  readonly chunkRoots: Uint8Array;
}

/** Checks a whole snapshot: header, signature, length, order and counts, then the root over all 2^20 buckets. */
export async function verifySnapshot(
  file: Uint8Array,
  key: RegistryKey,
  rooter: ChunkRooter = chunkRootsHere,
): Promise<VerifiedSnapshot> {
  if (file.length < SIGNED_BYTES) throw new BadData('TooShort');
  const header = await readHeader(file.subarray(0, SIGNED_BYTES), key);
  const body = file.subarray(SIGNED_BYTES);
  if (body.length !== ENTRY_BYTES * header.count) throw new BadData('BadLength');
  checkEntries(body, null);
  const roots = await rooter(body);
  if (!equalBytes(await rootOfChunks(roots), header.root)) throw new BadData('RootMismatch');
  return { header, file, body, chunkRoots: roots };
}

/** The count of a tag in a verified snapshot, or null. */
export function lookupSnapshot(snapshot: VerifiedSnapshot, tag: Uint8Array): number | null {
  return findCount(entriesOfBucket(snapshot.body, bucketAt(tag, 0)), tag);
}
