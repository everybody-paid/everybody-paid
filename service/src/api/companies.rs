//! Companies: their data (stated by the company, checked against no register), their account on the
//! chain, their members, and the test money.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{
    error::{bad, changed, exists, mismatch, not_found, slow_down, text, Answer, ApiError, Body, Result},
    rows,
    session::{Role, Session},
    Shared,
};
use crate::{accounts, funds, keyring, sponsor::now};

const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";
const TEST_MONEY_A_DAY: u32 = 10;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    name: String,
    street: String,
    postcode: String,
    city: String,
    country: String,
    registration_number: String,
    #[serde(default)]
    register: String,
    version: Option<u32>,
}

impl Data {
    fn checked(mut self) -> Result<Self> {
        self.name = text(&self.name, "name", 200)?;
        self.street = text(&self.street, "street", 200)?;
        self.postcode = text(&self.postcode, "postcode", 20)?;
        self.city = text(&self.city, "city", 100)?;
        // Not everybody has one: a public body, a sole arbitrator.
        self.registration_number =
            self.registration_number.trim().chars().filter(|c| !c.is_control()).take(80).collect();
        self.register = self.register.trim().chars().filter(|c| !c.is_control()).take(120).collect();
        self.country = self.country.trim().to_uppercase();
        if self.country.len() != 2 || !COUNTRIES.split(' ').any(|c| c == self.country) {
            return Err(bad("country is a two letter code such as DE or TR").field("country"));
        }
        Ok(self)
    }
}

pub async fn create(State(app): State<Shared>, session: Session, Body(data): Body<Data>) -> Answer {
    session.strong()?;
    let data = data.checked()?;
    let id = keyring::id("co_")?;
    app.store.db.write(|db| {
        let have: u32 =
            db.query_row("SELECT COUNT(*) FROM members WHERE user=?1", [&session.user], |r| r.get(0))?;
        if have >= 20 {
            return Err(bad("twenty companies per person are the most"));
        }
        db.execute(
            "INSERT INTO companies (id,name,street,postcode,city,country,reg_number,register,created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                id,
                data.name,
                data.street,
                data.postcode,
                data.city,
                data.country,
                data.registration_number,
                data.register,
                now() as i64
            ],
        )?;
        db.execute("INSERT INTO members VALUES (?1,?2,'admin')", params![id, session.user])?;
        // A passkey registered before its company belongs to this one.
        db.execute(
            "UPDATE passkeys SET company=?1 WHERE user=?2 AND company IS NULL",
            params![id, session.user],
        )?;
        Ok::<_, ApiError>(())
    })?;
    Ok(Json(json!({"id": id})))
}

pub async fn one(State(app): State<Shared>, session: Session, Path(id): Path<String>) -> Answer {
    let role = session.role(&app.store, &id)?;
    let db = app.store.db.lock();
    let mut company = rows(
        &db,
        "SELECT json_object('id',id,'name',name,'street',street,'postcode',postcode,'city',city,
           'country',country,'registrationNumber',reg_number,'register',register,'account',account,
           'version',version) FROM companies WHERE id=?1",
        [&id],
    )?
    .pop()
    .ok_or_else(|| not_found("there is no such company"))?;
    company["members"] = rows(
        &db,
        "SELECT json_object('userId',u.id,'name',u.name,'email',u.email,'role',m.role,
           'signer',json(CASE WHEN EXISTS(SELECT 1 FROM passkeys p WHERE p.user=u.id AND p.company=m.company
             AND p.state='active' AND p.rule_id IS NOT NULL) THEN 'true' ELSE 'false' END))
         FROM members m JOIN users u ON u.id=m.user WHERE m.company=?1 ORDER BY u.name, u.email",
        [&id],
    )?
    .into();
    company["devices"] = rows(
        &db,
        "SELECT json_object('passkeyId',p.id,'userId',p.user,'label',p.label,'state',p.state,'ruleId',p.rule_id,
           'publicKey',p.public_key,'credentialId',p.credential_id,'lastUsed',p.used)
         FROM passkeys p WHERE p.company=?1 ORDER BY p.created",
        [&id],
    )?
    .into();
    company["role"] = json!(role.name());
    Ok(Json(company))
}

pub async fn update(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(data): Body<Data>,
) -> Result<StatusCode> {
    session.admin(&app.store, &id)?;
    let data = data.checked()?;
    let version = data.version.ok_or_else(|| bad("version is missing").field("version"))?;
    let done = app.store.db.lock().execute(
        "UPDATE companies SET name=?3,street=?4,postcode=?5,city=?6,country=?7,reg_number=?8,register=?9,
         version=version+1 WHERE id=?1 AND version=?2",
        params![
            id,
            version,
            data.name,
            data.street,
            data.postcode,
            data.city,
            data.country,
            data.registration_number,
            data.register
        ],
    )?;
    if done == 0 {
        return Err(changed("somebody else changed this in the meantime; look again").field("version"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    account: String,
    credential_id: String,
    public_key: String,
}

/// The account made in the browser becomes the company's, after the chain shows that it runs our account
/// code and that its first rule holds this person's passkey.
pub async fn set_account(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(body): Body<Account>,
) -> Result<StatusCode> {
    session.admin(&app.store, &id)?;
    let credential = keyring::unb64(&body.credential_id)
        .ok_or_else(|| bad("that is not a credential id").field("credentialId"))?;
    let public = body.public_key.to_lowercase();
    let passkey: Option<String> = app
        .store
        .db
        .lock()
        .query_row(
            "SELECT id FROM passkeys WHERE user=?1 AND credential_id=?2 AND public_key=?3 AND state='active'",
            params![session.user, keyring::b64(&credential), public],
            |r| r.get(0),
        )
        .optional()?;
    let passkey = passkey.ok_or_else(|| mismatch("register this passkey first").field("credentialId"))?;
    if !accounts::is_account(&app.chain, &body.account).await? {
        return Err(mismatch("that is not a company account of Everybody Paid").field("account"));
    }
    let rule = accounts::rule(&app.chain, &body.account, 0).await?;
    if !rule.is_some_and(|rule| accounts::holds(&rule, &public, &credential)) {
        return Err(mismatch("the account does not answer to this passkey").field("account"));
    }
    app.store.db.write(|db| {
        let taken: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM companies WHERE account=?1 OR (id=?2 AND account IS NOT NULL))",
            params![body.account, id],
            |r| r.get(0),
        )?;
        if taken {
            return Err(exists("this company or this account is set up already"));
        }
        db.execute(
            "UPDATE companies SET account=?2, version=version+1 WHERE id=?1",
            params![id, body.account],
        )?;
        db.execute("UPDATE passkeys SET company=?2, rule_id=0 WHERE id=?1", params![passkey, id])?;
        Ok::<_, ApiError>(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// 1,000 test USDC for the company account, at most ten times a day. Test network only.
pub async fn test_money(State(app): State<Shared>, session: Session, Path(id): Path<String>) -> Answer {
    session.admin(&app.store, &id).or_else(|_| session.signs(&app.store, &id))?;
    let account: Option<String> =
        app.store.db.lock().query_row("SELECT account FROM companies WHERE id=?1", [&id], |r| r.get(0))?;
    let account = account.ok_or_else(|| mismatch("the company has no account yet"))?;
    let what = format!("money:{id}:{}", now() / 86_400);
    // Booked before it is sent, so that two clicks cannot both be the tenth.
    let count = app.store.db.write(|db| {
        let count: u32 =
            db.query_row("SELECT at FROM done WHERE what=?1", [&what], |r| r.get(0)).optional()?.unwrap_or(0);
        db.execute("INSERT OR REPLACE INTO done VALUES (?1,?2)", params![what, count + 1])?;
        Ok::<_, rusqlite::Error>(count)
    })?;
    if count >= TEST_MONEY_A_DAY {
        return Err(slow_down("ten times a day is the most; come back tomorrow"));
    }
    let hash = funds::send(&app.chain, &account, 1_000 * funds::UNIT).await?;
    Ok(Json(json!({"hash": hash})))
}

/// Who may be given which role, and what happens to the last admin.
pub fn keeps_an_admin(db: &rusqlite::Connection, company: &str, without: &str) -> Result<()> {
    let other: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM members WHERE company=?1 AND role='admin' AND user!=?2)",
        params![company, without],
        |r| r.get(0),
    )?;
    if other {
        Ok(())
    } else {
        Err(changed("a company needs an admin; name another one first").code("last_admin"))
    }
}

pub fn role_named(text: &str) -> Result<Role> {
    Role::parse(text).ok_or_else(|| bad("role is admin, signer, preparer or viewer").field("role"))
}
