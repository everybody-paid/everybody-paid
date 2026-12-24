//! One step of the hostile game: the call, and who the rules allow to have signed it.

use holdback_site::types::{Case, CaseKind, CaseStatus, Change, Lot, LotTerms};
use soroban_sdk::{Address, String};

use crate::{
    hostile::Game,
    hostile_steps::{Step, Who},
    world::*,
};

impl Game {
    pub fn play(&mut self, step: &Step, turn: Who) {
        let lots = self.w.site.site().lots as usize;
        let cases = self.w.site.site().cases as usize;
        let changes = self.w.site.site().changes as usize;
        let lot_id = |i: usize| (i % lots.max(1)) as u32 + 1;
        let case_id = |i: usize| (i % cases.max(1)) as u32 + 1;
        let change_id = |i: usize| (i % changes.max(1)) as u32 + 1;
        let part = |amount: i128, share: u32| amount * i128::from(share) / 10_000;
        let d = doc(&self.w.e, 1);
        let before: std::vec::Vec<i128> = self.keys.iter().map(|k| self.w.balance(k)).collect();
        let client = self.w.site.client();
        let judges = self.w.judges.to_vec();
        let lot = |i: usize| -> Option<Lot> { (lots > 0).then(|| self.w.lot(lot_id(i))) };
        let case = |i: usize| -> Option<Case> { (cases > 0).then(|| self.w.site.case(&case_id(i))) };
        let one = |a: &Address| vec![a.clone()];

        /// Runs `$call`; if it goes through, `$may` are the ones allowed to have signed.
        macro_rules! call {
            ($name:literal, $may:expr, $call:expr) => {
                if let Ok(Ok(_)) = $call {
                    self.went($name, &before, &$may);
                }
            };
        }

        let w = &self.w;
        match *step {
            Step::Offer { parent, payee, certifier, first_bps } => {
                if lots >= 7 {
                    return;
                }
                let above = lot(parent).filter(|_| parent % 4 != 0);
                let payer = above.as_ref().map_or(client.clone(), |l| l.terms.payee.clone());
                let terms = LotTerms {
                    label: String::from_str(&w.e, "works"),
                    payee: self.pick_key(turn, 1 + payee % 3, payee),
                    certifier: self.pick_key(turn, 4, certifier),
                    rate_bps: 500,
                    first_bps,
                    defects: DEFECTS,
                    long_stop: w.now() + 1_000 * DAY,
                    deed: d,
                };
                let parent = above.map(|l| l.id);
                call!("offer_lot", [payer], w.site.try_offer_lot(&parent, &terms));
            }
            Step::Accept { lot: i, payout } => {
                let Some(l) = lot(i) else { return };
                let to = self.pick(turn, &one(&l.terms.payee));
                let to = if payout % 2 == 0 { l.terms.payee.clone() } else { to };
                call!("accept_lot", [l.terms.payee], self.w.site.try_accept_lot(&l.id, &to));
            }
            Step::Withdraw { lot: i } => {
                let Some(l) = lot(i) else { return };
                call!("withdraw_offer", [l.payer], w.site.try_withdraw_offer(&l.id));
            }
            Step::Approve { lot: i } => {
                call!("approve_lot", [client], w.site.try_approve_lot(&lot_id(i), &NO_LIMIT));
            }
            Step::Pay { lot: i, gross } => {
                let Some(l) = lot(i) else { return };
                let number = l.invoices + 1;
                call!("pay_invoice", [l.payer], w.site.try_pay_invoice(&l.id, &number, &gross, &d));
            }
            Step::Apply { lot: i } => {
                let Some(l) = lot(i) else { return };
                call!("apply_completion", [l.terms.payee], w.site.try_apply_completion(&l.id, &d));
            }
            Step::Certify { lot: i } => {
                let Some(l) = lot(i) else { return };
                call!("certify", [l.terms.certifier], w.site.try_certify(&l.id, &d));
            }
            Step::Reject { lot: i } => {
                let Some(l) = lot(i) else { return };
                call!("reject", [l.terms.certifier], w.site.try_reject(&l.id, &d));
            }
            Step::Contest { lot: i } => {
                let Some(l) = lot(i) else { return };
                call!("contest_rejection", [l.terms.payee], w.site.try_contest_rejection(&l.id, &d));
            }
            Step::Judge { case: i, yes } => {
                // half of the time the newest open question about completion, else any case
                let open = (1..=cases as u32).rev().find(|id| {
                    let c = w.site.case(id);
                    c.kind == CaseKind::Completion && c.status == CaseStatus::Contested
                });
                let id = open.filter(|_| i % 2 == 0).unwrap_or(case_id(i));
                call!("decide_completion", judges, w.site.try_decide_completion(&id, &yes, &d));
            }
            Step::Claim { lot: i, by_client, share } => {
                let Some(l) = lot(i) else { return };
                let right = if by_client { client.clone() } else { l.payer.clone() };
                let by = self.pick(turn, &one(&right));
                let may = [client, l.payer.clone()];
                if may.contains(&by) {
                    call!("claim", [by], self.w.site.try_claim(&l.id, &by, &part(l.held, share), &d));
                } else {
                    assert!(self.w.site.try_claim(&l.id, &by, &1, &d).is_err(), "a claim by a stranger");
                }
            }
            Step::Answer { case: i, share } => {
                let Some(c) = case(i) else { return };
                let payee = w.lot(c.lot).terms.payee;
                call!("answer", [payee], w.site.try_answer(&c.id, &part(c.amount, share), &d));
            }
            Step::Unclaim { case: i } => {
                let Some(c) = case(i) else { return };
                let claimant = if c.by_client { client } else { w.lot(c.lot).payer };
                call!("withdraw_claim", [claimant], w.site.try_withdraw_claim(&c.id));
            }
            Step::Decide { case: i, share } => {
                let Some(c) = case(i) else { return };
                call!("decide_claim", judges, w.site.try_decide_claim(&c.id, &part(c.amount, share), &d));
            }
            Step::Refund { lot: i, share } => {
                let Some(l) = lot(i) else { return };
                call!("refund", [l.terms.payee], w.site.try_refund(&l.id, &part(l.held, share), &d));
            }
            Step::Payout { lot: i, to } => {
                let Some(l) = lot(i) else { return };
                call!("set_payout", [l.terms.payee], w.site.try_set_payout(&l.id, &self.keys[to]));
            }
            Step::Release { lot: i } => {
                call!("release", [], w.site.try_release(&lot_id(i)));
            }
            Step::Propose { kind, lot: i, to } => {
                let Some(l) = lot(i) else { return };
                let to = self.keys[to].clone();
                let (change, right) = match kind {
                    0 => (Change::LongStop(l.id, l.terms.long_stop + 30 * DAY), l.terms.payee.clone()),
                    1 => (Change::Certifier(l.id, to), l.payer.clone()),
                    2 => (Change::Payee(l.id, to), judges[turn.any % 2].clone()),
                    _ => (Change::Client(to), judges[turn.any % 2].clone()),
                };
                let by = self.pick(turn, &one(&right));
                let may = if kind < 2 { vec![l.payer, l.terms.payee] } else { judges };
                if may.contains(&by) {
                    call!("propose", [by], self.w.site.try_propose(&by, &change, &d));
                } else {
                    assert!(self.w.site.try_propose(&by, &change, &d).is_err(), "proposed by a stranger");
                }
            }
            Step::Agree { change } | Step::Object { change } => {
                if changes == 0 {
                    return;
                }
                let id = change_id(change);
                let (right, may) = self.concerned(id, matches!(step, Step::Agree { .. }));
                let by = self.pick(turn, &right);
                if matches!(step, Step::Agree { .. }) {
                    if may.contains(&by) {
                        call!("agree", [by], self.w.site.try_agree(&by, &id));
                    } else {
                        assert!(self.w.site.try_agree(&by, &id).is_err(), "agreed by a stranger");
                    }
                } else if may.contains(&by) {
                    call!("object", [by], self.w.site.try_object(&by, &id));
                } else {
                    assert!(self.w.site.try_object(&by, &id).is_err(), "objected to by a stranger");
                }
            }
            Step::Execute { change } => {
                call!("execute", [], w.site.try_execute(&change_id(change)));
            }
            Step::Throw { from, amount } => {
                w.token.transfer(&self.keys[from], &w.site.address, &amount);
                self.stray += amount;
                self.done.insert("thrown");
            }
            Step::Return { to, share } => {
                let amount = part(self.stray, share);
                let by = self.pick(turn, &judges);
                let to_key = self.keys[to].clone();
                // never more than was thrown, whoever asks
                assert!(self.w.site.try_return_stray(&by, &to_key, &(self.stray + 1)).is_err());
                if judges.contains(&by) && amount > 0 {
                    self.entitled.insert(to);
                    self.w.site.return_stray(&by, &to_key, &amount);
                    self.stray -= amount;
                    self.went("return_stray", &before, &[by]);
                } else {
                    assert!(self.w.site.try_return_stray(&by, &to_key, &amount).is_err());
                }
            }
            Step::Wait { days } => w.wait(days * DAY),
        }
    }

    /// Who is usually right to agree or object, and who the rules allow.
    fn concerned(&self, id: u32, agreeing: bool) -> (std::vec::Vec<Address>, std::vec::Vec<Address>) {
        let proposal = self.w.site.proposal(&id);
        let client = self.w.site.client();
        // whoever ever accepted a lot, or was made its payee, is a company of the site
        let companies: std::vec::Vec<Address> = self.companies();
        let parties = |lot: u32| {
            let l = self.w.lot(lot);
            let mut all = vec![l.payer, l.terms.payee];
            if l.approved && l.parent.is_some() {
                all.push(client.clone());
            }
            all
        };
        let may = match (&proposal.change, agreeing) {
            (Change::LongStop(lot, _) | Change::Certifier(lot, _), true) => parties(*lot),
            (Change::Payee(lot, _), true) => {
                let l = self.w.lot(*lot);
                let mut all = vec![l.payer];
                if l.approved {
                    all.push(client.clone());
                }
                all
            }
            (Change::Client(_), true) => companies,
            (Change::Payee(lot, _), false) => vec![self.w.lot(*lot).terms.payee],
            (Change::Client(_), false) => [vec![client.clone()], companies].concat(),
            _ => vec![],
        };
        (may.clone(), may)
    }
}
