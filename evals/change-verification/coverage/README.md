# Verification coverage probes

The [inventory](../coverage.json) records Julie's source facts. The [probe results](consumer-results.json) record how the explicit check handled specific edits. They describe these examples only. The separate [offline replay](../offline/results.md) measured warnings against edits with test witnesses.

**Result at 75801ce** · 41 of 43 annotation checks passed. Both Vue checks produced the expected subjects and disclosed ambiguous owners or overloads in the same file. A marked addition also left that ambiguity. Neither case supplies complete evidence. The annotation command writes its results and returns 1 for those two cases. Continue with the remaining commands to reproduce the full matrix. The 24 runtime route matches, 28 partial results and two OpenAPI examples appear separately in the matrix. All 67 route resets passed.

## Reproduction

Run from the code-kb root with Python 3.11 or newer, Git, the pinned extractor in `.tools/` and the Julie checkout at the revision in the inventory. Use a release build of the candidate. For the recorded run the source commit was `75801cefb4a6eb1a9260691b70a929a340def598`. The summarizer records the commit you supply and checks that the two runners used the same binary hash.

```bash
python3 -B scripts/verification_coverage.py --check --no-details
python3 -B evals/change-verification/coverage/annotation_consumer_probes.py --code-kb target/release/code-kb
python3 -B evals/change-verification/coverage/route_consumer_probes.py --code-kb target/release/code-kb
python3 -B evals/change-verification/coverage/summarize_consumer_probes.py \
  --candidate-commit 75801cefb4a6eb1a9260691b70a929a340def598 \
  --output target/verification/coverage/summary.json
cmp evals/change-verification/coverage/consumer-results.json target/verification/coverage/summary.json
```

The runners discover a sibling `julie-extractors` checkout from code-kb's common Git directory. Supply `--julie-repo` to use another checkout. Both runners recreate disposable Git repositories under `target/verification/coverage/`. A different build can have a different hash. Compare the per-case results separately in that case.

## Annotation checks

Of the 42 language IDs in the inventory, 29 had annotation peer groups. Five of the selected markers describe HTTP routes. The registration probes cover those examples. In the other 24 groups, the runner removes a marker from a known declaration, checks the subject and then restores the source. Three of these groups fall below the threshold for a warning. The result counts as a pass only when both sides also have complete coverage.

For the 19 groups with unanimous peers the runner also adds a member without the marker and then with it. The marked control must have no advisory or coverage cut. The five mixed groups cannot support a positive addition example. This leaves a gap for additions in those groups. The [Swift fixture](consumer-fixtures/swift/source.swift) isolates three tests in one owner. It is separate from the original inventory.

## Route checks

The runner rebuilds Julie's fixture facts, selects one example per language and pattern, removes the matching annotation, registration line or span, and checks the result. A detection requires the expected HTTP method and template in the removal evidence. Some edits remove several registrations on a single line. A cut means the evidence is incomplete. A quiet result may also miss a route. Every edited source is restored and checked again.

Of the 40 runtime examples with incomplete evidence across both sets, 33 reported unresolved scope, six had parse or diff gaps and one had a computed or unresolved path. Three more examples had no warning or coverage cut. They cover a Nuxt server route, a Razor page directive and an XML servlet mapping.

The 54 direct pairs include two OpenAPI documentation examples. The other 16 server examples include one Sinatra filter. Those three examples have no runtime endpoint to remove. The other 67 have reset checks. The results also list mounts and groups used for scope, navigation definitions, route references, outbound requests and form submissions.
