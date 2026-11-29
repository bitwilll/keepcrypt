// What the page says, apart from the page, so the tests read it. Wording from docs/seal-watchonly-braille.md.
import { dateText } from './date.ts';
import type { Answer, Cannot, Facts } from './decide.ts';
import type { Fetched, Registered } from './net.ts';
import type { UpdateResult } from './saved.ts';

export interface Said {
  /** "Go ahead", "Stop", "Cannot check" or a re-check's result: the first thing read out. */
  readonly title: string;
  readonly mark: 'go' | 'stop' | 'cannot' | 'note';
  readonly lines: readonly string[];
}

function sourceLine(facts: Facts): string {
  const snapshot = `snapshot No. ${facts.number}, dated ${dateText(facts.date)}`;
  switch (facts.source) {
    case 'network':
      return `Answered by the registry, over the network, from ${snapshot}.`;
    case 'snapshot':
      return (
        `Answered on this device, from the whole registry, downloaded and verified just now: ${snapshot}. ` +
        'No part of your seal was sent.'
      );
    case 'saved':
      return `Answered offline, from the copy saved on this device: ${snapshot}.`;
  }
}

function warningLines(facts: Facts): string[] {
  if (facts.warning === 'stale') {
    return ['Warning: this snapshot is more than 30 days old. Seals registered since then are not in it.'];
  }
  if (facts.warning === 'tomorrow') {
    return ["Warning: this snapshot is dated tomorrow by this device's clock. Check the clock's date."];
  }
  return [];
}

function cannotLine(cannot: Cannot): string {
  switch (cannot.why) {
    case 'no-key':
      return 'This copy of the page holds no registry key, so it can verify nothing.';
    case 'unsupported':
      return (
        'This browser cannot verify the registry’s Ed25519 signature, or this page was not opened over a secure ' +
        'connection (https). Use an up-to-date browser.'
      );
    case 'offline':
      return 'The registry could not be reached, and no snapshot is saved on this device.';
    case 'status':
      return cannot.status === 503 || cannot.status === 404
        ? `The registry has no snapshot to answer from yet (${cannot.status}).`
        : `The registry answered with an error (${cannot.status}).`;
    case 'broken':
      return 'The registry’s answer was cut off or too long.';
    case 'bad-data':
      return cannot.source === 'saved'
        ? `The copy saved on this device failed verification (${cannot.code}). Go online and update it.`
        : `The registry’s answer failed verification (${cannot.code}).`;
    case 'wrong-bucket':
      return 'The answer is for another part of the registry, not for this seal.';
    case 'future':
      return (
        `The snapshot is dated ${dateText(cannot.date)}, more than a day after this device’s clock. ` +
        'The clock or the snapshot is wrong.'
      );
    case 'older':
      return (
        `The registry answered with a snapshot dated ${dateText(cannot.date)}, older than the one saved on this ` +
        `device (${dateText(cannot.heldDate)}). Try again in an hour, or turn on airplane mode to use the saved copy.`
      );
    case 'differs':
      return 'The registry’s snapshot differs from the one saved on this device under the same number.';
    case 'saved-broken':
      return 'The registry could not be reached, and the copy saved on this device could not be read.';
    case 'internal':
      return 'Something went wrong in this page.';
  }
}

export function countLines(count: number): string[] {
  if (count === 1) {
    return [
      'Registered once. 1 means only you.',
      'If you never registered this seal, someone else did: move your funds to a new seed now.',
      'Re-check every 3 months and after any news of a weak-RNG wallet bug.',
    ];
  }
  const times = count === 65_535 ? '65,535 times or more' : `${count.toLocaleString('en-US')} times`;
  return [
    `Registered ${times}. 2 or more means someone else registered the same seal, or you registered twice.`,
    'If you registered once, move your funds to a new seed now.',
  ];
}

export function sayAnswer(answer: Answer): Said {
  switch (answer.kind) {
    case 'go':
      return {
        title: 'Go ahead',
        mark: 'go',
        lines: [
          `No collision for seal ${answer.facts.sealId} as of ${dateText(answer.facts.date)}.`,
          ...warningLines(answer.facts),
          sourceLine(answer.facts),
        ],
      };
    case 'stop':
      return {
        title: 'Stop',
        mark: 'stop',
        lines: [
          `Collision found for seal ${answer.facts.sealId}. Do not use this seed.`,
          'On the device, choose “Match found”. It destroys the seed without showing it, and you make a new one.',
          sourceLine(answer.facts),
        ],
      };
    case 'clear':
      return {
        title: 'Not registered',
        mark: 'note',
        lines: [
          `No collision for seal ${answer.facts.sealId} as of ${dateText(answer.facts.date)}. No one has registered it.`,
          'If you registered this seal before that date, the registry should hold it: do not rely on this answer.',
          ...warningLines(answer.facts),
          sourceLine(answer.facts),
        ],
      };
    case 'count':
      return {
        title: answer.count === 1 ? 'Registered once' : 'Collision warning',
        mark: answer.count === 1 ? 'note' : 'stop',
        lines: [
          `Seal ${answer.facts.sealId}: ${answer.count.toLocaleString('en-US')} as of ${dateText(answer.facts.date)}.`,
          ...countLines(answer.count),
          ...warningLines(answer.facts),
          sourceLine(answer.facts),
        ],
      };
    case 'cannot':
      return {
        title: 'Cannot check',
        mark: 'cannot',
        lines: [
          cannotLine(answer.cannot),
          answer.recheck
            ? `Seal ${answer.sealId} was not checked. Try again later.`
            : `Seal ${answer.sealId} was not checked. Try again, or on the device choose “Cannot check”, then “Start again”.`,
        ],
      };
  }
}

/** What a check sends, for the page that explains it. */
export function whatIsSent(checks: 'proof' | 'snapshot'): readonly string[] {
  return checks === 'proof'
    ? ['On a check, the part of the link after # never leaves this device. The registry is asked for 20 bits of the seal’s 256, no more.']
    : [
        'On a check, this page downloads the whole signed registry and looks in it on this device. No part of your seal is ' +
          'sent, not even a prefix. The part of the link after # never leaves this device.',
        'The company that hosts this page handles your address and keeps request logs, as any host does. They can show that ' +
          'you visited, not which seal you checked.',
      ];
}

function fetchLine(fetched: Fetched): string {
  if (fetched.kind === 'offline') return 'The registry could not be reached.';
  if (fetched.kind === 'status') {
    return fetched.status === 503 || fetched.status === 404
      ? `The registry has no snapshot yet (${fetched.status}).`
      : `The registry answered with an error (${fetched.status}).`;
  }
  return 'The registry’s answer was cut off or too long.';
}

export function sayUpdate(result: UpdateResult): string {
  const kept = ' The copy on this device, if any, was kept as it was.';
  switch (result.kind) {
    case 'saved':
      return `Saved snapshot No. ${result.header.number}, dated ${dateText(result.header.date)}. This device can now check offline.`;
    case 'same':
      return `Already up to date: snapshot No. ${result.header.number}, dated ${dateText(result.header.date)}.`;
    case 'older':
      return (
        `Refused: the registry offered snapshot No. ${result.offered.number}, older than No. ${result.held.number} ` +
        `saved on this device.${kept}`
      );
    case 'differs':
      return `Refused: the registry offered another snapshot No. ${result.held.number} than the one saved here.${kept}`;
    case 'future':
      return `Refused: the snapshot is dated ${dateText(result.offered.date)}, more than a day after this device’s clock.${kept}`;
    case 'bad':
      return `Refused: the snapshot failed verification (${result.code}).${kept}`;
    case 'not-stored':
      return `This browser could not store the snapshot.${kept}`;
    case 'fetch':
      return `${fetchLine(result.fetched)}${kept}`;
  }
}

export function sayRegistered(result: Registered, sealIdText: string): Said {
  if (result.kind === 'count') {
    return {
      title: result.count === 1 ? 'Registered' : 'Collision warning',
      mark: result.count === 1 ? 'note' : 'stop',
      lines:
        result.count === 1
          ? [
              `Seal ${sealIdText} is registered. Its count is 1: only you.`,
              'Do not register it again. Re-check every 3 months and after any news of a weak-RNG wallet bug.',
            ]
          : [
              `Seal ${sealIdText}: its count is ${result.count.toLocaleString('en-US')}.`,
              'If this was a collision report, the earlier owner’s next re-check now shows the alarm.',
              'Otherwise, someone else registered the same seal, or you registered twice. If you registered once, ' +
                'move your funds to a new seed now.',
            ],
    };
  }
  const lines =
    result.kind === 'offline'
      ? ['The registry could not be reached. Trying again is safe: the same registration is counted once.']
      : result.kind === 'broken'
        ? ['The registry’s answer could not be read. Trying again is safe: the same registration is counted once.']
        : result.status === 429
          ? ['The registry is busy (429). Wait a minute, then try again.']
          : result.status === 403
            ? ['The registry refused this registration’s date (403). Check this device’s clock, then try again.']
            : [`The registry refused the registration (${result.status}).`];
  return { title: 'Not registered', mark: 'cannot', lines };
}
