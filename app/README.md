# The app

For a site office and for a subcontractor on a phone. Stellar test network only. It needs the service
(`service/README.md`); no key lives in the browser except the passkey in the device.

```
cd app
npm ci
npm run build                       # dist/, which `holdback serve` delivers on http://localhost:8787
npm run dev                         # http://localhost:8788, /v1 passed to HOLDBACK_URL (default 8787)
```

Node 22.12 or later. The service's `HOLDBACK_ORIGIN` must be the address the app is opened at.

| Screen | |
|---|---|
| `/` signed out | the name, the line, the chain replaying the sample's newest chain payment (no payment, no amounts) |
| `/projects/{id}/apply/{lot}` | progress by trade, the applications below (include, or leave out with a reason), one signature |
| `/projects/{id}/applications/{lot}` | who gets what, one button for the payer, early payment, the money landing |
| `/money` | releases with their date, read from the contracts; applications that wait |
| `/proof/{site}/{seq}` | public: the figures and the record recomputed in the browser |

The application and payment screens appear only for a site whose contract has `apply_payment`. They also need
`GET /v1/projects/{id}/applications`, and money landing on open screens needs `GET /v1/live`.
Not built: phone notifications while the app is closed (Web Push).

| Folder | |
|---|---|
| `src/api` | one typed function for each route of `docs/INTERFACES.md`, the last answer kept for poor reception |
| `src/chain` | reading the contracts, the passkey signature, the company account, the record check |
| `src/pages`, `src/ui` | the pages; `ui/SignSheet.tsx` is the one way anything is signed, `ui/Chain.tsx` the chain of companies |
| `src/i18n` | English first; German and Spanish to choose, one file each; dates, sums and plurals by locale |
| `public` | web app manifest, icons, service worker (keeps the app itself, never an answer of the service) |

Offline: pages show what was last read and say from when. An action begun offline is saved on the device with its
files and signed later. A signature whose answer is lost is looked up on the network before it is offered again.

## Walkthrough in a real Chrome

```
HOLDBACK_DATA=/tmp/holdback-walk service/target/quick/holdback serve
MAIL=/tmp/holdback-walk/mail node app/e2e/walk.mjs
```

Four people in four browser contexts register, open a project and take one contract to a decided claim on the test
network. Mail is read from the service's folder. Passkeys come from Chrome's software authenticator, not from a
fingerprint sensor. Pictures at 1440, 820 and 390 pixels go to `e2e/shots/`.
