import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import { me as meApi, auth } from '../api';
import { forget, keep, kept, Problem, whenSignedOut } from '../api/http';
import type { Me } from '../api/types';
import { dropAllDrafts } from './drafts';
import { go } from './router';

export type Company = Me['companies'][number];

export interface Session {
  /** `undefined` while asking, `null` when signed out. */
  me: Me | null | undefined;
  company: Company | undefined;
  choose: (company: string) => void;
  refresh: () => Promise<Me | null>;
  signOut: () => Promise<void>;
  /** The passkeys of this person that may sign for the chosen company. */
  signing: { account: string; credentialIds: string[] } | undefined;
}

const Context = createContext<Session | null>(null);
export const useSession = () => useContext(Context)!;

export function SessionProvider({ children }: { children: ReactNode }) {
  const [state, set] = useState<Me | null | undefined>(() => kept<Me>('me')?.data);
  const [chosen, setChosen] = useState(() => localStorage.getItem('holdback.company') ?? '');

  const clear = useCallback(() => {
    forget();
    set(null);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const next = await meApi.get();
      // What another person prepared on this device is not his to see.
      const before = localStorage.getItem('holdback.user');
      if (before && before !== next.user.id) {
        await dropAllDrafts();
        for (const key of Object.keys(localStorage)) if (key.startsWith('holdback.flight.') || key === 'holdback.newAccount') localStorage.removeItem(key);
      }
      localStorage.setItem('holdback.user', next.user.id);
      keep('me', next);
      set(next);
      return next;
    } catch (error) {
      if (error instanceof Problem && error.code !== 'network') {
        clear();
        return null;
      }
      // Without a connection the last known person stays on screen.
      const old = kept<Me>('me')?.data ?? null;
      set(old);
      return old;
    }
  }, [clear]);

  useEffect(() => {
    whenSignedOut(clear);
    void refresh();
  }, [refresh, clear]);

  const choose = useCallback((id: string) => {
    localStorage.setItem('holdback.company', id);
    setChosen(id);
  }, []);

  const signOut = useCallback(async () => {
    await auth.logout().catch(() => undefined);
    await dropAllDrafts();
    for (const key of Object.keys(localStorage)) if (key.startsWith('holdback.flight.') || key.startsWith('holdback.seen.') || key === 'holdback.newAccount') localStorage.removeItem(key);
    clear();
    go('/');
  }, [clear]);

  const company = state?.companies.find((c) => c.id === chosen) ?? state?.companies[0];
  const signing = useMemo(() => {
    if (!company?.account) return undefined;
    const credentialIds = state!.passkeys.filter((p) => p.companyId === company.id && p.state === 'active').map((p) => p.credentialId);
    return credentialIds.length ? { account: company.account, credentialIds } : undefined;
  }, [state, company]);

  const value = useMemo(() => ({ me: state, company, choose, refresh, signOut, signing }), [state, company, choose, refresh, signOut, signing]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
}
