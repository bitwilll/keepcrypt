// The QR encoder: module by module against the devices' encoder, and through a decoder of its own.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { encodeQr, encodeQrAt, qrPath } from '../src/qr.ts';
import { kcr, named } from './helper.mjs';

const ALPHANUMERIC = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:';

test('320 codes, every version at L and M in both modes, equal the Pi app’s encoder', () => {
  const { codes } = JSON.parse(readFileSync(new URL('./qr-codes.json', import.meta.url), 'utf8'));
  assert.equal(codes.length, 320);
  for (const [version, ecc, mode, length, wanted] of codes) {
    let text = '';
    for (let i = 0; i < length; i++) {
      const k = i * i * 7 + i * 13 + version;
      if (mode === 'A') text += i === 0 ? 'A' : ALPHANUMERIC[k % 45];
      else text += String.fromCharCode(97 + (k % 26));
    }
    const qr = encodeQrAt(text, version, ecc);
    const got = createHash('sha256').update([...qr.modules].join('')).digest('hex');
    assert.equal(got, wanted, `${version} ${ecc} ${mode} ${length}`);
    // One character more than the capacity, the first length of each pair, does not fit.
    if (codes.find((c) => c[0] === version && c[1] === ecc && c[2] === mode)[3] === length) {
      assert.equal(encodeQrAt(text + text[0], version, ecc), null);
    }
  }
});

// A decoder: format and version information, unmasking, the zigzag, de-interleaving, every block's
// Reed-Solomon syndromes, and the segment.
function decode(qr) {
  const { size, modules } = qr;
  const at = (x, y) => modules[y * size + x];
  const version = (size - 17) / 4;
  let format = 0;
  const places = [[8, 0], [8, 1], [8, 2], [8, 3], [8, 4], [8, 5], [8, 7], [8, 8], [7, 8], [5, 8], [4, 8], [3, 8], [2, 8], [1, 8], [0, 8]];
  places.forEach(([x, y], i) => (format |= at(x, y) << i));
  let second = 0;
  for (let i = 0; i < 8; i++) second |= at(size - 1 - i, 8) << i;
  for (let i = 8; i < 15; i++) second |= at(8, size - 15 + i) << i;
  assert.equal(second, format);
  assert.equal(at(8, size - 8), 1);
  format ^= 0x5412;
  let rem = format;
  for (let bit = 14; bit >= 10; bit--) if ((rem >> bit) & 1) rem ^= 0x537 << (bit - 10);
  assert.equal(rem, 0, 'format BCH');
  const ecc = { 1: 'L', 0: 'M' }[format >> 13];
  const mask = (format >> 10) & 7;

  const fixed = new Uint8Array(size * size);
  const fix = (x0, y0, w, h) => {
    for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) fixed[y * size + x] = 1;
  };
  fix(0, 0, 9, 9);
  fix(size - 8, 0, 8, 9);
  fix(0, size - 8, 9, 8);
  fix(6, 0, 1, size);
  fix(0, 6, size, 1);
  for (let i = 8; i < size - 8; i++) {
    assert.equal(at(6, i), i % 2 === 0 ? 1 : 0);
    assert.equal(at(i, 6), i % 2 === 0 ? 1 : 0);
  }
  if (version > 1) {
    // ISO/IEC 18004 Annex E, the last position and the step; version 32 is the exception.
    const count = Math.floor(version / 7) + 2;
    const step = version === 32 ? 26 : Math.ceil((size - 13) / (2 * count - 2)) * 2;
    const positions = [6];
    for (let i = count - 2; i >= 0; i--) positions.push(size - 7 - i * step);
    for (const x of positions) {
      for (const y of positions) {
        if ((x === 6 && y === 6) || (x === 6 && y === size - 7) || (x === size - 7 && y === 6)) continue;
        fix(x - 2, y - 2, 5, 5);
        assert.equal(at(x, y), 1);
        assert.equal(at(x + 1, y), 0);
        assert.equal(at(x + 2, y + 2), 1);
      }
    }
  }
  if (version >= 7) {
    fix(size - 11, 0, 3, 6);
    fix(0, size - 11, 6, 3);
    let info = 0;
    for (let i = 0; i < 18; i++) {
      assert.equal(at(size - 11 + (i % 3), Math.floor(i / 3)), at(Math.floor(i / 3), size - 11 + (i % 3)));
      info |= at(size - 11 + (i % 3), Math.floor(i / 3)) << i;
    }
    assert.equal(info >> 12, version);
    let check = info;
    for (let bit = 17; bit >= 12; bit--) if ((check >> bit) & 1) check ^= 0x1f25 << (bit - 12);
    assert.equal(check, 0, 'version BCH');
  }
  const masked = [
    (r, c) => (r + c) % 2,
    (r) => r % 2,
    (_, c) => c % 3,
    (r, c) => (r + c) % 3,
    (r, c) => ((r >> 1) + Math.trunc(c / 3)) % 2,
    (r, c) => ((r * c) % 2) + ((r * c) % 3),
    (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2,
    (r, c) => (((r * c) % 3) + ((r + c) % 2)) % 2,
  ][mask];
  const bits = [];
  let up = true;
  for (let right = size - 1; right > 0; right -= 2) {
    if (right === 6) right--;
    for (let i = 0; i < size; i++) {
      const y = up ? size - 1 - i : i;
      for (const x of [right, right - 1]) if (!fixed[y * size + x]) bits.push(at(x, y) ^ (masked(y, x) === 0 ? 1 : 0));
    }
    up = !up;
  }
  const codewords = [];
  for (let i = 0; i + 8 <= bits.length; i += 8) codewords.push(bits.slice(i, i + 8).reduce((a, b) => (a << 1) | b));
  const { blocks, eccLength } = LAYOUT[ecc](version);
  const short = blocks - (codewords.length % blocks);
  const dataLength = Math.floor(codewords.length / blocks) - eccLength;
  const each = Array.from({ length: blocks }, () => []);
  let k = 0;
  for (let i = 0; i <= dataLength; i++) for (let b = 0; b < blocks; b++) if (i < dataLength || b >= short) each[b].push(codewords[k++]);
  const data = each.flat();
  for (let i = 0; i < eccLength; i++) for (let b = 0; b < blocks; b++) each[b].push(codewords[k++]);
  for (const block of each) {
    for (let power = 0; power < eccLength; power++) {
      assert.equal(block.reduce((sum, c) => times(sum, EXP[power]) ^ c, 0), 0, 'syndrome');
    }
  }
  let p = 0;
  const take = (n) => {
    let value = 0;
    for (let i = 0; i < n; i++, p++) value = value * 2 + ((data[p >> 3] >> (7 - (p & 7))) & 1);
    return value;
  };
  const mode = take(4);
  const group = version < 10 ? 0 : version < 27 ? 1 : 2;
  if (mode === 2) {
    const length = take([9, 11, 13][group]);
    let text = '';
    for (let i = 0; i + 1 < length; i += 2) {
      const pair = take(11);
      text += ALPHANUMERIC[Math.floor(pair / 45)] + ALPHANUMERIC[pair % 45];
    }
    if (length % 2) text += ALPHANUMERIC[take(6)];
    return text;
  }
  assert.equal(mode, 4);
  const length = take([8, 16, 16][group]);
  return Buffer.from(Array.from({ length }, () => take(8))).toString('utf8');
}

const EXP = [1];
for (let i = 1; i < 255; i++) EXP.push((EXP[i - 1] << 1) ^ (EXP[i - 1] & 0x80 ? 0x11d : 0));
const times = (a, b) => (a === 0 || b === 0 ? 0 : EXP[(EXP.indexOf(a) + EXP.indexOf(b)) % 255]);
// Block counts and lengths (ISO/IEC 18004 Table 9), only of the versions decoded below.
const TABLE = {
  L: { 1: [1, 7], 2: [1, 10], 7: [2, 20], 24: [10, 30], 25: [12, 26], 40: [25, 30] },
  M: { 1: [1, 10], 2: [1, 16], 7: [4, 18], 24: [20, 28], 25: [21, 28], 40: [49, 28] },
};
const LAYOUT = Object.fromEntries(
  ['L', 'M'].map((ecc) => [ecc, (v) => ({ blocks: TABLE[ecc][v][0], eccLength: TABLE[ecc][v][1] })]),
);

test('the decoder reads back what the encoder draws', () => {
  for (const version of [1, 2, 7, 24, 25, 40]) {
    for (const ecc of ['L', 'M']) {
      for (const text of ['HELLO WORLD', 'UR:A-1', 'kc é']) {
        assert.equal(decode(encodeQrAt(text, version, ecc)), text);
      }
    }
  }
});

test('the go-ahead QRs: alphanumeric, and decoded to their UR', () => {
  for (const name of ['clear-empty-bucket', 'collision-dice-50', 'ur-75-entries']) {
    const text = named(kcr.proofs, name).ur.toUpperCase();
    const qr = encodeQr(text);
    assert.ok(qr !== null);
    if (TABLE[qr.ecc][qr.version] !== undefined) assert.equal(decode(qr), text, name);
    const low = encodeQrAt(text, 40, 'L');
    assert.equal(decode(low), text, name);
  }
  assert.equal(encodeQr('A'.repeat(4296)).version, 40);
  assert.equal(encodeQr('A'.repeat(4297)), null);
  assert.equal(encodeQr('a'.repeat(2953)).version, 40);
  assert.equal(encodeQr('a'.repeat(2954)), null);
});

test('the smallest version, and M where it still fits', () => {
  assert.deepEqual([encodeQr('A'.repeat(20)).version, encodeQr('A'.repeat(20)).ecc], [1, 'M']);
  assert.deepEqual([encodeQr('A'.repeat(25)).version, encodeQr('A'.repeat(25)).ecc], [1, 'L']);
  assert.equal(encodeQr('A'.repeat(26)).version, 2);
});

test('the SVG path draws every dark module once, inside the quiet zone', () => {
  const qr = encodeQr('HELLO WORLD');
  const drawn = new Uint8Array(qr.size * qr.size);
  const path = qrPath(qr);
  let rest = path;
  for (const [piece, x, y, width, back] of path.matchAll(/M(\d+) (\d+)h(\d+)v1H(\d+)z/g)) {
    assert.equal(back, x);
    for (let i = 0; i < Number(width); i++) drawn[(Number(y) - 4) * qr.size + Number(x) - 4 + i]++;
    rest = rest.replace(piece, '');
  }
  assert.equal(rest, '');
  assert.deepEqual(drawn, qr.modules);
});
