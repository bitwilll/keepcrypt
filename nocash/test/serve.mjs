// Serves a build by vercel.json's rules, to look at it in a browser (test code; 127.0.0.1 only):
//
//   node test/serve.mjs [port]           the release build
//   node test/serve.mjs [port] testkey   a build in memory with the public test key, and vectors/kcr.json's
//                                        snapshot that holds the dice-50-words12 seal
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { siteFiles } from '../build.mjs';
import { answer, dataOf, hex, kcr, named, testConfig, writeFiles } from './helper.mjs';

const [port = '8130', mode = 'release'] = process.argv.slice(2);

async function testKeyFiles() {
  const dir = mkdtempSync(join(tmpdir(), 'nocash-serve-'));
  try {
    const configPath = join(dir, 'config.json');
    writeFileSync(configPath, JSON.stringify(testConfig));
    const dataDir = writeFiles(join(dir, 'data'), dataOf(hex(named(kcr.snapshots, 'with-dice-50').kcr_hex)));
    return await siteFiles({ configPath, dataDir, allowTestKeys: true });
  } finally {
    rmSync(dir, { recursive: true });
  }
}

const files = mode === 'testkey' ? await testKeyFiles() : await siteFiles();
createServer((request, response) => {
  const path = request.url.split('?')[0];
  const { status, data, headers } = answer(files, path);
  // Strict-Transport-Security is for https: a browser ignores it here, and so it is left out.
  const { 'Strict-Transport-Security': _, ...plain } = headers;
  console.log(`${request.method} ${request.url} ${status}`);
  response.writeHead(status, plain).end(request.method === 'HEAD' ? undefined : data);
}).listen(Number(port), '127.0.0.1', () => console.log(`http://127.0.0.1:${port}/ (${mode})`));
