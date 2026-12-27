use clap::{Args, Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use code_kb_core::formatters::ZERO_LIMIT_NOTICE;
use code_kb_core::workspace::NO_PROJECT_MARKER_REASON;
use code_kb_core::{
    SymbolSelector, Workspace, WorkspaceError, codebase_outline_op, edit_check_op,
    ensure_fresh_file, ensure_fts_index_path, file_skeleton_op_with,
    find_references_for_symbol_ext, fit_bodies_to_budget, fit_context_slices_to_budget,
    format_context_slices, format_edit_check, format_fact_categories, format_search_results,
    format_structural_facts, format_symbol_bodies, fts_search_symbols_explained,
    get_context_slices_selected_op, get_symbol_bodies_selected_op,
    list_structural_fact_categories_scoped, load_file_symbols, lookup_symbols_with_body_op,
    open_read_only, qualify_members, queries, reference_report, render_symbol_lookup,
    resolve_symbol_op, scan_workspace, select_reference_target,
};

mod hooks;
mod logging;
mod mcp;

static DEFAULT_ROUTING_BLOCK: &str = include_str!("routing-block.md");

fn parse_result_limit(raw: &str) -> Result<usize, String> {
    let limit = raw
        .parse::<usize>()
        .map_err(|_| "limit must be a non-negative integer".to_string())?;
    code_kb_core::queries::validate_result_limit(limit).map_err(|error| error.to_string())?;
    Ok(limit)
}

fn command_path(workspace: &Workspace, command: &Command) -> anyhow::Result<Option<String>> {
    let input = match command {
        Command::Outline(args) => args.path.as_deref().or(args.positional_path.as_deref()),
        Command::Skeleton(args) => Some(args.file.as_str()),
        Command::Lookup(args) => args.path.as_deref(),
        Command::Search(args) => args.path.as_deref(),
        Command::Facts(args) => args.path.as_deref(),
        Command::Body(args) => args.file.as_deref(),
        Command::Context(args) => args.file.as_deref(),
        Command::Refs(args) => args.file.as_deref(),
        Command::BlastRadius(args) | Command::Impact(args) => args.file.as_deref(),
        _ => None,
    };
    let Some(path) = input else { return Ok(None) };
    let (absolute, relative) = workspace.resolve_path(Path::new(path))?;
    if let Some(nested) = workspace.nested_project_root(&absolute) {
        anyhow::bail!(
            "Path '{path}' belongs to the nested project '{}'. Pass --root '{}' to query it.",
            nested.display(),
            nested.display()
        );
    }
    Ok(Some(relative))
}

fn symbol_selector(
    symbol: Option<&String>,
    symbol_id: Option<&String>,
) -> anyhow::Result<SymbolSelector> {
    match (symbol, symbol_id) {
        (Some(_), Some(_)) => anyhow::bail!("Specify exactly one of symbol or --symbol-id"),
        (Some(name), None) if !name.is_empty() => Ok(SymbolSelector::Name(name.to_string())),
        (None, Some(id)) if !id.is_empty() => Ok(SymbolSelector::Id(id.to_string())),
        (Some(_), None) | (None, Some(_)) => anyhow::bail!("Selectors must not be empty"),
        (None, None) => anyhow::bail!("Specify exactly one non-empty symbol or --symbol-id"),
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "code-kb",
    about = "Agent-facing code-intelligence engine & MCP server",
    version
)]
pub struct Cli {
    /// Target repository path (defaults to current directory).
    #[arg(long, global = true)]
    pub root: Option<PathBuf>,

    /// Path to explicit SQLite artifact database.
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,

    /// Output results as JSON.
    #[arg(long, global = true)]
    pub json: bool,

    /// Enable verbose debug logging.
    #[arg(long, short = 'v', global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print hierarchical outline of codebase directory tree.
    Outline(OutlineArgs),
    /// Render file skeleton containing symbol signatures with implementation bodies stripped.
    Skeleton(SkeletonArgs),
    /// Find symbols by name, qualified name, prefix, or concept. A query that names no symbol exactly also lists the ranked matches by name words, signatures, and docs.
    #[command(alias = "symbol")]
    Lookup(LookupArgs),
    /// Natural-language and identifier search over symbol names, signatures, and docstrings; substrings inside identifiers are found (`sha256` finds `parseSha256Sidecar`).
    Search(SearchArgs),
    /// Retrieve exact implementation body of a symbol.
    Body(BodyArgs),
    /// Generate surgical symbol context bundle (target body + callees + types + tests).
    #[command(alias = "slice")]
    Context(ContextArgs),
    /// Callers of a symbol with each site labeled by its evidence, or the calls it makes.
    Refs(RefsArgs),
    /// Predict downstream impact and which tests to run before or after changes.
    BlastRadius(BlastRadiusArgs),
    /// After you edit: the symbols whose shape changed against the session base (or --base, or HEAD) and every site of each that your diff did not reach.
    Check(CheckArgs),
    /// Alias for blast-radius.
    Impact(BlastRadiusArgs),
    /// Query framework-level structural facts (routes, tables, models, config keys).
    Facts(FactsArgs),
    /// Run initial or full workspace scan.
    Scan(ScanArgs),
    /// Print the log directory and the last lines of the latest log file (watcher, reconciliation, and tool calls).
    Logs(LogsArgs),
    /// View tool usage telemetry and token efficiency summary.
    Stats(StatsArgs),
    /// Alias for stats.
    Telemetry(StatsArgs),
    /// Generate diagnostic bundle and pre-filled GitHub bug report URL.
    BugReport(BugReportArgs),
    /// Start Model Context Protocol (MCP) server on stdio.
    Serve(ServeArgs),
    /// Output agent lifecycle hook payload (SessionStart, SubagentStart, PreInvocation), or run the edit check for Stop and SubagentStop.
    Hook(HookArgs),
}

#[derive(Debug, Args)]
pub struct OutlineArgs {
    /// Optional subpath to scope outline.
    #[arg(long, short = 'p')]
    pub path: Option<String>,
    /// Positional path to scope outline if --path is not provided.
    pub positional_path: Option<String>,
    /// Maximum directory recursion depth (default: 2).
    #[arg(long, default_value_t = 2)]
    pub depth: usize,
}

#[derive(Debug, Args)]
pub struct SkeletonArgs {
    /// Relative or absolute path to a source file, or a folder for its outline.
    pub file: String,
    /// Hide private, protected, and fileprivate rows and count them.
    #[arg(long)]
    pub public_only: bool,
}

#[derive(Debug, Args)]
pub struct SymbolArgs {
    /// Symbol name, qualified name, prefix, or a few words that describe the code.
    pub query: String,
    /// Optional file path or directory prefix to scope search.
    #[arg(long, alias = "file", alias = "file-path")]
    pub path: Option<String>,
    /// Filter by symbol kind (e.g. function, struct, trait, class, interface, enum).
    #[arg(long)]
    pub kind: Option<String>,
    /// Include rows from tests. Tests matching the exact symbol name can appear without this flag.
    #[arg(long, alias = "is-test")]
    pub include_tests: bool,
    /// Maximum number of results (0-200).
    #[arg(long, default_value_t = 20, value_parser = parse_result_limit)]
    pub limit: usize,
}

pub type LookupArgs = SymbolArgs;

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Concept, keyword, or identifier query. Matches whole names, name words, name substrings (`sha256` finds `parseSha256Sidecar`), signatures, and docstrings; results carry the rerank score.
    pub query: String,
    /// Optional file path or directory prefix to scope search.
    #[arg(long, alias = "file", alias = "file-path")]
    pub path: Option<String>,
    /// Filter by symbol kind (e.g. function, struct, trait, class, interface, enum).
    #[arg(long)]
    pub kind: Option<String>,
    /// Include test functions, test containers, and rows from test files.
    #[arg(long, alias = "is-test")]
    pub include_tests: bool,
    /// Maximum number of results (0-200).
    #[arg(long, default_value_t = 20, value_parser = parse_result_limit)]
    pub limit: usize,
    /// Print the rerank breakdown under each result (JSON: an `explain` object per result).
    #[arg(long)]
    pub explain: bool,
}

#[derive(Debug, Args)]
pub struct BodyArgs {
    /// Full or qualified symbol name.
    pub symbol: Option<String>,
    /// The id from `code-kb lookup`; pass this or SYMBOL.
    #[arg(long)]
    pub symbol_id: Option<String>,
    /// Optional file path for disambiguation.
    #[arg(short = 'f', long, alias = "path", alias = "file-path")]
    pub file: Option<String>,
}

#[derive(Debug, Args)]
pub struct SliceArgs {
    /// Target symbol name.
    pub symbol: Option<String>,
    /// The id from `code-kb lookup`; pass this or SYMBOL.
    #[arg(long)]
    pub symbol_id: Option<String>,
    /// Optional file path for disambiguation.
    #[arg(short = 'f', long, alias = "path", alias = "file-path")]
    pub file: Option<String>,
    /// Include external stdlib/runtime calls in callee signatures (default: false).
    #[arg(long, default_value_t = false)]
    pub include_external: bool,
}

pub type ContextArgs = SliceArgs;

#[derive(Debug, Args)]
pub struct RefsArgs {
    /// Target symbol name.
    pub symbol: Option<String>,
    /// The id from `code-kb lookup`; pass this or SYMBOL.
    #[arg(long)]
    pub symbol_id: Option<String>,
    /// Optional file path for disambiguation.
    #[arg(short = 'f', long, alias = "path", alias = "file-path")]
    pub file: Option<String>,
    /// Direction: "callers" or "callees" (default: "callers").
    #[arg(long, default_value = "callers", value_parser = ["callers", "callees"])]
    pub direction: String,
    /// Listed rows (0-200). Callers counts and --json stay complete.
    #[arg(long, default_value_t = 20, value_parser = parse_result_limit)]
    pub limit: usize,
    /// Text page offset for each report section; page limit is at most 200, while offset may extend beyond 200.
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
    /// Include unresolved external runtime/stdlib primitives in callees.
    #[arg(long)]
    pub include_external: bool,
}

#[derive(Debug, Args)]
pub struct BlastRadiusArgs {
    /// Optional symbol name to seed blast radius walk.
    pub symbol: Option<String>,
    /// The id from `code-kb lookup`; pass this or SYMBOL.
    #[arg(long)]
    pub symbol_id: Option<String>,
    /// Optional file path to seed blast radius walk.
    #[arg(long, short = 'f', alias = "path", alias = "file-path")]
    pub file: Option<String>,
    /// Maximum relationship hops (default: 2, at most 5).
    #[arg(long, short = 'd', default_value_t = 2)]
    pub depth: usize,
    /// Maximum results to return, 0-200 (default: 20; tests-only default: 3).
    #[arg(long, short = 'l', value_parser = parse_result_limit)]
    pub limit: Option<usize>,
    /// Text page offset per section; keep the same root/filter and restart after index changes. Discovery stops at 200 rows.
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
    /// Include low-signal import, variable, parameter, field, property, module, and namespace rows.
    #[arg(long)]
    pub include_low_signal: bool,
    /// Show runnable tests and commandless test locations for the current diff.
    #[arg(long)]
    pub tests_only: bool,
}

#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Git revision to compare with (default: the session base, else HEAD).
    #[arg(long)]
    pub base: Option<String>,
    /// Exit with code 3 after the report when a change has a proven site outside the diff (default: exit 0; errors exit 1; usage errors exit 2).
    #[arg(long)]
    pub fail_on_proven: bool,
    /// Text page offset per folded section; page limit is at most 200, while offset may extend beyond 200.
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
    /// Text page size for folded sections (0-200; omitted keeps the compact default).
    #[arg(long, value_parser = parse_result_limit)]
    pub limit: Option<usize>,
}

#[derive(Debug, Args)]
pub struct FactsArgs {
    /// Category or pattern (e.g. route, query, model, config). If omitted, lists available categories.
    #[arg(long, short = 'c')]
    pub category: Option<String>,
    /// Positional category if --category is not provided.
    #[arg(default_value = "")]
    pub positional_category: String,
    /// Optional file path or directory to filter structural facts.
    #[arg(short = 'p', long = "path", alias = "file", alias = "file-path")]
    pub path: Option<String>,
    /// Maximum facts and, separately, maximum literals (0-200).
    #[arg(long, default_value_t = 30, value_parser = parse_result_limit)]
    pub limit: usize,
}

#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Force full re-extraction.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Project whose index the server prepares at start. Each tool call names its own project_root.
    #[arg(long)]
    pub root: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct LogsArgs {
    /// Number of recent log lines to display.
    #[arg(long, default_value_t = 50)]
    pub lines: usize,
}

#[derive(Debug, Args)]
pub struct StatsArgs {
    /// Time window filter (today, 7d, 30d, month, year, all).
    #[arg(short = 's', long, default_value = "all")]
    pub since: String,

    /// Scope telemetry to current workspace (default: global aggregate).
    #[arg(short = 'w', long)]
    pub workspace: bool,

    /// Filter metrics by code-kb version (e.g. '1.1.3'), 'current' (default), or 'all'.
    #[arg(long)]
    pub version: Option<String>,

    /// Include telemetry across all historical versions (default: false).
    #[arg(long)]
    pub all_versions: bool,

    /// Format output as raw JSON instead of human-readable table.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct BugReportArgs {
    /// Optional issue title.
    #[arg(short = 't', long)]
    pub title: Option<String>,

    /// Description of the problem, inserted into the report body.
    #[arg(short = 'd', long)]
    pub description: Option<String>,

    /// Number of recent log lines to include (0 disables).
    #[arg(long, default_value_t = 40)]
    pub logs: usize,

    /// Format output as raw JSON diagnostic bundle.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct HookArgs {
    /// Hook event name (default: "SessionStart", or "SubagentStart", "PreInvocation", "Stop", "SubagentStop").
    #[arg(default_value = "SessionStart")]
    pub event: String,
}

fn main() -> anyhow::Result<ExitCode> {
    let cli = Cli::parse();

    // Handle Hook command immediately without requiring workspace discovery or database
    if let Command::Hook(args) = &cli.command {
        let is_copilot = std::env::var("COPILOT_PLUGIN_DATA").is_ok();
        let event = args.event.as_str();

        if hooks::is_stop_event(event) {
            hooks::run_stop(event);
            return Ok(ExitCode::SUCCESS);
        }

        let content = if let Ok(custom) = std::fs::read_to_string("hooks/code-kb-routing-block.md")
        {
            custom
        } else if let Ok(custom) = std::fs::read_to_string(".code-kb/routing.md") {
            custom
        } else {
            DEFAULT_ROUTING_BLOCK.to_string()
        };

        let trimmed = content.trim();

        let output = if is_copilot {
            if event == "SessionStart" {
                serde_json::json!({ "additionalContext": trimmed })
            } else {
                serde_json::json!({})
            }
        } else if event.eq_ignore_ascii_case("PreInvocation") && hooks::is_repeated_invocation() {
            serde_json::json!({})
        } else if event.eq_ignore_ascii_case("PreInvocation") {
            serde_json::json!({
                "injectSteps": [
                    {
                        "ephemeralMessage": trimmed
                    }
                ]
            })
        } else {
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": event,
                    "additionalContext": trimmed,
                }
            })
        };

        println!("{}", serde_json::to_string(&output)?);
        if event.eq_ignore_ascii_case("SessionStart") {
            hooks::record_session_start();
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Discover workspace
    let ws_root = cli.root.as_deref();
    let workspace = match &cli.command {
        Command::Serve(args) => Workspace::discover(args.root.as_deref().or(ws_root))?,
        _ => Workspace::discover(ws_root)?,
    };

    let is_serve = matches!(&cli.command, Command::Serve(_));
    let log_dir = logging::get_log_dir(&workspace.canonical_root, cli.db.as_deref());
    let _log_guard = logging::init_logging(&log_dir, is_serve, cli.verbose);
    tracing::info!(
        root = %workspace.canonical_root.display(),
        command = ?std::env::args().collect::<Vec<_>>(),
        "code-kb started"
    );

    // Handle Stats / Telemetry command (does not require artifact.db)
    if let Command::Stats(args) | Command::Telemetry(args) = &cli.command {
        let conn = code_kb_core::open_global_telemetry_db()
            .map_err(|e| anyhow::anyhow!("Failed to open telemetry database: {e}"))?;
        let time_window = code_kb_core::TimeWindow::parse(&args.since).ok_or_else(|| {
            anyhow::anyhow!(
                "Invalid time window '{}'. Supported values: today, 7d, 30d, month, year, all",
                args.since
            )
        })?;
        let workspace_root = if args.workspace {
            Some(workspace.canonical_root.clone())
        } else {
            None
        };
        let version = if args.all_versions || args.version.as_deref() == Some("all") {
            None
        } else if let Some(ref v) = args.version {
            if v == "current" {
                Some(env!("CARGO_PKG_VERSION").to_string())
            } else {
                Some(v.clone())
            }
        } else {
            Some(env!("CARGO_PKG_VERSION").to_string())
        };

        let filter = code_kb_core::TelemetryFilter {
            time_window,
            workspace_root,
            version: version.clone(),
        };
        let mut summary = code_kb_core::get_telemetry_summary(&conn, &filter)
            .map_err(|e| anyhow::anyhow!("Failed to query telemetry: {e}"))?;

        // When global stats are requested, scope recent_errors to the current workspace
        // to prevent leaking private paths or error text from unrelated repositories
        if !args.workspace {
            let ws_filter = code_kb_core::TelemetryFilter {
                time_window,
                workspace_root: Some(workspace.canonical_root.clone()),
                version,
            };
            if let Ok(ws_summary) = code_kb_core::get_telemetry_summary(&conn, &ws_filter) {
                summary.recent_errors = ws_summary.recent_errors;
            } else {
                summary.recent_errors.clear();
            }
        }

        if cli.json || args.json {
            println!("{}", serde_json::to_string_pretty(&summary)?);
        } else {
            print!("{}", code_kb_core::format_telemetry_summary(&summary));
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Handle BugReport command (does not require artifact.db)
    if let Command::BugReport(args) = &cli.command {
        let conn = code_kb_core::open_global_telemetry_db()
            .map_err(|e| anyhow::anyhow!("Failed to open telemetry database: {e}"))?;
        let bundle = code_kb_core::generate_bug_report(
            &conn,
            Some(&workspace.canonical_root),
            args.title.as_deref(),
            args.description.as_deref(),
            args.logs,
        )
        .map_err(|e| anyhow::anyhow!("Failed to generate bug report: {e}"))?;
        if cli.json || args.json {
            println!("{}", serde_json::to_string_pretty(&bundle)?);
        } else {
            println!("{}", bundle.markdown_body.trim_end());
            println!("\nGitHub Issue URL:\n{}", bundle.github_issue_url);
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Handle Logs command (does not require existing database)
    if let Command::Logs(args) = &cli.command {
        println!("Log directory: {}", log_dir.display());

        match code_kb_core::workspace::latest_log_file(&log_dir) {
            Some(latest_file) => {
                println!("Latest log file: {}\n", latest_file.display());
                if let Ok(content) = std::fs::read_to_string(&latest_file) {
                    let all_lines: Vec<&str> = content.lines().collect();
                    let start = all_lines.len().saturating_sub(args.lines);
                    for line in &all_lines[start..] {
                        println!("{line}");
                    }
                }
            }
            None => println!("No log files found yet in {}", log_dir.display()),
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Handle Serve command
    if let Command::Serve(_) = &cli.command {
        let mut server = mcp::McpServer::new(workspace, cli.db.as_deref())?;
        return server.run_stdio().map(|()| ExitCode::SUCCESS);
    }

    // Locate database
    let db_path = workspace.locate_db(cli.db.as_deref())?;

    // Handle Scan command
    if let Command::Scan(args) = &cli.command {
        println!(
            "Scanning workspace at '{}'...",
            workspace.canonical_root.display()
        );
        scan_workspace(&workspace, &db_path, args.force)?;
        println!("Database updated at '{}'.", db_path.display());
        return Ok(ExitCode::SUCCESS);
    }

    let project_root = Workspace::from_project_root(&workspace.canonical_root.to_string_lossy());
    if let Err(e) = &project_root
        && let WorkspaceError::ProjectRootRefused { reason, .. } = e
        && *reason != NO_PROJECT_MARKER_REASON
    {
        eprintln!("Error: {e}. Run the command inside a project or pass --root <project path>.");
        std::process::exit(1);
    }

    let rel_path = command_path(&workspace, &cli.command)?;
    code_kb_core::ensure_index_matches_extractor(
        &workspace,
        &db_path,
        &code_kb_core::installed_extractor_version(),
    )?;

    if !db_path.exists() && project_root.is_ok() {
        eprintln!(
            "Index not found; scanning '{}' first.",
            workspace.canonical_root.display()
        );
        code_kb_core::create_index(&workspace, &db_path)?;
    }
    if !db_path.exists() {
        eprintln!(
            "Error: Database artifact not found at '{}'. Run `code-kb scan` first.",
            db_path.display()
        );
        std::process::exit(1);
    }

    ensure_fts_index_path(&db_path)?;
    let conn = open_read_only(&db_path)?;
    code_kb_core::reconcile_offline_edits(&workspace, &db_path, &conn)?;

    match cli.command {
        Command::Outline(args) => {
            let path_filter = rel_path.as_deref();
            if cli.json {
                let files = queries::load_scoped_files(&conn, path_filter)?;
                println!("{}", serde_json::to_string_pretty(&files)?);
            } else {
                let text = codebase_outline_op(&workspace, &conn, args.depth, path_filter)?;
                println!("{text}");
            }
        }
        Command::Skeleton(args) => {
            if cli.json {
                let (abs_path, rel_path) = workspace.resolve_path(Path::new(&args.file))?;
                if abs_path.is_dir() {
                    let files = queries::load_scoped_files(&conn, Some(&rel_path))?;
                    println!("{}", serde_json::to_string_pretty(&files)?);
                } else {
                    ensure_fresh_file(&workspace, &db_path, &conn, &rel_path)?;
                    let mut symbols = load_file_symbols(&conn, &rel_path)?;
                    if args.public_only {
                        symbols = code_kb_core::formatters::public_surface(&symbols).0;
                    }
                    println!("{}", serde_json::to_string_pretty(&symbols)?);
                }
            } else {
                let skeleton = file_skeleton_op_with(
                    &workspace,
                    &db_path,
                    &conn,
                    &args.file,
                    args.public_only,
                )?;
                print!("{skeleton}");
            }
        }
        Command::Lookup(args) => {
            let path_filter = rel_path.as_deref();

            let query = mcp::McpServer::sanitize_symbol_name(&args.query);
            let lookup = lookup_symbols_with_body_op(
                &workspace,
                &db_path,
                &conn,
                &query,
                args.kind.as_deref(),
                path_filter,
                args.include_tests,
                args.limit,
            )?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&lookup)?);
            } else if args.limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
            } else {
                print!(
                    "{}",
                    render_symbol_lookup(&conn, &query, &lookup, args.limit)?
                );
            }
        }
        Command::Search(args) => {
            let path_filter = rel_path.as_deref();
            ensure_fts_index_path(&db_path)?;
            let matches = fts_search_symbols_explained(
                &conn,
                &args.query,
                args.kind.as_deref(),
                path_filter,
                args.include_tests,
                args.limit,
                args.explain,
            )?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&matches)?);
            } else if args.limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
            } else {
                let mut shown = matches;
                qualify_members(&conn, shown.iter_mut().map(|hit| &mut hit.symbol))?;
                println!("{}", format_search_results(&args.query, &shown, args.limit));
            }
        }
        Command::Body(args) => {
            let selector = symbol_selector(args.symbol.as_ref(), args.symbol_id.as_ref())?;
            let bodies = get_symbol_bodies_selected_op(
                &workspace,
                &db_path,
                &conn,
                &selector,
                args.file.as_deref(),
            )?;

            if cli.json {
                let rows: Vec<_> = bodies
                    .iter()
                    .map(|(symbol, body)| serde_json::json!({ "symbol": symbol, "body": body }))
                    .collect();
                match rows.as_slice() {
                    [row] => println!("{row}"),
                    _ => println!("{}", serde_json::Value::Array(rows)),
                }
            } else {
                let bodies = fit_bodies_to_budget(&conn, bodies)?;
                print!("{}", format_symbol_bodies(&bodies));
            }
        }
        Command::Context(args) => {
            let selector = symbol_selector(args.symbol.as_ref(), args.symbol_id.as_ref())?;
            let slices = get_context_slices_selected_op(
                &workspace,
                &db_path,
                &conn,
                &selector,
                args.file.as_deref(),
                args.include_external,
            )?;

            if cli.json {
                match slices.as_slice() {
                    [slice] => println!("{}", serde_json::to_string_pretty(slice)?),
                    _ => println!("{}", serde_json::to_string_pretty(&slices)?),
                }
            } else {
                let slices = fit_context_slices_to_budget(&conn, slices)?;
                print!("{}", format_context_slices(&slices));
            }
        }
        Command::Refs(args) if args.direction == "callers" => {
            queries::validate_result_page(args.offset, args.limit)?;
            let selector = symbol_selector(args.symbol.as_ref(), args.symbol_id.as_ref())?;
            let selected = match selector {
                SymbolSelector::Name(name) => {
                    let path = rel_path;
                    select_reference_target(&conn, &name, path.as_deref())?
                }
                SymbolSelector::Id(id) => resolve_symbol_op(
                    &workspace,
                    &db_path,
                    &conn,
                    &SymbolSelector::Id(id),
                    args.file.as_deref(),
                )?,
            };
            if !cli.json && args.limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
            } else {
                let report =
                    reference_report(&conn, &workspace.root, &selected, args.include_external)?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    print!(
                        "{}",
                        code_kb_core::formatters::format_reference_report_page(
                            &report,
                            args.limit,
                            args.offset,
                        )
                    );
                }
            }
        }
        Command::Refs(args) => {
            let page_end = queries::validate_result_page(args.offset, args.limit)?;
            let query_limit = page_end.min(queries::MAX_RESULT_LIMIT);
            let paged = args.direction == "callees" && (cli.json || args.limit > 0);
            let selector = symbol_selector(args.symbol.as_ref(), args.symbol_id.as_ref())?;
            let (target, refs, page_total) = match selector {
                SymbolSelector::Name(name) => {
                    let path = rel_path;
                    if paged {
                        let page = queries::find_callees_page_scoped(
                            &conn,
                            &name,
                            args.limit,
                            args.offset,
                            args.include_external,
                            path.as_deref(),
                        )?;
                        (name, page.sites, Some((page.total, page.untied)))
                    } else {
                        let refs = code_kb_core::find_references_scoped(
                            &conn,
                            &name,
                            &args.direction,
                            query_limit,
                            args.include_external,
                            path.as_deref(),
                        )?;
                        (name, refs, None)
                    }
                }
                SymbolSelector::Id(id) => {
                    let selected = resolve_symbol_op(
                        &workspace,
                        &db_path,
                        &conn,
                        &SymbolSelector::Id(id),
                        args.file.as_deref(),
                    )?;
                    if paged {
                        let page = queries::find_callees_page_for_symbol(
                            &conn,
                            &selected.name,
                            &selected.symbol_id,
                            args.limit,
                            args.offset,
                            args.include_external,
                        )?;
                        (selected.name, page.sites, Some((page.total, page.untied)))
                    } else {
                        let refs = find_references_for_symbol_ext(
                            &conn,
                            &selected.name,
                            &args.direction,
                            query_limit,
                            &selected.symbol_id,
                            args.include_external,
                        )?;
                        (selected.name, refs, None)
                    }
                }
            };
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&refs)?);
            } else if args.limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
            } else if let Some((total, untied)) = page_total {
                print!(
                    "{}{}",
                    code_kb_core::formatters::format_references_window(
                        &target,
                        &refs,
                        &args.direction,
                        args.limit,
                        args.offset,
                        total,
                    ),
                    code_kb_core::formatters::untied_callees_line(untied)
                );
            } else {
                print!(
                    "{}",
                    code_kb_core::formatters::format_references_page(
                        &target,
                        &refs,
                        &args.direction,
                        args.limit,
                        args.offset,
                    )
                );
                println!();
            }
        }
        Command::BlastRadius(args) | Command::Impact(args) => {
            let limit = args.limit.unwrap_or(if args.tests_only { 3 } else { 20 });
            let page_end = queries::validate_result_page(args.offset, limit)?;
            if args.tests_only {
                if args.symbol.is_some() || args.symbol_id.is_some() || args.file.is_some() {
                    anyhow::bail!(
                        "--tests-only cannot be combined with a symbol, --symbol-id, or --file selector"
                    );
                }
                if args.include_low_signal {
                    anyhow::bail!("--tests-only cannot be combined with --include-low-signal");
                }
                let report = code_kb_core::test_selection::select_diff_tests(
                    &workspace,
                    &conn,
                    args.depth,
                    args.offset,
                    limit,
                )?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    print!(
                        "{}",
                        code_kb_core::formatters::format_test_selection(&report)
                    );
                }
                return Ok(ExitCode::SUCCESS);
            }
            if args.symbol.is_some() && args.symbol_id.is_some() {
                anyhow::bail!("Specify only one of symbol or --symbol-id");
            }
            let selector = match (args.symbol.as_ref(), args.symbol_id.as_ref()) {
                (None, None) => None,
                _ => Some(symbol_selector(
                    args.symbol.as_ref(),
                    args.symbol_id.as_ref(),
                )?),
            };
            let query_limit = if cli.json {
                limit
            } else {
                page_end.min(queries::MAX_RESULT_LIMIT)
            };
            if !cli.json && limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
                return Ok(ExitCode::SUCCESS);
            }
            let result = code_kb_core::ops::blast_radius_selected_op_with_options(
                &workspace,
                Some(&db_path),
                &conn,
                selector,
                args.file.as_deref(),
                args.depth,
                query_limit,
                args.include_low_signal,
            )?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                print!(
                    "{}",
                    code_kb_core::formatters::format_blast_radius_report(
                        &workspace.root,
                        &result,
                        args.offset,
                        limit,
                        args.include_low_signal,
                    )
                );
            }
        }
        Command::Check(args) => {
            let page_limit = args
                .limit
                .unwrap_or(code_kb_core::formatters::DEFAULT_EDIT_PAGE_SIZE);
            queries::validate_result_page(args.offset, page_limit)?;
            let check = edit_check_op(&workspace, &db_path, &conn, args.base.as_deref())?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&check)?);
            } else if page_limit == 0 {
                print!("{ZERO_LIMIT_NOTICE}");
            } else if args.offset == 0 && args.limit.is_none() {
                print!("{}", format_edit_check(&check));
            } else {
                print!(
                    "{}",
                    code_kb_core::formatters::format_edit_check_page(
                        &check,
                        args.offset,
                        page_limit,
                    )
                );
            }
            if args.fail_on_proven && check.changes.iter().any(|change| !change.proven.is_empty()) {
                return Ok(ExitCode::from(3));
            }
        }
        Command::Facts(args) => {
            let raw_cat = args.category.unwrap_or(args.positional_category);
            let cat = raw_cat.trim();
            if cat.is_empty() {
                let categories =
                    list_structural_fact_categories_scoped(&conn, rel_path.as_deref())?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&categories)?);
                } else {
                    println!("{}", format_fact_categories(&categories));
                    if !categories.is_empty() {
                        println!("\nRun `code-kb facts <category>` to view matching facts.");
                    }
                }
            } else if args.limit == 0 && !cli.json {
                print!("{ZERO_LIMIT_NOTICE}");
            } else {
                let facts = code_kb_core::find_structural_facts_scoped(
                    &conn,
                    cat,
                    rel_path.as_deref(),
                    args.limit,
                )?;
                let literals = code_kb_core::find_literals_scoped(
                    &conn,
                    cat,
                    rel_path.as_deref(),
                    args.limit,
                )?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "structural_facts": facts,
                            "literals": literals
                        }))?
                    );
                } else if facts.is_empty()
                    && literals.is_empty()
                    && code_kb_core::is_category_alias(cat)
                {
                    let categories =
                        list_structural_fact_categories_scoped(&conn, rel_path.as_deref())?;
                    println!(
                        "{}",
                        code_kb_core::format_no_facts(cat, rel_path.as_deref(), &categories)
                    );
                } else {
                    print!(
                        "{}",
                        format_structural_facts(&facts, &literals, cat, args.limit)
                    );
                }
            }
        }
        Command::Serve(_)
        | Command::Scan(_)
        | Command::Logs(_)
        | Command::Stats(_)
        | Command::Telemetry(_)
        | Command::Hook(_)
        | Command::BugReport(_) => {
            unreachable!()
        }
    }

    Ok(ExitCode::SUCCESS)
}
