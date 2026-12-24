/** Mirrors contracts/rules/src/types.rs as the Stellar SDK returns it: numbers above 32 bit are bigint. */

export interface Periods { certify: bigint; answer: bigint; decide: bigint; object: bigint }

export interface Terms {
  title: string;
  client: string;
  token: string;
  deed: Uint8Array;
  adjudicators: string[];
  periods: Periods;
  min_own_bps: number;
  vault: string | null | undefined;
}

export interface LotTerms {
  label: string;
  payee: string;
  certifier: string;
  rate_bps: number;
  first_bps: number;
  defects: bigint;
  long_stop: bigint;
  deed: Uint8Array;
}

export const LotStatus = { Offered: 0, Open: 1, Applied: 2, Defects: 3, Closed: 4, Withdrawn: 5 } as const;

export interface Lot {
  id: number;
  parent: number | null | undefined;
  depth: number;
  payer: string;
  terms: LotTerms;
  payout: string;
  status: number;
  approved: boolean;
  invoices: number;
  applied_at: bigint;
  completed_at: bigint;
  defects_end: bigint;
  held: bigint;
  reserved: bigint;
  due: bigint;
  paid_in: bigint;
  from_above: bigint;
  gains: bigint;
  passed_down: bigint;
  released: bigint;
  awarded: bigint;
  refunded: bigint;
  returned_above: bigint;
  /** The most of the money above that may ever stand behind this lot: set by the client. */
  limit: bigint;
  to_client: bigint;
  open_cases: number[];
}

export const CaseStatus = { Waiting: 0, Contested: 1, Settled: 2, Withdrawn: 3, Lapsed: 4 } as const;
export const CaseKind = { Claim: 0, Completion: 1 } as const;

export interface Case {
  id: number;
  lot: number;
  kind: number;
  status: number;
  by: string;
  amount: bigint;
  awarded: bigint;
  opened_at: bigint;
  contested_at: bigint;
  by_client: boolean;
}

export const ProposalStatus = { Open: 0, Done: 1, Objected: 2, Replaced: 3 } as const;

export interface Proposal {
  id: number;
  change: { tag: 'LongStop' | 'Certifier' | 'Payee' | 'Client' | 'Vault'; values: unknown[] };
  by: string;
  proposed_at: bigint;
  agreed: string[];
  status: number;
}

export interface SiteState { lots: number; cases: number; changes: number; seq: number; tip: Uint8Array; owed: bigint }
export interface Health { in_account: bigint; in_vault: bigint; owed: bigint }

export interface Snapshot {
  address: string;
  terms: Terms;
  client: string;
  state: SiteState;
  health: Health;
  lots: Lot[];
  cases: Case[];
  /** The newest changes somebody has asked for. */
  proposals: Proposal[];
  readAt: number;
}

export interface Entry {
  seq: number;
  at: bigint;
  kind: string;
  lot: number;
  by: string;
  amounts: bigint[];
  doc: string;
  tx?: string;
}
