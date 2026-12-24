//! One press pays the whole chain: the sums to the last unit, the rights, and nothing paid twice.

use holdback_site::{error::Error, types::ApplicationRequest};
use soroban_sdk::{testutils::Address as _, vec, Address, Vec};

use crate::world::*;

/// Nine companies on four levels: (index of the company above, gross asked, net it must receive).
const TREE: [(Option<usize>, i128, i128); 9] = [
    (None, 100_000, 38_000),
    (Some(0), 30_000, 17_100),
    (Some(0), 22_000, 12_350),
    (Some(0), 8_000, 5_225),
    (Some(1), 12_000, 7_600),
    (Some(2), 9_000, 5_700),
    (Some(3), 2_500, 2_375),
    (Some(4), 4_000, 3_800),
    (Some(5), 3_000, 2_850),
];

pub struct Nine {
    pub w: World,
    pub who: std::vec::Vec<Address>,
    pub lot: std::vec::Vec<u32>,
}

impl Nine {
    pub fn new() -> Nine {
        let w = World::new();
        let who: std::vec::Vec<Address> = TREE.iter().map(|_| Address::generate(&w.e)).collect();
        let mut lot: std::vec::Vec<u32> = std::vec::Vec::new();
        for (i, (above, ..)) in TREE.iter().enumerate() {
            // every company but the lowest pays somebody early or directly in some test
            w.sac.mint(&who[i], &(100_000 * U));
            lot.push(w.open(above.map(|a| lot[a]), &who[i]));
        }
        Nine { w, who, lot }
    }

    pub fn request(&self, gross: i128, least: i128, below: &[u32]) -> ApplicationRequest {
        let mut shares = Vec::new(&self.w.e);
        for lot in below {
            shares.push_back((*lot, self.w.site.application(lot).digest));
        }
        ApplicationRequest {
            gross,
            least,
            early_fee_bps: 200,
            valid_until: self.w.now() + 30 * DAY,
            shares,
            left_out: Vec::new(&self.w.e),
            doc: doc(&self.w.e, 9),
        }
    }

    fn below(&self, i: usize) -> std::vec::Vec<u32> {
        (0..TREE.len()).filter(|c| TREE[*c].0 == Some(i)).map(|c| self.lot[c]).collect()
    }

    pub fn apply(&self, i: usize) {
        let (_, gross, cash) = TREE[i];
        let request = self.request(gross * U, cash * U, &self.below(i));
        self.w.site.apply_payment(&self.lot[i], &request);
    }

    /// Bottom up: a company signs after the ones below it.
    pub fn apply_all(&self) {
        for i in (0..TREE.len()).rev() {
            self.apply(i);
        }
    }

    pub fn balances(&self) -> std::vec::Vec<i128> {
        self.who.iter().map(|who| self.w.balance(who)).collect()
    }

    pub fn digest(&self, i: usize) -> soroban_sdk::BytesN<32> {
        self.w.site.application(&self.lot[i]).digest
    }
}

#[test]
fn one_press_pays_nine_companies_to_the_last_unit() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let quote = w.site.quote(&n.lot[0]);
    assert_eq!(quote.len(), 9);
    let (before, client) = (n.balances(), w.balance(&w.client));

    let paid = w.site.pay_application(&n.lot[0], &n.digest(0));
    let auths = w.e.auths();
    assert_eq!((auths.len(), &auths[0].0), (1, &w.client), "one signature, the client's");

    assert_eq!((paid.total, paid.waiting.len()), (100_000 * U, 0));
    assert_eq!(client - w.balance(&w.client), 100_000 * U);
    let got: std::vec::Vec<i128> = n.balances().iter().zip(&before).map(|(now, was)| now - was).collect();
    let wanted: std::vec::Vec<i128> = TREE.iter().map(|t| t.2 * U).collect();
    assert_eq!(got, wanted);
    for line in quote.iter() {
        let i = n.lot.iter().position(|l| *l == line.lot).unwrap();
        assert_eq!(line.cash, wanted[i], "the quote is what happens");
    }
    // what arrived and what was kept is what the client paid
    let kept = w.balance(&w.site.address);
    assert_eq!(got.iter().sum::<i128>() + kept, 100_000 * U);
    let held: std::vec::Vec<i128> = n.lot.iter().map(|l| w.lot(*l).held / U).collect();
    assert_eq!(held, [2_000, 900, 650, 275, 400, 300, 125, 200, 150]);
    w.check();

    // the press is consumed, for the whole tree
    assert_eq!(err(w.site.try_pay_application(&n.lot[0], &n.digest(0))), Error::NoApplication);
    assert_eq!(err(w.site.try_pay_application(&n.lot[1], &n.digest(1))), Error::NoApplication);
    assert_eq!(w.lot(n.lot[8]).invoices, 1);
}

#[test]
fn what_was_signed_cannot_change_under_the_payer_and_nobody_is_dropped_silently() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let old = n.digest(0);
    let (main, electric) = (n.lot[0], n.lot[1]);

    // inside the application above: no change, no withdrawal, no payment from the side
    let changed = n.request(30_000 * U, 0, &[n.lot[4]]);
    assert_eq!(err(w.site.try_apply_payment(&electric, &changed)), Error::Included);
    assert_eq!(err(w.site.try_withdraw_application(&electric)), Error::Included);
    let side = w.site.try_pay_invoice(&electric, &1, &(30_000 * U), &doc(&w.e, 3));
    assert_eq!(err(side), Error::Included);

    // a company that waits below is included or left out, never forgotten
    w.site.return_application(&main, &doc(&w.e, 5));
    let forgot = n.request(100_000 * U, 0, &[n.lot[1], n.lot[2]]);
    assert_eq!(err(w.site.try_apply_payment(&main, &forgot)), Error::NotAccounted);
    let mut too_little = n.request(50_000 * U, 0, &[n.lot[1], n.lot[2], n.lot[3]]);
    assert_eq!(err(w.site.try_apply_payment(&main, &too_little)), Error::SharesExceed);
    too_little.gross = 100_000 * U;
    too_little.shares.set(0, (electric, doc(&w.e, 8)));
    assert_eq!(err(w.site.try_apply_payment(&main, &too_little)), Error::ApplicationChanged);

    let other = n.request(110_000 * U, 0, &[n.lot[1], n.lot[2], n.lot[3]]);
    w.site.apply_payment(&main, &other);
    assert_eq!(err(w.site.try_pay_application(&main, &old)), Error::ApplicationChanged);
    n.apply(0);
    // the split changed after signing: nobody gets less than he signed for, and nothing moves
    w.site.certify(&main, &doc(&w.e, 4));
    let before = (w.balance(&w.client), n.balances());
    assert_eq!(err(w.site.try_pay_application(&main, &n.digest(0))), Error::LessThanSigned);
    assert_eq!((w.balance(&w.client), n.balances()), before);
    w.check();
}

#[test]
fn a_receiver_that_cannot_be_paid_holds_up_nobody_else() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let electric = n.lot[1];
    w.sac.set_authorized(&n.who[1], &false);
    let before = n.balances();
    let paid = w.site.pay_application(&n.lot[0], &n.digest(0));
    assert_eq!(paid.waiting, vec![&w.e, electric]);
    assert_eq!((w.lot(electric).due, n.balances()[1]), (17_100 * U, before[1]));
    assert_eq!(n.balances()[4] - before[4], 7_600 * U, "those below the refused one are paid");
    w.check();

    let other = Address::generate(&w.e);
    w.site.set_payout(&electric, &other);
    w.site.release(&electric);
    assert_eq!(w.balance(&other), 17_100 * U);
    w.check();
}

#[test]
fn no_signature_no_payment() {
    let n = Nine::new();
    n.apply_all();
    let digest = n.digest(0);
    n.w.e.set_auths(&[]);
    assert!(n.w.site.try_pay_application(&n.lot[0], &digest).is_err());
    assert!(n.w.site.try_pay_early(&n.lot[1], &digest, &0).is_err());
    assert!(n.w.site.try_return_application(&n.lot[0], &digest).is_err());
    assert!(n.w.site.try_withdraw_application(&n.lot[0]).is_err());
}

#[test]
fn whoever_paid_early_is_paid_when_the_invoice_is() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let electric = n.lot[1];
    let before = n.balances();
    // the main contractor pays the electrician now, 2 percent less
    assert_eq!(w.site.pay_early(&electric, &n.digest(1), &(16_758 * U)), 16_758 * U);
    assert_eq!(w.e.auths()[0].0, n.who[0]);
    assert_eq!(err(w.site.try_pay_early(&electric, &n.digest(1), &(16_758 * U))), Error::Sold);
    assert_eq!(n.balances()[1] - before[1], 16_758 * U);

    w.site.pay_application(&n.lot[0], &n.digest(0));
    let after = n.balances();
    assert_eq!(after[1] - before[1], 16_758 * U, "not paid twice");
    assert_eq!(after[0] - before[0], (38_000 + 17_100 - 16_758) * U);
    w.check();

    // bought, sent back, asked again: it may not shrink, and a payment from the side goes to the buyer
    let trays = n.lot[4];
    w.site.apply_payment(&n.lot[7], &n.request(4_000 * U, 3_800 * U, &[]));
    w.site.apply_payment(&trays, &n.request(12_000 * U, 7_000 * U, &[n.lot[7]]));
    w.site.pay_early(&trays, &w.site.application(&trays).digest, &(6_860 * U));
    assert_eq!(err(w.site.try_withdraw_application(&trays)), Error::Sold);
    w.site.return_application(&trays, &doc(&w.e, 5));
    let less = n.request(12_000 * U, 6_000 * U, &[n.lot[7]]);
    assert_eq!(err(w.site.try_apply_payment(&trays, &less)), Error::Sold);
    let (buyer, payee) = (w.balance(&n.who[1]), w.balance(&n.who[4]));
    let tiny = w.site.try_pay_invoice(&trays, &2, &(100 * U), &doc(&w.e, 3));
    assert_eq!(err(tiny), Error::LessThanSigned);
    let receipt = w.site.pay_invoice(&trays, &2, &(12_000 * U), &doc(&w.e, 3));
    // the buyer is the payer here: what he bought stays with him, the rest of the net leaves him
    assert_eq!(w.balance(&n.who[1]), buyer - receipt.from_payer - (receipt.net - 7_000 * U));
    // and what the invoice gives beyond the 7,000 he bought goes to the payee
    assert_eq!(w.balance(&n.who[4]) - payee, receipt.net - 7_000 * U);
    w.check();
}

#[test]
fn early_payment_signs_the_application_and_the_amount_that_were_shown() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let (main, electric) = (n.lot[0], n.lot[1]);
    let shown = n.digest(1);
    w.site.return_application(&main, &doc(&w.e, 5));
    // the payee puts a far larger application under the signature that is about to come
    w.site.apply_payment(&electric, &n.request(500_000 * U, 475_000 * U, &[n.lot[4]]));
    let before = w.balance(&n.who[0]);
    let late = w.site.try_pay_early(&electric, &shown, &(16_758 * U));
    assert_eq!(err(late), Error::ApplicationChanged);
    let other = w.site.try_pay_early(&electric, &n.digest(1), &(16_758 * U));
    assert_eq!(err(other), Error::ApplicationChanged);
    assert_eq!(w.balance(&n.who[0]), before);
}

#[test]
fn whoever_bought_an_invoice_gets_what_he_bought_and_no_more() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let (main, electric) = (n.lot[0], n.lot[1]);
    // the test host's own budget is smaller than a transaction of the network
    w.e.cost_estimate().budget().reset_unlimited();
    w.site.pay_early(&electric, &n.digest(1), &(16_758 * U));
    w.site.return_application(&main, &doc(&w.e, 5));
    w.site.apply_payment(&electric, &n.request(50_000 * U, 30_000 * U, &[n.lot[4]]));
    w.site.apply_payment(&main, &n.request(200_000 * U, 0, &[n.lot[1], n.lot[2], n.lot[3]]));
    let quote = w.site.quote(&main);
    let cash = |lot: u32| quote.iter().find(|line| line.lot == lot).unwrap().cash;
    let before = n.balances();
    w.site.pay_application(&main, &n.digest(0));
    let after = n.balances();
    assert_eq!(after[1] - before[1], cash(electric) - 17_100 * U, "the payee gets what is beyond the sale");
    assert_eq!(after[0] - before[0], cash(main) + 17_100 * U, "the buyer gets what he bought");
    w.check();
}

#[test]
fn a_share_inside_the_application_above_cannot_be_paid_from_the_side() {
    let n = Nine::new();
    n.apply_all();
    let w = &n.w;
    let side = w.site.try_pay_application(&n.lot[1], &n.digest(1));
    assert_eq!(err(side), Error::Included);
    w.site.pay_application(&n.lot[0], &n.digest(0));
    w.check();
}
