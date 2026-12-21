import os
import shutil
import tempfile
import unittest
from pathlib import Path

import precision_runner as runner


def observation(identifier, method, outcome="passed"):
    return {"id": identifier, "method": method, "outcome": outcome}


class PrecisionRunnerTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_pytest_filter_includes_parameters_for_one_method_only(self):
        case = {"runner": "pytest", "test_path": "tests/test_contract.py"}
        inventory = [
            observation(".::tests/test_contract.py::test_price[low]", "test_price"),
            observation(".::tests/test_contract.py::test_price[high]", "test_price"),
            observation(".::tests/test_contract.py::test_tax", "test_tax"),
            observation(".::tests/test_other.py::test_price", "test_price"),
        ]

        self.assertEqual(
            runner.intended_ids(
                "pytest tests/test_contract.py::test_price", case, inventory
            ),
            [
                ".::tests/test_contract.py::test_price[low]",
                ".::tests/test_contract.py::test_price[high]",
            ],
        )

    def test_dotnet_filter_rejects_method_name_collision(self):
        case = {"runner": "dotnet", "project": "ContractTests.csproj"}
        inventory = [
            observation(
                "ContractTests.csproj::Demo.Tests.PriceTests::Check(2)", "Check"
            ),
            observation(
                "ContractTests.csproj::Demo.Tests.PriceTests::CheckMore", "CheckMore"
            ),
        ]

        with self.assertRaisesRegex(ValueError, "ambiguous"):
            runner.intended_ids(
                'dotnet test ContractTests.csproj --filter "FullyQualifiedName~PriceTests.Check"',
                case,
                inventory,
            )

    def test_go_filter_checks_package_and_exact_test_name(self):
        (self.root / "go.mod").write_text(
            "module example.test/shop\n\ngo 1.22\n", encoding="utf-8"
        )
        case = {"runner": "go"}
        inventory = [
            observation(".::api::TestCreate", "TestCreate", "failed"),
            observation(".::api::TestCreate/subcase", "TestCreate"),
            observation(".::other::TestCreate", "TestCreate"),
        ]

        self.assertEqual(
            runner.intended_ids("go test ./api -run '^TestCreate$'", case, inventory),
            [
                ".::api::TestCreate",
                ".::api::TestCreate/subcase",
            ],
        )

    def test_node_pattern_rejects_unanchored_and_ambiguous_methods(self):
        case = {"runner": "node"}
        inventory = [
            observation(".::tests/a.test.js::first suite::case", "case"),
            observation(".::tests/a.test.js::second suite::case", "case"),
        ]

        with self.assertRaisesRegex(ValueError, "ambiguous"):
            runner.intended_ids(
                'node --test-name-pattern "^case$" tests/a.test.js', case, inventory
            )
        with self.assertRaisesRegex(ValueError, "broad"):
            runner.intended_ids(
                "node --test-name-pattern case tests/a.test.js", case, inventory
            )
        literal = [
            observation(".::tests/a.test.js::suite::before & after", "before & after")
        ]
        self.assertEqual(
            runner.intended_ids(
                'node --test-name-pattern "^before & after$" tests/a.test.js',
                case,
                literal,
            ),
            [".::tests/a.test.js::suite::before & after"],
        )

    def test_rejects_shell_and_unsupported_commands(self):
        case = {"runner": "pytest"}
        inventory = [observation(".::tests/test_contract.py::test_price", "test_price")]

        for command in (
            "pytest tests/test_contract.py::test_price && rm -rf .",
            "pytest tests/test_contract.py::test_price; touch marker",
            "python -c 'raise SystemExit(1)'",
            "python -m pytest tests/test_contract.py::test_price",
            "pytest tests/test_contract.py",
            "/tmp/pytest tests/test_contract.py::test_price",
        ):
            with self.subTest(command=command), self.assertRaises(ValueError):
                runner.intended_ids(command, case, inventory)

    def test_rejects_a_dotnet_command_for_another_project(self):
        case = {"runner": "dotnet", "project": "ContractTests.csproj"}
        inventory = [
            observation("ContractTests.csproj::Demo.Tests.PriceTests::Check", "Check")
        ]

        with self.assertRaisesRegex(ValueError, "project"):
            runner.intended_ids(
                'dotnet test OtherTests.csproj --filter "FullyQualifiedName~PriceTests.Check"',
                case,
                inventory,
            )

    def test_rejects_caller_dotnet_output_options(self):
        case = {"runner": "dotnet", "project": "ContractTests.csproj"}
        inventory = [
            observation("ContractTests.csproj::Demo.Tests.PriceTests::Check", "Check")
        ]

        for option in (
            '--logger "trx;LogFileName=outside.trx"',
            "--results-directory ../../outside",
        ):
            command = f'dotnet test ContractTests.csproj --filter "FullyQualifiedName~PriceTests.Check" {option}'
            with self.subTest(option=option), self.assertRaises(ValueError):
                runner.intended_ids(command, case, inventory)
            with self.subTest(run_option=option), self.assertRaises(ValueError):
                runner.run_inventory(
                    self.root, case, f"dotnet test ContractTests.csproj {option}"
                )

    @unittest.skipUnless(
        os.environ.get("CODE_KB_PYTHON"),
        "CODE_KB_PYTHON points to a pytest environment",
    )
    def test_runs_full_pytest_inventory_with_parameter_ids(self):
        (self.root / "tests").mkdir()
        (self.root / "pytest.ini").write_text("[pytest]\n", encoding="utf-8")
        (self.root / "tests/test_contract.py").write_text(
            "import pytest\n"
            "@pytest.mark.parametrize('value', [2, 3])\n"
            "def test_price(value):\n"
            "    assert value > 0\n"
            "def test_tax():\n"
            "    assert 5 > 0\n",
            encoding="utf-8",
        )

        case = {"id": "EX01", "runner": "pytest", "test_path": "tests/test_contract.py"}
        result = runner.run_inventory(self.root, case)

        self.assertEqual(result["exit"], 0)
        self.assertEqual(
            {row["method"] for row in result["cases"]}, {"test_price", "test_tax"}
        )
        self.assertEqual(len(result["cases"]), 3)
        self.assertTrue(
            all(
                row["id"].startswith(".::tests/test_contract.py::")
                for row in result["cases"]
            )
        )
        self.assertEqual(
            runner.intended_ids(
                "pytest tests/test_contract.py::test_price", case, result["cases"]
            ),
            [row["id"] for row in result["cases"] if row["method"] == "test_price"],
        )
        self.assertGreaterEqual(result["seconds"], 0)
        self.assertTrue(result["argv"])

    @unittest.skipUnless(shutil.which("node"), "node is not installed")
    def test_runs_filtered_node_test_with_junit_reporter(self):
        test_file = self.root / "tests/example.test.js"
        test_file.parent.mkdir()
        test_file.write_text(
            "const test = require('node:test');\n"
            "test('selected case', () => {});\n"
            "test('other case', () => {});\n",
            encoding="utf-8",
        )
        case = {"id": "EX02", "runner": "node"}

        full = runner.run_inventory(self.root, case, "node --test tests/*.test.js")
        selected = runner.intended_ids(
            'node --test-name-pattern "^selected case$" tests/example.test.js',
            case,
            full["cases"],
        )
        focused = runner.run_inventory(
            self.root,
            case,
            'node --test-name-pattern "^selected case$" tests/example.test.js',
        )

        self.assertEqual(full["exit"], 0)
        self.assertEqual(len(full["cases"]), 2)
        self.assertEqual(len(selected), 1)
        self.assertEqual(focused["exit"], 0)
        self.assertEqual([row["id"] for row in focused["cases"]], selected)
        self.assertIn("--test-reporter=junit", focused["argv"])

    @unittest.skipUnless(shutil.which("go"), "go is not installed")
    def test_runs_filtered_go_test_and_maps_package_membership(self):
        (self.root / "go.mod").write_text(
            "module example.test/shop\n\ngo 1.22\n", encoding="utf-8"
        )
        package = self.root / "api"
        package.mkdir()
        (package / "api_test.go").write_text(
            'package api\nimport "testing"\n'
            "func TestCreate(t *testing.T) {}\n"
            "func TestOther(t *testing.T) {}\n",
            encoding="utf-8",
        )
        case = {"id": "EX03", "runner": "go"}

        full = runner.run_inventory(self.root, case)
        selected = runner.intended_ids(
            "go test ./api -run '^TestCreate$'", case, full["cases"]
        )
        focused = runner.run_inventory(
            self.root, case, "go test ./api -run '^TestCreate$'"
        )

        self.assertEqual(full["exit"], 0)
        self.assertEqual(
            {row["method"] for row in full["cases"]}, {"TestCreate", "TestOther"}
        )
        self.assertEqual(len(selected), 1)
        self.assertEqual(focused["exit"], 0)
        self.assertEqual([row["id"] for row in focused["cases"]], selected)

    @unittest.skipUnless(shutil.which("dotnet"), "dotnet is not installed")
    def test_runs_filtered_dotnet_test_and_reads_trx(self):
        package_root = Path.home() / ".nuget" / "packages"
        packages = (
            package_root / "microsoft.net.test.sdk" / "18.13.0",
            package_root / "xunit" / "2.9.3",
            package_root / "xunit.runner.visualstudio" / "3.1.5",
        )
        if not all(path.is_dir() for path in packages):
            self.skipTest("the cached xUnit fixture packages are not installed")
        (self.root / "ContractTests.csproj").write_text(
            '<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup>'
            "<TargetFramework>net10.0</TargetFramework><IsTestProject>true</IsTestProject>"
            "<ImplicitUsings>enable</ImplicitUsings><Nullable>enable</Nullable>"
            "</PropertyGroup><ItemGroup>"
            '<PackageReference Include="Microsoft.NET.Test.Sdk" Version="18.13.0"/>'
            '<PackageReference Include="xunit" Version="2.9.3"/>'
            '<PackageReference Include="xunit.runner.visualstudio" Version="3.1.5"/>'
            "</ItemGroup></Project>",
            encoding="utf-8",
        )
        (self.root / "ContractTests.cs").write_text(
            "using Xunit;\nnamespace Demo.Tests;\npublic class Checks {\n"
            "[Fact] public void Check() { Assert.True(true); }\n"
            "[Fact] public void Other() { Assert.True(true); }\n}\n",
            encoding="utf-8",
        )
        case = {"id": "EX04", "runner": "dotnet", "project": "ContractTests.csproj"}
        command = 'dotnet test --filter "FullyQualifiedName~Demo.Tests.Checks.Check"'

        full = runner.run_inventory(self.root, case)
        selected = runner.intended_ids(command, case, full["cases"])
        focused = runner.run_inventory(self.root, case, command)

        self.assertEqual(full["exit"], 0)
        self.assertEqual({row["method"] for row in full["cases"]}, {"Check", "Other"})
        self.assertEqual(len(selected), 1)
        self.assertEqual(focused["exit"], 0)
        self.assertEqual([row["id"] for row in focused["cases"]], selected)


if __name__ == "__main__":
    unittest.main()


class MultiplicityTests(unittest.TestCase):
    def test_go_keeps_each_observed_outcome_for_the_same_case(self):
        output = "\n".join(
            '{"Package":"demo","Test":"TestOne","Action":"' + result + '"}'
            for result in ("fail", "pass")
        )
        with tempfile.TemporaryDirectory() as tmp:
            rows = runner._read_go(output, Path(tmp), ".")
        self.assertEqual([row["outcome"] for row in rows], ["failed", "passed"])
        self.assertEqual(rows[0]["id"], rows[1]["id"])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            runner.intended_ids(
                "go test ./demo -run '^TestOne$'", {"runner": "go"}, rows
            )
