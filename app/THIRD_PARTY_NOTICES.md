# Third-party notices of the app

Every part is used as published on npm, unchanged. The direct dependencies are MIT, Apache-2.0 or BSD. The full tree with exact versions is
in `package-lock.json`.

| Source | Version | Licence and copyright | Used for |
|---|---|---|---|
| [Astryx](https://github.com/meta/astryx) `@astryxdesign/core` | 0.7.33 | MIT, Meta Platforms, Inc. (`licenses/MIT-without-file.txt`) | Buttons, fields, dialog, colours |
| [StyleX](https://github.com/facebook/stylex) | 0.19.0 | MIT, Meta Platforms, Inc. (same file) | Needed by Astryx |
| [React](https://github.com/facebook/react), React DOM | 19.3.1 | MIT (`licenses/react.LICENSE`) | The pages |
| [smart-account-kit](https://github.com/stellar/smart-account-kit) | 0.11.1 | Apache-2.0 (`licenses/smart-account-kit.LICENSE`) | Passkey accounts and the signature digest |
| [SimpleWebAuthn](https://github.com/MasterKale/SimpleWebAuthn) browser | 13.3.0 | MIT (`licenses/MIT-without-file.txt`) | Needed by smart-account-kit |
| [@stellar/stellar-sdk](https://github.com/stellar/js-stellar-sdk) | 17.5.0 | Apache-2.0 (`licenses/stellar-sdk.LICENSE`) | Talking to the network |
| [intl-messageformat](https://github.com/formatjs/formatjs) | 11.x | BSD-3-Clause (`licenses/intl-messageformat.LICENSE`) | Needed by Astryx |
| [css-mediaquery](https://github.com/ericf/css-mediaquery), comes with StyleX | 0.1.2 | BSD, Copyright Yahoo! Inc. (`licenses/css-mediaquery.LICENSE`) | Needed by StyleX |
| [Vite](https://github.com/vitejs/vite), [TypeScript](https://github.com/microsoft/TypeScript) | 8, 5.9 | MIT, Apache-2.0 | Build only |

The icons (`src/ui/Icon.tsx`) are our own paths. No part of the app is older than 23 December 2026.
