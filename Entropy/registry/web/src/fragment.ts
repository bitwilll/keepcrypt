// The URL fragment, the page's only input: `#t=<64 lowercase hex>[&n=<16 lowercase hex>]` on /check and
// `#c=<26 characters>` on /register. Anything else is refused whole.
import { fromHex } from './bytes.ts';
import { isSealCode } from './seal.ts';

export interface CheckRequest {
  readonly tag: Uint8Array;
  /** The check's nonce; null for a re-check, which never gives a go-ahead code. */
  readonly nonce: Uint8Array | null;
}

/** `hash` as location.hash gives it, with its '#'. */
export function parseCheck(hash: string): CheckRequest | null {
  const match = /^#t=([0-9a-f]{64})(?:&n=([0-9a-f]{16}))?$/.exec(hash);
  if (match === null) return null;
  const tag = fromHex(match[1], 32);
  const nonce = match[2] === undefined ? null : fromHex(match[2], 8);
  if (tag === null || (match[2] !== undefined && nonce === null)) return null;
  return { tag, nonce };
}

/** The seal code of a registration link, or null. */
export function parseRegister(hash: string): string | null {
  if (!hash.startsWith('#c=')) return null;
  const code = hash.slice(3);
  return isSealCode(code) ? code : null;
}
