# The Everybody Paid service

Rust (axum, tokio, SQLite compiled in). Sign-in, companies, projects, applications for payment and files; it pays network fees within limits,
follows the contracts' events, keeps each site's record, writes PDFs and sends mail. It holds no right in any site.
Testnet only: it refuses any other network. Routes and rights: `docs/INTERFACES.md`, section 4.

```
cargo build --profile quick --manifest-path service/Cargo.toml
service/target/quick/holdback serve      # http://localhost:8787, data in ./data, mail as files in ./data/mail
```

| Command | |
|---|---|
| `holdback serve` | the routes, the app, and every job |
| `holdback demo [--exit]` | plays `docs/STORY.md` (the holdback account) with test keys of its own, writes `out/`; without `--exit` then serves |
| `holdback verify statement.json` | recomputes the record and every sum, and compares with the chain |
| `holdback import statement.json` | fills a hole in the record from a copy, after the contract's hash confirmed it |
| `holdback backup <dir>` | copies database and files, restores the copy into a scratch folder to check it |
| `holdback restore <copy>` | into an empty `HOLDBACK_DATA` only |
| `holdback crank`, `holdback reminders [--days 7]` | one round by hand |

## Settings

| Variable | Default | |
|---|---|---|
| `HOLDBACK_ORIGIN` | `http://localhost:<port>` | the address of the app; passkeys are bound to its host. **Set before the first real sign-up** |
| `HOLDBACK_LISTEN`, `HOLDBACK_HOSTS` | `127.0.0.1:8787`, none | further host names to answer to |
| `HOLDBACK_DATA`, `HOLDBACK_DB` | `data`, `data/holdback.sqlite` | database, encrypted files |
| `HOLDBACK_KEY_FILE` | `data/files.key` | 32 bytes for the files and unsubscribe links; made if missing, mode 600 or refused. **Keep a copy elsewhere: backups do not hold it** |
| `HOLDBACK_SPONSOR_KEY_FILE` | `data/sponsor.key` | the fee account; same rules |
| `HOLDBACK_MAIL` | `file:data/mail` | or `scribase`, with `SCRIBASE_MAIL_SEND_KEY`; `HOLDBACK_MAIL_FROM` |
| `HOLDBACK_VAPID_KEY_FILE`, `HOLDBACK_PUSH_SUBJECT` | `data/vapid.key`, `mailto:operator@localhost` | Web Push. A new key makes every phone subscribe again; keep a copy. **Set a real subject in public** |
| `HOLDBACK_MAIL_SECRET_FILE` | none | switches `/v1/mail/events` (bounces) on |
| `HOLDBACK_ALARM_EMAIL` | none | alarms: network, follower, reset, fee account, backup |
| `HOLDBACK_BACKUP` | none | daily copy there, 14 kept |
| `HOLDBACK_TRUST_PROXY` | off | `1` behind our own proxy: the client address is read from `X-Forwarded-For` |
| `HOLDBACK_METRICS_TOKEN` | none | `/metrics` from another machine |
| `HOLDBACK_SAMPLE_PRESS` | on | `0` switches off the payment anybody can press |
| `HOLDBACK_SECONDS_PER_DAY` | 86400 | testing only |
| `HOLDBACK_RPC`, `HOLDBACK_FACTORY`, `HOLDBACK_START_LEDGER`, `HOLDBACK_APP`, `HOLDBACK_SAMPLE_SITE` | testnet | RPC: several, comma separated, tried in order |

## What the fee account pays for

The factory's `open`; the changing functions of the factory's sites; a new passkey account with exactly one passkey
and no policy; a transfer of test USDC out of such an account; on such an account `add_context_rule` (one passkey of
our verifier, no policy, no expiry) and `remove_context_rule`. Signed-in users only. At most 0.8 XLM a call, 30 a
minute and 300 a day per user and per address, 600 a day per company, fees of 15 XLM a day per user and 30 per company,
200 XLM a day in all, of which 40 are kept for paying. The limits and every call
are in the database, written before the call is sent. Under 1,000 test XLM it refills itself from friendbot.

## Paying the chain

The application is read from the site's storage (`Key::App(lot)`) with every reading of the site; whether it is paid,
withdrawn or sent back follows from the lot's invoice number and the record. A `chain_paid` entry is split into what
each company got (`src/payment.rs`); the same numbers go into the sums, `verify`, mails, the live stream, the proof
page and the payment advice. The fee account pays `apply_payment`, `withdraw_application`, `return_application`,
`pay_application` (up to 4 XLM; 32 companies cost 0.03 XLM on testnet) and `pay_early`.

A phone is woken by a push without content; its service worker asks `GET /v1/me/money` and shows the newest of
`received`. Only the push services of Google, Mozilla, Apple and Microsoft are called.

## Routes beyond the interfaces

`GET /v1/sample` and `POST /v1/sample/pay` (public): the payment anybody may press. The service opens a sample site of
its own, with test keys that follow from the fee key, keeps three applications waiting and lets a visitor pay them.
200 a day, one at a time, 30 a minute for each address.

`GET /v1/projects/{id}/payments` and `/payments/{seq}.pdf`, `GET /v1/proof/{site}` (the newest payment),
`DELETE /v1/me/sessions` (sign out everywhere), `POST /v1/companies/{id}/devices/{passkeyId}/approve` (an admin, for a
member who does not sign), `GET /readyz`, `GET /metrics`.

## Limits

- The chain payment runs against contract version 3 on testnet; `/v1/live`, push, the forecast and the payment
  advice are built and have not been walked by a person.
- Push has not been tried on a real phone.
- The network keeps events for about 7 days. No free archive of testnet events was found. A service away longer has
  holes: `complete` is then `false`, no `statement.json` is given, sums come from the contract, and `holdback import`
  fills the hole from anybody's copy.
- One process, one SQLite file. A second copy of the service on the same data is not supported.
- A company whose only member loses every device cannot be reopened in the service.
- A mail can arrive twice if the service stops between the provider taking it and the note that it did (the same
  `Idempotency-Key` is sent; whether Scribase honours it was not checked). Whether Scribase reports bounces to us is
  unknown; a refused send (400, 422) suppresses the address.
- Hebrew, Arabic, Latin, Greek, Cyrillic, Devanagari and simplified Chinese print; other scripts print as `?`.
- A company export holds at most 200 MB of files.

## Checked how

| What | How |
|---|---|
| Rights per role, passkey check, preview, file types, PDF scripts, warnings, inbox | `cargo test --profile quick` |
| Record hash, sums, follower, restart, sponsor rules | the same, `tests/recorded.rs`, `tests/policy.rs` |
| 200 companies, 60 projects, 3,000 events; kill while mailing, uploading, backing up | `python3 -I tests/load.py <binary> <scratch>` |
| Half an hour as on the server: killed, network cut, database destroyed and restored | `node scripts/soak.mjs <binary> app/dist <folder>` |
| Testnet: passkey account, release by the crank | `cargo test --profile quick --test testnet -- --ignored` |
