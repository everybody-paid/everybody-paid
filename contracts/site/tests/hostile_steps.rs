//! The calls of the hostile game and how often each is drawn.

use proptest::prelude::*;

/// Indexes into the nine keys of the game: client, main, sub, subsub, engineer, two adjudicators and
/// two strangers.
pub const CLIENT: usize = 0;
pub const KEYS: usize = 9;

/// `who`: usually the one whose turn it is, otherwise any key.
#[derive(Clone, Copy, Debug)]
pub struct Who {
    pub right: bool,
    pub any: usize,
}

#[derive(Clone, Debug)]
pub enum Step {
    Offer { parent: usize, payee: usize, certifier: usize, first_bps: u32 },
    Accept { lot: usize, payout: usize },
    Withdraw { lot: usize },
    Approve { lot: usize },
    Pay { lot: usize, gross: i128 },
    Apply { lot: usize },
    Certify { lot: usize },
    Reject { lot: usize },
    Contest { lot: usize },
    Judge { case: usize, yes: bool },
    Claim { lot: usize, by_client: bool, share: u32 },
    Answer { case: usize, share: u32 },
    Unclaim { case: usize },
    Decide { case: usize, share: u32 },
    Refund { lot: usize, share: u32 },
    Payout { lot: usize, to: usize },
    Release { lot: usize },
    Propose { kind: u32, lot: usize, to: usize },
    Agree { change: usize },
    Object { change: usize },
    Execute { change: usize },
    Throw { from: usize, amount: i128 },
    Return { to: usize, share: u32 },
    Wait { days: u64 },
}

fn who() -> impl Strategy<Value = Who> {
    (prop::bool::weighted(0.85), 0..KEYS).prop_map(|(right, any)| Who { right, any })
}

pub fn step() -> impl Strategy<Value = (Step, Who)> {
    let lot = 0usize..12;
    let share = || prop_oneof![Just(10_000u32), 0u32..=10_000];
    let key = 0..KEYS;
    let days = prop_oneof![1u64..10, 20u64..60, 300u64..500];
    let step = prop_oneof![
        4 => (lot.clone(), key.clone(), key.clone(), 0u32..=10_000).prop_map(|(parent, payee, certifier, first_bps)|
            Step::Offer { parent, payee, certifier, first_bps }),
        4 => (lot.clone(), key.clone()).prop_map(|(lot, payout)| Step::Accept { lot, payout }),
        1 => lot.clone().prop_map(|lot| Step::Withdraw { lot }),
        3 => lot.clone().prop_map(|lot| Step::Approve { lot }),
        8 => (lot.clone(), prop_oneof![1i128..100, 1i128..10_000_000_000]).prop_map(|(lot, gross)| Step::Pay { lot, gross }),
        3 => lot.clone().prop_map(|lot| Step::Apply { lot }),
        2 => lot.clone().prop_map(|lot| Step::Certify { lot }),
        3 => lot.clone().prop_map(|lot| Step::Reject { lot }),
        3 => lot.clone().prop_map(|lot| Step::Contest { lot }),
        3 => (lot.clone(), any::<bool>()).prop_map(|(case, yes)| Step::Judge { case, yes }),
        6 => (lot.clone(), any::<bool>(), share()).prop_map(|(lot, by_client, share)| Step::Claim { lot, by_client, share }),
        4 => (lot.clone(), share()).prop_map(|(case, share)| Step::Answer { case, share }),
        1 => lot.clone().prop_map(|case| Step::Unclaim { case }),
        3 => (lot.clone(), share()).prop_map(|(case, share)| Step::Decide { case, share }),
        2 => (lot.clone(), share()).prop_map(|(lot, share)| Step::Refund { lot, share }),
        1 => (lot.clone(), key.clone()).prop_map(|(lot, to)| Step::Payout { lot, to }),
        2 => lot.clone().prop_map(|lot| Step::Release { lot }),
        4 => (0u32..4, lot.clone(), key.clone()).prop_map(|(kind, lot, to)| Step::Propose { kind, lot, to }),
        4 => lot.clone().prop_map(|change| Step::Agree { change }),
        1 => lot.clone().prop_map(|change| Step::Object { change }),
        3 => lot.clone().prop_map(|change| Step::Execute { change }),
        1 => (key.clone(), 1i128..1_000_000_000).prop_map(|(from, amount)| Step::Throw { from, amount }),
        2 => (key.clone(), share()).prop_map(|(to, share)| Step::Return { to, share }),
        4 => days.prop_map(|days| Step::Wait { days }),
    ];
    (step, who())
}
