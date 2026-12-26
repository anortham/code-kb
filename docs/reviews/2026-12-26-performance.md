# Performance review with Gemini Neon, 2026-12-26

## Workload

An isolated archive of code-kb at `821562d` on Linux contained 1,476 indexed
files, 231,292 symbols and 215,177 structural facts. A lookup with Julie 3.17.2
rebuilt the 3.17.1 index once and returned the same text. Both release builds
below used that 3.17.2 index. The baseline includes the pin change alone.
Neon investigated an older schema 8 index. The numbers here come from the
schema 9 archive, so they exclude the upgrade and any differences between
extractor versions.

## Warm MCP calls

Two persistent servers took turns answering the same request over stdio, one
request at a time. Each row excludes one warm-up per build and includes 20
calls per build, alternating which server went first. Times are milliseconds.
The 95th percentile is the 19th sorted observation. This sample describes one
repository and cannot establish small changes in tail latency.

| Request | Median before | Median after | p95 before | p95 after |
|---|---:|---:|---:|---:|
| `lookup_symbol` · `open_read_only` | 3.62 | 3.73 | 3.98 | 3.97 |
| `lookup_symbol` · `receiver type resolution` | 31.4 | 31.28 | 32.75 | 31.97 |
| `lookup_symbol` · `Workspace.resolve_path` | 44.03 | 29.35 | 45.07 | 29.82 |
| `lookup_symbol` · `/users` | 127.07 | 30.7 | 129.0 | 31.7 |
| `file_skeleton` · `crates/code-kb-core/src` | 25.23 | 25.38 | 25.82 | 26.08 |
| `get_symbol_context` · `open_read_only` | 205.88 | 196.47 | 207.71 | 201.8 |
| `find_references` · `open_read_only` | 51.57 | 46.18 | 52.84 | 47.92 |
| `blast_radius` · `open_read_only` | 181.22 | 171.37 | 184.63 | 173.16 |

All 160 measured response pairs matched byte for byte. After the last request,
resident memory was 30.7 MiB before and 29.1 MiB after. These are snapshots, not peaks.

## Where the work went

- **Route lookup.** A miss for `/users` ran 8,607,034 SQLite instructions.
  Seeking the next distinct pattern in the existing index and checking the
  route families once per pattern brought that to 4,728. A separate test
  checks matching patterns on both sides of 2,000 unrelated facts.
- **Dotted lookup.** Checking the literal fragment before the family predicates
  took `Workspace.resolve_path` from 3,426,697 to 1,506,277 instructions in
  the config query. It still scans all facts. Matching code and config entries
  must both survive when the same name identifies both.
- **References.** Binding a null owner made SQLite search the parent index
  for every top-level row. Explicit `IS NULL` selects the name and kind index,
  reducing one overload query from 127,138 instructions to 31. Known owners
  still use equality.
- **Impact.** For a depth-two walk from `open_read_only`, checking the target
  language before loading callers reduced C/C++ include-check symbol reads
  from 1,656 to 100. Across the two reference changes the walk went from
  4,605 to 3,049 traced statements. Counts come from SQLite statement profiling
  on the core operation, separate from release timings.
- **Watcher.** Reuse the batch ignore matcher. Linux `strace -e openat -f`
  on `allowed_directory_changes_reconcile_and_ignored_changes_do_not`
  showed one read of the fixture's ignore file instead of two. Ordinary file
  events skip the directory ignore check.

## Remaining costs and constraints

1. Three caller-walk statements accounted for 4.67 million of the 6.32 million
   SQLite instructions remaining in the impact trace. Profile individual branches
   before changing how the walk proves receiver ownership. Instruction counts
   measure work and do not establish elapsed time per branch.
2. Dotted lookups still read metadata across the fact table. A key index would
   need to preserve suffixes, dotted keys and non-ASCII matching, and its cost
   on writes and index size needs measurement.
3. Neon also flagged startup reconciliation, two passes over folder symbols,
   search snippets, test discovery and connection setup. The proposed shortcuts
   can miss offline edits, lose signature-only test matches, change snippets or
   retain handles during Windows index replacement. No equivalent faster path
   was established for these cases.
