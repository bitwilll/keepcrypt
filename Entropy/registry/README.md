# The seal registry (M9)

The one KeepCrypt component that touches a network (docs/seal-watchonly-braille.md, "Registry service spec"). It never
handles seed words. This file fixes what that spec leaves open; where the two differ, the spec wins.

| Directory | What |
| --- | --- |
| `registry/core` | No network, no clock, no files: codes, tags, buckets, snapshots, proofs, the log, the proof of work |
| `registry/server` | axum and SQLite: the API, the static pages, the daily export and install |
| `registry/signer` | Runs on an offline computer: checks an unsigned export and signs it. The only code that holds the signing key |
| `registry/web` | The checking page and the offline checker app: TypeScript, no third-party script, no build dependency but Node |

`registry/` is a Cargo workspace of its own, with its own `Cargo.lock` and `deny.toml`, so no network crate is in the
device workspace's lockfile. Test vectors come from `Entropy/vectors/` (`kcr.json`, `seal.json`). The test registry key
signs only in tests and the test registry.

## Formats

All integers are big-endian. `T` is the 32-byte seal tag. A day is the UTC date as the decimal number YYYYMMDD (u32).

- **Registration:** `POST /v1/register`, `Content-Type: application/json`, body at most 256 bytes:
  `{"code":"<26 Crockford characters, uppercase, no dashes>","day":<u32>,"nonce":"<16 lowercase hex>"}`. A code that is
  not exactly its canonical form is refused (400). Answer: `{"count":<u16>}`. The server computes T, forgets the code, and
  keeps T (32 bytes), the count and the first-seen day. The count stops at 65,535.
- **Proof of work:** `SHA-256("KCE/v1/register-pow" || day || code's 26 ASCII bytes || nonce's 8 bytes)` has at least 20
  leading zero bits; `day` is the server's today or yesterday (403 otherwise). A digest is accepted once: a repeat (a
  network retry) answers the present count and adds nothing. Only its first 16 bytes are kept, for two days. The page starts
  its nonce from the clock's milliseconds times 2^22 and keeps it for a retry, so a second person registering the same
  seal on the same day, the collision report that matters, has another digest and is counted.
- **Rate:** one global cap on registrations a minute (429), never per address.
- **Proof:** `GET /v1/proof/{5 lowercase hex}`: `application/octet-stream`: u32 length L, the L bytes of KCP1, then zeros to
  the fixed size F. F is one value for every bucket of a snapshot: the largest bucket's 4 + 771 + 18k rounded up to a
  multiple of 1,024. `Cache-Control: public, max-age=3600`.
- **Snapshot:** `GET /v1/snapshot/latest`: the whole `.kcr`, `Content-Disposition` naming
  `keepcrypt-registry-YYYY-MM-DD.kcr`. No snapshot installed yet: 503 for it and for proofs.
- **Log:** append-only, RFC 6962 hashing (leaf `SHA-256(0x00 || T || day)`, node `SHA-256(0x01 || l || r)`), served as C2SP
  tlog-tiles: `GET /log/checkpoint`, `/log/tile/<L>/<N>[.p/<W>]`, `/log/tile/entries/<N>[.p/<W>]` (each entry a u16 length
  and its 36 bytes). One entry a counted registration, so every count is recomputable from the log.
- **Checkpoint:** C2SP signed note: origin `<registry host>/log`, the tree size, the root in base64, an empty line, and one
  Ed25519 signature line by the registry key. Signed once a day with the snapshot, offline.
- **Daily export:** `kcr-server export OUT` writes `unsigned.kcr` (the 58 header bytes and the body, no signature) and
  `unsigned.checkpoint`. `kcr-signer sign` recomputes the order, the count, the bucket root and the header from the body,
  refuses a snapshot number or day not above the last one signed, and writes `keepcrypt-registry-YYYY-MM-DD.kcr` and
  `checkpoint`. `kcr-server install DIR` verifies both against the pinned key before serving them.
- **Key:** an Ed25519 key in PKCS#8 PEM, made by the operator on the offline computer
  (`openssl genpkey -algorithm ed25519`). Nothing here makes a key or draws randomness. Release builds of the apps pin
  no key until the operator gives the public half; everything then fails closed, as now.
- **Rotation:** `KCE/v1/registry-rotate` || old public key || new public key || day, signed with the old key
  (`kcr-signer rotate`).

## Never

On the registry's own server: no IP address, user agent, cookie, account or code in any table, log line or error. The
static site at nocash.org is a hosting company's, which keeps request logs of its own; it receives no seal code and no tag
(docs/registry-operator.md). The reverse proxy runs with access logs off (`registry/deploy/`, checked by a test). No per-address limit. Nothing about a request is logged.
