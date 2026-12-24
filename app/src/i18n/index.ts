/** Languages: English is in the first download, the others are fetched when chosen. */
import { useSyncExternalStore } from 'react';
import { en, type Key } from './en';

export type { Key };
export type Dictionary = Record<Key, string>;
export const LANGUAGES = { en: 'English', de: 'Deutsch', es: 'Español', tr: 'Türkçe' } as const;
export type Language = keyof typeof LANGUAGES;

const loaders: Record<Exclude<Language, 'en'>, () => Promise<{ default: Dictionary }>> = {
  de: () => import('./de'),
  es: () => import('./es'),
  tr: () => import('./tr'),
};

let language: Language = 'en';
let words: Dictionary = en;
let version = 0;
const listeners = new Set<() => void>();

const isLanguage = (value: string): value is Language => value in LANGUAGES;

export function preferredLanguage(): Language {
  const stored = localStorage.getItem('holdback.language') ?? '';
  if (isLanguage(stored)) return stored;
  const found = navigator.languages.map((l) => l.slice(0, 2)).find(isLanguage);
  return found ?? 'en';
}

export async function setLanguage(next: Language): Promise<void> {
  words = next === 'en' ? en : (await loaders[next]()).default;
  language = next;
  version += 1;
  localStorage.setItem('holdback.language', next);
  document.documentElement.lang = next;
  listeners.forEach((run) => run());
}

export const currentLanguage = () => language;
export const useLanguage = () =>
  useSyncExternalStore((run) => (listeners.add(run), () => void listeners.delete(run)), () => version);

/** The reader's region with the language of the sentences, for numbers and dates. */
export function locale(): string {
  const region = new Intl.Locale(navigator.language).maximize().region;
  return region ? `${language}-${region}` : language;
}

export function t(key: Key, values?: Record<string, string | number>): string {
  let text: string = words[key];
  if (values && typeof values.n === 'number' && text.includes('|')) {
    const [one, other] = text.split('|');
    text = new Intl.PluralRules(language).select(values.n) === 'one' ? one! : other!;
  }
  if (!values) return text;
  return text.replace(/\{(\w+)\}/g, (all, name: string) => {
    const value = values[name];
    return value === undefined ? all : typeof value === 'number' ? new Intl.NumberFormat(locale()).format(value) : value;
  });
}

/** For keys built from a code of the service or the contract; `undefined` if nobody wrote that sentence. */
export const known = (key: string): Key | undefined => (key in en ? (key as Key) : undefined);
