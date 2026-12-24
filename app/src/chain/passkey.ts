/** Passkeys, and the signature a smart account accepts from one. Every device of a company has its own
 *  context rule on the account, and the signer names that rule. */
import { Address, xdr } from '@stellar/stellar-sdk';
import { computeEntryAuthDigest } from 'smart-account-kit';
import { hex, unhex } from '../i18n/format';
import { chainConfig, rpId } from './config';

export const b64url = (bytes: Uint8Array) =>
  btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
export const fromB64url = (text: string) =>
  Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));

export const passkeysWork = () => !!window.PublicKeyCredential && !!navigator.credentials;

export interface NewPasskey { credentialId: string; publicKey: string }

/** A further passkey of a person, to be added to the company account by a signer. */
export async function createPasskey(name: string, label: string): Promise<NewPasskey> {
  const made = (await navigator.credentials.create({
    publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)),
      rp: { id: rpId(), name: 'Everybody Paid' },
      user: { id: crypto.getRandomValues(new Uint8Array(32)), name: `${name} · ${label}`, displayName: name },
      pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
      authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
      timeout: 120_000,
    },
  })) as PublicKeyCredential;
  const spki = (made.response as AuthenticatorAttestationResponse).getPublicKey();
  if (!spki) throw new Error('no public key');
  const key = await crypto.subtle.importKey('spki', spki, { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify']);
  return { credentialId: made.id, publicKey: hex(new Uint8Array(await crypto.subtle.exportKey('raw', key))) };
}

export interface Assertion { credentialId: string; clientDataJSON: string; authenticatorData: string; signature: string }

export async function assert(challenge: Uint8Array<ArrayBuffer>, credentialId?: string): Promise<Assertion> {
  const got = (await navigator.credentials.get({
    publicKey: {
      challenge,
      rpId: rpId(),
      userVerification: 'required',
      timeout: 120_000,
      allowCredentials: credentialId ? [{ type: 'public-key', id: fromB64url(credentialId) }] : [],
    },
  })) as PublicKeyCredential;
  const response = got.response as AuthenticatorAssertionResponse;
  const encode = (buffer: ArrayBuffer) => b64url(new Uint8Array(buffer));
  return {
    credentialId: got.id,
    clientDataJSON: encode(response.clientDataJSON),
    authenticatorData: encode(response.authenticatorData),
    signature: encode(response.signature),
  };
}

const ORDER = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;

/** WebAuthn gives an ASN.1 signature; the verifier wants r and s of 32 bytes, with s in the lower half. */
export function compact(der: Uint8Array): Uint8Array {
  let at = der[1]! & 0x80 ? 2 + (der[1]! & 0x7f) : 2;
  const integer = () => {
    if (der[at] !== 0x02) throw new Error('bad signature');
    const length = der[at + 1]!;
    const value = BigInt(`0x${hex(der.subarray(at + 2, at + 2 + length))}`);
    at += 2 + length;
    return value;
  };
  const r = integer();
  let s = integer();
  if (s > ORDER / 2n) s = ORDER - s;
  return unhex(r.toString(16).padStart(64, '0') + s.toString(16).padStart(64, '0'));
}

/** The signer as the account stores it: the verifier, and the public key followed by the credential id. */
export interface Signer { rule: number; verifier: string; keyData: Uint8Array; credentialId: string }

const entryOf = (key: string, val: xdr.ScVal) => new xdr.ScMapEntry({ key: xdr.ScVal.scvSymbol(key), val });
const bytes = (value: Uint8Array) => xdr.ScVal.scvBytes(value);

/** A payment calls the site, and the site calls the token: the account wants a rule named for each of these. */
const contexts = (call: { subInvocations: unknown[] }): number =>
  call.subInvocations.reduce<number>((n, sub) => n + contexts(sub as { subInvocations: unknown[] }), 1);

/** Returns a signed copy of one authorization entry of the account. */
export async function signEntry(
  entry: xdr.SorobanAuthorizationEntry, signer: Signer, expiration: number,
): Promise<xdr.SorobanAuthorizationEntry> {
  const copy = xdr.SorobanAuthorizationEntry.fromXdr(entry.toXdr());
  const rules = Array<number>(contexts(copy.rootInvocation)).fill(signer.rule);
  const { authDigest } = computeEntryAuthDigest(chainConfig().passphrase, copy, expiration, rules, 'preimage-v1');
  const answer = await assert(new Uint8Array(authDigest), signer.credentialId);
  const proof = xdr.ScVal.scvMap([
    entryOf('authenticator_data', bytes(fromB64url(answer.authenticatorData))),
    entryOf('client_data', bytes(fromB64url(answer.clientDataJSON))),
    entryOf('signature', bytes(compact(fromB64url(answer.signature)))),
  ]).toXdr();
  const who = xdr.ScVal.scvVec([
    xdr.ScVal.scvSymbol('External'),
    xdr.ScVal.scvAddress(Address.fromString(signer.verifier).toScAddress()),
    bytes(signer.keyData),
  ]);
  const payload = xdr.ScVal.scvMap([
    entryOf('context_rule_ids', xdr.ScVal.scvVec(rules.map((rule) => xdr.ScVal.scvU32(rule)))),
    entryOf('signers', xdr.ScVal.scvMap([new xdr.ScMapEntry({ key: who, val: bytes(proof) })])),
  ]);
  const credentials = copy.credentials;
  if (credentials.type !== 'sorobanCredentialsAddress' && credentials.type !== 'sorobanCredentialsAddressV2') throw new Error('unexpected credentials');
  const inner = credentials.type === 'sorobanCredentialsAddress' ? credentials.address : credentials.addressV2;
  const signed = new xdr.SorobanAddressCredentials({
    address: inner.address, nonce: inner.nonce, signatureExpirationLedger: expiration, signature: payload,
  });
  return new xdr.SorobanAuthorizationEntry({
    rootInvocation: copy.rootInvocation,
    credentials: credentials.type === 'sorobanCredentialsAddress'
      ? xdr.SorobanCredentials.sorobanCredentialsAddress(signed)
      : xdr.SorobanCredentials.sorobanCredentialsAddressV2(signed),
  });
}
