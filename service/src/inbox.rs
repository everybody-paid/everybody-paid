//! What waits for a company, until when, and what happens if it does nothing. Computed from the last view
//! of the chain each time, so that nothing stays after it was done.

use serde::Serialize;
use serde_json::Value;

use crate::{application, views::Project};

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IfNothing {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who_gets: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub key: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub lot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline: Option<u64>,
    pub if_nothing: IfNothing,
    pub actions: Vec<&'static str>,
    /// Set by the route: whether this user may sign it.
    pub can_sign: bool,
    #[serde(skip)]
    pub at: u64,
}

const NOTHING: IfNothing = IfNothing { code: "nothing_moves", amount: None, who_gets: None };

pub fn item(kind: &'static str, key: String, actions: &[&'static str]) -> Item {
    Item {
        key,
        kind,
        project_id: None,
        lot: 0,
        case: None,
        amount: None,
        deadline: None,
        if_nothing: NOTHING,
        actions: actions.to_vec(),
        can_sign: false,
        at: 0,
    }
}

fn number(value: &Value) -> u64 {
    value.as_str().and_then(|s| s.parse().ok()).or_else(|| value.as_u64()).unwrap_or(0)
}

fn amount(value: &Value) -> i128 {
    value.as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn then(code: &'static str, value: i128, who: Option<String>) -> IfNothing {
    IfNothing { code, amount: (value > 0).then(|| value.to_string()), who_gets: who }
}

/// The items of one project for one company.
pub fn of(project: &Project, company: &str, now: u64, day: u64) -> Vec<Item> {
    let mut items = Vec::new();
    let mut add = |mut item: Item| {
        item.project_id = Some(project.id.clone());
        item.key = format!("{}:{}", project.id, item.key);
        items.push(item);
    };
    let account = project.companies.get(company).and_then(|c| c.account.clone()).unwrap_or_default();
    let is = |v: &Value| !account.is_empty() && v.as_str() == Some(account.as_str());
    let client = project.client_now() == company;

    if project.site.is_none() {
        if client && !project.adjudicators.is_empty() {
            add(item("open_project", "open".into(), &["open"]));
        }
        return items;
    }
    for draft in &project.drafts {
        let payee = draft.body["payeeCompanyId"].is_string() && draft.body["certifierCompanyId"].is_string();
        if payee && project.payer_of(draft.parent).as_deref() == Some(company) {
            add(item("send_contract", format!("draft:{}", draft.id), &["offer_lot"]));
        }
    }
    let Some(snapshot) = &project.snapshot else { return items };
    let periods = &snapshot["terms"]["periods"];
    let judges: Vec<&Value> = snapshot["terms"]["adjudicators"].as_array().into_iter().flatten().collect();
    let name = |v: &Value| v.as_str().and_then(|a| project.name_of(a));

    for lot in project.chain_lots() {
        let id = number(&lot["id"]) as u32;
        let status = number(&lot["status"]);
        let terms = &lot["terms"];
        let held = amount(&lot["held"]);
        let due = amount(&lot["due"]);
        let first = held * i128::from(number(&terms["first_bps"])) / 10_000;
        let long_stop = number(&terms["long_stop"]);
        let cases =
            snapshot["cases"].as_array().into_iter().flatten().filter(|c| number(&c["lot"]) as u32 == id);
        let completion_open = cases.clone().any(|c| number(&c["kind"]) == 1 && number(&c["status"]) <= 1);
        let mine = |kind: &'static str, actions: &[&'static str]| {
            let mut i = item(kind, format!("lot:{id}:{kind}"), actions);
            i.lot = id;
            i
        };
        if status == 0 && is(&terms["payee"]) {
            add(mine("accept_contract", &["accept_lot"]));
        }
        if (1..=3).contains(&status) && client && lot["approved"] == false && !lot["parent"].is_null() {
            let above = project.lot(number(&lot["parent"]) as u32);
            if above.is_some_and(|p| p["approved"] == true) {
                add(mine("approve_lot", &["approve_lot"]));
            }
        }
        if status == 2 && is(&terms["certifier"]) {
            let mut i = mine("certify", &["certify", "reject"]);
            let by = number(&lot["applied_at"]) + number(&periods["certify"]);
            i.deadline = Some(by);
            i.if_nothing = then("certificate_counts", first, name(&terms["payee"]));
            add(i);
        }
        if status == 1 && number(&lot["applied_at"]) > 0 && !completion_open && is(&terms["payee"]) {
            let mut i = mine("rejected", &["apply_completion", "contest_rejection"]);
            i.deadline = Some(long_stop);
            i.if_nothing = then("finished_by_date", first, name(&terms["payee"]));
            add(i);
        }
        if status == 3 && held > 0 && (client || is(&lot["payer"])) {
            let ends = number(&lot["defects_end"]);
            if ends >= now && ends - now <= 30 * day {
                let mut i = mine("defects_ending", &["claim"]);
                i.amount = Some(held.to_string());
                i.deadline = Some(ends);
                i.if_nothing = then("released_to_you", held, name(&terms["payee"]));
                add(i);
            }
        }
        if due > 0 && is(&terms["payee"]) {
            let mut i = mine("send_released", &["release"]);
            i.amount = Some(due.to_string());
            add(i);
        }
    }
    for case in snapshot["cases"].as_array().into_iter().flatten() {
        let status = number(&case["status"]);
        let (id, lot_id) = (number(&case["id"]) as u32, number(&case["lot"]) as u32);
        let Some(lot) = project.lot(lot_id) else { continue };
        let value = amount(&case["amount"]);
        let mut i = item("answer_claim", format!("case:{id}"), &["answer"]);
        i.lot = lot_id;
        i.case = Some(id);
        i.amount = (value > 0).then(|| value.to_string());
        if status == 0 && is(&lot["terms"]["payee"]) {
            i.deadline = Some(number(&case["opened_at"]) + number(&periods["answer"]));
            i.if_nothing = then("goes_to_adjudicator", value, None);
            add(i);
        } else if status == 1 && !judges.is_empty() {
            // The contract works it out the same way: whose turn it is by the time passed.
            let decide = number(&periods["decide"]).max(1);
            let contested = number(&case["contested_at"]);
            let turn = (now.saturating_sub(contested) / decide) as usize;
            if judges.get(turn).is_some_and(|judge| is(judge)) {
                let completion = number(&case["kind"]) == 1;
                i.kind = if completion { "decide_completion" } else { "decide_claim" };
                i.actions = vec![i.kind];
                i.deadline = Some(contested + decide * (turn as u64 + 1));
                let code = if turn + 1 < judges.len() { "next_adjudicator" } else { "claim_lapses" };
                i.if_nothing = then(code, value, None);
                add(i);
            }
        }
    }
    for one in payments(project, company, &account, now) {
        add(one);
    }
    for proposal in snapshot["proposals"].as_array().into_iter().flatten() {
        let ends = number(&proposal["proposed_at"]) + 2 * number(&periods["object"]);
        if number(&proposal["status"]) != 0 || ends <= now {
            continue;
        }
        let id = number(&proposal["id"]) as u32;
        let change = &proposal["change"];
        let kind = change[0].as_str().unwrap_or_default();
        let lot_id = if kind == "Client" { 0 } else { number(&change[1]) as u32 };
        let lot = project.lot(lot_id);
        let agreed = proposal["agreed"].as_array().is_some_and(|a| a.iter().any(&is));
        let objects = match kind {
            "Payee" => lot.is_some_and(|l| is(&l["terms"]["payee"])),
            "Client" => is(&snapshot["client"]),
            _ => false,
        };
        let agrees = !agreed
            && lot.is_some_and(|l| {
                let both = is(&l["payer"]) || is(&l["terms"]["payee"]);
                let with_client = client && l["approved"] == true && !l["parent"].is_null();
                match kind {
                    "LongStop" | "Certifier" => both || with_client,
                    "Payee" => is(&l["payer"]) || (client && l["approved"] == true),
                    _ => false,
                }
            });
        let mut i = item("object_change", format!("change:{id}"), &["object"]);
        i.lot = lot_id;
        i.case = Some(id);
        if objects {
            i.deadline = Some(number(&proposal["proposed_at"]) + number(&periods["object"]));
            i.if_nothing = then("change_passes", 0, None);
            add(i);
        } else if agrees
            || (kind == "Client" && !agreed && !client && lot_id == 0 && !is(&snapshot["client"]))
        {
            let company_of_site = project.chain_lots().iter().any(|l| is(&l["terms"]["payee"]));
            if kind == "Client" && !company_of_site {
                continue;
            }
            i.kind = "agree_change";
            i.actions = vec!["agree"];
            i.deadline = Some(ends);
            i.if_nothing = then("change_runs_out", 0, None);
            add(i);
        }
    }
    items
}

/// What a company has to do about applications for payment: its own, those below it, and as the client
/// the one it can pay with one press.
fn payments(project: &Project, company: &str, account: &str, now: u64) -> Vec<Item> {
    let mut items = Vec::new();
    let Some(snapshot) = &project.snapshot else { return items };
    let all = application::of(snapshot);
    let is = |v: &Value| !account.is_empty() && v.as_str() == Some(account);
    let client = project.client_now() == company;
    let of = |kind: &'static str, lot: u32, actions: &[&'static str]| {
        let mut i = item(kind, format!("lot:{lot}:{kind}"), actions);
        i.lot = lot;
        i
    };
    for lot in project.chain_lots() {
        let id = number(&lot["id"]) as u32;
        let parent = lot["parent"].as_u64().and_then(|p| u32::try_from(p).ok());
        let status = number(&lot["status"]);
        let latest = all.iter().find(|a| a.lot == id);
        let live = latest.filter(|a| a.live(now));
        // The payee: ask again after it came back or ran out, or ask for the first time.
        let came_back = latest.is_some_and(|a| matches!(a.state_at(now), "returned" | "expired"));
        let never = latest.is_none()
            && status == 1
            && number(&lot["invoices"]) == 0
            && number(&lot["applied_at"]) == 0;
        if (1..=3).contains(&status) && is(&lot["terms"]["payee"]) && (came_back || never) {
            items.push(of("apply", id, &["apply_payment"]));
        }
        let Some(one) = live else { continue };
        if application::locked_by(&all, parent, id, now).is_some() {
            continue;
        }
        let pays = if parent.is_none() { client } else { is(&lot["payer"]) };
        if !pays {
            continue;
        }
        // Left out on purpose by one's own application: nothing to do here any more.
        let above = all.iter().find(|a| Some(a.lot) == parent && a.live(now));
        if above.is_some_and(|a| a.left_out.contains(&id)) {
            continue;
        }
        let mut i = if parent.is_none() {
            of("pay_application", id, &["pay_application", "return_application"])
        } else {
            of("include_share", id, &["apply_payment", "pay_application", "return_application"])
        };
        i.amount = Some(one.gross.clone());
        i.deadline = Some(one.valid_until);
        i.if_nothing = then("application_runs_out", 0, None);
        items.push(i);
    }
    items
}

/// Soonest first; what has no date after it, oldest first.
pub fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| {
        let key = |i: &Item| (i.deadline.is_none(), i.deadline, i.at);
        key(a).cmp(&key(b)).then_with(|| a.key.cmp(&b.key))
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::{preview::Periods, views::Company};

    fn project(cases: Value, status: u64) -> Project {
        let company = |id: &str| {
            (id.to_string(), Company { id: id.into(), name: id.into(), account: Some(format!("C{id}")) })
        };
        let snapshot = json!({
            "client": "Cclient",
            "terms": {"periods": {"certify": "10", "answer": "10", "decide": "10", "object": "10"},
                "adjudicators": ["Cj1", "Cj2"]},
            "lots": [{"id": 1, "status": status, "parent": null, "approved": true, "payer": "Cclient",
                "applied_at": "100", "defects_end": "0", "held": "100", "due": "0",
                "terms": {"payee": "Cmain", "certifier": "Ceng", "first_bps": 5000, "long_stop": "900"}}],
            "cases": cases, "proposals": [],
        });
        Project {
            id: "pj_1".into(),
            client: "client".into(),
            name: "School".into(),
            site_address: String::new(),
            site: Some("CSITE".into()),
            periods: Periods::default(),
            min_own: 0,
            agreement_doc: String::new(),
            version: 1,
            companies: BTreeMap::from(["client", "main", "eng", "j1", "j2"].map(company)),
            parties: vec![],
            adjudicators: vec![],
            drafts: vec![],
            labels: BTreeMap::new(),
            snapshot: Some(snapshot),
            read_at: 0,
            invited: vec![],
        }
    }

    fn kinds(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.kind).collect()
    }

    #[test]
    fn each_duty_goes_to_the_one_who_has_it() {
        let p = project(json!([]), 2);
        let certify = of(&p, "eng", 105, 1);
        assert_eq!(kinds(&certify), ["certify"]);
        assert_eq!(certify[0].deadline, Some(110));
        assert_eq!(certify[0].if_nothing.amount.as_deref(), Some("50"));
        assert!(of(&p, "main", 105, 1).is_empty() && of(&p, "client", 105, 1).is_empty());
    }

    #[test]
    fn a_claim_waits_for_the_payee_and_then_for_the_adjudicator_in_charge() {
        let waiting =
            json!([{"id": 1, "lot": 1, "kind": 0, "status": 0, "amount": "40", "opened_at": "200"}]);
        assert_eq!(kinds(&of(&project(waiting, 1), "main", 205, 1)), ["rejected", "answer_claim"]);
        let contested =
            json!([{"id": 1, "lot": 1, "kind": 0, "status": 1, "amount": "40", "contested_at": "200"}]);
        let p = project(contested, 3);
        assert_eq!(kinds(&of(&p, "j1", 205, 1)), ["decide_claim"]);
        assert!(of(&p, "j1", 215, 1).is_empty(), "his time is over");
        assert_eq!(kinds(&of(&p, "j2", 215, 1)), ["decide_claim"]);
    }
}
