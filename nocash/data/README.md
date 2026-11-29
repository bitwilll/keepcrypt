# The registry's signed public data

Empty until the registry has a key. Then, and only these:

| File | What | Served at |
| --- | --- | --- |
| `latest.kcr` | The newest signed snapshot, as `kcr-signer sign` wrote it | `/keepcryptdb/v1/snapshot/latest` |
| `checkpoint` | The log's signed checkpoint of the same day | `/keepcryptdb/log/checkpoint` |
| `log/tile/...` | The log's tiles, each hash tile and entry bundle of that checkpoint and no others | `/keepcryptdb/log/tile/...` |

`build.mjs` refuses the whole build unless the snapshot and the checkpoint verify against the key in
`Entropy/registry/web/config.release.json`, the tiles are exactly the checkpoint's tree, and the snapshot's counts are
the log's. An empty log has no tiles. Never put a secret here: everything in it is public.
