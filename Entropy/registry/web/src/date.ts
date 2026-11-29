// Registry dates: the UTC date as the decimal number YYYYMMDD (core/src/seal/date.rs).

export interface RegistryDate {
  readonly year: number;
  readonly month: number;
  readonly day: number;
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0 ? 29 : 28;
  return month === 4 || month === 6 || month === 9 || month === 11 ? 30 : 31;
}

/** A real Gregorian date of years 1 to 9999, or null. */
export function dateFromNumber(value: number): RegistryDate | null {
  const year = Math.floor(value / 10_000);
  const month = Math.floor(value / 100) % 100;
  const day = value % 100;
  if (year < 1 || year > 9999 || month < 1 || month > 12) return null;
  if (day < 1 || day > daysInMonth(year, month)) return null;
  return { year, month, day };
}

export function dateToNumber(date: RegistryDate): number {
  return date.year * 10_000 + date.month * 100 + date.day;
}

/** The date as YYYY-MM-DD. */
export function dateText(date: RegistryDate): string {
  const pad = (n: number, width: number) => String(n).padStart(width, '0');
  return `${pad(date.year, 4)}-${pad(date.month, 2)}-${pad(date.day, 2)}`;
}

/** The UTC date of a clock's milliseconds. */
export function dateOfClock(ms: number): RegistryDate {
  const now = new Date(ms);
  return { year: now.getUTCFullYear(), month: now.getUTCMonth() + 1, day: now.getUTCDate() };
}

function dayNumber(date: RegistryDate): number {
  const at = new Date(0);
  at.setUTCFullYear(date.year, date.month - 1, date.day);
  return at.getTime() / 86_400_000;
}

/** How many days `date` is before `today`; negative when it is after. */
export function ageInDays(date: RegistryDate, today: RegistryDate): number {
  return dayNumber(today) - dayNumber(date);
}

export const FRESH_DAYS = 30;

export type Freshness = 'Current' | 'Stale' | 'Future';

/** Future when the date is after today, Current up to 30 days old, Stale from day 31 (vectors/kcr.json). */
export function freshness(date: RegistryDate, today: RegistryDate): Freshness {
  const age = ageInDays(date, today);
  if (age < 0) return 'Future';
  return age <= FRESH_DAYS ? 'Current' : 'Stale';
}
