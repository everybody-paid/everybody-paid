# Versions of the contracts

## The rule

1. A site runs the code it was opened with, for as long as it lives. It has no function that takes new code, no owner,
   no pause. `site/tests/surface.rs` lists every exported function of the built wasm; a new name fails the build.
2. A factory deploys one code, fixed when the factory is made. It has no function that changes it.
3. A new version is a new factory. `version()` on the factory and on every site says which one it is. Version 1 had no
   such function.
4. Nobody can move a site to another version, not us and not its parties. A project that wants the new code opens a new
   site; the old one is played to its end.
5. The service and the app therefore keep reading every factory they ever named. A factory is retired by no longer
   opening sites with it, never by dropping it from the list.
6. Numbers of errors and names of entry kinds are never reused. New entry kinds may appear; a reader shows one it does
   not know as such, and still adds it to the hash chain.
7. A new version needs: a test that fails on the old one, `scripts/verify-build.sh` showing that testnet runs what the
   source builds, and a new section here.

## Version 2 (23 December 2026)

`docs/CONTRACT.md` describes version 1. Version 2 keeps every function, type, entry and error of it and adds:

| What | Rule |
|---|---|
| `return_stray(by, to, amount)` | signs: `by`, one of the adjudicators. `0 < amount <= in_account - owed` (`MoreThanHeld`), `to` not the site. Entry `stray_returned` [amount], lot 0, `doc` = SHA-256 of the XDR of `to` |
| `version()` | 2, on the factory and on every site |
| `propose`, `agree`, `execute` of `Change::Client` | the new client may not be a company of the site (`SameParty`) |
| `accept_lot` | refused when the payee has meanwhile become the client (`SameParty`) |
| Events `founded` [terms], `offer` [parent, terms], `payout` [to], `change` [change] | what an entry has no room for, so that the events alone give every state back. Not part of the hash chain |

`return_stray` is one adjudicator alone, on purpose: the money belongs to no lot and nobody can say on chain who sent
it. The adjudicator cannot reach what a lot is owed. A dishonest one can send a mistaken transfer to the wrong person,
who without this function would have lost it anyway.

## Version 3 (24 December 2026)

Version 2 unchanged, and paying the whole chain added. Design: `docs/INTERFACES.md`, sections 2 and 3. Types:
`rules/src/application.rs`. Deployed to testnet: `deployments/testnet.json`. Version 2 was never deployed on its own.

| What | Rule |
|---|---|
| `apply_payment(lot, request) -> digest` | signs: the payee. `request` = `gross, least, early_fee_bps, valid_until, shares [(lot, digest)], left_out [lot], doc` |
| `withdraw_application(lot)` | signs: the payee. Not while included in the one above (`Included`), not once paid early (`Sold`) |
| `return_application(lot, doc)` | signs: the payer. Not while included |
| `pay_application(lot, digest) -> {seq, total, waiting}` | signs: the payer, once, with one transfer of `total`. Not for a lot included above (`Included`) |
| `pay_early(lot, digest, amount) -> paid` | signs: the payer, over the application and the amount shown to him: `least - least * early_fee_bps / 10000` to the payee now. When the invoice is paid he gets `least` back, the payee the rest |
| `quote(lot)`, `application(lot)`, `asking(lot)` | no signature. `asking` lists lots below that applied; whether one still waits is in its application |
| `pay_invoice` | refused while the lot is included above (`Included`); pays the buyer of a number paid early exactly what he bought, never less, and the rest to the payee |
| `Change::Payee` carried out | ends the application of the lot: the new payee applies again |
| `version()` | 3 |
| Errors | `NoApplication 70`, `ApplicationChanged 71`, `SharesExceed 72`, `LessThanSigned 73`, `NotAccounted 74`, `Included 75`, `TooManyShares 76`, `Sold 77` |

Every coin in the record. Amounts in the order given:

| Entry | `by` | Amounts | `doc` |
|---|---|---|---|
| `applied` | payee | number, gross, least, companies, then each lot left out | digest |
| `application_withdrawn` | payee, or the site when the payee is replaced | number | zero |
| `application_returned` | payer | number | the payer's reason |
| `chain_paid` (lot = the paid one) | payer | number, total, then for each company: lot, gross, holdback, from_above, cash, how, bought | digest |
| `paid_early` | the buyer | number, least, paid, fee | digest |

`bought` of the cash goes to a buyer. `how` is what became of the rest: 0 it waits in the lot (`due`, `set_payout` and
`release` fetch it), 1 sent to the payee. `total` = sum of cash + sum of (holdback - from_above). The event `application` (topic: lot) carries the whole
application beside the entry `applied`.

At most 32 companies in one application (`MAX_SHARES`) and 40 waiting lots below one lot (`MAX_ASKING`). A buyer who
cannot receive makes the whole payment fail; the application above can leave that share out. A buyer's money follows the
address he had when he bought.
