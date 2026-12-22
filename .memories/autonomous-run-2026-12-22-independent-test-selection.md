# Independent test selection for a diff

**Complete locally.** All five stages of the plan at `2514a88` on `feat/change-verification` ran. The candidate failed the promotion criteria. Leave `feat/test-selection` in `.worktrees/test-selection` at the local research result. Main stays at `d91de2e`, with the released product at `e92c126`. The plan excludes retuning, a new model campaign, installation, push, PR and release. The run began around 01:39 UTC on 22 December and took about two hours and ten minutes.

## Outcome

- S0 locked 24 tasks and 96 snapshots. The [protocol](../evals/test-selection/protocol.md) defines runner identity, controls, timing and the decision thresholds.
- S1 attached commands in impact order. S2 changed only the ordering. S3 expanded discovery. All three are opt-in on this branch.
- S4 confirmed 3, 4 and 5 hits respectively against a minimum of 12. None met the controls, integrity and timing requirements. See [results](../evals/test-selection/results.md) for the costs, comparison and recommendation.

## Decisions and review

Independent authors prepared the private inputs. An expanded overlap screen led to one replacement and a new lock before candidate capture. Git missed same-size edits with preserved file times. The evaluator now checks each overlay against Git. All builds were recaptured before scoring. Two independent readers reviewed 216 answers each. Disagreements were resolved before opening scores. No external review campaign ran.

Preserve the original failed stability check on the 200-row diff. The separate timing repeat and the one-CPU diagnostic explain how the supplemental budget can affect disclosure. No tuning followed scoring. Any future trial needs independent cases and stronger proof from a specific edit to a specific test. Leave both warning experiments closed.

## Tests

The Linux branch gate exercised `7de5cd6` with 2,547 Rust tests, 330 Python tests including a separate pytest inventory run, 22 plugin tests, release build, package, format, lint and guideline equality. An additional assertion in `7c036e3` passed in isolation with formatting and lint. The Windows 11 NTFS guest ran that commit and passed 176 distinct tests. Full Windows and macOS suites were outside this verification.

The owner authorized one further reset of the test VM after persistent connection resets. The golden snapshot referenced unreadable setup media. Ejecting the three read-only installation discs allowed startup and sync. The cold build's connection hung after printing a pass. A second invocation confirmed all eight unit tests, and the integration suites returned successful exit codes. No further reset was used. The VM was confirmed shut off at 03:48 UTC.
