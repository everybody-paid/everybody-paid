# Everybody Paid: the product

24 December 2026. Everything finished 28 December; the contest closes 29 December, 20:00 UTC. Testnet only.
Interfaces and the chain payment: [`INTERFACES.md`](INTERFACES.md). Why: [`DESIGN.md`](DESIGN.md). Folders and code
names stay `holdback`. "Holdback account" is the name of the safety part only.

**Everybody Paid**
**The client pays once. The builder, the electrician and the painter all get their money in the same second.**

The line is literal: one transaction, one ledger, up to 32 companies on up to four levels of contracts.

## Who and what job

Sites priced in dollars or euros: a client, a main contractor, subcontractors on up to three further levels, an engineer
who certifies, somebody both sides accept to decide claims. The job of a subcontractor: "Pay me when the client pays,
not seven weeks later." Of a client: "Show me that my money reached the people who did the work." Of a main contractor:
"Pay my chain without my own money in between."

The problem is measured, our users are not: one payment company's ledger has a median of 17 days from owner to main
contractor and 50 from main contractor to subcontractor ([Built](https://getbuilt.com/blog/subcontractor-payment-delays/),
a vendor's own figure, retainage not counted); a survey of over 600 firms has subcontractors waiting 51 days on average
([Billd 2026](https://billd.com/blog/billds-sixth-annual-national-subcontractor-market-report-reveals-the-playbook-behind-the-industrys-fastest-growing-subcontractors/)).
Nobody in the trade has been asked about this product.

The public sector in Britain knows the cure, the project bank account: paid "directly and simultaneously to all members
of a supply chain" ([Construction Playbook](https://assets.publishing.service.gov.uk/media/6312222de90e075880923330/14.116_CO_Construction_Playbook_Web.pdf), 2022).
It needs a bank, a trust deed and, in Wales "a typical timescale for setting up an account can be 4-6 weeks" ([WPPN 010](https://www.gov.wales/wppn-010-project-bank-accounts-html)).
Ours needs a sign-up and a fingerprint. It is not a bank account and fulfils no law.

## The parts, and how they play together

| Part | What the user sees | State |
|---|---|---|
| Pay the chain | Client presses once, every company's net arrives, every holdback is set aside | New, contract version 3 |
| Applications for payment | Progress by trade in percent and money, photos, the shares of the companies below, each signed by its owner | New |
| Holdback account | Retention held for years, released by certificate or date, claims and decisions | Built |
| Certificates on the phone | Photo, note, one touch on site; works when reception returns | Built, walk on a phone open |
| Companies, roles, passkeys, invitations | Register alone, invite, lose a phone, carry on | Built |
| Live | The amount lands on every open screen; a notification on a phone that allowed it | New |
| Your money | What has a date ("18,400 released 14 March") and what waits for whom | New |
| Early payment | A company pays a subcontractor today for a fee the subcontractor put in his application | New, last in line |
| Proof | A public page for each payment: amounts, addresses, record entry, recomputed hash | New |
| Papers, mails, calendar | Statement, certificate, claim record in many scripts; reminders | Built, say the new name and payments |

## The first ten seconds (front page)

1. **Everybody Paid.** The line, as the only large words.
2. Under it the chain: client, builder, electrician, painter. It replays the newest payment of the sample project with
   its real amounts, under the words "replay of a payment on the test network" and a link to its proof page. Money runs
   down, four figures land at once, a smaller part drops into the lock. No invented number: no sample payment, no replay.
3. Two buttons: "Start your site", "Open the sample". One line: what a project bank account takes, with its source.

## The moment nobody forgets

The client's phone shows one number and one button: "Pay 100,000.00 to 4 companies". One touch. The number breaks apart
and runs down the lines of the chain; on the builder's, the electrician's and the painter's phones, lying next to it,
the screen lights with their own amount and they ring. Under the chain: "4 companies, one transaction, {time}" with the
proof link. The amounts shown are the contract's (`quote`), the arrival is read from the chain, never assumed.

Honest limits: a closed phone rings only if the person allowed notifications (on iPhone only for the app added to the
home screen); an open page lights and sounds. Not yet tried on a real phone.

## The site's life

1. The client opens the project, the main contractor invites his subcontractors, each accepts his contract.
2. Month end: the painter states progress by trade, adds photos, signs. The electrician does the same and includes the
   painter's share. The builder includes both and his own work. Each sees what he will get and what is kept, before
   signing.
3. The client sees the whole tree and what was **left out, with the reason**. He pays, or sends it back naming the line.
4. Everybody is paid. Whoever cannot receive has his money waiting in his name; the others are paid.
5. Completion, certificate or silence, first half released; claims; defects period; the rest released by date.

## "Why should I agree?" The main contractor

- **You need no money of your own in between.** Your subcontractors are paid out of the same transaction as you.
- **They can price lower.** 54 percent of subcontractors include the cost of capital in their bids (Billd 2026). A British
  government guide of 2012 reports research that a typical 10 million pound project "could" save 1 to 2.5 percent through
  fair payment and project bank accounts
  ([guide](https://assets.publishing.service.gov.uk/media/68639794b466cce1bb121a66/A-guide-to-Project-Bank-Accounts-in-construction-for-government-clients-July-2012.pdf)). We have measured neither.
- **Disputes have less room.** Every share was signed by its owner before anybody paid. "You told me another sum" ends.
- **You keep your security.** Your holdback on each subcontractor, your claims, your certificate dates.
- **What you give up:** the weeks you sit on their money, and the client sees what each company on the site gets. If you
  want to finance a subcontractor, pay him early for an open fee. If you live on the float, this is not for you.

## What must be true for a stranger

| # | Test |
|---|---|
| 1 | From the front page to a company with an account without typing an address |
| 2 | Four companies on four levels apply; the client pays once; four accounts change in one transaction |
| 3 | The sum of what arrived and what was kept equals what the client paid, to the last unit |
| 4 | A subcontractor who applied and is not included is visible to the client, with the reason |
| 5 | One receiver without the right to hold the token: three are paid, his money waits, he names another address |
| 6 | A changed amount after the client looked: the payment is refused, nothing moves |
| 7 | Press twice, close the browser after the touch: paid once, or clearly not |
| 8 | A claim, a certificate and a release on the same site as before |
| 9 | The proof page opens without sign-in and recomputes the hash |

## Left out

| Left out | Why |
|---|---|
| Real money, mainnet, bank transfer in and out | Outside the limits |
| More than 32 companies under one application | The network's limit on events per transaction (INTERFACES, section 3). A bigger site is several packages, each paid with one press |
| Automatic payment on a date | Would need the client's money in advance; silence never takes |
| Set-off of a claim against a payment | A claim reaches the holdback only; the client can send the application back |
| Hiding amounts | Everything on the chain is public. A company not put on the site is not seen at all |
| Finding a subcontractor who is not on the site | Impossible; a subcontractor protects himself by being on it |
| Yield, euro token, register check, native apps, SMS, chat | Not built |
| Cut from the earlier plan to make room | Company export screen, more bounce handling, 24-hour run log, new translations until 27 December, a second comparison round |
