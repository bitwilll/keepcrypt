# nocash.org

A static site: one page about the KeepCrypt registry at `/`, and under `/keepcryptdb` the registry's checking page,
its offline checker and its signed public data. No server, no registration, no bucket proofs: a check downloads the
whole signed snapshot and looks in it on the visitor's own device. No analytics, no third-party requests.

| Path | What |
| --- | --- |
| `site/` | The page at `/`, the 404 page and their style |
| `data/` | The registry's signed public data, empty until there is a key (`data/README.md`) |
| `build.mjs` | Builds `public/` with Node alone: `site/`, the release build of `Entropy/registry/web`, and `data/` |
| `vercel.json` | The host's rules: build, rewrites, headers |
| `test/` | `node --test 'test/*.test.mjs'`, and `test/serve.mjs`, which serves a build by `vercel.json`'s rules on 127.0.0.1 |

The build writes nothing unless the data agrees with the key pinned in `Entropy/registry/web/config.release.json`:
with a key, the snapshot, the checkpoint and the tiles must all be there and verify; with none, there must be no data.
A test key or a test marker anywhere in the output also stops it. `public/` is not committed.

## Before the first snapshot

1. Make the key on the offline computer (`Entropy/registry/README.md`, "Key"). Only its public half leaves it.
2. Put the public half, as 64 lowercase hex characters, in `key` of `Entropy/registry/web/config.release.json`, in the
   same commit as the first data files below. Until then every check answers "Cannot check". The tests in
   `Entropy/registry/web/test/` that say the release pins no key change in that commit too.

## Publishing a new signed snapshot

1. On the offline computer, `kcr-signer sign` writes `keepcrypt-registry-YYYY-MM-DD.kcr` and `checkpoint`. The log's
   origin is `nocash.org/log`.
2. Copy them to `nocash/data/latest.kcr` and `nocash/data/checkpoint`, replacing the old ones.
3. Copy the log's tiles of that checkpoint to `nocash/data/log/tile/`. Remove partial tiles (`.p/`) that the new
   checkpoint has outgrown. An empty log has none.
4. `node build.mjs`, then `node --test 'test/*.test.mjs'`. Both must pass.
5. Commit `data/` and open a pull request. The host builds what is merged.

## The Vercel project

Project `nocash`, domain `nocash.org`. Settings, Build and Deployment:

- Root Directory: `nocash`
- "Include files outside the root directory in the Build Step": on (the build reads `Entropy/registry/web` and
  `Entropy/vectors`)
- Node.js Version: 24.x
- Leave framework, install, build and output to `vercel.json`
- Web Analytics, Speed Insights and the Vercel Toolbar: off. Each would add a script or a request, which the
  Content-Security-Policy refuses

Vercel keeps request logs, with visitors' addresses, that cannot be turned off; the site says so. A change of
`register` in the checking page's configuration needs the same origin in `vercel.json`'s `connect-src`, and the build
fails until both agree.
