# Everybody Paid: the parts

```
  phone or office browser (React, service worker)
   |  passkey signs every money move in the browser
   |  reads the contracts itself and recomputes the record (proof page)
   |                                  \
   | HTTPS  /v1, /v1/live              \  RPC, reads only
   v                                    v
  Caddy --> holdback (one Rust process, 512 MB)        Stellar testnet
             |  routes: sign-in, companies, rights,      +-----------------------------+
             |  projects, files, papers, proof   ----->  | factory --> site (per job)  |
             |  sponsor: checks a call, pays its fee     |  applications, pay chain,   |
             |  follower: events -> record, sums <-----  |  holdback account, record   |
             |  jobs: release due money, mail, push,     | passkey accounts (C...)     |
             |  alarms, daily backup with trial restore  | test USDC                   |
             |  sample: keeps one payment pressable      +-----------------------------+
             v
          /data    SQLite, encrypted files, key files
          /backup  14 daily copies (database and files, never keys)
```

- **The chain is the truth about money.** The service holds no right in any site: everything it does there anybody
  could do, and `holdback check` compares every stored record and sum with the contract.
- **The service is the truth about people**: names, e-mail addresses, companies, rights, files. On chain there are
  only labels, addresses, amounts, dates and hashes.
- **One press.** `pay_application(lot, digest)`: one transfer from the client, then from the site to every company,
  in one transaction. Signed by the client only; the companies' agreement is in the digest they signed earlier.
- **One process, one file database.** A second copy of the service on the same data is not supported.
