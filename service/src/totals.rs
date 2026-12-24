//! What the entries add up to, lot by lot, and the comparison with what the contract says.
//! Every amount in a statement comes from these sums, and the sums are covered by the hash.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{payment::Payment, record::Entry, text::money};

#[derive(Default, Clone, Debug)]
pub struct LotTotals {
    pub invoiced: i128,
    pub paid_direct: i128,
    pub paid_in: i128,
    pub from_above: i128,
    pub released: i128,
    pub awarded: i128,
    pub refunded: i128,
    pub returned_above: i128,
    pub to_claimant: i128,
}

#[derive(Default, Debug)]
pub struct Totals {
    pub lots: BTreeMap<u32, LotTotals>,
}

impl Totals {
    pub fn of(entries: &[Entry]) -> Self {
        let mut totals = Totals::default();
        for e in entries.iter().filter(|e| e.lot > 0) {
            // One entry, many lots. A receiver the token refused has his cash paid into the account.
            if let Some(payment) = Payment::of(e) {
                for line in &payment.lines {
                    let lot = totals.lots.entry(line.lot).or_default();
                    lot.invoiced += line.gross;
                    lot.paid_direct += line.cash - line.waiting();
                    lot.from_above += line.from_above;
                    lot.paid_in += line.from_payer() + line.waiting();
                }
                continue;
            }
            let lot = totals.lots.entry(e.lot).or_default();
            match e.kind.as_str() {
                "invoice_paid" => {
                    lot.invoiced += e.amount(0);
                    lot.paid_direct += e.amount(1);
                    lot.from_above += e.amount(3);
                    lot.paid_in += e.amount(4);
                }
                "released" => lot.released += e.amount(0),
                "answered" => lot.awarded += e.amount(1),
                "claim_decided" => lot.awarded += e.amount(1),
                "refunded" => lot.refunded += e.amount(0),
                "sent_back" => {
                    lot.returned_above += e.amount(0);
                    lot.to_claimant += e.amount(1);
                }
                _ => {}
            }
        }
        totals
    }

    /// Money that has to lie in the account: everything paid in, less everything that left.
    pub fn owed(&self) -> i128 {
        self.lots.values().map(|l| l.paid_in - l.released - l.to_claimant).sum()
    }

    /// Differences between the entries and the contract. Empty means they agree.
    pub fn differences(&self, snapshot: &Value) -> Vec<String> {
        let number = |v: &Value| v.as_str().and_then(|s| s.parse::<i128>().ok()).unwrap_or(i128::MIN);
        let mut found = Vec::new();
        let mut check = |what: String, mine: i128, chain: i128| {
            if mine != chain {
                found.push(format!("{what}: entries say {}, contract says {}", money(mine), money(chain)));
            }
        };
        let empty = LotTotals::default();
        let lots: Vec<&Value> = snapshot["lots"].as_array().into_iter().flatten().collect();
        for lot in &lots {
            let id = lot["id"].as_u64().unwrap_or(0) as u32;
            let mine = self.lots.get(&id).unwrap_or(&empty);
            for (name, value) in [
                ("paid_in", mine.paid_in),
                ("from_above", mine.from_above),
                ("released", mine.released),
                ("awarded", mine.awarded),
                ("refunded", mine.refunded),
                ("returned_above", mine.returned_above),
            ] {
                check(format!("lot {id} {name}"), value, number(&lot[name]));
            }
            // What the lots below took out of this one, less what they gave back to it.
            let passed_down: i128 = lots
                .iter()
                .filter(|child| child["parent"].as_u64() == Some(u64::from(id)))
                .map(|child| {
                    let child = child["id"].as_u64().unwrap_or(0) as u32;
                    self.lots.get(&child).map_or(0, |t| t.from_above - t.returned_above)
                })
                .sum();
            let balance = mine.paid_in + mine.from_above
                - mine.released
                - mine.to_claimant
                - mine.returned_above
                - passed_down;
            let chain = ["held", "reserved", "due"].iter().map(|n| number(&lot[*n])).sum();
            check(format!("lot {id} balance"), balance, chain);
        }
        check("site owed".into(), self.owed(), number(&snapshot["state"]["owed"]));
        let in_account = number(&snapshot["health"]["in_account"]);
        if in_account < self.owed() {
            found.push(format!("the account holds {}, owed are {}", money(in_account), money(self.owed())));
        }
        found
    }
}
