from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
ARTIFACT = ROOT / "evals/change-verification/coverage.json"
JULIE_ROOT: Path | None = None
CODE_KB = Path(os.environ.get("CODE_KB_BIN", ROOT / "target/verification/final/code-kb")).resolve()
JULIE = ROOT / ".tools" / ("julie-extract.exe" if os.name == "nt" else "julie-extract")
CASES = ROOT / "target/verification/coverage/annotation-cases"
ROUTE_LANGUAGES = {"csharp", "javascript", "kotlin", "php", "typescript"}


def command(argv: list[str], cwd: Path, check: bool = True) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        argv,
        cwd=cwd,
        env={**os.environ, "JULIE_EXTRACT_BIN": str(JULIE), "CODE_KB_NO_TELEMETRY": "1"},
        capture_output=True,
        text=True,
        check=False,
    )
    if check and result.returncode:
        raise RuntimeError(f"{argv}: {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result


def drop_marker(language: str, source: str, name: str) -> str | None:
    identifier = re.escape(name)
    patterns = {
        "c": (r"\[\[nodiscard\]\]\s*(?=int\s+" + identifier + r"\b)", ""),
        "cpp": (r"\[\[nodiscard\]\]\s*(?=int\s+" + identifier + r"\s*\()", ""),
        "dart": (r"(?m)^\s*@override\s*\n(?=\s*int\s+" + identifier + r"\s*\()", ""),
        "elixir": (r"(?m)^\s*@spec\s+" + identifier + r"\(\).*\n", ""),
        "erlang": (r"(?m)^-spec\s+" + identifier + r"\(\).*\.\n", ""),
        "fsharp": (r"(?m)^\s*\[<Obsolete>\]\s*\n(?=\s*member\s+_\." + identifier + r"\s*\()", ""),
        "gdscript": (r"(?m)^\s*@onready\s+(?=var\s+" + identifier + r"\b)", ""),
        "go": (r"(?m)^(\s*" + identifier + r"\s+string)\s+`json:\"[a-z]+\"`", r"\1"),
        "html": (r"(?m)^\s*@observable\s+(?=first\s*=)", ""),
        "java": (r"(?m)^\s*@RestController\s*\n(?=\s*@RequestMapping)", ""),
        "jsx": (r"(?m)^\s*@registered\s*\n(?=class\s+" + identifier + r"\b)", ""),
        "lua": (r"(?m)^---@deprecated\s*\n(?=function\s+" + identifier + r"\b)", ""),
        "powershell": (r"(?m)^\s*\[CmdletBinding\(\)\]\s*\n(?=\s*param\()", ""),
        "python": (r"(?m)^\s*@staticmethod\s*\n(?=\s*def\s+" + identifier + r"\s*\()", ""),
        "qml": (r"(?m)^\s*@Designer\s*\{\s*importance:\s*100\s*\}\s*\n(?=\s*property\s+bool\s+" + identifier + r"\b)", ""),
        "razor": (r"(?m)^\s*\[Parameter\]\s*\n(?=\s*public\s+string\s+" + identifier + r"\b)", ""),
        "ruby": (r"(it\(\"first\",\s*):slow(\))", r"\1\2"),
        "rust": (r"(?m)^\s*#\[cfg\(test\)\]\s*\n(?=\s*mod\s+" + identifier + r"\b)", ""),
        "scala": (r"@deprecated\(\"Use a replacement\",\s*\"1\.0\"\)\s*(?=def\s+" + identifier + r"\s*\()", ""),
        "swift": (r"(?m)^\s*@Test(?:\([^\n]*\))?[ \t]*(?:\n[ \t]*)?(?=func\s+" + identifier + r"\s*\()", ""),
        "tsx": (r"(?m)^\s*@registered\s*\n(?=class\s+" + identifier + r"\b)", ""),
        "vbnet": (r"(?m)^\s*<Obsolete>\s*\n(?=\s*Public\s+Function\s+" + identifier + r"\s*\()", ""),
        "vue": (r"(?m)^\s*@Component\s*\n(?=\s*class\s+" + identifier + r"\b)", ""),
        "zig": (r"(?m)\binline\s+(?=fn\s+" + identifier + r"\s*\()", ""),
    }
    selected = patterns.get(language)
    if selected is None:
        return None
    changed, count = re.subn(selected[0], selected[1], source, count=1)
    return changed if count == 1 else None


def additions(language: str, source: str, marked: bool) -> str | None:
    annotations = {
        "c": "[[nodiscard]] " if marked else "",
        "cpp": "    [[nodiscard]] " if marked else "    ",
        "dart": "  @override\n" if marked else "  ",
        "elixir": "  @spec export() :: t()\n" if marked else "",
        "fsharp": "    [<Obsolete>]\n    " if marked else "    ",
        "go": '`json:"fourth"`' if marked else "",
        "html": "  @observable " if marked else "  ",
        "jsx": "@registered\n" if marked else "",
        "lua": "---@deprecated\n" if marked else "",
        "python": "    @staticmethod\n    " if marked else "    ",
        "qml": "    @Designer { importance: 100 }\n    " if marked else "    ",
        "razor": "        [Parameter]\n        " if marked else "        ",
        "ruby": ", :slow" if marked else "",
        "scala": '@deprecated("Use a replacement", "1.0") ' if marked else "",
        "swift": "    @Test\n    " if marked else "    ",
        "tsx": "@registered\n" if marked else "",
        "vbnet": "    <Obsolete>\n    " if marked else "    ",
        "vue": "  @Component\n  " if marked else "  ",
        "zig": "inline " if marked else "",
    }
    annotation = annotations.get(language)
    if annotation is None:
        return None
    if language == "c":
        return source + f"\n{annotation}int Fourth(void) {{ return 4; }}\n"
    if language == "cpp":
        return source.replace("};", f"{annotation}int fourth() const {{ return 4; }}\n}};", 1)
    if language == "dart":
        base = source.replace("abstract class Base {", "abstract class Base {\n  int fourth();", 1)
        index = base.rfind("}")
        member = "  @override\n  int fourth() => 4;\n" if marked else "  int fourth() => 4;\n"
        return base[:index] + member + base[index:]
    if language == "elixir":
        return source.replace(
            "  def load, do: nil",
            f"  def load, do: nil\n\n{annotation}  def export, do: %__MODULE__{{}}",
            1,
        )
    if language == "fsharp":
        return source + f"\n{annotation}member _.Fourth() = 4\n"
    if language == "go":
        tag = f" {annotation}" if marked else ""
        return source.replace("}", f'\tFourth string{tag}\n}}', 1)
    if language == "html":
        return source.replace("}\n</script>", f"{annotation}fourth = 4;\n}}\n</script>", 1)
    if language == "jsx":
        return source + f"\n{annotation}class Fourth {{}}\n"
    if language == "lua":
        return source + f"\n{annotation}function Fourth()\n    return 4\nend\n"
    if language == "python":
        return source + f"{annotation}def fourth() -> int:\n        return 4\n"
    if language == "qml":
        index = source.rfind("}")
        return source[:index] + f"{annotation}property bool fourth: true\n" + source[index:]
    if language == "razor":
        return source.replace("    }\n}", f"{annotation}public string Fourth {{ get; set; }} = \"fourth\";\n    }}\n}}", 1)
    if language == "ruby":
        return source.replace("end\n", f'  it("fourth"{annotation}) {{ expect(4).to eq(4) }}\nend\n', 1)
    if language == "scala":
        return source.replace("}\n", f"  {annotation}def fourth(): Int = 4\n}}\n", 1)
    if language == "swift":
        index = source.rfind("}")
        return source[:index] + f"{annotation}func plainCase() {{}}\n" + source[index:]
    if language == "tsx":
        return source + f"\n{annotation}class Fourth {{}}\n"
    if language == "vbnet":
        return source.replace("End Class", f"{annotation}Public Function Fourth() As Integer\n        Return 4\n    End Function\nEnd Class", 1)
    if language == "vue":
        return source.replace("}\n</script>", f"{annotation}class Fourth {{}}\n}}\n</script>", 1)
    if language == "zig":
        return source + f"\n{annotation}fn fourth() i32 {{ return 4; }}\n"
    return None


def report(root: Path) -> dict:
    completed = command([str(CODE_KB), "check", "--root", str(root), "--base", "HEAD", "--json"], root)
    return json.loads(completed.stdout)


def prepare(name: str, relpath: str, contents: str) -> Path:
    path = CASES / name
    if path.parent != CASES or path.name in {"", ".", ".."} or ".." in Path(relpath).parts or Path(relpath).is_absolute():
        raise ValueError(f"invalid fixture path {name}/{relpath}")
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True)
    source = path / relpath
    source.parent.mkdir(parents=True, exist_ok=True)
    source.write_text(contents, encoding="utf-8")
    command(["git", "init", "-q"], path)
    command(["git", "config", "user.email", "coverage@example.invalid"], path)
    command(["git", "config", "user.name", "Coverage Probe"], path)
    command(["git", "add", relpath], path)
    command(["git", "commit", "-qm", "baseline"], path)
    command([str(CODE_KB), "scan", "--root", str(path), "--force", "--json"], path)
    return path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--julie-repo", type=Path)
    parser.add_argument("--code-kb", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    global CODE_KB
    if args.code_kb:
        CODE_KB = args.code_kb.resolve()
    repo = args.julie_repo or (Path(os.environ["JULIE_REPO"]) if os.environ.get("JULIE_REPO") else None)
    if repo is None:
        sys.path.insert(0, str(ROOT / "scripts"))
        import verification_coverage

        repo = verification_coverage.default_julie_repository(ROOT)
    global JULIE_ROOT
    JULIE_ROOT = repo.resolve() / "fixtures/extraction"
    coverage = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    groups = coverage["consumer_probe_plan"]["annotation_missing_convention"]["peer_groups_from_real_fixtures"]
    results = []
    addition_results = []
    for group in groups:
        language = group["language"]
        if language in ROUTE_LANGUAGES:
            results.append({"language": language, "status": "held_for_release_route_probe", "path": group["path"]})
            addition_results.append({
                "language": language,
                "status": "held_for_registration_probe",
                "reason": "The observed marker is an HTTP route annotation and is covered by the registration probe.",
            })
            continue
        if language == "swift":
            source_path = ROOT / "evals/change-verification/coverage/consumer-fixtures/swift/source.swift"
            source = source_path.read_text(encoding="utf-8")
            relpath = "swift/source.swift"
            target_name = "first"
            source_kind = "consumer_fixture"
        else:
            source_path = (
                ROOT / "evals/change-verification/coverage" / group["path"]
                if group["source_kind"] == "local_probe"
                else JULIE_ROOT / group["path"]
            )
            source = source_path.read_text(encoding="utf-8")
            relpath = group["path"]
            target_name = group["symbol_name"]
            source_kind = group["source_kind"]
        dropped = drop_marker(language, source, target_name)
        if dropped is None or dropped == source:
            raise ValueError(f"{language} marker mutation did not change {relpath}")
        path = prepare(f"{language}-loss", relpath, source)
        changed_file = path / relpath
        changed_file.write_text(dropped, encoding="utf-8")
        loss = report(path)
        findings = [finding for finding in loss["findings"] if finding["kind"] == "marker_removed"]
        expected = group["marked_peer_count"] / group["comparable_sibling_count"] >= (2 / 3)
        changed_file.write_text(source, encoding="utf-8")
        reset = report(path)
        matches = [finding["subject"].split(".")[-1] for finding in findings]
        results.append({
            "language": language,
            "path": relpath,
            "source_kind": source_kind,
            "loss_expected": "marker_removed" if expected else "no_marker_removed",
            "loss_observed": [finding["kind"] for finding in loss["findings"]],
            "marker_removed_subjects": [finding["subject"] for finding in findings],
            "reset_findings": [finding["kind"] for finding in reset["findings"]],
            "loss_cuts": loss["cuts"],
            "reset_cuts": reset["cuts"],
            "pass": (
                matches == ([target_name] if expected else [])
                and not reset["findings"]
                and not reset["cuts"]
                and not loss["cuts"]
            ),
        })

        if not group["unanimous"]:
            addition_results.append({
                "language": language,
                "path": relpath,
                "status": "not_applicable_no_unanimous_peers",
                "marked_peers": group["marked_peer_count"],
                "comparable_peers": group["comparable_sibling_count"],
                "reason": "The existing comparable group is not unanimous; it cannot justify a missing-marker finding.",
            })
        elif language not in ROUTE_LANGUAGES:
            path = prepare(f"{language}-addition", relpath, source)
            changed_file = path / relpath
            unmarked = additions(language, source, False)
            marked = additions(language, source, True)
            if None in (unmarked, marked) or len({unmarked, marked, source}) != 3:
                raise ValueError(f"{language} addition must produce two distinct changes to {relpath}")
            if language == "python":
                compile(unmarked, relpath, "exec")
                compile(marked, relpath, "exec")
            changed_file.write_text(unmarked, encoding="utf-8")
            missing = report(path)
            missing_findings = [finding for finding in missing["findings"] if finding["kind"] == "missing_convention"]
            changed_file.write_text(marked, encoding="utf-8")
            control = report(path)
            added_name = {"elixir": "export", "swift": "plaincase"}.get(language, "fourth")
            matches = [finding["subject"].split(".")[-1].lower() for finding in missing_findings]
            addition_results.append({
                "language": language,
                "path": relpath,
                "source_kind": source_kind,
                "missing_convention_subjects": [finding["subject"] for finding in missing_findings],
                "marked_control_findings": [finding["kind"] for finding in control["findings"]],
                "addition_cuts": missing["cuts"],
                "marked_control_cuts": control["cuts"],
                "pass": (
                    matches == [added_name]
                    and not control["findings"]
                    and not control["cuts"]
                    and not missing["cuts"]
                ),
            })

    with CODE_KB.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    output = {
        "candidate_sha256": digest,
        "annotation_marker_loss": results,
        "annotation_additions": addition_results,
    }
    output_path = args.output or (CASES / "results.json")
    output_path = output_path.resolve()
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")
    passed = sum(row.get("pass", False) for rows in output.values() if isinstance(rows, list) for row in rows)
    checked = sum("pass" in row for rows in output.values() if isinstance(rows, list) for row in rows)
    print(json.dumps({
        "candidate_sha256": output["candidate_sha256"],
        "passed": passed,
        "checked": checked,
        "marker_loss_counts": {
            "detected": sum(row.get("loss_observed") == ["marker_removed"] for row in results),
            "expected_silence": sum(row.get("loss_expected") == "no_marker_removed" for row in results),
            "held": sum(row.get("status") == "held_for_release_route_probe" for row in results),
        },
        "addition_status_counts": {
            status: sum(row.get("status", "passed" if row.get("pass") else "failed") == status for row in addition_results)
            for status in sorted({row.get("status", "passed" if row.get("pass") else "failed") for row in addition_results})
        },
        "annotation_additions": addition_results,
    }, indent=2))
    return 0 if passed == checked else 1


if __name__ == "__main__":
    raise SystemExit(main())
