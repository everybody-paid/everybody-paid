/** What the rules of the contract mean for a reader. The contract decides; this only previews and explains. */
import { CaseKind, CaseStatus, type Lot, LotStatus, type Proposal, ProposalStatus, type Snapshot } from './types';

export const BPS = 10_000n;
const part = (amount: bigint, bps: number) => (amount * BigInt(bps)) / BPS;
const min = (a: bigint, b: bigint) => (a < b ? a : b);

export const lotById = (s: Snapshot, id: number) => s.lots.find((l) => l.id === id);
export const completed = (l: Lot) => l.status === LotStatus.Defects || l.status === LotStatus.Closed;
export const running = (l: Lot, now: number) =>
  (l.status === LotStatus.Open || l.status === LotStatus.Applied || l.status === LotStatus.Defects) &&
  !(l.status === LotStatus.Defects && now >= Number(l.defects_end));

export interface Split { net: bigint; holdback: bigint; fromAbove: bigint; fromPayer: bigint }

/** The same arithmetic as contracts/books, for showing who gets what before signing. */
export function split(s: Snapshot, lot: Lot, gross: bigint, now: number): Split {
  const rate = completed(lot) ? Math.floor((lot.terms.rate_bps * (10_000 - lot.terms.first_bps)) / 10_000) : lot.terms.rate_bps;
  const holdback = part(gross, rate);
  let fromAbove = 0n;
  const above = lot.parent == null ? undefined : lotById(s, lot.parent);
  if (above && lot.approved && running(above, now) && !completed(above) && above.terms.certifier === lot.terms.certifier) {
    const cap = part(above.held + above.reserved + above.passed_down, 10_000 - s.terms.min_own_bps) - above.passed_down;
    const room = lot.limit - (lot.from_above - lot.returned_above);
    const passable = min(min(cap, above.held), room);
    fromAbove = min(holdback, passable > 0n ? passable : 0n);
  }
  return { net: gross - holdback, holdback, fromAbove, fromPayer: holdback - fromAbove };
}

export type Role = 'client' | 'payer' | 'payee' | 'certifier' | 'adjudicator' | 'other';

export function rolesOn(s: Snapshot, lot: Lot, me: string | undefined): Role[] {
  if (!me) return [];
  const roles: Role[] = [];
  if (me === s.client) roles.push('client');
  if (me === lot.payer) roles.push('payer');
  if (me === lot.terms.payee) roles.push('payee');
  if (me === lot.terms.certifier) roles.push('certifier');
  if (s.terms.adjudicators.includes(me)) roles.push('adjudicator');
  return roles;
}

export function adjudicatorInCharge(s: Snapshot, contestedAt: bigint, now: number): string | undefined {
  const turn = Math.floor((now - Number(contestedAt)) / Number(s.terms.periods.decide));
  return s.terms.adjudicators[Math.max(0, turn)];
}

export type Action =
  | 'accept' | 'withdraw' | 'approve' | 'pay' | 'report' | 'certify' | 'reject' | 'contest' | 'claim'
  | 'answer' | 'withdrawClaim' | 'decide' | 'decideCompletion' | 'release' | 'refund' | 'offerBelow';

export interface Possible { action: Action; caseId?: number }

/** What this person can sign on this contract right now, the most useful first. */
export function actions(s: Snapshot, lot: Lot, me: string | undefined, now: number): Possible[] {
  const roles = rolesOn(s, lot, me);
  const is = (role: Role) => roles.includes(role);
  const out: Possible[] = [];
  const add = (action: Action, caseId?: number) => out.push({ action, caseId });
  const live = running(lot, now);
  const open = s.cases.filter((c) => c.lot === lot.id && lot.open_cases.includes(c.id));

  if (lot.status === LotStatus.Offered) {
    if (is('payee')) add('accept');
    if (is('payer')) add('withdraw');
  }
  for (const c of open) {
    if (c.kind === CaseKind.Claim) {
      if (c.status === CaseStatus.Waiting && is('payee')) add('answer', c.id);
      if (c.status === CaseStatus.Contested && me === adjudicatorInCharge(s, c.contested_at, now)) add('decide', c.id);
      if (me === (c.by_client ? s.client : lot.payer)) add('withdrawClaim', c.id);
    } else if (me === adjudicatorInCharge(s, c.contested_at, now)) add('decideCompletion', c.id);
  }
  const above = lot.parent == null ? undefined : lotById(s, lot.parent);
  if (is('client') && above && above.approved && !completed(above) && !lot.approved && lot.status < LotStatus.Closed
    && above.terms.certifier === lot.terms.certifier && lot.terms.defects >= above.terms.defects) add('approve');
  if (live && is('payer')) add('pay');
  if (lot.status === LotStatus.Open && is('payee')) add('report');
  if ((lot.status === LotStatus.Open || lot.status === LotStatus.Applied) && is('certifier')) add('certify');
  if (lot.status === LotStatus.Applied && is('certifier')) add('reject');
  if (lot.status === LotStatus.Open && lot.applied_at > 0n && is('payee') && !open.some((c) => c.kind === CaseKind.Completion)) add('contest');
  if (lot.due > 0n) add('release');
  if (live && lot.held > 0n) {
    const mine = open.some((c) => c.kind === CaseKind.Claim && c.by_client === is('client'));
    // Below the top the client reaches only what came down from above, on a lot he approved.
    const client = is('client') && (lot.parent == null || (lot.approved && lot.from_above - lot.returned_above > lot.to_client));
    if ((client || is('payer')) && !mine) add('claim');
    if (is('payee')) add('refund');
  }
  if (live && is('payee') && lot.depth < 3) add('offerBelow');
  return out;
}

export interface Upcoming {
  at: number;
  lot: number;
  code: 'certifySilence' | 'longStop' | 'defectsEnd' | 'answerEnd' | 'decideEnd' | 'sendNow';
  amount: bigint;
}

/** What happens by itself, on which day, and who can still act before it. */
export function calendar(s: Snapshot, now: number): Upcoming[] {
  const out: Upcoming[] = [];
  const { certify, answer, decide } = s.terms.periods;
  const add = (at: bigint | number, lot: number, code: Upcoming['code'], amount: bigint) =>
    amount > 0n && out.push({ at: Number(at), lot, code, amount });
  for (const lot of s.lots) {
    const first = part(lot.held, lot.terms.first_bps);
    add(now, lot.id, 'sendNow', lot.due);
    if (lot.status === LotStatus.Applied && lot.applied_at + certify < lot.terms.long_stop) add(lot.applied_at + certify, lot.id, 'certifySilence', first);
    else if (lot.status === LotStatus.Open || lot.status === LotStatus.Applied) add(lot.terms.long_stop, lot.id, 'longStop', first);
    if (lot.status === LotStatus.Defects) add(lot.defects_end, lot.id, 'defectsEnd', lot.held);
  }
  for (const c of s.cases) {
    if (c.kind !== CaseKind.Claim) continue;
    if (c.status === CaseStatus.Waiting) add(c.opened_at + answer, c.lot, 'answerEnd', c.amount);
    if (c.status === CaseStatus.Contested) add(c.contested_at + decide * BigInt(s.terms.adjudicators.length), c.lot, 'decideEnd', c.amount);
  }
  return out.sort((a, b) => a.at - b.at);
}

export const lastDay = (s: Snapshot, l: Lot) =>
  (completed(l) ? l.completed_at : l.terms.long_stop) + l.terms.defects + s.terms.periods.answer +
  s.terms.periods.decide * BigInt(s.terms.adjudicators.length);

/** Accepted at least one lot: it is their money that a new client could claim. */
export const isCompany = (s: Snapshot, who: string) =>
  s.lots.some((l) => l.terms.payee === who && l.status !== LotStatus.Offered && l.status !== LotStatus.Withdrawn);

export interface Pending {
  proposal: Proposal;
  lot: Lot | undefined;
  /** Until then the change can be refused. Only for a new address. */
  objectUntil: number | undefined;
  runsOut: number;
  can: ('agree' | 'object' | 'execute')[];
}

/** The changes that are still open, and what this person may sign on each. */
export function pending(s: Snapshot, me: string | undefined, now: number): Pending[] {
  const wait = Number(s.terms.periods.object);
  return s.proposals.flatMap((proposal) => {
    const runsOut = Number(proposal.proposed_at) + 2 * wait;
    if (proposal.status !== ProposalStatus.Open || now >= runsOut) return [];
    const { tag, values } = proposal.change;
    const lot = tag === 'Client' ? undefined : lotById(s, Number(values[0]));
    const address = tag === 'Payee' || tag === 'Client';
    const objectUntil = address ? Number(proposal.proposed_at) + wait : undefined;
    const signed = (who: string) => proposal.agreed.includes(who);
    const clientOnLot = !!lot && lot.approved && lot.parent != null;
    const signers = !lot ? [] : tag === 'Payee'
      ? [lot.payer, ...(lot.approved ? [s.client] : [])]
      : [lot.payer, lot.terms.payee, ...(clientOnLot ? [s.client] : [])];
    const maySign = !!me && !signed(me) && (tag === 'Client' ? isCompany(s, me) : signers.includes(me));
    const mayRefuse = !!me && !!objectUntil && now < objectUntil &&
      (tag === 'Payee' ? me === lot?.terms.payee : me === s.client || isCompany(s, me));
    const ready = tag === 'Client'
      ? now >= objectUntil! && proposal.agreed.some((who) => isCompany(s, who))
      : tag === 'Payee' ? now >= objectUntil! && signers.some(signed) : signers.every(signed);
    const can: Pending['can'] = [];
    if (mayRefuse) can.push('object');
    if (maySign) can.push('agree');
    if (me && ready) can.push('execute');
    return [{ proposal, lot, objectUntil, runsOut, can }];
  });
}
