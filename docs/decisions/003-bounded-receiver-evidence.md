# Bounded receiver evidence in reference reports

## Context

The typed receiver repair reused one SQL proof for reference labels and impact queries. Embedding the full proof in both the judge predicate and evidence expression produced a 380 KB statement. SQLite preparation dominated execution and caused report-budget fallbacks on small fixtures under parallel load. Factoring expressions and report-local statements improved it, but the expanded query still caused deadline failures.

## Decision

Compute receiver owners and nullable target status separately for each existing reference-report chunk and target. Bind a keyed JSON status map into the compact judge. The chunk bounds temporary evidence; SQLite remains the source of owner and ancestry facts. Graph queries continue to use the same proof factories.

Use raw pending-row chains, caller language, and source positions for this proof. A JavaScript chain augmented for another heuristic is not interchangeable with the recorded pending call. Preserve synthetic target columns for removed symbols, since a missing current-index row does not prove that a caller is excluded. Unknown status stays unknown and never becomes a positive claim.

## Consequences

The judge can reuse computed evidence without repeatedly compiling nested owner and ancestry programs. Fixed prepared statements live only for one report. This adds a private adapter between shared proof queries and report classification; it changes no MCP/CLI schema.

Owner evidence is independent of the selected target. One report may reuse its most recent owner-evidence chunk when the ordered pending-row IDs match exactly. Keep only one chunk, no larger than the existing judge chunk, and discard it before computing a different one. Preserve its unknown owners and incomplete-ancestry marker. Target status and judging still run separately for each target, including a removed target; do not reuse a subset, combine chunks, or retain evidence beyond the report's read snapshot.

Do not replace the report's claim/rival ordering, hydrate repository graphs, register SQL functions, write temporary tables, cache repository data globally, or increase deadlines to hide query expansion.

## Graph and callee preparation

Choose query shape before preparation. A complete negative probe in the exact caller/name scope can omit typed-chain expansion; an impact walk probes each current frontier before its next step, including constructor-parent names. Open-end detection probes its own unexpanded frontier. A seed-only probe cannot establish absence at later hops. Probe errors, malformed facts, or incomplete evidence retain the full proof. Keep this decision local to the invocation. A positive probe must still use the shared typed proof.

The no-typed mode must preserve legacy qualified-module, import, and path matching. Supplying status `0` is not equivalent: it rejects multi-segment chains, so it is safe only where the caller has established a single segment. Avoid multiplying the same owner/status proof inside positive graph branches. Preserve indexed branch joins: a trial OR-based merge reduced preparation but made stepping take seconds, so it was rejected.

A positive walk level computes the owner of each pending call that can reach its frontier once (`pending_receiver_chain_owners`), with the same owner query, and binds the map. The callee page and the callee signatures of context do the same for the calls of their source (`receiver_chain_owner_map`). With the owner query inline, SQLite ran it once for each read of the owner walk: one level over the nlohmann `json.hpp` file took more than 5 minutes, and with the map it takes under 6 s with the same steps. A NULL owner gives the target status NULL or 0, never 1, so a bound owner skips the status query when the map has no owner for the call: the callees of a Razor `ExecuteAsync` in aspnetcore went from 44 s to 2.5 s with the same rows.

### Empty owner maps

The walk still computes the full owner map after a positive probe.
When that map is empty, no typed chain can prove a target.
Keep the guard that prevents a single receiver from matching a longer chain.
Omit the recursive ancestry query from that statement only.
Use the same rule when checking open ends. A later level checks its own map.
A nonempty map still needs the full ancestry query.

## Related-type statement lifetime

Context prepares the shared type-owner query lazily on its first fact and reuses that statement for the remaining bounded fact stream. The statement is dropped when the context operation ends. A separate connection or global statement cache is unnecessary.

## Applies to

`queries.rs` receiver proof factories and `reference_report.rs` chunk judging.

## Future agents

Preserve reference/impact agreement, nullable evidence, absent targets, overload aggregation, mixed plain/nested chunks, and legacy-schema fallback. Measure SQL preparation separately from execution when changing this boundary. Generic declaration evidence must come from indexed metadata or bounded declaration recognition; missing facts must not turn a type parameter into a same-named project class.

### Prepared statements in test selection

A selection request can run several caller walks and reference reports on one read connection.
Reuse the compiled SQLite statements for the walk, receiver owners and reference checks on that connection.
SQLite clears the bindings before reuse. Each execution supplies the current evidence and target.
The connection closes at the end of the request. The server keeps no connection across calls.

For indexed targets, the resolver decides type and member claims. The query still supplies their evidence.
SQLite filters other misses before it computes evidence. Removed targets need the claim condition for type and member sites too.
Internal impact reports keep test identities and defer runner commands to final test selection.
Full reference and context reports still build their normal sections.

### Shared receiver query and caller targets

The caller walk selects pending row IDs for the current symbols and their constructor parents.
It submits up to 200 IDs at a time to the same prepared owner query as the report.
The report keeps its own chunk limit, file language fallback and import filter.
The walk uses only the caller language and drops unknown owners from its lookup.
The two paths share compiled SQL. Each supplies its own row IDs and reads its own results.

The walk groups direct targets and constructor parents before it checks pending calls.
Each row keeps the original symbol, depth and path through the constructor.
This lets SQLite compile the pending call condition once per walk statement.
