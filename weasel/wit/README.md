# Proposals provided by `weasel`

Frozen copies of two WASI proposals that are not stable yet, which `weasel` implements
itself on top of wasmtime (specification § 14.2). A project uses them as a path
dependency, as in [`examples/auth`](../../examples/auth/wasl.toml):

```toml
"wasi:sql" = { path = "../../weasel/wit/sql" }
"wasi:keyvalue" = { path = "../../weasel/wit/keyvalue" }
```

| Directory | Package | Source | Phase |
|---|---|---|---|
| `sql/` | `wasi:sql@0.2.0-draft` | [WebAssembly/wasi-sql](https://github.com/WebAssembly/wasi-sql) at `d14174a` (2024-02-20) | 1 |
| `keyvalue/` | `wasi:keyvalue@0.2.0-draft2` | [WebAssembly/wasi-keyvalue](https://github.com/WebAssembly/wasi-keyvalue) at `aa972c8` (2026-08-15) | 2 |

Both are experimental: a new draft of either can change these interfaces, and the
copies here change with it.

Changes from the sources:

- `sql/types.wit`: `float64` is written `f64`, its name in WIT today.
- `keyvalue/`: without `watch.wit` and the `watch-service` world, which export a
  handler that `weasel` does not call.

What `weasel` implements:

- `wasi:sql/types` and `wasi:sql/readwrite`, on Postgres (`--sql <name>=<url>`).
- `wasi:keyvalue/store`, in memory or on Redis (`--kv <url>`). `atomics` and `batch`
  are not provided yet.
