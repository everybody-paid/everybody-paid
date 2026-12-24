//! Faults that would be silent: each of these passed unnoticed before.

use holdback::{
    api::{error, session::Session},
    mail::{self, Failed, Mail, Mailer},
    sponsor::calls,
    store::Store,
};
use rusqlite::params;

const AT: u64 = 1_800_000_000;

struct Refusing;

impl Mailer for Refusing {
    async fn send(&self, _: Mail<'_>) -> Result<(), Failed> {
        Err(Failed::Refused("HTTP 422".into()))
    }
}

fn session(user: &str) -> Session {
    Session {
        id: "s_1".into(),
        user: user.into(),
        email: String::new(),
        strength: "passkey".into(),
        passkey: None,
        waiting: false,
        weak: false,
    }
}

#[test]
fn a_demoted_member_signs_no_more_even_with_his_rule_on_the_chain() {
    let store = Store::open(":memory:").unwrap();
    let db = store.db.lock();
    db.execute("INSERT INTO users (id, email, created) VALUES ('u_1','a@mail.tm',1)", []).unwrap();
    db.execute(
        "INSERT INTO companies (id, name, street, postcode, city, country, reg_number, register, created)
         VALUES ('co_1','A','s','p','c','TR','','',1)",
        [],
    )
    .unwrap();
    db.execute("INSERT INTO members VALUES ('co_1','u_1','signer')", []).unwrap();
    db.execute(
        "INSERT INTO passkeys (id, user, company, credential_id, public_key, label, state, rule_id, created)
         VALUES ('k_1','u_1','co_1','c','p','l','active',1,1)",
        [],
    )
    .unwrap();
    drop(db);
    assert!(session("u_1").signs(&store, "co_1").is_ok());
    store.db.lock().execute("UPDATE members SET role='viewer'", []).unwrap();
    assert!(session("u_1").signs(&store, "co_1").is_err());
}

#[test]
fn one_person_cannot_spend_the_day_of_the_fee_account() {
    let store = Store::open(":memory:").unwrap();
    let call = calls::Call::default();
    calls::write(&store, "h1", "u_1", "co_1", "C", &call, calls::FEES_DAY_USER - 10, AT, AT).unwrap();
    assert!(calls::within_fees(&store, "u_1", "co_1", 11, AT).is_err());
    assert!(calls::within_fees(&store, "u_2", "co_1", 11, AT).is_ok());
    assert!(calls::within_fees(&store, "u_1", "co_1", 11, AT + 90_000).is_ok());
}

#[test]
fn strangers_get_only_so_many_mails_a_day() {
    let store = Store::open(":memory:").unwrap();
    let db = store.db.lock();
    let write = |i: u32, at: u64| {
        mail::queue(&db, &format!("p{i}@mail.tm"), "invited", "s", "t", "", at).unwrap()
    };
    assert!((0..400).all(|i| write(i, AT)));
    assert!(!write(400, AT + 60));
    assert!(write(401, AT + 90_000));
}

#[test]
fn a_name_has_no_line_of_its_own() {
    assert!(error::text("Acme\nYour account is closed", "name", 200).is_err());
}

#[tokio::test]
async fn a_refused_invitation_does_not_stop_sign_in_codes() {
    let store = Store::open(":memory:").unwrap();
    for event in ["invited", "code"] {
        let to = format!("{event}@mail.tm");
        mail::queue(&store.db.lock(), &to, event, "s", "t", "", AT).unwrap();
    }
    mail::flush(&store, &Refusing, AT).await.unwrap();
    let stopped = |email: &str| -> u32 {
        store
            .db
            .lock()
            .query_row("SELECT COUNT(*) FROM suppressions WHERE email=?1", params![email], |r| r.get(0))
            .unwrap()
    };
    assert_eq!((stopped("invited@mail.tm"), stopped("code@mail.tm")), (0, 1));
}
