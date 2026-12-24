/** The first ten seconds as a pure function of t: filmFrame(t) is one 1920 x 1080 SVG. No amount is shown. */
import { chainFrame } from '../hero/chain.js';

export const LENGTH = 10;
const VEST = '#c6f432';
const INK = '#0d0f0a';
const PAPER = '#f6f7f1';
const DARK = { '--ink': '#f3f5ea', '--bg': '#0d0f0a', '--accent': VEST, '--accent-ink': INK, '--line': '#282b20', '--panel': '#141610', '--soft': '#a7ac97', '--display': 'Archivo' };

const clamp = (x) => Math.min(1, Math.max(0, x));
const out = (t, from, to) => 1 - (1 - clamp((t - from) / (to - from))) ** 3;
const spring = (s) => (s <= 0 ? 0 : 1 - Math.exp(-9.9 * s) * (Math.cos(15 * s) + 0.66 * Math.sin(15 * s)));
const words = (s, x, y, size, fill, { weight = 820, anchor = 'start', opacity = 1 } = {}) =>
  `<text x="${x}" y="${y}" font-family="Archivo" font-size="${size}" font-weight="${weight}" letter-spacing="${-0.02 * size}" fill="${fill}" text-anchor="${anchor}" opacity="${opacity}">${s}</text>`;
const line = (s, t, at, y, size, fill) => words(s, 110, y + (1 - out(t, at, at + 0.35)) * 40, size, fill, { opacity: out(t, at, at + 0.25) });

/** 0.0 - 1.6 s: the cover itself, so the first frame is the thumbnail. */
const promise = () => `<rect width="1920" height="1080" fill="${VEST}"/>${words('Everybody', 100, 480, 340, INK)}`
  + `${words('Paid.', 100, 790, 340, INK)}${words('One payment. The whole site.', 110, 990, 100, INK, { weight: 700 })}`;

/** 1.6 - 6.0 s: the press at 2.2 s, everybody lands at 3.3 s, the kept slices at 4.1 s. */
function chain(t) {
  const picture = chainFrame(t - 1.3)
    .replace(/var\((--[a-z-]+)\)/g, (_, name) => DARK[name])
    .replace('<svg ', '<svg x="900" y="20" width="975" height="1040" ');
  return `<rect width="1920" height="1080" fill="${INK}"/>${picture}`
    + line('The client', t, 1.9, 330, 130, PAPER) + line('pays once.', t, 2.0, 470, 130, PAPER)
    + line('Everybody, in the', t, 3.35, 700, 86, VEST) + line('same second.', t, 3.45, 800, 86, VEST);
}

/** 6.0 - 8.4 s: three notifications on the same frame (6.4 s). */
function phones(t) {
  const s = spring(t - 6.4);
  const cards = ['Builder', 'Electrician', 'Painter'].map((name, i) => {
    const x = 110 + i * 580;
    const y = 430;
    return t < 6.4 ? '' : `<g transform="translate(0 ${(1 - s) * 90})"><rect x="${x}" y="${y}" width="540" height="330" rx="56" fill="#ffffff"/>`
      + `${words(name, x + 50, y + 90, 52, '#5e6352', { weight: 640 })}${words('Paid', x + 46, y + 240, 150, INK)}`
      + `<circle cx="${x + 460}" cy="${y + 264}" r="34" fill="${VEST}"/><path d="M${x + 445} ${y + 265}l11 12 21 -23" fill="none" stroke="${INK}" stroke-width="9" stroke-linecap="round"/></g>`;
  }).join('');
  return `<rect width="1920" height="1080" fill="${INK}"/>${line('All three see it arrive.', t, 6.05, 270, 110, PAPER)}${cards}`;
}

/** 8.4 - 10 s: proof. */
const proof = (t) => `<rect width="1920" height="1080" fill="${VEST}"/>`
  + line('One transaction.', t, 8.45, 440, 180, INK) + line('Anyone can check it.', t, 8.6, 640, 140, INK)
  + words('Everybody Paid', 110, 980, 76, INK) + words('test network', 1810, 980, 52, INK, { weight: 600, anchor: 'end' });

export function filmFrame(t) {
  let scene = t < 1.6 ? promise() : t < 6 ? chain(t) : t < 8.4 ? phones(t) : proof(t);
  // The night rises over the cover from 1.6 to 1.95 s.
  if (t >= 1.6 && t < 1.95) {
    const y = 1080 * (1 - out(t, 1.6, 1.95));
    scene = `${promise()}<svg y="${y}" width="1920" height="1080" overflow="hidden">${chain(t)}</svg>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 0 1920 1080">${scene}</svg>`;
}
