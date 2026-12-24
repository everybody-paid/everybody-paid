//! `holdback serve | demo [--exit] | verify <statement.json> | import <statement.json> | crank |
//! reminders [--days N] | backup <dir> | restore <copy>`

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use anyhow::{bail, Context, Result};
use holdback::{
    api::{self, App, Health, Shared},
    backup,
    chain::Chain,
    check,
    config::{self, Config},
    crank,
    demo::{story, Demo},
    follow, jobs, log,
    mail::Sender,
    push::Vapid,
    record::Statement,
    rpc::Rpc,
    scval, keyring,
    sponsor::{now, policy::Rules, Sponsor},
    store::{Store, Stored},
    verify,
};
use serde_json::json;
use tokio::sync::watch;

const USAGE: &str = "usage: holdback serve | demo [--exit] | verify <statement.json> | \
    import <statement.json> | crank | reminders [--days N] | backup <dir> | restore <copy> | \
    check | rebuild | health";
const SAMPLE: &str = "CCGZKDHXLDUK4CMW35V3A6RFY3NUPI4OUPZ23XOEOGATD3YS27PMBBOX";

async fn connect(config: &Config) -> Result<(Chain, Arc<Store>)> {
    let rpc = Rpc::new(&config.rpc)?;
    rpc.require_testnet().await?;
    if let Some(folder) = Path::new(&config.database).parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)?;
    }
    Ok((Chain::new(rpc)?, Arc::new(Store::open(&config.database)?)))
}

fn rules(config: &Config) -> Rules {
    Rules {
        factory: config.factory.clone(),
        tokens: vec![config::USDC.to_string()],
        account_wasm: config::ACCOUNT_WASM.to_string(),
        webauthn_verifier: config::WEBAUTHN_VERIFIER.to_string(),
    }
}

async fn permanent(config: &Config, chain: &Chain, store: &Arc<Store>) -> Result<Arc<Sponsor>> {
    let path = &config.sponsor_key_file;
    Ok(Arc::new(Sponsor::from_file(path, chain.clone(), store.clone(), rules(config)).await?))
}

/// The wanted address or, if it is taken, one of the ten ports after it.
async fn listen_on(wanted: &str) -> Result<tokio::net::TcpListener> {
    let (host, port) = wanted.rsplit_once(':').context("HOLDBACK_LISTEN needs host:port")?;
    let port: u16 = port.parse().context("HOLDBACK_LISTEN has no port number")?;
    let mut last = None;
    for next in port..=port.saturating_add(10) {
        // The browser is sent to `localhost`, which may mean the IPv6 loopback: nobody else may sit there.
        let other = tokio::net::TcpListener::bind(("::1", next)).await;
        if host == "127.0.0.1" && other.is_err_and(|e| e.kind() == std::io::ErrorKind::AddrInUse) {
            continue;
        }
        match tokio::net::TcpListener::bind(format!("{host}:{next}")).await {
            Ok(listener) => return Ok(listener),
            Err(error) => last = Some(error),
        }
    }
    Err(last.context("no port tried")?)
        .with_context(|| format!("cannot listen on {wanted} or the ten after it"))
}

/// Ctrl-C or the service manager's TERM.
async fn asked_to_stop() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! { _ = interrupt => {}, _ = term.recv() => {} }
            return;
        }
    }
    let _ = interrupt.await;
}

async fn serve(mut config: Config) -> Result<()> {
    let (chain, store) = connect(&config).await?;
    let site_wasm = chain
        .read(&config.factory, "site_wasm", vec![])
        .await
        .context("the factory is not on testnet (was the test network reset?)")?;
    let sponsor = permanent(&config, &chain, &store).await?;
    let listener = listen_on(&config.listen).await?;
    let bound = listener.local_addr()?;
    // Without a public name the origin follows the port that was free.
    if std::env::var_os("HOLDBACK_ORIGIN").is_none() {
        config.origin = format!("http://localhost:{}", bound.port());
    }
    config.listen = bound.to_string();
    std::fs::create_dir_all(&config.data)?;
    let key = keyring::key_file(&config.key_file)?;
    let mail_secret = config.mail_secret_file.as_deref().map(keyring::key_file).transpose()?;
    let sender = Sender::from_config(&config)?;
    let vapid = Vapid::new(&keyring::key_file(&config.vapid_key_file)?, &config.push_subject)?;
    let app: Shared = Arc::new(App {
        site_wasm: site_wasm.as_str().unwrap_or_default().to_string(),
        sample_site: std::env::var("HOLDBACK_SAMPLE_SITE").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| SAMPLE.into()),
        config,
        chain,
        store,
        sponsor,
        key,
        mail_secret,
        counters: Default::default(),
        health: RwLock::new(Health { follower_at: now(), sponsor_ok: true, ..Health::default() }),
        wake: Default::default(),
        pulse: Default::default(),
        vapid,
        sample: Default::default(),
    });
    // The press of the front page can be switched off where its test calls are not wanted.
    if std::env::var("HOLDBACK_SAMPLE_PRESS").map_or(true, |v| v != "0") {
        let factory = app.config.factory.clone();
        tokio::spawn(app.sample.clone().keep(app.sponsor.clone(), app.store.clone(), factory));
    }
    let (stop, stopped) = watch::channel(false);
    // Without the jobs nothing is followed, mailed or backed up: if they die, start the process again.
    let jobs = tokio::spawn(jobs::run(app.clone(), sender, stopped.clone()));
    let worker = tokio::spawn(async move {
        if let Err(error) = jobs.await {
            log::problem("jobs", &format!("{error}"));
            std::process::exit(1);
        }
    });
    let router = api::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let mut server_stop = stopped.clone();
    let server = axum::serve(listener, router).with_graceful_shutdown(async move {
        let _ = server_stop.changed().await;
    });
    log::line("start", json!({"listen": app.config.listen, "origin": app.config.origin}));
    println!("Listening on http://{}", app.config.listen);
    tokio::spawn(async move {
        asked_to_stop().await;
        let _ = stop.send(true);
        // Open live streams would hold the stop up for ever.
        app.pulse.close();
        app.wake.notify_one();
    });
    server.await?;
    let _ = tokio::time::timeout(std::time::Duration::from_secs(60), worker).await;
    log::line("stop", json!({}));
    Ok(())
}

/// For a container's health check: the service answers on its own port and its database does too.
async fn health(config: &Config) -> Result<()> {
    let port = config.listen.rsplit_once(':').map_or("8787", |(_, p)| p);
    let url = format!("http://127.0.0.1:{port}/healthz");
    let answer = reqwest::Client::new().get(url).timeout(std::time::Duration::from_secs(4)).send().await?;
    anyhow::ensure!(answer.status().is_success(), "not healthy: {}", answer.status());
    Ok(())
}

/// Fails when a record or a sum differs from its contract.
async fn compare(chain: &Chain, store: &Store) -> Result<()> {
    let report = check::all(chain, store).await?;
    report.lines.iter().for_each(|line| println!("{line}"));
    println!("{} sites checked against the chain, {} differ", report.sites, report.wrong);
    anyhow::ensure!(report.wrong == 0, "the database does not agree with the chain");
    Ok(())
}

/// Plays `docs/STORY.md` on testnet with test keys of its own and writes `out/`.
async fn demo(config: Config) -> Result<()> {
    let out = PathBuf::from("out");
    let (chain, _) = connect(&Config { database: ":memory:".into(), ..config.clone() }).await?;
    let store = Arc::new(Store::open(":memory:")?);
    let sponsor = Arc::new(Sponsor::new(chain.clone(), store.clone(), rules(&config)).await?);
    println!("Setting up test people and test money ...");
    let demo = Arc::new(Demo::set_up(chain, store, sponsor).await?);
    story::play(&demo, &config.factory, config.start_ledger, &out).await?;
    Ok(())
}

fn read_statement(path: &str) -> Result<Statement> {
    Ok(serde_json::from_slice(&std::fs::read(path).context(path.to_string())?)?)
}

async fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let config = Config::from_env();
    if words == ["health"] {
        return health(&config).await;
    }
    scval::address(&config.factory).context("HOLDBACK_FACTORY is not an address")?;
    match words.as_slice() {
        ["serve"] => serve(config).await,
        ["demo"] => {
            demo(config.clone()).await?;
            serve(config).await
        }
        ["demo", "--exit"] => demo(config).await,
        ["verify", path] => {
            let file = read_statement(path)?;
            let (chain, _) = connect(&Config { database: ":memory:".into(), ..config.clone() }).await?;
            for line in verify::statement(&chain, &config.factory, &file).await? {
                println!("ok  {line}");
            }
            println!("The statement is what the chain says.");
            Ok(())
        }
        // Fills a hole in the record from anybody's copy, after the contract's hash has confirmed it.
        ["import", path] => {
            let file = read_statement(path)?;
            let (chain, store) = connect(&config).await?;
            verify::statement(&chain, &config.factory, &file).await?;
            let entries: Vec<_> = file
                .entries
                .iter()
                .map(|e| (file.site.clone(), Stored { entry: e.clone(), tx: String::new() }))
                .collect();
            let added = store.commit(std::slice::from_ref(&file.site), &entries, None)?;
            follow::refresh(&chain, &store, &file.site).await?;
            println!("{added} entries added");
            Ok(())
        }
        ["check"] => {
            let (chain, store) = connect(&config).await?;
            compare(&chain, &store).await
        }
        // Into an empty data folder: what the chain still tells, read from the factory's events. It
        // sends nothing. docs/RUNBOOK.md says what cannot come back this way.
        ["rebuild"] => {
            anyhow::ensure!(!Path::new(&config.database).exists(), "rebuild only into an empty data folder");
            let (chain, store) = connect(&config).await?;
            follow::round(&chain, &store, &config.factory, config.start_ledger).await?;
            compare(&chain, &store).await
        }
        ["crank"] => {
            let (chain, store) = connect(&config).await?;
            follow::round(&chain, &store, &config.factory, config.start_ledger).await?;
            let sponsor = permanent(&config, &chain, &store).await?;
            sponsor.keep_funded().await?;
            let done = crank::turn(&chain, &sponsor, &store, now()).await?;
            done.iter().for_each(|line| println!("{line}"));
            println!("{} calls made", done.len());
            Ok(())
        }
        ["reminders", rest @ ..] => {
            let days: u64 = match rest {
                [] => 7,
                ["--days", n] => n.parse()?,
                _ => bail!(USAGE),
            };
            let (chain, store) = connect(&config).await?;
            follow::round(&chain, &store, &config.factory, config.start_ledger).await?;
            let lines = crank::reminders(&store, now(), days.min(3_650) * 86_400)?;
            lines.iter().for_each(|line| println!("{line}"));
            println!("{} new reminders", lines.len());
            Ok(())
        }
        ["backup", dir] => {
            let store = Store::open(&config.database)?;
            let key = keyring::key_file(&config.key_file)?;
            let database = Path::new(&config.database);
            let report = backup::run(&store, database, &config.data, Path::new(dir), &key, now())?;
            println!("Backup written to {dir}; a trial restore of it: {report}");
            Ok(())
        }
        ["restore", copy] => {
            let key = keyring::key_file(&config.key_file)?;
            let database = Path::new(&config.database);
            println!("{}", backup::restore(Path::new(copy), &config.data, database, &key)?);
            Ok(())
        }
        _ => bail!(USAGE),
    }
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("holdback: {error:#}");
        std::process::exit(1);
    }
}
