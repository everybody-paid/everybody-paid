// Checks that the service's /v1/sponsor works with smart-account-kit: an account with a passkey and no XLM
// is created, gets test money and pays it out again, and the service pays every fee.
//
// Needs `holdback demo` (or scripts/demo.sh) running and `npm ci` done in app/. Test network only.
// The passkey is made by software here and stands in for a real fingerprint sensor.
//
//   node scripts/passkey_check.mjs [http://127.0.0.1:8787]
import crypto from 'node:crypto';

const load = (path) => import(new URL(`../app/node_modules/${path}`, import.meta.url));
const { SmartAccountKit, MemoryStorage } = await load('smart-account-kit/dist/index.js');
const S = await load('@stellar/stellar-sdk/lib/esm/index.js');

const service = process.argv[2] ?? 'http://127.0.0.1:8787';
const config = await (await fetch(`${service}/v1/config`)).json();
const b64u = (bytes) => Buffer.from(bytes).toString('base64url');

// A software authenticator in the place of Touch ID.
const { publicKey, privateKey } = crypto.generateKeyPairSync('ec', { namedCurve: 'P-256' });
const id = crypto.randomBytes(16);
const spki = publicKey.export({ type: 'spki', format: 'der' });
const point = spki.subarray(-65);
const rpHash = crypto.createHash('sha256').update('localhost').digest();
const clientData = (type, challenge) =>
  Buffer.from(JSON.stringify({ type, challenge, origin: 'http://localhost:8787', crossOrigin: false }));
const webAuthn = {
  async startRegistration({ optionsJSON }) {
    const length = Buffer.alloc(2);
    length.writeUInt16BE(id.length);
    const cose = Buffer.concat([
      Buffer.from('a5010203262001215820', 'hex'), point.subarray(1, 33),
      Buffer.from('225820', 'hex'), point.subarray(33),
    ]);
    const data = Buffer.concat([rpHash, Buffer.from([0x45, 0, 0, 0, 0]), Buffer.alloc(16), length, id, cose]);
    return {
      id: b64u(id), rawId: b64u(id), type: 'public-key', clientExtensionResults: {},
      response: {
        clientDataJSON: b64u(clientData('webauthn.create', optionsJSON.challenge)), attestationObject: b64u(data),
        authenticatorData: b64u(data), publicKey: b64u(spki), publicKeyAlgorithm: -7, transports: ['internal'],
      },
    };
  },
  async startAuthentication({ optionsJSON }) {
    const data = Buffer.concat([rpHash, Buffer.from([0x1d, 0, 0, 0, 1])]);
    const client = clientData('webauthn.get', optionsJSON.challenge);
    const signed = Buffer.concat([data, crypto.createHash('sha256').update(client).digest()]);
    return {
      id: b64u(id), rawId: b64u(id), type: 'public-key', clientExtensionResults: {},
      response: {
        clientDataJSON: b64u(client), authenticatorData: b64u(data),
        signature: b64u(crypto.sign('sha256', signed, privateKey)),
      },
    };
  },
};

const kit = new SmartAccountKit({
  rpcUrl: config.rpc, networkPassphrase: config.passphrase, accountWasmHash: config.account_wasm,
  webauthnVerifierAddress: config.webauthn_verifier, relayerUrl: `${service}/v1/sponsor`,
  storage: new MemoryStorage(), rpId: 'localhost', rpName: 'holdback check',
  allowedOrigins: ['http://localhost:8787'], indexerUrl: false, webAuthn,
});

const fail = (what, result) => {
  console.error(`${what} failed:`, result?.error ?? result);
  process.exit(1);
};

const wallet = await kit.createWallet('holdback', 'site office', { autoSubmit: true });
if (!wallet.submitResult?.success) fail('creating the account', wallet.submitResult);
console.log(`account ${wallet.contractId}, tx ${wallet.submitResult.hash}`);

const funded = await (await fetch(`${service}/v1/demo/fund`, {
  method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ address: wallet.contractId }),
})).json();
if (!funded.success) fail('test money', funded);
console.log(`1,000 test USDC, tx ${funded.hash}`);

const demo = await (await fetch(`${service}/v1/demo`)).json();
const token = await S.contract.Client.from({
  contractId: config.tokens[0].address, networkPassphrase: config.passphrase, rpcUrl: config.rpc,
  publicKey: kit.deployerPublicKey,
});
const paid = await kit.signAndSubmit(
  await token.transfer({ from: wallet.contractId, to: demo.people.electrician, amount: 10_000_000n }),
);
if (!paid.success) fail('paying with the passkey', paid);
console.log(`1.00 paid with one passkey signature, fee from the service, tx ${paid.hash}`);
