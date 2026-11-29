// A QR Code Model 2 encoder (ISO/IEC 18004): byte and alphanumeric modes, versions 1 to 40, error correction
// L and M, every mask scored. Its structure follows Project Nayuki's QR Code generator (MIT License), the
// encoder the devices use; test/qr.test.mjs compares the two module by module and decodes what this one draws.

export type Ecc = 'L' | 'M';

const ALPHANUMERIC = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:';

/** Per version, from 1: error correction codewords per block, and the number of blocks. */
const ECC_PER_BLOCK: Record<Ecc, readonly number[]> = {
  L: [
    7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30,
    30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
  ],
  M: [
    10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
  ],
};
const BLOCKS: Record<Ecc, readonly number[]> = {
  L: [
    1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20,
    21, 22, 24, 25,
  ],
  M: [
    1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37,
    38, 40, 43, 45, 47, 49,
  ],
};
const FORMAT_BITS: Record<Ecc, number> = { L: 1, M: 0 };

export interface Qr {
  readonly version: number;
  readonly ecc: Ecc;
  readonly mask: number;
  readonly size: number;
  /** size x size modules, row by row; 1 is dark. */
  readonly modules: Uint8Array;
}

function alignmentPositions(version: number): number[] {
  if (version === 1) return [];
  const count = Math.floor(version / 7) + 2;
  const step = version === 32 ? 26 : Math.floor((version * 4 + count * 2 + 1) / (count * 2 - 2)) * 2;
  const out = [6];
  for (let i = count - 2; i >= 0; i--) out.push(version * 4 + 17 - 7 - i * step);
  return out;
}

/** The codewords a version holds, data and error correction together. */
function rawCodewords(version: number): number {
  let bits = (16 * version + 128) * version + 64;
  if (version >= 2) {
    const count = Math.floor(version / 7) + 2;
    bits -= (25 * count - 10) * count - 55;
    if (version >= 7) bits -= 36;
  }
  return bits >> 3;
}

function dataCodewords(version: number, ecc: Ecc): number {
  return rawCodewords(version) - ECC_PER_BLOCK[ecc][version - 1] * BLOCKS[ecc][version - 1];
}

class Bits {
  readonly bits: number[] = [];
  push(value: number, length: number): void {
    for (let i = length - 1; i >= 0; i--) this.bits.push((value >>> i) & 1);
  }
}

/** The bits of one segment at a version: alphanumeric mode when every character allows it, else bytes. */
function segmentBits(text: string, version: number): Bits {
  const out = new Bits();
  const size = version < 10 ? 0 : version < 27 ? 1 : 2;
  if ([...text].every((c) => ALPHANUMERIC.includes(c))) {
    out.push(2, 4);
    out.push(text.length, [9, 11, 13][size]);
    for (let i = 0; i + 1 < text.length; i += 2) {
      out.push(ALPHANUMERIC.indexOf(text[i]) * 45 + ALPHANUMERIC.indexOf(text[i + 1]), 11);
    }
    if (text.length % 2 === 1) out.push(ALPHANUMERIC.indexOf(text[text.length - 1]), 6);
  } else {
    const bytes = new TextEncoder().encode(text);
    out.push(4, 4);
    out.push(bytes.length, [8, 16, 16][size]);
    for (const byte of bytes) out.push(byte, 8);
  }
  return out;
}

/** The count of characters (or bytes) fits its field: only byte mode below version 10 can overflow it first. */
function countFits(text: string, version: number): boolean {
  return version >= 10 || new TextEncoder().encode(text).length < 512;
}

function multiply(x: number, y: number): number {
  let z = 0;
  for (let i = 7; i >= 0; i--) {
    z = (z << 1) ^ ((z >>> 7) * 0x11d);
    z ^= ((y >>> i) & 1) * x;
  }
  return z;
}

function divisor(degree: number): number[] {
  const out = new Array<number>(degree).fill(0);
  out[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i++) {
    for (let j = 0; j < degree; j++) {
      out[j] = multiply(out[j], root);
      if (j + 1 < degree) out[j] ^= out[j + 1];
    }
    root = multiply(root, 2);
  }
  return out;
}

function remainder(data: Uint8Array, by: readonly number[]): number[] {
  const out = by.map(() => 0);
  for (const byte of data) {
    const factor = byte ^ (out.shift() as number);
    out.push(0);
    for (let i = 0; i < by.length; i++) out[i] ^= multiply(by[i], factor);
  }
  return out;
}

function interleave(data: Uint8Array, version: number, ecc: Ecc): Uint8Array {
  const blocks = BLOCKS[ecc][version - 1];
  const eccLength = ECC_PER_BLOCK[ecc][version - 1];
  const raw = rawCodewords(version);
  const shortBlocks = blocks - (raw % blocks);
  const shortLength = Math.floor(raw / blocks) - eccLength;
  const by = divisor(eccLength);
  const dataBlocks: Uint8Array[] = [];
  const eccBlocks: number[][] = [];
  let at = 0;
  for (let i = 0; i < blocks; i++) {
    const block = data.subarray(at, at + shortLength + (i < shortBlocks ? 0 : 1));
    at += block.length;
    dataBlocks.push(block);
    eccBlocks.push(remainder(block, by));
  }
  const out: number[] = [];
  for (let i = 0; i <= shortLength; i++) for (const block of dataBlocks) if (i < block.length) out.push(block[i]);
  for (let i = 0; i < eccLength; i++) for (const block of eccBlocks) out.push(block[i]);
  return Uint8Array.from(out);
}

class Grid {
  readonly size: number;
  readonly modules: Uint8Array;
  readonly fixed: Uint8Array;
  constructor(size: number) {
    this.size = size;
    this.modules = new Uint8Array(size * size);
    this.fixed = new Uint8Array(size * size);
  }
  get(x: number, y: number): number {
    return this.modules[y * this.size + x];
  }
  /** Sets a function module, ignoring one outside the grid. */
  fix(x: number, y: number, dark: boolean): void {
    if (x < 0 || y < 0 || x >= this.size || y >= this.size) return;
    this.modules[y * this.size + x] = dark ? 1 : 0;
    this.fixed[y * this.size + x] = 1;
  }
}

function drawFormat(grid: Grid, ecc: Ecc, mask: number): void {
  const data = (FORMAT_BITS[ecc] << 3) | mask;
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
  const bits = ((data << 10) | rem) ^ 0x5412;
  const bit = (i: number) => ((bits >>> i) & 1) === 1;
  const size = grid.size;
  for (let i = 0; i < 6; i++) grid.fix(8, i, bit(i));
  grid.fix(8, 7, bit(6));
  grid.fix(8, 8, bit(7));
  grid.fix(7, 8, bit(8));
  for (let i = 9; i < 15; i++) grid.fix(14 - i, 8, bit(i));
  for (let i = 0; i < 8; i++) grid.fix(size - 1 - i, 8, bit(i));
  for (let i = 8; i < 15; i++) grid.fix(8, size - 15 + i, bit(i));
  grid.fix(8, size - 8, true);
}

function drawFunctionModules(grid: Grid, version: number): void {
  const size = grid.size;
  for (let i = 0; i < size; i++) {
    grid.fix(6, i, i % 2 === 0);
    grid.fix(i, 6, i % 2 === 0);
  }
  for (const [cx, cy] of [
    [3, 3],
    [size - 4, 3],
    [3, size - 4],
  ]) {
    for (let dy = -4; dy <= 4; dy++) {
      for (let dx = -4; dx <= 4; dx++) {
        const distance = Math.max(Math.abs(dx), Math.abs(dy));
        grid.fix(cx + dx, cy + dy, distance !== 2 && distance !== 4);
      }
    }
  }
  const positions = alignmentPositions(version);
  const last = positions.length - 1;
  positions.forEach((cx, i) => {
    positions.forEach((cy, j) => {
      if ((i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0)) return;
      for (let dy = -2; dy <= 2; dy++) {
        for (let dx = -2; dx <= 2; dx++) grid.fix(cx + dx, cy + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
      }
    });
  });
  drawFormat(grid, 'L', 0);
  if (version >= 7) {
    let rem = version;
    for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
    const bits = (version << 12) | rem;
    for (let i = 0; i < 18; i++) {
      const dark = ((bits >>> i) & 1) === 1;
      const a = size - 11 + (i % 3);
      const b = Math.floor(i / 3);
      grid.fix(a, b, dark);
      grid.fix(b, a, dark);
    }
  }
}

function drawCodewords(grid: Grid, codewords: Uint8Array): void {
  const size = grid.size;
  let i = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vertical = 0; vertical < size; vertical++) {
      for (let j = 0; j < 2; j++) {
        const x = right - j;
        const upward = ((right + 1) & 2) === 0;
        const y = upward ? size - 1 - vertical : vertical;
        if (grid.fixed[y * size + x] === 0 && i < codewords.length * 8) {
          grid.modules[y * size + x] = (codewords[i >> 3] >>> (7 - (i & 7))) & 1;
          i++;
        }
      }
    }
  }
}

const MASKS: readonly ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0,
  (_x, y) => y % 2 === 0,
  (x, _y) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

function applyMask(grid: Grid, mask: number): void {
  for (let y = 0; y < grid.size; y++) {
    for (let x = 0; x < grid.size; x++) {
      const at = y * grid.size + x;
      if (grid.fixed[at] === 0 && MASKS[mask](x, y)) grid.modules[at] ^= 1;
    }
  }
}

/** The penalty of one line of modules: runs of 5 or more, and finder-like patterns. */
function linePenalty(size: number, at: (i: number) => number): number {
  let score = 0;
  let colour = 0;
  let run = 0;
  const history = [0, 0, 0, 0, 0, 0, 0];
  const add = (length: number) => {
    history.pop();
    history.unshift(history[0] === 0 ? length + size : length);
  };
  const patterns = () => {
    const n = history[1];
    const core = n > 0 && history[2] === n && history[3] === n * 3 && history[4] === n && history[5] === n;
    return (
      (core && history[0] >= n * 4 && history[6] >= n ? 1 : 0) + (core && history[6] >= n * 4 && history[0] >= n ? 1 : 0)
    );
  };
  for (let i = 0; i < size; i++) {
    if (at(i) === colour) {
      run++;
      if (run === 5) score += 3;
      else if (run > 5) score++;
    } else {
      add(run);
      if (colour === 0) score += patterns() * 40;
      colour = at(i);
      run = 1;
    }
  }
  if (colour === 1) {
    add(run);
    run = 0;
  }
  add(run + size);
  return score + patterns() * 40;
}

function penalty(grid: Grid): number {
  const size = grid.size;
  let score = 0;
  for (let y = 0; y < size; y++) score += linePenalty(size, (x) => grid.get(x, y));
  for (let x = 0; x < size; x++) score += linePenalty(size, (y) => grid.get(x, y));
  for (let y = 0; y < size - 1; y++) {
    for (let x = 0; x < size - 1; x++) {
      const c = grid.get(x, y);
      if (c === grid.get(x + 1, y) && c === grid.get(x, y + 1) && c === grid.get(x + 1, y + 1)) score += 3;
    }
  }
  let dark = 0;
  for (const module of grid.modules) dark += module;
  const total = size * size;
  return score + (Math.ceil(Math.abs(dark * 20 - total * 10) / total) - 1) * 10;
}

/** The text at one version and error correction level, or null when it does not fit. */
export function encodeQrAt(text: string, version: number, ecc: Ecc): Qr | null {
  const capacity = dataCodewords(version, ecc) * 8;
  const segment = segmentBits(text, version);
  if (segment.bits.length > capacity || !countFits(text, version)) return null;
  segment.push(0, Math.min(4, capacity - segment.bits.length));
  segment.push(0, (8 - (segment.bits.length % 8)) % 8);
  for (let pad = 0xec; segment.bits.length < capacity; pad ^= 0xec ^ 0x11) segment.push(pad, 8);
  const data = new Uint8Array(capacity / 8);
  segment.bits.forEach((bit, i) => {
    data[i >> 3] |= bit << (7 - (i & 7));
  });
  const grid = new Grid(version * 4 + 17);
  drawFunctionModules(grid, version);
  drawCodewords(grid, interleave(data, version, ecc));
  let best = 0;
  let lowest = Infinity;
  for (let mask = 0; mask < 8; mask++) {
    applyMask(grid, mask);
    drawFormat(grid, ecc, mask);
    const score = penalty(grid);
    if (score < lowest) {
      best = mask;
      lowest = score;
    }
    applyMask(grid, mask);
  }
  applyMask(grid, best);
  drawFormat(grid, ecc, best);
  return { version, ecc, mask: best, size: grid.size, modules: grid.modules };
}

/** The smallest code that holds the text at level L, raised to M when that version holds it too; null past 40-L. */
export function encodeQr(text: string): Qr | null {
  for (let version = 1; version <= 40; version++) {
    if (segmentBits(text, version).bits.length > dataCodewords(version, 'L') * 8) continue;
    const low = encodeQrAt(text, version, 'L');
    if (low !== null) return encodeQrAt(text, version, 'M') ?? low;
  }
  return null;
}

/** The dark modules as an SVG path, one unit a module, offset by the 4-module quiet zone. */
export function qrPath(qr: Qr): string {
  let path = '';
  for (let y = 0; y < qr.size; y++) {
    for (let x = 0; x < qr.size; ) {
      const start = x;
      while (x < qr.size && qr.modules[y * qr.size + x] === 1) x++;
      if (x > start) path += `M${start + 4} ${y + 4}h${x - start}v1H${start + 4}z`;
      else x++;
    }
  }
  return path;
}
