// The page's drawing: elements made one by one, text as text, no markup strings.
import type { Answer } from './decide.ts';
import { encodeQr, qrPath } from './qr.ts';
import { sealColour, sealGrid, sealId, sealIdBraille } from './seal.ts';
import type { Said } from './words.ts';

const SVG = 'http://www.w3.org/2000/svg';
const SEAL_TILE = '#F7F7F7';
const SEAL_OUTLINE = '#333333';

type Child = Node | string;

export function el(tag: string, attributes: Record<string, string>, ...children: Child[]): HTMLElement {
  const out = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) out.setAttribute(name, value);
  out.append(...children);
  return out;
}

function svgEl(tag: string, attributes: Record<string, string>, ...children: Child[]): SVGElement {
  const out = document.createElementNS(SVG, tag) as SVGElement;
  for (const [name, value] of Object.entries(attributes)) out.setAttribute(name, value);
  out.append(...children);
  return out;
}

/** The main area. */
export function mainArea(): HTMLElement {
  const main = document.getElementById('main');
  if (main === null) throw new Error('no main element');
  return main;
}

/** Replaces the page's content and moves the reader to its heading. */
export function show(title: string, ...children: Child[]): void {
  document.title = `${title} - KeepCrypt registry`;
  const heading = el('h1', { tabindex: '-1' }, title);
  mainArea().replaceChildren(heading, ...children);
  heading.focus();
}

const MARKS: Record<Said['mark'], string> = { go: '✓', stop: '✕', cannot: '?', note: 'i' };

/** An answer's heading and lines: a word and a sign, never colour alone. */
export function showSaid(said: Said, ...children: Child[]): void {
  document.title = `${said.title} - KeepCrypt registry`;
  const sign = el('span', { class: 'sign', 'aria-hidden': 'true' }, MARKS[said.mark]);
  const heading = el('h1', { tabindex: '-1' }, sign, said.title);
  const lines = said.lines.map((line, i) => el('p', i === 0 ? { class: 'lead' } : {}, line));
  mainArea().replaceChildren(el('div', { class: `answer ${said.mark}` }, heading, ...lines), ...children);
  heading.focus();
}

/** The seal image (docs/seal-watchonly-braille.md "The seal image"): light tile, outlined cells, Seal ID, braille. */
export function sealCard(tag: Uint8Array): HTMLElement {
  const id = sealId(tag);
  const colour = sealColour(tag);
  const cells: SVGElement[] = [];
  sealGrid(tag).forEach((row, y) => {
    row.forEach((filled, x) => {
      cells.push(
        svgEl('rect', {
          x: String(x * 24),
          y: String(y * 24),
          width: '24',
          height: '24',
          fill: filled ? colour : SEAL_TILE,
          stroke: SEAL_OUTLINE,
          'stroke-width': '1',
        }),
      );
    });
  });
  const image = svgEl(
    'svg',
    { class: 'seal', viewBox: '-1 -1 194 194', role: 'img', 'aria-label': `Seal image of seal ${spelled(id)}` },
    ...cells,
  );
  return el(
    'figure',
    { class: 'tile' },
    image,
    el(
      'figcaption',
      {},
      el('span', { class: 'small' }, 'Seal ID'),
      el('span', { class: 'id', role: 'img', 'aria-label': spelled(id) }, id),
      el('span', { class: 'braille', role: 'img', 'aria-label': `Seal ID in braille: ${spelled(id)}` }, sealIdBraille(id)),
    ),
  );
}

/** Characters apart, so a screen reader reads each. */
function spelled(text: string): string {
  return [...text].join(' ');
}

/** The go-ahead code and QR of a "Go ahead" to a check. */
export function goAhead(answer: Extract<Answer, { kind: 'go' }>): HTMLElement {
  const section = el(
    'section',
    { 'aria-labelledby': 'code-heading' },
    el('h2', { id: 'code-heading' }, 'Go-ahead code'),
    el('p', {}, 'First compare the seal above with the one on your device. If they differ, stop. Then type this code on it:'),
    el('p', { class: 'code', role: 'img', 'aria-label': spelled(answer.code.replace('-', '')) }, answer.code),
  );
  const qr = answer.qrText === null ? null : encodeQr(answer.qrText);
  if (qr === null) {
    section.append(el('p', {}, 'The go-ahead QR does not fit one code for this seal. Use the go-ahead code.'));
    return section;
  }
  const side = String(qr.size + 8);
  section.append(
    el('h2', {}, 'Go-ahead QR'),
    el('p', {}, 'Or, on a device with a camera, scan this. The device verifies the registry’s signature itself.'),
    el(
      'div',
      { class: 'tile qr' },
      svgEl(
        'svg',
        { viewBox: `0 0 ${side} ${side}`, role: 'img', 'aria-label': 'Go-ahead QR', 'shape-rendering': 'crispEdges' },
        svgEl('rect', { width: side, height: side, fill: '#FFFFFF' }),
        svgEl('path', { d: qrPath(qr), fill: '#000000' }),
      ),
    ),
  );
  return section;
}

export function button(label: string, press: () => void): HTMLButtonElement {
  const out = el('button', { type: 'button' }, label) as HTMLButtonElement;
  out.addEventListener('click', press);
  return out;
}
