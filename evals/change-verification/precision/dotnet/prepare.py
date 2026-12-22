import argparse
import json
import shutil
from pathlib import Path


FIXTURE_ROOT = Path(__file__).resolve().parent
SCENARIOS = {
    "direct-method": (
        "src/DevelopmentFixture.Core/Contracts.cs",
        'public static string FormatAction() => "Open";',
        'public static string FormatAction() => "Close";',
    ),
    "blazor-markup": (
        "src/DevelopmentFixture.Core/ActionBadge.razor",
        "Open details",
        "Close details",
    ),
    "removed-parameter": (
        "src/DevelopmentFixture.Core/ActionBadge.razor",
        "    [Parameter]\n",
        "",
    ),
    "reflection-member": (
        "src/DevelopmentFixture.Core/Contracts.cs",
        '    public static int GetVersion() => 1;',
        '    public static int GetVersion() => 1;\n\n    public static string GetPreviewLabel() => "Preview";',
    ),
    "deleted-registration": (
        "src/DevelopmentFixture.Core/Contracts.cs",
        '        app.MapGet("/health", () => Results.Text("ready"));\n',
        "",
    ),
    "transitive-consumer": (
        "src/DevelopmentFixture.Core/Contracts.cs",
        'public static string GetDisplayName() => "current";',
        'public static string GetDisplayName() => "changed";',
    ),
}


def materialize(destination: Path, scenario: str | None) -> None:
    if destination.exists():
        raise SystemExit(f"destination already exists: {destination}")
    shutil.copytree(
        FIXTURE_ROOT,
        destination,
        ignore=shutil.ignore_patterns("bin", "obj", "TestResults", ".git", "__pycache__"),
    )
    if scenario is None:
        return
    relative_path, old, new = SCENARIOS[scenario]
    source = destination / relative_path
    contents = source.read_text(encoding="utf-8")
    matches = contents.count(old)
    if matches != 1:
        shutil.rmtree(destination)
        raise SystemExit(f"expected one mutation anchor for {scenario}, found {matches}")
    source.write_text(contents.replace(old, new, 1), encoding="utf-8", newline="")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--scenario", choices=sorted(SCENARIOS))
    arguments = parser.parse_args()
    materialize(arguments.destination.resolve(), arguments.scenario)
    print(
        json.dumps(
            {
                "destination": str(arguments.destination.resolve()),
                "scenario": arguments.scenario or "base",
            },
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
