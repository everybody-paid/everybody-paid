#!/usr/bin/env python3
"""Tries, on testnet, to get money out of a site in the ways an outside reading of commit 8e2736e did.
Each attempt has to be refused by the deployed contract. Test keys and test money only.

    python3 contracts/scripts/attacks.py        # after play.py, about four minutes

The setting up is sent to the network. The forbidden calls are simulated: the network's own answer is a
contract error and nothing is sent. Writes deployments/testnet-attacks.json.
"""
import datetime
import hashlib
import json
import tempfile
import time

from play import NETWORK, ROOT, USDC, Chain, document, usdc

PERIODS = {"certify": 10, "answer": 10, "decide": 600, "object": 30}


def main(folder):
    c = Chain(folder)
    for name in ["client", "main", "sub", "engineer", "judge", "friend", "deployer"]:
        c.person(name)
    who = c.address
    for name in ["client", "main", "sub", "friend"]:
        c.record(f"{name} trusts USDC",
                 c.cli("tx", "new", "change-trust", "--source", name, "--line", USDC, "--network", NETWORK))
    token = c.cli("contract", "id", "asset", "--asset", USDC, "--network", NETWORK).stdout.strip()
    for name, amount in [("client", 600), ("main", 100)]:
        c.record(f"{name} buys USDC", c.cli(
            "tx", "new", "path-payment-strict-receive", "--source", name, "--send-asset", "native",
            "--send-max", usdc(3_000), "--destination", who[name], "--dest-asset", USDC,
            "--dest-amount", usdc(amount), "--network", NETWORK))
    factory = json.loads((ROOT / "deployments/testnet.json").read_text())["factory"]
    results = []

    def open_site(tag):
        terms = {"title": tag, "client": who["client"], "token": token, "deed": document(tag),
                 "adjudicators": [who["judge"]], "periods": PERIODS, "min_own_bps": 2000, "vault": None}
        salt = hashlib.sha256((tag + who["client"]).encode()).hexdigest()
        done = c.cli("contract", "invoke", "--id", factory, "--source", "client", "--network", NETWORK,
                     "--send=yes", "--", "open", "--salt", salt, "--terms", json.dumps(terms))
        site = json.loads(done.stdout)
        c.record(f"open the site: {tag}", done, site)
        c.invoke("client offers lot 1", site, "client", "offer_lot", "--terms", lot_terms("main", "main"))
        c.invoke("main contractor accepts", site, "main", "accept_lot", "--lot", "1", "--payout", who["main"])
        return site

    def lot_terms(label, payee):
        return json.dumps({"label": label, "payee": who[payee], "certifier": who["engineer"], "rate_bps": 500,
                           "first_bps": 5000, "defects": 86_400, "long_stop": int(time.time()) + 30 * 86_400,
                           "deed": document(label)})

    def offer_below(site, approve):
        c.invoke("main contractor offers lot 2", site, "main", "offer_lot", "--parent", "1", "--terms",
                 lot_terms("below", "sub"))
        c.invoke("subcontractor accepts", site, "sub", "accept_lot", "--lot", "2", "--payout", who["sub"])
        if approve:
            c.invoke("client approves lot 2", site, "client", "approve_lot", "--lot", "2", "--limit", usdc(1_000))

    def pay(site, lot, source, amount):
        return c.invoke(f"invoice of {amount}", site, source, "pay_invoice", "--lot", str(lot), "--number", "1",
                        "--gross", usdc(amount), "--doc", document("invoice"))

    def refused(site, attempt, source, function, *args):
        number = c.refused(site, source, function, *args)
        results.append({"attempt": attempt, "site": site, "contract_error": number})
        print(f"  REFUSED (error {number}): {attempt}")

    def propose(site, change):
        return c.invoke("adjudicator proposes a change", site, "judge", "propose", "--by", who["judge"],
                        "--change", json.dumps(change), "--doc", document("change"))

    print("S1: one adjudicator and an address of his own")
    site = open_site("attack one")
    pay(site, 1, "client", 200)
    change = str(propose(site, {"Client": who["friend"]}))
    time.sleep(33)
    refused(site, "the adjudicator alone makes a friend the client", "deployer", "execute", "--change", change)
    change = str(propose(site, {"Client": who["friend"]}))
    c.invoke("even with the main contractor's signature", site, "main", "agree", "--by", who["main"],
             "--change", change)
    time.sleep(33)
    c.invoke("the friend becomes the client", site, "deployer", "execute", "--change", change)
    case = str(c.invoke("the friend claims everything held", site, "friend", "claim", "--lot", "1", "--by",
                        who["friend"], "--amount", usdc(10), "--doc", document("claim")))
    time.sleep(14)
    refused(site, "the adjudicator who proposed him awards it", "judge", "decide_claim", "--case", case,
            "--award", usdc(10), "--doc", document("award"))

    print("S5 and after: money that is owed, and a company that wants to be the client")
    site = open_site("attack five")
    pay(site, 1, "client", 100)
    refused(site, "the adjudicator sends owed money away as money sent by mistake", "judge", "return_stray",
            "--by", who["judge"], "--to", who["friend"], "--amount", usdc(1))
    refused(site, "the main contractor is proposed as the new client", "judge", "propose", "--by", who["judge"],
            "--change", json.dumps({"Client": who["main"]}), "--doc", document("change"))

    print("S2: the main contractor's own share after completion")
    site = open_site("attack two")
    pay(site, 1, "client", 200)
    offer_below(site, approve=True)
    c.invoke("engineer certifies lot 1", site, "engineer", "certify", "--lot", "1", "--doc", document("done"))
    receipt = pay(site, 2, "main", 100)
    held = int(c.read(site, "lot", "--lot", "1")["held"])
    if int(receipt["from_above"]) != 0 or held != int(usdc(5)):
        raise SystemExit(f"money passed down after completion: {receipt}, held {held}")
    results.append({"attempt": "pass the client's security down after completion", "site": site,
                    "from_above": "0", "still_held_on_lot_1": str(held)})
    print("  HELD: nothing passed down, 5.00 still held on lot 1")

    print("S3: an old proposal against a newer one")
    site = open_site("attack three")
    old = str(propose(site, {"Payee": [1, who["friend"]]}))
    new = str(propose(site, {"Payee": [1, who["sub"]]}))
    c.invoke("client signs the newer one", site, "client", "agree", "--by", who["client"], "--change", new)
    time.sleep(33)
    c.invoke("the newer one is carried out", site, "deployer", "execute", "--change", new)
    refused(site, "a stranger carries out the older proposal", "friend", "execute", "--change", old)

    print("S4: the client against a lot he never approved")
    site = open_site("attack four")
    offer_below(site, approve=False)
    pay(site, 2, "main", 100)
    refused(site, "the client claims the main contractor's own money", "client", "claim", "--lot", "2", "--by",
            who["client"], "--amount", usdc(5), "--doc", document("claim"))

    out = {"network": NETWORK, "date": str(datetime.date.today()), "factory": factory,
           "note": "Test money. Refused calls were simulated, not sent.", "results": results,
           "transactions": c.transactions}
    (ROOT / "deployments/testnet-attacks.json").write_text(json.dumps(out, indent=2) + "\n")
    print(f"All refused. {len(c.transactions)} transactions of setting up, see deployments/testnet-attacks.json")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="holdback-keys-") as keys:
        main(keys)
