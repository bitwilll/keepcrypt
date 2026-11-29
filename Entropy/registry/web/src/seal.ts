// The seal's public values (docs/seal-watchonly-braille.md "Seal derivation spec", "The seal image").
import { ascii, concat } from './bytes.ts';
import { sha256 } from './crypto.ts';

export const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
export const PALETTE: readonly string[] = [
  '#000000',
  '#E69F00',
  '#56B4E9',
  '#009E73',
  '#F0E442',
  '#0072B2',
  '#D55E00',
  '#CC79A7',
];

/** The first 40 bits as 8 Crockford base32 characters. */
export function first40(bytes: Uint8Array): string {
  let value = 0n;
  for (let i = 0; i < 5; i++) value = (value << 8n) | BigInt(bytes[i]);
  let out = '';
  for (let shift = 35n; shift >= 0n; shift -= 5n) out += CROCKFORD[Number((value >> shift) & 31n)];
  return out;
}

/** A seal code in its one canonical form: 26 uppercase Crockford characters, no dashes. */
export function isSealCode(text: string): boolean {
  return /^[0-9A-HJKMNP-TV-Z]{26}$/.test(text);
}

export function tagOfCode(code: string): Promise<Uint8Array> {
  return sha256(ascii(`KCE/v1/seal-tag${code}`));
}

export function sealId(tag: Uint8Array): string {
  return first40(tag);
}

/** The go-ahead code of a tag and a check's 8-byte nonce, as XXXX-XXXX. */
export async function goAheadCode(tag: Uint8Array, nonce: Uint8Array): Promise<string> {
  const code = first40(await sha256(concat(ascii('KCE/v1/go'), tag, nonce)));
  return `${code.slice(0, 4)}-${code.slice(4)}`;
}

/** The 8 rows of the seal image: 4 columns from T[1..5], bits most significant first, mirrored. */
export function sealGrid(tag: Uint8Array): boolean[][] {
  const rows: boolean[][] = [];
  for (let row = 0; row < 8; row++) {
    const byte = tag[1 + (row >> 1)];
    const nibble = row % 2 === 0 ? byte >> 4 : byte & 15;
    const left = [8, 4, 2, 1].map((bit) => (nibble & bit) !== 0);
    rows.push([...left, ...left.slice().reverse()]);
  }
  return rows;
}

export function sealColour(tag: Uint8Array): string {
  return PALETTE[tag[0] % 8];
}

/** UEB grade 1 cells of a-z, from U+2800, by raised dots. */
const LETTER_DOTS: readonly string[] =
  '1 12 14 145 15 124 1245 125 24 245 13 123 134 1345 135 1234 12345 1235 234 2345 136 1236 2456 1346 13456 1356'.split(
    ' ',
  );

function cell(dots: string): string {
  let bits = 0;
  for (const dot of dots) bits |= 1 << (Number(dot) - 1);
  return String.fromCharCode(0x2800 + bits);
}

const NUMBER_SIGN = cell('3456');
const GRADE_1 = cell('56');

/** A Seal ID in braille: a number sign opens each run of digits; a letter a-j after a digit takes the grade 1 sign. */
export function sealIdBraille(id: string): string {
  let out = '';
  let inDigits = false;
  for (const c of id.toLowerCase()) {
    const digit = '0123456789'.indexOf(c);
    if (digit >= 0) {
      if (!inDigits) out += NUMBER_SIGN;
      out += cell(LETTER_DOTS[(digit + 9) % 10]);
      inDigits = true;
    } else {
      const letter = c.charCodeAt(0) - 0x61;
      if (letter < 0 || letter > 25) throw new Error('not a Seal ID');
      if (inDigits && letter < 10) out += GRADE_1;
      out += cell(LETTER_DOTS[letter]);
      inDigits = false;
    }
  }
  return out;
}
