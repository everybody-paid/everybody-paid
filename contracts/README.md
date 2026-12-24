# contracts

| Folder | What |
|---|---|
| `books` | The money of one lot: plain Rust, no dependencies |
| `rules` | Types, errors, limits, the check of a site's terms |
| `site` | The neutral account of one building site |
| `factory` | Opens sites: one fixed code, fixed tokens, no administrator |
| `scripts` | `build.sh`, `test.sh`, `verify-build.sh`, `play.py`, `chain_play.py` and `attacks.py` (testnet) |

`test-vault` is specified in `../docs/CONTRACT.md`, section 3, and not built.

How a new version comes about, and what versions 2 and 3 add: [`VERSIONS.md`](VERSIONS.md).

```sh
contracts/scripts/verify-build.sh   # builds from this source and compares the hashes with testnet
contracts/scripts/test.sh           # builds, then runs every test
```
