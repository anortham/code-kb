# Development baseline for test selection

These small projects reproduce the missing links in the [evidence plan](../../../docs/plans/2026-12-22-test-link-evidence.md).
They share code and faults. Do not count them as independent evaluation projects.
Keep the [Julie 3.14 trial](../protocol.md) closed.

## Run the checks

Use Git, Python with pytest, Go, Node and the pinned Julie 3.15.0 binary.
On Windows, add `.exe` to the last argument.

```sh
cargo build --locked --release
python -B -m unittest discover -s scripts -p test_selection_evidence.py
python -B scripts/selection_evidence.py target/release/code-kb > target/selection-evidence.jsonl
```

Use the results only after a successful exit and 120 complete records.
Each project gets a temporary Git repository. Each edit starts from the same source.
The index stays in place to exercise normal updates.

- Run the full suite on the original source, a fault, an equivalent edit and an unrelated edit.
- Require the same test identities each time. Reject skips, duplicates, unexpected failures and runner errors.
- Require every affected test to fail only on the fault. The second dispatch key must always pass.
- Ask `blast-radius --tests-only` for its default first page. Keep the complete report, including reasons and missing commands.
- Run each proposed command separately. Match its actual test identities and outcomes to the full suite.
- Check each recommendation against the affected identities. Count unrelated commands and missing proof separately.

The probe uses the existing [runner](../../../scripts/precision_runner.py) and passes arguments directly.
It runs pytest through the current Python interpreter. It disables Go test caching.
For simple Node names, it removes the shell escape before the final dollar sign inside double quotes.
The report keeps the original command. This checks argument membership, not shell portability.

## Observed results on Windows

The release build used revision `1959003` on Phoebe on 2026-12-23.
Python 3.11 used pytest 9.1.1. Go was 1.26.5 and Node was 24.19.0.

| Executable | SHA-256 |
|---|---|
| code-kb | `9e89ecce5a3b3ba3a15b72658a7ddfced5fc024a9e89182f37cd580bfd19e70c` |
| julie-extract | `c670d045732fa03ecbfac16859ff0668842003e62564f13587b21defad6c64e3` |

Eight of 30 project variants produced nine exact commands on the fault.
The same commands ran on equivalent edits. All 18 invocations selected the expected test.
Original sources and unrelated edits produced no commands.

| Change and expected test | Observed link on the fault |
|---|---|
| Python `charge` → `test_direct` and `test_alias` | Both calls had proof. A sibling stub removed both commands. A rival module alone removed only the package alias command. |
| Python `charge` → `subtotal` → `test_direct` | Both steps had proof until the stub was present. |
| Python `Price.total` → `test_price` | A local variable worked with or without a rival. Inline construction gave only a name match. A rival removed that match. |
| Python `Price.total` through inherited `Cart.rate` → `test_price` | Neither a type annotation nor construction proved the field owner. Adding `load` kept only a name match. |
| Python `Price.amount` → property `total` → `test_price` | Renaming the attribute left a location without proof. |
| Go `Price.Total` → `TestPrice` | A local variable worked with or without a rival. Local and imported inline literals gave no command. |
| Go `rates.Total` → `Quote` → `TestPrice` | The wrapper test had no proven path. A rival package removed the lead. |
| Node `prices.normal` → `quote` → `normal` | Both keys shared a handler. Only `normal` failed. Both locations lacked proof with and without a configured runner. |
| Node `quote` → `normal` | Both projects proved the direct call. Only the configured runner gave a command. |

## Boundary

The separate unseen project set still needs a lock before any resolver change.
Include real projects, expected runner identities, passing edits and unrelated controls for each mechanism.
Do not use these development cases to decide whether to ship a change.
