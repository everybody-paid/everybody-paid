# For the app: name, sign, colours, type, front page

Product name everywhere: **Everybody Paid**. Line: **The client pays once. The builder, the electrician and the
painter all get their money in the same second.** "Holdback account" is only the name of the safety part.

## Take these files over

| From `look/` | To | Use |
|---|---|---|
| `sign/favicon.svg` | `app/public/icon.svg` | favicon and PWA icon |
| `sign/icon-192.png`, `icon-512.png`, `icon-180.png` | `app/public/` | manifest icons, `apple-touch-icon` (180) |
| `sign/icon-maskable-512.png` | `app/public/` | manifest icon with `"purpose": "maskable"` |
| `sign/sign.svg` | `ui/Icon` or inline | the sign alone, `currentColor` |
| `sign/lockup.svg`, `lockup-on-dark.svg` | top bar, mails, papers | sign and wordmark as outlines, no font needed |
| `tokens.css` | top of `app/src/app.css` | replaces the `:root` colours there |
| `fonts/Archivo-Variable.ttf`, `fonts/OFL.txt` | `app/public/fonts/` | headings and large sums only |
| `hero/chain.js` | `app/src/ui/` | the moving chain of the front page (see below) |
| `social/og.png` | `app/public/og.png` | `og:image`, 1200 x 630 |

`theme-color` and manifest `background_color`: `#f6f7f1` light, `#0b0c08` dark. Manifest name: `Everybody Paid`.

## Rules of the colour

- `--accent` (`#C6F432`) fills: primary button (with `--accent-ink`, 15:1), the money that moves, the sign.
- Words, links, icons and focus rings use `--accent-text` (light `#3D5200`, 8.1:1; dark `#C6F432`, 14.2:1).
- In light mode a `#C6F432` shape on a light ground needs an ink edge or an ink neighbour (bars: held in ink, paid in
  accent with a 1px ink stroke). Chain wires are ink, the drop that moves on them is accent with an ink stroke.
- No second hue. `--good` is `--accent-text`; `--bad` stays for errors only.
- Astryx: `--color-accent: var(--accent); --color-on-accent: var(--accent-ink);`. Wherever Astryx paints **text** with
  the accent, set that token to `--accent-text`.

## Type

Body and controls stay the system font. Archivo (SIL Open Font License 1.1, `fonts/OFL.txt`; add a line to
`THIRD_PARTY_NOTICES.md`) only for headings, the wordmark and large sums: weight 820, `font-stretch: 112%`, tracking
-0.022em. Tabular figures are in the font (`font-variant-numeric: tabular-nums`). Scripts it does not have fall back to
the system font.

## The front page

1. `<h1>` "Everybody Paid", the line under it as the only large words.
2. The moving chain: `chainFrame(t, options)` from `hero/chain.js` returns an SVG string. It is a pure function of `t`
   (seconds); `hero/index.html` shows how to drive it. Pass `data` **only** from the newest real payment of the sample
   project (amounts as ready-formatted strings, proof link beside it, "replay of a payment on the test network"). With
   `data: null` it shows the chain without a single figure.
3. Two buttons: "Start your site" (accent), "Open the sample". One line about the project bank account with its source.
4. Once, small: "test network".

### `chain.js` in React

```tsx
import { play } from './chain.js';           // chainFrame(t, options) for one frame
useEffect(() => play(node.current!, options), [options]);   // returns the stop function; respects reduced motion
```

`options`: `{ parties: [{name, weight}] x 3, labels, data }`. `labels` takes the translated words (`DEFAULT_LABELS` lists
the keys). `data` is `{ total, amounts: [3], kept: [3] }`, already formatted, or `null`. Long names are cut with an
ellipsis, markup in names is escaped. Add a `chain.d.ts` beside it if `tsc` asks.

## Order on the front page

On a phone: name and line, then the chain, then the two buttons, then the sentence about the bank account. On a wide
screen: words and buttons left, chain right. `hero/index.html` does exactly this (seen in Chrome at 390 and 1040 px,
dark mode, font loaded, no sideways scroll); copy its grid. Light mode was not looked at in a browser.
