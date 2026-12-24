/** The company account: made with one touch, and the passkeys that may sign for it. */
import { LocalStorageAdapter, SmartAccountKit } from 'smart-account-kit';
import { hex, unhex } from '../i18n/format';
import { client } from './chain';
import { chainConfig, rpId } from './config';
import { b64url, type Signer } from './passkey';

export interface CreatedAccount { account: string; credentialId: string; publicKey: string; tx: string }

export async function createCompanyAccount(personName: string): Promise<CreatedAccount> {
  const config = chainConfig();
  const kit = new SmartAccountKit({
    rpcUrl: config.rpc,
    networkPassphrase: config.passphrase,
    accountWasmHash: config.account_wasm,
    webauthnVerifierAddress: config.webauthn_verifier,
    relayerUrl: `${location.origin}/v1/sponsor`,
    storage: new LocalStorageAdapter(),
    rpId: rpId(),
    rpName: 'Everybody Paid',
    indexerUrl: false,
  });
  const made = await kit.createWallet('Everybody Paid', personName, { autoSubmit: true, authenticatorSelection: { residentKey: 'required' } });
  const result = made.submitResult;
  if (!result?.success) throw new Error(String((result as { error?: { message?: string } })?.error?.message ?? 'account not created'));
  return { account: made.contractId, credentialId: made.credentialId, publicKey: hex(made.publicKey), tx: result.hash };
}

interface Rule { id: number; signers: { tag: string; values: unknown[] }[] }

/** The passkeys that can sign for the account, read from the account itself. */
export async function signersOf(account: string): Promise<Signer[]> {
  const contract = await client(account, 'account');
  const count = Number((await contract.get_context_rules_count!()).result);
  const out: Signer[] = [];
  let found = 0;
  // Removed rules keep their number, so the numbers can run past the count.
  for (let id = 0; found < count && id < count + 40; id += 1) {
    const tx = await contract.get_context_rule!({ context_rule_id: id }).catch(() => undefined);
    const rule = tx && !('error' in (tx.simulation ?? {})) ? (tx.result as Rule) : undefined;
    if (!rule) continue;
    found += 1;
    for (const signer of rule.signers) {
      if (signer.tag !== 'External') continue;
      const [verifier, data] = signer.values as [string, Uint8Array];
      const keyData = typeof data === 'string' ? unhex(data) : new Uint8Array(data);
      out.push({ rule: rule.id ?? id, verifier, keyData, credentialId: b64url(keyData.subarray(65)) });
    }
  }
  return out;
}

/** Arguments of `add_context_rule` for one further passkey: no policy, no expiry, one signer. */
export function ruleFor(publicKey: string, credentialId: string, label: string) {
  const key = unhex(publicKey);
  const id = Uint8Array.from(atob(credentialId.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
  const data = new Uint8Array(key.length + id.length);
  data.set(key);
  data.set(id, key.length);
  return {
    context_type: { tag: 'Default', values: undefined },
    name: label.slice(0, 20) || 'device',
    valid_until: undefined,
    signers: [{ tag: 'External', values: [chainConfig().webauthn_verifier, data] }],
    policies: new Map(),
  };
}
