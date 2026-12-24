//! A project as one company may see it: the store's part (names, drafts) joined with the chain's.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::{
    preview::Periods,
    rights::{self, Seat, Sight},
    store::Store,
};

#[derive(Clone, Debug)]
pub struct Company {
    pub id: String,
    pub name: String,
    pub account: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub id: String,
    pub parent: Option<u32>,
    pub body: Value,
    pub version: u32,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub client: String,
    pub name: String,
    pub site_address: String,
    pub site: Option<String>,
    pub periods: Periods,
    pub min_own: u32,
    pub agreement_doc: String,
    pub version: u32,
    /// Companies by id: everybody who has a role or an account on the site.
    pub companies: BTreeMap<String, Company>,
    pub parties: Vec<(String, String)>,
    pub adjudicators: Vec<String>,
    pub drafts: Vec<Draft>,
    pub labels: BTreeMap<u32, String>,
    pub snapshot: Option<Value>,
    pub read_at: u64,
    /// Who invited whom onto this project and was accepted: (inviting company, company that came).
    pub invited: Vec<(String, String)>,
}

pub fn title(name: &str) -> String {
    cut(name, 64)
}

/// At most `bytes` bytes, cut between characters.
pub fn cut(text: &str, bytes: usize) -> String {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn company(db: &Connection, column: &str, value: &str) -> rusqlite::Result<Option<Company>> {
    let sql = format!("SELECT id, name, account FROM companies WHERE {column}=?1");
    db.query_row(&sql, [value], |r| Ok(Company { id: r.get(0)?, name: r.get(1)?, account: r.get(2)? }))
        .optional()
}

/// Every address the site names.
fn accounts(snapshot: &Value) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut add = |v: &Value| found.extend(v.as_str().map(String::from));
    add(&snapshot["client"]);
    snapshot["terms"]["adjudicators"].as_array().into_iter().flatten().for_each(&mut add);
    for lot in snapshot["lots"].as_array().into_iter().flatten() {
        add(&lot["payer"]);
        add(&lot["terms"]["payee"]);
        add(&lot["terms"]["certifier"]);
    }
    found
}

pub fn load(store: &Store, id: &str) -> Result<Option<Project>> {
    let db = store.db.lock();
    let found = db
        .query_row(
            "SELECT client,name,site_address,site,periods,min_own,agreement_doc,version FROM projects WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, u32>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, u32>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((client, name, site_address, site, periods, min_own, agreement_doc, version)) = found else {
        return Ok(None);
    };
    let mut query = db.prepare(
        "SELECT company, role FROM project_parties WHERE project=?1 ORDER BY role, position, company",
    )?;
    let parties: Vec<(String, String)> =
        query.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut query =
        db.prepare("SELECT id,parent,json,version FROM lot_drafts WHERE project=?1 ORDER BY created, id")?;
    let drafts = query
        .query_map([id], |r| {
            let body: String = r.get(2)?;
            Ok(Draft {
                id: r.get(0)?,
                parent: r.get(1)?,
                body: serde_json::from_str(&body).unwrap_or_default(),
                version: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (mut snapshot, mut read_at) = (None, 0);
    let mut labels = BTreeMap::new();
    if let Some(site) = &site {
        let text: Option<String> = db
            .query_row("SELECT snapshot FROM sites WHERE site=?1", [site], |r| r.get(0))
            .optional()?
            .flatten();
        snapshot = text.map(|t| serde_json::from_str::<Value>(&t)).transpose()?;
        read_at = snapshot.as_ref().and_then(|s| s["readAt"].as_u64()).unwrap_or(0);
        let mut query = db.prepare("SELECT lot, label FROM lots_meta WHERE site=?1")?;
        labels = query
            .query_map(params![site], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<u32, String>>>()?;
    }
    let mut companies = BTreeMap::new();
    let mut ids: BTreeSet<String> = parties.iter().map(|(c, _)| c.clone()).collect();
    ids.insert(client.clone());
    for draft in &drafts {
        for key in ["payeeCompanyId", "certifierCompanyId"] {
            ids.extend(draft.body[key].as_str().map(String::from));
        }
    }
    for id in ids {
        if let Some(found) = company(&db, "id", &id)? {
            companies.insert(id, found);
        }
    }
    for account in snapshot.as_ref().map(accounts).unwrap_or_default() {
        if let Some(found) = company(&db, "account", &account)? {
            companies.insert(found.id.clone(), found);
        }
    }
    let mut query = db.prepare(
        "SELECT company, accepted_company FROM invitations
         WHERE project=?1 AND state='accepted' AND accepted_company IS NOT NULL",
    )?;
    let invited: Vec<(String, String)> =
        query.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (_, accepted) in &invited {
        if let Some(found) = company(&db, "id", accepted)? {
            companies.insert(accepted.clone(), found);
        }
    }
    let adjudicators = parties.iter().filter(|(_, r)| r == "adjudicator").map(|(c, _)| c.clone()).collect();
    Ok(Some(Project {
        id: id.to_string(),
        client,
        name,
        site_address,
        site,
        periods: serde_json::from_str(&periods)?,
        min_own,
        agreement_doc,
        version,
        companies,
        parties,
        adjudicators,
        drafts,
        labels,
        snapshot,
        read_at,
        invited,
    }))
}

impl Project {
    pub fn by_account(&self, account: &str) -> Option<&Company> {
        self.companies.values().find(|c| c.account.as_deref() == Some(account))
    }

    pub fn name_of(&self, account: &str) -> Option<String> {
        self.by_account(account).map(|c| c.name.clone())
    }

    pub fn chain_lots(&self) -> &[Value] {
        self.snapshot.as_ref().and_then(|s| s["lots"].as_array()).map_or(&[], Vec::as_slice)
    }

    pub fn lot(&self, id: u32) -> Option<&Value> {
        self.chain_lots().iter().find(|l| l["id"].as_u64() == Some(u64::from(id)))
    }

    fn id_of(&self, account: &Value) -> Option<String> {
        account.as_str().and_then(|a| self.by_account(a)).map(|c| c.id.clone())
    }

    /// The client of today: the chain's once the site is open.
    pub fn client_now(&self) -> String {
        self.snapshot.as_ref().and_then(|s| self.id_of(&s["client"])).unwrap_or_else(|| self.client.clone())
    }

    fn seats(&self) -> BTreeMap<u32, Seat> {
        self.chain_lots()
            .iter()
            .filter_map(|lot| {
                let id = u32::try_from(lot["id"].as_u64()?).ok()?;
                let seat = Seat {
                    parent: lot["parent"].as_u64().and_then(|p| u32::try_from(p).ok()),
                    payee: self.id_of(&lot["terms"]["payee"]),
                    certifier: self.id_of(&lot["terms"]["certifier"]),
                };
                Some((id, seat))
            })
            .collect()
    }

    pub fn roles(&self, company: &str) -> Vec<String> {
        let mut roles: Vec<String> = self
            .parties
            .iter()
            .filter(|(c, r)| c == company && r != "client")
            .map(|(_, r)| r.clone())
            .collect();
        if self.client_now() == company {
            roles.insert(0, "client".into());
        }
        let seats = self.seats();
        for (role, has) in [
            ("contractor", seats.values().any(|s| s.payee.as_deref() == Some(company))),
            ("certifier", seats.values().any(|s| s.certifier.as_deref() == Some(company))),
        ] {
            if has && !roles.iter().any(|r| r == role) {
                roles.push(role.into());
            }
        }
        roles
    }

    pub fn sight(&self, company: &str) -> Sight {
        let cases: BTreeSet<u32> = self
            .snapshot
            .as_ref()
            .and_then(|s| s["cases"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|c| c["lot"].as_u64().and_then(|l| u32::try_from(l).ok()))
            .collect();
        rights::sight(company, &self.roles(company), &self.seats(), &cases)
    }

    /// The drafts a company may see: its own as payer, those naming it, and all for the client.
    pub fn draft_visible(&self, draft: &Draft, company: &str) -> bool {
        company == self.client_now()
            || self.payer_of(draft.parent).as_deref() == Some(company)
            || draft.body["payeeCompanyId"] == json!(company)
            || draft.body["certifierCompanyId"] == json!(company)
    }

    /// Who pays a contract below `parent`: the client at the top, otherwise the payee of the one above.
    pub fn payer_of(&self, parent: Option<u32>) -> Option<String> {
        match parent {
            None => Some(self.client_now()),
            Some(p) => self.lot(p).and_then(|l| self.id_of(&l["terms"]["payee"])),
        }
    }

    pub fn view(&self, company: &str) -> Value {
        let sight = self.sight(company);
        let visible = |lot: &Value| lot.as_u64().is_some_and(|l| sight.lots.contains(&(l as u32)));
        let mut snapshot = self.snapshot.clone().unwrap_or(Value::Null);
        // Applications have their own route, which knows who may read which.
        if let Some(object) = snapshot.as_object_mut() {
            object.remove("applications");
        }
        for (list, key) in [("lots", "id"), ("cases", "lot")] {
            if let Some(items) = snapshot.get_mut(list).and_then(Value::as_array_mut) {
                items.retain(|item| visible(&item[key]));
            }
        }
        if let Some(items) = snapshot.get_mut("proposals").and_then(Value::as_array_mut) {
            items.retain(|p| sight.all || visible(&p["change"][1]) || p["change"][0] == json!("Client"));
        }
        let lots: Vec<Value> = self
            .chain_lots()
            .iter()
            .filter(|l| visible(&l["id"]))
            .map(|lot| {
                let mut lot = lot.clone();
                let id = lot["id"].as_u64().unwrap_or(0) as u32;
                let company = |v: &Value| v.as_str().and_then(|a| self.by_account(a));
                for (name, account) in [
                    ("payer", lot["payer"].clone()),
                    ("payee", lot["terms"]["payee"].clone()),
                    ("certifier", lot["terms"]["certifier"].clone()),
                ] {
                    lot[format!("{name}CompanyId")] = json!(company(&account).map(|c| &c.id));
                    lot[format!("{name}Name")] = json!(company(&account).map(|c| &c.name));
                }
                lot["label"] =
                    json!(self.labels.get(&id).map(String::as_str).or(lot["terms"]["label"].as_str()));
                lot
            })
            .collect();
        // Named are the client, the adjudicators, oneself and the companies of the visible contracts.
        let mut named: BTreeSet<String> = self.adjudicators.iter().cloned().collect();
        named.insert(self.client_now());
        named.insert(company.to_string());
        // Those it invited, and those in the contracts it is preparing: they have no contract yet.
        named.extend(self.invited.iter().filter(|(by, _)| by == company).map(|(_, who)| who.clone()));
        for draft in self.drafts.iter().filter(|d| self.draft_visible(d, company)) {
            for key in ["payeeCompanyId", "certifierCompanyId"] {
                named.extend(draft.body[key].as_str().map(String::from));
            }
        }
        for lot in &lots {
            for key in ["payerCompanyId", "payeeCompanyId", "certifierCompanyId"] {
                named.extend(lot[key].as_str().map(String::from));
            }
        }
        let parties: Vec<Value> = self
            .companies
            .values()
            .filter(|c| sight.all || named.contains(&c.id))
            .map(|c| {
                let own: Vec<u64> = lots
                    .iter()
                    .filter(|l| l["payeeCompanyId"] == json!(c.id))
                    .filter_map(|l| l["id"].as_u64())
                    .collect();
                json!({"companyId": c.id, "name": c.name, "account": c.account, "roles": self.roles(&c.id), "lots": own})
            })
            .collect();
        let drafts: Vec<Value> = self
            .drafts
            .iter()
            .filter(|d| self.draft_visible(d, company))
            .map(|d| {
                let mut body = d.body.clone();
                body["id"] = json!(d.id);
                body["parentLot"] = json!(d.parent);
                body["version"] = json!(d.version);
                for key in ["payee", "certifier"] {
                    let id = body[format!("{key}CompanyId")].as_str().map(String::from);
                    body[format!("{key}Name")] =
                        json!(id.and_then(|i| self.companies.get(&i)).map(|c| &c.name));
                }
                body
            })
            .collect();
        json!({
            "id": self.id, "name": self.name, "siteTitle": title(&self.name), "siteAddress": self.site_address,
            "state": if self.site.is_some() { "open" } else { "draft" }, "site": self.site,
            "version": self.version, "periods": self.periods, "minOwnPct": f64::from(self.min_own) / 100.0,
            "agreementDoc": self.agreement_doc, "adjudicators": self.adjudicators,
            "parties": parties, "lots": lots, "drafts": drafts, "snapshot": snapshot,
            "asOf": self.read_at, "complete": snapshot["complete"],
        })
    }
}

/// The projects a company takes part in.
pub fn projects_of(store: &Store, company: &str) -> Result<Vec<String>> {
    let db = store.db.lock();
    let mut query = db.prepare(
        "SELECT id FROM projects WHERE client=?1
         UNION SELECT project FROM project_parties WHERE company=?1 ORDER BY 1",
    )?;
    let ids = query.query_map([company], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_title_is_cut_between_characters() {
        assert_eq!(super::cut("şantiye", 2), "ş");
        assert_eq!(super::cut("abc", 64), "abc");
        assert!(super::title(&"漢".repeat(40)).len() <= 64);
    }
}
