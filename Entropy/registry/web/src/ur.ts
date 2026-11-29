// The go-ahead QR's text: a single-part `ur:keepcrypt-proof/...` whose CBOR is one byte string (core/src/ur.rs;
// BCR-2020-005, BCR-2020-012).
import { concat } from './bytes.ts';

/** The most characters of a UR: the largest QR alphanumeric capacity (version 40-L). */
export const UR_MAX_CHARS = 4296;

/** The 256 Bytewords, byte 0x00 first (BCR-2020-012, (c) 2020 Blockchain Commons, BSD-2-Clause-Patent). */
const BYTEWORDS: readonly string[] = [
  'able acid also apex aqua arch atom aunt away axis back bald barn belt beta bias',
  'blue body brag brew bulb buzz calm cash cats chef city claw code cola cook cost',
  'crux curl cusp cyan dark data days deli dice diet door down draw drop drum dull',
  'duty each easy echo edge epic even exam exit eyes fact fair fern figs film fish',
  'fizz flap flew flux foxy free frog fuel fund gala game gear gems gift girl glow',
  'good gray grim guru gush gyro half hang hard hawk heat help high hill holy hope',
  'horn huts iced idea idle inch inky into iris iron item jade jazz join jolt jowl',
  'judo jugs jump junk jury keep keno kept keys kick kiln king kite kiwi knob lamb',
  'lava lazy leaf legs liar limp lion list logo loud love luau luck lung main many',
  'math maze memo menu meow mild mint miss monk nail navy need news next noon note',
  'numb obey oboe omit onyx open oval owls paid part peck play plus poem pool pose',
  'puff puma purr quad quiz race ramp real redo rich road rock roof ruby ruin runs',
  'rust safe saga scar sets silk skew slot soap solo song stub surf swan taco task',
  'taxi tent tied time tiny toil tomb toys trip tuna twin ugly undo unit urge user',
  'vast very veto vial vibe view visa void vows wall wand warm wasp wave waxy webs',
  'what when whiz wolf work yank yawn yell yoga yurt zaps zero zest zinc zone zoom',
].flatMap((line) => line.split(' '));

/** CRC-32/ISO-HDLC, bit by bit: a UR is at most a few thousand bytes. */
export function crc32(data: Uint8Array): number {
  let c = 0xffffffff;
  for (const byte of data) {
    c ^= byte;
    for (let bit = 0; bit < 8; bit++) c = (c & 1) === 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
  }
  return (c ^ 0xffffffff) >>> 0;
}

/** A CBOR byte string, its head in the shortest form. */
export function cborBytes(data: Uint8Array): Uint8Array {
  const n = data.length;
  let head: Uint8Array;
  if (n < 24) head = Uint8Array.of(0x40 | n);
  else if (n < 0x100) head = Uint8Array.of(0x58, n);
  else if (n < 0x10000) head = Uint8Array.of(0x59, n >> 8, n);
  else head = Uint8Array.of(0x5a, n >>> 24, n >> 16, n >> 8, n);
  return concat(head, data);
}

/** A single-part UR of one byte string, lowercase. */
export function urOfBytes(type: string, data: Uint8Array): string {
  const cbor = cborBytes(data);
  const crc = crc32(cbor);
  let out = `ur:${type}/`;
  for (const byte of concat(cbor, Uint8Array.of(crc >>> 24, crc >> 16, crc >> 8, crc))) {
    const word = BYTEWORDS[byte];
    out += word[0] + word[3];
  }
  return out;
}

/** The go-ahead QR's text for KCP1 bytes, uppercase for alphanumeric mode, or null when no QR holds it. */
export function proofQrText(kcp1: Uint8Array): string | null {
  const text = urOfBytes('keepcrypt-proof', kcp1).toUpperCase();
  return text.length > UR_MAX_CHARS ? null : text;
}
