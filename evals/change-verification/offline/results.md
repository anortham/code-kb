# Reserved edit replay

**Decision · Reject this combination.** The [frozen rule](../protocol.md#blind-comparison) requires every family to catch at least six of eight faults, no more than two noisy valid edits, no new false blocks and every existing proven catch. Both marker recall and valid-edit noise failed. The corpus also contains a duplicate, so it cannot support a claim about 24 independent tasks.

| Registered group | Useful findings on faults | Valid edits with unnecessary warnings | Failing test in first three, full check | Failing test attached to a finding |
|---|---:|---:|---:|---:|
| Lost marker | 4/8 | 4/16 | 2/8 | 1/8 |
| Missing convention | 8/8 | 0/16 | 2/8 | 0/8 |
| Removed registration | 8/8 | 8/16 | 0/8 | 0/8 |
| All | 20/24 | 12/48 | 4/24 | 1/24 |

Every alerted primary diff had exactly one finding. Precision per alerted diff was 20/32 (62.5%). Precision per finding was also 20/32. The released check had no advisory channel. Its first three commands included the failing test on 3/24 faults. The additional hit came from a Python dataclass. The shape check already found the Python property test and both recorded Go field tests. A name or broad suite alone earned no credit.

## Adjudication

Two reviewers checked the changed source, witness and warning before computing totals. A useful finding had to name the right subject and change at a supported source location. The [V0 decision rule](../protocol.md) counts an accurate but unnecessary interruption as noise. A plain source observation alone would not qualify. The warnings here also offered a test to run or asked for broader verification after consumers or expectations had been deliberately updated.

- MK01–MK04 identified a serialization marker or dataclass decorator. The same four alerts on the second valid controls were noise. MK05–MK08 missed a property becoming a method and three project-specific serialization markers.
- NC01–NC08 identified the new member, missing marker and unanimous group. The conforming and private-member controls were quiet.
- RT01–RT08 identified the correct registration site and lost POST template, with no claim that GET disappeared. All eight second controls prompted unnecessary investigation after intentional removal. No HTTP test was linked.
- Eight supplemental body edits were quiet. They never replaced registered controls.

All clean bases passed and all fault witnesses failed. The 48 registered controls passed with the qualifications below. The old and candidate reports agreed on every proven site across all 106 records. The separate guard retained its one proven stale caller and exited 3 with `--fail-on-proven`. No valid edit had a proven site, so none could introduce a block under either policy. This is a policy check using saved JSON. [Public replay](../development-results.md) exercised Stop directly.

## Evidence limits

[Amendment 02](amendment-02.md) preserves the exact 24 fault and 48 valid-control diffs. For eight HTTP controls the checker saw a test expecting 404. The witness was then corrected to 405 before test execution because GET remained. These eight cases did not pass on the exact checked bytes. Excluding all eight leaves 4 noisy controls in 40, still above the threshold. The Java fixtures used ECJ as described in [amendment 01](amendment-01.md).

There are 23 distinct base trees and 21 distinct fault patch hashes. NC07 and NC08 had the same base, fault and both valid controls. NC01/NC02 and NC03/NC04 shared patch bytes on different bases. Several other examples vary a common template. Counting the exact duplicate once gives 19/23 useful fault diffs, 12/46 noisy valid diffs, 19/31 precision by either unit and 3/23 top-three test hits versus 2/23 for the baseline. The finding-level hit remains 1/23. These are sensitivity checks. Neither the scoring denominator nor the frozen corpus changed.

## Provenance

The [input hashes](input.sha256) identify private sources. The [baseline](baseline.md) and [candidate](../results.md#source-and-reproduction) record the executable identities. Raw JSONL records under the ignored `target/verification/offline/results/` have these SHA-256 hashes.

| Run | SHA-256 |
|---|---|
| Baseline | `af8043e306cc9cfe6c6162079774e6ff2abf8cb8372600744ce0924466ec846a` |
| Candidate | `0b6ad21ae8b651aca7a8072bfa975bd97731d02d9ff0d86c90b63ba40698a476` |

Use these cases for diagnosis only. Reserve new tasks before scoring a revision.
