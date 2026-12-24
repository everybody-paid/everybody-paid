/** One payment falling through the chain: the number at the top breaks apart, every company's amount runs
 *  down to it, and a smaller part drops into its lock. Figures are the contract's, never made up here. */
import type { ReactNode } from 'react';
import { t } from '../i18n';
import { money } from '../i18n/format';
import { Amount } from './Chain';
import { Icon } from './Icon';
import { Name } from './parts';

export interface Drop {
  lot: number;
  depth: number;
  name: string;
  trade: string;
  cash: bigint;
  holdback: bigint;
  /** The receiver could not be paid: the money waits in their name. */
  waiting?: boolean;
  mine?: boolean;
}

/** `ready`: nothing has moved. `sending`: signed, the network has not answered. `landed`: read from the chain. */
export type Phase = 'ready' | 'sending' | 'landed';

export interface CascadeProps {
  drops: Drop[];
  /** What the payer pays. */
  total?: bigint;
  phase: Phase;
  payer: string;
  /** Under the figure: what happened, with its proof. */
  foot?: ReactNode;
  /** Under the figure, for the payer before anything moves. */
  actions?: ReactNode;
}

export function Cascade({ drops, total, phase, payer, foot, actions }: CascadeProps) {
  const landed = phase === 'landed';
  return (
    <div className={`cascade ${phase}`}>
      <div className="source">
        {landed && (
          <p className="everybody" role="status">
            <i className="bigsign" aria-hidden="true" />
            {t('pay.everybody')}
          </p>
        )}
        <small><Name>{payer}</Name></small>
        {total !== undefined && <strong className="num">{money(total)}</strong>}
        <span className="count">{drops.length === 1 ? t('pay.company') : t('pay.companies', { n: drops.length })}</span>
        {actions}
        {foot && <div className="foot">{foot}</div>}
      </div>
      <ol aria-live="polite">
        {drops.map((d, i) => (
          <li key={d.lot} className={`${d.mine ? 'mine' : ''}${d.waiting ? ' held-back' : ''}`} style={{ ['--i' as string]: i, ['--d' as string]: d.depth }}>
            <span className="who">
              <b><Name>{d.name}</Name></b>
              <small><Name>{d.trade}</Name></small>
            </span>
            <span className="gets">
              <b><Amount key={phase} value={d.cash} from={landed ? 0n : d.cash} /></b>
              {d.holdback > 0n && (
                <small title={t('pay.aside')}><Icon name="lock" size={12} /> {money(d.holdback)}</small>
              )}
              {d.waiting && <small className="bad">{t('chain.waitsInName')}</small>}
            </span>
            {landed && !d.waiting && <span className="arrived" aria-label={t('chain.arrived')}><Icon name="check" size={14} /></span>}
          </li>
        ))}
      </ol>
    </div>
  );
}
