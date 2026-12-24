//! What each entry of the record does to the rebuilt site. The arithmetic is the same crate the
//! contract uses, the decisions are made from the events alone.

use holdback_books::{Book, Freed};
use holdback_site::types::{
    Case, CaseKind, CaseStatus, Change, Entry, Lot, LotStatus, Proposal, ProposalStatus,
};
use soroban_sdk::{vec, xdr::ToXdr, Address, BytesN, Env, Symbol, Vec};

use crate::replay::Replay;

fn book(lot: &mut Lot, f: impl FnOnce(&mut Book)) {
    let mut b = holdback_site_book(lot);
    f(&mut b);
    assert!(b.balances(), "lot {} does not balance in the replay", lot.id);
    lot.held = b.held;
    lot.reserved = b.reserved;
    lot.due = b.due;
    lot.paid_in = b.paid_in;
    lot.from_above = b.from_above;
    lot.returned_above = b.returned_above;
    lot.passed_down = b.passed_down;
    lot.released = b.released;
    lot.awarded = b.awarded;
    lot.refunded = b.refunded;
}

fn holdback_site_book(lot: &Lot) -> Book {
    Book {
        held: lot.held,
        reserved: lot.reserved,
        due: lot.due,
        paid_in: lot.paid_in,
        from_above: lot.from_above,
        returned_above: lot.returned_above,
        passed_down: lot.passed_down,
        released: lot.released,
        awarded: lot.awarded,
        refunded: lot.refunded,
    }
}

fn kind_of(change: &Change) -> (u32, u32) {
    match change {
        Change::LongStop(id, _) => (0, *id),
        Change::Certifier(id, _) => (1, *id),
        Change::Payee(id, _) => (2, *id),
        Change::Client(_) => (3, 0),
        Change::Vault(id, _) => (4, *id),
    }
}

fn open(case: &Case) -> bool {
    matches!(case.status, CaseStatus::Waiting | CaseStatus::Contested)
}

fn close(lot: &mut Lot, case: &mut Case, status: CaseStatus) {
    case.status = status;
    if let Some(at) = lot.open_cases.first_index_of(case.id) {
        lot.open_cases.remove(at);
    }
}

impl Replay {
    pub fn payer(&self, id: u32) -> Address {
        match self.lots[&id].parent {
            None => self.client.clone().unwrap(),
            Some(parent) => self.lots[&parent].terms.payee.clone(),
        }
    }

    /// The first part becomes due, the defects period starts, questions about completion are answered.
    fn complete(&mut self, id: u32, at: u64) {
        let lot = self.lots.get_mut(&id).unwrap();
        let first_bps = lot.terms.first_bps;
        book(lot, |b| {
            b.complete(first_bps).unwrap();
        });
        lot.completed_at = at;
        lot.defects_end = at.saturating_add(lot.terms.defects);
        lot.status = LotStatus::Defects;
        for case in self.cases.values_mut() {
            if case.lot == id && case.kind == CaseKind::Completion && open(case) {
                close(lot, case, CaseStatus::Settled);
            }
        }
    }

    /// Money of a claim that ends without an award.
    fn free(&mut self, case: u32, amount: i128, now: u64) {
        let case = self.cases[&case].clone();
        let lot = self.lots.get_mut(&case.lot).unwrap();
        let state = if !matches!(lot.status, LotStatus::Defects | LotStatus::Closed) {
            Freed::NotCompleted
        } else if now >= lot.defects_end {
            Freed::Over
        } else if case.before_completion {
            Freed::ClaimedBeforeCompletion { first_bps: lot.terms.first_bps }
        } else {
            Freed::ClaimedAfterCompletion
        };
        book(lot, |b| b.free(amount, state).unwrap());
    }

    fn close_case(&mut self, id: u32, status: CaseStatus) {
        let case = self.cases.get_mut(&id).unwrap();
        close(self.lots.get_mut(&case.lot).unwrap(), case, status);
    }

    pub fn entry(&mut self, e: &Env, site: &Address, entry: &Entry) {
        let id = entry.lot;
        let a = |i: u32| entry.amounts.get_unchecked(i);
        let n = |i: u32| u32::try_from(entry.amounts.get_unchecked(i)).unwrap();
        let is = |name: &str| entry.kind == Symbol::new(e, name);
        if is("opened") {
        } else if is("lot_offered") {
            let offer = self.offer.take().expect("no offer event");
            let depth = offer.parent.map_or(0, |p| self.lots[&p].depth + 1);
            let lot = Lot {
                id,
                parent: offer.parent,
                depth,
                payer: entry.by.clone(),
                payout: offer.terms.payee.clone(),
                status: LotStatus::Offered,
                approved: offer.parent.is_none(),
                invoices: 0,
                applied_at: 0,
                completed_at: 0,
                defects_end: 0,
                held: 0,
                reserved: 0,
                due: 0,
                paid_in: 0,
                from_above: 0,
                gains: 0,
                passed_down: 0,
                released: 0,
                awarded: 0,
                refunded: 0,
                returned_above: 0,
                shares: 0,
                limit: 0,
                to_client: 0,
                open_cases: Vec::new(e),
                terms: offer.terms,
            };
            self.lots.insert(id, lot);
        } else if is("offer_withdrawn") {
            self.lots.get_mut(&id).unwrap().status = LotStatus::Withdrawn;
        } else if is("lot_accepted") {
            let lot = self.lots.get_mut(&id).unwrap();
            lot.payout = self.payout.take().expect("no payout event");
            lot.status = LotStatus::Open;
        } else if is("lot_approved") {
            let lot = self.lots.get_mut(&id).unwrap();
            (lot.approved, lot.limit) = (true, a(0));
        } else if is("invoice_paid") {
            let (holdback, from_above, from_payer) = (a(2), a(3), a(4));
            let lot = self.lots.get_mut(&id).unwrap();
            lot.invoices = n(5);
            book(lot, |b| {
                b.held += holdback;
                b.from_above += from_above;
                b.paid_in += from_payer;
            });
            if from_above > 0 {
                let parent = lot.parent.unwrap();
                let above = self.lots.get_mut(&parent).unwrap();
                book(above, |b| {
                    b.held -= from_above;
                    b.passed_down += from_above;
                });
            }
            self.owed += from_payer;
        } else if is("completion_applied") {
            let lot = self.lots.get_mut(&id).unwrap();
            (lot.status, lot.applied_at) = (LotStatus::Applied, entry.at);
        } else if is("certified") {
            self.complete(id, entry.at);
        } else if is("certified_by_silence") || is("completed_by_date") {
            self.complete(id, u64::try_from(a(0)).unwrap());
        } else if is("rejected") {
            self.lots.get_mut(&id).unwrap().status = LotStatus::Open;
        } else if is("rejection_contested") {
            self.new_case(n(0), CaseKind::Completion, 0, entry);
        } else if is("completion_decided") {
            self.close_case(n(0), CaseStatus::Settled);
            if a(1) == 1 {
                self.complete(id, entry.at);
            }
        } else if is("claimed") {
            let amount = a(1);
            self.new_case(n(0), CaseKind::Claim, amount, entry);
            book(self.lots.get_mut(&id).unwrap(), |b| b.reserve(amount).unwrap());
        } else if is("claim_to_adjudicator") {
            let answer = self.terms.as_ref().unwrap().periods.answer;
            let case = self.cases.get_mut(&n(0)).unwrap();
            (case.status, case.contested_at) = (CaseStatus::Contested, case.opened_at + answer);
        } else if is("answered") {
            let (accept, rest) = (a(1), a(2));
            let case = self.cases.get_mut(&n(0)).unwrap();
            case.awarded += accept;
            case.amount = rest;
            if rest == 0 {
                self.close_case(n(0), CaseStatus::Settled);
            } else {
                (case.status, case.contested_at) = (CaseStatus::Contested, entry.at);
            }
            self.award(id, accept);
        } else if is("claim_decided") {
            let (award, rest) = (a(1), a(2));
            let case = self.cases.get_mut(&n(0)).unwrap();
            (case.awarded, case.amount) = (case.awarded + award, 0);
            self.close_case(n(0), CaseStatus::Settled);
            self.award(id, award);
            self.free(n(0), rest, entry.at);
        } else if is("claim_withdrawn") || is("claim_lapsed") {
            let status = if is("claim_lapsed") { CaseStatus::Lapsed } else { CaseStatus::Withdrawn };
            if a(1) > 0 {
                self.free(n(0), a(1), entry.at);
            }
            self.cases.get_mut(&n(0)).unwrap().amount = 0;
            self.close_case(n(0), status);
        } else if is("refunded") {
            let amount = a(0);
            book(self.lots.get_mut(&id).unwrap(), |b| {
                b.held -= amount;
                b.refunded += amount;
            });
        } else if is("sent_back") {
            self.sent_back(id, &entry.by, a(0), a(1));
        } else if is("released") {
            let amount = a(0);
            book(self.lots.get_mut(&id).unwrap(), |b| {
                b.due -= amount;
                b.released += amount;
            });
            self.owed -= amount;
        } else if is("payout_failed") {
        } else if is("payout_changed") {
            let to = self.payout.take().expect("no payout event");
            assert_eq!(BytesN::<32>::from(e.crypto().sha256(&to.clone().to_xdr(e))), entry.doc);
            self.lots.get_mut(&id).unwrap().payout = to;
        } else if is("stray_returned") {
            let to = self.payout.take().expect("no payout event");
            assert_eq!(BytesN::<32>::from(e.crypto().sha256(&to.to_xdr(e))), entry.doc);
        } else if is("defects_over") {
            book(self.lots.get_mut(&id).unwrap(), |b| {
                b.mature().unwrap();
            });
        } else if is("closed") {
            self.lots.get_mut(&id).unwrap().status = LotStatus::Closed;
        } else {
            self.change(e, site, entry);
        }
    }

    fn new_case(&mut self, case: u32, kind: CaseKind, amount: i128, entry: &Entry) {
        let lot = self.lots.get_mut(&entry.lot).unwrap();
        lot.open_cases.push_back(case);
        let contested = kind == CaseKind::Completion;
        self.cases.insert(
            case,
            Case {
                id: case,
                lot: entry.lot,
                kind,
                status: if contested { CaseStatus::Contested } else { CaseStatus::Waiting },
                by: entry.by.clone(),
                amount,
                awarded: 0,
                opened_at: entry.at,
                contested_at: if contested { entry.at } else { 0 },
                doc: entry.doc.clone(),
                by_client: !contested && self.client.as_ref() == Some(&entry.by),
                before_completion: !matches!(lot.status, LotStatus::Defects | LotStatus::Closed),
            },
        );
    }

    /// The reserved part of an accepted or upheld claim is gone from the lot, `sent_back` says where.
    fn award(&mut self, id: u32, amount: i128) {
        book(self.lots.get_mut(&id).unwrap(), |b| {
            b.reserved -= amount;
            b.awarded += amount;
        });
    }

    fn sent_back(&mut self, id: u32, claimant: &Address, into_above: i128, to_wallet: i128) {
        let by_client = self.client.as_ref() == Some(claimant);
        let lot = self.lots.get_mut(&id).unwrap();
        if by_client && lot.parent.is_some() {
            lot.to_client += into_above + to_wallet;
        }
        self.owed -= to_wallet;
        if into_above > 0 {
            book(lot, |b| b.returned_above += into_above);
            let parent = lot.parent.unwrap();
            let above = self.lots.get_mut(&parent).unwrap();
            book(above, |b| {
                b.passed_down -= into_above;
                b.held += into_above;
            });
        }
    }

    fn change(&mut self, e: &Env, site: &Address, entry: &Entry) {
        let id = u32::try_from(entry.amounts.get_unchecked(0)).unwrap();
        let is = |name: &str| entry.kind == Symbol::new(e, name);
        if is("change_proposed") {
            let change = self.asked.take().expect("no change event");
            for older in self.proposals.values_mut() {
                if older.status == ProposalStatus::Open && kind_of(&older.change) == kind_of(&change) {
                    older.status = ProposalStatus::Replaced;
                }
            }
            let proposal = Proposal {
                id,
                change,
                by: entry.by.clone(),
                proposed_at: entry.at,
                agreed: vec![e, entry.by.clone()],
                status: ProposalStatus::Open,
            };
            self.proposals.insert(id, proposal);
            return;
        }
        let proposal = self.proposals.get_mut(&id).expect("an entry of an unknown proposal");
        if is("change_agreed") {
            proposal.agreed.push_back(entry.by.clone());
        } else if is("change_objected") {
            proposal.status = ProposalStatus::Objected;
        } else {
            assert!(is("change_done"), "an entry the replay does not know");
            assert_eq!(entry.by, *site);
            proposal.status = ProposalStatus::Done;
            let change = proposal.change.clone();
            assert_eq!(BytesN::<32>::from(e.crypto().sha256(&change.clone().to_xdr(e))), entry.doc);
            match change {
                Change::LongStop(lot, at) => self.lots.get_mut(&lot).unwrap().terms.long_stop = at,
                Change::Certifier(lot, certifier) => {
                    let lot = self.lots.get_mut(&lot).unwrap();
                    lot.terms.certifier = certifier;
                    if lot.status == LotStatus::Applied {
                        lot.applied_at = entry.at;
                    }
                }
                Change::Payee(lot, payee) => {
                    let lot = self.lots.get_mut(&lot).unwrap();
                    lot.terms.payee = payee.clone();
                    lot.payout = payee;
                }
                Change::Client(client) => self.client = Some(client),
                Change::Vault(..) => panic!("the vault is not built"),
            }
        }
    }
}
