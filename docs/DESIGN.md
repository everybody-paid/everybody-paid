# Everybody Paid: design

Written 23 December 2026, widened 24 December. Contest: Stellar Hacks, Full Orbit (closes 29 December, 20:00 UTC).
Testnet only. Exact types: `contracts/rules/src/types.rs`. Functions: `docs/CONTRACT.md`, the chain payment:
`docs/INTERFACES.md`, sections 2 and 3.

## 1. The decision

We hand in **Everybody Paid**: how a building site gets paid. The client pays once; every company on up to four levels
receives its net amount in the same transaction, and every company's holdback is set aside in the holdback account.

Money sticks in the middle: owner to main contractor a median of 17 days, main contractor to subcontractor 50, in one
payment company's own ledger (https://getbuilt.com/blog/subcontractor-payment-delays/). The cure is known, the project
bank account, "directly and simultaneously to all members of a supply chain" (Construction Playbook 2022, "should be
used unless there are compelling reasons not to"). Scotland requires one in public works from 2 million pounds for
buildings and 5 million for civil engineering
(https://www.gov.scot/publications/construction-projects-implementing-project-bank-accounts/). It takes a bank and a
trust deed. A contract on a chain does the same split in one transaction. It is no trust account in law.

**Why each part is as it is**

| Choice | Reason |
|---|---|
| Applications are signed bottom up | A share is the figure its owner signed. Nobody above can write another one |
| Including a share is accepting it | One signature per company per month, no separate approval |
| Every waiting application below must be included or left out | A company that is on the site cannot be silently dropped |
| The client signs one digest and one transfer | What he saw is what is paid; his signature does not grow with the chain |
| `least` in every application | The split can change between signing and payment; nobody is paid less than he signed for, nobody pays in |
| Money passes through the contract inside one transaction | One refused receiver does not stop the others; no company ever holds another's money |
| Silence pays nothing | Money the client has not paid in cannot be taken; an application runs out |

**The holdback account** is the safety part. Its four rules stay: one deposit covers the whole chain; silence releases
and never takes; every deposit has a last day; the record can be checked years later. The 5 percent the client keeps
from the main contractor already contains the main contractor's 5 percent from his subcontractors: paid in once, at the
top, each share set aside for its owner.

No coin of our own, no fee in the contract, no key of ours that can move, stop or change anything.

**Attacks on the chain payment**

| Attack | Answer | What remains |
|---|---|---|
| Main contractor writes a smaller share for a subcontractor | He cannot: the share is the subcontractor's signed application | He can leave it out: the client sees it, with the reason |
| Main contractor hides a subcontractor | Include or leave out, on record | A company never put on the site is invisible |
| Figures swapped after the client looked | Digest over the whole tree; shares locked | |
| A share changed to stall the payment | Locked while the application above is live | An unwilling company can apply late; it is left out |
| Same application paid twice, or paid from the side | Number per lot; `pay_invoice` refused while locked | |
| Invented subcontractor to move holdback down | The old locks: client's approval with a limit, same certifier, own share | A client who approves blindly |
| A receiver that always refuses, to block everybody | `try_transfer`: only his own money waits | |
| A very large chain to make the call fail | At most 32 companies, checked when applying | A bigger site uses packages |
| Huge application to frighten the client | Nothing moves without his signature; he sends it back | |
| Client's security after payment | Claims reach the holdback, not money already paid for work | As in any payment |

**Objections of a main contractor** are answered in `docs/PRODUCT.md`. The strongest one stays: he loses the float, and
the client sees each share. Demand is an assumption; nobody was asked.

Great Britain plans to forbid retentions (section 2): there the chain payment stands alone and the holdback rate is the
smallest the contract allows, 1 basis point; a rate of zero is not supported.

## 2. Does the idea hold?

### What speaks for it

| Fact | Source |
|---|---|
| 87 percent of clients who hold retentions keep all of it in their main bank account. Less than 5 percent use a separate account. | [A] section 3.9 |
| 71 percent of contractors with retentions had been paid late in the last three years. Over half had lost part or all of a retention. | [A] summary |
| 44 percent had lost retentions through the insolvency of somebody above them. The average loss was 79,900 pounds per contractor in three years, the median 4,000 pounds per contract. The report itself asks for caution with these averages. | [A] section 4.5.5 |
| Contractors at tier 2 wait almost 7 months longer than agreed, at tier 1 almost 3 months. | [A] section 4.4 |
| United States, May 2026, 492 people asked: 43 percent of subcontractors wait more than 90 days for final payment and retainage, against 15 percent of general contractors. | [B] |
| ISG (Great Britain, insolvent since September 2024): the administrators collected 45.5 million pounds, among it retentions. Unsecured creditors claim an estimated 885 million pounds and are not expected to receive anything. | [C] |

[A] is from 2017 and covers England. It is still the most thorough survey we found. We found no worldwide sum and
do not give one.

### What the law says

| Place | Rule | What it means for us |
|---|---|---|
| Germany, VOB/B section 17(5) and (6) | At most 10 percent. The money goes to a blocked account within 18 working days, and both sides can only dispose of it together. Interest belongs to the contractor. If the client does not pay in, the contractor can demand the money at once. | The same idea, at a bank [D] |
| Kentucky, KRS 371.160 | Private projects of 2 million dollars or more: an escrow account with interest. The money is "the sole and separate property of the contractor". Tightened on 27 June 2025. | The same idea, at a bank [E] |
| British Columbia, Builders Lien Act section 5 | A holdback account that owner and contractor manage together, held in trust. It secures liens, not defects. | Same account, other purpose [F] |
| New Zealand, Act of 2023 | Retention money is held in trust, apart from other money, at a registered bank in New Zealand. In force since 5 October 2023. | The same idea, at a bank [G] |
| Western Australia, Queensland | Trust accounts for retentions. Queensland has paused the extension of its scheme and is reviewing it. | The wish is there, the effort is the complaint [H] |
| Ontario | Yearly release of the holdback is compulsory since 1 January 2026. | Release by date is becoming law [I] |
| Great Britain | **The government wants to forbid retentions.** The Commercial Payments Bill is before Parliament: two years of transition, one more year to release everything. | **Not a market for us** [J] |
| Ireland | The standard contract asks for a trust. According to a law firm the parties usually strike it out. | Voluntary rules are not used [K] |
| Türkiye, public works | Deductions of 3 to 5 percent from progress payments; the sources differ in detail. For private contracts we found nothing reliable. | Unknown [L] |

### The sceptic's three objections

1. **"Britain is abolishing it."** True, and we say so. Germany, Kentucky, New Zealand and British Columbia went the
   other way and prescribe a separate account.
2. **"The law asks for a bank."** Also true. A contract on Stellar is no blocked account at a bank under VOB/B, KRS 371
   or the New Zealand Act. **We do not claim to satisfy any of these laws.** They prove that the need is real. The first
   users we aim at are private contracts, priced in dollars or euros, where the parties agree on the account
   themselves, above all with subcontractors from several countries who have no common bank. This is our assumption. We
   have not asked any contractor yet.
3. **"Why would the payer give up the money?"** The client loses the use of 5 percent, that is the honest price. He gets
   a contractor whose subcontractors do not walk off, and a security that nobody can spend. The main contractor gives up
   the use of his subcontractors' share and pays nothing extra, because the client's deposit already covers it.

Whether the money is safe from an insolvency administrator is a question of law, not of code. It depends on the
agreement and the country. Unknown until a lawyer has looked at it. The hash of the agreement is in the contract.

### Who does this already

| Who | What | Difference |
|---|---|---|
| Trustless Work (Stellar) | General escrow: milestones, approver, release signer, dispute resolver. A dispute can be split among up to 50 addresses | Somebody has to sign every release. Its contract reference names no deadline after which money moves by itself, and no chain of contracts |
| Octoul (Stellar, repository created 13 December 2026) | Site approvals with zero-knowledge proofs, escrow per milestone, building loan | **Our nearest neighbour, possibly in the same contest.** Pays progress invoices. Retention, subcontractors and deadlines appear neither in its README nor in the functions of its invoice contract |
| StellarHomes (Stellar) | Building loans for the diaspora, paid out by inspected stage | Lending, not retention |
| BuildLink (Chainlink hackathon) | Milestone escrow, an oracle confirms the work, retainage released at completion | Another chain. Its page mentions subcontractors as recipients, but no share of theirs inside the main contractor's retainage, and no rule for silence |
| Retention Track, BuildPass | Lists of what is owed | They track the money, they do not protect it |

Searches on GitHub for "retainage", "retention construction", "subcontractor" and "holdback" together with Soroban or
Stellar found no project of this kind on 23 December. A search is no proof, so we never write "first".

## 3. The people and their rights

| Role | Example | May | May never |
|---|---|---|---|
| Client | School authority | Open a site, pay the main contractor, approve subcontractors, claim for defects | Take money out alone |
| Main contractor | Builder | Bring in subcontractors, pay them, report completion, claim against them | Touch a subcontractor's share |
| Subcontractor | Electrician | Accept a contract, report completion, answer claims, choose where the money goes | |
| Certifier | Architect, engineer | Certify or reject completion | Receive money, decide claims |
| Adjudicators, one to three | Named in the agreement | Decide claims and contested rejections, in order | Award more than was claimed |
| Anybody | Neighbour, our service | Trigger what is already due | Decide anything |
| We | | Pay the network fee | Everything else |

A contract between two of them is a **lot**. A lot has one payer and one payee. The payer of a lot below is always the
payee of the lot above.

## 4. The money

`pay_invoice` is one signature and one transaction. 5 percent goes into the account, 95 percent goes straight to the
payee. Nobody can pay an invoice through Holdback and forget the holdback.

Example, 5 percent, the main contractor must keep 20 percent of his own share free:

| Step | Main contractor receives | Electrician receives | Account: main contractor | Account: electrician |
|---|---|---|---|---|
| Client pays invoice of 1,000 | 950 | | 50 | |
| Main contractor pays the electrician's invoice of 600 | -570 | 570 | 20 | 30 |

A claim is made by the client or by the direct payer of a lot, the way the contracts run in the trade. (An earlier
draft let every payer above claim; that would have let a main contractor's claim two levels down move money of the
company in between.)

The 30 come from the 50 that already lie there. If they do not suffice, the payer adds the rest in the same transaction.

**The client's side of this.** His security is still 50 in total. But 30 of it are now reachable only for defects in the
electrician's work, and they are released on the electrician's dates. That is a real change for him, so it needs his
consent: he approves every lot that is to be fed from above, **with a highest amount**, and he fixes at the opening how
much each contractor must keep (`min_own_bps`).

**The rule that closes the obvious hole.** A main contractor could invent a friendly subcontractor, pass his holdback
down and have it released at once. The locks:

- A lot is fed from above only if it has the **same certifier** as the lot above. So the client's security only moves
  on the word, or the silence, of the client's own certifier, or by a decision of the adjudicators.
- The client has approved the lot, with a **highest amount**. The contract refuses an approval if the defects period
  below is shorter than the one above.
- The payer keeps `min_own_bps` of what is **still there** on his own lot. Money already released does not count.
- **After the upper work is completed nothing more passes down.** Later holdbacks come from the payer's own wallet.
- Money that comes back to a main contractor from his subcontractor's lot (claim, refund) goes **up into the account
  again**, not into his wallet.
- On a lot below, the client can claim **only what came down from above**, and only if he approved the lot.

What remains: a client who approves a bad lot, and a certifier who overlooks a false report of completion until the
silence rule applies. Before the client signs, the app shows the upper contract, what is held there, the share that
stays, both defects periods and the certifier, and asks for the highest amount.

## 5. States and time

```
Offered -> Open -> Applied -> Defects -> Closed
   |        ^        |
Withdrawn   +--------+  rejected
            Open/Applied -> Defects also by date (long_stop)
```

At completion the first part (usually half) becomes due, the rest at the end of the defects period, as in FIDIC [M].

| Who is silent | What happens | Model |
|---|---|---|
| Certifier, after a report of completion | After `certify` the certificate counts as given | FIDIC 10.1: deemed to be issued if there is no answer within 28 days [M] |
| Payee never reports completion | At `long_stop` the defects period starts by itself | own rule |
| Payee, after a claim | The claim goes to the adjudicator. **It is never taken as accepted.** | own rule |
| First adjudicator | The next one takes over after `decide` | own rule |
| All adjudicators | The claim falls away, the money stays with the payee. The claimant can still go to court. | own rule |
| Client, after paying in | His money is released by certificate or date. He should still read the calendar, see section 7 | |

Periods run by ledger time, not when somebody calls. If a certificate counts as given on day 28 and the first call
comes on day 40, the defects period has still started on day 28. Every function first brings the lot up to date.

**The last day.** Claims are possible until the end of the defects period, never after it. So:

`last_day = (completed_at, or long_stop) + defects + answer + decide x number of adjudicators`

After that day everything in the lot is due to somebody. It moves later only if the payee agrees. "Due" is a promise
about the right to the money: whether it arrives also depends on the token and on the receiving address.

Limits: rate at most 10 percent, periods at most 90 days, defects at most 5 years, `long_stop` at most 10 years ahead.

## 6. What can go wrong

| Case | Answer |
|---|---|
| Wrong amount | The contract computes the split. Amounts of zero or less, or so small that the holdback would be 0, are refused |
| Invoice paid too high | `refund`, if the payee agrees |
| Same invoice twice, double click | Invoices are numbered per lot. A second payment with the same number fails |
| Two calls at once | The ledger runs them one after the other. A signature covers the exact amounts, so a payment whose split changed in between fails instead of costing more |
| Dust | Every split rounds down, the remainder stays in the lot and leaves with the last payment. What went in equals what goes out |
| Payee's address cannot receive | The certificate still counts. The money waits as `due`, where no claim can reach it. The payee names another address |
| Token frozen for the whole account | Every payment out fails, nothing is lost in the books, dates keep running. Circle can freeze USDC (`auth_revocable`), it cannot claw it back today (read from the issuer account on mainnet, 23 December). We cannot prevent a freeze |
| Token loses its value, issuer fails | Not covered |
| Vault makes a loss | Only lots whose payer and payee both chose the vault. The loss stays in that lot |
| Vault does not pay out | Only that lot waits. Lots without a vault do not depend on it |
| Payee has lost his key | An adjudicator proposes a new address **and the payer (or the client) signs it**; the old address can object for `object`, then anybody carries it out. It runs out after twice that time |
| Client has lost his key | The same, signed by a company of the site; the old client and every company can object |
| Money sent to the site's address by an ordinary transfer | **It is lost.** It is not in the books and no function returns it. The app says so on the site's page |
| Certifier gone | Silence rule, or payer and payee name a new one |
| Main contractor insolvent | His own share stays his and goes to his address. The subcontractors' shares never pass through him |
| Our service is gone | Everything can be called directly. The record can be checked with `scripts/tip_reference.py` |

**Time to live.** The network keeps an entry for 180 days at most without an extension. Every write extends to 120 days,
`touch` lets anybody extend, and the service does it monthly. If all fail, the entry is archived, not deleted: since
protocol 23 the next call restores it, for a fee [N].

## 7. Attacks

| Attack | Answer | What remains |
|---|---|---|
| Main contractor drains the client's security through a sham subcontractor | Same certifier, client's approval with a highest amount, own share, nothing after completion, returns go up again | A client who approves blindly, up to the amount he set |
| Client claims without reason to delay | Only the claimed sum waits, one open claim per payer and lot, never beyond `last_day` | Delay of `answer` + `decide` x n |
| Certifier sleeps through a false report of completion | Calendar with the date. Afterwards the client can still claim until the end of the defects period, against what is still held | The first part is gone |
| Certifier rejects for ever | `contest_rejection` to the adjudicators; `long_stop` ends it in any case | Waiting until then |
| Adjudicator is bribed | Never more than the claim, never money that is `due`, everything is on record | A named person can still decide wrongly |
| Adjudicator takes a payee's address over | He needs the payer's signature too, the old address can object for the whole period, the service puts it in the calendar | Adjudicator and payer together, against a payee who does not look for a whole period |
| Adjudicator makes himself or a friend the client | He needs the signature of a company of the site; the old client and every company can object; **he decides none of the new client's claims**; a newer proposal ends the older one | An adjudicator and a company together, unseen for a whole period, act as the client: they can approve sham lots and change certifiers together with that company. To take another company's money they also need a second adjudicator |
| An old proposal is carried out after a newer one | A new proposal ends the older one of its kind, and every proposal runs out | |
| A contractor fills the site with offers | Offers from below stop at 900 lots, the last 100 are the client's | 900 places can still be wasted |
| Our sponsor is emptied | It only pays for our own functions, with a limit per address and per day | Nobody gets free fees that day. Everybody can pay them himself |
| Sponsor changes a call | Impossible: the signature covers function, amounts and addresses | |
| Fake site or fake dollar | The factory only deploys one fixed code hash and only accepts fixed tokens. `is_site` answers for every address | Somebody who does not use our app |
| Service lies about the state | The app reads balances from the chain. A statement that lacks an entry does not match the tip | |
| Calling back into the contract | State is written before any transfer. Soroban does not allow a contract to be entered again in the same call | |

**Found by reading the first version as an attacker, and repaired** (23 December, before anything was handed in):
one adjudicator with a second address could take the whole account; after completion the main contractor's own share
could be passed to a friend; an old proposal could undo a newer one; the client could claim a payer's own money on a
lot he had not approved. Each is now a test (`contracts/site/tests/promises.rs`) and the first, third and fourth are
tried again on testnet by `contracts/scripts/attacks.py`, as is the second. There was no outside audit: what nobody
thought of has not been tested.

## 8. Who may change what

**Nobody can change the code of an open site.** No admin, no pause, no upgrade function. A pause key would be exactly
the power we want to take away from the payer.

A new version is a new factory. Old sites stay as they are. The network offers a way to move many contracts at once
to new code (CAP-85, executable references). We decided against it on purpose: whoever holds that reference controls
the code of every account, and moving it does not even emit an event for the contracts concerned [O].

The price: an error in the code cannot be repaired in an open site. Therefore: small contract, no audit claimed,
testnet only.

## 9. What we carry over from earlier work

All of it is ours and older than 14 December. It is ported to Soroban, not copied: other languages, other chains. The
README and `THIRD_PARTY_NOTICES.md` say the same.

| From | What it was | What becomes of it |
|---|---|---|
| SettleKit `SettleKitEscrow.sol` (Solidity, June 2026, MIT) | States, "payer or judge may release, payee may refund", 9 tests | The rule that each side can only give, never take. The situations its tests check (stranger, paying twice, release twice, dispute) are checked again by new tests |
| SettleKit `RecursiveSplitDistributor.sol` | One payment, many recipients | Idea of one deposit for a whole chain. New: levels, own share, return path |
| SettleKit `OperatorVault.sol` | Sums per purpose, periods that expire, optional yield | The account identity as a test, expiry without an administrator |
| cred402 `dispute_court` (Rust, June 2026, Apache-2.0) | Dispute with partial verdict | Partial awards. New: no administrator, deadlines, several adjudicators |
| Ration `audit_anchor` (Rust, NEAR, November 2026, Apache-2.0) | Stores the tip of a hash chain | The contract now computes the chain itself. **Done and checked on testnet** |
| An unpublished Rust program of ours (December 2026) | "No administrator can move a unit; anybody may turn the crank" | The same rule, as an idea |

New since 14 December: everything in this repository. First commit: 23 December 2026.

## 10. What we build on, and what we have seen working

Tried on testnet on 23 December 2026, protocol 30. Transactions: `docs/evidence/2026-12-23-probes.md`.

| Part | Result | Decision |
|---|---|---|
| `soroban-sdk` 28.0.0, stellar-cli 25.2.0 | Builds, deploys, runs | Use. Not 30.x: `stellar-tokens` 0.8.0 asks for ^28 |
| Split of a payment with Circle's test USDC | Works, one signature | Core |
| Test USDC without a faucet | 1,000 test XLM from friendbot bought 2,068 USDC on the testnet exchange | The demo needs no sign-up. If the pool is ever empty: own test token, named as such |
| OpenZeppelin smart account 0.8.0 with a passkey, `smart-account-kit` 0.11.1 | Account created and invoice paid, fee paid by our own sponsor. **The passkey was made by software, not by a real fingerprint sensor.** | Use |
| Public relayer of the Stellar foundation | Answers, but only sponsors calls on its own list | Own sponsor in our service, same interface |
| DeFindex vaults on testnet | XLM vault works (10 XLM in, 9.9998657 out). Its USDC vault holds Blend's test token, not Circle's. Both had nothing invested, so there is no yield to show | Not in the demo |
| Record hash | Contract and an independent Python script agree | Core |
| Circle's EURC on testnet | Exists, no exchange pool against XLM found | Not in the demo |

**The yield vault is not built.** `Terms.vault` must be empty and the contract answers `VaultOff`. DeFindex has other
function signatures than SEP-56 and would need an adapter.

## 11. The parts

```
app (browser)  --signs with passkey-->  service (Rust)  --pays the fee-->  Stellar testnet
     |                                    |  reads events, calendar, PDF        factory -> one site per project
     +---- reads balances directly -------+------------------------------------>
```

- **One contract per site.** Its address is the account number. Money of different projects is never mixed.
- **Factory.** Deploys the one fixed code. No administrator.
- **Service.** Pays fees, keeps the record in SQLite, writes PDFs and a calendar file. It holds no right in any site. It
  sends no messages; the calendar file is for the office's own calendar.
- **App.** Words of the trade, no words of the chain: "in the account", "yours from 14 March", "sign with fingerprint".
  Amounts in the currency of the site. No conversion: whoever calculates in another currency carries the exchange risk,
  and the app says so. Contract errors have a sentence each.

**The two documents**

1. Certificate of completion: site, lot, parties, date, who certified or "by silence", amount now due, transaction.
2. Statement of account: every entry, totals, what is due when, the last day, the tip. Can be checked with one command.

Documents that people upload stay in the service, only their hash goes on the chain. **Limit of this version:** whoever
has the link can read the file. Real use needs a login per party.

## 12. Properties and results

**Properties to be tested with random sequences of calls**

1. `owed` equals the sum of `held + reserved + due` of all lots, and the account never holds less than the cash part.
2. For each lot: `paid_in + from_above + gains = held + reserved + due + passed_down + released + awarded + refunded`.
3. After `last_day` plus one `release` per lot nothing is held or reserved.
4. No payee ever receives more than the holdbacks of his lots. No claimant receives more than he claimed.
5. As long as neither the certifier has certified nor a period has run out nor an adjudicator has decided, no money
   from the client leaves the account except back to the client.

**Result, 23 December:** the arithmetic held in 40,000 random sequences (`contracts/books/tests/chain.rs`) and the
contract in the random games of `contracts/site/tests/random.rs`, with claims made by the client or the direct payer
only.

## 13. Not checked

- No lawyer, no audit, no user. Nobody in the building trade has been asked: demand is an assumption.
- A passkey was only tried with a software authenticator, not with a fingerprint sensor.
- The testnet may be reset in 2027. The dates are not announced [P]. Contract ids then vanish, `./demo` makes new ones.

## Sources

Read on 23 December 2026. "Summary" means that we saw it through a search result and not in the original.

- [A] Pye Tait for the British government, "Retentions in the construction industry", BEIS research paper 17, 2017: https://assets.publishing.service.gov.uk/media/5a821ff740f0b62305b929d8/Retention_Payments_Pye_Tait_report.pdf
- [B] Siteline survey of May 2026, reported by Contractor Magazine: https://www.contractormag.com/management/news/55403190/subcontractors-are-still-financing-their-own-jobs-2026-survey-finds
- [C] Construction Enquirer, 3 November 2026: https://www.constructionenquirer.com/2026/11/03/isg-recoveries-hit-46m-but-trade-creditors-wont-get-a-penny/
- [D] VOB/B section 17: https://lxgesetze.de/vob-b-2016/17
- [E] Article on KRS 371.160 and 371.410, not the statute itself: https://www.mondaq.com/unitedstates/government-contracts-procurement-ppp/1729010/important-update-to-retainage-requirements-for-private-construction-projects-in-kentucky
- [F] Builders Lien Act: https://free.bcpublications.ca/civix/document/id/complete/statreg/97045_01
- [G] Summary: https://www.legislation.govt.nz/act/public/2023/12/en/latest/ and https://www.dlapiper.com/en-gb/insights/publications/2023/04/construction-contracts-retention-money-amendment-act
- [H] Summary: https://wa.gov.au/system/files/2024-10/retention_trust_scheme_-_retention_money_trust_accounting_guidelines.pdf and https://hwlebsworth.com.au/press-pause-queensland-project-trust-accounts/
- [I] Summary: https://www.nortonrosefulbright.com/en/insights/publications/2025/12/construction-act-changes-in-ontario-are-finally-here
- [J] Government response of March 2026: https://www.gov.uk/government/consultations/late-payments-tackling-poor-payment-practices/outcome/late-payment-consultation-time-to-pay-up-government-response-web-version and CMS on the bill, 3 June 2026: https://cms.law/en/gbr/legal-updates/The-retentions-ban-under-the-microscope-a-deep-dive-into-the-Commercial-Payments-Bill
- [K] Summary: https://www.dlapiper.com/en/insights/publications/global-construction-bulletin/2025/september-2025/security-of-payment-uk-and-ireland
- [L] Summary: https://www.hakedis.org/yapim-islerinde-teminat-ve-teminat-iadeleri/
- [M] FIDIC 2017, clause 10.1 through Fenwick Elliott: https://www.fenwickelliott.com/knowledge-hub/international-quarterlies/issue-26/taking-over-the-meaning-of-completion-under-the-2017-fidic-contracts/ (28 days to answer; without an answer the certificate is deemed to be issued on the 14th day after the notice). Clause 14.9 as a summary. We did not have the contract itself
- [N] https://developers.stellar.org/docs/learn/fundamentals/contract-development/storage/state-archival and https://developers.stellar.org/docs/networks/resource-limits-fees
- [O] https://developers.stellar.org/docs/build/guides/conventions/upgrading-contracts
- [P] https://developers.stellar.org/docs/networks
- Neighbours: https://github.com/Trustless-Work/trustlesswork-smart-contract-stellar/blob/HEAD/docs/CONTRACT_REFERENCE.md, https://github.com/Octoul/zk-private-payments, https://github.com/NeonsLabs/stellar-homes-contract, https://chain.link/hack-26/projects/buildlink-automated-construction-escrow-powered-by-chainlink
- Smart accounts: https://github.com/stellar/smart-account-kit, fees: https://developers.stellar.org/docs/build/guides/transactions/fee-sponsorship
