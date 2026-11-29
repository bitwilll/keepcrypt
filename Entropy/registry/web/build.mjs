// Builds registry/web/dist with plain Node (26 or newer), no packages:
//
//   node build.mjs [--config config.release.json] [--out dist]
//
// - Strips the types (node:module) and joins the modules into one page script, one worker and one service
//   worker, so one sha384 covers each whole. The page's script and style carry theirs in the HTML; the
//   worker's is in the page script (src/workers.ts), and the service worker's list holds every file's.
// - Writes dist/dist-manifest.json: every other file, the URL paths the server answers with it, its media
//   type and its SHA-256. The server serves those paths and no others.
// - Uses no clock, no randomness and no environment: two builds are byte-identical.
// - The default configuration pins no key, so the page always answers "Cannot check".
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = join(HERE, 'src');
const TEST_KEY = '42e9fa0e206d4bdf410f987ac7ded54fb02fb49ef277cc425d5fdfdb72c3b94b';
const TEST_MARKER = 'KC_TEST_REGISTRY_DO_NOT_SHIP';

/** The policy of the page's <meta>; the server's header adds frame-ancestors, which a <meta> cannot set. */
export const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; " +
  "manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'";

const sha256 = (data) => createHash('sha256').update(data).digest('hex');
const integrity = (data) => `sha384-${createHash('sha384').update(data).digest('base64')}`;

function readConfig(path) {
  const config = JSON.parse(readFileSync(path, 'utf8'));
  if (Object.keys(config).sort().join() !== 'host,key,marker') throw new Error(`${path}: needs host, key and marker alone`);
  const { host, key, marker } = config;
  if (key !== null && !/^[0-9a-f]{64}$/.test(key)) throw new Error(`${path}: key is not 64 lowercase hex or null`);
  if (host !== null && !/^[a-z0-9.-]+(:\d+)?$/.test(host)) throw new Error(`${path}: host`);
  if ((key === null) !== (host === null)) throw new Error(`${path}: host and key go together`);
  // The test key and its marker go together, so a release that held either would show the marker.
  if (marker !== (key === TEST_KEY ? TEST_MARKER : null)) throw new Error(`${path}: marker`);
  return { host, key, marker };
}

const IMPORT = /^import (type )?\{[^}]*\} from '\.\/([a-z]+\.ts)';\n/gm;

/** One module as statements of a shared scope: imports and `export` gone, types stripped. */
function moduleText(name, replaced) {
  const source = replaced[name] ?? readFileSync(join(SRC, name), 'utf8');
  const needs = [...source.matchAll(IMPORT)].filter((m) => m[1] === undefined).map((m) => m[2]);
  const body = source.replace(IMPORT, '');
  if (/^import /m.test(body)) throw new Error(`${name}: an import build.mjs does not read`);
  if (/^export (default|\*|\{)/m.test(body)) throw new Error(`${name}: an export build.mjs does not read`);
  const text = stripTypeScriptTypes(body.replace(/^export /gm, ''), { mode: 'strip' })
    .split('\n')
    .map((line) => line.trimEnd())
    .join('\n')
    .replace(/^;$/gm, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  return { needs, text };
}

/** `entry` and everything it needs, each module after its needs, in one strict scope. */
function bundle(entry, replaced, head = '') {
  const done = new Set();
  const parts = [];
  const names = new Map();
  const visit = (name, above) => {
    if (above.includes(name)) throw new Error(`import cycle: ${[...above, name].join(' > ')}`);
    if (done.has(name)) return;
    const { needs, text } = moduleText(name, replaced);
    for (const need of needs) visit(need, [...above, name]);
    done.add(name);
    for (const [, found] of text.matchAll(/^(?:async )?(?:function\*?|class|const|let|var) ([A-Za-z_$][\w$]*)/gm)) {
      if (names.has(found)) throw new Error(`${found} is in ${names.get(found)} and ${name}`);
      names.set(found, name);
    }
    parts.push(`// ${name}\n${text}`);
  };
  visit(entry, []);
  return `'use strict';\n(() => {\n${head}${parts.join('\n\n')}\n})();\n`;
}

/** The whole build, as file name to { data, urls, type }. */
export function buildFiles(configPath) {
  const config = readConfig(configPath);
  const files = new Map();
  const add = (path, urls, type, data) => files.set(path, { urls, type, data: Buffer.from(data) });
  const hashed = (stem, extension, data) => `${stem}-${sha256(data).slice(0, 16)}.${extension}`;
  const JS = 'text/javascript; charset=utf-8';

  const worker = bundle('worker.ts', {});
  const workerPath = hashed('worker', 'js', worker);
  add(workerPath, [`/${workerPath}`], JS, worker);

  const pinned = { ...config, workerUrl: `/${workerPath}`, workerIntegrity: integrity(worker) };
  const app = bundle('main.ts', { 'config.ts': `export const CONFIG = ${JSON.stringify(pinned)};\n` });
  const appPath = hashed('app', 'js', app);
  add(appPath, [`/${appPath}`], JS, app);

  const style = readFileSync(join(SRC, 'style.css'), 'utf8');
  const stylePath = hashed('style', 'css', style);
  add(stylePath, [`/${stylePath}`], 'text/css; charset=utf-8', style);

  const values = {
    CSP,
    APP: `/${appPath}`,
    APP_INTEGRITY: integrity(app),
    STYLE: `/${stylePath}`,
    STYLE_INTEGRITY: integrity(style),
  };
  const html = readFileSync(join(SRC, 'index.html'), 'utf8').replace(/\{\{(\w+)\}\}/g, (_, name) => {
    if (!Object.hasOwn(values, name)) throw new Error(`index.html: ${name}`);
    return values[name];
  });
  add('index.html', ['/', '/check', '/register'], 'text/html; charset=utf-8', html);
  add('icon.svg', ['/icon.svg'], 'image/svg+xml', readFileSync(join(SRC, 'icon.svg')));
  add('app.webmanifest', ['/app.webmanifest'], 'application/manifest+json', readFileSync(join(SRC, 'app.webmanifest')));

  // The service worker caches each file once, by its first path, and answers every path it has.
  const names = [...files.keys()].sort();
  const pageFiles = names.map((name) => ({ url: files.get(name).urls[0], integrity: integrity(files.get(name).data) }));
  const pagePaths = Object.fromEntries(names.flatMap((name) => files.get(name).urls.map((url) => [url, files.get(name).urls[0]])));
  const cache = `keepcrypt-page-${sha256(JSON.stringify([pageFiles, pagePaths])).slice(0, 16)}`;
  const head =
    `const PAGE_FILES = ${JSON.stringify(pageFiles)};\nconst PAGE_PATHS = ${JSON.stringify(pagePaths)};\n` +
    `const PAGE_CACHE = ${JSON.stringify(cache)};\n`;
  add('sw.js', ['/sw.js'], JS, bundle('sw.ts', {}, head));

  const listed = [...files.keys()].sort().map((path) => {
    const { urls, type, data } = files.get(path);
    return { path, urls, type, bytes: data.length, sha256: sha256(data) };
  });
  add('dist-manifest.json', [], 'application/json', `${JSON.stringify({ files: listed }, null, 2)}\n`);
  return files;
}

/** Builds into `out`, which is replaced. */
export function build(configPath, out) {
  const files = buildFiles(configPath);
  // Replaces an earlier build alone, never a directory that holds anything else.
  if (existsSync(out)) {
    if (readdirSync(out).length > 0 && !existsSync(join(out, 'dist-manifest.json'))) throw new Error(`${out}: not a build`);
    rmSync(out, { recursive: true });
  }
  mkdirSync(out, { recursive: true });
  for (const [path, { data }] of files) writeFileSync(join(out, path), data);
  return files;
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const options = { config: join(HERE, 'config.release.json'), out: join(HERE, 'dist') };
  const args = process.argv.slice(2);
  for (let i = 0; i < args.length; i += 2) {
    const name = args[i]?.replace(/^--/, '');
    if (!Object.hasOwn(options, name) || args[i + 1] === undefined) {
      throw new Error('usage: node build.mjs [--config FILE] [--out DIR]');
    }
    options[name] = resolve(args[i + 1]);
  }
  for (const [path, { data }] of build(options.config, options.out)) console.log(`${sha256(data)}  ${path}`);
}
