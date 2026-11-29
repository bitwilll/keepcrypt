// SHA-256 and Ed25519 verification, by WebCrypto alone (CLAUDE.md: no home-made crypto). Where WebCrypto
// lacks either, the answer is "Cannot check": there is no other implementation to fall back to.
//
// The devices verify with ed25519-dalek's verify_strict (vectors/kcr.json, "ed25519"). Before WebCrypto's own
// check, a signature is refused here when verify_strict refuses its encoding: S not below L, R's y not below
// p, or R (or the key) of small order.
import { ascii, fromHex, toHex } from './bytes.ts';

/** Why nothing can be checked here: a short code, explained by decide.ts. */
export class Unsupported extends Error {}

function subtle(): SubtleCrypto {
  const found = globalThis.crypto?.subtle;
  if (found === undefined) throw new Unsupported('no WebCrypto');
  return found;
}

export async function sha256(data: Uint8Array): Promise<Uint8Array> {
  return new Uint8Array(await subtle().digest('SHA-256', data));
}

/** The group order L and the field prime p. */
const ORDER = (1n << 252n) + 27742317777372353535851937790883648493n;
const PRIME = (1n << 255n) - 19n;
/** The y coordinates of the 8 points of small order: 0 (order 4), 1, p - 1, and the two of order 8. */
const SMALL_ORDER_Y: readonly bigint[] = [
  0n,
  1n,
  PRIME - 1n,
  0x7a03ac9277fdc74ec6cc392cfa53202a0f67100d760b3cba4fd84d3d706a17c7n,
  0x05fc536d880238b13933c6d305acdfd5f098eff289f4c345b027b2c28f95e826n,
];

function littleEndian(bytes: Uint8Array): bigint {
  return BigInt(`0x${toHex(bytes.slice().reverse())}`);
}

/** Whether a point's 32 bytes hold a y below p that no point of small order has. */
export function pointEncodingOk(point: Uint8Array): boolean {
  const y = littleEndian(point) & ((1n << 255n) - 1n);
  return y < PRIME && !SMALL_ORDER_Y.includes(y);
}

/** Whether S, the signature's last 32 bytes, is below L. */
export function scalarOk(signature: Uint8Array): boolean {
  return littleEndian(signature.subarray(32)) < ORDER;
}

/** A public key WebCrypto took. */
export interface RegistryKey {
  readonly handle: CryptoKey;
}

async function importPublic(bytes: Uint8Array): Promise<CryptoKey> {
  try {
    return await subtle().importKey('raw', bytes, { name: 'Ed25519' }, false, ['verify']);
  } catch (e) {
    if (e instanceof Unsupported) throw e;
    throw new Unsupported('no Ed25519');
  }
}

async function verifyWith(handle: CryptoKey, message: Uint8Array, signature: Uint8Array): Promise<boolean> {
  if (signature.length !== 64 || !scalarOk(signature) || !pointEncodingOk(signature.subarray(0, 32))) return false;
  try {
    return (await subtle().verify({ name: 'Ed25519' }, handle, signature, message)) === true;
  } catch {
    throw new Unsupported('no Ed25519');
  }
}

/** The known answers checked before any signature counts (RFC 8032, TEST 2, and SHA-256 of "abc"). */
export async function selfTest(): Promise<void> {
  const abc = await sha256(ascii('abc'));
  if (toHex(abc) !== 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad') {
    throw new Unsupported('known answer');
  }
  const key = fromHex('3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c', 32) as Uint8Array;
  const signature = fromHex(
    '92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da' +
      '085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00',
    64,
  ) as Uint8Array;
  const handle = await importPublic(key);
  const good = await verifyWith(handle, Uint8Array.of(0x72), signature);
  const bad = await verifyWith(handle, Uint8Array.of(0x73), signature);
  if (!good || bad) throw new Unsupported('known answer');
}

/** Imports the pinned key after the known answers. Throws `Unsupported`; never a key that was not checked. */
export async function importRegistryKey(bytes: Uint8Array): Promise<RegistryKey> {
  if (bytes.length !== 32 || !pointEncodingOk(bytes)) throw new Unsupported('bad key');
  await selfTest();
  return { handle: await importPublic(bytes) };
}

export function verifySignature(key: RegistryKey, message: Uint8Array, signature: Uint8Array): Promise<boolean> {
  return verifyWith(key.handle, message, signature);
}
