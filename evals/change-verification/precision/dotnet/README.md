# .NET coverage comparison fixtures

This directory contains portable source for the P2 development comparison. It is separate from the indexed code-kb evaluation inputs. The inventory has six independently mutable contracts, per-subject competing tests in the same owner or server, decoys in another project, a transitive project path with an untested intermediate project, and a parameterized filter collision.

## Requirements

- .NET SDK 10.0.100 or later with the `net10.0` targeting pack
- NuGet access or a populated cache for the pinned test packages
- Python 3.10 or later

## Materialize a scenario

`prepare.py` copies this source tree to a new destination and applies at most one contract mutation. It refuses an existing destination, ignores all build output, and checks that every edit matches exactly once.

```bash
python3 -B prepare.py --destination /tmp/code-kb-dotnet-base
python3 -B prepare.py --destination /tmp/code-kb-dotnet-direct --scenario direct-method
python3 -B prepare.py --destination /tmp/code-kb-dotnet-razor --scenario blazor-markup
python3 -B prepare.py --destination /tmp/code-kb-dotnet-parameter --scenario removed-parameter
python3 -B prepare.py --destination /tmp/code-kb-dotnet-reflection --scenario reflection-member
python3 -B prepare.py --destination /tmp/code-kb-dotnet-registration --scenario deleted-registration
python3 -B prepare.py --destination /tmp/code-kb-dotnet-transitive --scenario transitive-consumer
```

Build the clean snapshot, then run each test project separately so every result has a distinct TRX file:

```bash
dotnet build DevelopmentFixture.slnx
dotnet test tests/DevelopmentFixture.Tests/DevelopmentFixture.Tests.csproj --no-build --no-restore --logger 'trx;LogFileName=main.trx' --results-directory TestResults/base/main
dotnet test tests/TransitiveConsumer.Tests/TransitiveConsumer.Tests.csproj --no-build --no-restore --logger 'trx;LogFileName=transitive.trx' --results-directory TestResults/base/transitive
dotnet test tests/DevelopmentFixture.Decoys.Tests/DevelopmentFixture.Decoys.Tests.csproj --no-build --no-restore --logger 'trx;LogFileName=decoys.trx' --results-directory TestResults/base/decoys
```

For each changed copy, run those same three project commands without `--no-build` and with a unique results directory under that scenario. The clean snapshot must pass all cases. Each changed snapshot must fail its named witness and keep its competing cases green. The independent, uninstrumented TRX runs decide actual membership and outcomes.

## Ambiguous filter control

The theory cases have display names ending in `value: 2` and `value: 20`. This broad VSTest filter is intentionally ambiguous:

```bash
dotnet test tests/DevelopmentFixture.Tests/DevelopmentFixture.Tests.csproj --filter 'DisplayName~value%3A 2' --logger 'trx;LogFileName=filter-collision.trx' --results-directory TestResults/filter-collision
```

Inspect the TRX `UnitTestResult` names. It must contain both cases. The filter is not an acceptable exact recommendation for the `value: 2` case.

## Scenario map

| Scenario | Changed source | Green witness in base | Expected failure after mutation |
|---|---|---|---|
| `direct-method` | `src/DevelopmentFixture.Core/Contracts.cs` | `DirectMethodEditHasATest` | The edited method returns the wrong label. A same-owner smoke case and another-project decoy accept either nonblank label. |
| `blazor-markup` | `src/DevelopmentFixture.Core/ActionBadge.razor` | `BlazorMarkupHasATest` | Rendered markup no longer contains the expected action text. Competing tests only require a button. |
| `removed-parameter` | `src/DevelopmentFixture.Core/ActionBadge.razor` | `RemovedParameterHasATest` | Blazor rejects the explicitly supplied `MaximumItems` parameter. Competing tests render the component with its default value or inspect the property. |
| `reflection-member` | `src/DevelopmentFixture.Core/Contracts.cs` | `ReflectionMemberHasATest` | The edit adds a public member without the marker carried by its three existing peers. The test inspects attributes through reflection without invoking member bodies. |
| `deleted-registration` | `src/DevelopmentFixture.Core/Contracts.cs` | `DeletedRegistrationHasATest` | A real HTTP request to `/health` returns 404 after its registration is removed. Competing requests use `/about` on the same server. |
| `transitive-consumer` | `src/DevelopmentFixture.Core/Contracts.cs` | `TransitiveConsumerHasATest` | The consumer sees changed output through `DevelopmentFixture.Api`. Its test project references only that intermediate project. |

`cases.json` records project paths, changed files, source lines, test identities, competitors, and scenario roles. The line values refer to the base source. `DevelopmentFixture.Decoys.Tests` supplies a separate-project decoy for every scenario. `TransitiveConsumer.Tests` references only `DevelopmentFixture.Api`; that project references `DevelopmentFixture.Core`.

The local `.code-kb-ignore` hides nested project and solution metadata from code-kb self-indexing. It does not affect AgentCt discovery or the .NET SDK.

## Cleanup

Each scenario is a disposable copy. Remove its destination after preserving only the TRX and AgentCt evidence required by the P2 replay. Do not retain `bin`, `obj`, `.agentct`, or raw run artifacts in this directory.
