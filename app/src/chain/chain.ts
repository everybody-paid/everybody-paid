/** Reading the contracts directly from the network. No service is needed for any figure on screen. */
import { Account, Address, Contract, contract, rpc, scValToNative, TransactionBuilder, xdr } from '@stellar/stellar-sdk';

import { Problem } from '../api/http';
import { chainConfig } from './config';
import { explain } from './errors';
import type { Case, Health, Lot, Proposal, SiteState, Snapshot, Terms } from './types';

const NULL_SOURCE = 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF';

// The contract client is generated at run time from the code on the chain, so its methods are not typed.
type Method = (args?: Record<string, unknown>, options?: Record<string, unknown>) => Promise<contract.AssembledTransaction<unknown>>;
export type Loose = contract.Client & Record<string, Method>;

export interface Signing {
  publicKey?: string;
  signTransaction?: contract.ClientOptions['signTransaction'];
  signAuthEntry?: contract.ClientOptions['signAuthEntry'];
}

export const server = () => new rpc.Server(chainConfig().rpc);

const specs = new Map<string, Promise<contract.Spec>>();

/** Sites of two factory versions differ, so a site's interface is read once per site; accounts share one. */
export async function client(contractId: string, kind: 'site' | 'factory' | 'account', signing: Signing = {}): Promise<Loose> {
  const options = { contractId, rpcUrl: chainConfig().rpc, networkPassphrase: chainConfig().passphrase, ...signing };
  const key = kind === 'account' ? kind : contractId;
  let spec = specs.get(key);
  if (!spec) {
    spec = contract.Client.from(options).then((c) => c.spec);
    specs.set(key, spec);
    spec.catch(() => specs.delete(key));
  }
  return new contract.Client(await spec, options) as Loose;
}

/** Throws the sentence for a simulation that the contract refused. */
export function checked(tx: contract.AssembledTransaction<unknown>) {
  const simulation = tx.simulation;
  if (simulation && rpc.Api.isSimulationError(simulation)) throw explain(simulation.error);
  return tx;
}

function unwrap<T>(value: unknown): T {
  const result = value as { isErr?: () => boolean; unwrap?: () => T };
  if (typeof result?.isErr === 'function') return result.unwrap!();
  return value as T;
}

export async function read<T>(site: Loose, fn: string, args?: Record<string, unknown>): Promise<T> {
  const tx = checked(await site[fn]!(args));
  return unwrap<T>(tx.result);
}

export async function readSnapshot(address: string): Promise<Snapshot> {
  let site: Loose;
  try {
    site = await client(address, 'site');
  } catch (error) {
    throw explain(error);
  }
  try {
    const [terms, payer, state, health] = await Promise.all([
      read<Terms>(site, 'terms'), read<string>(site, 'client'), read<SiteState>(site, 'site'), read<Health>(site, 'health'),
    ]);
    const lots: Lot[] = [];
    for (let from = 1; from <= state.lots; from += 20) lots.push(...(await read<Lot[]>(site, 'lots', { from, limit: 20 })));
    const ids = Array.from({ length: state.cases }, (_, i) => i + 1);
    const cases = await Promise.all(ids.map((id) => read<Case>(site, 'case_', { case: id })));
    const newest = Array.from({ length: Math.min(state.changes, 20) }, (_, i) => state.changes - i);
    const proposals = await Promise.all(newest.map((id) => read<Proposal>(site, 'proposal', { change: id })));
    return { address, terms, client: payer, state, health, lots, cases, proposals, readAt: Date.now() };
  } catch (error) {
    const refused = explain(error);
    if (/MissingValue|does not exist|not found/i.test(String(error))) throw new Problem('not_found', 'no such site');
    throw refused;
  }
}

/** The exact bytes of the terms as the contract returns them, which the record starts from. */
export async function termsValue(address: string): Promise<xdr.ScVal> {
  const tx = checked(await (await client(address, 'site')).terms!());
  return tx.simulationData.result.retval;
}

export async function balanceOf(token: string, owner: string): Promise<bigint> {
  const source = new Account(NULL_SOURCE, '0');
  const tx = new TransactionBuilder(source, { fee: '100', networkPassphrase: chainConfig().passphrase })
    .addOperation(new Contract(token).call('balance', new Address(owner).toScVal()))
    .setTimeout(30)
    .build();
  const simulation = await server().simulateTransaction(tx);
  if (rpc.Api.isSimulationError(simulation)) return 0n;
  return BigInt(scValToNative(simulation.result!.retval) as bigint);
}

export const tokenAddress = () => chainConfig().tokens[0]!.address;
