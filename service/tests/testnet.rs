//! On the real test network, so not part of a plain `cargo test`:
//! `cargo test --profile quick --test testnet -- --ignored`

use std::sync::Arc;

use holdback::{
    chain::{self, Chain},
    config::{Config, ACCOUNT_WASM, USDC, WEBAUTHN_VERIFIER},
    crank,
    demo::{story, Demo},
    follow,
    rpc::Rpc,
    scval,
    sponsor::{now, policy::Rules, Denied, Sponsor},
    store::Store,
    tx::{Key, Refused},
};
use serde_json::json;
use stellar_xdr::{
    ContractExecutable, ContractId, ContractIdPreimage, ContractIdPreimageFromAddress, CreateContractArgsV2,
    Hash, HashIdPreimage, HashIdPreimageContractId, HostFunction, Limits, ScAddress, Uint256, WriteXdr,
};

/// The address the network gives a contract made by `deployer` with `salt`.
fn contract_address(preimage: &ContractIdPreimage) -> String {
    use sha2::Digest;
    let full = HashIdPreimage::ContractId(HashIdPreimageContractId {
        network_id: holdback::tx::network_id(),
        contract_id_preimage: preimage.clone(),
    });
    let hash = sha2::Sha256::digest(full.to_xdr(Limits::none()).unwrap());
    ScAddress::Contract(ContractId(Hash(hash.into()))).to_string()
}

#[tokio::test]
#[ignore = "uses the Stellar test network"]
async fn sponsor_and_test_money_on_testnet() {
    let config = Config::from_env();
    let chain = Chain::new(Rpc::new(&config.rpc).unwrap()).unwrap();
    let store = Arc::new(Store::open(":memory:").unwrap());
    let rules = Rules {
        factory: config.factory.clone(),
        tokens: vec![USDC.into()],
        account_wasm: ACCOUNT_WASM.into(),
        webauthn_verifier: WEBAUTHN_VERIFIER.into(),
    };
    let sponsor = Arc::new(Sponsor::new(chain.clone(), store.clone(), rules).await.unwrap());

    // A passkey account is created and paid for. The key is a stand-in: nobody signs with it here.
    let deployer = Key::random().unwrap();
    chain.rpc.friendbot(&deployer.address).await.unwrap();
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).unwrap();
    let preimage = ContractIdPreimage::Address(ContractIdPreimageFromAddress {
        address: scval::address(&deployer.address).unwrap(),
        salt: Uint256(salt),
    });
    let mut key_data = vec![4u8];
    key_data.extend([7u8; 80]);
    let signer = scval::vec(vec![
        scval::symbol("External").unwrap(),
        scval::addr(WEBAUTHN_VERIFIER).unwrap(),
        scval::bytes(&key_data).unwrap(),
    ])
    .unwrap();
    let wasm: [u8; 32] = hex::decode(ACCOUNT_WASM).unwrap().try_into().unwrap();
    let create = HostFunction::CreateContractV2(CreateContractArgsV2 {
        contract_id_preimage: preimage.clone(),
        executable: ContractExecutable::Wasm(Hash(wasm)),
        constructor_args: vec![scval::vec(vec![signer]).unwrap(), scval::record(vec![]).unwrap()]
            .try_into()
            .unwrap(),
    });
    let sent = sponsor.submit_signed_by(create, &[&deployer]).await.unwrap();
    assert!(sent.success);
    let account = contract_address(&preimage);
    println!("passkey account {account}, tx {}", sent.hash);

    // A transfer out of it passes the sponsor's rules, and the network refuses it for want of a signature.
    let transfer = |from: &str| {
        let args = vec![scval::addr(from).unwrap(), scval::addr(&deployer.address).unwrap(), scval::i128v(1)];
        chain::call(USDC, "transfer", args).unwrap()
    };
    let error = sponsor.submit(transfer(&account), vec![]).await.unwrap_err();
    assert!(error.is::<Refused>(), "{error:#}");
    // Out of any other contract it is not paid for at all.
    let error = sponsor.submit(transfer(WEBAUTHN_VERIFIER), vec![]).await.unwrap_err();
    assert!(error.is::<Denied>(), "{error:#}");
    let foreign = chain::call(WEBAUTHN_VERIFIER, "release", vec![scval::u32v(1)]).unwrap();
    assert!(sponsor.submit(foreign, vec![]).await.unwrap_err().is::<Denied>());

    // The demo's test money reaches a passkey account, once.
    let demo = Demo::set_up(chain.clone(), store.clone(), sponsor.clone()).await.unwrap();
    let tx = demo.fund(&account).await.unwrap();
    println!("1,000 test USDC sent to the account, tx {tx}");
    assert_eq!(chain.balance(USDC, &account).await.unwrap(), 10_000_000_000);
    assert!(demo.fund(&account).await.is_err());

    // Nobody certifies and nobody calls: after the longstop date the crank sends the first part.
    let (site, _) = story::open(&demo, &config.factory).await.unwrap();
    let long_stop = now() + 45;
    let act = |who: &'static str, call: &'static str, mut args: serde_json::Value| {
        args["site"] = json!(site);
        let demo = &demo;
        async move { assert!(demo.act(who, call, &args).await.unwrap().success, "{call}") }
    };
    let terms = json!({
        "label": "painting", "payee": demo.address("main"), "certifier": demo.address("engineer"),
        "rate_bps": 500, "first_bps": 5000, "defects": 60, "long_stop": long_stop, "deed": "11".repeat(32),
    });
    act("client", "offer_lot", json!({"parent": null, "terms": terms})).await;
    act("main", "accept_lot", json!({"lot": 1, "payout": demo.address("main")})).await;
    act("client", "pay_invoice", json!({"lot": 1, "number": 1, "gross": "1000000000"})).await;
    follow::refresh(&chain, &store, &site).await.unwrap();
    assert!(crank::turn(&chain, &sponsor, &store, now())
        .await
        .unwrap()
        .iter()
        .all(|l| !l.starts_with("release")));
    tokio::time::sleep(std::time::Duration::from_secs(long_stop.saturating_sub(now()) + 12)).await;
    let done = crank::turn(&chain, &sponsor, &store, now()).await.unwrap();
    println!("{done:?}");
    assert!(done.iter().any(|line| line.starts_with("release 2.50")), "{done:?}");
    assert_eq!(chain.balance(USDC, &site).await.unwrap(), 25_000_000);
}
