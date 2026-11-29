// The page's workers: the proof of work, and a snapshot's chunk roots shared among several. A worker decides
// nothing: the page checks the nonce itself, and compares the root of the chunk roots, which a worker is never
// told, with the signed one. Browsers check no integrity hash on a worker script, so the page first fetches it
// with one (config.ts) and starts nothing when it does not match.
import { checkPow } from './pow.ts';
import { CHUNKS, CHUNK_BITS, ENTRY_BYTES, firstEntryFrom } from './merkle.ts';
import type { ChunkRooter } from './snapshot.ts';

export type WorkerRequest =
  | { readonly type: 'pow'; readonly day: number; readonly code: string; readonly start: bigint }
  | { readonly type: 'roots'; readonly body: Uint8Array; readonly from: number; readonly to: number };
export type WorkerReply =
  | { readonly type: 'tries'; readonly tries: number }
  | { readonly type: 'nonce'; readonly nonce: string }
  | { readonly type: 'roots'; readonly roots: Uint8Array }
  | { readonly type: 'failed' };

export interface WorkerScript {
  readonly url: string;
  readonly integrity: string;
}

async function checkScript(script: WorkerScript): Promise<void> {
  const response = await fetch(script.url, {
    mode: 'same-origin',
    credentials: 'omit',
    redirect: 'error',
    referrerPolicy: 'no-referrer',
    integrity: script.integrity,
  });
  if (response.status !== 200) throw new Error('worker script');
  await response.arrayBuffer();
}

/** Runs one request in a worker of its own. */
function run(script: WorkerScript, request: WorkerRequest, tell: (tries: number) => void): Promise<WorkerReply> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(script.url, { credentials: 'omit' });
    const end = () => worker.terminate();
    worker.onmessage = (event: MessageEvent<WorkerReply>) => {
      if (event.data.type === 'tries') return tell(event.data.tries);
      end();
      resolve(event.data);
    };
    worker.onerror = () => {
      end();
      reject(new Error('worker'));
    };
    worker.postMessage(request);
  });
}

/** A nonce for this day and code, checked here. */
export async function powInWorker(
  script: WorkerScript,
  day: number,
  code: string,
  start: bigint,
  tell: (tries: number) => void,
): Promise<string> {
  await checkScript(script);
  const reply = await run(script, { type: 'pow', day, code, start }, tell);
  if (reply.type !== 'nonce' || !(await checkPow(day, code, reply.nonce))) throw new Error('proof of work');
  return reply.nonce;
}

/** A `ChunkRooter` over up to 8 workers. A worker that fails fails the whole. */
export function rooterOver(script: WorkerScript, cores: number): ChunkRooter {
  return async (body) => {
    await checkScript(script);
    const workers = Math.max(1, Math.min(8, cores - 1));
    const work: Promise<Uint8Array>[] = [];
    for (let i = 0; i < workers; i++) {
      const from = Math.floor((CHUNKS * i) / workers);
      const to = Math.floor((CHUNKS * (i + 1)) / workers);
      const first = firstEntryFrom(body, from << CHUNK_BITS) * ENTRY_BYTES;
      const last = firstEntryFrom(body, to << CHUNK_BITS) * ENTRY_BYTES;
      work.push(
        run(script, { type: 'roots', body: body.slice(first, last), from, to }, () => {}).then((reply) => {
          if (reply.type !== 'roots' || reply.roots.length !== 32 * (to - from)) throw new Error('chunk roots');
          return reply.roots;
        }),
      );
    }
    const out = new Uint8Array(32 * CHUNKS);
    let at = 0;
    for (const roots of await Promise.all(work)) {
      out.set(roots, at);
      at += roots.length;
    }
    return out;
  };
}
