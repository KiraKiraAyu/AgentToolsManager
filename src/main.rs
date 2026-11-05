use std::path::PathBuf;

use agent_tools_manager::bootstrap::init_surface;
use agent_tools_manager::disable::{DisableKind, MoveReport, disable_entry, enable_entry};
use agent_tools_manager::links::{ToolTarget, ensure_links, ensure_rule_links};
use agent_tools_manager::paths::{expand_tilde, resolve_surface};
use agent_tools_manager::status::{format_status, inspect_surface};
use clap::{Parser, Subcommand, ValueEnum};
use color_eyre::eyre::Result;

#[derive(Debug, Parser)]
#[command(
    author,
    version,
    about = "Manage a shared Agent tool surface for Claude Code, Codex, Gemini, and Pi."
)]
struct Cli {
    #[arg(long, global = true, value_name = "PATH")]
    surface: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Copy an ECC-style source surface into the managed Agent surface.
    Init {
        #[arg(long, value_name = "PATH")]
        source: PathBuf,
        #[arg(long)]
        replace: bool,
        #[arg(long)]
        json: bool,
    },

    /// Show the current surface, links, disable, and MCP state.
    Status {
        #[arg(long)]
        json: bool,
    },

    /// Create or repair shared directory and global-rule symlinks for all clients.
    Link {
        #[arg(long = "tool", value_enum)]
        tools: Vec<ToolArg>,
        #[arg(long)]
        json: bool,
    },

    /// Point each client's global Markdown rules file at the shared AGENTS.md.
    UnifyRules {
        #[arg(long = "tool", value_enum)]
        tools: Vec<ToolArg>,
        #[arg(long)]
        json: bool,
    },

    /// Move an active entry into disable.
    Disable {
        #[arg(value_enum)]
        kind: KindArg,
        name: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Enable an disabled entry back into the active surface.
    Enable {
        #[arg(value_enum)]
        kind: KindArg,
        name: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Sync active MCP servers and links to client configurations.
    Sync {
        #[arg(long)]
        json: bool,
    },

    /// Open the terminal UI dashboard.
    Tui,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
#[value(rename_all = "kebab-case")]
enum ToolArg {
    All,
    Claude,
    Codex,
    Gemini,
    Pi,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
#[value(rename_all = "kebab-case")]
enum KindArg {
    Agents,
    Skills,
    Hooks,
    Rules,
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let cli = Cli::parse();
    let surface = resolve_surface(cli.surface)?;

    match cli.command.unwrap_or(Command::Tui) {
        Command::Init {
            source,
            replace,
            json,
        } => {
            let source = expand_tilde(source)?;
            let report = init_surface(&source, &surface, replace)?;
            print_output(json, &report, || {
                format!(
                    "Initialized surface {}\nCopied: {}\nSkipped existing: {}\nSkipped missing: {}",
                    surface.display(),
                    report.copied.len(),
                    report.skipped_existing.len(),
                    report.skipped_missing.len()
                )
            })?;
        }
        Command::Status { json } => {
            let status = inspect_surface(&surface)?;
            print_output(json, &status, || format_status(&status))?;
        }

        Command::Link { tools, json } => {
            let home = agent_tools_manager::paths::home_dir()?;
            let selected_tools = tool_targets(&tools);
            let reports = ensure_links(&surface, &home, &selected_tools)?;
            print_output(json, &reports, || {
                agent_tools_manager::links::format_link_reports(&reports)
            })?;
        }
        Command::UnifyRules { tools, json } => {
            let home = agent_tools_manager::paths::home_dir()?;
            let selected_tools = tool_targets(&tools);
            let reports = ensure_rule_links(&surface, &home, &selected_tools)?;
            print_output(json, &reports, || {
                agent_tools_manager::links::format_link_reports(&reports)
            })?;
        }
        Command::Disable { kind, name, json } => {
            let report = disable_entry(&surface, kind.into(), &name)?;
            print_output(json, &report, || format_move_report(&report))?;
        }
        Command::Enable { kind, name, json } => {
            let report = enable_entry(&surface, kind.into(), &name)?;
            print_output(json, &report, || format_move_report(&report))?;
        }

        Command::Sync { json: _ } => {
            let active_path = surface.join("mcp-servers.json");
            let active_data = agent_tools_manager::mcp::read_config(&active_path)?;
            agent_tools_manager::mcp::sync_client_configs(&active_data.mcp_servers)?;
            println!(
                "Successfully synchronized {} MCP servers to Claude, Gemini, and Codex.",
                active_data.mcp_servers.len()
            );
        }

        Command::Tui => agent_tools_manager::tui::run(surface)?,
    }

    Ok(())
}

fn print_output<T, F>(json: bool, value: &T, text: F) -> Result<()>
where
    T: serde::Serialize,
    F: FnOnce() -> String,
{
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        println!("{}", text());
    }
    Ok(())
}

fn tool_targets(args: &[ToolArg]) -> Vec<ToolTarget> {
    if args.is_empty() || args.iter().any(|arg| matches!(arg, ToolArg::All)) {
        return Vec::new();
    }
    args.iter()
        .map(|arg| match arg {
            ToolArg::All => unreachable!("handled above"),
            ToolArg::Claude => ToolTarget::Claude,
            ToolArg::Codex => ToolTarget::Codex,
            ToolArg::Gemini => ToolTarget::Gemini,
            ToolArg::Pi => ToolTarget::Pi,
        })
        .collect()
}

impl From<KindArg> for DisableKind {
    fn from(value: KindArg) -> Self {
        match value {
            KindArg::Agents => Self::Agents,
            KindArg::Skills => Self::Skills,
            KindArg::Hooks => Self::Hooks,
            KindArg::Rules => Self::Rules,
        }
    }
}

fn format_move_report(report: &MoveReport) -> String {
    format!(
        "{:?} {} `{}`\n{} -> {}",
        report.action,
        report.kind,
        report.name,
        report.source.display(),
        report.destination.display(),
    )
}
