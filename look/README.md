# The look of Everybody Paid

What a visitor sees first. Everything is made by code and renders again without a browser (needs `hb-view`,
`rsvg-convert`, ImageMagick's `montage`, Node; the video also `ffmpeg`). For the app: `FOR-THE-APP.md`.

| What | Files | Render again |
|---|---|---|
| Sign, wordmark, icons | `sign/` | `python3 look/tools/signs.py` |
| Three covers, 16:9, 1:1, 1200 x 630 | `covers/` | `python3 look/tools/covers.py` |
| The chosen cover with a real phone screen | `covers/product-*` | `python3 look/tools/covers.py screen.png` |
| Social pictures | `social/` | `python3 look/tools/social.py` |
| Front page, moving chain | `hero/` | serve `look/` over HTTP, open `hero/index.html`; `?t=3.6` is one frame |
| First ten seconds | `film/` | `node look/film/render.mjs` (storyboard), `node look/film/render.mjs video` |

Set `PYTHONDONTWRITEBYTECODE=1` to keep the folder free of caches.

## What was looked at (24 December 2026)

- 41 covers of winners of Devpost's World's Largest Hackathon and Gemini 3 hackathon, 4 ETHGlobal winners' banners,
  the video pictures and logos of the 5 winners of Stellar Hacks: Agents (DoraHacks).
- The DoraHacks list of builds itself: a card shows a **square logo** (64 px) on a dark ground, the name and two lines.
  No wide cover is shown there. The wide picture appears on the build's own page as the video's thumbnail.
- The preview pictures of Mercury, Linear, Stripe, Ramp, Wise, Brex, Deel, Monzo, Qonto, Pleo.

What stops the eye among them: one flat strong colour, one very large word, one simple shape (Wise, Pleo, Monzo, and
few winners). What disappears: dark grounds with glowing networks, screenshots of dashboards, small type.

## The choice

**`covers/poster`**: the two words as wide as the picture, black on the green-yellow of a site vest, the sign beside them.
Put between nine real covers at 320 x 180 it was the only large light-and-saturated area, the name stayed readable, and it
was still the first thing seen with the picture blurred. `same-second` (the chain) explains more but its words are a
third of the size; it is the second picture (`social/second.png`, for the page or a post). `three-phones` shows the
moment but reads as three white boxes at thumb size, and a notification on a real phone has not been tried.

The judgement was by eye; no viewer was asked.

The sign: one beam (paid once), three columns that end on the same line (everybody), and under each the slice that is
kept back (the holdback account). Among nine real logos of the last Stellar contest, at 64 px, it is the one seen first.

## Licences

Archivo by the Archivo Project Authors (Omnibus-Type), SIL Open Font License 1.1, `fonts/OFL.txt`, from
https://github.com/google/fonts/tree/main/ofl/archivo. It is not MIT, BSD or Apache: the lead confirms it, else the
system font stays and only the outlines in `sign/` and the pictures use it. No stock picture and no other code.

No picture of another entry is kept in the repository.
