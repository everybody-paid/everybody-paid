# Third-party notices of the service

Cargo dependencies, taken unchanged from crates.io; no source of theirs is in this folder. Each package ships its
own licence text and copyright lines. Every package and version of the whole tree is in `Cargo.lock`.

| Source | Version | Licence |
|---|---|---|
| [anyhow](https://github.com/dtolnay/anyhow) | 1.0.105 | MIT OR Apache-2.0 |
| [axum](https://github.com/tokio-rs/axum) | 0.8.9 | MIT |
| [base64](https://github.com/marshallpierce/rust-base64) | 0.22.1 | MIT OR Apache-2.0 |
| [chacha20poly1305](https://github.com/RustCrypto/AEADs) | 0.10.1 | Apache-2.0 OR MIT |
| [hmac](https://github.com/RustCrypto/MACs) | 0.12.1 | MIT OR Apache-2.0 |
| [krilla](https://github.com/LaurenzV/krilla) | 0.8.2 | MIT OR Apache-2.0 |
| [p256](https://github.com/RustCrypto/elliptic-curves) | 0.13.2 | Apache-2.0 OR MIT |
| [rustybuzz](https://github.com/harfbuzz/rustybuzz) | 0.20.1 | MIT |
| [unicode-bidi](https://github.com/servo/unicode-bidi) | 0.3.18 | MIT OR Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) | 2.x | MIT |
| [ed25519-dalek](https://github.com/dalek-cryptography/curve25519-dalek) | 3.0.0 | BSD-3-Clause |
| [futures-util](https://github.com/rust-lang/futures-rs) | 0.3 | MIT OR Apache-2.0 |
| [getrandom](https://github.com/rust-random/getrandom) | 0.3.4 | MIT OR Apache-2.0 |
| [hex](https://github.com/KokaKiwi/rust-hex) | 0.4.3 | MIT OR Apache-2.0 |
| [reqwest](https://github.com/seanmonstar/reqwest) | 0.12.28 | MIT OR Apache-2.0 |
| [rusqlite](https://github.com/rusqlite/rusqlite) | 0.44.0 | MIT |
| [serde](https://github.com/serde-rs/serde) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | 1.0.157 | MIT OR Apache-2.0 |
| [sha2](https://github.com/RustCrypto/hashes) | 0.10.9 | MIT OR Apache-2.0 |
| [stellar-xdr](https://github.com/stellar/rs-stellar-xdr) | 30.0.0 | Apache-2.0 |
| [tokio](https://github.com/tokio-rs/tokio) | 1.55.0 | MIT |
| [tower-http](https://github.com/tower-rs/tower-http) | 0.6.11 | MIT |

The bundled SQLite (public domain) is compiled in through `libsqlite3-sys`.

Further down the tree some packages carry other permissive licences than MIT, Apache-2.0 or BSD:

- `webpki-roots` 1.0.12: CDLA-Permissive-2.0
- `rustls-webpki` 0.103.17: ISC
- `untrusted` 0.9.0: ISC
- `ring` 0.17.14: Apache-2.0 AND ISC
- `foldhash` 0.1.5: Zlib
- `icu_normalizer` 2.4.0: Unicode-3.0
- `unicode-ident` 1.0.27: (MIT OR Apache-2.0) AND Unicode-3.0
- the other `icu_*`, `zerovec`, `yoke`, `tinystr`, `litemap`, `writeable`, `potential_utf` and `zerofrom` packages: Unicode-3.0

## Fonts

`assets/fonts/`, built into the binary and embedded (subset) in the PDFs. SIL Open Font License 1.1, text in
`assets/fonts/OFL.txt`. Copyright the Noto Project Authors (https://github.com/notofonts).

- Noto Sans, Noto Sans Arabic, Noto Sans Hebrew (regular, bold), Noto Sans Devanagari (regular), from
  https://github.com/notofonts/notofonts.github.io, unchanged.
- Noto Sans SC (regular), from https://github.com/notofonts/noto-cjk (Sans/SubsetOTF/SC), unchanged.
