# Third-party notices

Everything listed is used as a dependency, unchanged, from crates.io or npm. No source file of somebody else is copied
into this repository.

| Part | Where the full list is |
|---|---|
| Contracts | below; every package and version in `Cargo.lock` |
| Service | `service/THIRD_PARTY_NOTICES.md`; every package and version in `service/Cargo.lock` |
| App | `app/THIRD_PARTY_NOTICES.md`, licence texts in `app/licenses/`; every package in `app/package-lock.json` |

Direct dependencies are MIT, Apache-2.0 or BSD. Further down the trees there are also other permissive licences
(ISC, Unicode-3.0, Zlib, CDLA-Permissive-2.0), and the build tool Vite uses `lightningcss` (MPL-2.0), unchanged and not
shipped.

## Contracts

| Source | Version | Licence | Used for | Changed |
|---|---|---|---|---|
| [soroban-sdk](https://github.com/stellar/rs-soroban-sdk), Stellar Development Foundation | 28.0.0 | Apache-2.0 | Dependency of the contracts | No |
| [proptest](https://github.com/proptest-rs/proptest) | 1.12.0 | MIT or Apache-2.0 | Random sequences in the tests only | No |

## Typeface of the app

Archivo (`app/public/fonts/`), Omnibus-Type, SIL Open Font License 1.1, unmodified; licence text beside it (`OFL.txt`).

## Used on testnet, deployed by others

| What | Licence |
|---|---|
| The passkey account of [OpenZeppelin Stellar Contracts](https://github.com/OpenZeppelin/stellar-contracts) 0.8.0, Copyright (c) 2024 OpenZeppelin, and its WebAuthn verifier | MIT, text in `licenses/openzeppelin-stellar-contracts-MIT.txt` |
| Circle's test USDC | not software we ship |

We did not rebuild the account code; the app uses the hash that is on testnet.

## Our own earlier work, written before 14 December 2026

No file was copied. Ideas, rules and test situations were carried over to Soroban.

| Source | Date | Licence there | What is carried over | Where it shows |
|---|---|---|---|---|
| Ration, `contracts-near/audit_anchor` | November 2026 | Apache-2.0 | Strict sequence and one tip for a hash chain. Here the contract computes the chain itself | `contracts/site/src/record.rs` |
| SettleKit, `SettleKitEscrow.sol`, `OperatorVault.sol`, `RecursiveSplitDistributor.sol`, Copyright (c) 2026 caelum0x | June 2026 | MIT, text in `licenses/settlekit-MIT.txt` | Who may release and who may give back, account identity, the situations to test | `contracts/books`, `contracts/site` |
| cred402, `contracts/dispute_court` | June 2026 | Apache-2.0 | Partial verdicts | `contracts/site/src/claims.rs` |
| An unpublished Rust program of ours | December 2026 | our own | "No administrator, anybody may trigger what is due" | the design |

Not used because of its licence: OpenZeppelin Relayer (AGPL-3.0). The service has its own small sponsor.
