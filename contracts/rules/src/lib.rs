#![no_std]
//! What the site and the factory have to agree on. No contract lives here.
#![forbid(unsafe_code)]

pub mod application;
pub mod error;
pub mod limits;
pub mod types;

use types::{Periods, Terms};

/// Whether a site may be opened on these terms. The constructor and the factory both ask.
pub fn terms_are_sound(terms: &Terms) -> bool {
    let judges = &terms.adjudicators;
    let count_fits = (1..=limits::MAX_ADJUDICATORS).contains(&judges.len());
    count_fits
        && (0..judges.len()).all(|i| {
            let one = judges.get_unchecked(i);
            one != terms.client && judges.first_index_of(&one) == Some(i)
        })
        && (1..=limits::MAX_TITLE_BYTES).contains(&terms.title.len())
        && i128::from(terms.min_own_bps) <= limits::BPS
        && periods_are_sound(&terms.periods)
}

fn periods_are_sound(p: &Periods) -> bool {
    [p.certify, p.answer, p.decide, p.object].iter().all(|seconds| (1..=limits::MAX_PERIOD).contains(seconds))
}
