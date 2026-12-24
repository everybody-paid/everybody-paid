//! What the main calls cost, measured on the built wasm, not on the native code.
//! Run `contracts/scripts/build.sh` first.

use holdback_site::{interface::SiteClient, types::Change};
use soroban_sdk::{testutils::Address as _, Address};

use crate::world::*;

pub const SITE_WASM: &[u8] = include_bytes!("../../../target/contracts/holdback_site.wasm");

/// Limits of one transaction on Stellar, protocol 30, well above what a site needs. Instructions are
/// capped at 100 million on mainnet.
const MAX_INSTRUCTIONS: i64 = 100_000_000;

#[test]
fn costs_of_the_main_calls() {
    let mut w = World::new();
    let id = w.e.register(SITE_WASM, (terms(&w.e, &w.client, &w.token.address, &w.judges),));
    w.site = SiteClient::new(&w.e, &id);
    let report = |name: &str| {
        let r = w.e.cost_estimate().resources();
        println!(
            "COST {name}: instructions {} memory {} read_entries {} write_entries {} write_bytes {}",
            r.instructions,
            r.mem_bytes,
            r.disk_read_entries + r.memory_read_entries,
            r.write_entries,
            r.write_bytes
        );
        assert!(r.instructions < MAX_INSTRUCTIONS, "{name}");
    };
    let d = doc(&w.e, 3);
    let root = w.site.offer_lot(&None, &w.lot_terms(&w.main));
    report("offer_lot");
    w.site.accept_lot(&root, &w.main);
    let below = w.open(Some(root), &w.sub);
    let third = w.open(Some(below), &w.subsub);
    let fourth = w.open(Some(third), &Address::generate(&w.e));
    w.site.pay_invoice(&root, &1, &(1_000 * U), &d);
    report("pay_invoice (top)");
    w.site.pay_invoice(&below, &1, &(600 * U), &d);
    report("pay_invoice (fed from above)");
    w.site.pay_invoice(&third, &1, &(100 * U), &d);
    let _ = fourth;
    w.site.apply_completion(&third, &d);
    report("apply_completion");
    let case = w.site.claim(&third, &w.sub, &U, &d);
    report("claim");
    w.site.answer(&case, &(U / 2), &d);
    report("answer (money goes up)");
    w.site.decide_claim(&case, &0, &d);
    report("decide_claim");
    w.site.certify(&third, &d);
    report("certify and pay");
    w.wait(DEFECTS);
    w.site.release(&third);
    report("release");
    let change = w.site.propose(&w.main, &Change::LongStop(below, LONG_STOP + DAY), &d);
    report("propose");
    let _ = change;
}
