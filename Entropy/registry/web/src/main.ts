// The page: /check, /register, and / (what it is, and the offline checker).
import { CONFIG } from './config.ts';
import { dateOfClock, dateText, dateToNumber } from './date.ts';
import { type Asking, answerCheck, pinnedKey } from './decide.ts';
import { type CheckRequest, parseCheck, parseRegister } from './fragment.ts';
import { fetchProof, fetchSnapshot, postRegistration, registerUrl } from './net.ts';
import { savedHeader, savedProof, updateSaved } from './saved.ts';
import { sealId, tagOfCode } from './seal.ts';
import { button, el, goAhead, sealCard, show, showSaid } from './view.ts';
import { sayAnswer, sayRegistered, sayUpdate, whatIsSent } from './words.ts';
import { startNonce } from './pow.ts';
import { powInWorker, rooterOver } from './workers.ts';

const { base, register: registerAt } = CONFIG;
const script = { url: CONFIG.workerUrl, integrity: CONFIG.workerIntegrity };
const today = () => dateOfClock(Date.now());
const fetcher = (url: string, init: RequestInit) => fetch(url, init);

/** The Cache API, or null where the browser has none to give. */
function cacheApi(): CacheStorage | null {
  try {
    return globalThis.caches ?? null;
  } catch {
    return null;
  }
}

const asking: Asking =
  CONFIG.checks === 'proof'
    ? { checks: 'proof', fetchProof: (prefix) => fetchProof(fetcher, base, prefix) }
    : {
        checks: 'snapshot',
        fetchSnapshot: () => fetchSnapshot(fetcher, base),
        rooter: rooterOver(script, navigator.hardwareConcurrency),
      };

function registerServiceWorker(): Promise<ServiceWorkerRegistration> {
  return navigator.serviceWorker.register(`${base}/sw.js`, { scope: `${base}/`, updateViaCache: 'none' });
}

/** Counts the pages shown, so a slow answer never replaces a later page. */
let turn = 0;

async function checkPage(request: CheckRequest): Promise<void> {
  const mine = ++turn;
  const doing =
    CONFIG.checks === 'proof'
      ? 'Checking the seal against the registry…'
      : 'Downloading the whole registry and verifying it on this device. This can take a minute…';
  show('Checking', el('p', {}, doing), sealCard(request.tag));
  const answer = await answerCheck(request, {
    keyHex: CONFIG.key,
    today: today(),
    asking,
    savedProof: (bucket) => savedProof(cacheApi(), bucket),
  });
  if (mine !== turn) return;
  const said = sayAnswer(answer);
  const card = sealCard(request.tag);
  if (answer.kind === 'go') showSaid(said, card, goAhead(answer));
  else if (answer.kind === 'cannot') showSaid(said, button('Try again', () => void checkPage(request)), card);
  else showSaid(said, card);
}

async function registerPage(code: string): Promise<void> {
  const mine = ++turn;
  if (registerAt === null) {
    show(
      'Registration is not open yet',
      el('p', { class: 'lead' }, 'Nothing was sent, and this seal was not registered.'),
      el('p', {}, 'Registration is optional: your wallet and your seal check do not depend on it.'),
      el('p', {}, 'Never post the code in this link: anyone who has it can file a false collision report.'),
    );
    return;
  }
  if (CONFIG.key === null) {
    show('Cannot register', el('p', {}, 'This copy of the page is not set up for a registry.'));
    return;
  }
  const tag = await tagOfCode(code);
  if (mine !== turn) return;
  const id = sealId(tag);
  const status = el('p', { role: 'status' });
  let proof: { readonly day: number; readonly nonce: string } | null = null;

  const register = async () => {
    press.disabled = true;
    try {
      if (proof === null) {
        status.textContent = 'Working for the registry… this takes a few seconds.';
        const day = dateToNumber(today());
        const nonce = await powInWorker(script, day, code, startNonce(Date.now()), (tries) => {
          if (mine === turn) status.textContent = `Working for the registry… ${tries.toLocaleString('en-US')} tries.`;
        });
        proof = { day, nonce };
      }
      status.textContent = 'Sending…';
      const result = await postRegistration(fetcher, registerUrl(base, registerAt), code, proof.day, proof.nonce);
      if (mine !== turn) return;
      const said = sayRegistered(result, id);
      if (result.kind === 'count') {
        showSaid(said, sealCard(tag));
        return;
      }
      // A refused date needs a new proof of work; any other retry keeps the same one, so it is counted once.
      if (result.kind === 'status' && result.status === 403) proof = null;
      status.textContent = said.lines.join(' ');
      press.textContent = 'Try again';
    } catch {
      if (mine !== turn) return;
      status.textContent = 'The registration’s work could not be done here. Check the connection, then try again.';
    }
    press.disabled = false;
  };
  const press = button('Register this seal', () => void register());

  show(
    'Register seal',
    el('p', { class: 'lead' }, `This adds one to the public count of seal ${id}.`),
    sealCard(tag),
    el(
      'ul',
      {},
      el('li', {}, 'Register once only, after your words are safely written down.'),
      el('li', {}, 'Never register from a restored seed: a second registration of the same seed looks like a collision.'),
      el('li', {}, 'If your device showed “Report collision”, registering warns the earlier owner.'),
      el(
        'li',
        {},
        'Your seal code goes to the registry, which keeps its one-way tag, the count and the day, and forgets the code. ' +
          'Never post the code: anyone who has it can file a false collision report.',
      ),
      el('li', {}, 'The registry keeps no address and no account. Tor Browser is recommended, as your network can see that you visit.'),
    ),
    press,
    status,
  );
}

async function offlineSection(): Promise<HTMLElement> {
  const status = el('p', { role: 'status' });
  const held = el('p', {});
  const caches = cacheApi();
  const section = el(
    'section',
    { 'aria-labelledby': 'offline-heading' },
    el('h2', { id: 'offline-heading' }, 'Offline checker'),
    el(
      'p',
      {},
      'Save this page and the latest signed snapshot on this device, then answer checks in airplane mode. A million ' +
        'registrations is about 18 MB. Use the browser that opens the QR codes you scan.',
    ),
    held,
  );
  const key = await pinnedKey(CONFIG.key);
  if ('why' in key) {
    held.textContent = 'Not available: this page cannot verify a snapshot here, so every check answers “Cannot check”.';
    return section;
  }
  if (caches === null || !('serviceWorker' in navigator)) {
    held.textContent = 'Not available: this browser stores no offline pages here.';
    return section;
  }
  const tellHeld = async () => {
    try {
      const header = await savedHeader(caches, key);
      held.textContent =
        header === null
          ? 'Nothing is saved on this device.'
          : `Saved on this device: snapshot No. ${header.number}, dated ${dateText(header.date)}, ` +
            `${header.count.toLocaleString('en-US')} seals.`;
    } catch {
      held.textContent = 'The copy saved on this device is damaged. Update it.';
    }
  };
  const update = async () => {
    press.disabled = true;
    try {
      status.textContent = 'Saving this page…';
      await registerServiceWorker();
      await navigator.serviceWorker.ready;
      status.textContent = 'Downloading the snapshot…';
      const fetched = await fetchSnapshot(fetcher, base);
      status.textContent = 'Verifying the whole snapshot. This can take a minute…';
      const rooter = rooterOver(script, navigator.hardwareConcurrency);
      status.textContent = sayUpdate(await updateSaved(caches, key, fetched, today(), rooter));
    } catch {
      status.textContent = 'This browser could not save the page or verify the snapshot. Nothing was changed.';
    }
    await tellHeld();
    press.disabled = false;
  };
  const press = button('Update', () => void update());
  section.append(press, status);
  await tellHeld();
  return section;
}

async function homePage(): Promise<void> {
  const mine = ++turn;
  const offline = await offlineSection();
  if (mine !== turn) return;
  show(
    'Check a seal',
    el('p', { class: 'lead' }, 'Scan the check QR on your KeepCrypt device to see whether anyone has registered the same seal.'),
    ...whatIsSent(CONFIG.checks).map((line) => el('p', {}, line)),
    el('p', {}, 'A check is an alarm for a badly broken generator. It is not proof that a seed is strong.'),
    offline,
  );
}

function badLink(): void {
  ++turn;
  show(
    'Not a seal link',
    el('p', { class: 'lead' }, 'This link holds no seal this page can read. Nothing was checked or sent.'),
    el('p', {}, 'Scan the QR code on your device again.'),
    el('p', {}, el('a', { href: `${base}/` }, 'About this page and the offline checker')),
  );
}

/** Reads the fragment once and takes it out of the address bar, then shows its page. */
function start(): void {
  const { hash, pathname } = location;
  if (hash !== '' || location.href.endsWith('#')) history.replaceState(null, '', pathname);
  if (pathname === `${base}/check`) {
    const request = parseCheck(hash);
    if (request === null) badLink();
    else void checkPage(request);
  } else if (pathname === `${base}/register`) {
    const code = parseRegister(hash);
    if (code === null) badLink();
    else registerPage(code).catch(() => show('Cannot register', el('p', {}, 'This browser cannot do the registration’s work.')));
  } else if ((pathname === `${base}/` || pathname === base) && hash === '') {
    void homePage();
  } else {
    badLink();
  }
}

function testBanner(): void {
  if (CONFIG.marker === null) return;
  const banner = el('p', { class: 'banner' }, `Test registry. Its answers mean nothing. (${CONFIG.marker})`);
  document.body.prepend(banner);
}

function registryLine(): void {
  const line = document.getElementById('registry');
  if (line === null) return;
  const key = CONFIG.key === null ? 'none' : `${CONFIG.key.slice(0, 16)}…`;
  line.textContent = `Registry: ${CONFIG.host ?? 'none'}. Pinned key: ${key}`;
}

/** An installed checker saves its page without a press: it is on the device because its owner put it there. */
function saveWhenInstalled(): void {
  if (!('serviceWorker' in navigator) || !matchMedia('(display-mode: standalone)').matches) return;
  registerServiceWorker().catch(() => {});
}

testBanner();
registryLine();
addEventListener('hashchange', () => {
  if (location.hash !== '') start();
});
start();
saveWhenInstalled();
