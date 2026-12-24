// The service run as on the server (release build, a folder of its own) for half an hour against Stellar
// testnet, with the service killed, the network cut and the database destroyed in between.
//   node scripts/soak.mjs <holdback binary> <built app> <empty folder> [minutes]
// Test keys and test money only. Prints one line for every step and a summary at the end.
import { execFile, spawn } from 'node:child_process';
import { appendFileSync, cpSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import http from 'node:http';
import { join, resolve } from 'node:path';

const [binary, app, folder, minutesText] = process.argv.slice(2);
const minutes = Number(minutesText ?? 32);
const root = resolve(folder);
const data = join(root, 'data');
const backup = join(root, 'backup');
const base = 'http://localhost:8787';
for (const dir of [data, backup]) mkdirSync(dir, { recursive: true });
cpSync(app, join(root, 'web'), { recursive: true });
cpSync(binary, join(root, 'holdback'));

const began = Date.now();
const at = () => `${String(Math.floor((Date.now() - began) / 1000)).padStart(5)}s`;
const say = (text) => console.log(`${at()} ${text}`);
const sleep = (s) => new Promise((done) => setTimeout(done, s * 1000));
const until = (minute) => sleep(Math.max(0, (minute / 32) * minutes * 60 - (Date.now() - began) / 1000));

// The network between the service and testnet: closing it is the outage.
let proxy;
const open = () => new Promise((done) => {
  proxy = http.createServer((ask, answer) => {
    const parts = [];
    ask.on('data', (p) => parts.push(p));
    ask.on('end', () => fetch('https://soroban-testnet.stellar.org', { method: 'POST', headers: { 'content-type': 'application/json' }, body: Buffer.concat(parts), signal: AbortSignal.timeout(30_000) })
      .then(async (r) => answer.writeHead(r.status, { 'content-type': 'application/json' }).end(Buffer.from(await r.arrayBuffer())))
      .catch(() => answer.writeHead(502).end()));
  }).listen(9000, '127.0.0.1', done);
});
const cut = () => new Promise((done) => { proxy.close(done); proxy.closeAllConnections(); });

const env = {
  ...process.env,
  HOLDBACK_DATA: data, HOLDBACK_BACKUP: backup, HOLDBACK_APP: join(root, 'web'), HOLDBACK_LISTEN: '127.0.0.1:8787',
  HOLDBACK_ORIGIN: base, HOLDBACK_RPC: 'http://127.0.0.1:9000', HOLDBACK_ALARM_EMAIL: 'ops@soak.invalid',
};
const logFile = join(root, 'service.log');
const errors = [];
let service;
let starts = 0;
async function start() {
  starts += 1;
  service = spawn(join(root, 'holdback'), ['serve'], { env, cwd: root });
  const keep = (chunk) => {
    appendFileSync(logFile, chunk);
    for (const line of String(chunk).split('\n')) if (/"problem"|panic/.test(line)) {
      errors.push(`${at()} ${line.slice(0, 220)}`);
      if (errors.length <= 40) say(`log: ${line.slice(0, 220)}`);
    }
  };
  service.stdout.on('data', keep);
  service.stderr.on('data', keep);
  const asked = Date.now();
  for (let i = 0; i < 240; i += 1) {
    if (await fetch(`${base}/healthz`).then((r) => r.ok, () => false)) return say(`service up, start ${starts}, after ${((Date.now() - asked) / 1000).toFixed(1)} s`);
    await sleep(0.5);
  }
  throw new Error('the service did not come up; see service.log');
}
const kill = () => new Promise((done) => { service.once('exit', done); service.kill('SIGKILL'); });
const command = (args, more = {}) => new Promise((done) => execFile(join(root, 'holdback'), args, { env: { ...env, ...more }, cwd: root, maxBuffer: 1 << 24 },
  (error, out, bad) => done({ code: error ? error.code ?? 1 : 0, out: `${out}${bad}`.trim() })));

// Three companies sign up as a person would: a code by mail (files here), a company, a project, two invitations.
const call = async (cookie, method, path, body, headers = {}) => {
  const raw = body instanceof Uint8Array;
  const r = await fetch(base + path, { method, headers: { origin: base, ...(cookie && { cookie }), ...(!raw && body && { 'content-type': 'application/json' }), ...headers }, body: raw ? body : body && JSON.stringify(body) });
  const text = await r.text();
  if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${text.slice(0, 200)}`);
  return { json: text.startsWith('{') || text.startsWith('[') ? JSON.parse(text) : {}, cookie: r.headers.getSetCookie().map((c) => c.split(';')[0]).join('; ') };
};
async function codeFor(email) {
  const mail = join(data, 'mail');
  for (let i = 0; i < 240; i += 1) {
    for (const file of readdirSync(mail, { withFileTypes: true }).filter((f) => f.isFile())) {
      const text = readFileSync(join(mail, file.name), 'utf8');
      const found = text.includes(email) && /code: (\d{6})/.exec(text);
      if (found) return found[1];
    }
    await sleep(0.5);
  }
  throw new Error(`no mail for ${email}`);
}
async function companies() {
  const people = [];
  for (const [name, email] of [['Riverside Estates', 'client@soak.invalid'], ['Arda Yapı İnşaat', 'builder@soak.invalid'], ['مؤسسة النور للكهرباء', 'electric@soak.invalid']]) {
    await call('', 'POST', '/v1/auth/code', { email });
    const { cookie } = await call('', 'POST', '/v1/auth/verify', { email, code: await codeFor(email) });
    const company = (await call(cookie, 'POST', '/v1/companies', { name, street: '1 Test Street', postcode: '00000', city: 'Testville', country: 'GB', registrationNumber: 'TEST-1' })).json.id;
    people.push({ cookie, company, email });
  }
  const [client, builder] = people;
  const project = (await call(client.cookie, 'POST', '/v1/projects', { companyId: client.company, name: 'Soak test school' })).json.id;
  await call(client.cookie, 'POST', `/v1/projects/${project}/invitations`, { email: builder.email, role: 'contractor' });
  const paper = new TextEncoder().encode(`%PDF-1.4\n% soak test paper\n${'x'.repeat(5000)}\n%%EOF\n`);
  await call(client.cookie, 'POST', `/v1/files?projectId=${project}`, paper, { 'content-type': 'application/pdf', 'x-file-name': 'agreement.pdf' });
  say('three companies registered, one project, one invitation, one file');
}

const samples = [];
let presses = 0;
let refused = 0;
let watching = true;
async function watch() {
  for (let i = 0; watching; i += 1) {
    const rss = (() => { try { return Number(/VmRSS:\s+(\d+)/.exec(readFileSync(`/proc/${service.pid}/status`, 'utf8'))?.[1]) / 1024; } catch { return NaN; } })();
    const metrics = await fetch(`${base}/metrics`, { signal: AbortSignal.timeout(5000) }).then((r) => r.text(), () => '');
    const lag = Number(/holdback_follower_lag_ledgers (\d+)/.exec(metrics)?.[1] ?? NaN);
    samples.push({ rss, lag });
    if (i % 4 === 0) {
      const state = await fetch(`${base}/v1/sample`, { signal: AbortSignal.timeout(5000) }).then((r) => r.json(), () => null);
      say(`rss ${rss.toFixed(0)} MB, lag ${lag} ledgers, sample ${state?.ready ? 'ready' : 'not ready'}`);
      if (state?.ready) {
        const paid = await call('', 'POST', '/v1/sample/pay', {}).then((r) => r.json, (e) => { refused += 1; say(`press refused: ${e.message.slice(0, 120)}`); });
        if (paid) { presses += 1; say(`pressed: three companies paid in ${(paid.milliseconds / 1000).toFixed(1)} s, tx ${paid.tx}`); }
      }
    }
    await sleep(15);
  }
}

await open();
await start();
const watched = watch();
await until(1);
await companies();
await until(3);
say('playing a three-company project with periods of seconds (holdback demo)');
const demo = command(['demo', '--exit']).then((r) => say(`demo ended with ${r.code}: ${r.out.split('\n').slice(-6).join(' | ')}`));
await until(9);
say('KILL the service');
await kill();
await sleep(45);
await start();
await until(14);
say('CUT the network for three minutes');
await cut();
await until(17);
await open();
say('network back');
await demo;
await until(21);
const copy = await command(['backup', backup]);
say(`backup: ${copy.out}`);
const before = await command(['check']);
say(`check before the loss: ${before.out}`);
say('DESTROY the database and the files, service killed');
await kill();
const lost = readdirSync(data).filter((n) => n.startsWith('holdback.sqlite') || n === 'files');
for (const name of lost) rmSync(join(data, name), { recursive: true, force: true });
const newest = readdirSync(backup).filter((n) => n.startsWith('holdback-')).sort().at(-1);
const restored = await command(['restore', join(backup, newest)]);
say(`restore (${lost.join(', ')} were gone): ${restored.out}`);
const after = await command(['check']);
say(`check after the restore, exit ${after.code}: ${after.out}`);
await start();
await until(30);
watching = false;
await watched;
await kill();
say('REBUILD the whole database from the chain alone, into an empty folder');
const rebuilt = await command(['rebuild'], { HOLDBACK_DATA: join(root, 'rebuilt') });
say(`rebuild, exit ${rebuilt.code}: ${rebuilt.out}`);
await cut();

const known = samples.filter((s) => Number.isFinite(s.rss));
const lags = samples.map((s) => s.lag).filter(Number.isFinite);
console.log(`\nSUMMARY: ${((Date.now() - began) / 60000).toFixed(1)} minutes, ${starts} starts, ${presses} presses paid, ${refused} refused`);
console.log(`memory MB: first ${known[0]?.rss.toFixed(0)}, last ${known.at(-1)?.rss.toFixed(0)}, most ${Math.max(...known.map((s) => s.rss)).toFixed(0)}`);
console.log(`lag in ledgers: median ${lags.sort((a, b) => a - b)[lags.length >> 1]}, most ${lags.at(-1)}`);
console.log(`lines in the log that name an error: ${errors.length}`);
console.log(errors.filter((e, i) => i < 25).join('\n'));
