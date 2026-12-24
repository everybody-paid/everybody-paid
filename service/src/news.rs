//! Who is told what when an entry appears on a site's record. The same answer feeds the live stream that
//! moves the chain, the push to a phone, and the mail. Everybody gets only what is addressed to his own
//! company's account, so nobody learns of a contract that is not his.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::payment::Payment;

#[derive(Debug, PartialEq, Eq)]
pub struct News {
    /// The company account it is for.
    pub account: String,
    pub lot: u32,
    /// `paid` (you received), `payer` (your money left), `below` (it reached your subcontractor),
    /// `asked` (an application waits for you) or `party`.
    pub role: &'static str,
    pub amount: Option<i128>,
    /// Kept back for this company, on a payment.
    pub holdback: Option<i128>,
    /// The token refused the receiver: the money waits in his name.
    pub waiting: bool,
}

fn lot_of(snapshot: &Value, id: u32) -> Option<&Value> {
    snapshot["lots"].as_array()?.iter().find(|l| l["id"].as_u64() == Some(u64::from(id)))
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(String::from)
}

pub fn amounts(data: &Value) -> Vec<i128> {
    data["amounts"].as_array().into_iter().flatten().filter_map(|a| a.as_str()?.parse().ok()).collect()
}

fn one(account: Option<String>, lot: u32, role: &'static str, amount: Option<i128>) -> Option<News> {
    Some(News { account: account?, lot, role, amount, holdback: None, waiting: false })
}

/// `None` while the stored view does not know the contract yet: ask again after the next reading.
pub fn of(kind: &str, lot: u32, data: &Value, snapshot: &Value) -> Option<Vec<News>> {
    if lot == 0 {
        let client = one(text(&snapshot["client"]), 0, "party", None);
        return Some(client.into_iter().collect());
    }
    let found = lot_of(snapshot, lot)?;
    let amounts = amounts(data);
    let mut news = Vec::new();
    match kind {
        "chain_paid" => {
            let payment = Payment::read(&amounts)?;
            news.extend(one(text(&found["payer"]), lot, "payer", Some(payment.total)));
            for line in &payment.lines {
                let below = lot_of(snapshot, line.lot)?;
                // What was bought early goes to the company above, the rest to the payee.
                for (account, amount, holdback, waiting) in [
                    (&below["terms"]["payee"], line.payee_part(), Some(line.holdback), !line.delivered),
                    (&below["payer"], line.bought, None, false),
                ] {
                    if let Some(account) = text(account).filter(|_| amount > 0 || holdback.is_some()) {
                        news.push(News {
                            account,
                            lot: line.lot,
                            role: "paid",
                            amount: Some(amount),
                            holdback,
                            waiting,
                        });
                    }
                }
                if line.lot != lot && line.bought == 0 {
                    news.extend(one(text(&below["payer"]), line.lot, "below", Some(line.cash)));
                }
            }
        }
        "paid_early" => {
            // `[number, least, paid now, fee]`
            let early = amounts.get(2).copied();
            news.extend(one(text(&found["terms"]["payee"]), lot, "paid", early));
            news.extend(one(text(&found["payer"]), lot, "payer", early));
        }
        "applied" => {
            news.extend(one(text(&found["payer"]), lot, "asked", amounts.get(1).copied()));
            news.extend(one(text(&found["terms"]["payee"]), lot, "party", None));
        }
        _ => {
            let accounts: BTreeSet<String> = [
                text(&found["payer"]),
                text(&found["terms"]["payee"]),
                text(&found["terms"]["certifier"]),
                text(&snapshot["client"]),
            ]
            .into_iter()
            .flatten()
            .collect();
            news.extend(accounts.into_iter().filter_map(|a| one(Some(a), lot, "party", None)));
        }
    }
    Some(news)
}
