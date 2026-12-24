//! What the sponsor refuses to pay for.

use holdback::{
    api::local_name,
    chain,
    config::{ACCOUNT_WASM, USDC, WEBAUTHN_VERIFIER},
    scval,
    sponsor::{
        policy::{check_auth, check_function, Needs, Rules},
        Rate, CALLS_PER_MINUTE,
    },
    store::Store,
    tx::Key,
};
use stellar_xdr::{
    ContractExecutable, ContractIdPreimage, ContractIdPreimageFromAddress, CreateContractArgsV2, Hash,
    HostFunction, InvokeContractArgs, ScSymbol, ScVal, SorobanAddressCredentials, SorobanAuthorizationEntry,
    SorobanAuthorizedFunction, SorobanAuthorizedInvocation, SorobanCredentials, Uint256,
};

const FACTORY: &str = "CBREOFR5VLZSEIVP5YX6K46UU6EPM6C6OHT672GYNL4Q3MIZQLL7LGFE";
const SITE: &str = "CB6CETZKEJQTPZPOFAVB6ND7JZWAHQYTZ3SP3BCBHIF4KTBXPTGDIPU2";

fn rules() -> Rules {
    Rules {
        factory: FACTORY.into(),
        tokens: vec![USDC.into()],
        account_wasm: ACCOUNT_WASM.into(),
        webauthn_verifier: WEBAUTHN_VERIFIER.into(),
    }
}

fn check(contract: &str, function: &str, args: Vec<ScVal>) -> Result<Needs, String> {
    check_function(&chain::call(contract, function, args).unwrap(), &rules())
}

#[test]
fn only_our_functions_are_paid_for() {
    assert_eq!(check(FACTORY, "open", vec![]), Ok(Needs::Nothing));
    assert!(check(FACTORY, "upgrade", vec![]).is_err());
    assert_eq!(check(SITE, "pay_invoice", vec![]), Ok(Needs::IsSite(SITE.into())));
    for other in ["transfer", "lot", "__constructor", "mint"] {
        assert!(check(SITE, other, vec![]).is_err(), "{other}");
    }
    let from = scval::addr(SITE).unwrap();
    let args = vec![from.clone(), from.clone(), scval::i128v(1)];
    assert_eq!(check(USDC, "transfer", args), Ok(Needs::IsPasskeyAccount(SITE.into())));
    assert!(check(USDC, "approve", vec![from]).is_err());
    let upload = HostFunction::UploadContractWasm(vec![0, 1].try_into().unwrap());
    assert!(check_function(&upload, &rules()).is_err());
}

fn account(wasm: &str, signers: Vec<ScVal>, policies: ScVal) -> HostFunction {
    let preimage = ContractIdPreimage::Address(ContractIdPreimageFromAddress {
        address: scval::address(SITE).unwrap(),
        salt: Uint256([1; 32]),
    });
    let hash: [u8; 32] = hex::decode(wasm).unwrap().try_into().unwrap();
    HostFunction::CreateContractV2(CreateContractArgsV2 {
        contract_id_preimage: preimage,
        executable: ContractExecutable::Wasm(Hash(hash)),
        constructor_args: vec![scval::vec(signers).unwrap(), policies].try_into().unwrap(),
    })
}

fn passkey(verifier: &str) -> ScVal {
    let key = scval::bytes(&[4; 81]).unwrap();
    scval::vec(vec![scval::symbol("External").unwrap(), scval::addr(verifier).unwrap(), key]).unwrap()
}

#[test]
fn only_an_account_with_one_passkey_is_created() {
    let none = || scval::record(vec![]).unwrap();
    let ok = |f: HostFunction| check_function(&f, &rules()).is_ok();
    assert!(ok(account(ACCOUNT_WASM, vec![passkey(WEBAUTHN_VERIFIER)], none())));
    assert!(!ok(account(&"00".repeat(32), vec![passkey(WEBAUTHN_VERIFIER)], none())));
    assert!(!ok(account(ACCOUNT_WASM, vec![passkey(SITE)], none())));
    assert!(!ok(account(ACCOUNT_WASM, vec![passkey(WEBAUTHN_VERIFIER), passkey(WEBAUTHN_VERIFIER)], none())));
    let policy = scval::record(vec![("x", scval::u32v(1))]).unwrap();
    assert!(!ok(account(ACCOUNT_WASM, vec![passkey(WEBAUTHN_VERIFIER)], policy)));
}

#[test]
fn a_device_is_added_with_one_passkey_and_nothing_else() {
    let call = |context: &str, signers: Vec<ScVal>, until: ScVal| {
        let context = scval::vec(vec![scval::symbol(context).unwrap()]).unwrap();
        let name = scval::string("phone").unwrap();
        let args = vec![context, name, until, scval::vec(signers).unwrap(), scval::record(vec![]).unwrap()];
        check(SITE, "add_context_rule", args)
    };
    let ok = Ok(Needs::IsPasskeyAccount(SITE.into()));
    assert_eq!(call("Default", vec![passkey(WEBAUTHN_VERIFIER)], ScVal::Void), ok);
    assert!(call("Default", vec![passkey(SITE)], ScVal::Void).is_err());
    let two = vec![passkey(WEBAUTHN_VERIFIER), passkey(WEBAUTHN_VERIFIER)];
    assert!(call("Default", two, ScVal::Void).is_err());
    assert!(call("Default", vec![passkey(WEBAUTHN_VERIFIER)], scval::u32v(5)).is_err());
    assert!(call("CallContract", vec![passkey(WEBAUTHN_VERIFIER)], ScVal::Void).is_err());
    assert_eq!(check(SITE, "remove_context_rule", vec![scval::u32v(1)]), ok);
    assert!(check(SITE, "add_signer", vec![]).is_err());
}

fn entry(credentials: SorobanCredentials) -> SorobanAuthorizationEntry {
    let call = InvokeContractArgs {
        contract_address: scval::address(USDC).unwrap(),
        function_name: ScSymbol("transfer".try_into().unwrap()),
        args: Default::default(),
    };
    SorobanAuthorizationEntry {
        credentials,
        root_invocation: SorobanAuthorizedInvocation {
            function: SorobanAuthorizedFunction::ContractFn(call),
            sub_invocations: Default::default(),
        },
    }
}

#[test]
fn nothing_may_spend_with_the_sponsors_right() {
    let sponsor = Key::random().unwrap().address;
    let signed_by = |who: &str| {
        entry(SorobanCredentials::Address(SorobanAddressCredentials {
            address: scval::address(who).unwrap(),
            nonce: 1,
            signature_expiration_ledger: 1,
            signature: ScVal::Void,
        }))
    };
    assert!(check_auth(&[], &sponsor).is_ok());
    assert!(check_auth(&[signed_by(SITE)], &sponsor).is_ok());
    assert!(check_auth(&[signed_by(&sponsor)], &sponsor).is_err());
    assert!(check_auth(&[signed_by(SITE), entry(SorobanCredentials::SourceAccount)], &sponsor).is_err());
}

#[test]
fn calls_and_money_are_limited() {
    let mut rate = Rate::default();
    assert!((0..CALLS_PER_MINUTE).all(|_| rate.take("a", 60)));
    assert!(!rate.take("a", 61));
    assert!(rate.take("b", 61));
    assert!(rate.take("a", 120));

    let store = Store::open(":memory:").unwrap();
    assert!(store.spend(1, 60, 100).unwrap());
    assert!(!store.spend(1, 41, 100).unwrap());
    assert!(store.spend(1, 40, 100).unwrap());
    assert!(store.spend(2, 100, 100).unwrap());
}

#[test]
fn only_the_local_name_is_served() {
    assert!(local_name("localhost:8787") && local_name("127.0.0.1"));
    assert!(!local_name("evil.example:8787") && !local_name("localhost.evil.example") && !local_name(""));
}
