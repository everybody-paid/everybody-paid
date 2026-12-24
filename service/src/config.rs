//! Testnet only. The addresses are those of `deployments/testnet.json`; the environment may replace them.

use std::{env, path::PathBuf};

pub const PASSPHRASE: &str = "Test SDF Network ; September 2015";
pub const EXPLORER: &str = "https://stellar.expert/explorer/testnet";
pub const FRIENDBOT: &str = "https://friendbot.stellar.org";
/// Circle's test USDC: the classic asset and its token contract.
pub const USDC_ISSUER: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
pub const USDC: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
pub const DECIMALS: u32 = 7;
/// The passkey account of OpenZeppelin 0.8.0 and its verifier, both deployed on testnet by others.
pub const ACCOUNT_WASM: &str = "c514d35ea67eaea9bfc1fb3327854c0c06111bc1ddebd4fe217c504c1004b9e1";
pub const WEBAUTHN_VERIFIER: &str = "CC7EKIHQP3TN4CARQDND6CEOY2UXLWWC2X5GHTD5NLAT7BG5GPZIOM3F";

#[derive(Clone, Debug)]
pub struct Config {
    /// One or more RPC servers, tried in order.
    pub rpc: String,
    pub factory: String,
    /// Events before this ledger cannot belong to the factory.
    pub start_ledger: u32,
    pub database: String,
    pub listen: String,
    /// Folder of the built app, delivered if it exists.
    pub app_dir: String,
    /// Public names the service answers to besides localhost and the host of `origin`.
    pub public_hosts: Vec<String>,
    /// Where the app is opened, for example `https://holdback.example`. Passkeys are bound to its host.
    pub origin: String,
    pub data: PathBuf,
    pub key_file: PathBuf,
    pub sponsor_key_file: PathBuf,
    /// `file:<folder>` or `scribase`.
    pub mail: String,
    pub mail_from: String,
    pub mail_url: String,
    /// The key pair of Web Push, and how a push service reaches us.
    pub vapid_key_file: PathBuf,
    pub push_subject: String,
    /// Kept out of `Debug` output by never deriving it from the environment into a log.
    pub mail_key: Secret,
    pub mail_secret_file: Option<PathBuf>,
    pub alarm_email: Option<String>,
    pub backup: Option<PathBuf>,
    /// 86,400 outside tests.
    pub seconds_per_day: u64,
    /// Take the client's address from `X-Forwarded-For`: only behind a proxy of our own.
    pub trust_proxy: bool,
    /// Needed to read `/metrics` from another machine.
    pub metrics_token: Secret,
}

#[derive(Clone, Default)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "(not set)" } else { "(set)" })
    }
}

impl Config {
    pub fn from_env() -> Self {
        let get = |name: &str, fallback: &str| {
            env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| fallback.to_string())
        };
        let set = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        let data = PathBuf::from(get("HOLDBACK_DATA", "data"));
        let file = |name: &str, fallback: &str| set(name).map_or_else(|| data.join(fallback), PathBuf::from);
        let database =
            set("HOLDBACK_DB").unwrap_or_else(|| data.join("holdback.sqlite").to_string_lossy().into_owned());
        let listen = get("HOLDBACK_LISTEN", "127.0.0.1:8787");
        let port = listen.rsplit_once(':').map_or("8787", |(_, p)| p).to_string();
        Config {
            rpc: get(
                "HOLDBACK_RPC",
                "https://soroban-testnet.stellar.org,https://soroban-rpc.testnet.stellar.gateway.fm",
            ),
            factory: get("HOLDBACK_FACTORY", "CBF5267TRV5PMFWUFMX4DVIELGQR24TRO4LYSZHREW2JEAUKES6YM566"),
            // The ledger the built-in factory was made in; a factory of your own needs its own number or 0.
            start_ledger: get("HOLDBACK_START_LEDGER", "6414555").parse().unwrap_or(0),
            database,
            listen,
            app_dir: get("HOLDBACK_APP", "app/dist"),
            public_hosts: get("HOLDBACK_HOSTS", "")
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(String::from)
                .collect(),
            origin: get("HOLDBACK_ORIGIN", &format!("http://localhost:{port}")).trim_end_matches('/').into(),
            key_file: file("HOLDBACK_KEY_FILE", "files.key"),
            sponsor_key_file: file("HOLDBACK_SPONSOR_KEY_FILE", "sponsor.key"),
            mail: get("HOLDBACK_MAIL", &format!("file:{}", data.join("mail").display())),
            mail_from: get("HOLDBACK_MAIL_FROM", "Everybody Paid <paid@localhost>"),
            vapid_key_file: file("HOLDBACK_VAPID_KEY_FILE", "vapid.key"),
            push_subject: get("HOLDBACK_PUSH_SUBJECT", "mailto:operator@localhost"),
            mail_url: get("HOLDBACK_MAIL_URL", "https://api2.mail.scribase.com/emails"),
            mail_key: Secret(set("SCRIBASE_MAIL_SEND_KEY").unwrap_or_default()),
            mail_secret_file: set("HOLDBACK_MAIL_SECRET_FILE").map(PathBuf::from),
            alarm_email: set("HOLDBACK_ALARM_EMAIL"),
            backup: set("HOLDBACK_BACKUP").map(PathBuf::from),
            seconds_per_day: get("HOLDBACK_SECONDS_PER_DAY", "86400")
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .unwrap_or(86_400),
            trust_proxy: get("HOLDBACK_TRUST_PROXY", "0") == "1",
            metrics_token: Secret(set("HOLDBACK_METRICS_TOKEN").unwrap_or_default()),
            data,
        }
    }

    /// The host name passkeys are bound to.
    pub fn rp_id(&self) -> &str {
        let rest = self.origin.split_once("://").map_or(self.origin.as_str(), |(_, r)| r);
        rest.split(['/', ':']).next().unwrap_or(rest)
    }

    pub fn secure(&self) -> bool {
        self.origin.starts_with("https://")
    }
}
