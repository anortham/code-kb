# Second explicit check trial

Frozen before product changes on 21 December 2026. The [first trial](../results.md) is closed.
Use the [development contrasts](development.json), public replays and .NET coverage experiment
for development only. No change to hooks, defaults, agent prompts or runtime dependencies.

## Inputs

Three independent authors prepare eight faults each for lost markers, missing conventions and
removed registrations. Each starts with a passing base, at least four plausible test methods
and two distinct passing controls. Include intentional changes, edits to unrelated tests, a
weakened or deleted test, partial migration, wrong status, plausible same-owner alternatives
and independent failures behind masked tests. Use at least four languages. Reserve the
multi-project and parameter/filter contrasts in the visible .NET experiment as well.

A fourth reader checks independence, plausible competing tests, the change request and the
witnesses without showing cases to product developers. Reject renamed templates, old bases,
reused fault patches and identical controls. Keep the private case records, patches, sources,
review notes, inventories, selected runs and complete text outside version control. The public
lock commits to every file including runner config, metadata and test-only witnesses. Below
each base or protected directory the path component is the SHA-256 of its relative path.

Each private folder contains a case record, a base, three patches and optional additive
protected tests. Apply each patch to a fresh copy of the same base. A record binds the
request, subject, source evidence, runner, language, test path, failing method and control
intent. Record expected additions and removals of methods per variant before running. All
other project, target, case and parameter identities must match. No silent exclusions.
Protected tests enter only after static capture and never overwrite source. Independently
rediscover and execute the full eligible project on each of the four snapshots. Require a
passing base and controls and a failing registered witness. Reject changed bytes between
static capture and execution, incomplete or duplicate records and unexplained inventory
changes. Record skips. Preserve failures, including the original result of a retried run.

## Replay

Use trusted disposable fixtures on Linux with Git, the pinned extractor at references,
a Python environment with pytest, Node, Go and .NET. Set `CODE_KB_PYTHON` to the absolute
path of the environment’s Python if pytest is unavailable on the default path. From the
repository root run

```sh
python3 -B scripts/verification_precision.py freeze
python3 -B scripts/verification_precision.py validate --jobs 4
python3 -B scripts/verification_precision.py capture --binary target/verification/old/code-kb --out target/precision/release
python3 -B scripts/verification_precision.py capture --binary target/verification/final/code-kb --out target/precision/milestone
python3 -B scripts/verification_precision.py capture --binary target/precision/frozen/code-kb --out target/precision/candidate
```

The private lock may be staged and validated before copying it byte-for-byte into this folder.
Use fresh output directories. Run the released e92c126, milestone 75801ce and one frozen
candidate with the same Julie 3.14.0. Record default text, JSON and the proven-only exit
on each snapshot. Never use previous answers, case names or current test outcomes to rank.

## Grading

Two readers resolve disputed alerts against the request, source and assertions before totals.
A useful fault needs a review item naming the affected subject, delta and source. No credit
for a shape alone, a generic instruction, an observation or an unsupported distinction.
Treat old advisory findings without a disposition as requests for review. Count noisy valid
diffs across the complete default answer including extra instructions, commands and footers.
Record informative changes separately. Count correct actionable findings over all actionable
findings, and correctly alerted fault diffs over all alerted diffs. Report omissions,
unsupported checks, observations hiding real failures and per-family misses separately.
Compare proven locations and exits across arms. Every false block and displaced hit is visible.

Retain all recommendations and run each distinct supported command in a fresh workspace.
Take the first three distinct report commands in order including rejected attempts. Broad
fallbacks never qualify. Score one hit per fault only for a registered failing witness with
the advertised method, exact project, target, parameters, multiplicity, outcomes and exit.
An exact method may include all its parameters. A collision, empty or unsupported selector,
wrong target, unrelated extra or unknown result earns zero. Record observed breadth.
For names, take commands in report order mapped to registered identities, then tests
without commands by path and method. Count retained examples anywhere, top three names,
and top three executable hits separately. Repeat for finding examples in display order.
Keep development-only pre-ranking traces separate to distinguish retrieval, ranking and
runner losses. Unreachable protected witnesses and missing facts stay in the denominator.

## Decision

Require all [original development, timing and memory checks](../protocol.md), every existing
proven catch, zero new false blocks, at least 6/8 useful findings in **each** family and
at most 2/48 noisy controls. Require at least 8/24 exact top-three command hits **and** at
least four more than the stronger baseline. Reject if any condition fails. No tuning on
these tasks. A revision requires an independent set. Passing authorizes no rollout.

After independent review, provide a private JSON record with two distinct names in
`readers`, `resolved` set to true, and one map per arm named `release`, `milestone` and
`candidate`. Key each by task ID and variant joined with a hyphen. For each non-base
answer provide `useful` as the zero-based indices of justified review findings and
`instruction` as a boolean covering any additional unnecessary instruction. Run
`python3 -B scripts/verification_precision.py score --out target/precision --reviews target/precision/reviews.json`.
The output stays private. Publish only aggregate results and the decision.
