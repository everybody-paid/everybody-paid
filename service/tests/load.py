#!/usr/bin/env python3
"""Load and kill test of a running service, on a scratch database with synthetic records.

  python3 -I tests/load.py <path to the holdback binary> <empty scratch folder>

Seeds 200 companies, 60 projects and 3,000 record events (every name starts with "Synthetic"), starts the
service on them, measures response times and memory, then kills it with SIGKILL while it mails, takes an
upload and backs up, restarts it and checks that nothing is lost or done twice. Needs the test network,
because the service checks the factory at start.
"""
import hashlib, http.client, json, os, signal, sqlite3, statistics, subprocess, sys, time

BINARY, DIR = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
PORT, ORIGIN = 8899, "http://localhost:8899"
COMPANIES, PROJECTS, EVENTS = 200, 60, 3000
NOW = int(time.time())
ENV = dict(os.environ, HOLDBACK_DATA=DIR, HOLDBACK_LISTEN=f"127.0.0.1:{PORT}", HOLDBACK_ORIGIN=ORIGIN,
           HOLDBACK_BACKUP=DIR + "-backup", HOLDBACK_TRUST_PROXY="1")
DB = os.path.join(DIR, "holdback.sqlite")


def start():
    log = open(os.path.join(DIR, "service.log"), "a")
    process = subprocess.Popen([BINARY, "serve"], env=ENV, stdout=log, stderr=log, cwd=DIR)
    for _ in range(300):
        try:
            if call("GET", "/healthz")[0] == 200:
                return process
        except OSError:
            time.sleep(0.2)
    sys.exit("the service did not start; see service.log")


calls = 0


def call(method, path, token=None, body=None, headers=None):
    global calls
    calls += 1
    # A new client address every few hundred calls, so that the limit per address is not what is measured.
    head = {"Origin": ORIGIN, "X-Forwarded-For": f"10.{calls // 60000}.{calls // 250 % 250}.1", **(headers or {})}
    if token:
        head["Cookie"] = f"hb_session={token}"
    if isinstance(body, dict):
        body, head["Content-Type"] = json.dumps(body), "application/json"
    connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=60)
    head["Host"] = f"localhost:{PORT}"
    connection.request(method, path, body, head)
    answer = connection.getresponse()
    data = answer.read()
    connection.close()
    return answer.status, data


def account(n):
    return "CSYNTHETIC" + str(n).zfill(46)


def seed():
    db = sqlite3.connect(DB, timeout=30)
    for i in range(COMPANIES):
        user, company, token = f"u_{i}", f"co_{i:04}", f"token-{i}"
        db.execute("INSERT INTO users VALUES (?,?,?,?,NULL)", (user, f"s{i}@synthetic.invalid", f"Synthetic {i}", NOW))
        db.execute("INSERT INTO companies VALUES (?,?,?,?,?,?,?,'',?,1,?,NULL)",
                   (company, f"Synthetic İnşaat شركة {i}", "Street 1", "1000", "City", "DE", f"R{i}", account(i), NOW))
        db.execute("INSERT INTO members VALUES (?,?,'admin')", (company, user))
        db.execute("INSERT INTO sessions (id,user,token_hash,strength,created,seen,rotated,expires) VALUES "
                   "(?,?,?,'passkey',?,?,?,?)",
                   (f"s_{i}", user, hashlib.sha256(token.encode()).hexdigest(), NOW, NOW, NOW, NOW + 86400 * 30))
    lots_per = 10
    per_site = EVENTS // PROJECTS
    for p in range(PROJECTS):
        project, site, client = f"pj_{p:03}", account(10000 + p), p
        lots, entries = [], []
        for n in range(1, lots_per + 1):
            payee = (p + n) % COMPANIES
            lots.append({"id": n, "parent": None if n == 1 else 1, "depth": 0 if n == 1 else 1, "status": 1,
                         "approved": True, "payer": account(client if n == 1 else (p + 1) % COMPANIES),
                         "applied_at": "0", "completed_at": "0", "defects_end": "0", "held": "500000000",
                         "due": "0", "reserved": "0", "passed_down": "0",
                         "terms": {"payee": account(payee), "certifier": account((p + 100) % COMPANIES),
                                   "label": f"Synthetic lot {n}", "first_bps": 5000, "rate_bps": 500,
                                   "defects": "31536000", "long_stop": str(NOW + 86400 * 400)}})
            db.execute("INSERT INTO done VALUES (?,?)", (f"touch {site} {n}", NOW))
        snapshot = {"site": site, "client": account(client), "complete": True, "readAt": 4102444800,
                    "terms": {"title": f"Synthetic site {p}", "adjudicators": [account((p + 150) % COMPANIES)],
                              "periods": {k: "1209600" for k in ("certify", "answer", "decide", "object")}},
                    "state": {"seq": per_site, "tip": "0" * 64}, "lots": lots, "cases": [], "proposals": []}
        db.execute("INSERT INTO projects VALUES (?,?,?,'',?,?,2000,'',1,?)",
                   (project, f"co_{client:04}", f"Synthetic project {p}", site,
                    json.dumps({"certify": 14, "answer": 14, "decide": 14, "object": 14}), NOW))
        db.execute("INSERT INTO sites VALUES (?,?,1)", (site, json.dumps(snapshot)))
        roles = [(client, "client"), ((p + 100) % COMPANIES, "certifier"), ((p + 150) % COMPANIES, "adjudicator")]
        roles += [((p + n) % COMPANIES, "contractor") for n in range(1, lots_per + 1)]
        for company, role in roles:
            db.execute("INSERT OR IGNORE INTO project_parties VALUES (?,?,?,0)", (project, f"co_{company:04}", role))
        for seq in range(1, per_site + 1):
            lot = 1 + seq % lots_per
            entry = {"seq": seq, "at": NOW - 100, "kind": "invoice_paid", "lot": lot, "by": account(client),
                     "amounts": [1000, 950, 50, 0, 50, 1], "doc": "0" * 64}
            db.execute("INSERT INTO entries VALUES (?,?,?,?)", (site, seq, json.dumps(entry), "0" * 64))
            data = {"site": site, "by": account(client), "amounts": ["10000000"], "seq": seq, "at": NOW - 100}
            db.execute("INSERT INTO events (key,kind,project,lot,data,at) VALUES (?,?,NULL,?,?,?)",
                       (f"entry:{site}:{seq}", "invoice_paid", lot, json.dumps(data), NOW - 100))
    db.commit()
    db.close()


def one(sql):
    db = sqlite3.connect(DB, timeout=30)
    value = db.execute(sql).fetchone()[0]
    db.close()
    return value


def rss(process):
    return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(process.pid)])) / 1024


def measure(name, path_of, times=200):
    took = []
    for i in range(times):
        token, path = path_of(i)
        began = time.perf_counter()
        status, body = call("GET", path, token)
        took.append((time.perf_counter() - began) * 1000)
        if status != 200:
            sys.exit(f"{path}: {status} {body[:200]}")
    took.sort()
    print(f"{name}: median {statistics.median(took):.1f} ms, p95 {took[int(times * .95)]:.1f} ms, max {took[-1]:.1f} ms")


def kill(process):
    process.send_signal(signal.SIGKILL)
    process.wait()


def main():
    os.makedirs(DIR, exist_ok=True)
    kill(start())  # creates the schema
    seed()
    process = start()
    print(f"memory at start: {rss(process):.0f} MB")
    # Kill while the events are being turned into mail.
    for _ in range(600):
        if one("SELECT COUNT(*) FROM events_sent") > 50:
            break
        time.sleep(0.005)
    print(f"killed while mailing: {one('SELECT COUNT(*) FROM events WHERE handled=0')} events still waiting")
    kill(process)
    process = start()
    began = time.time()
    while one("SELECT COUNT(*) FROM events WHERE handled=0") or one(
            "SELECT COUNT(*) FROM outbox WHERE state!='sent'"):
        if time.time() - began > 900:
            sys.exit("events or mails did not finish")
        time.sleep(2)
    sent, files = one("SELECT COUNT(*) FROM events_sent"), len(os.listdir(DIR + "/mail"))
    rows = one("SELECT COUNT(*) FROM outbox")
    print(f"after restart: {EVENTS} events handled, {sent} mails due, {rows} queued, {files} mail files "
          f"(equal means none lost, none twice), {time.time() - began:.0f} s")
    assert sent == rows == files

    token = lambda i: f"token-{i % PROJECTS}"
    measure("GET /v1/me", lambda i: (token(i), "/v1/me"))
    measure("GET /v1/inbox", lambda i: (token(i), "/v1/inbox"))
    measure("GET /v1/projects/{id}", lambda i: (token(i), f"/v1/projects/pj_{i % PROJECTS:03}"))
    measure("GET /v1/projects", lambda i: (token(i), "/v1/projects"), 50)
    measure("statement.pdf", lambda i: (token(i), f"/v1/projects/pj_{i % PROJECTS:03}/statement.pdf"), 30)
    print(f"memory after reading: {rss(process):.0f} MB")

    # Kill in the middle of an upload.
    body = b"%PDF-1.7\n" + os.urandom(9 * 1024 * 1024)
    connection = http.client.HTTPConnection("127.0.0.1", PORT)
    connection.putrequest("POST", "/v1/files?projectId=pj_000", skip_host=True)
    for key, value in (("Host", f"localhost:{PORT}"), ("Origin", ORIGIN), ("Cookie", "hb_session=token-0"),
                       ("Content-Length", str(len(body)))):
        connection.putheader(key, value)
    connection.endheaders()
    connection.send(body[: len(body) // 2])
    kill(process)
    process = start()
    assert one("SELECT COUNT(*) FROM files") == 0
    status, answer = call("POST", "/v1/files?projectId=pj_000", "token-0", body, {"X-File-Name": "plan.pdf"})
    assert status == 200, answer
    stored = json.loads(answer)
    status, back = call("GET", f"/v1/files/{stored['id']}", "token-0")
    assert status == 200 and back == body
    print("killed during an upload: no row left; the second upload reads back byte for byte")

    # A stranger reads nothing.
    status, _ = call("GET", f"/v1/files/{stored['id']}", "token-199")
    assert status == 404
    status, _ = call("GET", "/v1/projects/pj_000", "token-199")
    assert status == 404

    # Kill during a backup, then run it to the end and restore into an empty folder.
    kill(process)
    backup = subprocess.Popen([BINARY, "backup", DIR + "-backup"], env=ENV, stdout=subprocess.DEVNULL)
    time.sleep(0.05)
    kill(backup)
    time.sleep(1.1)  # copies are named by the second
    print(subprocess.check_output([BINARY, "backup", DIR + "-backup"], env=ENV, text=True).strip())
    copy = sorted(n for n in os.listdir(DIR + "-backup") if n.startswith("holdback-"))[-1]
    target = DIR + "-restored"
    environment = dict(ENV, HOLDBACK_DATA=target, HOLDBACK_KEY_FILE=DIR + "/files.key")
    print(subprocess.check_output([BINARY, "restore", f"{DIR}-backup/{copy}"], env=environment, text=True).strip())
    print(f"database: {os.path.getsize(DB) / 1e6:.1f} MB")


main()
