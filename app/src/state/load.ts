import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { keep, kept } from '../api/http';
import { LIVE } from './live';

export interface Loaded<T> {
  data?: T;
  /** When the shown data was read; older than now when the network is gone. */
  at?: number;
  error?: unknown;
  loading: boolean;
  reload: () => Promise<void>;
}

const subscribeOnline = (run: () => void) => {
  addEventListener('online', run);
  addEventListener('offline', run);
  return () => {
    removeEventListener('online', run);
    removeEventListener('offline', run);
  };
};
export const useOnline = () => useSyncExternalStore(subscribeOnline, () => navigator.onLine);

/** Reads, keeps the answer for poor reception, and reads again while the page is visible. */
export function useLoad<T>(key: string | undefined, read: () => Promise<T>, every = 0): Loaded<T> {
  const start = () => {
    const old = key ? kept<T>(key) : undefined;
    return { key, data: old?.data, at: old?.at, error: undefined as unknown, loading: !!key };
  };
  const [state, set] = useState(start);
  const reader = useRef(read);
  reader.current = read;

  const reload = useCallback(async () => {
    if (!key) return;
    try {
      const data = await reader.current();
      keep(key, data);
      set({ key, data, at: Date.now(), error: undefined, loading: false });
    } catch (error) {
      set((s) => ({ ...s, key, error, loading: false }));
    }
  }, [key]);

  useEffect(() => {
    set((s) => (s.key === key ? s : start()));
    void reload();
    const again = () => document.visibilityState === 'visible' && navigator.onLine && void reload();
    addEventListener('online', again);
    addEventListener(LIVE, again);
    const timer = every ? setInterval(again, every) : undefined;
    return () => {
      removeEventListener('online', again);
      removeEventListener(LIVE, again);
      clearInterval(timer);
    };
  }, [key, reload, every]); // eslint-disable-line react-hooks/exhaustive-deps

  const current = state.key === key ? state : start();
  return { data: current.data, at: current.at, error: current.error, loading: current.loading, reload };
}

/** Seconds since 1970, moving once a second. */
export function useNow(): number {
  const [now, set] = useState(() => Math.floor(Date.now() / 1000));
  useEffect(() => {
    const timer = setInterval(() => set(Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}
