#!/usr/bin/env python3
"""Deploys the factory to Stellar testnet and plays a whole project with three levels of contracts, from
the first invoice to the last release. Test keys and test money only.

    contracts/scripts/build.sh && python3 contracts/scripts/play.py

Needs the `stellar` tool and Python 3.10. Keys are made for this run in a temporary folder and
deleted at the end. Writes deployments/testnet.json and deployments/testnet-statement.json.
One day of the story lasts one second: the contract only knows seconds.
"""
import datetime
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
NETWORK = "testnet"
RPC = "https://soroban-testnet.stellar.org"
USDC = "USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5"
UNIT = 10_000_000
PEOPLE = ["deployer", "client", "main", "electrician", "installer", "engineer", "judge1", "judge2"]
PERIODS = {"certify": 28, "answer": 28, "decide": 28, "object": 28}
DEFECTS = 90  # long enough that it cannot end between a dispute's simulation and its ledger


class Chain:
    def __init__(self, folder):
        self.folder = folder
        self.address = {}
        self.transactions = []
        self.entries = []

    def cli(self, *words, check=True):
        cmd = ["stellar", *words, "--config-dir", self.folder]
        # the tool wants --config-dir before the contract's own arguments
        if "--" in words:
            at = words.index("--")
            cmd = ["stellar", *words[:at], "--config-dir", self.folder, *words[at:]]
        done = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
        if check and done.returncode != 0:
            raise SystemExit(f"failed: {' '.join(words)}\n{done.stderr[-2000:]}")
        return done

    def person(self, name):
        self.cli("keys", "generate", name, "--fund", "--network", NETWORK)
        self.address[name] = self.cli("keys", "address", name).stdout.strip()

    def record(self, step, done, site=None):
        """Notes the transaction of a finished command: hash, fee and the site's record entry."""
        hashes = re.findall(r"Signing transaction: ([0-9a-f]{64})", done.stderr)
        if not hashes:
            raise SystemExit(f"no transaction hash for: {step}\n{done.stderr[-2000:]}")
        for number, tx in enumerate(hashes):
            result = rpc("getTransaction", {"hash": tx, "xdrFormat": "json"})
            if result["status"] != "SUCCESS":
                raise SystemExit(f"{step}: {result['status']} {tx}")
            fee = int(result["resultJson"]["fee_charged"])
            label = step if number == len(hashes) - 1 else f"{step} (before it)"
            self.transactions.append({"step": label, "tx": tx, "fee_xlm": f"{fee / UNIT:.7f}"})
            kinds = []
            for group in result.get("events", {}).get("contractEventsJson", []):
                for event in group:
                    topics = event["body"]["v0"]["topics"]
                    if site and event["contract_id"] == site and topics[0] == {"symbol": "entry"}:
                        entry = plain(event["body"]["v0"]["data"])
                        entry["kind"] = plain(topics[1])
                        entry["lot"] = plain(topics[2])
                        self.entries.append(entry)
                        kinds.append(entry["kind"])
            print(f"  {label:<58} {tx}  {', '.join(kinds)}")

    def invoke(self, step, contract, source, function, *args, site=None):
        done = self.cli("contract", "invoke", "--id", contract, "--source", source, "--network", NETWORK,
                        "--send=yes", "--", function, *args)
        self.record(step, done, site if site else contract)
        return json.loads(done.stdout) if done.stdout.strip() else None

    def read(self, contract, function, *args):
        done = self.cli("contract", "invoke", "--id", contract, "--source", "deployer", "--network", NETWORK,
                        "--send=no", "--", function, *args)
        return json.loads(done.stdout)

    def refused(self, contract, source, function, *args):
        """The error number a call would end with. Simulated: nothing is sent."""
        done = self.cli("contract", "invoke", "--id", contract, "--source", source, "--network", NETWORK,
                        "--send=no", "--", function, *args, check=False)
        found = re.search(r"Error\(Contract, #(\d+)\)", done.stderr)
        if done.returncode == 0 or not found:
            raise SystemExit(f"should have been refused: {function} {args}\n{done.stderr[-1000:]}")
        return int(found.group(1))


def rpc(method, params):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
    request = urllib.request.Request(RPC, body, {"content-type": "application/json", "user-agent": "holdback"})
    for _ in range(30):
        with urllib.request.urlopen(request, timeout=30) as answer:
            result = json.load(answer)["result"]
        if result.get("status") != "NOT_FOUND":
            return result
        time.sleep(1)
    raise SystemExit(f"{method}: not found")


def plain(value):
    """An ScVal in the JSON form of the RPC as a plain Python value."""
    (kind, inner), = value.items()
    if kind == "map":
        return {plain(pair["key"]): plain(pair["val"]) for pair in inner}
    if kind == "vec":
        return [plain(item) for item in inner]
    if kind in ("u64", "i128", "u32"):
        return int(inner)
    return inner


def document(name):
    return hashlib.sha256(f"Holdback test document: {name}".encode()).hexdigest()


def wait_until(moment, why):
    left = moment - time.time()
    if left > 0:
        print(f"  ... {why}: waiting {left:.0f} s")
        time.sleep(left)


def usdc(amount):
    return str(amount * UNIT)


def main(folder):
    c = Chain(folder)
    print("People (test keys, made for this run)")
    for name in PEOPLE:
        c.person(name)
        print(f"  {name:<12} {c.address[name]}")
    who = c.address

    print("Test USDC: trust lines, and the client buys 1,000 on the testnet exchange for test XLM")
    for name in ["client", "main", "electrician", "installer"]:
        done = c.cli("tx", "new", "change-trust", "--source", name, "--line", USDC, "--network", NETWORK)
        c.record(f"{name} trusts USDC", done)
    token = c.cli("contract", "id", "asset", "--asset", USDC, "--network", NETWORK).stdout.strip()
    done = c.cli("tx", "new", "path-payment-strict-receive", "--source", "client", "--send-asset", "native",
                 "--send-max", usdc(3_000), "--destination", who["client"], "--dest-asset", USDC,
                 "--dest-amount", usdc(1_000), "--network", NETWORK)
    c.record("client buys 1,000 USDC", done)

    print("Deploy")
    wasm = {n: (ROOT / "target/contracts" / f"holdback_{n}.wasm") for n in ["site", "factory"]}
    hashes = {n: hashlib.sha256(p.read_bytes()).hexdigest() for n, p in wasm.items()}
    done = c.cli("contract", "upload", "--wasm", str(wasm["site"]), "--source", "deployer", "--network", NETWORK)
    if "Signing transaction" in done.stderr:
        c.record("upload the site code", done)
    done = c.cli("contract", "deploy", "--wasm", str(wasm["factory"]), "--source", "deployer", "--network",
                 NETWORK, "--", "--site_wasm", hashes["site"], "--tokens", json.dumps([token]))
    c.record("deploy the factory", done)
    factory = done.stdout.strip().strip('"')

    terms = {
        "title": "Riverside School", "client": who["client"], "token": token,
        "deed": document("agreement of the site"), "adjudicators": [who["judge1"], who["judge2"]],
        "periods": PERIODS, "min_own_bps": 2000, "vault": None,
    }
    salt = hashlib.sha256(who["client"].encode()).hexdigest()
    done = c.cli("contract", "invoke", "--id", factory, "--source", "client", "--network", NETWORK,
                 "--send=yes", "--", "open", "--salt", salt, "--terms", json.dumps(terms))
    site = json.loads(done.stdout)
    c.record("client opens the site", done, site)

    long_stop = int(time.time()) + 3600

    def lot_terms(label, payee):
        return json.dumps({
            "label": label, "payee": who[payee], "certifier": who["engineer"], "rate_bps": 500,
            "first_bps": 5000, "defects": DEFECTS, "long_stop": long_stop, "deed": document(label),
        })

    def pay(step, lot, source, number, amount):
        return c.invoke(step, site, source, "pay_invoice", "--lot", str(lot), "--number", str(number),
                        "--gross", usdc(amount), "--doc", document(step))

    print(f"Site {site}")
    c.invoke("client offers lot 1 to the main contractor", site, "client", "offer_lot",
             "--terms", lot_terms("main works", "main"))
    c.invoke("main contractor accepts", site, "main", "accept_lot", "--lot", "1", "--payout", who["main"])
    c.invoke("main contractor offers lot 2 to the electrician", site, "main", "offer_lot",
             "--parent", "1", "--terms", lot_terms("electrical works", "electrician"))
    c.invoke("electrician accepts", site, "electrician", "accept_lot", "--lot", "2", "--payout",
             who["electrician"])
    c.invoke("client approves lot 2, up to 40.00 from above", site, "client", "approve_lot", "--lot", "2",
             "--limit", usdc(40))
    c.invoke("electrician offers lot 3 to the cable installer", site, "electrician", "offer_lot",
             "--parent", "2", "--terms", lot_terms("cable trays", "installer"))
    c.invoke("cable installer accepts", site, "installer", "accept_lot", "--lot", "3", "--payout",
             who["installer"])
    c.invoke("client approves lot 3, up to 15.00 from above", site, "client", "approve_lot", "--lot", "3",
             "--limit", usdc(15))

    print("Money in")
    first = pay("invoice 1,000 from the client", 1, "client", 1, 1_000)
    second = pay("invoice 600 from the main contractor", 2, "main", 1, 600)
    third = pay("invoice 200 from the electrician", 3, "electrician", 1, 200)
    print(f"  in the account: {c.read(site, 'health')}")

    print("Refused (simulated, nothing sent)")
    refused = []
    for name, source, function, args in [
        ("an adjudicator takes out money that lots are owed", "judge1", "return_stray",
         ["--by", who["judge1"], "--to", who["judge1"], "--amount", usdc(1)]),
        ("main contractor pays invoice 1 again", "main", "pay_invoice",
         ["--lot", "2", "--number", "1", "--gross", usdc(600), "--doc", document("again")]),
        ("client claims more than is held", "client", "claim",
         ["--lot", "2", "--by", who["client"], "--amount", usdc(31), "--doc", document("claim")]),
        ("electrician claims against herself", "electrician", "claim",
         ["--lot", "2", "--by", who["electrician"], "--amount", usdc(1), "--doc", document("claim")]),
        ("release before anything is due", "deployer", "release", ["--lot", "2"]),
    ]:
        number = c.refused(site, source, function, *args)
        refused.append({"attempt": name, "contract_error": number})
        print(f"  {name:<58} error {number}")

    print("The main contractor sends 1.00 straight to the address by mistake, an adjudicator sends it back")
    done = c.cli("contract", "invoke", "--id", token, "--source", "main", "--network", NETWORK, "--send=yes",
                 "--", "transfer", "--from", who["main"], "--to", site, "--amount", usdc(1))
    c.record("1.00 sent straight to the address", done, site)
    stray = c.read(site, "health")
    if int(stray["in_account"]) - int(stray["owed"]) != int(usdc(1)):
        raise SystemExit(f"the stray money is not shown: {stray}")
    c.invoke("first adjudicator returns it", site, "judge1", "return_stray", "--by", who["judge1"], "--to",
             who["main"], "--amount", usdc(1))

    print("The main contractor claims the electrician's 20.00 and gets nowhere")
    case = c.invoke("main contractor claims 20 from the electrician", site, "main", "claim", "--lot", "2",
                    "--by", who["main"], "--amount", usdc(20), "--doc", document("claim of the main contractor"))
    c.invoke("electrician accepts nothing", site, "electrician", "answer", "--case", str(case),
             "--accept", "0", "--doc", document("her answer"))
    c.invoke("first adjudicator awards nothing", site, "judge1", "decide_claim", "--case", str(case),
             "--award", "0", "--doc", document("decision 1"))

    print("The main contractor is insolvent: his key is deleted and he never signs again")
    c.cli("keys", "rm", "main")

    print("Day 0: installer and electrician report completion. The engineer does not answer.")
    c.invoke("cable installer reports completion", site, "installer", "apply_completion", "--lot", "3",
             "--doc", document("report of the installer"))
    c.invoke("electrician reports completion", site, "electrician", "apply_completion", "--lot", "2",
             "--doc", document("report of completion"))
    silent_until = c.entries[-1]["at"] + PERIODS["certify"]
    wait_until(silent_until + 6, "the engineer's 28 days")
    c.invoke("anybody releases: the installer's certificate counts as given", site, "deployer", "release",
             "--lot", "3")
    c.invoke("anybody releases: the electrician's certificate counts as given", site, "deployer", "release",
             "--lot", "2")

    print("The client claims for a faulty socket")
    case = c.invoke("client claims 6", site, "client", "claim", "--lot", "2", "--by", who["client"],
                    "--amount", usdc(6), "--doc", document("faulty socket"))
    c.invoke("electrician accepts 4", site, "electrician", "answer", "--case", str(case), "--accept",
             usdc(4), "--doc", document("she accepts 4"))
    contested_at = c.entries[-1]["at"]
    wait_until(contested_at + PERIODS["decide"] + 4, "the first adjudicator stays silent")
    c.invoke("second adjudicator awards nothing more", site, "judge2", "decide_claim", "--case", str(case),
             "--award", "0", "--doc", document("decision 2"))
    wait_until(silent_until + DEFECTS + 6, "end of the defects period")
    for number, payee in [("2", "electrician"), ("3", "cable installer")]:
        if int(c.read(site, "lot", "--lot", number)["due"]) > 0:
            c.invoke(f"anybody releases the rest to the {payee}", site, "deployer", "release", "--lot", number)

    print("The main contractor's own 20.00: certified and paid to his address, without his signature")
    c.invoke("engineer certifies lot 1", site, "engineer", "certify", "--lot", "1", "--doc",
             document("certificate of the main works"))
    end_of_main = c.entries[-1]["at"] + DEFECTS
    for entry in reversed(c.entries):
        if entry["kind"] == "certified":
            end_of_main = entry["at"] + DEFECTS
            break
    wait_until(end_of_main + 6, "end of the defects period of lot 1")
    c.invoke("anybody releases the last money", site, "deployer", "release", "--lot", "1")

    health = c.read(site, "health")
    state = c.read(site, "site")
    lots = [c.read(site, "lot", "--lot", n) for n in ("1", "2", "3")]
    version = c.read(factory, "version")
    balances = {}
    for name in ["client", "main", "electrician", "installer"]:
        balances[name] = f"{int(c.read(token, 'balance', '--id', who[name])) / UNIT:.2f}"

    statement = {
        "about": f"Read from Stellar testnet on {datetime.date.today()} by contracts/scripts/play.py.",
        "network": "Test SDF Network ; September 2015",
        "site": site,
        "terms": terms,
        "entries": [
            {k: e[k] for k in ("seq", "at", "kind", "lot", "by", "amounts", "doc")} for e in c.entries
        ],
        "tip": state["tip"],
    }
    out = ROOT / "deployments"
    out.mkdir(exist_ok=True)
    (out / "testnet-statement.json").write_text(json.dumps(statement, indent=2) + "\n")
    checked = subprocess.run(
        [sys.executable, str(ROOT / "scripts/tip_reference.py"), str(out / "testnet-statement.json")],
        capture_output=True, text=True)

    expected = {"client": "4.00", "main": "400.00", "electrician": "396.00", "installer": "200.00"}
    summary = {
        "network": NETWORK,
        "version": version,
        "date": str(datetime.date.today()),
        "note": "Test money. One day of the story lasts one second. Refusals were simulated, not sent.",
        "token": {"code": USDC, "contract": token},
        "wasm_sha256": hashes,
        "factory": factory,
        "site": site,
        "people": who,
        "transactions": c.transactions,
        "refused": refused,
        "first_invoice": first,
        "second_invoice": second,
        "third_invoice": third,
        "end": {
            "in_account": health["in_account"],
            "owed": health["owed"],
            "lot_status": [lot["status"] for lot in lots],
            "balances_usdc": balances,
        },
        "record": {
            "entries": len(c.entries),
            "tip": state["tip"],
            "recomputed_by_tip_reference_py": checked.returncode == 0,
        },
    }
    (out / "testnet.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(f"End: in the account {health['in_account']}, balances {balances}, {len(c.entries)} entries, "
          f"record recomputed: {checked.returncode == 0}")
    if balances != expected or int(health["in_account"]) != 0 or checked.returncode != 0:
        raise SystemExit(f"the story did not end as it should: {balances} {health} {checked.stderr}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="holdback-keys-") as folder:
        main(folder)
