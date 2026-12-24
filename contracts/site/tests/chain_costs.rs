//! What one press costs at 8, 16 and 32 companies, on the built wasm, inside the network limits that
//! the test host enforces. Run `contracts/scripts/build.sh` first.

use holdback_site::{error::Error, interface::SiteClient, limits::MAX_SHARES, types::ApplicationRequest};
use soroban_sdk::{testutils::Address as _, Address, BytesN, Vec};

use crate::{costs::SITE_WASM, world::*};

fn request(w: &World, gross: i128, shares: Vec<(u32, BytesN<32>)>) -> ApplicationRequest {
    ApplicationRequest {
        gross,
        least: 0,
        early_fee_bps: 0,
        valid_until: w.now() + 30 * DAY,
        shares,
        left_out: Vec::new(&w.e),
        doc: doc(&w.e, 9),
    }
}

fn report(w: &World, name: &str) {
    let r = w.e.cost_estimate().resources();
    println!(
        "CHAIN {name}: instructions {} memory {} entries_read {} entries_written {} write_bytes {} \
         event_bytes {} fee_stroops {}",
        r.instructions,
        r.mem_bytes,
        r.disk_read_entries + r.memory_read_entries,
        r.write_entries,
        r.write_bytes,
        r.contract_events_size_bytes,
        w.e.cost_estimate().fee().total
    );
}

/// One main contractor and `companies - 1` directly below him, the widest tree.
fn press(companies: u32) -> (World, u32) {
    let mut w = World::new();
    let id = w.e.register(SITE_WASM, (terms(&w.e, &w.client, &w.token.address, &w.judges),));
    w.site = SiteClient::new(&w.e, &id);
    let root = w.open(None, &w.main);
    let mut shares = Vec::new(&w.e);
    for _ in 1..companies {
        let lot = w.open(Some(root), &Address::generate(&w.e));
        let digest = w.site.apply_payment(&lot, &request(&w, 100 * U, Vec::new(&w.e)));
        shares.push_back((lot, digest));
    }
    let top = request(&w, 100_000 * U, shares);
    w.site.apply_payment(&root, &top);
    report(&w, &format!("apply, top of {companies}"));
    (w, root)
}

#[test]
fn one_press_at_8_16_and_32_companies() {
    for companies in [8, 16, MAX_SHARES] {
        let (w, root) = press(companies);
        let digest = w.site.application(&root).digest;
        // The test host's own budget is smaller than a transaction of the network (100 million
        // instructions, and it pays for recording the signatures from it): lifted here, and the
        // figures below are held against the network's limits. testnet plays 32 companies for real.
        w.e.cost_estimate().budget().reset_unlimited();
        w.site.pay_application(&root, &digest);
        let r = w.e.cost_estimate().resources();
        assert!(r.instructions < 400_000_000 && r.mem_bytes < 41_943_040);
        assert!(r.contract_events_size_bytes < 16_384 && r.write_bytes < 132_096 && r.write_entries < 200);
        report(&w, &format!("pay, {companies} companies"));
        w.check();
    }
}

#[test]
fn the_33rd_company_is_refused() {
    let (w, root) = press(MAX_SHARES);
    w.site.return_application(&root, &doc(&w.e, 5));
    let extra = w.open(Some(root), &Address::generate(&w.e));
    let digest = w.site.apply_payment(&extra, &request(&w, 100 * U, Vec::new(&w.e)));
    let mut shares = Vec::new(&w.e);
    for lot in w.site.asking(&root).iter() {
        let digest = if lot == extra { digest.clone() } else { w.site.application(&lot).digest };
        shares.push_back((lot, digest));
    }
    let top = request(&w, 100_000 * U, shares);
    assert_eq!(err(w.site.try_apply_payment(&root, &top)), Error::TooManyShares);
}
