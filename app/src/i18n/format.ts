/** Amounts, dates and durations in the reader's language and region. */
import { locale } from './index';

export const DECIMALS = 7;
const UNIT = 10n ** BigInt(DECIMALS);

export function money(amount: bigint): string {
  const negative = amount < 0n;
  const abs = negative ? -amount : amount;
  const exact = `${negative ? '-' : ''}${abs / UNIT}.${(abs % UNIT).toString().padStart(DECIMALS, '0')}`;
  // Intl formats a decimal string without rounding it through a float.
  return new Intl.NumberFormat(locale(), { style: 'currency', currency: 'USD', minimumFractionDigits: 2, maximumFractionDigits: 7 })
    .format(exact as unknown as number);
}

/** "1,000.50" or "1.000,50", by language and region, into the smallest unit. `null` if it is not an amount. */
export function parseAmount(input: string): bigint | null {
  const mark = new Intl.NumberFormat(locale()).formatToParts(1.5).find((p) => p.type === 'decimal')?.value ?? '.';
  const group = mark === ',' ? /[.\s'’\u00a0\u202f]/g : /[,\s'’\u00a0\u202f]/g;
  const plain = input.trim().replace(group, '').replace(mark, '.');
  const match = /^(\d{1,11})(?:\.(\d{0,7}))?$/.exec(plain);
  if (!match) return null;
  return BigInt(match[1]!) * UNIT + BigInt((match[2] ?? '').padEnd(DECIMALS, '0') || '0');
}

const when = (seconds: bigint | number) => new Date(Number(seconds) * 1000);

export const date = (seconds: bigint | number) =>
  new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' }).format(when(seconds));

/** With the time of day: for entries, and for a test server whose days last seconds. */
export const dateTime = (seconds: bigint | number) =>
  new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }).format(when(seconds));

export const percent = (bps: number) => new Intl.NumberFormat(locale(), { style: 'percent', maximumFractionDigits: 2 }).format(bps / 10_000);

export const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
export const unhex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));

export async function sha256(data: BufferSource): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', data));
}

/** At most `bytes` bytes of UTF-8, cut between characters exactly as the service cuts, or the two disagree. */
export function cutBytes(text: string, bytes: number): string {
  const encoder = new TextEncoder();
  let out = '';
  for (const segment of text.trim()) {
    if (encoder.encode(out + segment).length > bytes) break;
    out += segment;
  }
  return out;
}
