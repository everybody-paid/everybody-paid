/** A contract refusal with its number from error.rs, or any other failure, as one plain sentence. */
import { Problem, sentenceOf } from '../api/http';
import { known, t } from '../i18n';

export class Refused extends Error {
  constructor(message: string, readonly code?: number) {
    super(message);
  }
}

export function explain(error: unknown): Refused {
  if (error instanceof Refused) return error;
  if (error instanceof Problem) return new Refused(sentenceOf(error));
  const raw = error instanceof Error ? `${error.name} ${error.message}` : String((error as { message?: unknown })?.message ?? error);
  const code = Number(/Error\(Contract, #(\d+)\)/.exec(raw)?.[1] ?? NaN);
  if (!Number.isNaN(code)) {
    const key = known(`contract.${code}`);
    return new Refused(key ? t(key) : t('contract.other', { code }), code);
  }
  if (/NotAllowedError|AbortError|timed out or was not allowed/i.test(raw)) return new Refused(t('auth.cancelled'));
  if (/underfunded|balance is not sufficient|trustline|resulting balance/i.test(raw)) return new Refused(t('err.no_money'));
  // The person reads one plain sentence; the reason stays in the console for whoever looks into it.
  console.error(raw.slice(0, 600));
  // "Refused by the network" is an answer, not a lost connection.
  if (/failed to fetch|NetworkError|network request|ECONN|Failed to load|TimeoutError/i.test(raw)) return new Refused(t('err.network'));
  return new Refused(t('err.generic'));
}

/** What a page shows for a failed load or action. */
export const say = (error: unknown) => explain(error).message;
