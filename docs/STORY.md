# The holdback account, played

`scripts/demo.sh --story` plays the safety part of Everybody Paid in the terminal, as it was run on testnet on
23 December 2026: what happens to the money that is kept back. One day of the story lasts one second: the contract
only knows seconds. A real site writes 28 days into its terms, the story writes 28 seconds. Same code.
The one-press payment of the whole chain is on the first screen of the app (`scripts/demo.sh`).

## Minute 1: the money is there, and it belongs to somebody

| Step | What happens |
|---|---|
| A site, two contracts | Client to main contractor, main contractor to electrician, same engineer. 5 % is held back, half at completion |
| Approval | The client agrees that up to 40.00 of the electrician's share may come out of the money above |
| Invoice of 1,000.00 | 950.00 to the main contractor, 50.00 stay in the account |
| Invoice of 600.00 | 570.00 to the electrician; 30.00 are set aside for her **out of the 50.00**. The main contractor adds nothing |

One deposit protects two companies: `50.00 = 20.00 main contractor + 30.00 electrician`.

## Minute 2: the main contractor cannot take it back, and then he is gone

| Step | What happens |
|---|---|
| Same invoice again | Refused: wrong invoice number |
| He claims the electrician's 30.00 | Set aside, paid to nobody. She accepts nothing |
| He tries to decide his own claim | Refused: it needs the adjudicator's signature |
| The adjudicator awards nothing | The 30.00 are hers again |
| Insolvency | The demo never signs with his key again |
| Day 0: she reports completion | The engineer says nothing |
| Day 28 | The certificate counts as given. 15.00 go to her. **Nobody had to sign** |

Refusals are simulated: the network's own answer, nothing is sent.

## Minute 3: a dispute, the end, the proof

| Step | What happens |
|---|---|
| Client claims 6.00, faulty socket | The sum waits |
| She accepts 4.00 | 4.00 back to the client at once, 2.00 go to the adjudicators |
| First adjudicator silent | The second is in charge and awards nothing: 2.00 back to her |
| Defects period over | 11.00 to her |
| End | Electrician 596.00 of 600.00. 20.00 left: the main contractor's own share, with the last day on which it is released |
| Proof | 21 entries recomputed, the hash equals the one in the contract |
| Written | `out/statement.pdf`, `out/certificate.pdf`, `out/statement.json` |

`holdback verify out/statement.json` checks the file against the chain. `python3 scripts/tip_reference.py
out/statement.json` recomputes the hash with nothing but Python's standard library.

## If something fails

| Case | What happens |
|---|---|
| Testnet or friendbot does not answer | The demo stops with the error. The finished run is in `deployments/testnet.json` |
| The exchange has no test USDC left | The demo stops and says so |
| Port 8787 is taken | The next free one is used and printed |
| Node is missing | `scripts/demo.sh --story` still runs; the app needs Node |
