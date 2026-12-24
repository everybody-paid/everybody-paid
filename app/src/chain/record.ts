/** The record of a site and its proof: tip(n) = sha256(tip(n-1) || XDR(entry n)), as in contracts/site/src/record.rs.
 *  Recomputed here, so that neither the service nor this app has to be believed. */
import { Address, nativeToScVal, scValToNative, xdr } from '@stellar/stellar-sdk';
import { call } from '../api/http';
import { hex, sha256, unhex } from '../i18n/format';
import { server, termsValue } from './chain';
import type { Entry, Snapshot } from './types';

function entryValue(e: Entry): xdr.ScVal {
  const field = (name: string, val: xdr.ScVal) => new xdr.ScMapEntry({ key: xdr.ScVal.scvSymbol(name), val });
  // Keys in sorted order, as the network stores a struct.
  return xdr.ScVal.scvMap([
    field('amounts', xdr.ScVal.scvVec(e.amounts.map((a) => nativeToScVal(a, { type: 'i128' })))),
    field('at', nativeToScVal(e.at, { type: 'u64' })),
    field('by', new Address(e.by).toScVal()),
    field('doc', xdr.ScVal.scvBytes(unhex(e.doc))),
    field('kind', xdr.ScVal.scvSymbol(e.kind)),
    field('lot', xdr.ScVal.scvU32(e.lot)),
    field('seq', xdr.ScVal.scvU32(e.seq)),
  ]);
}

const join = (a: Uint8Array, b: Uint8Array) => {
  const out = new Uint8Array(a.length + b.length);
  out.set(a);
  out.set(b, a.length);
  return out;
};

export async function computeTip(site: string, terms: xdr.ScVal, entries: Entry[]): Promise<string> {
  let tip = await sha256(join(new Address(site).toScVal().toXdr(), terms.toXdr()));
  for (const entry of entries) tip = await sha256(join(tip, entryValue(entry).toXdr()));
  return hex(tip);
}

/** Events of the last days, straight from the network. */
async function eventEntries(site: string): Promise<Entry[]> {
  const rpc = server();
  const health = await rpc.getHealth();
  const filters = [{ type: 'contract' as const, contractIds: [site] }];
  const out: Entry[] = [];
  let page = await rpc.getEvents({ startLedger: health.oldestLedger + 20, filters, limit: 200 });
  // The network answers one stretch of ledgers at a time; follow the cursor to the newest one.
  for (let i = 0; i < 40; i += 1) {
    for (const event of page.events) {
      const [name, kind, lot] = event.topic.map((v) => scValToNative(v));
      if (name !== 'entry') continue;
      const data = scValToNative(event.value) as { seq: number; at: bigint; by: string; amounts: bigint[]; doc: Uint8Array };
      out.push({ seq: data.seq, at: data.at, by: data.by, amounts: data.amounts, doc: hex(data.doc), kind: String(kind), lot: Number(lot), tx: event.txHash });
    }
    const reached = Number(BigInt(page.cursor.split('-')[0]!) >> 32n);
    if (reached >= page.latestLedger - 2) break;
    page = await rpc.getEvents({ cursor: page.cursor, filters, limit: 200 });
  }
  return out;
}

export interface Record_ {
  entries: Entry[];
  /** Whether the recomputed tip equals the one in the contract. */
  matches: boolean;
  complete: boolean;
}

interface WireEntry extends Omit<Entry, 'at' | 'amounts'> { at: string | number; amounts: (string | number)[] }

async function serviceEntries(site: string): Promise<Entry[]> {
  const body = await call<WireEntry[] | { entries?: WireEntry[]; items?: WireEntry[] }>('GET', `/v1/sites/${site}/entries?after=0`);
  const list = Array.isArray(body) ? body : (body.entries ?? body.items ?? []);
  return list.map((e) => ({ ...e, at: BigInt(e.at), amounts: e.amounts.map(BigInt) }));
}

/** All entries from the service, with the network's recent events as a second source. */
export async function loadRecord(s: Snapshot): Promise<Record_> {
  let entries = await serviceEntries(s.address).catch(() => [] as Entry[]);
  if (entries.length < s.state.seq) {
    const seen = await eventEntries(s.address).catch(() => []);
    const bySeq = new Map([...entries, ...seen].map((e) => [e.seq, e]));
    entries = [...bySeq.values()].sort((a, b) => a.seq - b.seq);
  }
  const complete = entries.length >= s.state.seq && entries.every((e, i) => e.seq === i + 1);
  const upTo = entries.filter((e) => e.seq <= s.state.seq);
  const matches = complete && (await computeTip(s.address, await termsValue(s.address), upTo)) === hex(s.state.tip);
  return { entries, matches, complete };
}
