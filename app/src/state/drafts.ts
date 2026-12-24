/** What a person typed and photographed but has not signed, kept on the device; and what was sent without
 *  an answer yet. The network decides whether something arrived: this only remembers what to ask. */
import { useSyncExternalStore } from 'react';

export interface Draft { values: Record<string, string>; files: File[]; label: string; path: string }

const open = () =>
  new Promise<IDBDatabase>((done, fail) => {
    const request = indexedDB.open('holdback', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('drafts');
    request.onsuccess = () => done(request.result);
    request.onerror = () => fail(request.error);
  });

async function run<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T | undefined> {
  try {
    const db = await open();
    return await new Promise<T>((done, fail) => {
      const tx = db.transaction('drafts', mode);
      const request = work(tx.objectStore('drafts'));
      tx.oncomplete = () => (db.close(), done(request.result));
      tx.onerror = () => fail(tx.error);
    });
  } catch {
    return undefined;
  }
}

const listeners = new Set<() => void>();
let list: (Omit<Draft, 'files'> & { key: string })[] = [];

async function refresh() {
  const keys = (await run('readonly', (s) => s.getAllKeys())) ?? [];
  const values = ((await run('readonly', (s) => s.getAll())) ?? []) as Draft[];
  list = values.map((v, i) => ({ key: String(keys[i]), label: v.label, path: v.path, values: v.values }));
  listeners.forEach((l) => l());
}
void refresh();

export const readDraft = async (key: string) => (await run('readonly', (s) => s.get(key))) as Draft | undefined;
export const saveDraft = async (key: string, draft: Draft) => (await run('readwrite', (s) => s.put(draft, key)), refresh());
export const dropDraft = async (key: string) => (await run('readwrite', (s) => s.delete(key)), refresh());
export const dropAllDrafts = async () => (await run('readwrite', (s) => s.clear()), refresh());
export const useDrafts = () => useSyncExternalStore((l) => (listeners.add(l), () => void listeners.delete(l)), () => list);

export interface Report { method?: 'POST' | 'DELETE'; path: string; body: unknown }

/** A signature on its way. `invoice` lets the network answer without the hash. */
export interface Flight { hash?: string; invoice?: { site: string; lot: number; number: number }; at: number; after?: Report }

const FLIGHT = 'holdback.flight.';
export const flightOf = (key: string): Flight | undefined => {
  const text = localStorage.getItem(FLIGHT + key);
  return text ? (JSON.parse(text) as Flight) : undefined;
};
export const startFlight = (key: string, flight: Flight) => localStorage.setItem(FLIGHT + key, JSON.stringify(flight));
export const endFlight = (key: string) => localStorage.removeItem(FLIGHT + key);
