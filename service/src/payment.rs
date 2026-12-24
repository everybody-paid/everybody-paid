//! What one `chain_paid` entry says: one signature of the payer, and what every company got of it
//! (docs/INTERFACES.md, section 2.3). The numbers are covered by the record's hash.

use crate::record::Entry;

/// One company of a payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub lot: u32,
    pub gross: i128,
    pub holdback: i128,
    /// The part of the holdback that came out of the account above.
    pub from_above: i128,
    /// What this company receives.
    pub cash: i128,
    /// `false`: the token refused the receiver, the cash waits in his name in the holdback account.
    pub delivered: bool,
    /// The part of the cash that went to the company above, which had paid this invoice early.
    pub bought: i128,
}

/// The sixth number of a company's group in the entry, as `contracts/site/src/chain.rs` writes it.
const WAITS: i128 = 0;

impl Line {
    pub fn waiting(&self) -> i128 {
        if self.delivered {
            0
        } else {
            self.payee_part()
        }
    }

    /// What is the payee's own of the cash, after a buyer took what he bought.
    pub fn payee_part(&self) -> i128 {
        self.cash - self.bought
    }

    /// What the payer put into the account for this lot's holdback.
    pub fn from_payer(&self) -> i128 {
        self.holdback - self.from_above
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payment {
    /// The application's number on the paid lot.
    pub number: u32,
    /// What left the payer with his one signature.
    pub total: i128,
    /// The paid lot first, then the lots below it.
    pub lines: Vec<Line>,
}

impl Payment {
    /// `[number, total, then for each company: lot, gross, holdback, from_above, cash, sent, bought]`
    pub fn of(entry: &Entry) -> Option<Payment> {
        (entry.kind == "chain_paid").then(|| Payment::read(&entry.amounts))?
    }

    pub fn read(amounts: &[i128]) -> Option<Payment> {
        if amounts.len() < 9 || (amounts.len() - 2) % 7 != 0 {
            return None;
        }
        let lines = amounts[2..]
            .chunks_exact(7)
            .map(|c| {
                Some(Line {
                    lot: u32::try_from(c[0]).ok()?,
                    gross: c[1],
                    holdback: c[2],
                    from_above: c[3],
                    cash: c[4],
                    delivered: c[5] != WAITS,
                    bought: c[6],
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Payment { number: u32::try_from(amounts[0]).ok()?, total: amounts[1], lines })
    }

    pub fn line(&self, lot: u32) -> Option<&Line> {
        self.lines.iter().find(|l| l.lot == lot)
    }

    /// To the last unit: what left the payer is what the companies got plus what was paid in for them.
    pub fn adds_up(&self) -> bool {
        let sum =
            self.lines.iter().try_fold(0i128, |sum, l| sum.checked_add(l.cash)?.checked_add(l.from_payer()));
        sum == Some(self.total)
    }

    pub fn kept(&self) -> i128 {
        self.lines.iter().map(|l| l.holdback).sum()
    }

    pub fn waiting(&self) -> i128 {
        self.lines.iter().map(Line::waiting).sum()
    }

    /// Whether the entry concerns any lot the reader sees.
    pub fn touches(&self, sees: impl Fn(u32) -> bool) -> bool {
        self.lines.iter().any(|l| sees(l.lot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::totals::Totals;

    /// A client pays 1,000: the builder above, the painter below, whose receiver is refused. 5 percent kept.
    fn entry() -> Entry {
        Entry {
            seq: 9,
            at: 1,
            kind: "chain_paid".into(),
            lot: 1,
            by: "C".into(),
            // Builder: gross 1,000, of it 400 for the painter. The painter's 20 kept back come out of
            // the builder's 50, so the builder receives 1,000 - 400 - 50 + 20 = 570.
            amounts: vec![1, 1000, 1, 1000, 50, 0, 570, 1, 0, 2, 400, 20, 20, 380, 0, 0],
            doc: "00".into(),
        }
    }

    #[test]
    fn every_unit_of_a_payment_is_somewhere() {
        let payment = Payment::of(&entry()).unwrap();
        assert!(payment.adds_up());
        assert_eq!((payment.kept(), payment.waiting()), (70, 380));
        let totals = Totals::of(&[entry()]);
        // The builder's account holds his own 50; the painter's holds 20 from above and 380 that wait.
        assert_eq!(totals.lots[&1].paid_in, 50);
        assert_eq!((totals.lots[&2].from_above, totals.lots[&2].paid_in), (20, 380));
        assert_eq!(totals.owed(), 430);
    }
}
