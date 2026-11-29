// The offline checker's service worker. It serves the page's own files, at the exact paths below and nowhere
// else, from a cache filled with integrity checks. It never touches /v1/ or /log/, and it reads only a
// request's path: the fragment stays in the page. The saved snapshot is the page's (saved.ts).
interface PageFile {
  readonly url: string;
  readonly integrity: string;
}

/** Both lists come from build.mjs: the files, and for each path served, the file that answers it. */
declare const PAGE_FILES: readonly PageFile[];
declare const PAGE_PATHS: Readonly<Record<string, string>>;
declare const PAGE_CACHE: string;

const PAGE_CACHE_PREFIX = 'keepcrypt-page-';

interface WaitEvent extends Event {
  waitUntil(work: Promise<unknown>): void;
}
interface FetchEventLike extends Event {
  readonly request: Request;
  respondWith(response: Promise<Response>): void;
}

async function install(): Promise<void> {
  const cache = await caches.open(PAGE_CACHE);
  await cache.addAll(
    PAGE_FILES.map(
      (file) => new Request(file.url, { integrity: file.integrity, cache: 'no-store', credentials: 'omit', redirect: 'error' }),
    ),
  );
}

async function activate(): Promise<void> {
  for (const name of await caches.keys()) {
    if (name.startsWith(PAGE_CACHE_PREFIX) && name !== PAGE_CACHE) await caches.delete(name);
  }
}

async function fromCache(file: string, request: Request): Promise<Response> {
  const cache = await caches.open(PAGE_CACHE);
  return (await cache.match(file)) ?? fetch(request);
}

addEventListener('install', (event) => (event as WaitEvent).waitUntil(install()));
addEventListener('activate', (event) => (event as WaitEvent).waitUntil(activate()));
addEventListener('fetch', (event) => {
  const fetchEvent = event as FetchEventLike;
  const { request } = fetchEvent;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin || url.search !== '') return;
  if (!Object.hasOwn(PAGE_PATHS, url.pathname)) return;
  fetchEvent.respondWith(fromCache(PAGE_PATHS[url.pathname], request));
});
