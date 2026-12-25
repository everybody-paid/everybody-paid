# Everybody Paid

**Onchain payments for construction: the client pays once, everybody on the job is paid in the same second.**

Money sticks in the middle of a building job: owner to main contractor a median of 17 days, main contractor to
subcontractor 50, in one payment company's own ledger ([Built](https://getbuilt.com/blog/subcontractor-payment-delays/),
a vendor's figure). Here the whole chain is paid by **one transaction**, and nobody in the middle ever holds somebody
else's money.

```
  Each company signs what it asks for, the applications of the companies below inside it.
  The client presses once.

      CLIENT  pays 100.00 ──────────────  one transaction, one ledger  ──────────────┐
                                                                                    v
        BUILDER 58.90          ELECTRICIAN 28.50          PAINTER 7.60          HOLDBACK ACCOUNT 5.00
        (his own part)         (the builder never         (the builder never    3.10 builder, 1.50 electrician,
                                held it)                   held it)             0.40 painter; released by
                                                                                certificate or by date
```

![The first screen: a real payment running down the chain](docs/screens/front-1440.png)

![The client has pressed once: three companies are paid](docs/screens/front-paid-1440.png)

**The same job in the app**, from a walk of four companies that had never met, on testnet:

| The builder signs, the two below inside his figure | The client sees everybody and presses once |
|---|---|
| <img src="docs/screens/apply-390.png" width="260" alt="Application for payment with the electrician and the painter included"> | ![Before the press: 400.00 to three companies](docs/screens/to-pay-1440.png) |
| <img src="docs/screens/painter-paid-390.png" width="260" alt="The painter's phone: You are paid"> | ![After the press: everybody paid](docs/screens/paid-1440.png) |

![The project afterwards: what is kept back stays in the holdback account](docs/screens/project-1440.png)

**Live: https://everybodypaid.ereboslab.com** (press the button on the first screen; nothing to install). On your own
machine it runs with one command, see [How to run](#how-to-run). Stellar **testnet** only: no real money.

## How to run

You need Rust (rustup), a C compiler, Node 22.12 or newer and an internet connection. No key, no account, no faucet,
no environment variable.

```
scripts/demo.sh
```

It builds the app and the service, starts them and opens `http://localhost:8787` (or the next free port, which it
prints). Use `localhost`, not `127.0.0.1`: passkeys are bound to the name. Mail is written to files in `data/mail`,
nothing leaves your machine. Without Node, `scripts/demo.sh --story` plays the holdback account in the terminal
([`docs/STORY.md`](docs/STORY.md)). All settings are optional: [`service/README.md`](service/README.md).

## Try it in three steps

1. **Press it.** On the first page a sample client, builder, electrician and painter have their applications waiting
   (ready three to four minutes after the first start, when its contract is on the test network): press "Pay all three now". One real transaction: the three
   test wallets on the picture go up, and the hash and public proof appear under it. No sign-in.
2. **Make your own site.** "Start your site": a code by mail (locally: the newest file in `data/mail`), your company,
   a passkey (your fingerprint, no wallet, no seed phrase, fees are paid for you), test money with one button. Open a
   project and invite the others by mail.
3. **Run a month.** A subcontractor states progress by trade and signs. The company above includes that share or
   leaves it out with a reason, and signs. The client sees the whole tree and pays once.

## The sample

`/sample` shows the sample site as the contract has it: who is owed what, what is held, every entry of the record.
It is read only and apart from real projects.

## Verify it yourself

On testnet, 24 December 2026:

| | |
|---|---|
| Factory (contract version 3) | [`CBF5267TRV5PMFWUFMX4DVIELGQR24TRO4LYSZHREW2JEAUKES6YM566`](https://stellar.expert/explorer/testnet/contract/CBF5267TRV5PMFWUFMX4DVIELGQR24TRO4LYSZHREW2JEAUKES6YM566) |
| A site with nine companies on four levels | [`CCGZKDHXLDUK4CMW35V3A6RFY3NUPI4OUPZ23XOEOGATD3YS27PMBBOX`](https://stellar.expert/explorer/testnet/contract/CCGZKDHXLDUK4CMW35V3A6RFY3NUPI4OUPZ23XOEOGATD3YS27PMBBOX) |
| What one press did there | 1,000.00 paid once: nine companies received their net amounts, 50.00 was kept |
| One press for 32 companies, the most there is | [transaction `23bba35492313982...`](https://stellar.expert/explorer/testnet/tx/23bba35492313982575ee7848678ede03bbb1667c83615c78e3598506950260b), network fee 0.029 XLM |
| Every transaction with its fee | [`deployments/testnet.json`](deployments/testnet.json) |
| Refused: press twice, take back a paid application, pay a paid invoice again | same file, `refused` |

Run for half an hour as on the server (before the last repairs), with the service killed, the network cut and the database destroyed and
restored: 19 presses paid, memory at most 16 MB, and after the restore and after a rebuild from the chain alone, 9 sites
checked against the chain, 0 differ ([`docs/evidence/soak-2026-12-24.txt`](docs/evidence/soak-2026-12-24.txt)).

Walked in a browser against testnet, from an empty service: the client, the builder, an engineer and an adjudicator sign
up with passkeys, the builder brings in an electrician and a painter he has never met, the three apply, the client pays
all three with one press, then completion, certificate, claim, answer, decision, record, offline (`app/e2e/walk.mjs`;).

| Command | What it shows |
|---|---|
| `contracts/scripts/verify-build.sh` | the code on testnet is, byte for byte, the code here (needs `stellar` 25.2.0; tried on macOS and as built on Linux, both arm64) |
| `python3 scripts/tip_reference.py deployments/testnet-statement.json` | the record recomputed with Python's standard library only |
| `service/target/quick/holdback verify deployments/testnet-statement.json` | record and every sum checked against the chain |
| `contracts/scripts/test.sh` | the sums to the last unit, one signature, no double payment, a refused receiver, 32 companies |
| `python3 contracts/scripts/chain_play.py` | deploys a factory of your own and plays the nine companies (needs the `stellar` tool 25.2) |

## How it works

- **Applications are signed bottom up.** A share is the figure its owner signed; nobody above can write another.
  Every application waiting below must be included or left out on record.
- **The client signs one digest and one transfer.** What he saw is what is paid. Each company has a smallest amount
  it signed for; nobody is paid less, nobody ever pays in.
- **A receiver who cannot be paid** (no trustline, frozen) does not stop the others: his money waits in his name.
- **The holdback account**: the 5 percent is set aside once, each company's share under its own contract, released by
  certificate or by date. Silence releases and never takes. No administrator, no upgrade, no pause, no coin of ours.
- **Stellar** gives: a payment to many in one ledger, passkey accounts, sponsored fees, Circle's test USDC, and
  periods by ledger time.

One picture of the parts: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md). Running it: [`docs/RUNBOOK.md`](docs/RUNBOOK.md).
Why and against what: [`docs/DESIGN.md`](docs/DESIGN.md). Contract and routes: [`docs/INTERFACES.md`](docs/INTERFACES.md).

## What is not done

- Testnet only. **No audit, no lawyer, and nobody in the building trade has used or been asked about it.** It is not a
  bank account or a trust account and claims to fulfil no law.
- The container image of `deploy/` runs the live address on Linux arm64. It has not been built on amd64.
- Passkeys and phone notifications have not been tried on a real phone or with a real fingerprint sensor.
- The front page and the walk ran in a headless Chromium with its software authenticator. Early payment, sending an
  application back and leaving a company out were not walked in the app (their rules are tested in the contract).
- A company with one passkey that loses it loses the money on its account: nobody can restore it, we neither. The app
  asks for a second one.
- A contractor cannot change an offer: he says what should be different, and the payer offers again. Mail is in English.
- At most 32 companies per press (played on testnet; in the contract's test host 49 million of 400 million
  instructions and 12,644 of 16,384 event bytes). A bigger site pays in packages.
- Once included in an application above, a company waits until that one is paid, withdrawn, sent back or runs out.
- No way from a bank account to USDC and back. Circle can freeze USDC.
- The network keeps events for about 7 days. A record can be refilled from anybody's statement
  (`holdback import`); names, files and accounts exist only in the service's database and its backups.
- Hebrew, Arabic, Latin, Greek, Cyrillic, Devanagari and simplified Chinese print in the papers; others print as `?`.

## Layout

| Folder | |
|---|---|
| `contracts/` | `books` (money arithmetic), `rules`, `site` (applications, chain payment, holdback account), `factory` |
| `service/` | Rust: sign-in, companies and rights, encrypted files, mail, fee sponsor, follower, papers, proof, backups |
| `app/` | React app for office and phone, built on Astryx |
| `deploy/` | one container image, compose file, Caddy block |

"Holdback" is the name of the safety part and of the code folders; the product is Everybody Paid.

**Written during the event:** everything in this repository, from 23 December 2026 on. This public history is a fresh
one that starts on 24 December; the commits before it are not published. What anybody can check from 23 December are
the [trial transactions on testnet](docs/evidence/2026-12-23-probes.md). No code from before; ideas
and test situations from our own earlier projects and every dependency are listed in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Apache-2.0.
