# Running the seal registry

For whoever runs the registry. The rules are docs/seal-watchonly-braille.md, "Registry service spec"; the formats are
registry/README.md; the static site is nocash/README.md.

## What runs where

| Part | Where | State |
| --- | --- | --- |
| The checking page, the offline checker, the signed list, the checkpoint | nocash.org on Vercel (`nocash/`), under `/keepcryptdb` | Static. Checks download the whole signed list and look in it on the visitor's own device: nothing of a seal is sent |
| Registration, bucket proofs, the log | A server of the operator's own, with `registry/deploy/` | Not running. Registration stays closed until there is one |
| The signing key | A computer that is never online | Not made yet. Until then the apps pin no key and refuse every list |

Vercel receives visitors' addresses and keeps request logs that no setting turns off; the site says so. The spec's "no IP
logs" holds for the registry's own server, which is the only part that ever receives a seal code.

## The key

Made once, on a computer that has no network, then or later: a Raspberry Pi never joined to one, or a computer started from
Tails with networking off. Not a computer that will be online again: whoever copies the key signs lists that every user's
app trusts, and a list can hide a duplicate seed. Type these there:

```text
openssl genpkey -algorithm ed25519 -out registry-key.pem
openssl pkey -in registry-key.pem -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'; echo
```

1. Copy `registry-key.pem` to two USB sticks kept in two places. Never put either in a computer that goes online.
2. Check that each copy prints the same 64 characters.
3. Only those 64 characters leave that computer. They go in `core/src/seal/registry_key.rs`,
   `registry/web/config.release.json` and the operator's server (`REGISTRY_KEY`), in one change.

`openssl` 3 makes the key and signs; no KeepCrypt program makes a key. A lost key cannot be replaced by a statement signed
with it, so a lost key is a new app release; `kcr-signer rotate` is for a key still held.

## The daily list

1. On the server: `systemctl start keepcrypt-registry-export.service` writes `export/`, with `unsigned.kcr` and
   `unsigned.checkpoint`. Move the last day's `export/` away first: nothing is overwritten.
2. Carry `export/` to the offline computer, with the last signed pair. There:
   `kcr-signer sign --key registry-key.pem --origin nocash.org/log --in export --out signed --last-snapshot FILE.kcr
   --last-checkpoint FILE`, or `--first` for list 1. It recomputes everything from the entries and refuses a number or a
   day that does not go up, or a log that shrank.
3. Carry `signed/` back. On the server: put it at `/var/lib/keepcrypt-registry/signed/`, start
   `keepcrypt-registry-install.service`, which verifies it against the pinned key, then
   `systemctl reload keepcrypt-registry.service`.
4. For nocash.org: nocash/README.md, "Publishing a new signed snapshot". With registration closed the list has no entry and
   the log no tiles.

## Opening registration

Needed first: the key and a first signed list; a server with a host name of its own, set up with `registry/deploy/` (its
tests hold the proxy to no access log, no error log, no forwarded header); `register` set in `registry/web`'s
configuration and the same origin in `nocash/vercel.json`'s `connect-src` (the build fails until both agree); an answer to
that other origin's browser checks (CORS) on the server; and a command that writes the log's tiles to files for the site
(kcr-server serves them; none writes them yet). The log's origin stays `nocash.org/log`.

## If something goes wrong

- **The key may be known to someone else.** Stop publishing. Make a new key offline; sign the rotation statement with the
  old one (`kcr-signer rotate --key OLD.pem --new HEX --day YYYYMMDD --out FILE`) and release apps that pin the new one.
  Until users update, their apps still trust the old key: say so publicly.
- **A list is wrong.** Never sign a lower number or day. Sign a corrected list with the next number.
- **The server is lost.** Restore `/var/lib/keepcrypt-registry` from a backup no older than the last signed pair: the
  signer refuses a log that shrank.
- **nocash.org is down.** The offline checkers and the lists already downloaded go on working; a check that cannot be made
  says "Cannot check".

## Never

A seed, words, rolls, D or a passphrase, in any form. A seal code in a table, a log line or an error. An address, a user
agent, a cookie or an account on the registry's own server. The private key on a computer that goes online, in the
repository, in a message or in a build.
