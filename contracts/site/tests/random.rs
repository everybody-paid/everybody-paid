//! Random sequences of calls against the contract itself and a real token. Refused calls are part of
//! the game: whatever is sent, the books and the account must stay right.
//! Properties 1 to 5 of docs/DESIGN.md, section 12.

use holdback_site::types::{Lot, LotStatus};
use proptest::prelude::*;
use soroban_sdk::{testutils::Address as _, Address};

use crate::world::*;

#[derive(Clone, Debug)]
enum Step {
    Offer { parent: usize, first_bps: u32 },
    Pay { lot: usize, gross: i128 },
    Claim { lot: usize, by_client: bool, share: u32 },
    Answer { case: usize, share: u32 },
    Decide { case: usize, share: u32 },
    Withdraw { case: usize },
    Refund { lot: usize, share: u32 },
    Apply { lot: usize },
    Certify { lot: usize },
    Reject { lot: usize },
    Contest { lot: usize },
    Judge { case: usize, yes: bool },
    Release { lot: usize },
    Wait { days: u64 },
}

const LOT: std::ops::Range<usize> = 0usize..12;

fn share() -> impl Strategy<Value = u32> {
    prop_oneof![Just(10_000u32), 0u32..=10_000]
}

/// Everything that can happen without a certificate, a decision of an adjudicator or time passing.
fn quiet_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (LOT, 0u32..=10_000).prop_map(|(parent, first_bps)| Step::Offer { parent, first_bps }),
        8 => (LOT, prop_oneof![1i128..100, 1i128..10_000_000_000]).prop_map(|(lot, gross)| Step::Pay { lot, gross }),
        5 => (LOT, any::<bool>(), share()).prop_map(|(lot, by_client, share)| Step::Claim { lot, by_client, share }),
        4 => (LOT, share()).prop_map(|(case, share)| Step::Answer { case, share }),
        1 => LOT.prop_map(|case| Step::Withdraw { case }),
        2 => (LOT, share()).prop_map(|(lot, share)| Step::Refund { lot, share }),
        1 => LOT.prop_map(|lot| Step::Apply { lot }),
        1 => LOT.prop_map(|lot| Step::Reject { lot }),
        1 => LOT.prop_map(|lot| Step::Contest { lot }),
        2 => LOT.prop_map(|lot| Step::Release { lot }),
    ]
}

/// What lets money become due.
fn rule_step() -> impl Strategy<Value = Step> {
    let days = prop_oneof![1u64..10, 20u64..60, 300u64..500];
    prop_oneof![
        2 => (LOT, share()).prop_map(|(case, share)| Step::Decide { case, share }),
        1 => LOT.prop_map(|lot| Step::Certify { lot }),
        1 => (LOT, any::<bool>()).prop_map(|(case, yes)| Step::Judge { case, yes }),
        2 => days.prop_map(|days| Step::Wait { days }),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![28 => quiet_step(), 6 => rule_step()]
}

struct Game {
    w: World,
    payees: std::vec::Vec<Address>,
}

impl Game {
    fn new() -> Game {
        let w = World::new();
        let payees = vec![w.main.clone()];
        w.open(None, &w.main);
        Game { w, payees }
    }

    fn lots(&self) -> std::vec::Vec<Lot> {
        let count = self.w.site.site().lots;
        (1..=count).map(|id| self.w.lot(id)).collect()
    }

    /// Every call may be refused. What may not happen is that a refused or accepted call breaks the books.
    fn play(&mut self, step: &Step) {
        let w = &self.w;
        let d = doc(&w.e, 1);
        let lots = w.site.site().lots as usize;
        let cases = w.site.site().cases as usize;
        let lot_at = |i: usize| (i % lots) as u32 + 1;
        let case_at = |i: usize| (i % cases.max(1)) as u32 + 1;
        let part = |amount: i128, share: u32| amount * i128::from(share) / 10_000;
        match *step {
            Step::Offer { parent, first_bps } => {
                if lots >= 6 {
                    return;
                }
                let payee = Address::generate(&w.e);
                w.sac.mint(&payee, &(1_000_000 * U));
                let mut terms = w.lot_terms(&payee);
                terms.first_bps = first_bps;
                terms.long_stop = w.now() + 1_000 * DAY;
                if let Ok(Ok(id)) = w.site.try_offer_lot(&Some(lot_at(parent)), &terms) {
                    w.site.accept_lot(&id, &payee);
                    let _ = w.site.try_approve_lot(&id, &NO_LIMIT);
                    self.payees.push(payee);
                }
            }
            Step::Pay { lot, gross } => {
                let id = lot_at(lot);
                let number = w.lot(id).invoices + 1;
                let _ = w.site.try_pay_invoice(&id, &number, &gross, &d);
            }
            Step::Claim { lot, by_client, share } => {
                let lot = w.lot(lot_at(lot));
                let by = if by_client { w.client.clone() } else { lot.payer.clone() };
                let _ = w.site.try_claim(&lot.id, &by, &part(lot.held, share), &d);
            }
            Step::Answer { case, share } => {
                if let Ok(Ok(c)) = w.site.try_case(&case_at(case)) {
                    let _ = w.site.try_answer(&c.id, &part(c.amount, share), &d);
                }
            }
            Step::Decide { case, share } => {
                if let Ok(Ok(c)) = w.site.try_case(&case_at(case)) {
                    let _ = w.site.try_decide_claim(&c.id, &part(c.amount, share), &d);
                }
            }
            Step::Withdraw { case } => {
                let _ = w.site.try_withdraw_claim(&case_at(case));
            }
            Step::Refund { lot, share } => {
                let lot = w.lot(lot_at(lot));
                let _ = w.site.try_refund(&lot.id, &part(lot.held, share), &d);
            }
            Step::Apply { lot } => {
                let _ = w.site.try_apply_completion(&lot_at(lot), &d);
            }
            Step::Certify { lot } => {
                let _ = w.site.try_certify(&lot_at(lot), &d);
            }
            Step::Reject { lot } => {
                let _ = w.site.try_reject(&lot_at(lot), &d);
            }
            Step::Contest { lot } => {
                let _ = w.site.try_contest_rejection(&lot_at(lot), &d);
            }
            Step::Judge { case, yes } => {
                let _ = w.site.try_decide_completion(&case_at(case), &yes, &d);
            }
            Step::Release { lot } => {
                let _ = w.site.try_release(&lot_at(lot));
            }
            Step::Wait { days } => w.wait(days * DAY),
        }
    }

    /// Stored state against the token: the views settle in memory, so money that time has moved but
    /// nobody has written is still the same sum per lot.
    fn check(&self) {
        self.w.check();
        for lot in self.lots() {
            assert!(lot.released <= lot.paid_in + lot.from_above, "property 4");
        }
    }

    /// Property 3: after the last day, one release for each lot leaves nothing held or reserved.
    fn run_out(&self) {
        let w = &self.w;
        let last = self
            .lots()
            .iter()
            .filter(|l| !matches!(l.status, LotStatus::Offered | LotStatus::Withdrawn))
            .map(|l| w.site.last_day(&l.id))
            .max()
            .unwrap_or(0);
        w.wait(last.saturating_sub(w.now()));
        for lot in self.lots() {
            let _ = w.site.try_release(&lot.id);
        }
        for lot in self.lots() {
            assert_eq!((lot.held, lot.reserved, lot.due), (0, 0, 0), "property 3, lot {}", lot.id);
        }
        assert_eq!(w.balance(&w.site.address), 0);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 150, failure_persistence: None, max_shrink_iters: 2_000, ..ProptestConfig::default() })]

    #[test]
    fn any_sequence_keeps_the_money_right(steps in prop::collection::vec(step(), 1..70)) {
        let mut game = Game::new();
        for s in &steps {
            game.play(s);
            game.check();
        }
        game.run_out();
    }

    /// Property 5.
    #[test]
    fn without_certificate_period_or_decision_the_clients_money_stays(
        steps in prop::collection::vec(quiet_step(), 1..70),
    ) {
        let mut game = Game::new();
        for s in &steps {
            game.play(s);
            game.check();
            let w = &game.w;
            let lots = game.lots();
            prop_assert!(lots.iter().all(|l| l.released == 0 && l.due == 0));
            // what the client has put into the account and not got back is still there
            let paid: i128 = lots.iter().filter(|l| l.parent.is_none()).map(|l| l.paid_in).sum();
            prop_assert!(w.balance(&w.site.address) >= paid - given_back_to_client(w, &lots));
        }
    }
}

/// What the client has got back so far: awards on claims he made and refunds on the top lot.
fn given_back_to_client(w: &World, lots: &[Lot]) -> i128 {
    let claimed: i128 =
        (1..=w.site.site().cases).map(|id| w.site.case(&id)).filter(|c| c.by_client).map(|c| c.awarded).sum();
    let refunded: i128 = lots.iter().filter(|l| l.parent.is_none()).map(|l| l.refunded).sum();
    claimed + refunded
}

/// A random test that never gets past the refusals proves nothing. This one says how far the games
/// above get, with the same generator and a fixed seed.
#[test]
fn the_random_games_reach_the_interesting_states() {
    use proptest::{strategy::ValueTree, test_runner::TestRunner};
    let mut runner = TestRunner::deterministic();
    let games = prop::collection::vec(step(), 1..70);
    let (mut calls, mut fed, mut up, mut paid_out, mut awarded, mut closed, mut deepest) =
        (0, 0, 0, 0, 0, 0, 0);
    for _ in 0..150 {
        let steps = games.new_tree(&mut runner).unwrap().current();
        let mut game = Game::new();
        for s in &steps {
            game.play(s);
            calls += 1;
        }
        let lots = game.lots();
        fed += lots.iter().filter(|l| l.from_above > 0).count();
        up += lots.iter().filter(|l| l.returned_above > 0).count();
        paid_out += lots.iter().filter(|l| l.released > 0).count();
        awarded += lots.iter().filter(|l| l.awarded > 0).count();
        closed += lots.iter().filter(|l| l.status == LotStatus::Closed).count();
        deepest = deepest.max(lots.iter().map(|l| l.depth).max().unwrap_or(0));
    }
    println!(
        "REACH calls {calls} lots_fed_from_above {fed} lots_with_money_back_up {up} lots_paid_out {paid_out} \
         lots_with_awards {awarded} lots_closed {closed} deepest {deepest}"
    );
    assert!(fed > 0 && up > 0 && paid_out > 0 && awarded > 0 && closed > 0 && deepest >= 2);
}
