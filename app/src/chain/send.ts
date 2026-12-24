/** One contract call signed by the company's passkey and paid by the service. Nothing is ever sent twice
 *  without the network having said that the first try did not arrive. */
import { xdr } from '@stellar/stellar-sdk';
import { call } from '../api/http';
import { chainRoutes } from '../api';
import { signersOf } from './account';
import { client, checked, server } from './chain';
import { explain, Refused } from './errors';
import { t } from '../i18n';
import { signEntry, type Signer } from './passkey';

export interface Who { account: string; credentialIds: string[] }

export interface Call {
  contract: string;
  kind: 'site' | 'factory' | 'account';
  fn: string;
  args?: Record<string, unknown>;
}

export interface Sent { hash: string; result: unknown }

/** Sent, but no answer yet: the page asks the network before it offers to send again. */
export class Unanswered extends Error {
  constructor(readonly hash?: string) {
    super('unanswered');
  }
}

export type Stage = 'signing' | 'sending';

async function signerFor(who: Who): Promise<Signer> {
  const found = (await signersOf(who.account)).find((s) => who.credentialIds.includes(s.credentialId));
  if (!found) throw new Refused(t('err.no_rule'));
  return found;
}

export async function send(who: Who, request: Call, onStage: (stage: Stage, result?: unknown) => void = () => {}): Promise<Sent> {
  try {
    onStage('signing');
    const [signer, contract] = await Promise.all([signerFor(who), client(request.contract, request.kind)]);
    const tx = checked(await contract[request.fn]!(request.args));
    const operation = tx.built!.operations[0] as { func: xdr.HostFunction };
    const expiration = (await server().getLatestLedger()).sequence + 120;
    const auth: string[] = [];
    for (const entry of tx.simulationData.result.auth) {
      auth.push((await signEntry(entry, signer, expiration)).toXdr('base64'));
    }
    const value = tx.result as { isErr?: () => boolean; unwrap?: () => unknown };
    const result = typeof value?.isErr === 'function' ? value.unwrap!() : value;
    onStage('sending', result);
    const hash = await relay(operation.func.toXdr('base64'), auth);
    return { hash, result };
  } catch (error) {
    if (error instanceof Unanswered) throw error;
    throw explain(error);
  }
}

interface Relayed { success: boolean; hash?: string; status?: string; error?: string; errorCode?: string; contractError?: number }

async function relay(func: string, auth: string[]): Promise<string> {
  let answer: Relayed;
  try {
    answer = await call<Relayed>('POST', '/v1/sponsor', { func, auth });
  } catch (error) {
    // A refusal of the service is an answer; a lost connection is not.
    if ((error as { code?: string }).code === 'network') throw new Unanswered();
    throw error;
  }
  if (answer.success && answer.hash) return answer.hash;
  if (answer.status === 'PENDING' && answer.hash) throw new Unanswered(answer.hash);
  if (answer.contractError) throw explain(`Error(Contract, #${answer.contractError})`);
  // The service could not tell what became of it.
  if (answer.errorCode === 'FAILED') throw new Unanswered(answer.hash);
  if (answer.errorCode === 'SPONSOR_FULL') throw new Refused(t('err.sponsor_full'));
  throw explain(answer.error ?? answer.errorCode ?? 'refused');
}

/** Whether a sent transaction is done, failed, or still unknown. */
export async function fate(hash: string): Promise<'done' | 'failed' | 'unknown'> {
  const known = await chainRoutes.submission(hash).catch(() => undefined);
  if (known && known.state !== 'sent') return known.state;
  const found = await server().getTransaction(hash).catch(() => undefined);
  if (found?.status === 'SUCCESS') return 'done';
  if (found?.status === 'FAILED') return 'failed';
  return 'unknown';
}
