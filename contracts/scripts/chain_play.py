#!/usr/bin/env python3
"""Deploys version 3 to Stellar testnet and plays the sample site: nine companies on four levels, their
applications for payment, and one press of the client that pays all of them. Test keys and test money only.

    contracts/scripts/build.sh && python3 contracts/scripts/chain_play.py [--largest]

`--largest` also plays one press for 32 companies on a second site, to measure it (about 20 minutes).
Writes deployments/testnet.json and deployments/testnet-statement.json. The periods are real days: the
second month is left waiting, so the sample shows a payment that has not been pressed yet.
"""
import datetime
import hashlib
import json
import subprocess
import sys
import tempfile
import time

from play import NETWORK, ROOT, UNIT, USDC, Chain, document, usdc

DAY = 86_400
# name, trade label on chain, lot above, amount asked in the first month, what must arrive
COMPANIES = [
    ("builder", "Main works", None, 1_000, "380.00"),
    ("electrician", "Electrical", 1, 300, "171.00"),
    ("plumber", "Plumbing", 1, 220, "123.50"),
    ("painter", "Painting", 1, 80, "52.25"),
    ("trays", "Cable trays", 2, 120, "76.00"),
    ("heating", "Heating", 3, 90, "57.00"),
    ("scaffold", "Scaffolding", 4, 25, "23.75"),
    ("cables", "Cable pulling", 5, 40, "38.00"),
    ("insulation", "Insulation", 6, 30, "28.50"),
]
MOST_FROM_ABOVE = 40


def people(c, names):
    for name in names:
        c.person(name)
        print(f"  {name:<12} {c.address[name]}")


def trust(c, names):
    for name in names:
        c.record(f"{name} trusts USDC",
                 c.cli("tx", "new", "change-trust", "--source", name, "--line", USDC, "--network", NETWORK))


def deploy(c, token):
    wasm = {n: ROOT / "target/contracts" / f"holdback_{n}.wasm" for n in ["site", "factory"]}
    hashes = {n: hashlib.sha256(p.read_bytes()).hexdigest() for n, p in wasm.items()}
    done = c.cli("contract", "upload", "--wasm", str(wasm["site"]), "--source", "deployer", "--network", NETWORK)
    if "Signing transaction" in done.stderr:
        c.record("upload the site code", done)
    done = c.cli("contract", "deploy", "--wasm", str(wasm["factory"]), "--source", "deployer", "--network",
                 NETWORK, "--", "--site_wasm", hashes["site"], "--tokens", json.dumps([token]))
    c.record("deploy the factory", done)
    return done.stdout.strip().strip('"'), hashes


def open_site(c, factory, token, title):
    terms = {
        "title": title, "client": c.address["client"], "token": token, "deed": document(f"agreement {title}"),
        "adjudicators": [c.address["judge1"], c.address["judge2"]],
        "periods": {"certify": 14 * DAY, "answer": 14 * DAY, "decide": 28 * DAY, "object": 28 * DAY},
        "min_own_bps": 2000, "vault": None,
    }
    salt = hashlib.sha256((title + c.address["client"]).encode()).hexdigest()
    done = c.cli("contract", "invoke", "--id", factory, "--source", "client", "--network", NETWORK,
                 "--send=yes", "--", "open", "--salt", salt, "--terms", json.dumps(terms))
    site = json.loads(done.stdout)
    c.record(f"client opens {title}", done, site)
    return site, terms


def contract_on_site(c, site, lot, name, label, above):
    """Offer, acceptance and, below another lot, the client's approval."""
    payer = "client" if above is None else c.payee[above]
    terms = json.dumps({
        "label": label, "payee": c.address[name], "certifier": c.address["engineer"], "rate_bps": 500,
        "first_bps": 5000, "defects": 365 * DAY, "long_stop": int(time.time()) + 540 * DAY,
        "deed": document(label),
    })
    parent = [] if above is None else ["--parent", str(above)]
    c.invoke(f"{payer} offers lot {lot} to {name}", site, payer, "offer_lot", *parent, "--terms", terms)
    c.invoke(f"{name} accepts", site, name, "accept_lot", "--lot", str(lot), "--payout", c.address[name])
    if above is not None:
        c.invoke(f"client approves lot {lot}", site, "client", "approve_lot", "--lot", str(lot),
                 "--limit", usdc(MOST_FROM_ABOVE))
    c.payee[lot] = name


def apply(c, site, lot, gross, least, below, month, fee_bps=200):
    """A company signs what it asks for, the applications below inside it."""
    shares = [[n, c.read(site, "application", "--lot", str(n))["digest"]] for n in below]
    request = {
        "gross": str(gross), "least": str(least), "early_fee_bps": fee_bps,
        "valid_until": c.valid_until[month], "shares": shares, "left_out": [],
        "doc": document(f"application month {month} lot {lot}"),
    }
    name = c.payee[lot]
    return c.invoke(f"{name} applies, month {month}", site, name, "apply_payment", "--lot", str(lot),
                    "--request", json.dumps(request))


def press(c, site, root, digest):
    """What the client sees, then the one signature."""
    quote = c.read(site, "quote", "--lot", str(root))
    started = time.time()
    paid = c.invoke(f"client pays {len(quote)} companies with one press", site, "client", "pay_application",
                    "--lot", str(root), "--digest", digest)
    return quote, paid, round(time.time() - started, 1)


def balance(c, token, name):
    return f"{int(c.read(token, 'balance', '--id', c.address[name])) / UNIT:.2f}"


def nine(c, factory, token):
    site, terms = open_site(c, factory, token, "Riverside School")
    for lot, (name, label, above, _, _) in enumerate(COMPANIES, start=1):
        contract_on_site(c, site, lot, name, label, above)
    below = {lot: [n for n, x in enumerate(COMPANIES, start=1) if x[2] == lot] for lot in range(1, 10)}

    print("Month 1: nine applications, bottom up, then one press")
    digests = {}
    for lot in range(9, 0, -1):
        gross, cash = COMPANIES[lot - 1][3], COMPANIES[lot - 1][4]
        least = int(float(cash) * UNIT)
        digests[lot] = apply(c, site, lot, gross * UNIT, least, below[lot], 1)
    quote, paid, seconds = press(c, site, 1, digests[1])
    received = {name: balance(c, token, name) for name, *_ in COMPANIES}
    wanted = {name: cash for name, _, _, _, cash in COMPANIES}
    if received != wanted or int(paid["total"]) != int(usdc(1_000)) or paid["waiting"]:
        raise SystemExit(f"the press did not pay what was signed: {received} {paid}")
    kept = f"{int(c.read(site, 'health')['in_account']) / UNIT:.2f}"

    print("Refused (simulated, nothing sent)")
    refused = []
    for attempt, source, function, args in [
        ("the client presses a second time", "client", "pay_application",
         ["--lot", "1", "--digest", digests[1]]),
        ("a company takes back a payment that was made", "electrician", "withdraw_application", ["--lot", "2"]),
        ("the builder pays a paid invoice again", "builder", "pay_invoice",
         ["--lot", "2", "--number", "1", "--gross", usdc(300), "--doc", document("again")]),
    ]:
        number = c.refused(site, source, function, *args)
        refused.append({"attempt": attempt, "contract_error": number})
        print(f"  {attempt:<58} error {number}")

    print("Work goes on: a certificate, a claim")
    c.invoke("cables reports completion", site, "cables", "apply_completion", "--lot", "8", "--doc",
             document("cables completion"))
    c.invoke("engineer certifies the cable pulling", site, "engineer", "certify", "--lot", "8", "--doc",
             document("cables certificate"))
    c.invoke("client claims 2 from the painter", site, "client", "claim", "--lot", "4", "--by",
             c.address["client"], "--amount", usdc(2), "--doc", document("paint on the windows"))

    print("Month 2: applications in, the painter pays the scaffolder early, the client has not pressed yet")
    month_two = [40, 100, 30, 60, 80, 20, 25, 70, 200]  # amounts of lots 1..9 before their shares
    gross = {}
    for lot in range(9, 0, -1):
        inside = sum(gross[n] for n in below[lot])
        gross[lot] = inside + month_two[9 - lot] * UNIT // 2
        digests[lot] = apply(c, site, lot, gross[lot], (gross[lot] - inside) // 2, below[lot], 2)
    # the payer signs the application and the amount it was shown
    least = int(c.read(site, "application", "--lot", "7")["least"])
    early = c.invoke("painter pays the scaffolder early", site, "painter", "pay_early", "--lot", "7",
                     "--digest", digests[7], "--amount", str(least - least * 200 // 10_000))
    waiting = c.read(site, "quote", "--lot", "1")
    return site, terms, refused, {
        "lots": [{"lot": n, "company": name, "label": label, "above": above}
                 for n, (name, label, above, _, _) in enumerate(COMPANIES, start=1)],
        "first_press": {"total": paid["total"], "seconds": seconds, "quote": quote,
                        "received_usdc": received, "kept_usdc": kept},
        "paid_early": early,
        "waiting_press": {"digest": digests[1], "valid_until": c.valid_until[2], "quote": waiting},
    }


def largest(c, factory, token):
    """One press for 32 companies, the most the contract takes: one company with 31 directly below."""
    extra = [f"company{n}" for n in range(2, 33)]
    people(c, extra)
    trust(c, extra)
    site, _ = open_site(c, factory, token, "Largest press")
    c.payee = {}
    contract_on_site(c, site, 1, "builder", "Main works", None)
    for lot, name in enumerate(extra, start=2):
        contract_on_site(c, site, lot, name, f"Trade {lot}", 1)
        apply(c, site, lot, UNIT, 0, [], 2, 0)
    digest = apply(c, site, 1, 40 * UNIT, 0, list(range(2, 33)), 2, 0)
    quote, paid, seconds = press(c, site, 1, digest)
    fee = c.transactions[-1]["fee_xlm"]
    if len(quote) != 32 or paid["waiting"]:
        raise SystemExit(f"32 companies were not paid: {paid}")
    return {"site": site, "companies": 32, "tx": c.transactions[-1]["tx"], "fee_xlm": fee, "seconds": seconds}


def main(folder):
    c = Chain(folder)
    c.payee = {}
    now = int(time.time())
    c.valid_until = {1: now + 89 * DAY, 2: now + 89 * DAY}
    print("People (test keys, made for this run)")
    cast = ["deployer", "client", "engineer", "judge1", "judge2"] + [x[0] for x in COMPANIES]
    people(c, cast)
    trust(c, ["client"] + [x[0] for x in COMPANIES])
    token = c.cli("contract", "id", "asset", "--asset", USDC, "--network", NETWORK).stdout.strip()
    c.record("client buys 1,100 USDC", c.cli(
        "tx", "new", "path-payment-strict-receive", "--source", "client", "--send-asset", "native",
        "--send-max", usdc(5_000), "--destination", c.address["client"], "--dest-asset", USDC,
        "--dest-amount", usdc(1_100), "--network", NETWORK))
    factory, hashes = deploy(c, token)
    site, terms, refused, chain = nine(c, factory, token)
    state = c.read(site, "site")
    version = c.read(factory, "version")
    statement = {
        "about": f"Read from Stellar testnet on {datetime.date.today()} by contracts/scripts/chain_play.py.",
        "network": "Test SDF Network ; September 2015",
        "site": site, "terms": terms,
        "entries": [{k: e[k] for k in ("seq", "at", "kind", "lot", "by", "amounts", "doc")} for e in c.entries],
        "tip": state["tip"],
    }
    out = ROOT / "deployments"
    (out / "testnet-statement.json").write_text(json.dumps(statement, indent=2) + "\n")
    checked = subprocess.run(
        [sys.executable, str(ROOT / "scripts/tip_reference.py"), str(out / "testnet-statement.json")],
        capture_output=True, text=True)
    entries = len(c.entries)
    summary = {
        "network": NETWORK, "version": version, "date": str(datetime.date.today()),
        "note": "Test money. Refusals were simulated, not sent.",
        "token": {"code": USDC, "contract": token}, "wasm_sha256": hashes,
        "factory": factory, "site": site, "people": dict(c.address), **chain, "refused": refused,
        "record": {"entries": entries, "tip": state["tip"],
                   "recomputed_by_tip_reference_py": checked.returncode == 0},
        "transactions": list(c.transactions),
    }
    write = lambda: (out / "testnet.json").write_text(json.dumps(summary, indent=2) + "\n")
    write()
    print(f"Site {site}: {entries} entries, record recomputed: {checked.returncode == 0}")
    if checked.returncode != 0:
        raise SystemExit(checked.stderr)
    if "--largest" in sys.argv:
        print("The largest press: 32 companies")
        summary["largest"] = largest(c, factory, token)
        write()
        print(f"  {summary['largest']}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="holdback-keys-") as folder:
        main(folder)
