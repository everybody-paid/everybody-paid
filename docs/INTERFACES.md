# Everybody Paid: interfaces between contracts, service and app

The agreement between `contracts/`, `service/`, `app/`. A change to a route, table or
event is made here first. This is the target of `docs/PRODUCT.md`; what is not built yet is not shown in the app.

## 1. Contracts: version 3

`docs/CONTRACT.md` stays true for everything a site already did (version 1 and 2 are in it and `contracts/VERSIONS.md`).
**Version 3 adds paying the whole chain and changes nothing else.** It is a new factory, made once, after the cost
measurement of section 3. What the others rely on:

- A company is one passkey account (`C...`). Client, contractor, certifier and adjudicator are such accounts.
- Every device that signs for a company has **its own context rule** (type Default, one `External` signer of our WebAuthn
  verifier, no policy, no expiry); the caller names the rule when signing. On the chain all signers are equal.
- On chain there is only: titles and labels, addresses, amounts, dates, hashes. No names of people or companies.
- Invoice and application numbers per lot make a repeated payment fail. `pay_invoice` stays for a direct payment.

## 2. The chain payment

### 2.1 Data

```
Application {                       // persistent, Key::App(lot): at most one for each lot
  number: u32,                      // must be lot.invoices + 1
  gross: i128,                      // everything asked for, the shares below included
  least: i128,                      // the smallest sum the applicant accepts to receive now
  early_fee_bps: u32,               // highest fee for early payment he accepts; 0 = none
  valid_until: u64,                 // at most 90 days ahead; never later than that of any share
  shares: Vec<(u32, BytesN<32>)>,   // direct lots below that are included, with their digest
  left_out: Vec<u32>,               // direct lots below that applied and are not included
  count: u32,                       // companies in this subtree, this one included; at most 32
  doc: BytesN<32>,                  // trades, progress, photos, reasons for leaving out
  digest: BytesN<32>,               // sha256(site, lot, the fields above): covers the whole subtree
  sold_to: Option<Address>,         // section 2.5
  bought: i128,                     // section 2.5
}
Key::Asking(lot) -> Vec<u32>        // lots below that have an application waiting
Share { lot, gross, holdback, from_above, cash: i128 }
```

An application is **live** while `number == lot.invoices + 1`, it is not withdrawn or returned, and
`now < valid_until`. It is **locked** while the payee of the lot above has a live application that lists it. Payment
consumes it by raising `lot.invoices`; no application is rewritten when money moves. A share that arrives after the
application above was signed is not in it: the app shows the payer "came later".

### 2.2 Functions

| Function | Signs | Conditions | Effect, entry |
|---|---|---|---|
| `apply_payment(lot, request) -> BytesN<32>` | payee of `lot` | lot running; own application not locked; every share a direct lot below with a live application; **every live application in `Asking(lot)` is in `shares` or `left_out`**; `gross >= sum of share gross`; `0 <= least`; `count <= 32` | stored, replaces his older one. `applied` [number, gross, least, count, left out] |
| `withdraw_application(lot)` | payee | live, not locked | `application_withdrawn` |
| `return_application(lot, doc)` | payer of `lot` | live, not locked | `application_returned`; the payee applies again |
| `quote(lot) -> Vec<Share>` | nobody | live | read only; the same code as payment |
| `pay_application(lot, digest) -> Paid{seq, total, waiting}` | payer of `lot` | live, `digest` equal, every share still live with the listed digest, its lot running | section 2.3 |
| `pay_early(lot, digest, amount)` | payer of `lot` | section 2.5 | section 2.5 |

`pay_invoice` and `pay_application` on a lot whose application is locked fail (`Included`), so a payment from the side
cannot break the one from above. A direct payment of an unlocked lot consumes its number and ends its application.

Entry names: `applied`, `application_withdrawn`, `application_returned`, `chain_paid`, `paid_early`. New errors:
`NoApplication 70`, `ApplicationChanged 71`, `SharesExceed 72`, `LessThanSigned 73`, `NotAccounted 74`, `Included 75`,
`TooManyShares 76`, `Sold 77`.

### 2.3 The money of one press

Walk the tree from the paid lot downwards, a lot before the lots below it, shares in the order listed. For each lot:

1. `holdback = gross * rate / 10000`, rate as in `pay_invoice`.
2. `from_above`, exactly as in `pay_invoice` step 3 (approved, same certifier, upper work not completed, limit,
   own share); `from_payer = holdback - from_above`. The same `books::hold`.
3. `cash = gross - sum(share gross) - holdback + sum(from_above of the shares)`.
4. `cash >= least`, otherwise `LessThanSigned` and nothing happens. So no company ever pays in, and nobody gets less
   than he signed for, also when a claim, a completion or a missing approval changed the split since.

Then **one transfer, payer to the site, of `gross - from_above of the paid lot`** (the client: exactly `gross`), and from
the site to every company's payout its `cash`, with `try_transfer`. Books first, transfers after.

Identity, to the last unit: `transferred = sum(cash) + sum(from_payer)`. Rounding only rounds holdbacks down.

**A receiver that cannot be paid** (no trustline, frozen, token refuses): his lot books `paid_in += cash`, `due += cash`,
`owed += cash`. The others are paid. No claim reaches `due`. `set_payout`, then `release`. If the payer's transfer or
the site's own balance is frozen, the whole call fails and nothing moved.

**Record:** one entry `chain_paid`, lot = the paid lot, `doc` = digest, amounts `[number, total,` then for each company
`lot, gross, holdback, from_above, cash, sent, bought]`. The hash chain and `tip_reference.py` need no change; `verify` must
learn the sums.

### 2.4 Who signs when

| Step | Signer | The signature covers | Lives |
|---|---|---|---|
| Lowest company applies | it | its figures and `least` | the application until `valid_until` (default 30 days) |
| Each company above applies | it | its figures and the digests of the shares: accepting them | the same, never longer than a share |
| Client pays | client | lot, digest, one transfer of the exact total | the network signature 120 ledgers, about 10 minutes |
| Refused, changed, left out | payer returns, or applicant withdraws and applies again | | |

Silence pays nothing and takes nothing: an application runs out. A share can be changed only after the application
above it was withdrawn, returned or ran out. A certificate is not needed for a payment, as today; certification, claims,
release and `last_day` work on the holdbacks exactly as before.

### 2.5 Early payment

The payer of a lot, usually the company above, pays now `least - least * early_fee_bps / 10000` from his wallet to the
payee's payout. He signs the digest of the application and that amount; any difference is refused. `sold_to` becomes
the payer and `bought` the `least`. Whoever pays number `n` of this lot later sends `bought` of its `cash` to `sold_to`
and the rest to the payee.
Conditions: live application, `early_fee_bps > 0`, `least > 0`, not sold. A sold application cannot be withdrawn; after a
return or expiry a new one with the same number keeps the buyer and may not ask less than was bought (`Sold`). The buyer carries the
risk that the client never pays. The holdback is booked at the client's payment as usual.

## 3. How many companies fit in one transaction

Limits read from testnet with `stellar network settings`, 24 December 2026, protocol 30 (same on mainnet per
[the docs](https://developers.stellar.org/docs/networks/resource-limits-fees)). Sizes measured from the transactions in
`deployments/testnet.json`: record event 340 bytes plus 20 for each amount, token transfer event 246, lot entry 1,352,
contract token balance 224, site instance 948.

| Limit, per transaction | | Use for n companies (estimate) | n at the limit |
|---|---|---|---|
| Events and return value | 16,384 B | 700 + n x (246 + 6 x 20) | **42** |
| Bytes written | 132,096 B | 1,400 + n x (1,352 + 224) | 82 |
| Entries written | 200 | 3 + 2n | 98 |
| Footprint | 400 | 6 + 3n | 131 |
| Instructions | 400,000,000 | 49.8 million measured for 32 (test host) | about 250 |
| Memory | 40 MiB | 8.4 MB measured for 32 (test host) | about 150 |

**`MAX_SHARES = 32`** (12,644 B of events, 77 percent). The rest is for lots that settle time in the same call (360 B
an entry); the service turns `release` on such lots before a payment is offered. Measured: in the contract's test host 32 companies take 49.8 million instructions, 8.4 MB and 12,644 event bytes; on testnet
one press for 32 companies is played by `contracts/scripts/chain_play.py --largest` (`deployments/testnet.json`, `largest`).

**Larger sites:** packages. Each top lot is paid with one press for up to 32 companies; a company left out of one is
paid by the next application or directly by `pay_invoice`. The app says "32 companies" where the limit is met. We never
split one press into several transactions and call it one.

## 4. Service

Rust, as now (axum 0.8, rusqlite 0.37). Added: `p256` 0.13 (passkey check), `chacha20poly1305` 0.10 (files),
`krilla` 0.8 and `unicode-bidi` 0.3 (PDF), `zip` (export). The demo routes and `demo_mode` leave `serve`; the CLI
`holdback demo` stays. New commands: `holdback backup <dir>`, `holdback restore <dir>`.

### 4.1 Conventions

- JSON, camelCase. Errors: `{"error":{"code":"wrong_email","message":"one sentence","field":"email"}}`, `field` optional.
- Status: 400 `bad_request`, 401 `sign_in`, 403 `not_allowed`, 404 `not_found` (also for what you may not see),
  409 `changed` | `exists` | `mismatch` | `incomplete`, 410 `expired` | `used` | `revoked`, 413 `too_large`,
  415 `wrong_type`, 429 `slow_down` (with `Retry-After`), 502 `network`, 507 `full`.
- Ids: `u_`, `co_`, `pj_`, `ld_` (lot draft), `inv_`, `f_`, `pk_` + 22 random characters.
- Amounts: text, smallest unit. Times: unix seconds, numbers (the old chain routes `entries`, `calendar` keep text).
  Periods: whole days, `secondsPerDay` of `/v1/config` turns them into seconds (86400 unless the server is a test one).
- Session: cookie `hb_session`, HttpOnly, Secure (not on localhost), SameSite=Strict, 30 days, renewed by use. Every
  POST, PUT, PATCH, DELETE needs `Origin` equal to `HOLDBACK_ORIGIN` (except unsubscribe and mail events).
- Lists: `?limit=50&after=<id>` and `{"items":[...],"next":null}`.

### 4.2 Rights

`P` anybody. `S` signed in. `M` member of the company. `A` admin. `G` signer: a member whose passkey has a rule on the
company account. `V` party: member of a company with a role on the project or lot.

| Company role | Reads | Prepares (drafts, files, invitations) | Company data, members | Signs on chain |
|---|---|---|---|---|
| `admin` | yes | yes | yes | only with a signer's passkey |
| `signer` | yes | yes | no | yes |
| `preparer` | yes | yes | no | no |
| `viewer` | yes | no | no | no |

Who sees what of a project: the client and the adjudicators all lots (adjudicators: files only of lots with a case);
a contractor his lot and the lots directly below; a certifier the lots he certifies. Sibling lots show no names or files.
A passkey that was added after sign-up reads nothing of a company until a signer (role `signer`) or an admin (other
roles) has approved it. A session by email code alone reads only `/v1/me` once the user has an active passkey.

### 4.3 Sign-in and people

| Route | Right | Body → answer |
|---|---|---|
| `POST /v1/auth/code` | P | `{email}` → 204 always. 6 digits, 10 minutes. An hour: 5 codes and 5 wrong tries for one mail address from one place (IPv6: one /64), 25 codes and 100 wrong tries from all places; 300 unknown addresses written to |
| `POST /v1/auth/verify` | P | `{email,code,invitation?}` → `{user,isNew}` and the cookie |
| `POST /v1/auth/passkey/options` | P | `{}` → `{challengeId,challenge,rpId}`; user verification required, 2 minutes, once |
| `POST /v1/auth/passkey/verify` | P | `{challengeId,credentialId,clientDataJSON,authenticatorData,signature}` (base64url) → `{user}`. Checks type, challenge, origin, rpId hash, UP and UV, P-256 signature |
| `POST /v1/auth/logout` | S | 204 |
| `GET /v1/me` | S | `{user:{id,name,email},companies:[{id,name,role,account,signer}],passkeys:[{id,label,credentialId,companyId,state,lastUsed}],sessions:[{id,device,lastSeen,current}]}` |
| `PATCH /v1/me` | S | `{name}` |
| `POST /v1/me/passkeys` | S | `{credentialId,publicKey (65 bytes, hex),label,companyId}` → `{id,state:"waiting"}` |
| `DELETE /v1/me/passkeys/{id}`, `/v1/me/sessions/{id}` | S | 204; `409 last_key` for a signer's only active key |
| `GET /v1/me/export`, `DELETE /v1/me` | S | JSON of all own data; delete: name and email replaced, keys and sessions removed. `409 last_admin` |
| `GET`, `PUT /v1/me/notifications` | S | `{reminders:bool,activity:bool}` |
| `POST /v1/me/calendar` | S | `{url}` a new feed address, the old one stops |

### 4.4 Companies

| Route | Right | Body → answer |
|---|---|---|
| `POST /v1/companies` | S | `{name,street,postcode,city,country,registrationNumber,register?}` → `{id}`. Name up to 200 characters, any script; country ISO 3166-1. Nothing is checked against a register, and the app says so |
| `GET`, `PATCH /v1/companies/{id}` | M / A | the same fields, plus `account`, `members:[{userId,name,email,role,signer}]`, `version` (PATCH sends it, else `409 changed`) |
| `POST /v1/companies/{id}/account` | A | `{account,credentialId,publicKey,tx}` after `kit.createWallet`. Service checks on chain: our account code, this key in rule 0. `409 exists` |
| `POST /v1/companies/{id}/members` | A | `{email,role}` → invitation of kind `member` |
| `PATCH`, `DELETE /v1/companies/{id}/members/{userId}` | A, or self to leave | sessions lose the company at once; answer lists `rulesToRemove` |
| `POST /v1/companies/{id}/signers` | G | `{passkeyId,ruleId,tx}` after `add_context_rule`; checked on chain |
| `DELETE /v1/companies/{id}/signers/{passkeyId}` | G | `{tx}` after `remove_context_rule`; checked on chain |
| `POST /v1/companies/{id}/test-money` | A, G | → `{hash}`. 1,000 test USDC, at most 10 times a day. Test network only |
| `GET /v1/companies/{id}/export.zip` | A | company, projects, entries, papers, its files |

### 4.5 Projects, contracts, invitations

A project is a draft until the client opens it on chain. It needs one to three adjudicators who have accepted.

| Route | Right | Body → answer |
|---|---|---|
| `POST /v1/projects` | A,G,preparer | `{companyId,name}` → `{id,version}` |
| `PATCH /v1/projects/{id}` | same, client company | `{version,name,siteAddress,adjudicators:[companyId],periods:{certify,answer,decide,object},minOwnPct,agreementDoc}`; days 1 to 90; `409 opened` once on chain |
| `POST /v1/preview` | S | `{periods,adjudicators:n,lot:{defectsDays,longStop,ratePct,firstPct}}` → `{lastDay,steps:[{at,what,whoGets,shareBps}],warnings:[code]}`. Pure; the service computes it as the contract does |
| `POST /v1/projects/{id}/opened` | G client | `{site,tx}`. Terms on chain must equal the draft, else `409 mismatch` |
| `GET /v1/projects`, `/v1/projects/{id}` | S / V | `{id,name,state:"draft"|"open",site,parties:[{companyId,name,account,roles,lots}],lots:[...],drafts:[...],snapshot,asOf,complete}` |
| `POST /v1/projects/{id}/lots` | payer above | `{parentLot,label,payeeCompanyId,certifierCompanyId,ratePct,firstPct,defectsDays,longStop,agreementDoc}` → `{draftId}`; checked like `terms_fit`. Payee may still be an `invitationId` |
| `PATCH`, `DELETE /v1/projects/{id}/lots/{draftId}` | same | until sent |
| `POST /v1/projects/{id}/lots/{draftId}/sent` | G payer | `{lot,tx}` after `offer_lot`; checked on chain |
| `POST /v1/projects/{id}/invitations` | A,G,preparer of a party | `{email,role:"contractor"|"certifier"|"adjudicator",message?,draftId?}` → `{id,url}` |
| `GET /v1/invitations/{token}` | P | `{kind,project,from,role,emailHint:"a***@b.com",expiresAt,state}` |
| `POST /v1/invitations/{token}/accept` | S | `{companyId?}`. The session's verified email must be the invited one (`403 wrong_email`); the company needs an account |
| `POST /v1/invitations/{token}/decline` · `DELETE /v1/invitations/{id}` · `POST /v1/invitations/{id}/resend` | S / sender | 14 days, one use; resend at most 3 a day |

Accept, approve, pay, certify, claim, answer, decide, release, refund, payout and changes are contract calls signed in
the browser; the service learns them from the chain. No route copies them.

### 4.6 Inbox, files, papers

`GET /v1/inbox?companyId=` (M) → items `{key,kind,projectId,lot,case?,amount?,deadline?,ifNothing:{code,amount?,whoGets?},actions:[fn],canSign}` sorted by deadline, then age.
Kinds: `invitation, open_project, send_contract, accept_contract, approve_lot, approve_device, remove_signer, certify, answer_claim, decide_claim, decide_completion, object_change, agree_change, send_released, rejected, defects_ending, mail_bounced, add_second_key`.
`ifNothing.code`: `nothing_moves, certificate_counts, goes_to_adjudicator, next_adjudicator, claim_lapses, change_passes, change_runs_out, finished_by_date, released_to_you`.

| Route | Right | |
|---|---|---|
| `POST /v1/files?projectId=` | preparer and up | raw body, `Content-Type`, `X-File-Name` percent-encoded → `{id,sha256,size,type}`. PDF, JPEG, PNG, WebP by first bytes; 10 MB a file, 500 MB a company. Stored encrypted, one file each, outside the database |
| `GET /v1/files/{id}` | V | attachment, `nosniff` |
| `DELETE /v1/files/{id}` | uploader's company | `409 signed` if its bundle's hash is on the chain |
| `POST /v1/bundles` | V who may prepare | `{projectId,lot,kind,note,fileIds[≤10]}` → `{doc}`; kinds `agreement, invoice, completion, certificate, rejection, claim, answer, decision, change, refund` |
| `GET /v1/bundles/{doc}` | V | manifest, files, and whether the hash is on the chain (entry `seq`) |
| `GET /v1/projects/{id}/statement.pdf?lot=` · `/certificates/{seq}.pdf` · `/claims/{case}.pdf` | V | names from the service, amounts and hashes from the chain, `test network` once |
| `GET /v1/sites/{site}/statement.json` · `/entries?after=` · `/calendar` | P | chain data only, as now |
| `POST /v1/check` | P | a `statement.json` → `{ok,lines[]}` (same code as `holdback verify`); a file may be given to match a `doc` |
| `GET /v1/calendar/{token}.ics` | token | every date of the user's projects |

`doc` = SHA-256 of the manifest, the exact bytes returned by `GET /v1/bundles/{doc}` as `manifest` (a string):
`{"v":1,"site":"C…","kind":"claim","lot":2,"note":"…","files":[{"sha256":"…","size":1,"type":"image/jpeg"}]}`.
An agreement made before the site or the lot exists has `"site":""` or `"lot":0`; `projectId` ties it to the project.

### 4.9 Paying the chain

| Route | Right | Body → answer |
|---|---|---|
| `GET /v1/projects/{id}/applications` | V | live applications the company may see: `{lot,number,gross,least,validUntil,digest,shares,leftOut:[{lot,reason}],lines:[{trade,percent,amount}],locked,earlyFeeBps,soldTo,state}`. The client sees the whole tree, a company its own and below |
| `POST /v1/bundles` kind `application` | V who may prepare | manifest gains `lines:[{trade,contractSum,percentDone,amount}]` (progress by trade) and `reasons:{lot:text}`; its hash is the application's `doc` |
| `GET /v1/live` | S | server-sent events `{projectId,lot,seq,kind,amount?}` for the user's companies, from the follower; reconnect with `Last-Event-ID` |
| `POST /v1/projects/{id}/contracts/{lot}/objection` | contractor of an open offer | `{note}` → 204. Mail to the payer; nothing changes on the chain |
| `GET /v1/me/money?companyId=` | M | `{dated:[{at,amount,projectId,lot,rule}],waiting:[{amount,onWhom,projectId,lot}]}`: releases with their date from the contract; applications not paid, never called expected money |
| `POST`, `DELETE /v1/me/push` | S | `{endpoint}`. Web Push without payload, VAPID signed with `p256`; the service worker then reads `/v1/me/money` and shows the amount. A dead endpoint (404, 410) is removed |
| `GET /v1/proof/{site}/{seq}` | P | the entry, the entries needed to recompute the tip, the transaction hash. Addresses and amounts only, no names |

Quote, apply and pay are contract calls made in the browser. The sponsor adds `apply_payment`, `withdraw_application`,
`return_application`, `pay_application`, `pay_early`. Events mailed: `application_waiting` (payer), `application_returned`
and `left_out` (payee), `paid` (every payee), `payment_waiting_for_you` (refused receiver), `application_expiring`
(3 days). Inbox kinds: `apply`, `include_share`, `pay_application`, `approve_lot` before a first payment.

Removed: `/v1/sites?party=`, `/v1/reminders`, `/v1/documents`, `/v1/demo*`.

### 4.7 Sponsor, config, mail, status

`POST /v1/sponsor`: wire format as before (`{func,auth}` → `{success,hash,status,errorCode,error,contractError}`), now `S`.
Paid: `open`, the site functions, a passkey account with one passkey, `transfer` out of such an account, and on such an
account `add_context_rule` (Default, one External signer of our verifier, no policy, no expiry) and `remove_context_rule`.
Limits: 0.8 XLM a call, 30 a minute per user, 300 a day per user, fees of 15 XLM a day per user and 30 per company, 200 XLM a day in all of which 40 are kept for `pay_application` (`SPONSOR_FULL`). The sponsor key
is read from `HOLDBACK_SPONSOR_KEY_FILE` (mode 0600) and topped up by friendbot below 1,000 XLM.

| Route | Right | |
|---|---|---|
| `GET /v1/submissions?site=` · `/v1/submissions/{hash}` | V | `{hash,fn,lot,by,state:"sent"|"done"|"failed",at,error}`; written before sending, settled by a job: a closed browser loses nothing |
| `GET /v1/config` | P | as before plus `origin, rpId, secondsPerDay, sampleSite, limits:{fileBytes,filesPerBundle}`; no `demo` |
| `GET`, `POST /v1/unsubscribe/{token}` | token | page; POST is the one-click of RFC 8058 |
| `POST /v1/mail/events` | HMAC-SHA256 header `X-Holdback-Signature` | `{type:"bounce"|"complaint",email}` → address suppressed, inbox item for the sender |
| `GET /v1/status` | P | `{ok,asOf,network:{ok,ledgerAgeSeconds},follower:{lag},mail:{waiting,failed},sponsor:{ok},backup:{lastAt,restoreTestedAt}}` |
| `GET /healthz` | P | 200 or 503 |

Mail: trait `Mailer::send(to, subject, text, html, unsubscribe_url)`. `HOLDBACK_MAIL=file:<dir>` (writes `.eml`, default)
or `scribase` (`POST https://api2.mail.scribase.com/emails`, `Authorization: Bearer`, `{from,to:[..],subject,text,html}`,
key from the environment). Whether Scribase reports bounces to us: unknown, check before relying on the events route;
a refused send (4xx) suppresses the address in any case. 3 retries with growing waits.

Environment: `HOLDBACK_ORIGIN` (passkeys are bound to its host), `HOLDBACK_DATA` (database, files), `HOLDBACK_KEY_FILE`
(32 bytes, files), `HOLDBACK_SPONSOR_KEY_FILE`, `HOLDBACK_MAIL`, `HOLDBACK_MAIL_SECRET_FILE`, `HOLDBACK_ALARM_EMAIL`,
`HOLDBACK_SECONDS_PER_DAY` (testing only; the app shows it when not 86400), and those of `config.rs`. Logs: route
pattern, status, time, ids. No email, name, file name, note or token.

### 4.8 Events: what is mailed

The follower and the routes write `events(kind, project, lot, data, at)`; one job turns them into mail and inbox.

| Event | To | Also before the date |
|---|---|---|
| `invited`, `code`, `device_waiting`, `new_sign_in` | the address / signers / the user | |
| `invitation_accepted`, `contract_offered`, `contract_accepted`, `approval_wanted`, `invoice_paid` | the other side | |
| `completion_reported`, `certified`, `rejected` | certifier; payer and payee | certifier: 7 and 1 days |
| `claim_made`, `claim_answered`, `claim_decided`, `claim_lapsed` | payee; claimant; adjudicator in charge | answer and decide: 3 and 1 days |
| `change_proposed`, `change_done` | all who may object or agree | 1 day |
| `released`, `payout_failed` | payee (and payer) | |
| `long_stop`, `defects_end` | payer, payee, certifier | 30, 7 and 1 days |
| `alarm` (network 10 min, follower lag, sponsor low, backup older than 26 h, testnet reset) | `HOLDBACK_ALARM_EMAIL` | |

Periods shorter than a warning skip that warning. One mail per person, event and date (`events_sent`).

## 5. Data

`service/migrations/NNNN_name.sql`, applied at start in one transaction, `PRAGMA user_version`; never edited after
release. WAL, foreign keys on.

| Migration | Tables |
|---|---|
| `0001_chain` | as now: `meta, sites, entries, spent, done` |
| `0002_people` | `users(id,email unique,name,created,deleted)`, `codes(email,hash,expires,tries)`, `sessions(id,user,token_hash,strength,device,created,seen,expires)`, `challenges(id,bytes,expires)`, `passkeys(id,user,company,credential_id unique,public_key,label,state,rule_id,created,used)` |
| `0003_companies` | `companies(id,name,street,postcode,city,country,reg_number,register,account unique,version,deleted)`, `members(company,user,role)`, `invitations(id,token_hash,kind,email,company,project,role,draft,state,by,expires,accepted_company)` |
| `0004_projects` | `projects(id,client,name,site_address,site unique,periods,min_own,agreement_doc,version)`, `project_parties(project,company,role,position)`, `lot_drafts(id,project,parent,json,version)`, `lots_meta(site,lot,label,draft)` |
| `0005_files` | `files(id,company,project,sha256,size,type,name,nonce,created,deleted)`, `bundles(doc,site,project,lot,kind,note,manifest,company,created)`, `bundle_files(doc,file,position)`; drops `documents` |
| `0006_jobs` | `events(id,kind,project,lot,data,at)`, `events_sent(event,user,stage,at)`, `outbox(id,to,event,state,tries,next,error)`, `suppressions(email,why,at)`, `preferences(user,reminders,activity)`, `calendar_tokens(user,token_hash)`, `submissions(hash,user,site,fn,lot,state,error,at)` |

| `0007_chain_pay` | `applications(site,lot,number,digest,state,json,at)`, `push(endpoint,user,created)` |

Tokens and codes are stored as SHA-256. Backup: `VACUUM INTO` plus the encrypted files, daily, 14 kept, to
`HOLDBACK_BACKUP`; the key files are copied by hand, once, to another place. `restore` refuses a non-empty folder.

## 6. App

Vite, React, TypeScript, Astryx 0.7.33, `smart-account-kit` 0.11.1. No key in the browser: `lib/practice.ts`,
`keyActor`, `sponsorHere`, `friendbot` and the demo pages leave the bundle. The service is required.

| Route | Content |
|---|---|
| `/welcome`, `/sign-in`, `/join/{token}` | what it is, passkey or email code, invitation |
| `/` | inbox: what waits for me, until when, what happens if I do nothing |
| `/projects`, `/projects/new`, `/projects/{id}` | list; guided page with preview; the chain of companies with its money |
| `/projects/{id}/lots/{n}`, `/pay/{n}`, `/record` | contract, payment, statement with check in the browser |
| `/company`, `/me` | data, members, signers, test money; devices, mails, feed, export, delete |
| `/projects/{id}/apply/{lot}` | progress by trade, shares below (include, or leave out with a reason), "you get, kept back, from your part" from `quote`, one touch |
| `/projects/{id}/applications/{lot}` | the tree, what is left out, one button "Pay {total} to {n} companies", send back |
| `/money` | what has a date and what waits, per company |
| `/proof/{site}/{seq}` | public, no sign-in |
| `/sample`, `/check`, `/status`, `/terms`, `/privacy` | the played project read only; independent check |

- Signing: balances and state from the contract → `kit.connectWallet({contractId,credentialId})` with the company's
  account → sign with the rule id of this passkey → `/v1/sponsor` → poll `/v1/submissions/{hash}` → show the entry.
  Before any call with money, the pending submissions of this lot are read, so a reload never offers it twice.
- **First task, before any screen:** show on testnet that a second passkey, added by `add_context_rule`, can
  `connectWallet` and sign. If the kit refuses it, sign with `kit.signAuthEntry(..., {contextRuleIds})` instead.
- Poor reception: last answer of each page is kept with its time and shown as "as of"; uploads retry; photos are
  re-encoded to JPEG, at most 2000 pixels, before upload (this removes their place data).
- Names and notes: `dir="auto"` and `<bdi>`, wrap anywhere, cut with a title. No address is typed by anybody; a `C…`
  address appears only as detail with its link.
