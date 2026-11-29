// The registration's proof of work (registry/README.md): SHA-256("KCE/v1/register-pow" || day || the code's 26
// ASCII bytes || the nonce's 8 bytes) has at least 20 leading zero bits. The nonce counts up from
// the clock (startNonce), so two people who register one seal on one day do not find one nonce: the registry
// counts a digest once, as a retry, and the second person's registration is the alarm.
import { ascii, concat, toHex, viewOf } from './bytes.ts';
import { sha256 } from './crypto.ts';

export const POW_BITS = 20;
const BATCH = 512;

function powInput(day: number, code: string): Uint8Array {
  const head = concat(ascii('KCE/v1/register-pow'), new Uint8Array(4), ascii(code), new Uint8Array(8));
  viewOf(head).setUint32(19, day);
  return head;
}

/** Whether a digest has at least 20 leading zero bits. */
export function powHolds(digest: Uint8Array): boolean {
  return (viewOf(digest).getUint32(0) >>> (32 - POW_BITS)) === 0;
}

/** Whether `nonce` (16 hex characters) is a proof of work for this day and code. */
export async function checkPow(day: number, code: string, nonce: string): Promise<boolean> {
  if (!/^[0-9a-f]{16}$/.test(nonce)) return false;
  const input = powInput(day, code);
  viewOf(input).setBigUint64(input.length - 8, BigInt(`0x${nonce}`));
  return powHolds(await sha256(input));
}

/** Where a search starts: the clock's milliseconds, 2^22 nonces apart. It need not be secret, only differ. */
export function startNonce(now: number): bigint {
  return BigInt(Math.trunc(now)) << 22n;
}

/** The lowest nonce from `start` that is a proof of work, as 16 hex characters. `tell` gets the number of tries so far. */
export async function searchPow(day: number, code: string, start: bigint, tell: (tries: number) => void): Promise<string> {
  const inputs: Uint8Array[] = [];
  for (let i = 0; i < BATCH; i++) inputs.push(powInput(day, code));
  const at = inputs[0].length - 8;
  for (let first = 0; ; first += BATCH) {
    const digests = await Promise.all(
      inputs.map((input, i) => {
        viewOf(input).setBigUint64(at, start + BigInt(first + i));
        return sha256(input);
      }),
    );
    const found = digests.findIndex(powHolds);
    if (found >= 0) return toHex(inputs[found].subarray(at));
    tell(first + BATCH);
  }
}
