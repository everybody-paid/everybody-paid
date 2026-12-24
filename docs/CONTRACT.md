# Holdback: the contracts

The types are code: `contracts/rules/src/types.rs`, `error.rs`, `limits.rs` (re-exported as
`holdback_site::{types, error, limits}`) and `contracts/site/src/interface.rs`. If this text and the code differ, the
code counts. The yield vault is not built: `Terms.vault` must be `None`, `Change::Vault` answers `VaultOff`.
Service and app: `docs/INTERFACES.md`.
Version 3, paying the whole chain, is specified in `docs/INTERFACES.md`, sections 2 and 3; not built yet.

Amounts: `i128` in the smallest unit (USDC: 7 decimals, 1.00 = 10,000,000). In JSON always as text. Times: unix
seconds, `u64`. Documents: SHA-256 of the file.

## 1. Contract `site`

One contract for each building site. No administrator, no upgrade, no pause. **Lots are numbered from 1.** Lot 0 in the
record means the site as a whole.

### 1.1 Before every function: `settle`

An internal function without a transfer. Each writing function runs it first on the lot concerned, `lot`, `case` and
`release` too. It works through what time has already decided, in this order:

1. Claim is `Waiting` and `now >= opened_at + answer`: becomes `Contested`, `contested_at = opened_at + answer`.
2. Case is `Contested` and `now >= contested_at + decide * adjudicators.len()`: becomes `Lapsed`. The reserved money is
   freed (1.3). A contested rejection that lapses leaves the lot `Open`.
3. Lot is `Applied` and `now >= applied_at + certify`: completed at `applied_at + certify`.
4. Lot is `Open` or `Applied` and `now >= long_stop`: completed at `long_stop`. If 3 and 4 both apply, the earlier date
   counts.
5. Lot is `Defects` and `now >= defects_end`: `due += held; held = 0`.
6. Lot is `Defects`, past `defects_end`, and `held`, `reserved` and `due` are 0: `Closed`.

Reading functions show the settled state without writing it.

**Completed at t:** `first = held * first_bps / 10000`; `held -= first`; `due += first`; `completed_at = t`;
`defects_end = t + defects`; status `Defects`; open cases about completion become `Settled`.

### 1.2 Functions

"Signs" is the address whose `require_auth` is called. Amounts of the entry are in the order given.

**Reading, no signature**

| Function | Returns |
|---|---|
| `terms()` | `Terms` |
| `site()` | `SiteState`: counters, `seq`, `tip`, `owed` |
| `health()` | `Health`: balance of the account, value in the vault, sum owed |
| `lot(lot)` | `Lot` |
| `lots(from, limit)` | up to 20 lots |
| `case(case)` | `Case` |
| `last_day(lot)` | `(completed_at or long_stop) + defects + answer + decide * adjudicators.len()` |

**Contracts on the site**

| Function | Signs | Conditions | Effect | Entry and amounts |
|---|---|---|---|---|
| `offer_lot(parent, terms) -> u32` | payer: the client if `parent` is `None`, otherwise the payee of `parent` | parent accepted and before its `defects_end`; depth below 4; rate 1 to 1000; `first_bps` up to 10000; `long_stop` in the future; payer, payee and certifier all different; payee and certifier no adjudicators | Lot `Offered`. `approved` is true without a parent | `lot_offered` [rate_bps, first_bps, defects, long_stop] |
| `withdraw_offer(lot)` | payer | `Offered` | `Withdrawn` | `offer_withdrawn` [] |
| `accept_lot(lot, payout)` | payee | `Offered` | `Open` | `lot_accepted` [] |
| `approve_lot(lot, limit)` | client | has a parent, the parent is approved, **same certifier as the parent** (`CertifierNotShared`), `limit > 0`, defects period not shorter than the parent's (`BadLotTerms`) | `approved = true`, `limit` stored | `lot_approved` [limit] |

**Money in**

`pay_invoice(lot, number, gross, doc) -> Receipt`. Signs: payer. Lot `Open`, `Applied` or `Defects` before
`defects_end`.
`number == invoices + 1`, otherwise `WrongInvoiceNumber`.

1. `rate = rate_bps`, in `Defects`: `rate_bps * (10000 - first_bps) / 10000`.
2. `holdback = gross * rate / 10000`. If it is 0 although `rate > 0`: `AmountTooSmall`.
3. If the lot has a parent, is `approved`, has the parent's certifier and the parent is **not completed**: `from_above = min(holdback, passable(parent), limit - (from_above - returned_above))`, otherwise 0.
   `passable(p) = max(0, min(p.held, (p.held + p.reserved + p.passed_down) * (10000 - min_own_bps) / 10000 - p.passed_down))`
4. Books: parent `held -= from_above`, `passed_down += from_above`. Lot `held += holdback`, `from_above += from_above`,
   `paid_in += from_payer`. Site `owed += from_payer`.
5. Transfers: payer to `payout`: `gross - holdback`. Payer to account: `from_payer = holdback - from_above`, left out
   when it is 0.

Entry `invoice_paid` [gross, net, holdback, from_above, from_payer, number]. The signature covers both transfers with
their exact amounts. If the split has changed since the simulation, the call fails; simulate again.

**Completion**

| Function | Signs | Conditions | Effect | Entry |
|---|---|---|---|---|
| `apply_completion(lot, doc)` | payee | `Open` | `Applied`, period runs | `completion_applied` [deadline] |
| `certify(lot, doc)` | certifier | `Open` or `Applied` | completed now, then pays out (1.4) | `certified` [first part] |
| `reject(lot, doc)` | certifier | `Applied`, in time | `Open`. `applied_at` stays, it marks the last rejection | `rejected` [] |
| `contest_rejection(lot, doc) -> u32` | payee | `Open`, `applied_at > 0`, no open case about completion | case `Completion`, at once `Contested` | `rejection_contested` [case] |
| `decide_completion(case, complete, doc)` | adjudicator in charge | `Contested` | yes: completed now, pays out. No: `Open` | `completion_decided` [case, 0 or 1] |

The site itself writes `certified_by_silence` [effective time, first part] and `completed_by_date` [same].

**Claims**

| Function | Signs | Conditions | Effect | Entry |
|---|---|---|---|---|
| `claim(lot, by, amount, doc) -> u32` | `by`: the client, or the payer of this lot | accepted, before `defects_end`; `0 < amount <= held` (`MoreThanHeld`); the client below the top: only on an approved lot, and at most `from_above - returned_above - to_client`; no open claim by `by` on this lot (`CaseAlreadyOpen`) | `held -= amount`, `reserved += amount` | `claimed` [case, amount] |
| `answer(case, accept, doc)` | payee | `Waiting`, `0 <= accept <= amount` | accepted part goes back (1.3). Rest `Contested`, or `Settled` if nothing is left | `answered` [case, accepted, rest] |
| `withdraw_claim(case)` | claimant | open | reserved money is freed | `claim_withdrawn` [case, amount] |
| `decide_claim(case, award, doc)` | adjudicator in charge | `Contested`, `0 <= award <= amount` | award goes back (1.3), rest is freed | `claim_decided` [case, award, rest] |

The adjudicator who proposed the client of today decides none of that client's claims (`NotAParty`).

**Adjudicator in charge:** `adjudicators[(now - contested_at) / decide]`. The contract works out who it is and asks for
his signature; with any other signature the network refuses the call. The site itself writes `claim_to_adjudicator` [case] and `claim_lapsed` [case, amount].

**Money out**

| Function | Signs | Effect | Entry |
|---|---|---|---|
| `release(lot) -> i128` | nobody | settles and pays `due` to `payout`. Nothing there: `NothingDue` | `released` [amount] |
| `refund(lot, amount, doc)` | payee | gives up `amount <= held` in favour of the payer, back as in 1.3 | `refunded` [amount] |
| `set_payout(lot, to)` | payee | new address, not the account itself | `payout_changed` [] |

**Changes that need more than one**

| Function | Rule |
|---|---|
| `propose(by, change, doc) -> u32` | `LongStop`, `Certifier`, `Vault`: `by` is payer or payee of the lot and thereby agrees. `Payee`, `Client`: `by` is an adjudicator |
| `agree(by, change)` | `LongStop`, `Certifier`: needed from payer and payee, and from the client if `approved` and the lot has a parent. `Payee`: the payer, or the client if the lot is approved. `Client`: any company (an address that ever accepted a lot). A new `long_stop` can only be later |
| `object(by, change)` | `Payee`: the old payee. `Client`: the old client or any company. Until `proposed_at + object`. Ends the proposal |
| `execute(change)` | Nobody signs. `LongStop`, `Certifier`: all have agreed. `Payee`, `Client`: the second signature is there **and** the time to object has passed |

A proposal replaces the open one of the same kind about the same lot (status `Replaced`) and runs out at
`proposed_at + 2 * object` (`TooLate`). Offers from below stop at 900 lots; the last 100 of 1,000 are the client's.

Entries: `change_proposed` [id], `change_agreed` [id], `change_objected` [id], `change_done` [id].

**Upkeep:** `touch(lot)`, nobody signs, extends the lot, the site and its code to 120 days. No entry.

### 1.3 Where money goes back to

`back(lot, amount, claimant)` for awards, accepted claims and refunds:

- Claimant is the **client**: to his wallet. `owed -= amount`.
- Otherwise the claimant is the payer of the lot, so payee of the lot P directly above. As long as P has not reached
  its `defects_end`, the part that came from above goes **into P**: `P.held += x`, `P.passed_down -= x`,
  `returned_above += x`, where `x = min(amount, from_above - returned_above)`. The rest goes to his wallet,
  `owed -= rest`. If P is over, everything goes to his wallet. The arithmetic is `contracts/books`.
- A claim of a main contractor against a company two levels down goes through the company between, as the contracts
  themselves do.
- In the lot: `awarded += amount`, for a refund `refunded += amount`.

`free(lot, amount)`, when a claim ends without an award: `reserved -= amount`, and the money goes where it would be
without the claim:

- lot not completed yet: `held`;
- lot in `Defects`, claim opened **before** completion: `amount * first_bps / 10000` becomes `due`, the rest `held`;
- lot in `Defects`, claim opened **after** completion: `held`, because the first part was paid without it;
- after `defects_end`: `due`.

### 1.4 Payments that cannot arrive

After `certify` and `decide_completion` the contract tries to pay `due` with `try_transfer`. If the token refuses, the
certificate stands, the money stays `due` and the entry is `payout_failed` [amount]. `release` on its own fails with the
error of the token.

### 1.5 The record

Every change writes exactly one entry per step (`record.rs`):

```
Entry { seq: u32, at: u64, kind: Symbol, lot: u32, by: Address, amounts: Vec<i128>, doc: BytesN<32> }

tip(0) = sha256( XDR(site address) || XDR(terms) )
tip(n) = sha256( tip(n-1) || XDR(entry n) )
```

XDR is that of the `ScVal`; structs are maps with sorted keys. `by` is the address of the site where a period ran out.
`doc` is 32 zero bytes where there is no document. `opened`, `change_proposed` and the other changes carry lot 0.

Event: topics `["entry", kind, lot]`, data `{seq, at, by, amounts, doc, tip}`. A true event and its values:
`docs/vectors/opened.json`. Check: `python3 scripts/tip_reference.py docs/vectors/opened.json`.

### 1.6 Errors

`error.rs`, numbers never change. Note from the first test: an error in the **constructor** does not arrive with its
number but as `Error(Context, InvalidAction)`. So the factory checks the terms itself and answers with the number.

### 1.7 Vault (not built)

What follows is the plan, not the code.

`Change::Vault(lot, true)`, agreed by payer and payee: `held` is deposited, the shares are kept in `lot.shares`. Only
`held` is ever in the vault. Whatever becomes `reserved`, `due` or passes down is redeemed first. Gain and loss change
`held` and `gains` of this lot only. SEP-56 functions used: `deposit(assets, receiver, from, operator)`,
`redeem(shares, receiver, owner, operator)`, `convert_to_assets(shares)`. The site calls them for itself and needs
`authorize_as_current_contract` for the inner transfer.

## 2. Contract `factory`

| Function | |
|---|---|
| `__constructor(site_wasm: BytesN<32>, tokens: Vec<Address>)` | fixed for ever |
| `open(salt: BytesN<32>, terms: Terms) -> Address` | signs: `terms.client`. Checks terms and token, deploys with salt `sha256(XDR(client) \|\| salt)`. Event `["opened", site]`, data `{client, number}` |
| `is_site(address) -> bool` | |
| `site_wasm() -> BytesN<32>`, `tokens() -> Vec<Address>` | |

## 3. Contract `test-vault` (not built, a plan)

OpenZeppelin `FungibleVault` 0.8.0 (SEP-56) without changes, plus `mock_result(amount: i128)`: the test administrator
pays in a gain or takes out a loss. Only on testnet, called "mocked yield" everywhere.

## 4. Fees

**Fees measured on testnet (`deployments/testnet.json`):** open a site 0.38 XLM, offer a lot 0.48, a claim 0.18,
accept 0.05, an invoice up to 0.022, everything else about 0.001. New entries are expensive because their lifetime is paid ahead.
