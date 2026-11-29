// The fragment, the padded record, every answer, the saved copy, the registration and its proof of work.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { buildFiles } from '../build.mjs';
import { toHex } from '../src/bytes.ts';
import { ageInDays, dateFromNumber, dateOfClock, dateText } from '../src/date.ts';
import { answerCheck } from '../src/decide.ts';
import { parseCheck, parseRegister } from '../src/fragment.ts';
import { bucketAt } from '../src/merkle.ts';
import { fetchProof, fetchSnapshot, postRegistration, registerUrl } from '../src/net.ts';
import { checkPow, powHolds, searchPow, startNonce } from '../src/pow.ts';
import { buildKcp1, kcp1OfRecord, MAX_RECORD_BYTES, verifyProof } from '../src/proof.ts';
import { savedHeader, savedProof, SNAPSHOT_CACHE, updateSaved } from '../src/saved.ts';
import { verifySnapshot } from '../src/snapshot.ts';
import { countLines, sayAnswer, sayRegistered, sayUpdate, whatIsSent } from '../src/words.ts';
import {
  fakeCaches,
  hex,
  kcr,
  makeBody,
  makeRecord,
  makeSnapshot,
  named,
  quickRooter,
  TEST_KEY_HEX,
  testKey,
} from './helper.mjs';

const key = await testKey();
const seed = named(kcr.seeds, 'vector-1');
const T = seed.seal_tag_hex;
const N = seed.nonce_hex;
const CODE = seed.seal_code_hashed;
const today = dateFromNumber(kcr.today);

test('the fragment is read strictly', () => {
  const check = parseCheck(`#t=${T}&n=${N}`);
  assert.equal(toHex(check.tag), T);
  assert.equal(toHex(check.nonce), N);
  assert.equal(parseCheck(`#t=${T}`).nonce, null);
  for (const bad of [
    '',
    '#',
    `#t=${T}&n=`,
    `#t=${T}&`,
    `#t=${T.toUpperCase()}`,
    `#t=${T.slice(1)}`,
    `#t=${T}0`,
    `#t=${T}&n=${N}0`,
    `#t=${T}&n=${N.slice(1)}`,
    `#t=${T}&n=ABCDEF0123456789`,
    `#n=${N}&t=${T}`,
    `#t=${T}&t=${T}`,
    `#t=${T}&n=${N}&x=1`,
    `#T=${T}`,
    `#t=${T} `,
    `#t=${T}\n`,
    `t=${T}`,
    `#t=%32${T.slice(1)}`,
    `#c=${CODE}`,
  ]) {
    assert.equal(parseCheck(bad), null, bad);
  }
  assert.equal(parseRegister(`#c=${CODE}`), CODE);
  for (const bad of [
    '',
    '#',
    '#c=',
    `#c=${CODE}0`,
    `#c=${CODE.slice(1)}`,
    `#c=${CODE.toLowerCase()}`,
    `#c=${seed.seal_code}`,
    `#c=${CODE.slice(0, 25)}O`,
    `#c=${CODE.slice(0, 25)}I`,
    `#c=${CODE.slice(0, 25)}L`,
    `#c=${CODE.slice(0, 25)}U`,
    `#c=${CODE}\n`,
    `#c=${CODE}&n=${N}`,
    `#t=${T}`,
  ]) {
    assert.equal(parseRegister(bad), null, bad);
  }
});

test('the padded record is read strictly', () => {
  const kcp1 = hex(named(kcr.proofs, 'clear-shared-prefix').kcp1_hex);
  const codeOf = (record) => {
    try {
      return kcp1OfRecord(record);
    } catch (e) {
      return e.code;
    }
  };
  for (const size of [1024, 2048, 8192]) assert.deepEqual(codeOf(makeRecord(kcp1, size)), kcp1);
  const last = makeRecord(kcp1);
  last[last.length - 1] = 1;
  const first = makeRecord(kcp1);
  first[4 + kcp1.length] = 1;
  const long = makeRecord(kcp1);
  long[0] = 1;
  const past = makeRecord(kcp1);
  new DataView(past.buffer).setUint32(0, 1021);
  const short = makeRecord(kcp1);
  new DataView(short.buffer).setUint32(0, 770);
  const bad = [last, first, long, past, short, makeRecord(kcp1, 1023), makeRecord(kcp1, 1025), new Uint8Array(), new Uint8Array(1024)];
  bad.push(new Uint8Array(MAX_RECORD_BYTES + 1024));
  for (const record of bad) assert.equal(codeOf(record), 'BadRecord');
});

test('dates', () => {
  assert.equal(dateFromNumber(20260229), null);
  assert.equal(dateFromNumber(20240230), null);
  assert.equal(dateText(dateFromNumber(20240229)), '2024-02-29');
  assert.deepEqual(dateOfClock(Date.UTC(2026, 10, 29, 23, 59)), dateFromNumber(20261129));
  assert.equal(ageInDays(dateFromNumber(20260228), dateFromNumber(20260301)), 1);
  assert.equal(ageInDays(dateFromNumber(20260302), dateFromNumber(20260301)), -1);
  assert.equal(ageInDays(dateFromNumber(19991231), dateFromNumber(20000101)), 1);
});

const bytes = (kcp1) => ({ kind: 'bytes', bytes: makeRecord(kcp1) });
const proofOf = (name) => hex(named(kcr.proofs, name).kcp1_hex);

/** An answer for vector-1's seal. */
function ask(overrides = {}, nonce = N, tag = T) {
  const asked = [];
  const inputs = {
    keyHex: TEST_KEY_HEX,
    today,
    savedProof: async () => ({ kind: 'none' }),
    ...overrides,
  };
  const fetchOne =
    overrides.fetchProof ??
    (async (prefix) => {
      asked.push(prefix);
      return bytes(proofOf('clear-shared-prefix'));
    });
  inputs.asking ??= { checks: 'proof', fetchProof: fetchOne };
  return answerCheck(parseCheck(`#t=${tag}${nonce === null ? '' : `&n=${nonce}`}`), inputs).then((answer) => ({
    ...answer,
    asked,
  }));
}

/** No code, no QR and no G anywhere in an answer or its words. */
function assertNoCode(answer) {
  assert.equal('code' in answer, false);
  assert.equal('qrText' in answer, false);
  const text = JSON.stringify([answer, sayAnswer(answer)], (_, v) => (typeof v === 'bigint' ? String(v) : v));
  for (const secret of [seed.go_ahead, seed.go_ahead_compact, 'UR:']) assert.equal(text.includes(secret), false);
}

test('Go ahead: a verified proof without T, with a nonce', async () => {
  const answer = await ask();
  assert.equal(answer.kind, 'go');
  assert.equal(answer.code, 'CF94-BCAJ');
  assert.deepEqual(answer.asked, ['2b810']);
  assert.ok(answer.qrText.startsWith('UR:KEEPCRYPT-PROOF/'));
  const said = sayAnswer(answer);
  assert.equal(said.title, 'Go ahead');
  assert.equal(said.lines[0], 'No collision for seal 5E0G7J6X as of 2026-03-01.');
  assert.match(said.lines.at(-1), /over the network, from snapshot No\. 2, dated 2026-03-01/);
});

test('Stop: T in the bucket, with a nonce; no code', async () => {
  const answer = await ask({ fetchProof: async () => bytes(proofOf('collision')) });
  assert.equal(answer.kind, 'stop');
  assertNoCode(answer);
  const said = sayAnswer(answer);
  assert.equal(said.title, 'Stop');
  assert.equal(said.lines[0], 'Collision found for seal 5E0G7J6X. Do not use this seed.');
});

test('Re-check: the count and its meaning, never a code', async () => {
  const clear = await ask({}, null);
  assert.equal(clear.kind, 'clear');
  assertNoCode(clear);
  const once = await ask({ fetchProof: async () => bytes(proofOf('collision')) }, null);
  assert.equal(once.kind, 'count');
  assert.equal(once.count, 1);
  assertNoCode(once);
  assert.match(sayAnswer(once).lines.join(' '), /1 means only you/);
  const twice = sayAnswer({ ...once, count: 2 });
  assert.equal(twice.title, 'Collision warning');
  assert.match(twice.lines.join(' '), /someone else registered the same seal, or you registered twice/);
  assert.match(twice.lines.join(' '), /move your funds to a new seed now/);
  assert.match(countLines(65_535)[0], /65,535 times or more/);
});

test('Cannot check: every failure, and no code in any', async () => {
  const bad = proofOf('clear-shared-prefix');
  const padded = makeRecord(bad);
  padded[1000] = 1;
  const cases = {
    'no-key': { keyHex: null, fetchProof: () => assert.fail('asked'), savedProof: () => assert.fail('asked') },
    unsupported: { keyHex: '01'.padEnd(64, '0') },
    offline: { fetchProof: async () => ({ kind: 'offline' }) },
    status: { fetchProof: async () => ({ kind: 'status', status: 503 }) },
    broken: { fetchProof: async () => ({ kind: 'broken' }) },
    'bad-data': { fetchProof: async () => ({ kind: 'bytes', bytes: padded }) },
    'wrong-bucket': { fetchProof: async () => bytes(proofOf('clear-empty-bucket')) },
    future: { fetchProof: async () => bytes(proofOf('future-day-1')) },
    'saved-broken': { fetchProof: async () => ({ kind: 'offline' }), savedProof: async () => ({ kind: 'broken' }) },
    internal: { fetchProof: async () => Promise.reject(new Error('x')) },
  };
  for (const [why, overrides] of Object.entries(cases)) {
    if (why === 'future') {
      // The future proof is another bucket's: its own seal, two days before its date.
      overrides.today = dateFromNumber(20260228);
    }
    const tag = why === 'future' ? named(kcr.seeds, 'dice-50-words12').seal_tag_hex : T;
    for (const nonce of [N, null]) {
      const answer = await ask(overrides, nonce, tag);
      assert.equal(answer.kind, 'cannot', why);
      assert.equal(answer.cannot.why, why);
      assertNoCode(answer);
      assert.equal(sayAnswer(answer).title, 'Cannot check');
      assert.equal(/Start again/.test(sayAnswer(answer).lines.at(-1)), nonce !== null);
    }
  }
  for (const { name, kcp1_hex, expect } of kcr.proofs) {
    if (expect.ok || kcp1_hex === undefined || hex(kcp1_hex).length < 771) continue;
    const answer = await ask({ fetchProof: async () => bytes(hex(kcp1_hex)) });
    assert.equal(answer.kind, 'cannot', name);
    assert.equal(answer.cannot.code, expect.error, name);
    assertNoCode(answer);
  }
});

test('WebCrypto missing or without Ed25519: Cannot check', async () => {
  const real = globalThis.crypto;
  const subtle = real.subtle;
  const fakes = [
    undefined,
    {},
    { subtle: { digest: subtle.digest.bind(subtle), importKey: () => Promise.reject(new Error('NotSupportedError')) } },
    {
      subtle: {
        digest: subtle.digest.bind(subtle),
        importKey: subtle.importKey.bind(subtle),
        verify: async () => true, // a verifier that takes everything fails the known answers
      },
    },
    { subtle: { digest: async () => new ArrayBuffer(32), importKey: subtle.importKey.bind(subtle), verify: subtle.verify.bind(subtle) } },
  ];
  for (const fake of fakes) {
    Object.defineProperty(globalThis, 'crypto', { value: fake, configurable: true });
    try {
      const answer = await ask();
      assert.equal(answer.kind, 'cannot');
      assert.equal(answer.cannot.why, 'unsupported');
      assertNoCode(answer);
    } finally {
      Object.defineProperty(globalThis, 'crypto', { value: real, configurable: true });
    }
  }
});

test('the snapshot-date rule', async () => {
  const dice = named(kcr.seeds, 'dice-50-words12');
  const at = async (name, date) => {
    const answer = await ask({ fetchProof: async () => bytes(proofOf(name)), today: dateFromNumber(date) }, dice.nonce_hex, dice.seal_tag_hex);
    return answer.kind === 'go' ? answer.facts.warning : answer.cannot.why;
  };
  assert.equal(await at('current-day-30', 20260301), null);
  assert.equal(await at('stale-day-31', 20260301), 'stale');
  assert.equal(await at('future-day-1', 20260302), null);
  assert.equal(await at('future-day-1', 20260301), 'tomorrow');
  assert.equal(await at('future-day-1', 20260228), 'future');
  const stale = await ask({ fetchProof: async () => bytes(proofOf('stale-day-31')) }, dice.nonce_hex, dice.seal_tag_hex);
  assert.match(sayAnswer(stale).lines.join(' '), /more than 30 days old/);
  assert.equal(stale.code, dice.go_ahead);
});

test('a bucket of over 75 entries gives the code alone', async () => {
  const crowd = [];
  for (let i = 0; i < 76; i++) crowd.push([`2b810ff${i.toString(16).padStart(25, '0')}`, 1]);
  const file = await makeSnapshot(makeBody(3, crowd), 1, 20260301);
  const { chunkRoots } = await verifySnapshot(file, key, quickRooter);
  const answer = await ask({ fetchProof: async () => bytes(await buildKcp1(file, chunkRoots, 0x2b810)) });
  assert.equal(answer.kind, 'go');
  assert.equal(answer.code, 'CF94-BCAJ');
  assert.equal(answer.qrText, null);
});

/** A fetch that answers with `body`, recording each call. */
function fakeFetch(body, status = 200) {
  const calls = [];
  const fetcher = async (url, init) => {
    calls.push({ url, init });
    return new Response(body, { status });
  };
  return { calls, fetcher };
}

test('requests hold only the prefix or the registration, and nothing is cached or credentialed', async () => {
  const proof = fakeFetch(new Uint8Array(1024));
  assert.equal((await fetchProof(proof.fetcher, '', '2b810')).kind, 'bytes');
  assert.equal(proof.calls[0].url, '/v1/proof/2b810');
  for (const prefix of ['2B810', '2b81', '2b8103', '../..']) assert.throws(() => fetchProof(proof.fetcher, '', prefix));
  const snapshot = fakeFetch(new Uint8Array(10));
  await fetchSnapshot(snapshot.fetcher, '');
  assert.equal(snapshot.calls[0].url, '/v1/snapshot/latest');
  const post = fakeFetch('{"count":1}');
  assert.deepEqual(await postRegistration(post.fetcher, '/v1/register', CODE, 20261129, '00000000000000ff'), { kind: 'count', count: 1 });
  assert.equal(post.calls[0].url, '/v1/register');
  assert.equal(post.calls[0].init.method, 'POST');
  assert.equal(post.calls[0].init.body, `{"code":"${CODE}","day":20261129,"nonce":"00000000000000ff"}`);
  assert.ok(post.calls[0].init.body.length <= 256);
  for (const { init } of [...proof.calls, ...snapshot.calls, ...post.calls]) {
    assert.equal(init.credentials, 'omit');
    assert.equal(init.cache, 'no-store');
    assert.equal(init.redirect, 'error');
    assert.equal(init.referrerPolicy, 'no-referrer');
  }
  assert.equal((await fetchProof(fakeFetch(new Uint8Array(MAX_RECORD_BYTES + 1)).fetcher, '', '2b810')).kind, 'broken');
  assert.deepEqual(await fetchProof(fakeFetch('', 503).fetcher, '', '2b810'), { kind: 'status', status: 503 });
  assert.equal((await fetchProof(async () => Promise.reject(new TypeError('x')), '', '2b810')).kind, 'offline');
});

test('a registration’s answer is read strictly', async () => {
  for (const body of ['{"count":0}', '{"count":65536}', '{"count":1.5}', '{"count":"1"}', '{"count":1,"x":2}', '[1]', 'null', '1', 'x', '', ' '.repeat(300)]) {
    assert.equal((await postRegistration(fakeFetch(body).fetcher, '/v1/register', CODE, 1, '0')).kind, 'broken', body);
  }
  assert.deepEqual(await postRegistration(fakeFetch('{"count":65535}').fetcher, '/v1/register', CODE, 1, '0'), { kind: 'count', count: 65_535 });
  for (const status of [400, 403, 429, 503]) {
    assert.deepEqual(await postRegistration(fakeFetch('', status).fetcher, '/v1/register', CODE, 1, '0'), { kind: 'status', status });
    assert.equal(sayRegistered({ kind: 'status', status }, 'X').title, 'Not registered');
  }
  assert.equal(sayRegistered({ kind: 'count', count: 1 }, 'X').title, 'Registered');
  assert.equal(sayRegistered({ kind: 'count', count: 2 }, 'X').title, 'Collision warning');
});

test('the proof of work', async (t) => {
  assert.equal(powHolds(hex(`00000fff${'ff'.repeat(28)}`)), true);
  assert.equal(powHolds(hex(`00001000${'00'.repeat(28)}`)), false);
  const started = performance.now();
  const nonce = await searchPow(20261129, CODE, 0n, () => {});
  t.diagnostic(`${Number.parseInt(nonce, 16) + 1} tries: ${Math.round(performance.now() - started)} ms`);
  assert.equal(await searchPow(20261129, CODE, 0n, () => {}), nonce);
  // The same digest, by node:crypto over the bytes registry/README.md names.
  const day = Buffer.alloc(4);
  day.writeUInt32BE(20261129);
  const digestOf = (n) =>
    createHash('sha256').update('KCE/v1/register-pow').update(day).update(CODE).update(Buffer.from(n, 'hex')).digest();
  assert.equal(digestOf(nonce).readUInt32BE(0) >>> 12, 0);
  for (let n = 0; n < Number.parseInt(nonce, 16); n += 97) {
    assert.notEqual(digestOf(n.toString(16).padStart(16, '0')).readUInt32BE(0) >>> 12, 0);
  }
  assert.equal(await checkPow(20261129, CODE, nonce), true);
  // Two people who register one seal on one day start apart, so they send two digests, not one retry.
  assert.equal(startNonce(1795945536758), 1795945536758n << 22n);
  const other = await searchPow(20261129, CODE, startNonce(1795945536758), () => {});
  assert.equal(await checkPow(20261129, CODE, other), true);
  assert.notEqual(other, nonce);
  assert.equal(await checkPow(20261130, CODE, nonce), false);
  assert.equal(await checkPow(20261129, CODE, nonce.toUpperCase().padStart(17, '0')), false);
});

test('the saved copy: updates, refusals, and the same answers offline', async () => {
  const caches = fakeCaches();
  const store = (file, day = today) => updateSaved(caches, key, { kind: 'bytes', bytes: file }, day, quickRooter);
  const offline = (extra = {}) =>
    ask({ fetchProof: async () => ({ kind: 'offline' }), savedProof: (bucket) => savedProof(caches, bucket), ...extra });

  assert.equal(await savedHeader(caches, key), null);
  assert.equal(caches.stores.size, 0);
  assert.equal((await offline()).cannot.why, 'offline');

  const small = hex(named(kcr.snapshots, 'small').kcr_hex);
  const first = await store(small);
  assert.equal(first.kind, 'saved');
  assert.match(sayUpdate(first), /No\. 2, dated 2026-03-01/);
  assert.deepEqual([...caches.stores.keys()], [SNAPSHOT_CACHE]);
  assert.equal((await store(small)).kind, 'same');

  // Offline gives what the network gives, from the saved copy, and says so.
  const network = await ask();
  const saved = await offline();
  assert.equal(saved.kind, 'go');
  assert.equal(saved.code, network.code);
  assert.equal(saved.qrText, network.qrText);
  assert.equal(saved.facts.source, 'saved');
  assert.match(sayAnswer(saved).lines.at(-1), /offline, from the copy saved on this device: snapshot No\. 2, dated 2026-03-01/);

  // A later snapshot that holds the seal: Stop, offline and online. The registry’s older answer is then refused.
  assert.equal((await store(hex(named(kcr.snapshots, 'with-vector-1').kcr_hex))).kind, 'saved');
  assert.equal((await offline()).kind, 'stop');
  const withSaved = (extra) => ask({ savedProof: (bucket) => savedProof(caches, bucket), ...extra });
  assert.equal((await withSaved({})).cannot.why, 'older');
  assert.equal((await withSaved({ fetchProof: async () => bytes(proofOf('collision')) })).facts.source, 'network');
  // An HTTP error or a bad answer is never replaced by the saved copy.
  assert.equal((await withSaved({ fetchProof: async () => ({ kind: 'status', status: 500 }) })).cannot.why, 'status');
  assert.equal((await withSaved({ fetchProof: async () => bytes(proofOf('flipped-signature')) })).cannot.why, 'bad-data');

  // Refusals change nothing.
  const before = [...caches.stores.get(SNAPSHOT_CACHE).values()][0];
  assert.equal((await store(small)).kind, 'older');
  assert.equal((await store(await makeSnapshot(makeBody(1), 3, 20260301))).kind, 'differs');
  assert.equal((await store(await makeSnapshot(makeBody(1), 9, 20260303))).kind, 'future');
  for (const { name, kcr_hex, expect } of kcr.snapshots) {
    if (expect.ok) continue;
    const result = await store(hex(kcr_hex));
    assert.equal(result.kind, 'bad', name);
    assert.equal(result.code, expect.error, name);
  }
  for (const fetched of [{ kind: 'offline' }, { kind: 'status', status: 503 }, { kind: 'broken' }]) {
    assert.equal((await updateSaved(caches, key, fetched, today, quickRooter)).kind, 'fetch');
  }
  assert.equal([...caches.stores.get(SNAPSHOT_CACHE).values()][0], before);

  // The same number with another header, from the registry.
  const other = await makeSnapshot(makeBody(1), 3, 20260301);
  const { chunkRoots } = await verifySnapshot(other, key, quickRooter);
  const kcp1 = await buildKcp1(other, chunkRoots, 0x2b810);
  assert.equal((await withSaved({ fetchProof: async () => bytes(kcp1) })).cannot.why, 'differs');

  // A damaged copy answers nothing, whichever byte it is in that the proof uses.
  const record = before.slice();
  const damage = async (at) => {
    const broken = record.slice();
    broken[at] ^= 1;
    caches.stores.get(SNAPSHOT_CACHE).set('/saved-snapshot', broken);
    return (await offline()).kind;
  };
  for (const at of [32 * 500, 32_768, 32_768 + 20, 32_768 + 60]) assert.equal(await damage(at), 'cannot', String(at));
  for (const length of [0, 100, 32_768, 32_768 + 121]) {
    caches.stores.get(SNAPSHOT_CACHE).set('/saved-snapshot', record.slice(0, length));
    assert.equal((await offline()).kind, 'cannot', String(length));
  }
  // It does not stop an online check, and an update replaces it.
  assert.equal((await withSaved({})).kind, 'go');
  assert.equal((await store(small)).kind, 'saved');
});

test('a proof built offline equals the one the registry’s file would hold', async () => {
  const file = await makeSnapshot(makeBody(500, [[T.slice(0, 32), 2]]), 4, 20260301);
  const { chunkRoots } = await verifySnapshot(file, key, quickRooter);
  const bucket = bucketAt(hex(T), 0);
  const proof = await verifyProof(await buildKcp1(file, chunkRoots, bucket), key);
  assert.equal(proof.bucket, bucket);
  const answer = await ask({ fetchProof: async () => bytes(proof.kcp1) }, null);
  assert.equal(answer.kind, 'count');
  assert.equal(answer.count, 2);
});

/** A check in snapshot mode against a registry that answers `body`, with every request recorded. */
async function askWhole(body, { nonce = N, status = 200, base = '/keepcryptdb', ...overrides } = {}) {
  const { calls, fetcher } = fakeFetch(body, status);
  const answer = await ask(
    { asking: { checks: 'snapshot', fetchSnapshot: () => fetchSnapshot(fetcher, base), rooter: quickRooter }, ...overrides },
    nonce,
  );
  return { answer, calls };
}

test('snapshot mode: the whole snapshot answers, and no request holds any part of T, n or the code', async () => {
  const file = (name) => hex(named(kcr.snapshots, name).kcr_hex);
  const go = await askWhole(file('small'));
  assert.equal(go.answer.kind, 'go');
  assert.equal(go.answer.code, 'CF94-BCAJ');
  assert.equal(go.answer.qrText, (await ask()).qrText);
  assert.equal(go.answer.facts.source, 'snapshot');
  assert.match(sayAnswer(go.answer).lines.at(-1), /whole registry, downloaded and verified just now: snapshot No\. 2, dated 2026-03-01\. No part of your seal was sent/);
  const stop = await askWhole(file('with-vector-1'));
  assert.equal(stop.answer.kind, 'stop');
  assertNoCode(stop.answer);
  const count = await askWhole(file('with-vector-1'), { nonce: null });
  assert.deepEqual([count.answer.kind, count.answer.count], ['count', 1]);
  assertNoCode(count.answer);
  assert.equal((await askWhole(file('small'), { nonce: null })).answer.kind, 'clear');
  const others = [await askWhole('', { status: 404 }), await askWhole(file('wrong-key')), await askWhole(file('root-mismatch'))];
  assert.deepEqual(others.map(({ answer }) => answer.cannot.why), ['status', 'bad-data', 'bad-data']);
  assert.match(sayAnswer(others[0].answer).lines[0], /no snapshot to answer from yet \(404\)/);
  for (const { answer, calls } of [go, stop, count, ...others]) {
    if (answer.kind === 'cannot') assertNoCode(answer);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].url, '/keepcryptdb/v1/snapshot/latest');
    assert.deepEqual(calls[0].init, {
      mode: 'same-origin',
      credentials: 'omit',
      cache: 'no-store',
      redirect: 'error',
      referrerPolicy: 'no-referrer',
    });
    const sent = JSON.stringify(calls).toLowerCase();
    for (const part of [T.slice(0, 5), N, CODE.slice(0, 5).toLowerCase(), seed.seal_id.toLowerCase()]) {
      assert.equal(sent.includes(part), false, part);
    }
  }
  // Without a key nothing is asked at all.
  const none = await askWhole(file('small'), { keyHex: null });
  assert.equal(none.answer.cannot.why, 'no-key');
  assert.equal(none.calls.length, 0);
  // A worker that fails fails the check.
  const failing = { checks: 'snapshot', fetchSnapshot: async () => ({ kind: 'bytes', bytes: file('small') }), rooter: async () => Promise.reject(new Error('worker')) };
  assert.equal((await ask({ asking: failing })).cannot.why, 'internal');
  assert.match(whatIsSent('snapshot').join(' '), /No part of your seal is sent, not even a prefix/);
  assert.match(whatIsSent('snapshot').join(' '), /keeps request logs/);
  assert.match(whatIsSent('proof').join(' '), /20 bits/);
});

test('snapshot mode keeps the saved copy’s rules', async () => {
  const file = (name) => hex(named(kcr.snapshots, name).kcr_hex);
  const caches = fakeCaches();
  await updateSaved(caches, key, { kind: 'bytes', bytes: file('with-vector-1') }, today, quickRooter);
  const saved = { savedProof: (bucket) => savedProof(caches, bucket) };
  assert.equal((await askWhole(file('small'), saved)).answer.cannot.why, 'older');
  assert.equal((await askWhole('', { ...saved, status: 500 })).answer.cannot.why, 'status');
  const offline = { checks: 'snapshot', fetchSnapshot: async () => ({ kind: 'offline' }), rooter: quickRooter };
  const answer = await ask({ asking: offline, ...saved });
  assert.deepEqual([answer.kind, answer.facts.source], ['stop', 'saved']);
});

test('requests carry the base path, and a registration its own origin', async () => {
  const proof = fakeFetch(new Uint8Array(1024));
  await fetchProof(proof.fetcher, '/keepcryptdb', '2b810');
  assert.equal(proof.calls[0].url, '/keepcryptdb/v1/proof/2b810');
  assert.equal(registerUrl('', ''), '/v1/register');
  assert.equal(registerUrl('/keepcryptdb', ''), '/keepcryptdb/v1/register');
  assert.equal(registerUrl('/keepcryptdb', 'https://r.example'), 'https://r.example/v1/register');
  for (const [url, mode] of [['/v1/register', 'same-origin'], ['https://r.example/v1/register', 'cors']]) {
    const post = fakeFetch('{"count":1}');
    await postRegistration(post.fetcher, url, CODE, 1, '0');
    assert.deepEqual([post.calls[0].url, post.calls[0].init.mode, post.calls[0].init.credentials], [url, mode, 'omit']);
  }
});

/** Runs a build’s page script over a page of stub elements; returns the text shown and the requests made. */
async function openPage(build, url) {
  const files = buildFiles(fileURLToPath(new URL(`../config.${build}.json`, import.meta.url)));
  const app = [...files.keys()].find((name) => name.startsWith('app-'));
  const requests = [];
  const make = () => ({
    parts: [],
    setAttribute() {},
    addEventListener() {},
    focus() {},
    append(...more) {
      this.parts.push(...more);
    },
    prepend() {},
    replaceChildren(...all) {
      this.parts = all;
    },
  });
  const text = (part) => (typeof part === 'string' ? part : [part.textContent ?? '', ...part.parts.map(text)].join(' '));
  const main = make();
  const at = new URL(url);
  let replaced = null;
  const context = {
    crypto, Uint8Array, DataView, TextEncoder, TextDecoder, Date, Promise, BigInt, Math, Error, URL,
    navigator: { hardwareConcurrency: 2 },
    matchMedia: () => ({ matches: false }),
    addEventListener() {},
    location: { hash: at.hash, pathname: at.pathname, href: at.href },
    history: { replaceState: (_s, _t, path) => (replaced = path) },
    fetch: async (...all) => {
      requests.push(all);
      throw new TypeError('offline');
    },
    Worker: class {
      constructor() {
        requests.push('worker');
      }
    },
    document: {
      title: '',
      body: make(),
      getElementById: (id) => (id === 'main' ? main : make()),
      createElement: make,
      createElementNS: make,
    },
  };
  context.globalThis = context;
  vm.runInNewContext(files.get(app).data.toString(), context);
  for (let i = 0; i < 100; i++) await new Promise((done) => setImmediate(done));
  return { text: text(main), requests, replaced };
}

test('the release page: registration closed and every check “Cannot check”, with no request at all', async () => {
  const closed = await openPage('release', `https://nocash.org/keepcryptdb/register#c=${CODE}`);
  assert.match(closed.text, /Registration is not open yet/);
  assert.match(closed.text, /Nothing was sent/);
  assert.equal(closed.text.includes(CODE), false);
  assert.equal(closed.replaced, '/keepcryptdb/register');
  const check = await openPage('release', `https://nocash.org/keepcryptdb/check#t=${T}&n=${N}`);
  assert.match(check.text, /Cannot check/);
  assert.match(check.text, /no registry key/);
  const bad = await openPage('release', `https://nocash.org/keepcryptdb/check#t=${T}0`);
  assert.match(bad.text, /Not a seal link/);
  // Outside the base, the page is no page of its own.
  assert.match((await openPage('release', `https://nocash.org/check#t=${T}`)).text, /Not a seal link/);
  for (const { requests } of [closed, check, bad]) assert.deepEqual(requests, []);
  const open = await openPage('test', `https://registry.test/register#c=${CODE}`);
  assert.match(open.text, /Register this seal/);
  assert.deepEqual(open.requests, []);
  const home = await openPage('release', 'https://nocash.org/keepcryptdb/');
  assert.match(home.text, /No part of your seal is sent/);
});
