/** The chain being paid, as a pure function of time: the same t always gives the same picture, so it plays on the
 *  front page and can be filmed frame by frame. Colours come from tokens.css. No figure is made up here: amounts are
 *  drawn only when `data` brings them from a real payment. */

export const LOOP = 6.4; // seconds for one payment and rest
export const POSTER = 4; // the frame to show when motion is off

const PRESS = 0.9;
const RUN = [1.1, 2.0]; // money leaves the client and every stream lands at RUN[1]
const KEEP = [2.6, 3.1];
const LEAVE = [5.8, LOOP];

export const DEFAULT_LABELS = {
  client: 'Client', pay: 'Pay once', paid: 'Paid', together: 'All in the same second',
  kept: 'Kept back', done: 'Everybody paid.', wallet: 'Wallet', picture: 'The client pays once and the builder, the electrician and the painter are all paid together',
};
export const DEFAULT_PARTIES = [
  { name: 'Builder', weight: 5 },
  { name: 'Electrician', weight: 3 },
  { name: 'Painter', weight: 2 },
];

const clamp = (x) => Math.min(1, Math.max(0, x));
const span = (t, [from, to]) => clamp((t - from) / (to - from));
/** cubic-bezier(.65, 0, .25, 1), solved for x. */
const ease = (x) => {
  if (x <= 0 || x >= 1) return x <= 0 ? 0 : 1;
  const at = (a, b, s) => 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s ** 3;
  let low = 0;
  let high = 1;
  for (let i = 0; i < 24; i += 1) {
    const mid = (low + high) / 2;
    if (at(0.65, 0.25, mid) < x) low = mid; else high = mid;
  }
  return at(0, 1, (low + high) / 2);
};
/** A damped spring from 0 to 1 (damping ratio 0.55, natural frequency 18 rad/s). */
const spring = (s) => (s <= 0 ? 0 : 1 - Math.exp(-9.9 * s) * (Math.cos(15 * s) + 0.66 * Math.sin(15 * s)));

const escape = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const cut = (s, most) => {
  const letters = Array.from(String(s));
  return letters.length > most ? `${letters.slice(0, most - 1).join('')}…` : s;
};
const words = (s, x, y, size, { fill = 'var(--ink)', weight = 600, anchor = 'middle', opacity = 1 } = {}) =>
  `<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" text-anchor="${anchor}" fill="${fill}" opacity="${opacity}" `
  + `style="font-family:var(--display);font-variant-numeric:tabular-nums;unicode-bidi:plaintext">${escape(s)}</text>`;
const box = (x, y, w, h, r, fill, stroke = 'none', extra = '') =>
  `<rect x="${x}" y="${y}" width="${w}" height="${Math.max(0, h)}" rx="${r}" fill="${fill}" stroke="${stroke}" stroke-width="3" ${extra}/>`;

const CENTRES = [110, 300, 490];
const BEAM = { y: 162, h: 30 };
const LINE = 372; // where every stream ends
const LANDED_AT = 4.6; // a payment just made rests here: landed and kept back

/** The pipes: from the client down to the beam, along it, and down to the line. */
function stream(centre, width, p) {
  const stem = clamp(p / 0.2);
  const along = clamp((p - 0.2) / 0.3);
  const down = clamp((p - 0.5) / 0.5);
  const reach = 300 + (centre - 300) * along;
  const left = Math.min(300, reach) - (along > 0 ? width / 2 : 0);
  const right = Math.max(300, reach) + (along > 0 ? width / 2 : 0);
  return [
    stem > 0 ? box(300 - width / 2, 128, width, (BEAM.y - 128 + BEAM.h) * stem, 0, 'var(--accent)') : '',
    along > 0 ? box(left, BEAM.y, right - left, BEAM.h, 6, 'var(--accent)') : '',
    down > 0 ? box(centre - width / 2, BEAM.y, width, (LINE - BEAM.y) * down, 6, 'var(--accent)') : '',
  ].join('');
}

/**
 * @param {number} t seconds; any value, it wraps around LOOP
 * @param {{labels?: object, parties?: {name: string, weight: number}[],
 *          data?: null | {total: string, amounts: string[], kept: string[], wallets?: (i: number, share: number) => string},
 *          done?: boolean}} options three parties; data from a real payment; `done` says it has just been paid
 * @returns {string} an SVG, 600 x 640
 */
export function chainFrame(t, { labels = {}, parties = DEFAULT_PARTIES, data = null, done = false } = {}) {
  const said = { ...DEFAULT_LABELS, ...labels };
  const now = ((t % LOOP) + LOOP) % LOOP;
  const gone = 1 - ease(span(now, LEAVE));
  const run = ease(span(now, RUN));
  const landed = now >= RUN[1] ? gone : 0;
  const pop = spring(now - RUN[1]);
  const kept = ease(span(now, KEEP)) * gone;
  const press = now > PRESS && now < RUN[0] ? Math.sin((Math.PI * (now - PRESS)) / (RUN[0] - PRESS)) : 0;
  const total = parties.reduce((sum, p) => sum + p.weight, 0);
  const widths = parties.map((p) => Math.round(26 + 90 * (p.weight / total)));

  const track = parties.map((_, i) => box(CENTRES[i] - widths[i] / 2, BEAM.y, widths[i], LINE - BEAM.y, 6, 'var(--line)')).join('')
    + box(CENTRES[0] - widths[0] / 2, BEAM.y, CENTRES[2] - CENTRES[0] + (widths[0] + widths[2]) / 2, BEAM.h, 6, 'var(--line)')
    + box(286, 128, 28, BEAM.y - 128, 0, 'var(--line)');
  const money = run > 0 ? `<g opacity="${gone}">${parties.map((_, i) => stream(CENTRES[i], widths[i], run)).join('')}</g>` : '';

  const s = 1 - 0.04 * press;
  const client = `<g transform="translate(${300 * (1 - s)} ${70 * (1 - s)}) scale(${s})">`
    + box(110, 14, 380, 116, 28, 'var(--ink)')
    + words(said.client, 300, 52, 24, { fill: 'var(--bg)', opacity: 0.7 })
    + words(data ? data.total : said.pay, 300, 104, data ? 48 : 44, { fill: 'var(--bg)', weight: 820 })
    + '</g>';

  const tall = data?.wallets ? 132 : 106;
  // The wallets count up as the money arrives.
  const counted = landed ? ease(span(now, [RUN[1], RUN[1] + 0.9])) : 0;

  const cards = parties.map((p, i) => {
    const x = CENTRES[i] - 88;
    const lift = landed ? (1 - pop) * -14 : 0;
    const ink = landed ? 'var(--accent-ink)' : 'var(--ink)';
    // Without a payment that happened, nothing says paid. Before it lands an amount is only faint.
    const figure = data ? data.amounts[i] : '';
    return `<g transform="translate(0 ${lift})">`
      + box(x, LINE, 176, tall, 20, landed ? 'var(--accent)' : 'var(--panel)', landed ? 'var(--accent-ink)' : 'var(--line)')
      + words(cut(p.name, 13), CENTRES[i], LINE + 40, 24, { fill: ink })
      + words(figure || '·', CENTRES[i], LINE + 82, data ? 30 : 34, { fill: ink, weight: 820, opacity: figure && landed ? 1 : 0.35 })
      + (data?.wallets ? words(`${said.wallet} ${data.wallets(i, counted)}`, CENTRES[i], LINE + 116, 18, { fill: ink, weight: 600 }) : '')
      + '</g>';
  }).join('');

  const same = data
    ? words(done ? said.done : said.together, 300, done ? 536 : 534, done ? 32 : 26, { weight: done ? 880 : 820, opacity: ease(span(now, [2.15, 2.5])) * gone })
    : '';
  const vault = box(22, 548, 556, 84, 22, 'var(--panel)', 'var(--line)')
    + parties.map((_, i) => {
      const x = CENTRES[i] - widths[i] / 2;
      const slot = box(x, 560, widths[i], 18, 6, 'var(--line)');
      if (kept <= 0) return slot;
      const y = LINE + tall + (560 - LINE - tall) * kept;
      return slot + box(x, y, widths[i], 18, 6, 'var(--ink)');
    }).join('')
    + words(data && kept === 1 ? `${said.kept}: ${data.kept.join(' + ')}` : said.kept, 300, 614, 22, { fill: 'var(--soft)' });

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 640" role="img" aria-label="${escape(said.picture)}">`
    + `${track}${money}${client}${cards}${same}${vault}</svg>`;
}

/**
 * Plays the chain inside `node`; returns a function that stops it.
 * `loop` repeats the last payment. `wait` is a press on its way: the money runs towards the companies and does not
 * arrive before the network has answered. `once` lands a payment just made and stays.
 */
export function play(node, { mode = 'loop', ...options }) {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (still) {
    node.innerHTML = chainFrame(mode === 'wait' ? PRESS : mode === 'once' ? LANDED_AT : POSTER, options);
    return () => {};
  }
  const began = performance.now();
  let frame = 0;
  let last = '';
  const at = (seconds) => {
    if (mode === 'wait') return PRESS + (RUN[1] - 0.15 - PRESS) * (1 - Math.exp(-seconds / 2.5));
    if (mode === 'once') return Math.min(RUN[1] - 0.15 + seconds, LANDED_AT);
    // The first thing seen is the money landed, not an empty chain; the next round starts from the press.
    return seconds + 3.5;
  };
  const step = (now) => {
    const t = at((now - began) / 1000);
    const svg = chainFrame(t, options);
    if (svg !== last) node.innerHTML = last = svg;
    if (mode !== 'once' || t < LANDED_AT) frame = requestAnimationFrame(step);
  };
  frame = requestAnimationFrame(step);
  return () => cancelAnimationFrame(frame);
}
