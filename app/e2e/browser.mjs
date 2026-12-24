// A small driver for a real Chrome over its debugging protocol. No dependency: Node 22 has WebSocket.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const CHROME = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export async function open({ width = 1440, height = 900, port = 9333 } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'holdback-chrome-'));
  const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, '--no-first-run', '--hide-scrollbars', '--lang=en-US', '--accept-lang=en-US', 'about:blank'], { stdio: 'ignore' });
  let target;
  for (let i = 0; i < 60 && !target; i += 1) {
    await sleep(250);
    target = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((list) => list.find((t) => t.type === 'page'), () => undefined);
  }
  const first = await attach(target.webSocketDebuggerUrl, { width, height });
  const browser = await fetch(`http://127.0.0.1:${port}/json/version`).then((r) => r.json());
  const root = await connect(browser.webSocketDebuggerUrl);
  return {
    ...first,
    /** Another person: a browser context of its own. */
    person: async () => {
      const { browserContextId } = await root.send('Target.createBrowserContext');
      const { targetId } = await root.send('Target.createTarget', { url: 'about:blank', browserContextId });
      return attach(`ws://127.0.0.1:${port}/devtools/page/${targetId}`, { width, height });
    },
    close: async () => {
      chrome.kill();
      await sleep(800);
      rmSync(profile, { recursive: true, force: true });
    },
  };
}

async function connect(url) {
  const socket = new WebSocket(url);
  await new Promise((done) => socket.addEventListener('open', done, { once: true }));
  let id = 0;
  const waiting = new Map();
  const errors = [];
  socket.addEventListener('message', ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) waiting.get(message.id)?.(message);
    if (message.method === 'Runtime.exceptionThrown') errors.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
    if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') errors.push(message.params.args.map((a) => a.value ?? a.description).join(' '));
  });
  const send = (method, params = {}) =>
    new Promise((done, fail) => {
      id += 1;
      waiting.set(id, (m) => (m.error ? fail(new Error(`${method}: ${m.error.message}`)) : done(m.result)));
      socket.send(JSON.stringify({ id, method, params }));
    });
  return { send, errors };
}

async function attach(url, { width, height }) {
  const { send, errors } = await connect(url);
  await send('Runtime.enable');
  await send('Page.enable');
  const scheme = (value) => send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value }] });
  await scheme('light');

  const run = async (expression) => {
    const out = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (out.exceptionDetails) throw new Error(out.exceptionDetails.exception?.description ?? 'evaluate failed');
    return out.result.value;
  };
  const size = (w, h = height) => send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: w < 600 });
  await size(width);

  const page = {
    errors,
    run,
    send,
    size,
    scheme,
    goto: async (url) => {
      await send('Page.navigate', { url });
      await sleep(800);
    },
    text: () => run('document.body.innerText'),
    /** Waits until the text shows; fails with what is on screen instead. */
    until: async (pattern, seconds = 90) => {
      for (let i = 0; i < seconds * 4; i += 1) {
        const text = await page.text();
        if (new RegExp(pattern, 'i').test(text)) return text;
        await sleep(250);
      }
      throw new Error(`never saw /${pattern}/. On screen:\n${(await page.text()).slice(0, 1500)}\nErrors: ${errors.join('\n')}`);
    },
    click: async (label, seconds = 90) => {
      const find = `[...document.querySelectorAll('button, a')].find((b) => !b.disabled && b.getAttribute('aria-disabled') !== 'true' && b.getAttribute('aria-busy') !== 'true' && (b.getAttribute('aria-label') ?? b.innerText).trim() === ${JSON.stringify(label)})`;
      for (let i = 0; i < seconds * 4; i += 1) {
        if (await run(`(() => { const b = ${find}; if (!b) return false; b.click(); return true; })()`)) return;
        await sleep(250);
      }
      throw new Error(`no button "${label}". On screen:\n${(await page.text()).slice(0, 1500)}\nErrors: ${errors.join('\n')}`);
    },
    /** The field behind a label, the way a person finds it. */
    fill: async (label, value, seconds = 60) => {
      const find = `(() => { const l = [...document.querySelectorAll('label')].find((x) => x.innerText.trim().split('\\n')[0].trim().startsWith(${JSON.stringify(label)})); if (!l) return false; const f = l.control ?? l.querySelector('input,select,textarea') ?? document.getElementById(l.htmlFor); if (!f) return false; let v = ${JSON.stringify(value)}; if (f.tagName === 'SELECT' && ![...f.options].some((o) => o.value === v)) { const o = [...f.options].find((o) => o.text.startsWith(v)); if (!o) return false; v = o.value; } const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(f), 'value').set; set.call(f, v); f.dispatchEvent(new Event(f.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true })); return true; })()`;
      for (let i = 0; i < seconds * 4; i += 1) {
        if (await run(find)) return;
        await sleep(250);
      }
      throw new Error(`no field "${label}". On screen:\n${(await page.text()).slice(0, 1500)}\nErrors: ${errors.join('\n')}`);
    },
    type: async (selector, value) => {
      await run(`document.querySelector(${JSON.stringify(selector)}).focus()`);
      await send('Input.insertText', { text: value });
    },
    shot: async (file, w = width) => {
      await size(w);
      await sleep(900);
      const full = await run('Math.ceil(document.documentElement.scrollHeight)');
      await size(w, Math.min(full, 6000));
      await sleep(300);
      const { data } = await send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(file, Buffer.from(data, 'base64'));
      await size(width);
    },
    /** A software authenticator inside Chrome. It stands in for a fingerprint sensor. */
    authenticator: async () => {
      await send('WebAuthn.enable');
      await send('WebAuthn.addVirtualAuthenticator', {
        options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
      });
    },
  };
  return page;
}
