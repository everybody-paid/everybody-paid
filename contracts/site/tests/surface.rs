//! What the built contracts offer to the world, money that no lot owns, and new versions.

use holdback_factory::{Factory, FactoryClient};
use holdback_site::{error::Error, interface::SiteClient, limits::VERSION};
use soroban_sdk::{Address, BytesN, Vec};

use crate::{costs::SITE_WASM, world::*};

const FACTORY_WASM: &[u8] = include_bytes!("../../../target/contracts/holdback_factory.wasm");

/// The names in the export section of a wasm file, without the ones the toolchain adds.
fn exported(wasm: &[u8]) -> std::vec::Vec<std::string::String> {
    fn number(bytes: &[u8], at: &mut usize) -> usize {
        let (mut value, mut shift) = (0, 0);
        loop {
            let byte = bytes[*at];
            *at += 1;
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte < 0x80 {
                return value;
            }
        }
    }
    let mut at = 8;
    let mut names = std::vec::Vec::new();
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = number(wasm, &mut at);
        let end = at + size;
        if id == 7 {
            for _ in 0..number(wasm, &mut at) {
                let length = number(wasm, &mut at);
                let name = std::str::from_utf8(&wasm[at..at + length]).unwrap();
                at += length;
                let kind = wasm[at];
                at += 1;
                number(wasm, &mut at);
                if kind == 0 && name != "_" {
                    names.push(name.into());
                }
            }
        }
        at = end;
    }
    names.sort();
    names
}

/// The whole surface of a running site. No function takes new code, an owner or a pause: a site runs
/// the code it was opened with for as long as it lives. A new name here needs a line that says who
/// signs it in docs/CONTRACT.md or contracts/VERSIONS.md.
#[test]
fn a_site_offers_these_functions_and_no_other() {
    let mut wanted = [
        "__constructor",
        "accept_lot",
        "agree",
        "answer",
        "application",
        "apply_payment",
        "asking",
        "pay_application",
        "pay_early",
        "quote",
        "return_application",
        "withdraw_application",
        "apply_completion",
        "approve_lot",
        "case",
        "certify",
        "claim",
        "client",
        "contest_rejection",
        "decide_claim",
        "decide_completion",
        "execute",
        "health",
        "last_day",
        "lot",
        "lots",
        "object",
        "offer_lot",
        "pay_invoice",
        "propose",
        "proposal",
        "refund",
        "reject",
        "release",
        "return_stray",
        "set_payout",
        "site",
        "terms",
        "touch",
        "version",
        "withdraw_claim",
        "withdraw_offer",
    ];
    wanted.sort_unstable();
    assert_eq!(exported(SITE_WASM), wanted);
    let factory = ["__constructor", "is_site", "open", "site_wasm", "tokens", "version"];
    assert_eq!(exported(FACTORY_WASM), factory);
}

/// Somebody takes the address for an account number and sends money to it.
#[test]
fn money_sent_straight_to_the_address_can_go_back() {
    let w = World::new();
    let root = w.open(None, &w.main);
    w.pay(root, 1_000 * U);
    w.token.transfer(&w.sub, &w.site.address, &(7 * U));
    let health = w.site.health();
    assert_eq!(health.in_account - health.owed, 7 * U, "shown as such");

    let back = |by: &Address, amount: i128| err(w.site.try_return_stray(by, &w.sub, &amount));
    assert_eq!(back(&w.client, U), Error::NotAParty);
    assert_eq!(back(&w.sub, U), Error::NotAParty);
    // not one unit of what a lot is owed
    assert_eq!(back(&w.judges[0], 7 * U + 1), Error::MoreThanHeld);
    assert_eq!(back(&w.judges[0], 0), Error::BadAmount);
    assert_eq!(err(w.site.try_return_stray(&w.judges[0], &w.site.address, &U)), Error::BadLotTerms);

    let before = w.balance(&w.sub);
    w.site.return_stray(&w.judges[1], &w.sub, &(7 * U));
    assert_eq!(w.e.auths()[0].0, w.judges[1]);
    assert_eq!(w.balance(&w.sub), before + 7 * U);
    w.check();
    assert_eq!(back(&w.judges[0], 1), Error::MoreThanHeld);
}

#[test]
fn return_stray_needs_the_signature() {
    let w = World::new();
    w.token.transfer(&w.sub, &w.site.address, &U);
    w.e.set_auths(&[]);
    assert!(w.site.try_return_stray(&w.judges[0], &w.sub, &U).is_err());
}

/// A new version is a new factory with new code. The sites of the old one keep theirs.
#[test]
fn a_new_factory_leaves_old_sites_alone() {
    let w = World::new();
    let tokens = Vec::from_array(&w.e, [w.token.address.clone()]);
    let code = w.e.deployer().upload_contract_wasm(SITE_WASM);
    let make = || FactoryClient::new(&w.e, &w.e.register(Factory, (code.clone(), tokens.clone())));
    let (old, new) = (make(), make());
    let salt = BytesN::from_array(&w.e, &[7; 32]);
    let terms = terms(&w.e, &w.client, &w.token.address, &w.judges);
    let first = old.open(&salt, &terms);
    let second = new.open(&salt, &terms);
    assert_ne!(first, second);
    assert!(old.is_site(&first) && !old.is_site(&second) && !new.is_site(&first));
    assert_eq!((old.version(), SiteClient::new(&w.e, &first).version()), (VERSION, VERSION));
}
