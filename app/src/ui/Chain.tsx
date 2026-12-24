/** The chain of companies with its money. Each figure counts from what this device saw last to what the
 *  account says now, so a payment is seen moving, today or three weeks later. */
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { type Lot, LotStatus, type Snapshot } from '../chain/types';
import { known, t } from '../i18n';
import { money, percent } from '../i18n/format';
import { Link } from '../state/router';
import { Icon } from './Icon';
import { Name } from './parts';

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export function Amount({ value, from }: { value: bigint; from: bigint }) {
  const [shown, set] = useState(from);
  const current = useRef(from);
  useEffect(() => {
    const start = current.current;
    if (start === value || still()) return void set((current.current = value));
    const began = performance.now();
    let frame = 0;
    const step = (now: number) => {
      const p = Math.min(1, (now - began) / 1100);
      const eased = 1 - (1 - p) ** 3;
      current.current = p === 1 ? value : start + ((value - start) * BigInt(Math.round(eased * 1000))) / 1000n;
      // Whole cents while it runs.
      set(p === 1 ? value : (current.current / 100_000n) * 100_000n);
      if (p < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [value]);
  return <span className="num">{money(shown)}</span>;
}

/** What each lot held the last time it was looked at on this device. */
function useSeen(s: Snapshot) {
  const key = `holdback.seen.${s.address}`;
  const [before] = useState<Record<string, string>>(() => JSON.parse(localStorage.getItem(key) ?? '{}') as Record<string, string>);
  const now = useMemo(() => Object.fromEntries(s.lots.map((l) => [String(l.id), String(l.held + l.due)])), [s]);
  const last = useRef(before);
  const changed = new Map<number, bigint>();
  for (const lot of s.lots) {
    const old = before[lot.id];
    const diff = old === undefined ? 0n : lot.held + lot.due - BigInt(old);
    if (diff !== 0n) changed.set(lot.id, diff);
  }
  useEffect(() => {
    last.current = now;
    localStorage.setItem(key, JSON.stringify(now));
  }, [key, now]);
  return { before, changed };
}

export interface ChainProps {
  snapshot: Snapshot;
  /** Company names by account address. */
  names: Record<string, string>;
  href?: (lot: number) => string;
  extra?: ReactNode;
}

export function Chain({ snapshot: s, names, href, extra }: ChainProps) {
  const { before, changed } = useSeen(s);
  const who = (address: string) => names[address] ?? `${address.slice(0, 4)}…${address.slice(-4)}`;
  const total = s.health.in_account;
  const children = (parent: number | undefined) => s.lots.filter((l) => (l.parent ?? undefined) === parent && l.status !== LotStatus.Withdrawn);
  const clientPaid = s.lots.reduce((sum, l) => (l.parent == null ? sum + l.paid_in : sum), 0n);

  const node = (lot: Lot, index: number): ReactNode => {
    const value = lot.held + lot.due;
    const diff = changed.get(lot.id);
    const below = children(lot.id);
    const whole = value + lot.reserved + lot.released;
    const part = (amount: bigint) => `${whole === 0n ? 0 : Number((amount * 1000n) / whole) / 10}%`;
    const status = known(`lot.status.${lot.status}`);
    const body = (
      <>
        <span className="who">
          <b><Name>{who(lot.terms.payee)}</Name></b>
          <small><Name>{lot.terms.label}</Name> · {percent(lot.terms.rate_bps)} · {status && t(status)}</small>
        </span>
        <span className="sum">
          <b><Amount value={value} from={before[lot.id] === undefined ? 0n : BigInt(before[lot.id]!)} /></b>
          <small>{t('chain.held')}</small>
        </span>
        {(lot.released > 0n || lot.reserved > 0n) && (
          <span className="meter" aria-hidden="true">
            <i className="released" style={{ width: part(lot.released) }} />
            <i className="held" style={{ width: part(value) }} />
            <i className="claimed" style={{ width: part(lot.reserved) }} />
          </span>
        )}
        {(lot.released > 0n || lot.reserved > 0n) && (
          <small className="facts">
            {lot.released > 0n && <span>{money(lot.released)} {t('chain.released')}</span>}
            {lot.reserved > 0n && <span className="claimed">{money(lot.reserved)} {t('chain.claimed')}</span>}
          </small>
        )}
        {diff !== undefined && <span className={diff > 0n ? 'moved in' : 'moved out'} key={String(value)}>{diff > 0n ? '+' : ''}{money(diff)}</span>}
      </>
    );
    return (
      <li key={lot.id} className={diff !== undefined ? 'flow' : undefined} style={{ ['--i' as string]: index }}>
        {href ? <Link className="node" to={href(lot.id)}>{body}</Link> : <div className="node">{body}</div>}
        {below.length > 0 && <ul>{below.map(node)}</ul>}
      </li>
    );
  };

  return (
    <div className="chain">
      <div className="top-node">
        <span className="who">
          <b><Name>{who(s.client)}</Name></b>
          <small>{t('chain.paidIn')}</small>
        </span>
        <span className="sum"><b>{money(clientPaid)}</b></span>
      </div>
      <div className="vault">
        <span className="badge"><Icon name="lock" size={22} /></span>
        <small>{t('chain.inAccount')}</small>
        <strong><Amount value={total} from={BigInt(Object.values(before).reduce((a, b) => a + BigInt(b), 0n))} /></strong>
        {extra}
      </div>
      {s.lots.length === 0 ? <p className="muted center">{t('chain.empty')}</p> : <ul className="tree">{children(undefined).map(node)}</ul>}
    </div>
  );
}
