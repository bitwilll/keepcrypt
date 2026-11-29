// The page's only requests, to its own origin under its own base path: the bucket proof or the latest snapshot,
// and a registration, which may go to another origin the build names (config.ts). No cookie, referrer,
// credential or cached answer goes with any of them. The fragment is never sent: a proof request holds the first
// 5 hex characters of T and nothing else, and a snapshot request holds nothing of it.
import { MAX_RECORD_BYTES } from './proof.ts';
import { MAX_SNAPSHOT_BYTES } from './snapshot.ts';

export type Fetch = (url: string, init: RequestInit) => Promise<Response>;

export type Fetched =
  | { readonly kind: 'bytes'; readonly bytes: Uint8Array }
  /** No answer at all: this device is offline, or the registry is. */
  | { readonly kind: 'offline' }
  | { readonly kind: 'status'; readonly status: number }
  /** An answer cut off, or longer than it can be. */
  | { readonly kind: 'broken' };

const OPTIONS: RequestInit = {
  mode: 'same-origin',
  credentials: 'omit',
  cache: 'no-store',
  redirect: 'error',
  referrerPolicy: 'no-referrer',
};

async function readBounded(response: Response, most: number): Promise<Uint8Array | null> {
  if (response.body === null) return null;
  const reader = response.body.getReader();
  const parts: Uint8Array[] = [];
  let length = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.length;
    if (length > most) {
      await reader.cancel();
      return null;
    }
    parts.push(value);
  }
  const out = new Uint8Array(length);
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

async function getBytes(fetcher: Fetch, url: string, most: number): Promise<Fetched> {
  let response: Response;
  try {
    response = await fetcher(url, OPTIONS);
  } catch {
    return { kind: 'offline' };
  }
  if (response.status !== 200) return { kind: 'status', status: response.status };
  try {
    const bytes = await readBounded(response, most);
    return bytes === null ? { kind: 'broken' } : { kind: 'bytes', bytes };
  } catch {
    return { kind: 'broken' };
  }
}

/** The proof of one bucket, by its 5 lowercase hex characters. */
export function fetchProof(fetcher: Fetch, base: string, prefix: string): Promise<Fetched> {
  if (!/^[0-9a-f]{5}$/.test(prefix)) throw new Error('not a prefix');
  return getBytes(fetcher, `${base}/v1/proof/${prefix}`, MAX_RECORD_BYTES);
}

export function fetchSnapshot(fetcher: Fetch, base: string): Promise<Fetched> {
  return getBytes(fetcher, `${base}/v1/snapshot/latest`, MAX_SNAPSHOT_BYTES);
}

export type Registered =
  | { readonly kind: 'count'; readonly count: number }
  | { readonly kind: 'offline' }
  | { readonly kind: 'status'; readonly status: number }
  | { readonly kind: 'broken' };

/** Where a registration goes: under the page's own base, or at the other origin the build names. */
export function registerUrl(base: string, register: string): string {
  return `${register === '' ? base : register}/v1/register`;
}

/** Posts a registration; the answer must be exactly `{"count": 1 to 65535}`. */
export async function postRegistration(
  fetcher: Fetch,
  url: string,
  code: string,
  day: number,
  nonce: string,
): Promise<Registered> {
  let response: Response;
  try {
    response = await fetcher(url, {
      ...OPTIONS,
      mode: url.startsWith('/') ? 'same-origin' : 'cors',
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code, day, nonce }),
    });
  } catch {
    return { kind: 'offline' };
  }
  if (response.status !== 200) return { kind: 'status', status: response.status };
  try {
    const bytes = await readBounded(response, 256);
    if (bytes === null) return { kind: 'broken' };
    const answer: unknown = JSON.parse(new TextDecoder().decode(bytes));
    if (typeof answer !== 'object' || answer === null || Object.keys(answer).join() !== 'count') return { kind: 'broken' };
    const count = (answer as { count: unknown }).count;
    if (typeof count !== 'number' || !Number.isInteger(count) || count < 1 || count > 65_535) return { kind: 'broken' };
    return { kind: 'count', count };
  } catch {
    return { kind: 'broken' };
  }
}
