// The answer to one check. Every input is injected (the key, the clock, the registry's answer, the saved copy),
// so the tests reach every answer. It fails closed: anything but a verified proof of T's own bucket is
// "Cannot check", and a go-ahead code is computed only after one without an entry for T.
import { equalBytes, fromHex } from './bytes.ts';
import { type RegistryKey, Unsupported, importRegistryKey } from './crypto.ts';
import { type RegistryDate, ageInDays, FRESH_DAYS } from './date.ts';
import type { CheckRequest } from './fragment.ts';
import { bucketAt } from './merkle.ts';
import type { Fetched } from './net.ts';
import { type VerifiedProof, kcp1OfRecord, verifyProof } from './proof.ts';
import type { SavedProof } from './saved.ts';
import { goAheadCode, sealId } from './seal.ts';
import { BadData, type DataError, findCount } from './snapshot.ts';
import { proofQrText } from './ur.ts';

export type Source = 'network' | 'saved';

/** Why nothing was answered. */
export type Cannot =
  | { readonly why: 'no-key' }
  | { readonly why: 'unsupported'; readonly detail: string }
  | { readonly why: 'offline' }
  | { readonly why: 'status'; readonly status: number }
  | { readonly why: 'broken' }
  | { readonly why: 'bad-data'; readonly code: DataError; readonly source: Source }
  | { readonly why: 'wrong-bucket'; readonly source: Source }
  | { readonly why: 'future'; readonly date: RegistryDate; readonly source: Source }
  | { readonly why: 'older'; readonly date: RegistryDate; readonly heldDate: RegistryDate }
  | { readonly why: 'differs' }
  | { readonly why: 'saved-broken' }
  | { readonly why: 'internal' };

export interface Facts {
  readonly sealId: string;
  readonly date: RegistryDate;
  readonly number: bigint;
  readonly source: Source;
  /** Older than 30 days, or dated tomorrow by this device's clock. */
  readonly warning: 'stale' | 'tomorrow' | null;
}

export type Answer =
  /** A check, no entry: the code, and the go-ahead QR's text (null when no QR holds it). */
  | { readonly kind: 'go'; readonly facts: Facts; readonly code: string; readonly qrText: string | null }
  /** A check, an entry. */
  | { readonly kind: 'stop'; readonly facts: Facts }
  /** A re-check, no entry. */
  | { readonly kind: 'clear'; readonly facts: Facts }
  /** A re-check, an entry. */
  | { readonly kind: 'count'; readonly facts: Facts; readonly count: number }
  | { readonly kind: 'cannot'; readonly sealId: string; readonly recheck: boolean; readonly cannot: Cannot };

export interface Inputs {
  /** The pinned key's 64 hex characters, or null: nothing can be checked. */
  readonly keyHex: string | null;
  readonly today: RegistryDate;
  readonly fetchProof: (prefix: string) => Promise<Fetched>;
  readonly savedProof: (bucket: number) => Promise<SavedProof>;
}

/** The pinned key, ready to verify with, or why there is none. */
export async function pinnedKey(keyHex: string | null): Promise<RegistryKey | Cannot> {
  if (keyHex === null) return { why: 'no-key' };
  const bytes = fromHex(keyHex, 32);
  if (bytes === null) return { why: 'no-key' };
  try {
    return await importRegistryKey(bytes);
  } catch (e) {
    return { why: 'unsupported', detail: e instanceof Unsupported ? e.message : 'unknown' };
  }
}

interface Evidence {
  readonly proof: VerifiedProof;
  readonly source: Source;
}

/** Verifies a proof for `bucket`, or says why not. */
async function evidenceOf(
  kcp1: () => Uint8Array,
  source: Source,
  bucket: number,
  key: RegistryKey,
): Promise<Evidence | Cannot> {
  try {
    const proof = await verifyProof(kcp1(), key);
    return proof.bucket === bucket ? { proof, source } : { why: 'wrong-bucket', source };
  } catch (e) {
    if (e instanceof BadData) return { why: 'bad-data', code: e.code, source };
    if (e instanceof Unsupported) return { why: 'unsupported', detail: e.message };
    throw e;
  }
}

/**
 * The evidence to answer from. The registry's, unless the registry gave no answer at all: then the saved
 * copy's. A registry answer older than the saved copy, or another under the same number, is refused.
 */
async function chooseEvidence(
  fetched: Fetched,
  saved: SavedProof,
  bucket: number,
  key: RegistryKey,
): Promise<Evidence | Cannot> {
  if (fetched.kind === 'status') return { why: 'status', status: fetched.status };
  if (fetched.kind === 'broken') return { why: 'broken' };
  const held: Evidence | Cannot | null =
    saved.kind === 'proof'
      ? await evidenceOf(() => saved.kcp1, 'saved', bucket, key)
      : saved.kind === 'broken'
        ? { why: 'saved-broken' }
        : null;
  if (fetched.kind === 'offline') return held ?? { why: 'offline' };
  const found = await evidenceOf(() => kcp1OfRecord(fetched.bytes), 'network', bucket, key);
  if ('why' in found || held === null || 'why' in held) return found;
  const [now, before] = [found.proof.header, held.proof.header];
  if (now.number < before.number) return { why: 'older', date: now.date, heldDate: before.date };
  if (now.number === before.number && !equalBytes(now.bytes, before.bytes)) return { why: 'differs' };
  return found;
}

function cannotAnswer(request: CheckRequest, cannot: Cannot): Answer {
  return { kind: 'cannot', sealId: sealId(request.tag), recheck: request.nonce === null, cannot };
}

async function answerWith(request: CheckRequest, inputs: Inputs): Promise<Answer> {
  const id = sealId(request.tag);
  const cannot = (why: Cannot): Answer => cannotAnswer(request, why);
  const key = await pinnedKey(inputs.keyHex);
  if ('why' in key) return cannot(key);

  const bucket = bucketAt(request.tag, 0);
  const [fetched, saved] = await Promise.all([
    inputs.fetchProof(bucket.toString(16).padStart(5, '0')),
    inputs.savedProof(bucket),
  ]);
  const evidence = await chooseEvidence(fetched, saved, bucket, key);
  if ('why' in evidence) return cannot(evidence);

  const { proof, source } = evidence;
  const age = ageInDays(proof.header.date, inputs.today);
  if (age < -1) return cannot({ why: 'future', date: proof.header.date, source });
  const facts: Facts = {
    sealId: id,
    date: proof.header.date,
    number: proof.header.number,
    source,
    warning: age > FRESH_DAYS ? 'stale' : age < 0 ? 'tomorrow' : null,
  };
  const count = findCount(proof.entries, request.tag);
  if (count !== null) return request.nonce === null ? { kind: 'count', facts, count } : { kind: 'stop', facts };
  if (request.nonce === null) return { kind: 'clear', facts };
  const code = await goAheadCode(request.tag, request.nonce);
  return { kind: 'go', facts, code, qrText: proofQrText(proof.kcp1) };
}

export async function answerCheck(request: CheckRequest, inputs: Inputs): Promise<Answer> {
  try {
    return await answerWith(request, inputs);
  } catch {
    return cannotAnswer(request, { why: 'internal' });
  }
}
