/** The shapes of docs/INTERFACES.md, section 4. Amounts are text in the smallest unit, times unix seconds. */
export type CompanyRole = 'admin' | 'signer' | 'preparer' | 'viewer';

export interface Me {
  user: { id: string; name: string; email: string };
  companies: { id: string; name: string; role: CompanyRole; account: string | null; signer: boolean }[];
  passkeys: { id: string; label: string; credentialId: string; companyId: string; state: string; lastUsed: number | null }[];
  sessions: { id: string; device: string; lastSeen: number; current: boolean }[];
}

export interface CompanyFields {
  name: string; street: string; postcode: string; city: string; country: string; registrationNumber: string; register?: string;
}

export interface Member { userId: string; name: string; email: string; role: CompanyRole; signer: boolean }
export interface Device {
  passkeyId: string; userId: string; label: string; state: 'active' | 'waiting' | 'removed'; ruleId: number | null;
  publicKey: string; credentialId: string; lastUsed: number | null;
}

export interface Company extends CompanyFields {
  id: string;
  account: string | null;
  members: Member[];
  version: number;
  devices: Device[];
}

export interface Periods { certify: number; answer: number; decide: number; object: number }

export interface Party { companyId: string; name: string; account: string | null; roles: string[]; lots?: number[] }

export interface LotBody {
  parentLot: number | null;
  label: string;
  /** A company, or the id of an invitation that is not accepted yet. */
  payeeCompanyId: string;
  certifierCompanyId: string;
  ratePct: number;
  firstPct: number;
  defectsDays: number;
  longStop: number;
  agreementDoc?: string;
}
export interface LotDraft extends Omit<LotBody, 'payeeCompanyId' | 'certifierCompanyId'> {
  id: string;
  version: number;
  payeeCompanyId?: string;
  certifierCompanyId?: string;
  /** Set instead of the company while the invitation is open. */
  payeeInvitationId?: string;
  certifierInvitationId?: string;
}

export interface Project {
  id: string;
  name: string;
  state: 'draft' | 'open';
  site: string | null;
  siteAddress?: string;
  adjudicators?: string[];
  periods?: Periods;
  minOwnPct?: number;
  agreementDoc?: string;
  version?: number;
  parties: Party[];
  drafts?: LotDraft[];
}

export interface Preview {
  lastDay: number;
  steps: { at: number; what: string; whoGets: string; shareBps: number }[];
  warnings: string[];
}

export interface Invitation {
  kind: 'member' | 'contractor' | 'certifier' | 'adjudicator';
  project: string | null;
  from: string;
  role: string;
  emailHint: string;
  expiresAt: number;
  state: string;
}

export interface InboxItem {
  key: string;
  kind: string;
  projectId?: string;
  lot?: number;
  case?: number;
  amount?: string;
  deadline?: number;
  ifNothing?: { code: string; amount?: string; whoGets?: string };
  actions?: string[];
  canSign?: boolean;
}

export interface FileRef { id: string; sha256: string; size: number; type: string; name?: string }
export interface Bundle { doc: string; manifest: string; files: FileRef[]; entry?: { seq: number } | null; seq?: number | null }

export interface Submission { hash: string; fn: string; lot: number | null; by: string; state: 'sent' | 'done' | 'failed'; at: number; error?: string }

/** Progress of one trade in an application for payment. `amount` is what is asked for now. */
export interface TradeLine { trade: string; contractSum: string; percentDone: number; amount: string }

/** An application for payment that a company may see (docs/INTERFACES.md, 4.9). */
export interface Application {
  lot: number;
  number: number;
  gross: string;
  least: string;
  validUntil: number;
  digest: string;
  shares: { lot: number; digest: string }[];
  leftOut: { lot: number; reason: string }[];
  lines: TradeLine[];
  locked: boolean;
  earlyFeeBps: number;
  soldTo: string | null;
  state: string;
}

/** The payment anybody may press on the front page. */
export interface SamplePaid { seq: number; tx: string; at: number; milliseconds?: number; companies: { lot: number; gross: string; holdback: string; from_above: string; cash: string }[]; wallets?: { before: string[]; after: string[] } | null }
export interface SampleState { site: string | null; ready: boolean; spent?: boolean; last: SamplePaid | null }

/** One event of the follower, for a company of the person signed in. */
export interface LiveEvent { projectId: string; lot: number; seq: number; kind: string; role: string; amount?: string }

export interface Page<T> { items: T[]; next: string | null }

export interface Status {
  ok: boolean;
  asOf: number;
  network: { ok: boolean; ledgerAgeSeconds: number };
  follower: { lag: number };
  mail: { waiting: number; failed: number };
  sponsor: { ok: boolean };
  backup: { lastAt: number | null; restoreTestedAt: number | null };
}
