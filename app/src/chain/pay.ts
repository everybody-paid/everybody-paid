/** Paying the whole chain (docs/INTERFACES.md, section 2). The contract computes; this reads and sends. */
import type { Application } from '../api/types';
import { client, read } from './chain';
import type { Call } from './send';
import type { Entry } from './types';

/** What one company gets when the application above it is paid. */
export interface Share { lot: number; gross: bigint; holdback: bigint; from_above: bigint; cash: bigint }

/** As recorded on the chain; `sent` is false when the money waits in the receiver's name. */
export interface PaidShare extends Share { sent: boolean; bought: bigint }

export const MAX_COMPANIES = 32;

/** Sites made by an older factory cannot pay a chain; nothing of it is offered there. */
export async function supportsChainPay(site: string): Promise<boolean> {
  const contract = await client(site, 'site');
  return contract.spec.funcs().some((f) => f.name.toString() === 'apply_payment');
}

/** The contract's own figures for a waiting application, a company before the companies below it. */
export async function quote(site: string, lot: number): Promise<Share[]> {
  return read<Share[]>(await client(site, 'site'), 'quote', { lot });
}

/** `chain_paid` carries [number, total], then lot, gross, holdback, from_above, cash, sent, bought for every company. */
export function paidChain(entry: Pick<Entry, 'amounts'>): { number: number; total: bigint; shares: PaidShare[] } {
  const [number = 0n, total = 0n, ...rest] = entry.amounts;
  const shares: PaidShare[] = [];
  for (let i = 0; i + 7 <= rest.length; i += 7) {
    const [lot = 0n, gross = 0n, holdback = 0n, from_above = 0n, cash = 0n, sent = 0n, bought = 0n] = rest.slice(i, i + 7);
    shares.push({ lot: Number(lot), gross, holdback, from_above, cash, sent: sent !== 0n, bought });
  }
  return { number: Number(number), total, shares };
}

const bytes = (digest: string) => Uint8Array.from(digest.match(/../g) ?? [], (b) => parseInt(b, 16));

export interface Request {
  gross: bigint;
  least: bigint;
  earlyFeeBps: number;
  validUntil: number;
  shares: { lot: number; digest: string }[];
  leftOut: number[];
}

export const calls = {
  apply: (site: string, lot: number, r: Request, doc: Uint8Array): Call => ({
    contract: site,
    kind: 'site',
    fn: 'apply_payment',
    args: {
      lot,
      request: {
        gross: r.gross, least: r.least, early_fee_bps: r.earlyFeeBps, valid_until: BigInt(r.validUntil),
        shares: r.shares.map((s) => [s.lot, bytes(s.digest)]), left_out: r.leftOut, doc,
      },
    },
  }),
  withdraw: (site: string, lot: number): Call => ({ contract: site, kind: 'site', fn: 'withdraw_application', args: { lot } }),
  sendBack: (site: string, lot: number, doc: Uint8Array): Call => ({ contract: site, kind: 'site', fn: 'return_application', args: { lot, doc } }),
  pay: (site: string, a: Pick<Application, 'lot' | 'digest'>): Call => ({ contract: site, kind: 'site', fn: 'pay_application', args: { lot: a.lot, digest: bytes(a.digest) } }),
  payEarly: (site: string, a: Pick<Application, 'lot' | 'digest'>, amount: bigint): Call => ({ contract: site, kind: 'site', fn: 'pay_early', args: { lot: a.lot, digest: bytes(a.digest), amount } }),
};

/** Companies in an application and everything it includes. */
export function companiesIn(a: Application, all: Application[]): number {
  return 1 + a.shares.reduce((n, s) => {
    const below = all.find((x) => x.lot === s.lot && x.digest === s.digest);
    return n + (below ? companiesIn(below, all) : 1);
  }, 0);
}

