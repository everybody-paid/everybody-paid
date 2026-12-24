/** Signing in proves a passkey to the service. Kept apart from the chain code, which is loaded later. */
const encode = (buffer: ArrayBuffer) =>
  btoa(String.fromCharCode(...new Uint8Array(buffer))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const decode = (text: string) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));

export async function assertPasskey(challenge: string, credentialId?: string): Promise<Record<string, string>> {
  const { rpId } = await import('../chain/config');
  const got = (await navigator.credentials.get({
    publicKey: {
      challenge: decode(challenge), rpId: rpId(), userVerification: 'required', timeout: 120_000,
      allowCredentials: credentialId ? [{ type: 'public-key', id: decode(credentialId) }] : [],
    },
  })) as PublicKeyCredential;
  const response = got.response as AuthenticatorAssertionResponse;
  return {
    credentialId: got.id,
    clientDataJSON: encode(response.clientDataJSON),
    authenticatorData: encode(response.authenticatorData),
    signature: encode(response.signature),
  };
}
