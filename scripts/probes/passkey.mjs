// Probe of 23 December 2026, kept as a starting point for service/ and app/. Not part of the product.
//
// Shows: an account with a passkey and no XLM pays an invoice with one signature, a sponsor pays the fee.
// The passkey is made by software here and stands in for a real fingerprint sensor.
//
// Run in an empty folder: npm i smart-account-kit@0.11.1 @stellar/stellar-sdk@17.5.0
//   SPONSOR=<secret of a funded TESTNET key that holds test USDC> \
//   PROBE=CDHK72R2NRZDLULEC4IDXKNPF3XDU4PZWVEAYNEJ45GX3TILWQOSFMVH \
//   USDC=CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA node passkey.mjs
//
// Never put a real key here. This sponsor has no allow-list and no limits; the service needs both.
import http from 'node:http';import crypto from 'node:crypto';
import {SmartAccountKit,MemoryStorage} from 'smart-account-kit';
import * as S from '@stellar/stellar-sdk';
const RPC='https://soroban-testnet.stellar.org',NET=S.Networks.TESTNET;const rpc=new S.rpc.Server(RPC);
const sponsor=S.Keypair.fromSecret(process.env.SPONSOR);const PROBE=process.env.PROBE,USDC=process.env.USDC;
const b64u=b=>Buffer.from(b).toString('base64url');
const X=o=>{const f=o.xdr;for(const n of ['HostFunction','SorobanAuthorizationEntry'])if(!f[n])throw new Error('no '+n);return f};
const xdr=X(S);
const dec=(T,s)=>T.fromXdr?T.fromXdr(s,'base64'):T.fromXDR(s,'base64');
async function relay({func,auth}){
  const src=await rpc.getAccount(sponsor.publicKey());
  let tx=new S.TransactionBuilder(src,{fee:'1000000',networkPassphrase:NET}).addOperation(S.Operation.invokeHostFunction({func:dec(xdr.HostFunction,func),auth:auth.map(a=>dec(xdr.SorobanAuthorizationEntry,a))})).setTimeout(60).build();
  const sim=await rpc.simulateTransaction(tx);if(sim.error)return{success:false,error:sim.error.slice(0,900),errorCode:'SIMULATION_FAILED'};
  tx=S.rpc.assembleTransaction(tx,sim).build();tx.sign(sponsor);const r=await rpc.sendTransaction(tx);
  const g=await rpc.pollTransaction(r.hash,{attempts:30});return{success:g.status==='SUCCESS',hash:r.hash,status:g.status};
}
const srv=http.createServer((q,r)=>{let b='';q.on('data',d=>b+=d);q.on('end',async()=>{let o;try{o=await relay(JSON.parse(b))}catch(e){o={success:false,error:String(e.stack).slice(0,600)}}console.log('sponsor:',o.success,o.hash||'',o.error||'');r.setHeader('content-type','application/json');r.end(JSON.stringify(o))})});
await new Promise(d=>srv.listen(8797,'127.0.0.1',d));
// software authenticator, stands in for Touch ID in this test only
const {publicKey,privateKey}=crypto.generateKeyPairSync('ec',{namedCurve:'P-256'});const cid=crypto.randomBytes(16);
const spki=publicKey.export({type:'spki',format:'der'}),raw=spki.subarray(-65);
const rpHash=crypto.createHash('sha256').update('localhost').digest();
const cd=(type,ch)=>Buffer.from(JSON.stringify({type,challenge:ch,origin:'http://localhost:8787',crossOrigin:false}));
const webAuthn={
 async startRegistration({optionsJSON:o}){const len=Buffer.alloc(2);len.writeUInt16BE(cid.length);
  const cose=Buffer.concat([Buffer.from('a5010203262001215820','hex'),raw.subarray(1,33),Buffer.from('225820','hex'),raw.subarray(33)]);
  const ad=Buffer.concat([rpHash,Buffer.from([0x45,0,0,0,0]),Buffer.alloc(16),len,cid,cose]);
  return{id:b64u(cid),rawId:b64u(cid),type:'public-key',clientExtensionResults:{},response:{clientDataJSON:b64u(cd('webauthn.create',o.challenge)),attestationObject:b64u(ad),authenticatorData:b64u(ad),publicKey:b64u(spki),publicKeyAlgorithm:-7,transports:['internal']}}},
 async startAuthentication({optionsJSON:o}){const ad=Buffer.concat([rpHash,Buffer.from([0x1d,0,0,0,1])]);const c=cd('webauthn.get',o.challenge);
  const sig=crypto.sign('sha256',Buffer.concat([ad,crypto.createHash('sha256').update(c).digest()]),privateKey);
  return{id:b64u(cid),rawId:b64u(cid),type:'public-key',clientExtensionResults:{},response:{clientDataJSON:b64u(c),authenticatorData:b64u(ad),signature:b64u(sig)}}}};
const kit=new SmartAccountKit({rpcUrl:RPC,networkPassphrase:NET,accountWasmHash:'c514d35ea67eaea9bfc1fb3327854c0c06111bc1ddebd4fe217c504c1004b9e1',webauthnVerifierAddress:'CC7EKIHQP3TN4CARQDND6CEOY2UXLWWC2X5GHTD5NLAT7BG5GPZIOM3F',relayerUrl:'http://127.0.0.1:8797/',storage:new MemoryStorage(),rpId:'localhost',rpName:'probe',allowedOrigins:['http://localhost:8787'],webAuthn});
const w=await kit.createWallet('probe','site office',{autoSubmit:true});console.log('wallet',w.contractId,w.submitResult?.success??w.submitResult);
// give it 100 test USDC from the sponsor's own balance, then pay an invoice of 50 through the probe contract
const send=async(id,fn,args)=>{const a=await rpc.getAccount(sponsor.publicKey());let t=new S.TransactionBuilder(a,{fee:'1000000',networkPassphrase:NET}).addOperation(new S.Contract(id).call(fn,...args)).setTimeout(60).build();t=await rpc.prepareTransaction(t);t.sign(sponsor);const r=await rpc.sendTransaction(t);return (await rpc.pollTransaction(r.hash,{attempts:30})).status};
const ad=a=>new S.Address(a).toScVal(),n=v=>S.nativeToScVal(v,{type:'i128'});
console.log('fund',await send(USDC,'transfer',[ad(sponsor.publicKey()),ad(w.contractId),n(500000000n)]));
const c=await S.contract.Client.from({contractId:PROBE,networkPassphrase:NET,rpcUrl:RPC,publicKey:kit.deployerPublicKey??sponsor.publicKey()});
const tx=await c.pay({payer:w.contractId,payee:sponsor.publicKey(),gross:400000000n});
const r=await kit.signAndSubmit(tx);console.log('pay',r.success,r.hash??r.error);srv.close();process.exit(0);
