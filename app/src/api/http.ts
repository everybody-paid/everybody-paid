/** The service of docs/INTERFACES.md, section 4. Reads keep their last answer for poor reception. */
import { known, t } from '../i18n';

export class Problem extends Error {
  constructor(readonly code: string, message: string, readonly status = 0, readonly field?: string) {
    super(message);
  }
}

/** One plain sentence for whatever went wrong, never a raw error. */
export function sentenceOf(error: unknown): string {
  if (error instanceof Problem) {
    const key = known(`err.${error.code}`) ?? known(`err.${error.code.toLowerCase()}`);
    return key ? t(key) : error.status >= 400 && error.status < 500 && error.message ? error.message : t('err.generic');
  }
  const name = (error as { name?: string })?.name;
  if (name === 'NotAllowedError' || name === 'AbortError') return t('auth.cancelled');
  return t('err.generic');
}

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

let onSignedOut = () => {};
export const whenSignedOut = (run: () => void) => { onSignedOut = run; };

export async function call<T>(method: Method, path: string, body?: unknown, headers: Record<string, string> = {}): Promise<T> {
  const raw = body instanceof Blob;
  let answer: Response;
  try {
    answer = await fetch(path, {
      method,
      credentials: 'same-origin',
      headers: body === undefined || raw ? headers : { 'content-type': 'application/json', ...headers },
      body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
      signal: AbortSignal.timeout(raw ? 120_000 : path === '/v1/sponsor' ? 90_000 : 20_000),
    });
  } catch {
    throw new Problem('network', 'no answer');
  }
  const isJson = answer.headers.get('content-type')?.includes('json');
  if (!answer.ok) {
    const error = isJson ? ((await answer.json().catch(() => ({}))) as { error?: { code?: string; message?: string; field?: string } }).error : undefined;
    // An answer without our error shape comes from a proxy or a stopped service.
    const problem = new Problem(error?.code ?? (answer.status >= 500 ? 'network' : 'not_found'), error?.message ?? '', answer.status, error?.field);
    if (problem.code === 'sign_in') onSignedOut();
    throw problem;
  }
  if (answer.status === 204) return undefined as T;
  if (!isJson) throw new Problem('network', 'not the service', answer.status);
  return (await answer.json()) as T;
}

const CACHE = 'holdback.cache.';

export interface Kept<T> { data: T; at: number }

export function kept<T>(key: string): Kept<T> | undefined {
  try {
    const text = localStorage.getItem(CACHE + key);
    return text ? (JSON.parse(text, reviveBig) as Kept<T>) : undefined;
  } catch {
    return undefined;
  }
}

export function keep<T>(key: string, data: T): void {
  try {
    localStorage.setItem(CACHE + key, JSON.stringify({ data, at: Date.now() } satisfies Kept<T>, writeBig));
  } catch {
    // Storage full or closed: the page still works online.
  }
}

/** Signing out leaves nothing of a company behind on the device. */
export function forget(): void {
  for (const key of Object.keys(localStorage)) if (key.startsWith(CACHE)) localStorage.removeItem(key);
}

function writeBig(_: string, value: unknown) {
  if (typeof value === 'bigint') return { $n: value.toString() };
  if (value instanceof Uint8Array) return { $b: Array.from(value) };
  return value;
}

function reviveBig(_: string, value: unknown) {
  const v = value as { $n?: string; $b?: number[] } | null;
  if (v && typeof v === 'object' && typeof v.$n === 'string') return BigInt(v.$n);
  if (v && typeof v === 'object' && Array.isArray(v.$b)) return Uint8Array.from(v.$b);
  return value;
}
