# Does prior AgentCt coverage improve the first three test suggestions?

**Keep coverage in the offline evaluator.** None of the five approaches put a failing test in the first three places on these six development edits. Prior coverage added zero hits and displaced zero. AgentCt's full affected set caught every failure, but selected all 32 cases each time. This study gives no reason to add a runtime dependency.

## What each approach selected

Each cell counts distinct selected cases out of the eligible inventory. The first five columns after the edit use at most three suggestions. The affected set is the separate selection from AgentCt's `wait` response, expanding project selections to discovered cases. Every affected set contained the one failing case. All other 31 cases passed on each edit.

| Edit | Milestone 1 | Prior coverage | Milestone 1 with coverage | Candidate | Candidate with coverage | Full affected set | Base mapping |
|---|---:|---:|---:|---:|---:|---:|---|
| Direct method | 0/32 | 3/32 | 0/32 | 0/32 | 0/32 | 32/32 | 5 hits |
| Blazor markup | 0/32 | 0/32 | 0/32 | 0/32 | 0/32 | 32/32 | Partial |
| Removed parameter | 3/32 | 0/32 | 3/32 | 3/32 | 3/32 | 32/32 | Partial |
| Reflection over a new member | 0/32 | 0/32 | 0/32 | 3/32 | 3/32 | 32/32 | 0 hits |
| Deleted registration | 0/32 | 0/32 | 0/32 | 0/32 | 0/32 | 32/32 | Partial |
| Transitive consumer | 0/32 | 3/32 | 0/32 | 0/32 | 0/32 | 32/32 | 5 hits |

- Both static lists put the removed-parameter failure sixth. Component coverage cannot identify the particular parameter. The candidate also ranked the reflection failure fourth. That test inspects metadata without invoking the new member.
- The direct and transitive lines each had five competing hits. The first three by project and case ID missed the failure in both groups. A missing hit leaves the relationship unknown.
- The changed-line or component evidence was incomplete for all six affected sets. Both Razor edits also reported ambiguous filtered results. The separate VSTest control `DisplayName~value%3A 2` matched both 2 and 20. The evaluator rejects it as an exact recommendation for 2.
- All six milestone and 15 candidate commands reproduced the exact case membership and outcomes of independent full runs. Their reruns took 10.81 and 30.68 seconds in total respectively. A fresh run reproduced the corrected command memberships and ranks. See the [evaluation history](results.md#separate-net-comparison).

## Method and cost

Each [fixture](dotnet/README.md) starts from a separate committed base and private `AGENTCT_HOME`. A clean uninstrumented run passed all 32 tests across three projects. Full uninstrumented TRX results established membership and outcomes on each edit. The evaluator checks source hashes, runner settings, inventory and process exits. It binds pre-edit evidence to the worktree, revision, snapshot, target and tool versions. The runner used xUnit v2 with VSTest, Debug for independent execution and Release for AgentCt.

The static lists preserve the order of the report's specific commands. Examples attached only to a finding and project-wide fallbacks cannot fill a slot. Prior coverage alone prefers method over component evidence. Combined ranking can swap suggestions only within slots of the same known evidence strength. Unknown slots stay fixed. Partial mappings receive no ranking credit. No stale or superseded snapshots occurred. Tests cover rejected evidence. All six changed coverage queries returned historical evidence and stayed out of ranking. All six AgentCt sessions stopped successfully.

With three concurrent jobs, mean wall time per edit was 31.12 seconds for cold baseline collection, 0.556 seconds for warm lookup, 2.31 seconds for the independent build and 4.32 seconds for the three independent test projects. These synthetic Linux fixtures are separate from the [24-fault comparison](results.md#independent-comparison). The study does not establish behavior on Windows or external projects.

## Reproduction

The verified run took place on 22 December 2026 from 00:36:15 to 00:40:26 UTC on Linux x86-64 with .NET SDK 10.0.115 and Python 3.15.3. Use the [pinned code-kb and Julie binaries](results.md#what-was-compared) at `target/verification/final/code-kb`, `target/precision/frozen/code-kb` and `.tools/julie-extract`. The runner expects a clean sibling `agent-ct` checkout with a built `src/AgentCt/bin/Release/net10.0/AgentCt.dll`. For another location supply both `--agentct-repo` and `--agentct`.

| Input | Identity |
|---|---|
| AgentCt revision | `9f70c39b2310d88d2c86b208fc040c882be3a088` |
| AgentCt DLL SHA-256 | `d858f899f15bbea82bfe2cc7caa8b220498d85546323aac4efc4a239db9a4419` |
| Fixture tree SHA-256 | `90921d89708d11ec97e9384877df88490ce4d6aacc97bfa26303795a1e441880` |

Run from the code-kb root. The default creates a fresh timestamped directory under `target/precision/agentct` containing `evidence.json`, `summary.md` and the original runner records. The verified run used `--out target/precision/agentct/verified`. Existing output paths are refused.

```bash
python3 -B scripts/verification_agentct.py run --jobs 3
```
