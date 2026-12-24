/** The contract's figures for each company, with the names and trades a reader knows them by. */
import type { PaidShare, Share } from '../chain/pay';
import { lotById } from '../chain/rules';
import type { Snapshot } from '../chain/types';
import type { Drop } from '../ui/Cascade';
import { nameIn } from './actions';

export function drops(s: Snapshot, shares: (Share | PaidShare)[], names: Record<string, string>, me: string | undefined, top: number): Drop[] {
  const depthOfTop = lotById(s, top)?.depth ?? 1;
  // Each company's own part of what is kept: the parts of the companies below that are set aside out of it are
  // theirs, so that what arrives and what is kept add up to the payment on the screen.
  const passed = (parent: number) => shares.reduce((sum, c) => (lotById(s, c.lot)?.parent === parent ? sum + c.from_above : sum), 0n);
  return shares.map((share) => {
    const lot = lotById(s, share.lot);
    return {
      lot: share.lot,
      depth: Math.max(0, (lot?.depth ?? depthOfTop) - depthOfTop),
      name: lot ? nameIn(names, lot.terms.payee) : String(share.lot),
      trade: lot?.terms.label ?? '',
      cash: share.cash,
      holdback: share.holdback - passed(share.lot),
      waiting: 'sent' in share && !share.sent,
      mine: !!me && lot?.terms.payee === me,
    };
  });
}
