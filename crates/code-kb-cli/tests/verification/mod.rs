use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const COMPONENTS: &str = r#"using System;
public sealed class ParameterAttribute : Attribute { }
public class Rating {
    [Parameter]
    public int Stars { get; set; } = 5;
}
public class Tabs {
    [Parameter]
    public int SelectedIndex { get; set; }
}
public class Input {
    [Parameter]
    public string Value { get; set; }
}
public class Card {
    [Parameter]
    public string Title { get; set; }
}
public static class Counter {
    public static int Count(int value) => value;
}
"#;

const TESTS: &str = r#"using Xunit;
public class RatingTests {
    [Fact] public void RatingStarsCanBeSet() { var rating = new Rating(); rating.Stars = 10; Assert.Equal(10, rating.Stars); }
    [Fact] public void TabsIndexCanBeSet() { var tabs = new Tabs(); tabs.SelectedIndex = 2; Assert.Equal(2, tabs.SelectedIndex); }
    [Fact] public void InputValueCanBeSet() { var input = new Input(); input.Value = "name"; Assert.Equal("name", input.Value); }
}
"#;

const TEST_PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <IsTestProject>true</IsTestProject>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.12.0" />
    <PackageReference Include="xunit" Version="2.9.3" />
    <PackageReference Include="xunit.runner.visualstudio" Version="2.8.2" />
    <Compile Include="../UI/**/*.cs" />
  </ItemGroup>
</Project>"#;

pub fn marker_removal_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    for (path, source) in [
        ("UI/Components.cs", COMPONENTS),
        (
            "UI/Consumer.cs",
            "public static class Consumer { public static int Count() => Counter.Count(1); }\n",
        ),
        ("UI Tests/RatingTests.cs", TESTS),
        ("UI Tests/UI Tests.csproj", TEST_PROJECT),
    ] {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, source).unwrap();
    }
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "base"]);
    std::fs::write(
        root.join("UI/Components.cs"),
        COMPONENTS.replace("    [Parameter]\n", ""),
    )
    .unwrap();
    repo
}

pub fn restore_marker_control(root: &Path) {
    std::fs::write(root.join("UI/Components.cs"), COMPONENTS).unwrap();
}

pub fn add_proven_shape_change(root: &Path) {
    let path = root.join("UI/Components.cs");
    let current = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        path,
        current.replace("Count(int value)", "Count(int value, int extra)"),
    )
    .unwrap();
}

pub fn make_marker_parse_gap(root: &Path) {
    std::fs::write(
        root.join("UI/Components.cs"),
        "public class Rating {\n    [Parameter(\n    public int Stars { get; set; } = 5;\n}\n",
    )
    .unwrap();
}

pub fn run_cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env(
            "CODE_KB_TELEMETRY_DIR",
            root.join(".code-kb/telemetry_test"),
        )
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

pub fn stop_output(root: &Path) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .current_dir(root)
        .args(["hook", "Stop"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{{\"session_id\":\"marker-check\",\"cwd\":{}}}",
        serde_json::to_string(&root.to_string_lossy()).unwrap()
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
