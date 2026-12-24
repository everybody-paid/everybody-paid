/** Progress by trade. What was done before the last payment is remembered on this device, so that next month
 *  only the new percentage is typed. */
import { Button } from '@astryxdesign/core/Button';
import type { TradeLine } from '../api/types';
import { t } from '../i18n';
import { money, parseAmount, percent } from '../i18n/format';
import { Icon } from '../ui/Icon';

export interface Work { trade: string; sum: string; done: string; before: number }

export const emptyWork = (): Work => ({ trade: '', sum: '', done: '', before: 0 });

const share = (done: string) => Math.min(100, Math.max(0, Number(done.replace(',', '.')) || 0));

/** What this line asks for now: the contract sum times the progress since the last payment. */
export function lineAmount(w: Work): bigint {
  const sum = parseAmount(w.sum) ?? 0n;
  const points = BigInt(Math.round(Math.max(0, share(w.done) - w.before) * 100));
  return (sum * points) / 10_000n;
}

export const asLines = (work: Work[]): TradeLine[] =>
  work.filter((w) => w.trade.trim() && lineAmount(w) > 0n).map((w) => ({
    trade: w.trade.trim(), contractSum: String(parseAmount(w.sum) ?? 0n), percentDone: share(w.done), amount: String(lineAmount(w)),
  }));

interface Saved { number: number; work: Work[] }
const KEY = 'holdback.work.';

export function loadWork(site: string, lot: number, paid: number): Work[] {
  const text = localStorage.getItem(`${KEY}${site}.${lot}`);
  if (!text) return [emptyWork()];
  const saved = JSON.parse(text) as Saved;
  // Once that application is paid, its progress is the starting point of the next one.
  return saved.number <= paid ? saved.work.map((w) => ({ ...w, before: share(w.done) })) : saved.work;
}

export const saveWork = (site: string, lot: number, number: number, work: Work[]) =>
  localStorage.setItem(`${KEY}${site}.${lot}`, JSON.stringify({ number, work } satisfies Saved));

export function TradeLines({ work, set }: { work: Work[]; set: (next: Work[]) => void }) {
  const change = (i: number, over: Partial<Work>) => set(work.map((w, j) => (j === i ? { ...w, ...over } : w)));
  return (
    <div className="stack">
      {work.map((w, i) => (
        <div className="trade" key={i}>
          <label className="field">
            <span>{t('apply.trade')}</span>
            <input dir="auto" maxLength={80} value={w.trade} onChange={(e) => change(i, { trade: e.target.value })} />
          </label>
          <label className="field">
            <span>{t('apply.sum')}</span>
            <input inputMode="decimal" value={w.sum} onChange={(e) => change(i, { sum: e.target.value })} />
          </label>
          <label className="field">
            <span>{t('apply.done')}</span>
            <input inputMode="decimal" value={w.done} onChange={(e) => change(i, { done: e.target.value })} />
          </label>
          <button type="button" className="linkish" aria-label={t('remove')} disabled={work.length === 1} onClick={() => set(work.filter((_, j) => j !== i))}>×</button>
          <output>
            {w.before > 0 && `${t('apply.before', { done: percent(w.before * 100) })} · `}
            {t('apply.thisTime', { amount: money(lineAmount(w)) })}
          </output>
        </div>
      ))}
      <Button label={t('apply.addTrade')} icon={<Icon name="plus" />} variant="ghost" onClick={() => set([...work, emptyWork()])} />
    </div>
  );
}
