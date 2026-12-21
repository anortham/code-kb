"""Run allowlisted test commands and normalize their case inventories."""

from __future__ import annotations

import glob
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import time
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any

RUNNERS = {"pytest", "node", "go", "dotnet"}
TIMEOUT_SECONDS = 600


@dataclass(frozen=True)
class Command:
    runner: str
    argv: tuple[str, ...]
    cwd: str
    scope: str
    target: str | None = None
    pattern: str | None = None


def run_inventory(
    root: Path, case: dict[str, Any], command: str | None = None
) -> dict[str, Any]:
    """Run one supported test command and return its independently reported test cases."""
    root = Path(root).resolve()
    if not root.is_dir():
        raise ValueError(f"test root is not a directory: {root}")
    expected_runner = case.get("runner")
    if expected_runner not in RUNNERS:
        raise ValueError(f"unsupported case runner: {expected_runner!r}")

    if command is None:
        words = _full_command(case)
        parsed = _parse_command(words, expected_runner)
    else:
        parsed = _parse_command(_split_command(command), expected_runner)

    cwd = _resolve_cwd(root, parsed.cwd)
    _validate_dotnet_scope(case, parsed)

    with tempfile.TemporaryDirectory(prefix="code-kb-precision-") as temporary:
        temporary_root = Path(temporary)
        argv = _instrumented_argv(parsed, case, temporary_root, cwd)
        started = time.perf_counter()
        completed = subprocess.run(
            argv,
            cwd=cwd,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=TIMEOUT_SECONDS,
            check=False,
        )
        seconds = time.perf_counter() - started

        if parsed.runner == "pytest":
            junit = temporary_root / "pytest.xml"
            cases = (
                _read_junit(junit, root, parsed.cwd, case, "pytest")
                if junit.is_file()
                else []
            )
        elif parsed.runner == "node":
            cases = _read_junit_text(completed.stdout, root, parsed.cwd, case, "node")
        elif parsed.runner == "go":
            cases = _read_go(completed.stdout, root, parsed.cwd)
        else:
            cases = _read_trx(temporary_root, root, case, parsed)

    return {
        "exit": completed.returncode,
        "cases": cases,
        "seconds": seconds,
        "argv": argv,
    }


def intended_ids(
    command: str, case: dict[str, Any], inventory: list[dict[str, Any]]
) -> list[str]:
    """Resolve a generated command to its unique method in a complete inventory."""
    runner_name = case.get("runner")
    if runner_name not in RUNNERS:
        raise ValueError(f"unsupported case runner: {runner_name!r}")
    parsed = _parse_command(_split_command(command), runner_name)
    if parsed.runner == "pytest" and Path(parsed.argv[0]).name.lower() not in {
        "pytest",
        "pytest.exe",
    }:
        raise ValueError("pytest suggestions must use the code-kb pytest command form")
    if parsed.runner == "dotnet" and any(
        token in {"--logger", "--results-directory"} for token in parsed.argv
    ):
        raise ValueError("test suggestions cannot choose dotnet output options")
    _validate_dotnet_scope(case, parsed)
    rows = _validate_inventory(inventory)

    if parsed.scope != "method":
        raise ValueError("broad command has no method-level identity")
    candidates = [row for row in rows if _matches_command(row, case, parsed)]
    if not candidates:
        raise ValueError("command has no membership in the eligible test inventory")
    identities = {_method_identity(row, runner_name) for row in candidates}
    if len(identities) != 1:
        raise ValueError(
            "command is ambiguous across multiple project, target, or method identities"
        )
    return [row["id"] for row in candidates]


def _full_command(case: dict[str, Any]) -> list[str]:
    runner_name = case["runner"]
    if runner_name == "pytest":
        return ["pytest"]
    if runner_name == "go":
        return ["go", "test", "./..."]
    if runner_name == "node":
        return ["node", "--test"]
    project = case.get("project")
    return [
        "dotnet",
        "test",
        *([_safe_relative(project, "project")] if project else []),
    ]


def _split_command(command: str) -> list[str]:
    if not isinstance(command, str) or not command.strip():
        raise ValueError("test command must be a non-empty string")
    try:
        words = shlex.split(command, posix=True)
    except ValueError as error:
        raise ValueError(f"invalid test command quoting: {error}") from error
    if not words:
        raise ValueError("test command is empty")
    return words


def _parse_command(words: list[str], expected_runner: str) -> Command:
    if not words:
        raise ValueError("test command is empty")
    cwd = "."
    if words[0] == "cd":
        if len(words) < 4 or words[2] != "&&":
            raise ValueError(
                "only a single relative `cd path && command` prefix is allowed"
            )
        cwd = _safe_relative(words[1], "command directory")
        words = words[3:]
    if not words or any(
        token in {"&&", "||", ";", "|", "&", ">", "<"} for token in words
    ):
        raise ValueError("shell syntax is not allowed in test commands")
    if any("\x00" in token for token in words):
        raise ValueError("NUL bytes are not allowed in test commands")
    if "/" in words[0] or "\\" in words[0]:
        raise ValueError("test command executable must be an allowlisted name")

    executable = Path(words[0]).name.lower()
    prefix: list[str]
    if executable in {"pytest", "pytest.exe"}:
        runner_name = "pytest"
        prefix = [words[0]]
        tail = words[1:]
    elif executable in {"python", "python3", "python.exe", "python3.exe"} and words[
        1:3
    ] == ["-m", "pytest"]:
        runner_name = "pytest"
        prefix = words[:3]
        tail = words[3:]
    elif executable in {"go", "go.exe"} and len(words) >= 2 and words[1] == "test":
        runner_name = "go"
        prefix = words[:2]
        tail = words[2:]
    elif executable in {"node", "node.exe"}:
        runner_name = "node"
        prefix = [words[0]]
        tail = words[1:]
    elif (
        executable in {"dotnet", "dotnet.exe"}
        and len(words) >= 2
        and words[1] == "test"
    ):
        runner_name = "dotnet"
        prefix = words[:2]
        tail = words[2:]
    else:
        raise ValueError("unsupported test command executable or runner")
    if runner_name != expected_runner:
        raise ValueError(
            f"test command runner {runner_name} does not match case runner {expected_runner}"
        )

    if runner_name == "pytest":
        scope, target = _parse_pytest(tail)
        return Command(runner_name, tuple(prefix + tail), cwd, scope, target)
    if runner_name == "go":
        scope, target, pattern = _parse_go(tail)
        return Command(runner_name, tuple(prefix + tail), cwd, scope, target, pattern)
    if runner_name == "node":
        scope, target, pattern, normalized_tail = _parse_node(tail)
        return Command(
            runner_name, tuple(prefix + normalized_tail), cwd, scope, target, pattern
        )
    scope, target, pattern = _parse_dotnet(tail)
    return Command(runner_name, tuple(prefix + tail), cwd, scope, target, pattern)


def _parse_pytest(tail: list[str]) -> tuple[str, str | None]:
    paths = []
    for token in tail:
        if token in {"-q", "--quiet", "-v", "--verbose"}:
            continue
        if token.startswith("-"):
            raise ValueError(f"unsupported pytest option: {token}")
        paths.append(token)
    if len(paths) > 1:
        raise ValueError("pytest command must select at most one file or node")
    if not paths:
        return "all", None
    target = paths[0].replace("\\", "/")
    if "::" not in target:
        _safe_relative(target, "pytest target")
        return "file", target
    file_part, *nodes = target.split("::")
    _safe_relative(file_part, "pytest target")
    if len(nodes) < 1 or not nodes[-1]:
        raise ValueError("pytest node id must end in a test method")
    return "method", target


def _parse_go(tail: list[str]) -> tuple[str, str | None, str | None]:
    package = None
    pattern = None
    at = 0
    while at < len(tail):
        token = tail[at]
        if token == "-json":
            at += 1
        elif token == "-run":
            if pattern is not None or at + 1 >= len(tail):
                raise ValueError("go test accepts one -run pattern")
            pattern = tail[at + 1]
            at += 2
        elif token.startswith("-"):
            raise ValueError(f"unsupported go test option: {token}")
        elif package is None:
            package = token
            at += 1
        else:
            raise ValueError("go test command has more than one package argument")
    if package is None:
        package = "."
    if not _go_package_pattern.fullmatch(package):
        raise ValueError("unsupported go package selector")
    if pattern is None:
        return ("package" if package != "./..." else "all"), package, None
    _validate_go_pattern(pattern)
    if package == "./...":
        return "broad-filter", package, pattern
    return "method", package, pattern


_go_package_pattern = re.compile(
    r"(?:\.|\.\./[A-Za-z0-9_./-]+|\./[A-Za-z0-9_./-]+|[A-Za-z0-9_./-]+)\Z"
)
_go_name_pattern = re.compile(r"\^([A-Za-z_][A-Za-z0-9_]*)\$\Z")


def _validate_go_pattern(pattern: str) -> None:
    if not _go_name_pattern.fullmatch(pattern):
        raise ValueError("go -run must be an anchored literal test method")


def _parse_node(tail: list[str]) -> tuple[str, str | None, str | None, list[str]]:
    pattern = None
    at = 0
    if tail and tail[0] == "--test-name-pattern":
        if len(tail) < 3:
            raise ValueError("node test-name-pattern needs a pattern and test file")
        pattern = tail[1]
        at = 2
    elif tail and tail[0].startswith("--test-name-pattern="):
        raise ValueError("node selector must use a separate pattern argument")
    elif tail and tail[0] == "--test":
        at = 1
    else:
        raise ValueError("node commands must use --test or --test-name-pattern")
    if at < len(tail) and tail[at] == "--test":
        at += 1
    paths = tail[at:]
    if any(path.startswith("-") for path in paths):
        raise ValueError("unsupported node test option")
    if pattern is None:
        for path in paths:
            if path != ".":
                _safe_relative(path, "node test target", allow_glob=True)
        return ("files" if paths else "all"), None, None, tail
    if not paths:
        raise ValueError("node method selector needs a test file")
    if len(paths) != 1:
        raise ValueError("node method selector must name exactly one test file")
    target = _safe_relative(paths[0], "node test target")
    if not _anchored_pattern(pattern):
        return "broad-filter", target, pattern, tail
    return "method", target, pattern, tail


def _parse_dotnet(tail: list[str]) -> tuple[str, str | None, str | None]:
    project = None
    pattern = None
    at = 0
    while at < len(tail):
        token = tail[at]
        if token == "--filter":
            if pattern is not None or at + 1 >= len(tail):
                raise ValueError("dotnet test accepts one --filter")
            expression = tail[at + 1]
            prefix = "FullyQualifiedName~"
            filter_name = (
                expression[len(prefix) :] if expression.startswith(prefix) else ""
            )
            if "." not in filter_name or not _dotnet_name.fullmatch(filter_name):
                raise ValueError(
                    "only a FullyQualifiedName substring filter is supported"
                )
            pattern = filter_name
            at += 2
        elif token in {"--logger", "--results-directory"}:
            raise ValueError(f"caller-supplied dotnet {token} is not allowed")
        elif token.startswith("-"):
            raise ValueError(f"unsupported dotnet test option: {token}")
        elif project is None and token.lower().endswith(
            (".csproj", ".fsproj", ".vbproj", ".sln", ".slnx")
        ):
            project = _safe_relative(token, "dotnet project")
            at += 1
        else:
            raise ValueError("unsupported dotnet test argument")
    if pattern is None:
        return ("project" if project else "all"), project, None
    return "method", project, pattern


_dotnet_name = re.compile(r"[\w.$+`<>\-]+(?:\.[\w.$+`<>\-]+)*\Z", re.UNICODE)


def _anchored_pattern(pattern: str) -> bool:
    if not pattern.startswith("^") or not pattern.endswith("$") or len(pattern) < 2:
        return False
    body = pattern[1:-1]
    if not body:
        return False
    at = 0
    while at < len(body):
        if body.startswith(".*", at):
            at += 2
        elif body.startswith("%%?", at):
            at += 3
        elif body[at] == "\\":
            if at + 1 >= len(body):
                return False
            escaped = body[at + 1]
            if escaped in "\\^$.*+?()[]{}|" or escaped in "nrt":
                at += 2
            elif escaped == "x" and re.match(r"[0-9a-fA-F]{2}", body[at + 2 : at + 4]):
                at += 4
            elif escaped == "u" and re.match(r"[0-9a-fA-F]{4}", body[at + 2 : at + 6]):
                at += 6
            else:
                return False
        elif body[at] in "^$*+?()[]{}|.":
            return False
        else:
            at += 1
    return True


def _instrumented_argv(
    command: Command, case: dict[str, Any], temporary: Path, cwd: Path
) -> list[str]:
    argv = list(command.argv)
    if command.runner == "pytest":
        python = os.environ.get("CODE_KB_PYTHON")
        if python:
            if Path(argv[0]).name.lower().startswith("pytest"):
                argv = [python, "-m", "pytest", *argv[1:]]
            elif (
                len(argv) >= 3
                and Path(argv[0]).name.lower().startswith("python")
                and argv[1:3] == ["-m", "pytest"]
            ):
                argv[0] = python
        else:
            executable = shutil.which("pytest")
            if executable and Path(argv[0]).name.lower() == "pytest":
                argv[0] = executable
        argv.append(f"--junitxml={temporary / 'pytest.xml'}")
    elif command.runner == "node":
        argv = _expand_node_globs(argv, cwd)
        argv.insert(1, "--test-reporter=junit")
    elif command.runner == "go":
        if "-json" not in argv:
            argv.insert(2, "-json")
    else:
        if "--logger" not in argv:
            argv.extend(["--logger", "trx"])
        argv.extend(["--results-directory", str(temporary)])
    return argv


def _expand_node_globs(argv: list[str], cwd: Path) -> list[str]:
    expanded = []
    pattern_value = False
    for token in argv:
        if pattern_value:
            expanded.append(token)
            pattern_value = False
        elif token == "--test-name-pattern":
            expanded.append(token)
            pattern_value = True
        elif any(character in token for character in "*?["):
            matches = sorted(glob.glob(str(cwd / token)))
            if not matches:
                raise ValueError(f"node test path pattern matched no files: {token}")
            expanded.extend(
                Path(match).relative_to(cwd).as_posix() for match in matches
            )
        else:
            expanded.append(token)
    return expanded


def _resolve_cwd(root: Path, relative: str) -> Path:
    candidate = (root / relative).resolve()
    if not candidate.is_relative_to(root):
        raise ValueError("command directory escapes the test root")
    return candidate


def _safe_relative(value: str, label: str, allow_glob: bool = False) -> str:
    normalized = value.replace("\\", "/")
    path = PurePosixPath(normalized)
    if (
        not normalized
        or path.is_absolute()
        or re.match(r"^[A-Za-z]:", normalized)
        or ".." in path.parts
    ):
        raise ValueError(f"{label} must be a safe relative path")
    if not allow_glob and any(character in normalized for character in "*?["):
        raise ValueError(f"{label} cannot contain a glob")
    return path.as_posix()


def _validate_dotnet_scope(case: dict[str, Any], command: Command) -> None:
    if command.runner != "dotnet" or not case.get("project"):
        return
    expected = _safe_relative(str(case["project"]), "case project")
    if command.target:
        actual = _join_relative(command.cwd, command.target)
        if actual != expected:
            raise ValueError(
                f"dotnet command project {actual} does not match expected project {expected}"
            )
    elif _join_relative(command.cwd, ".") != _parent_path(expected):
        raise ValueError(
            f"dotnet command directory does not select expected project {expected}"
        )


def _matches_command(
    row: dict[str, Any], case: dict[str, Any], command: Command
) -> bool:
    if command.runner == "pytest":
        return _matches_pytest(row, command)
    if command.runner == "go":
        return _matches_go(row, command)
    if command.runner == "node":
        return _matches_node(row, command)
    return _matches_dotnet(row, case, command)


def _matches_pytest(row: dict[str, Any], command: Command) -> bool:
    if not command.target:
        return False
    wanted = command.target.replace("\\", "/").split("::")
    actual = row["id"].split("::")
    if len(actual) < 3 or len(wanted) < 2:
        return False
    if actual[1] != _join_relative(command.cwd, wanted[0]):
        return False
    selected_nodes = wanted[1:]
    actual_nodes = actual[2:]
    if len(actual_nodes) != len(selected_nodes):
        return False
    for selected, actual_node in zip(selected_nodes[:-1], actual_nodes[:-1]):
        if selected != actual_node:
            return False
    method, parameter = _split_pytest_parameter(selected_nodes[-1])
    return (
        row["method"] == method and actual_nodes[-1] == selected_nodes[-1]
        if parameter is not None
        else row["method"] == method
    )


def _matches_go(row: dict[str, Any], command: Command) -> bool:
    if not command.target or not command.pattern:
        return False
    expected_package = _join_relative(command.cwd, command.target)
    parts = row["id"].split("::")
    if len(parts) < 3 or parts[1] != expected_package:
        return False
    match = _go_name_pattern.fullmatch(command.pattern)
    return bool(match and row["method"] == match.group(1))


def _matches_node(row: dict[str, Any], command: Command) -> bool:
    if not command.target or not command.pattern:
        return False
    target = _join_relative(command.cwd, command.target)
    parts = row["id"].split("::")
    if len(parts) < 3 or parts[1] != target:
        return False
    try:
        return bool(re.fullmatch(command.pattern[1:-1], row["method"]))
    except re.error:
        return False


def _matches_dotnet(
    row: dict[str, Any], case: dict[str, Any], command: Command
) -> bool:
    parts = row["id"].split("::")
    if len(parts) < 3:
        return False
    project = parts[0]
    if case.get("project") and project != _safe_relative(
        str(case["project"]), "case project"
    ):
        return False
    if command.target:
        actual_project = _join_relative(command.cwd, command.target)
        if project != actual_project:
            return False
    owner = parts[-2]
    full_name = f"{owner}.{row['method']}"
    return str(command.pattern) in full_name


def _read_junit(
    path: Path, root: Path, cwd: str, case: dict[str, Any], runner_name: str
) -> list[dict[str, str]]:
    try:
        document = ET.parse(path).getroot()
    except ET.ParseError as error:
        raise RuntimeError(f"pytest wrote invalid JUnit XML: {error}") from error
    return _junit_cases(document, root, cwd, case, runner_name)


def _read_junit_text(
    text: str, root: Path, cwd: str, case: dict[str, Any], runner_name: str
) -> list[dict[str, str]]:
    try:
        document = ET.fromstring(text)
    except ET.ParseError as error:
        raise RuntimeError(f"{runner_name} did not write JUnit XML: {error}") from error
    return _junit_cases(document, root, cwd, case, runner_name)


def _junit_cases(
    document: ET.Element, root: Path, cwd: str, case: dict[str, Any], runner_name: str
) -> list[dict[str, str]]:
    rows = []
    project = _project_label(case)
    for element in document.iter():
        if _local_name(element.tag) != "testcase":
            continue
        display_name = element.attrib.get("name", "")
        if not display_name:
            raise RuntimeError(f"{runner_name} JUnit testcase has no name")
        file_path = element.attrib.get("file", "")
        classname = element.attrib.get("classname", "")
        if file_path:
            target = _junit_file(root, cwd, file_path)
            owners = (
                _pytest_owners(classname, target)
                if runner_name == "pytest"
                else ([classname] if classname else [])
            )
        elif runner_name == "pytest":
            target, owners = _pytest_module_target(root, classname, case)
        else:
            target = classname or "unknown"
            owners = [classname] if classname else []
        method = _method_name(display_name, runner_name)
        outcome = _junit_outcome(element)
        identifier = "::".join([project, target, *owners, display_name])
        rows.append({"id": identifier, "method": method, "outcome": outcome})
    return rows


def _junit_file(root: Path, cwd: str, value: str) -> str:
    path = Path(value)
    if path.is_absolute():
        resolved = path.resolve()
        if resolved.is_relative_to(root):
            return resolved.relative_to(root).as_posix()
        return path.name
    relative = _safe_relative(value, "reported test file")
    return _join_relative(cwd, relative)


def _pytest_owners(classname: str, target: str) -> list[str]:
    module = PurePosixPath(target).with_suffix("").as_posix().replace("/", ".")
    module = module.removesuffix(".__init__")
    if classname == module:
        return []
    if classname.startswith(module + "."):
        remainder = classname[len(module) + 1 :]
        return [part for part in remainder.split(".") if part]
    return [part for part in classname.split(".") if part]


def _pytest_module_target(
    root: Path, classname: str, case: dict[str, Any]
) -> tuple[str, list[str]]:
    parts = classname.split(".")
    for boundary in range(len(parts), 0, -1):
        stem = "/".join(parts[:boundary])
        for suffix in (".py", "/__init__.py"):
            candidate = root / f"{stem}{suffix}"
            if candidate.is_file():
                return candidate.relative_to(root).as_posix(), parts[boundary:]
    test_path = case.get("test_path")
    if isinstance(test_path, str):
        candidate = _safe_relative(test_path, "case test path")
        module = PurePosixPath(candidate).with_suffix("").as_posix().replace("/", ".")
        if classname == module:
            return candidate, []
        if classname.startswith(module + "."):
            return candidate, classname[len(module) + 1 :].split(".")
    return classname.replace(".", "/") + ".py", []


def _junit_outcome(element: ET.Element) -> str:
    child_names = {_local_name(child.tag) for child in element}
    if "failure" in child_names or "error" in child_names:
        return "failed"
    if "skipped" in child_names:
        return "skipped"
    return "passed"


def _read_go(text: str, root: Path, cwd: str) -> list[dict[str, str]]:
    rows = []
    module = _go_module(root)
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            event = json.loads(line)
        except json.JSONDecodeError as error:
            raise RuntimeError(f"go test emitted invalid JSON: {error}") from error
        test = event.get("Test")
        action = event.get("Action")
        package = event.get("Package")
        if (
            not isinstance(test, str)
            or action not in {"pass", "fail", "skip"}
            or not isinstance(package, str)
        ):
            continue
        outcome = {
            "pass": "passed",
            "fail": "failed",
            "skip": "skipped",
        }[action]

        target = _go_relative_package(package, module)
        method = test.split("/", 1)[0]
        rows.append(
            {"id": f".::{target}::{test}", "method": method, "outcome": outcome}
        )
    return rows


def _go_module(root: Path) -> str | None:
    manifest = root / "go.mod"
    if not manifest.is_file():
        return None
    for line in manifest.read_text(encoding="utf-8", errors="replace").splitlines():
        match = re.match(r"\s*module\s+([^\s]+)", line)
        if match:
            return match.group(1)
    return None


def _go_relative_package(package: str, module: str | None) -> str:
    if module and package == module:
        return "."
    if module and package.startswith(module + "/"):
        return package[len(module) + 1 :]
    return package


def _read_trx(
    directory: Path, root: Path, case: dict[str, Any], command: Command
) -> list[dict[str, str]]:
    files = sorted(directory.rglob("*.trx"))
    if not files:
        return []
    rows = []
    for path in files:
        try:
            document = ET.parse(path).getroot()
        except ET.ParseError as error:
            raise RuntimeError(f"dotnet test wrote invalid TRX XML: {error}") from error
        definitions = _trx_definitions(document)
        for element in document.iter():
            if _local_name(element.tag) != "UnitTestResult":
                continue
            test_id = element.attrib.get("testId", "")
            definition = definitions.get(test_id, {})
            method = definition.get("method")
            owner = definition.get("owner")
            display_name = element.attrib.get("testName", "")
            if not method and display_name:
                method = display_name.rsplit(".", 1)[-1].split("(", 1)[0]
            if not owner and method and display_name:
                owner = display_name[: display_name.rfind("." + method)]
            if not method or not owner:
                raise RuntimeError(
                    "dotnet TRX result has no fully qualified test method"
                )
            project = _trx_project(root, case, command, definition.get("codebase"))
            suffix = _trx_parameter_suffix(display_name, owner, method)
            outcome = _trx_outcome(element.attrib.get("outcome", ""))
            rows.append(
                {
                    "id": f"{project}::{owner}::{method}{suffix}",
                    "method": method,
                    "outcome": outcome,
                }
            )
    return rows


def _trx_definitions(document: ET.Element) -> dict[str, dict[str, str]]:
    definitions = {}
    for element in document.iter():
        if _local_name(element.tag) != "UnitTest":
            continue
        test_id = element.attrib.get("id", "")
        for child in element.iter():
            if _local_name(child.tag) == "TestMethod":
                definitions[test_id] = {
                    "method": child.attrib.get("name", ""),
                    "owner": child.attrib.get("className", ""),
                    "codebase": child.attrib.get("codeBase", ""),
                }
                break
    return definitions


def _trx_project(
    root: Path, case: dict[str, Any], command: Command, codebase: str | None
) -> str:
    if command.target:
        return _join_relative(command.cwd, command.target)
    if codebase:
        assembly = Path(codebase).resolve()
        projects = sorted(
            root.rglob("*.csproj"), key=lambda item: len(item.parts), reverse=True
        )
        for project in projects:
            if assembly.is_relative_to(project.parent.resolve()):
                return project.relative_to(root).as_posix()
    if case.get("project"):
        return _safe_relative(str(case["project"]), "case project")
    return "."


def _trx_parameter_suffix(display: str, owner: str, method: str) -> str:
    prefix = f"{owner}.{method}"
    if display.startswith(prefix):
        return display[len(prefix) :].strip()
    return ""


def _trx_outcome(value: str) -> str:
    folded = value.casefold()
    if folded in {"passed", "pass"}:
        return "passed"
    if folded in {"failed", "error", "timeout"}:
        return "failed"
    if folded in {"notexecuted", "skipped", "aborted"}:
        return "skipped"
    raise RuntimeError(f"unknown dotnet test outcome: {value}")


def _method_name(display_name: str, runner_name: str) -> str:
    if runner_name == "pytest":
        return display_name.split("[", 1)[0]
    return display_name


def _split_pytest_parameter(name: str) -> tuple[str, str | None]:
    if "[" not in name or not name.endswith("]"):
        return name, None
    return name[: name.index("[")], name[name.index("[") + 1 : -1]


def _project_label(case: dict[str, Any]) -> str:
    project = case.get("project")
    return _safe_relative(str(project), "case project") if project else "."


def _join_relative(directory: str, value: str) -> str:
    left = PurePosixPath("." if directory == "." else directory)
    right = PurePosixPath(value.replace("\\", "/"))
    joined = (
        PurePosixPath(".")
        if value in {".", "./"} and directory == "."
        else left / right
    )
    normalized = PurePosixPath(".") if str(joined) == "" else joined
    return normalized.as_posix()


def _parent_path(value: str) -> str:
    parent = PurePosixPath(value).parent
    return parent.as_posix()


def _method_identity(row: dict[str, Any], runner_name: str) -> tuple[str, ...]:
    parts = tuple(row["id"].split("::"))
    method = row["method"]
    if runner_name == "go" and len(parts) >= 3:
        return (*parts[:-1], method)
    return (*parts[:-1], method)


def _validate_inventory(inventory: list[dict[str, Any]]) -> list[dict[str, str]]:
    if not isinstance(inventory, list):
        raise TypeError("test inventory must be a list")
    rows = []
    seen = set()
    for item in inventory:
        if not isinstance(item, dict):
            raise TypeError("test inventory entries must be objects")
        identifier = item.get("id")
        method = item.get("method")
        outcome = item.get("outcome")
        if (
            not isinstance(identifier, str)
            or not identifier
            or not isinstance(method, str)
            or not method
        ):
            raise ValueError("test inventory entries need id and method strings")
        if outcome not in {"passed", "failed", "skipped"}:
            raise ValueError(f"invalid test outcome for {identifier}")
        if identifier in seen:
            raise ValueError(f"duplicate test inventory id: {identifier}")
        seen.add(identifier)
        rows.append({"id": identifier, "method": method, "outcome": outcome})
    return rows


def _local_name(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]
