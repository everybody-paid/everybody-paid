//! A building site with its people and its money, and the checks that hold after every step.

use holdback_site::{
    error::Error,
    interface::SiteClient,
    types::{Key, Lot, LotTerms, Periods, Terms},
    Site,
};
use soroban_sdk::{
    testutils::{Address as _, EnvTestConfig, IssuerFlags, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    Address, BytesN, Env, InvokeError, String, TryFromVal, Val, Vec,
};

pub const DAY: u64 = 86_400;
/// One whole unit of a token with 7 decimals.
pub const U: i128 = 10_000_000;
/// An approval that does not get in the way of a test about something else.
pub const NO_LIMIT: i128 = 1_000_000_000 * U;
pub const START: u64 = 1_800_000_000;

pub const CERTIFY: u64 = 28 * DAY;
pub const ANSWER: u64 = 14 * DAY;
pub const DECIDE: u64 = 28 * DAY;
pub const OBJECT: u64 = 28 * DAY;
pub const DEFECTS: u64 = 365 * DAY;
pub const LONG_STOP: u64 = START + 1_000 * DAY;

pub struct World {
    pub e: Env,
    pub site: SiteClient<'static>,
    pub token: TokenClient<'static>,
    pub sac: StellarAssetClient<'static>,
    pub client: Address,
    pub main: Address,
    pub sub: Address,
    pub subsub: Address,
    pub engineer: Address,
    pub judges: [Address; 2],
}

pub fn env() -> Env {
    let e = Env::new_with_config(EnvTestConfig { capture_snapshot_at_drop: false });
    e.ledger().set_timestamp(START);
    e
}

pub fn doc(e: &Env, n: u8) -> BytesN<32> {
    BytesN::from_array(e, &[n; 32])
}

pub fn terms(e: &Env, client: &Address, token: &Address, judges: &[Address]) -> Terms {
    let mut list = Vec::new(e);
    for j in judges {
        list.push_back(j.clone());
    }
    Terms {
        title: String::from_str(e, "Riverside School"),
        client: client.clone(),
        token: token.clone(),
        deed: doc(e, 1),
        adjudicators: list,
        periods: Periods { certify: CERTIFY, answer: ANSWER, decide: DECIDE, object: OBJECT },
        min_own_bps: 2_000,
        vault: None,
    }
}

/// The contract error of a `try_` call that has to fail.
pub fn err<T: std::fmt::Debug, C: std::fmt::Debug>(
    result: Result<Result<T, C>, Result<Error, InvokeError>>,
) -> Error {
    match result {
        Err(Ok(error)) => error,
        other => panic!("expected a contract error, got {other:?}"),
    }
}

impl World {
    pub fn new() -> World {
        let e = env();
        e.mock_all_auths();
        let issuer = e.register_stellar_asset_contract_v2(Address::generate(&e));
        issuer.issuer().set_flag(IssuerFlags::RevocableFlag);
        let token = TokenClient::new(&e, &issuer.address());
        let sac = StellarAssetClient::new(&e, &issuer.address());
        let new = || Address::generate(&e);
        let (client, main, sub, subsub, engineer) = (new(), new(), new(), new(), new());
        let judges = [new(), new()];
        let id = e.register(Site, (terms(&e, &client, &issuer.address(), &judges),));
        let site = SiteClient::new(&e, &id);
        for who in [&client, &main, &sub, &subsub] {
            sac.mint(who, &(1_000_000 * U));
        }
        World { site, token, sac, client, main, sub, subsub, engineer, judges, e }
    }

    pub fn lot_terms(&self, payee: &Address) -> LotTerms {
        LotTerms {
            label: String::from_str(&self.e, "works"),
            payee: payee.clone(),
            certifier: self.engineer.clone(),
            rate_bps: 500,
            first_bps: 5_000,
            defects: DEFECTS,
            long_stop: LONG_STOP,
            deed: doc(&self.e, 2),
        }
    }

    /// Offered, accepted and, below another lot, approved by the client.
    pub fn open(&self, parent: Option<u32>, payee: &Address) -> u32 {
        self.open_with(parent, &self.lot_terms(payee))
    }

    pub fn open_with(&self, parent: Option<u32>, terms: &LotTerms) -> u32 {
        let id = self.site.offer_lot(&parent, terms);
        self.site.accept_lot(&id, &terms.payee);
        if parent.is_some() {
            self.site.approve_lot(&id, &NO_LIMIT);
        }
        id
    }

    /// Client, main contractor, electrician.
    pub fn chain(&self) -> (u32, u32) {
        let root = self.open(None, &self.main);
        let below = self.open(Some(root), &self.sub);
        (root, below)
    }

    /// The worked example: 1,000 from the client, 600 from the main contractor.
    pub fn paid_chain(&self) -> (u32, u32) {
        let (root, below) = self.chain();
        self.pay(root, 1_000 * U);
        self.pay(below, 600 * U);
        (root, below)
    }

    pub fn pay(&self, lot: u32, gross: i128) {
        let number = self.site.lot(&lot).invoices + 1;
        self.site.pay_invoice(&lot, &number, &gross, &doc(&self.e, 3));
        self.check();
    }

    pub fn now(&self) -> u64 {
        self.e.ledger().timestamp()
    }

    pub fn wait(&self, seconds: u64) {
        self.e.ledger().set_timestamp(self.now() + seconds);
    }

    /// What lies in the storage of the site, without what time would still move.
    pub fn stored<T: TryFromVal<Env, Val>>(&self, key: &Key) -> T {
        self.e.as_contract(&self.site.address, || self.e.storage().persistent().get(key).expect("stored"))
    }

    pub fn balance(&self, who: &Address) -> i128 {
        self.token.balance(who)
    }

    pub fn lot(&self, id: u32) -> Lot {
        self.site.lot(&id)
    }

    /// Properties 1 and 2 of docs/DESIGN.md, against the real balance of the account.
    pub fn check(&self) {
        let state = self.site.site();
        let mut owed = 0;
        let mut id = 1;
        while id <= state.lots {
            for lot in self.site.lots(&id, &20).iter() {
                // the stored money, without what time would still move inside the lot
                owed += lot.held + lot.reserved + lot.due;
                let out = lot.held
                    + lot.reserved
                    + lot.due
                    + lot.passed_down
                    + lot.released
                    + lot.awarded
                    + lot.refunded;
                assert_eq!(out, lot.paid_in + lot.from_above, "lot {} does not balance", lot.id);
                assert!(lot.returned_above <= lot.from_above);
            }
            id += 20;
        }
        assert_eq!(state.owed, owed, "owed");
        assert_eq!(self.balance(&self.site.address), owed, "account");
    }
}
