// Four companies that have never met take one contract from sign-up to a decided claim, against the running
// service and the real test network. Mail is read from the service's folder; no mail leaves the machine.
//   HOLDBACK_DATA=<dir> holdback serve   then   MAIL=<dir>/mail node e2e/walk.mjs [url] [picture folder]
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { open, sleep } from './browser.mjs';

const base = process.argv[2] ?? 'http://localhost:8787';
const out = process.argv[3] ?? new URL('./shots', import.meta.url).pathname;
const MAIL = process.env.MAIL ?? '../data/mail';
mkdirSync(out, { recursive: true });
const run = Date.now().toString(36);
const started = Date.now();
const log = (text) => console.log(`${String(Math.round((Date.now() - started) / 1000)).padStart(4)}s ${text}`);
const pages = [];

async function mailFor(address, pattern) {
  for (let i = 0; i < 120; i += 1) {
    const files = readdirSync(MAIL).map((f) => join(MAIL, f)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
    for (const file of files) {
      const text = readFileSync(file, 'utf8');
      const found = text.includes(address) && pattern.exec(text);
      if (found) return found[1];
    }
    await sleep(500);
  }
  throw new Error(`no mail for ${address}`);
}

const shot = async (page, name, widths = [1440, 390]) => {
  for (const width of widths) {
    await page.shot(`${out}/${name}-${width}.png`, width);
    const wide = await page.run('document.documentElement.scrollWidth - innerWidth');
    if (wide > 1) log(`! ${name} at ${width}: ${wide}px sideways`);
  }
};

/** A phone screen at three times the size, for the slides. */
const slide = async (page, name) => {
  await page.send('Emulation.setDeviceMetricsOverride', { width: 392, height: 696, deviceScaleFactor: 3, mobile: true });
  await sleep(1500);
  const { data } = await page.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${out}/real-${name}.png`, Buffer.from(data, 'base64'));
  await page.size(1440);
};

const browser = await open();
async function join_(person, key, link) {
  const page = key === 'client' ? browser : await browser.person();
  pages.push([key, page]);
  await page.authenticator();
  const email = `${key}-${run}@mail.tm`;
  await page.goto(link ?? `${base}/sign-in`);
  if (link) {
    await page.until('You are invited');
    await shot(page, `join-${key}`, [390]);
  }
  await page.fill('Work email', email);
  await page.click('Send me a code');
  await page.until('6-digit code');
  await page.fill('Code from the mail', await mailFor(email, /code: (\d{6})/));
  await page.click('Sign in');
  await page.until('Your name');
  await page.fill('Your name', person.name);
  await page.click('Continue');
  if (link) await page.click('Set up your company first');
  await page.until('Company name');
  await page.fill('Company name', person.company);
  await page.fill('Street', 'Harbour Road 4');
  await page.fill('Postcode', '34710');
  await page.fill('City', 'Bristol');
  await page.fill('Country', 'TR');
  await page.fill('Registration number', `HRB ${run}`);
  if (key === 'client') await shot(page, 'company-new');
  await page.click('Create passkey and company account');
  if (link) await page.click('Accept', 180);
  await page.until('Add a second passkey', 180);
  log(`${key} signed up: ${person.company}`);
  return { page, email };
}

const linkOnScreen = async (page, previous = '') => {
  for (let i = 0; i < 80; i += 1) {
    const link = await page.run(`[...document.querySelectorAll('.copylink code')].map((c) => c.textContent).at(-1) ?? ''`);
    if (link && link !== previous) return link;
    await sleep(250);
  }
  throw new Error(`no invitation link. ${await page.text()}`);
};

try {
  await browser.goto(base);
  await browser.until('Onchain payments');
  await shot(browser, '01-front', [1440, 820, 390]);
  await browser.scheme('dark');
  await shot(browser, '01-front-dark', [1440, 390]);
  await browser.scheme('light');
  await browser.click('Open the sample');
  await browser.until('In the account', 90);
  await sleep(2500);
  await shot(browser, '02-sample');

  const client = await join_({ name: 'Anna Reed', company: 'Riverside Homes' }, 'client');
  const c = client.page;
  await c.goto(`${base}/company`);
  await c.click('Get 1,000 test money', 120);
  await c.until('1,000 arrived', 120);
  await shot(c, '03-company');

  await c.goto(`${base}/projects/new`);
  await c.fill('Name of the project', 'Riverside School');
  await c.fill('Site address', 'Harbour Road 4, Bristol');
  await c.click('Continue');
  await c.until('Who decides disputes');
  const project = await c.run('location.pathname');
  await c.fill('Their email', `judge-${run}@mail.tm`);
  await c.click('Invite an adjudicator');
  const judgeLink = await linkOnScreen(c);
  const judge = await join_({ name: 'Priya Raman', company: 'Raman Arbitration' }, 'judge', judgeLink);

  await c.goto(base + project);
  await c.until('Periods');
  await shot(c, '04-setup');
  await c.click('Open the project account');
  await c.click('Sign with passkey');
  // The sheet closes itself when the page hears of the open account first.
  if (!(await c.until('Done|In the account', 180)).includes('In the account')) await c.click('Close');
  await c.until('Who holds what|In the account', 120);
  log('project account open on testnet');

  await c.click('Bring in a contractor');
  await c.fill('Work', 'Main works');
  await c.fill('Contractor', '+mail');
  await c.fill('Their email', `main-${run}@mail.tm`);
  await c.fill('Certifier', '+mail');
  const fields = await c.run(`document.querySelectorAll('input[type=email]').length`);
  if (fields > 1) await c.run(`(() => { const f = document.querySelectorAll('input[type=email]')[1]; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(f, 'engineer-${run}@mail.tm'); f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await c.click('Save and check');
  await c.until('Before anybody signs', 60);
  await shot(c, '05-offer');
  const links = await c.run(`[...document.querySelectorAll('.copylink code')].map((x) => x.textContent)`);
  const offer = await c.run(`location.pathname`);
  const main = await join_({ name: 'George Grant', company: 'Grant & Sons Builders' }, 'main', links[0]);
  const engineer = await join_({ name: 'Dana Levy', company: 'Levy Engineering' }, 'engineer', links[1]);

  await c.goto(base + project);
  await c.until('Offer not signed yet', 60);
  await c.run(`[...document.querySelectorAll('a.row')].find((a) => a.href.includes('/offer/'))?.click()`);
  await c.until('Save and check');
  await c.fill('Contractor', 'Grant');
  await c.fill('Certifier', 'Levy');
  await c.click('Save and check');
  await c.click('Sign the offer', 60);
  await c.run(`[...document.querySelectorAll('dialog button[type=submit]')].at(-1).click()`);
  await c.until('Done', 180);
  await c.click('Close');
  log(`offer signed (${offer})`);

  const m = main.page;
  const lot = `${base}${project}/lots/1`;
  const sign = async (page, button, confirm = 'Sign with passkey') => {
    await page.click(button, 120);
    await page.until(confirm);
  };
  const confirm = async (page, label = 'Sign with passkey') => {
    await page.click(label);
    await page.until('See the transaction|Done\\n', 180);
    await page.click('Close');
  };
  await m.goto(lot);
  await sign(m, 'Accept the contract');
  await shot(m, '06-accept', [390]);
  await confirm(m);
  log('contract accepted');

  await c.goto(lot);
  await c.click('Pay an invoice', 90);
  await c.fill('Invoice amount', '400');
  await shot(c, '07-pay', [1440, 390]);
  await confirm(c, 'Sign and pay');
  log('invoice 1 paid');

  // Two companies join below the builder, who has never met them.
  const submit = (page) => page.run(`[...document.querySelectorAll('dialog button[type=submit]')].at(-1).click()`);
  const subcontract = async (key, person, work, number) => {
    await m.goto(`${base}${project}/offer?parent=1`);
    await m.fill('Work', work);
    await m.fill('Contractor', '+mail');
    await m.fill('Their email', `${key}-${run}@mail.tm`);
    await m.click('Save and check');
    await m.until('Before anybody signs', 60);
    const joined = await join_(person, key, await linkOnScreen(m));
    // Back on the project, the draft now names the company that accepted.
    await m.goto(base + project);
    await m.until('Offer not signed yet', 60);
    await m.run(`[...document.querySelectorAll('a.row')].find((a) => a.href.includes('/offer/'))?.click()`);
    await m.until('Save and check');
    await sleep(4000);
    await m.click('Save and check');
    await m.click('Sign the offer', 90);
    await submit(m);
    await m.until('See the transaction|Done\\n', 180);
    await m.click('Close');
    const page = joined.page;
    await page.goto(`${base}${project}/lots/${number}`);
    await page.until('Something should be different', 90);
    if (key === 'painter') {
      await page.run(`document.querySelector('summary').click()`);
      await page.fill('What should be different?', 'Scaffolding is not ours.');
      await page.click('Send to the payer');
      await page.until('Nothing is accepted', 60);
      log('painter asked for a change, the builder was written to');
    }
    await sign(page, 'Accept the contract');
    await confirm(page);
    await c.goto(`${base}${project}/lots/${number}`);
    await sign(c, 'Approve');
    await c.fill('Highest amount', '40');
    await confirm(c);
    log(`${key} is on the site as contract ${number}`);
    return page;
  };
  const electrician = await subcontract('electrician', { name: 'John Pope', company: 'Bright Electric' }, 'Electrical', 2);
  const painter = await subcontract('painter', { name: 'Tom Walker', company: 'Walker Painting' }, 'Painting', 3);

  // The whole chain: each signs what it asks for, the client pays once.
  const apply = async (page, number, trade, done, below = []) => {
    await page.goto(`${base}${project}/apply/${number}`);
    await page.fill('Trade', trade);
    await page.fill('Contract sum', '1000');
    await page.fill('Done, %', done);
    // Those below have applied: their shares are on the screen before this one signs.
    for (const share of below) await page.until(share, 60);
    await shot(page, `07b-apply-${number}`, [390]);
    if (number === 3) await slide(page, 'apply');
    await page.click('Sign my application', 90);
    await page.until('No money moves yet[\\s\\S]*Cancel');
    await submit(page);
    await page.until('See the transaction|Done\\n|waits for', 180);
    log(`application of contract ${number} signed with a passkey`);
  };
  await apply(electrician, 2, 'Wiring', '6');
  await apply(painter, 3, 'Paint', '4');
  await apply(m, 1, 'Roof · السقف', '30', ['\\$60\\.00', '\\$40\\.00']);
  await c.goto(`${base}${project}/applications/1`);
  await c.until('to 3 companies', 120);
  await shot(c, '07c-to-pay', [1440, 390]);
  await slide(c, 'pay');
  await c.scheme('dark');
  await shot(c, '07c-to-pay-dark', [1440, 390]);
  await c.scheme('light');
  // The painter has the project open on his phone while the client pays.
  await painter.size(390, 844);
  await painter.goto(base + project);
  await painter.until('In the account', 90);
  await c.click('Pay $400.00 to 3 companies', 120);
  await c.until('One signature');
  await submit(c);
  await painter.until('You are paid', 180);
  await sleep(1500);
  const phone = await painter.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${out}/07f-painter-paid-390.png`, Buffer.from(phone.data, 'base64'));
  log('the painter\'s phone says he is paid');
  await c.until('one transaction,', 180);
  await sleep(2500);
  await shot(c, '07d-paid', [1440, 390]);
  log('three companies paid with one press, signed with a passkey');
  const proof = await c.run(`document.querySelector('.cascade .foot a[href^="/proof/"]')?.getAttribute('href') ?? ''`);
  if (proof) {
    await painter.goto(base + proof);
    await painter.until('Record hash', 90);
    await sleep(2500);
    await shot(painter, '07h-proof', [390, 1440]);
    await slide(painter, 'proof');
  } else log('! no proof link on the paid page');
  await painter.goto(`${base}/money`);
  await painter.until('Paid to you', 120);
  await shot(painter, '07g-painter-money', [390, 1440]);
  // As after a closed browser: the page says what was paid.
  await c.goto(`${base}${project}/applications/1`);
  await c.until('3 companies, one transaction', 180);
  await shot(c, '07e-receipt', [390]);

  await m.goto(base + project);
  await m.until('In the account');
  await sleep(2500);
  await shot(m, '08-chain', [1440, 820, 390]);
  await m.scheme('dark');
  await shot(m, '08-chain-dark', [1440, 390]);
  await m.scheme('light');

  await m.goto(lot);
  await sign(m, 'Report finished');
  await m.fill('Note', 'All rooms handed over. التسليم');
  await confirm(m);
  log('reported finished');

  const e = engineer.page;
  await e.goto(base);
  await e.until('Certify or reject', 120);
  await shot(e, '09-inbox', [1440, 390]);
  await e.goto(lot);
  await sign(e, 'Certify');
  await confirm(e);
  log('certified, first half released');

  await c.goto(lot);
  await sign(c, 'Claim for defects');
  await c.fill('Amount', '4');
  await c.fill('Note', 'A window does not close.');
  await confirm(c);
  log('claim made');
  await m.goto(lot);
  await sign(m, 'Answer the claim');
  await m.fill('Amount you accept', '1.5');
  await confirm(m);
  log('claim answered');
  const j = judge.page;
  await j.goto(lot);
  await sign(j, 'Decide the claim');
  await j.fill('Amount awarded', '1');
  await confirm(j);
  log('claim decided');

  await shot(c, '10-contract');
  await c.goto(base + project);
  await sleep(2500);
  await shot(c, '11-chain-after', [1440, 390]);
  await c.goto(`${base}${project}/record`);
  log((await c.until('Matches the account|Does not match|not available', 120)).match(/Matches the account|Does not match[^\n]*|Older entries[^\n]*/)[0]);
  await shot(c, '12-record');
  for (const [path, name] of [['/', '13-inbox'], ['/company', '14-company'], ['/me', '15-settings'], ['/status', '16-status'], ['/terms', '17-terms'], ['/check', '18-check']]) {
    await c.goto(base + path);
    await sleep(2500);
    await shot(c, name);
  }

  // Text at 200 percent, and German: nothing may run sideways.
  await c.run(`localStorage.setItem('holdback.language', 'de')`);
  await c.goto(base + project);
  await c.run(`document.documentElement.style.fontSize = '200%'`);
  await sleep(2000);
  await shot(c, '19-chain-de-200', [390]);
  await c.run(`localStorage.setItem('holdback.language', 'en')`);

  // Without a network the app still opens with what it last knew.
  await m.goto(base + project);
  await sleep(3000);
  await m.send('Network.enable');
  await m.send('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await m.goto(base + project);
  await m.until('In the account', 30);
  await shot(m, '20-offline', [390]);
  log('offline: chain shown from the device');
  writeFileSync(`${out}/run.json`, JSON.stringify({ run, project }, null, 2));
} catch (error) {
  log(`FAILED: ${error.message.slice(0, 120)}`);
  for (const [name, page] of pages) if (page.errors.length) log(`${name} console: ${[...new Set(page.errors)].slice(-6).join(' | ').slice(0, 900)}`);
  for (const [name, page] of pages) await page.shot(`${out}/failed-${name}.png`, 390).catch(() => undefined);
  process.exitCode = 1;
} finally {
  for (const [name, page] of pages) if (page.errors.length) log(`${name} console: ${[...new Set(page.errors)].slice(0, 6).join(' | ')}`);
  await browser.close();
}
