//! The riskiest assumption of the design: one deposit stays correct along a chain of contracts in every
//! order of events. A model of a whole site, driven by random steps.
//!
//! Property numbers are those of docs/DESIGN.md, section 12.

use holdback_books::{Book, Freed, BPS};
use proptest::prelude::*;

#[derive(Clone, Debug)]
struct Node {
    parent: Option<usize>,
    book: Book,
    first_bps: u32,
    completed: bool,
    over: bool,
    claims: Vec<(bool, i128, bool)>, // (by the client, amount, opened before completion)
    got_back: i128,                  // to the wallet of a payer who is not the client
}

#[derive(Default, Debug)]
struct World {
    nodes: Vec<Node>,
    account: i128,
    min_own: u32,
    client_in: i128,
    client_out: i128,
    others_in: i128,
    others_out: i128,
    released: i128,
    /// A certificate, a period or an adjudicator has released something.
    released_by_rule: bool,
}

#[derive(Clone, Debug)]
enum Step {
    Add { parent: usize, first_bps: u32 },
    Pay { lot: usize, holdback: i128 },
    Claim { lot: usize, by_client: bool, share: u32 },
    Accept { lot: usize, share: u32 },
    Free { lot: usize },
    Refund { lot: usize, share: u32 },
    Complete { lot: usize },
    End { lot: usize },
    Release { lot: usize },
}

impl World {
    fn new(min_own: u32) -> Self {
        let mut w = World { min_own, ..World::default() };
        w.add(None, 5_000);
        w
    }

    fn add(&mut self, parent: Option<usize>, first_bps: u32) {
        let node = Node {
            parent,
            book: Book::default(),
            first_bps,
            completed: false,
            over: false,
            claims: vec![],
            got_back: 0,
        };
        self.nodes.push(node);
    }

    fn depth(&self, i: usize) -> u32 {
        self.nodes[i].parent.map_or(0, |p| 1 + self.depth(p))
    }

    /// Runs `f` on a lot and the lot above it at the same time.
    fn with_parent<T>(&mut self, i: usize, f: impl FnOnce(&mut Node, Option<&mut Node>) -> T) -> T {
        match self.nodes[i].parent {
            None => f(&mut self.nodes[i], None),
            Some(p) => {
                let (head, tail) = self.nodes.split_at_mut(i);
                f(&mut tail[0], Some(&mut head[p]))
            }
        }
    }

    fn pay(&mut self, i: usize, holdback: i128) {
        if self.nodes[i].over {
            return;
        }
        let min_own = self.min_own;
        let (_, from_payer) = self.with_parent(i, |n, p| {
            n.book.hold(holdback, p.map(|p| (&mut p.book, min_own, i128::MAX))).unwrap()
        });
        self.account += from_payer;
        if self.nodes[i].parent.is_none() {
            self.client_in += from_payer;
        } else {
            self.others_in += from_payer;
        }
    }

    /// The award or refund of `amount`, asked for by the client or by the payer of the lot.
    fn back(&mut self, i: usize, amount: i128, by_client: bool, refund: bool) {
        let by_client = by_client || self.nodes[i].parent.is_none();
        let back = self.with_parent(i, |n, p| {
            let above = p.filter(|p| !by_client && !p.over).map(|p| &mut p.book);
            if refund {
                n.book.refund(amount, above).unwrap()
            } else {
                n.book.award(amount, above).unwrap()
            }
        });
        assert_eq!(back.into_above + back.to_wallet, amount);
        self.account -= back.to_wallet;
        if by_client {
            self.client_out += back.to_wallet;
        } else {
            self.others_out += back.to_wallet;
            self.nodes[i].got_back += back.to_wallet;
        }
    }

    fn freed_state(&self, i: usize, before_completion: bool) -> Freed {
        let n = &self.nodes[i];
        match (n.completed, n.over) {
            (_, true) => Freed::Over,
            (false, _) => Freed::NotCompleted,
            (true, _) if before_completion => Freed::ClaimedBeforeCompletion { first_bps: n.first_bps },
            (true, _) => Freed::ClaimedAfterCompletion,
        }
    }

    fn step(&mut self, step: &Step) {
        let count = self.nodes.len();
        match *step {
            Step::Add { parent, first_bps } => {
                let p = parent % count;
                if self.depth(p) < 3 && count < 8 && !self.nodes[p].over {
                    self.add(Some(p), first_bps);
                }
            }
            Step::Pay { lot, holdback } => self.pay(lot % count, holdback),
            Step::Claim { lot, by_client, share } => {
                let i = lot % count;
                let amount = self.nodes[i].book.held * i128::from(share) / BPS;
                let by_client = by_client || self.nodes[i].parent.is_none();
                let open = self.nodes[i].claims.iter().any(|c| c.0 == by_client);
                if amount > 0 && !open && !self.nodes[i].over {
                    let before = !self.nodes[i].completed;
                    self.nodes[i].book.reserve(amount).unwrap();
                    self.nodes[i].claims.push((by_client, amount, before));
                }
            }
            Step::Accept { lot, share } => {
                let i = lot % count;
                if let Some((by_client, amount, before)) = self.nodes[i].claims.pop() {
                    let award = amount * i128::from(share) / BPS;
                    self.back(i, award, by_client, false);
                    let state = self.freed_state(i, before);
                    self.nodes[i].book.free(amount - award, state).unwrap();
                }
            }
            Step::Free { lot } => {
                let i = lot % count;
                if let Some((_, amount, before)) = self.nodes[i].claims.pop() {
                    let state = self.freed_state(i, before);
                    self.nodes[i].book.free(amount, state).unwrap();
                }
            }
            Step::Refund { lot, share } => {
                let i = lot % count;
                let amount = self.nodes[i].book.held * i128::from(share) / BPS;
                if amount > 0 {
                    self.back(i, amount, false, true);
                }
            }
            Step::Complete { lot } => {
                let i = lot % count;
                if !self.nodes[i].completed {
                    let first_bps = self.nodes[i].first_bps;
                    self.nodes[i].completed = true;
                    self.nodes[i].book.complete(first_bps).unwrap();
                    self.released_by_rule = true;
                }
            }
            Step::End { lot } => {
                let i = lot % count;
                if self.nodes[i].completed && !self.nodes[i].over {
                    self.nodes[i].over = true;
                    self.nodes[i].book.mature().unwrap();
                    self.released_by_rule = true;
                }
            }
            Step::Release { lot } => {
                let i = lot % count;
                let amount = self.nodes[i].book.take_due().unwrap();
                self.account -= amount;
                self.released += amount;
            }
        }
    }

    fn check(&self) {
        // 1: the account holds exactly what the lots say
        let owed: i128 = self.nodes.iter().map(|n| n.book.in_account().unwrap()).sum();
        assert_eq!(self.account, owed, "property 1");
        for (i, n) in self.nodes.iter().enumerate() {
            // 2: every lot balances
            assert!(n.book.balances(), "property 2, lot {i}: {:?}", n.book);
            // what a lot passed down is what its direct lots received and did not return
            let below: i128 = self
                .nodes
                .iter()
                .filter(|c| c.parent == Some(i))
                .map(|c| c.book.from_above - c.book.returned_above)
                .sum();
            assert_eq!(n.book.passed_down, below, "chain, lot {i}");
            // 4: nobody receives more than the holdbacks of his lot
            assert!(n.book.released <= n.book.paid_in + n.book.from_above, "property 4, lot {i}");
        }
        // 5: without certificate, period or adjudicator nothing is released, and the client's money
        //    leaves the account only towards the client. Others get back at most their own money.
        if !self.released_by_rule {
            assert_eq!(self.released, 0, "property 5");
            assert!(
                self.others_out <= self.others_in,
                "property 5: {} > {}",
                self.others_out,
                self.others_in
            );
            assert!(self.account >= self.client_in - self.client_out, "property 5");
            for n in self.nodes.iter().filter(|n| n.parent.is_some()) {
                assert!(n.got_back <= n.book.paid_in, "property 5: a payer got back more than he put in");
            }
        }
    }
}

fn step(with_rules: bool) -> impl Strategy<Value = Step> {
    let index = 0usize..8;
    let share = prop_oneof![Just(10_000u32), 0u32..=10_000];
    let money = prop_oneof![1i128..5, 1i128..100_000];
    let complete_weight = u32::from(with_rules) * 2;
    prop_oneof![
        3 => (index.clone(), 0u32..=10_000).prop_map(|(parent, first_bps)| Step::Add { parent, first_bps }),
        8 => (index.clone(), money).prop_map(|(lot, holdback)| Step::Pay { lot, holdback }),
        4 => (index.clone(), any::<bool>(), share.clone())
            .prop_map(|(lot, by_client, share)| Step::Claim { lot, by_client, share }),
        3 => (index.clone(), share.clone()).prop_map(|(lot, share)| Step::Accept { lot, share }),
        1 => index.clone().prop_map(|lot| Step::Free { lot }),
        2 => (index.clone(), share).prop_map(|(lot, share)| Step::Refund { lot, share }),
        complete_weight => index.clone().prop_map(|lot| Step::Complete { lot }),
        complete_weight => index.clone().prop_map(|lot| Step::End { lot }),
        2 => index.prop_map(|lot| Step::Release { lot }),
    ]
}

fn run(min_own: u32, steps: &[Step]) -> World {
    let mut world = World::new(min_own);
    for s in steps {
        world.step(s);
        world.check();
    }
    world
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 20_000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn every_order_of_events_keeps_the_books(min_own in 0u32..=10_000, steps in prop::collection::vec(step(true), 1..60)) {
        run(min_own, &steps);
    }

    #[test]
    fn without_a_rule_the_clients_money_stays(min_own in 0u32..=10_000, steps in prop::collection::vec(step(false), 1..80)) {
        let world = run(min_own, &steps);
        prop_assert!(!world.released_by_rule);
    }
}

/// The example of docs/DESIGN.md, section 4, and the drain attempt through a friendly subcontractor.
#[test]
fn the_worked_example_and_the_drain_attempt() {
    let mut root = Book::default();
    let mut sub = Book::default();
    assert_eq!(root.hold(50, None), Ok((0, 50)));
    assert_eq!(sub.hold(30, Some((&mut root, 2_000, i128::MAX))), Ok((30, 0)));
    assert_eq!((root.held, sub.held), (20, 30));
    // own share: of 50 at most 40 can be passed down, 30 are gone already
    assert_eq!(root.passable(2_000), Ok(10));
    // the main contractor claims everything from his friend, who accepts: it goes up, not out
    sub.reserve(30).unwrap();
    let back = sub.award(30, Some(&mut root)).unwrap();
    assert_eq!((back.into_above, back.to_wallet), (30, 0));
    assert_eq!((root.held, root.passed_down, sub.held), (50, 0, 0));
    assert!(root.balances() && sub.balances());
}
