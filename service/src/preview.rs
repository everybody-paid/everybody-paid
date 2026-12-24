//! "When does whose money come back, at the latest": the contract's own arithmetic, without the chain.

use serde::{Deserialize, Serialize};

pub const DAY: u64 = 86_400;
pub const MAX_RATE_BPS: u32 = 1_000;
pub const MAX_PERIOD_DAYS: u64 = 90;
pub const MAX_DEFECTS_DAYS: u64 = 5 * 365;
pub const MAX_LONG_STOP_DAYS: u64 = 10 * 365;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Periods {
    pub certify: u64,
    pub answer: u64,
    pub decide: u64,
    pub object: u64,
}

impl Default for Periods {
    fn default() -> Self {
        Periods { certify: 14, answer: 14, decide: 14, object: 14 }
    }
}

impl Periods {
    pub fn fit(&self) -> bool {
        [self.certify, self.answer, self.decide, self.object]
            .iter()
            .all(|d| (1..=MAX_PERIOD_DAYS).contains(d))
    }
}

/// A share in percent as the contract counts it, in hundredths of a percent. More digits are refused.
pub fn bps(percent: f64) -> Option<u32> {
    let value = percent * 100.0;
    let whole = value.round();
    ((0.0..=10_000.0).contains(&whole) && (value - whole).abs() < 1e-6).then_some(whole as u32)
}

#[derive(Clone, Copy, Debug)]
pub struct Lot {
    pub defects_days: u64,
    pub long_stop: u64,
    pub rate_bps: u32,
    pub first_bps: u32,
}

impl Lot {
    /// The field that the contract would refuse, and why.
    pub fn refused(&self, now: u64, day: u64) -> Option<(&'static str, &'static str)> {
        if !(1..=MAX_RATE_BPS).contains(&self.rate_bps) {
            return Some(("ratePct", "the share held back is between 0.01 and 10 percent"));
        }
        if self.first_bps > 10_000 {
            return Some(("firstPct", "the part released at completion is at most 100 percent"));
        }
        if self.defects_days > MAX_DEFECTS_DAYS {
            return Some(("defectsDays", "the defects period is at most five years"));
        }
        if self.long_stop <= now {
            return Some(("longStop", "the longstop date is in the past"));
        }
        if self.long_stop > now.saturating_add(MAX_LONG_STOP_DAYS * day) {
            return Some(("longStop", "the longstop date is more than ten years ahead"));
        }
        None
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub at: u64,
    pub what: &'static str,
    pub who_gets: &'static str,
    pub share_bps: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub last_day: u64,
    pub steps: Vec<Step>,
    pub warnings: Vec<&'static str>,
}

/// The dates if nobody does anything after the contract is accepted: the latest each thing happens.
pub fn of(periods: &Periods, adjudicators: u64, lot: &Lot, now: u64, day: u64) -> Preview {
    let defects_end = lot.long_stop.saturating_add(lot.defects_days.saturating_mul(day));
    let waits = periods.answer.saturating_add(periods.decide.saturating_mul(adjudicators));
    let last_day = defects_end.saturating_add(waits.saturating_mul(day));
    let rest = 10_000 - lot.first_bps.min(10_000);
    let step = |at, what, share_bps| Step { at, what, who_gets: "payee", share_bps };
    let warnings = [
        (lot.long_stop <= now, "long_stop_past"),
        (lot.rate_bps == 0, "rate_zero"),
        (rest == 0, "nothing_after_completion"),
        (lot.first_bps == 0, "nothing_at_completion"),
        (lot.defects_days == 0, "no_defects_period"),
        (lot.long_stop > now.saturating_add(2 * 365 * day), "long_stop_far"),
    ];
    Preview {
        last_day,
        steps: vec![
            step(lot.long_stop, "completed_by_date", lot.first_bps.min(10_000)),
            step(defects_end, "defects_over", rest),
            step(last_day, "last_day", rest),
        ],
        warnings: warnings.iter().filter(|(yes, _)| *yes).map(|(_, code)| *code).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_day_is_the_contracts() {
        // CONTRACT.md 1.2: (completed_at or long_stop) + defects + answer + decide * adjudicators.
        let periods = Periods { certify: 14, answer: 10, decide: 7, object: 14 };
        let lot = Lot { defects_days: 365, long_stop: 1_000_000, rate_bps: 500, first_bps: 5_000 };
        let preview = of(&periods, 2, &lot, 0, DAY);
        assert_eq!(preview.last_day, 1_000_000 + (365 + 10 + 14) * DAY);
        assert_eq!(preview.steps.iter().map(|s| s.share_bps).collect::<Vec<_>>(), [5_000, 5_000, 5_000]);
    }

    #[test]
    fn percent_and_terms_are_checked_as_the_contract_does() {
        assert_eq!(bps(5.0), Some(500));
        assert_eq!(bps(2.35), Some(235));
        assert_eq!(bps(2.355), None);
        assert_eq!(bps(-1.0), None);
        let lot = Lot { defects_days: 1, long_stop: 100, rate_bps: 1_001, first_bps: 0 };
        assert_eq!(lot.refused(0, DAY).map(|r| r.0), Some("ratePct"));
        assert_eq!(Lot { rate_bps: 500, ..lot }.refused(200, DAY).map(|r| r.0), Some("longStop"));
    }
}
