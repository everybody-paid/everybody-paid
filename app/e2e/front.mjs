// The first screen as a visitor meets it: waits for the sample, presses the payment, takes pictures.
//   node e2e/front.mjs [url] [picture folder]
import { mkdirSync } from 'node:fs';
import { open } from './browser.mjs';

const base = process.argv[2] ?? 'http://localhost:8787';
const out = process.argv[3] ?? new URL('./shots', import.meta.url).pathname;
mkdirSync(out, { recursive: true });

const page = await open({ port: 9334 });
await page.goto(base);
await page.until('Pay all three now', 400);
await page.shot(`${out}/front-1440.png`, 1440);
await page.shot(`${out}/front-390.png`, 390);
await page.scheme('dark');
await page.shot(`${out}/front-dark-1440.png`, 1440);
await page.shot(`${out}/front-dark-390.png`, 390);
await page.scheme('light');
const began = Date.now();
await page.click('Pay all three now');
await new Promise((done) => setTimeout(done, 1800));
await page.shot(`${out}/front-paying-1440.png`, 1440);
await page.until('Confirmed on the network', 120);
console.log(`pressed and shown after ${((Date.now() - began) / 1000).toFixed(1)} s`);
await new Promise((done) => setTimeout(done, 2600));
await page.shot(`${out}/front-paid-1440.png`, 1440);
await page.shot(`${out}/front-paid-390.png`, 390);
const proof = await page.run(`document.querySelector('.stage .proof a[href^="/proof/"]')?.getAttribute('href') ?? ''`);
if (proof) {
  await page.goto(base + proof);
  await page.until('Record hash', 90);
  await new Promise((done) => setTimeout(done, 2500));
  await page.shot(`${out}/proof-public-1440.png`, 1440);
  await page.shot(`${out}/proof-public-390.png`, 390);
  await page.goto(base);
  await page.until('Onchain payments', 60);
}
console.log(`sideways at 1440: ${await page.run('document.documentElement.scrollWidth - innerWidth')} px`);
console.log(page.errors.length ? `errors: ${page.errors.slice(0, 8).join(' | ')}` : 'no console errors');
await page.close();
