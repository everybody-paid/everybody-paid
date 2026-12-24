# Everybody Paid: running it

One container `everybodypaid-app-1` (arm64 or amd64), volumes `data` and `backup`, port 8787 on the loopback, limit
512 MB, restarts by itself. All commands from the repository root.
`C="docker compose -f deploy/compose.yaml --env-file deploy/settings.env"`

## Install

1. `cp deploy/settings.env.example deploy/settings.env; chmod 600 deploy/settings.env` and fill it in.
   **`SITE_HOST` is for good**: passkeys are bound to it.
2. Build on the server (several minutes of processor time; not while live products there are busy):
   `$C build`
3. `$C up -d`. A server with no proxy of its own: `$C --profile caddy up -d`. A server that has Caddy: add the block of
   `deploy/Caddyfile` with `SITE_HOST` and `UPSTREAM=127.0.0.1:8787`.
4. Look: `curl -s https://$SITE_HOST/v1/status` shows `"ok": true`; `$C logs app | head` shows `start`.
5. **Copy the three key files off the server once** (they are never in a backup):
   `for f in files.key sponsor.key vapid.key; do docker cp everybodypaid-app-1:/data/$f ./keys-$f; done; chmod 600 keys-*`

## Update and roll back

    TAG=$(git rev-parse --short HEAD) $C build && TAG=$(git rev-parse --short HEAD) $C up -d

Keep the previous image. Roll back with `TAG=<previous> $C up -d`. The database only gains tables, so an older
service reads a newer database; if one ever does not, restore the backup made before the update.

## Backup

Once a day the service copies database and files to `/backup`, restores the copy into a scratch folder, checks every
file against its hash, and keeps 14. `/v1/status` shows `backup.lastAt` and `restoreTestedAt`. By hand:
`$C exec app /app/holdback backup /backup`. Copy the volume to another machine nightly (`docker cp`).

## Restore

    $C stop app
    docker run --rm -v everybodypaid_data:/data alpine sh -c 'rm -rf /data/holdback.sqlite* /data/files'
    $C run --rm app restore /backup/holdback-<time>
    $C run --rm app check          # every record and sum against the chain
    $C up -d

The key files stay in `/data`; on a new machine put your copies there first, mode 600, owner 65532.

## The database is lost and there is no backup

Into an empty data volume: `$C run --rm app rebuild`. It comes back from the chain: which sites exist, and each
record, contract and sum, as far as the network still has the events (about 7 days; older holes are filled with
`holdback import statement.json` from anybody's copy, checked against the contract's hash first).
**Cannot come back:** names, e-mail addresses, companies and members, rights, sessions, project names and drafts,
invitations, files (photos, papers), reasons written into applications, mail and push subscriptions. People would sign
up again; their money and their rights on chain are untouched, their passkeys still sign.

## Rotate the fee key

The fee account only pays fees and holds test XLM; it has no right anywhere.
`$C stop app; docker run --rm -v everybodypaid_data:/data alpine mv /data/sponsor.key /data/sponsor.key.old; $C up -d`.
A new key and account are made and funded at start. The sample's test people follow from this key, so a new sample
site is opened by itself. `files.key` cannot be rotated without losing the files; `vapid.key` rotated means every
phone subscribes again.

## Alarms (mail to `HOLDBACK_ALARM_EMAIL`, each at most every six hours)

| Alarm | Means | Do |
|---|---|---|
| network | testnet has not answered for 10 minutes | check `HOLDBACK_RPC`, add a second server; nothing is lost, reading resumes |
| follower | the record is more than 1,000 ledgers behind | look at `$C logs app` for `follower`; restart; past 7 days use `import` |
| reset | the test network was wiped | sites and accounts are gone: deploy a factory, set `HOLDBACK_FACTORY`, clear `/data` |
| fees | the fee account is low or cannot be refilled | friendbot may be down; fund the address from the log by hand |
| backup | the daily copy or its trial restore failed | read the message; check disk space; run `backup` by hand |

A failed health check restarts nothing by itself: `docker ps` shows `unhealthy`, then `$C restart app`.

## Switches

`HOLDBACK_SAMPLE_PRESS=0` turns the press of the front page off (200 presses a day are its limit). Every setting:
`service/README.md`.
