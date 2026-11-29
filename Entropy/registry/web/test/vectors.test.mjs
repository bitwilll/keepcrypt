// The repository's vectors: every kcr.json snapshot and proof, Merkle, Ed25519 and UR values, and seal.json.
import assert from 'node:assert/strict';
import { createPublicKey, verify } from 'node:crypto';
import test from 'node:test';
import { concat, toHex } from '../src/bytes.ts';
import { importRegistryKey, pointEncodingOk, scalarOk, Unsupported, verifySignature } from '../src/crypto.ts';
import { dateFromNumber, dateToNumber, freshness } from '../src/date.ts';
import { bucketAt, chunkRoots, CHUNKS, leaf, node, pathOf, rootOfChunks, rootOfPath } from '../src/merkle.ts';
import { buildKcp1, verifyProof } from '../src/proof.ts';
import {
  goAheadCode,
  isSealCode,
  PALETTE,
  sealColour,
  sealGrid,
  sealId,
  sealIdBraille,
  tagOfCode,
} from '../src/seal.ts';
import { BadData, findCount, lookupSnapshot, SIGNED_BYTES, verifySnapshot } from '../src/snapshot.ts';
import { crc32, proofQrText, urOfBytes } from '../src/ur.ts';
import { hex, kcr, makeBody, makeSnapshot, named, quickRooter, sealVectors, testKey, vectors } from './helper.mjs';

const today = dateFromNumber(kcr.today);
const key = await testKey();

const errorOf = async (work) => {
  try {
    await work();
    return null;
  } catch (e) {
    if (e instanceof BadData) return e.code;
    throw e;
  }
};

test('every kcr.json snapshot gives its exact result', async () => {
  let checked = 0;
  for (const { name, kcr_hex, expect } of kcr.snapshots) {
    if (!expect.ok) {
      assert.equal(await errorOf(() => verifySnapshot(hex(kcr_hex), key, quickRooter)), expect.error, name);
    } else {
      const snapshot = await verifySnapshot(hex(kcr_hex), key, quickRooter);
      assert.equal(snapshot.header.number, BigInt(expect.number), name);
      assert.equal(dateToNumber(snapshot.header.date), expect.date, name);
      assert.equal(snapshot.header.count, expect.count, name);
      assert.equal(toHex(snapshot.header.root), expect.root_hex, name);
      assert.equal(freshness(snapshot.header.date, today), expect.freshness, name);
      for (const { seed, count } of expect.lookups) {
        const tag = hex(named(kcr.seeds, seed).seal_tag_hex);
        assert.equal(lookupSnapshot(snapshot, tag), count, `${name} ${seed}`);
      }
    }
    checked++;
  }
  assert.equal(checked, 41);
});

test('every kcr.json proof gives its exact result, and its UR is the one this page draws', async () => {
  let checked = 0;
  let urs = 0;
  for (const { name, kcp1_hex, ur, expect } of kcr.proofs) {
    if (kcp1_hex === undefined) continue; // the ur-* cases test a decoder; the page has none (below)
    const kcp1 = hex(kcp1_hex);
    if (!expect.ok) {
      assert.equal(await errorOf(() => verifyProof(kcp1, key)), expect.error, name);
    } else {
      const proof = await verifyProof(kcp1, key);
      assert.equal(proof.header.number, BigInt(expect.number), name);
      assert.equal(proof.bucket, expect.bucket, name);
      assert.equal(proof.entries.length / 18, expect.k, name);
      assert.equal(freshness(proof.header.date, today), expect.freshness, name);
      for (const { seed, result, count } of expect.lookups) {
        const tag = hex(named(kcr.seeds, seed).seal_tag_hex);
        const inBucket = bucketAt(tag, 0) === proof.bucket;
        assert.equal(!inBucket, result === 'wrong_bucket', `${name} ${seed}`);
        if (inBucket) assert.equal(findCount(proof.entries, tag), count, `${name} ${seed}`);
      }
      if (ur !== undefined) {
        assert.equal(urOfBytes('keepcrypt-proof', kcp1), ur, name);
        assert.equal(proofQrText(kcp1), ur.toUpperCase(), name);
        urs++;
      }
    }
    checked++;
  }
  assert.equal(checked, 56);
  assert.equal(urs, 2);
});

test('the UR cases re-encode: 75 entries fit a QR, 76 do not', async () => {
  const words = new Map();
  for (let byte = 0; byte < 256; byte++) {
    const body = urOfBytes('x', Uint8Array.of(byte)).slice(5);
    words.set(body.slice(2, 4), byte);
  }
  assert.equal(words.size, 256);
  const decode = (ur) => {
    const body = ur.toLowerCase().slice('ur:keepcrypt-proof/'.length);
    const bytes = Uint8Array.from(body.match(/../g), (pair) => words.get(pair));
    return bytes.slice(bytes[0] === 0x59 ? 3 : 2, -4);
  };
  for (const name of ['ur-lowercase', 'ur-uppercase', 'ur-75-entries']) {
    const { ur, expect } = named(kcr.proofs, name);
    const kcp1 = decode(ur);
    const proof = await verifyProof(kcp1, key);
    assert.equal(proof.entries.length / 18, expect.k);
    assert.equal(proofQrText(kcp1), ur.toUpperCase(), name);
  }
  const tooLong = decode(named(kcr.proofs, 'ur-76-entries').ur);
  assert.equal(tooLong.length, 771 + 18 * 76);
  assert.equal(proofQrText(tooLong), null);
});

test('CRC-32 of "123456789" is cbf43926', () => {
  assert.equal(crc32(Buffer.from('123456789')), 0xcbf43926);
});

test('Merkle vectors', async () => {
  const { empty_leaves, left_aligned_leaf, node: n, empty_root_hex, vector_1_path } = kcr.merkle;
  for (const { bucket, leaf_hex } of empty_leaves) assert.equal(toHex(await leaf(bucket, new Uint8Array())), leaf_hex);
  assert.notEqual(toHex(await leaf(0x2b810, new Uint8Array())), left_aligned_leaf.leaf_hex);
  assert.equal(bucketAt(hex('2b8103'), 0), 0x2b810);
  assert.equal(toHex(await node(hex(n.left_hex), hex(n.right_hex))), n.node_hex);
  const empty = new Uint8Array();
  const emptyRoots = await chunkRoots(empty, 0, CHUNKS);
  assert.equal(toHex(await rootOfChunks(emptyRoots)), empty_root_hex);
  const siblings = concat(...vector_1_path.siblings_hex.map(hex));
  const root = await rootOfPath(vector_1_path.bucket, hex(vector_1_path.entries_hex), siblings);
  assert.equal(toHex(root), vector_1_path.root_hex);
  const small = hex(named(kcr.snapshots, 'small').kcr_hex).subarray(SIGNED_BYTES);
  const roots = await quickRooter(small);
  assert.deepEqual(await pathOf(small, vector_1_path.bucket, roots), siblings);
  // A range of chunks, with no entries but its own, gives its part of the roots.
  const chunk = vector_1_path.bucket >> 10;
  const own = hex(vector_1_path.entries_hex);
  assert.deepEqual(await chunkRoots(own, chunk, chunk + 1), roots.slice(32 * chunk, 32 * chunk + 32));
  assert.deepEqual(await chunkRoots(small, chunk - 1, chunk + 2), roots.slice(32 * (chunk - 1), 32 * (chunk + 2)));
});

test('a proof cut from a snapshot is the vector proof', async () => {
  const file = hex(named(kcr.snapshots, 'small').kcr_hex);
  // The page's own pass over all 2^20 buckets, which gives what the tests' quick one does.
  const { chunkRoots: roots, body } = await verifySnapshot(file, key);
  assert.deepEqual(roots, await quickRooter(body));
  for (const name of ['clear-shared-prefix', 'clear-empty-bucket']) {
    const { kcp1_hex, expect } = named(kcr.proofs, name);
    assert.equal(toHex(await buildKcp1(file, roots, expect.bucket)), kcp1_hex);
  }
  // Damaged chunk roots give a proof that fails, never a wrong answer.
  roots[32 * 1000] ^= 1;
  assert.equal(await errorOf(async () => verifyProof(await buildKcp1(file, roots, 0x2b810), key)), 'RootMismatch');
});

test('RFC 8032 signatures verify; S + L and every altered one do not', async () => {
  for (const { name, public_key_hex, message_hex, signature_hex, signature_s_plus_l_hex } of kcr.rfc8032) {
    const k = await importRegistryKey(hex(public_key_hex));
    const message = hex(message_hex);
    const signature = hex(signature_hex);
    assert.equal(await verifySignature(k, message, signature), true, name);
    assert.equal(await verifySignature(k, message, hex(signature_s_plus_l_hex)), false, name);
    assert.equal(scalarOk(hex(signature_s_plus_l_hex)), false, name);
    assert.equal(await verifySignature(k, concat(message, Uint8Array.of(0)), signature), false, name);
    for (const at of [0, 31, 32, 63]) {
      const bad = signature.slice();
      bad[at] ^= 1;
      assert.equal(await verifySignature(k, message, bad), false, `${name} ${at}`);
    }
    assert.equal(await verifySignature(k, message, signature.slice(1)), false, name);
  }
});

test('verify_strict cases are refused here, whatever WebCrypto alone says', async (t) => {
  for (const { name, public_key_hex, message_hex, signature_hex, verify_strict } of kcr.ed25519_strict) {
    assert.equal(verify_strict, false);
    let strict;
    try {
      strict = await verifySignature(await importRegistryKey(hex(public_key_hex)), hex(message_hex), hex(signature_hex));
    } catch (e) {
      assert.ok(e instanceof Unsupported);
      strict = false;
    }
    assert.equal(strict, false, name);
    // Chrome 156's WebCrypto takes all three, so the refusal is this page's own, before WebCrypto is asked.
    assert.equal(pointEncodingOk(hex(public_key_hex)) && pointEncodingOk(hex(signature_hex).slice(0, 32)), false, name);
    let plain;
    try {
      const handle = await crypto.subtle.importKey('raw', hex(public_key_hex), 'Ed25519', false, ['verify']);
      plain = await crypto.subtle.verify('Ed25519', handle, hex(signature_hex), hex(message_hex));
    } catch (e) {
      plain = e.name;
    }
    t.diagnostic(`${name}: verify_strict ${verify_strict}, WebCrypto alone ${plain}, this page ${strict}`);
  }
});

test('the small-order and range checks are exactly verify_strict’s', () => {
  // The 8 points of small order, by arithmetic on the curve: multiples of a point of order 8.
  const P = (1n << 255n) - 19n;
  const mod = (x) => ((x % P) + P) % P;
  const power = (b, e) => {
    let out = 1n;
    for (let base = mod(b); e > 0n; e >>= 1n, base = mod(base * base)) if (e & 1n) out = mod(out * base);
    return out;
  };
  const inverse = (x) => power(x, P - 2n);
  const D = mod(-121665n * inverse(121666n));
  const add = ([x1, y1], [x2, y2]) => {
    const k = mod(D * x1 * x2 * y1 * y2);
    return [mod((x1 * y2 + y1 * x2) * inverse(1n + k)), mod((y1 * y2 + x1 * x2) * inverse(1n - k))];
  };
  const y = 0x7a03ac9277fdc74ec6cc392cfa53202a0f67100d760b3cba4fd84d3d706a17c7n;
  const xx = mod((y * y - 1n) * inverse(D * y * y + 1n));
  let x = power(xx, (P + 3n) / 8n);
  if (mod(x * x) !== xx) x = mod(x * power(2n, (P - 1n) / 4n));
  assert.equal(mod(x * x), xx);
  const points = [[0n, 1n]];
  for (let i = 1; i < 8; i++) points.push(add(points[i - 1], [x, y]));
  assert.deepEqual(add(points[7], [x, y]), [0n, 1n]);
  assert.equal(new Set(points.map(String)).size, 8);
  const encode = (value, sign) => {
    const out = new Uint8Array(32);
    for (let i = 0; i < 32; i++) out[i] = Number((value >> BigInt(8 * i)) & 255n);
    if (sign) out[31] |= 0x80;
    return out;
  };
  for (const [px, py] of points) {
    assert.equal(pointEncodingOk(encode(py, px & 1n)), false);
    assert.equal(pointEncodingOk(encode(py, !(px & 1n))), false);
  }
  for (let value = P; value < 1n << 255n; value++) assert.equal(pointEncodingOk(encode(value, false)), false);
  assert.equal(pointEncodingOk(encode(2n, false)), true);
  for (const { public_key_hex, signature_hex } of kcr.rfc8032) {
    assert.equal(pointEncodingOk(hex(public_key_hex)), true);
    assert.equal(pointEncodingOk(hex(signature_hex).slice(0, 32)), true);
  }
});

test('every seal value', async () => {
  for (const v of sealVectors) {
    assert.ok(isSealCode(v.seal_code_hashed));
    const tag = await tagOfCode(v.seal_code_hashed);
    assert.equal(toHex(tag), v.seal_tag_hex);
    assert.equal(sealId(tag), v.seal_id);
    assert.equal(sealIdBraille(v.seal_id), v.seal_id_braille);
    assert.equal(PALETTE.indexOf(sealColour(tag)), v.colour_index);
    assert.equal(sealColour(tag), v.colour_hex);
    const grid = sealGrid(tag).map((row) => row.map((on) => (on ? '#' : '.')).join(''));
    assert.deepEqual(grid, v.grid);
    assert.equal(await goAheadCode(tag, hex(v.go_ahead.nonce_hex)), v.go_ahead.code);
  }
  for (const s of kcr.seeds) {
    const tag = await tagOfCode(s.seal_code_hashed);
    assert.equal(toHex(tag), s.seal_tag_hex);
    assert.equal(sealId(tag), s.seal_id);
    assert.equal(bucketAt(tag, 0), s.bucket);
    assert.equal(await goAheadCode(tag, hex(s.nonce_hex)), s.go_ahead);
  }
});

test('Seal ID braille follows braille.json’s text rule', () => {
  let checked = 0;
  for (const { text, cells } of vectors('braille.json').text) {
    if (!/^[0-9a-z]+$/.test(text)) continue;
    assert.equal(sealIdBraille(text), cells, text);
    checked++;
  }
  assert.ok(checked > 0);
});

test('a snapshot of 1,000 and of 1,000,000 entries verifies (time reported)', async (t) => {
  for (const count of [1_000, 1_000_000]) {
    const file = await makeSnapshot(makeBody(count), 9, 20260301);
    const started = performance.now();
    const snapshot = await verifySnapshot(file, key);
    t.diagnostic(`${count} entries: ${Math.round(performance.now() - started)} ms on one thread`);
    assert.equal(snapshot.header.count, count);
  }
});

test('Node’s own verifier agrees with the snapshots made for these tests', async () => {
  const file = await makeSnapshot(makeBody(2), 1, 20260301);
  const der = Buffer.concat([hex('302a300506032b6570032100'), hex(kcr.keys.test_registry.public_key_hex)]);
  const publicKey = createPublicKey({ key: der, format: 'der', type: 'spki' });
  assert.ok(verify(null, file.subarray(0, 58), publicKey, file.subarray(58, 122)));
});
