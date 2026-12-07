# `mdbase tasks` against the tasknotes-spec conformance suite

The adapter in this folder (`mdbase-tasks.adapter.mjs`) runs the `tasknotes-spec` suite through `mdbase tasks exec <operation>`. Every operation calls the public API of the `mdbn-tasks` crate; the adapter module only translates shapes.

- **Spec:** `callumalpass/tasknotes-spec` at `bf30a52` ("Specify floating datetimes for TaskNotes clock times", 2026-11-27). It was first run at 0.3.0 (`10e7e09`), with the same failures.
- **Code:** `madamelabs/stack-next-v0.9.6` at `a76e643dc` (2026-12-07).
- **Claim:** profile `core-lite`; no capabilities; validation mode `strict`.

## Result

| | Cases |
|---|---|
| Total in the suite | 4995 |
| In scope for `core-lite` (0.3.0 run) | 2106 |
| Passing in scope (0.3.0 run) | 1771 (84%) |
| Failing | 335 (the same 335 at 0.3.0 and at `bf30a52`) |

Cases out of scope don't run. The runner lists them as passed with no skip mark, so they don't count as passes here. The in-scope and passing counts come from the 0.3.0 run; the `bf30a52` run reports totals only, and its failing set is identical.

## What fails, and why

| Cases | Count | Why |
|---|---|---|
| `create_compat.create` (`0001`–`0322`) | 322 | The suite expects a generic type engine (path tokens with single braces, `where`, per-type defaults). The crate's `create` is task-specific, with a `{{title}}` template. |
| `date.day_in_timezone` (`1596`–`1601`) | 6 | These need the IANA zone database. The crate is pure and reads no files, so it answers `unsupported_operation`. |
| `op.mutate_with_validation` (`ops.0001`–`0003`, `0007`) | 4 | The crate has no frontmatter validator; the daemon validates writes. |
| `op.atomic_write` (`ops.0004`, `0005`) | 2 | These simulate a failed write. Atomic writes are the daemon's job, not the crate's. |
| `field.build_mapping` (`field.0100`) | 1 | Two fields share a role, and the fixture wants the first in declaration order. The crate's map is ordered by name; fixing it needs `serde_json`'s `preserve_order` across the workspace. |

## Floating datetimes (`bf30a52`)

`bf30a52` added no operation cases. It changes the text, the schemas and the `tasknotes.task` contract (rc.7), so that `due` and `scheduled` accept floating datetimes.

- **Reads:** the crate accepts all three forms (date, floating datetime, instant). Filters and recurrence take the literal day before `T` (§5.2.1). Time-entry instants without an offset are read as UTC rather than in the collection zone; the collection this runs on has none.
- **Writes:** `set-dates` still gives a local datetime the local offset (`dates::localize`). The collection's task type accepts only `date` and `date-time`, and the engine has no `local-date-time` format yet ([mdbase-dev/mdbase-connect#1984](https://github.com/mdbase-dev/mdbase-connect/issues/1984)). Writing floating values waits for that.

## Run it

```bash
cargo build -p mdbn-daemon --features mdbaselabs        # in runtime/
cd ../tasknotes-spec && npm run conformance:generate
TASKNOTES_ADAPTER=<this repo>/runtime/crates/tasks/conformance/mdbase-tasks.adapter.mjs \
  npm run conformance:test
```

The adapter runs `runtime/target/debug/mdbase`, or the binary in `MDBASE_BIN`.
