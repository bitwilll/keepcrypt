// The worker script: the two long searches, off the page's thread.
import { chunkRoots } from './merkle.ts';
import { searchPow } from './pow.ts';
import type { WorkerReply, WorkerRequest } from './workers.ts';

const reply = (message: WorkerReply): void => postMessage(message);

async function serve(request: WorkerRequest): Promise<void> {
  try {
    if (request.type === 'pow') {
      const nonce = await searchPow(request.day, request.code, request.start, (tries) => reply({ type: 'tries', tries }));
      reply({ type: 'nonce', nonce });
    } else {
      reply({ type: 'roots', roots: await chunkRoots(request.body, request.from, request.to) });
    }
  } catch {
    reply({ type: 'failed' });
  }
}

addEventListener('message', (event) => {
  void serve((event as MessageEvent<WorkerRequest>).data);
});
