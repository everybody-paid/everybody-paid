//! Long random play in which everybody is hostile: any of nine keys calls any function with any
//! argument, nobody cooperates on purpose, money is also thrown straight at the address. After every
//! call that goes through:
//!
//! 1. the one who had to sign is one the rules name (nobody without a role does anything);
//! 2. no money is made or lost, and the account holds what is owed plus what was thrown at it;
//! 3. only an address that has a role, or a mistaken transfer to return, ever receives;
//! 4. the events alone rebuild every stored state, and the hash chain holds (`replay`).
//!
//! At the end nobody may be able to stop the money from leaving: past the last day, one release for each
//! lot empties it, whatever was proposed, claimed or objected.

use std::collections::BTreeSet;

use holdback_site::types::{Lot, LotStatus};
use proptest::{prelude::*, strategy::ValueTree, test_runner::TestRunner};
use soroban_sdk::Address;

use crate::{
    hostile_steps::{step, Step, Who, CLIENT, KEYS},
    replay::{published, Replay},
    world::*,
};

pub struct Game {
    pub w: World,
    pub keys: std::vec::Vec<Address>,
    pub replay: Replay,
    /// Addresses that may receive: payee, payout or client at some time, or target of a return.
    pub entitled: BTreeSet<usize>,
    /// Thrown at the address and not yet returned.
    pub stray: i128,
    money: i128,
    companies: std::vec::Vec<Address>,
    pub done: BTreeSet<&'static str>,
}

impl Game {
    fn new() -> Game {
        let w = World::new();
        // client, main, sub, subsub, engineer, two adjudicators, two strangers
        let mut keys = vec![w.client.clone(), w.main.clone(), w.sub.clone(), w.subsub.clone()];
        keys.extend([w.engineer.clone(), w.judges[0].clone(), w.judges[1].clone()]);
        for who in [&w.engineer, &w.judges[0], &w.judges[1]] {
            w.sac.mint(who, &(1_000_000 * U));
        }
        while keys.len() < KEYS {
            let stranger = <Address as soroban_sdk::testutils::Address>::generate(&w.e);
            w.sac.mint(&stranger, &(1_000_000 * U));
            keys.push(stranger);
        }
        let money = keys.iter().map(|k| w.balance(k)).sum();
        // The site was founded before anybody listened: the reader starts from its terms.
        let replay = Replay::founded(&w);
        let mut game = Game {
            w,
            keys,
            replay,
            entitled: BTreeSet::from([CLIENT]),
            stray: 0,
            money,
            companies: vec![],
            done: BTreeSet::new(),
        };
        let turn = Who { right: true, any: 0 };
        game.play(&Step::Offer { parent: 0, payee: 1, certifier: 4, first_bps: 5_000 }, turn);
        game.play(&Step::Accept { lot: 0, payout: 1 }, turn);
        game
    }

    fn index(&self, who: &Address) -> usize {
        self.keys.iter().position(|k| k == who).expect("a key of the game")
    }

    fn lots(&self) -> std::vec::Vec<Lot> {
        (1..=self.w.site.site().lots).map(|id| self.w.lot(id)).collect()
    }

    /// The one who tries: the right one most of the time, otherwise whoever.
    pub fn pick(&self, turn: Who, right: &[Address]) -> Address {
        match right.get(turn.any % right.len().max(1)) {
            Some(one) if turn.right => one.clone(),
            _ => self.keys[turn.any].clone(),
        }
    }

    /// A payee is usually one of the four companies.
    pub fn pick_key(&self, turn: Who, right: usize, any: usize) -> Address {
        self.keys[if turn.right { right } else { any }].clone()
    }

    /// Everybody who ever was the payee of an accepted lot.
    pub fn companies(&self) -> std::vec::Vec<Address> {
        self.companies.clone()
    }

    /// Looks at a call that went through: who signed, what was published, where money went.
    pub fn went(&mut self, name: &'static str, before: &[i128], may: &[Address]) {
        // first of all: the next call of any kind clears both
        let events = published(&self.w);
        let signers: std::vec::Vec<Address> = self.w.e.auths().into_iter().map(|(who, _)| who).collect();
        for signer in &signers {
            assert!(may.contains(signer), "{name}: signed by somebody the rules do not name");
        }
        assert_eq!(signers.is_empty(), may.is_empty(), "{name}: wrong number of signatures");
        self.replay.apply(&self.w.e, &self.w.site.address, &events);
        self.done.insert(name);
        for lot in self.replay.lots.values() {
            for who in [&lot.terms.payee, &lot.payout] {
                let at = self.keys.iter().position(|k| k == who).expect("a key of the game");
                self.entitled.insert(at);
            }
        }
        for lot in self.replay.lots.values() {
            if !matches!(lot.status, LotStatus::Offered | LotStatus::Withdrawn)
                && !self.companies.contains(&lot.terms.payee)
            {
                self.companies.push(lot.terms.payee.clone());
            }
        }
        let client = self.replay.client.clone().unwrap();
        self.entitled.insert(self.index(&client));
        for (i, old) in before.iter().enumerate() {
            let gained = self.w.balance(&self.keys[i]) - old;
            assert!(gained <= 0 || self.entitled.contains(&i), "{name}: key {i} has no role and received");
        }
    }

    fn check(&self) {
        let w = &self.w;
        let site = w.balance(&w.site.address);
        assert_eq!(self.keys.iter().map(|k| w.balance(k)).sum::<i128>() + site, self.money, "money");
        let health = w.site.health();
        assert_eq!(health.in_account, health.owed + self.stray, "the account");
        let mut sum = 0;
        for lot in self.replay.lots.keys() {
            let lot: Lot = w.stored(&holdback_site::types::Key::Lot(*lot));
            sum += lot.held + lot.reserved + lot.due;
        }
        assert_eq!(sum, health.owed, "owed");
        self.replay.assert_same(w);
    }

    /// Past the last day of every lot nobody and nothing may hold the money back.
    fn run_out(&mut self) {
        let last = self
            .lots()
            .iter()
            .filter(|l| !matches!(l.status, LotStatus::Offered | LotStatus::Withdrawn))
            .map(|l| self.w.site.last_day(&l.id))
            .max()
            .unwrap_or(0);
        self.w.wait(last.saturating_sub(self.w.now()));
        for id in 1..=self.w.site.site().lots {
            let turn = Who { right: true, any: 0 };
            self.play(&Step::Release { lot: id as usize - 1 }, turn);
        }
        for lot in self.lots() {
            assert_eq!((lot.held, lot.reserved, lot.due), (0, 0, 0), "lot {} is stuck", lot.id);
        }
        assert_eq!(self.w.balance(&self.w.site.address), self.stray);
        self.check();
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, failure_persistence: None, max_shrink_iters: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn hostile_play_keeps_every_promise(steps in prop::collection::vec(step(), 1..160)) {
        let mut game = Game::new();
        for (s, turn) in &steps {
            game.play(s, *turn);
            game.check();
        }
        game.run_out();
    }
}

/// A random test that never gets past the refusals proves nothing: with a fixed seed, every writing
/// function of the site goes through at least once.
#[test]
fn hostile_play_reaches_every_function() {
    let mut runner = TestRunner::deterministic();
    let games = prop::collection::vec(step(), 100..250);
    let mut done = BTreeSet::new();
    for _ in 0..80 {
        let mut game = Game::new();
        for (s, turn) in games.new_tree(&mut runner).unwrap().current() {
            game.play(&s, turn);
        }
        game.check();
        done.append(&mut game.done);
    }
    println!("REACH {done:?}");
    assert_eq!(done.len(), 23, "{done:?}");
}
