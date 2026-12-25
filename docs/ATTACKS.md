# Attacks that did not succeed

Security review of 24 December 2026, at commit `cdf3d82` of the working history, which is not published. Testnet, the contract test host and a service on one
machine only. This is not an audit, and this file lists only attacks that failed; it says nothing about attacks
that are not in it.

**Tried** = run. **Read** = judged from the code, not run.

## Contracts

| Attack | How | Result |
|---|---|---|
| Pay without the payer's signature | tried (`chain::no_signature_no_payment`) | refused |
| Change what was signed under the payer, or drop a waiting company silently | tried (`chain` tests) | refused |
| A receiver that cannot be paid, to block the others | tried (`chain`) | only his own money waits |
| A 33rd company, to make a payment fail | tried (`chain_costs`) | refused when applying |
| A fifth level of subcontractors | tried (`lots`) | refused |
| A fake site, or a fake token | tried (`attacks`) | not a site of the factory |
| A sham subcontractor to move the holdback down | tried (`attacks`) | stopped by approval, limit, certifier and own share |
| An adjudicator awarding more than was claimed | tried (`attacks`) | refused |
| Random hostile play by every role | tried (`hostile`) | the sums hold after every step |

The 86 tests of the site passed.

## Service

| Attack | How | Result |
|---|---|---|
| A second company reads the first one's company, export, project, file, bundle, statement, applications, inbox, money | tried, two accounts | "there is no such ..." every time |
| A change sent from another web page, or without an origin | tried | refused |
| Fee sponsor: other functions, token approvals, code uploads, accounts with other code or two keys | tried (`tests/policy.rs`) | refused |
| Fee sponsor: a signature in the sponsor's name or "of the source account" | read | refused |
| SQL through any field | read | values are bound parameters |
| A file name with folders; a web page uploaded as a picture | read | name cleaned, type taken from the content, download only |
| Lines injected into the calendar file; markup in mail | read | escaped |
| Push address pointing at a host of the attacker's choice | read | only the push services of four browser makers, no redirects |

## App

| Attack | How | Result |
|---|---|---|
| Script through names in the drawn chain | read | escaped; no other place writes HTML |
| Framing the pages (clickjacking) | read | `frame-ancestors 'none'` and `X-Frame-Options: DENY` |
| A stolen session used to sign | read | every signature asks the passkey with user verification |
| The service worker keeping answers of the service | read | `/v1/` is never cached by it |

## Repository

| Attack | How | Result |
|---|---|---|
| Secret keys, tokens, key files or a database in any commit | tried, search of all 62 commits of the working history by pattern | none found |
| Anything of another, closed product | tried, search for its names in all commits | none found |
