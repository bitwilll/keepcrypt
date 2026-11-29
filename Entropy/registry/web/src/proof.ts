// Signed bucket proofs, KCP1 (core/src/seal/proof.rs), and the padded record the registry serves them in
// (registry/README.md): u32 length L, the L bytes of KCP1, then zeros to a multiple of 1,024.
import { ascii, concat, equalBytes, viewOf } from './bytes.ts';
import { type RegistryKey } from './crypto.ts';
import { BUCKETS, BUCKET_BITS, ENTRY_BYTES, entriesOfBucket, pathOf, rootOfPath } from './merkle.ts';
import { BadData, type Header, SIGNED_BYTES, checkEntries, readHeader } from './snapshot.ts';

export const PREFIX_BYTES = 4 + SIGNED_BYTES + 3 + 2;
export const BASE_BYTES = PREFIX_BYTES + 32 * BUCKET_BITS;
/** The largest record: a bucket of 65,535 entries, padded. */
export const MAX_RECORD_BYTES = 1024 * Math.ceil((4 + BASE_BYTES + ENTRY_BYTES * 65_535) / 1024);

export interface VerifiedProof {
  readonly header: Header;
  readonly bucket: number;
  readonly entries: Uint8Array;
  /** The KCP1 bytes, as a go-ahead QR carries them. */
  readonly kcp1: Uint8Array;
}

/** The KCP1 bytes in a padded record. Any other shape, or a padding byte that is not zero, is refused. */
export function kcp1OfRecord(record: Uint8Array): Uint8Array {
  if (record.length < 1024 || record.length % 1024 !== 0 || record.length > MAX_RECORD_BYTES) {
    throw new BadData('BadRecord');
  }
  const length = viewOf(record).getUint32(0);
  if (length < BASE_BYTES || length > record.length - 4) throw new BadData('BadRecord');
  if (record.subarray(4 + length).some((byte) => byte !== 0)) throw new BadData('BadRecord');
  return record.slice(4, 4 + length);
}

/** Checks KCP1 bytes, in the order of core/src/seal/proof.rs. */
export async function verifyProof(kcp1: Uint8Array, key: RegistryKey): Promise<VerifiedProof> {
  if (kcp1.length < BASE_BYTES) throw new BadData('TooShort');
  if (!equalBytes(kcp1.subarray(0, 4), ascii('KCP1'))) throw new BadData('BadMagic');
  const header = await readHeader(kcp1.subarray(4, 4 + SIGNED_BYTES), key);
  const at = 4 + SIGNED_BYTES;
  const bucket = (kcp1[at] << 16) | (kcp1[at + 1] << 8) | kcp1[at + 2];
  if (bucket >= BUCKETS) throw new BadData('BucketOutOfRange');
  const k = viewOf(kcp1).getUint16(at + 3);
  if (kcp1.length !== BASE_BYTES + ENTRY_BYTES * k) throw new BadData('BadLength');
  if (k > header.count) throw new BadData('ProofCount');
  const entries = kcp1.slice(PREFIX_BYTES, PREFIX_BYTES + ENTRY_BYTES * k);
  checkEntries(entries, bucket);
  const siblings = kcp1.subarray(PREFIX_BYTES + entries.length);
  if (!equalBytes(await rootOfPath(bucket, entries, siblings), header.root)) throw new BadData('RootMismatch');
  return { header, bucket, entries, kcp1 };
}

/** The KCP1 bytes of one bucket, cut from a snapshot file and its chunk roots. `verifyProof` then checks them. */
export async function buildKcp1(file: Uint8Array, roots: Uint8Array, bucket: number): Promise<Uint8Array> {
  const body = file.subarray(SIGNED_BYTES);
  const entries = entriesOfBucket(body, bucket);
  const k = entries.length / ENTRY_BYTES;
  if (k > 0xffff) throw new BadData('BadLength');
  const head = Uint8Array.of(bucket >> 16, bucket >> 8, bucket, k >> 8, k);
  const path = await pathOf(body, bucket, roots);
  return concat(ascii('KCP1'), file.subarray(0, SIGNED_BYTES), head, entries, path);
}
