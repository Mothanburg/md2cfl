//! Command-line interface parsing and option resolution.

use crate::config;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "md2cfl",
    version,
    about = concat!(
        "md2cfl ",
        env!("CARGO_PKG_VERSION"),
        " - Offline-first Markdown to Confluence Cloud Storage XHTML compiler"
    ),
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert a Markdown document into a Confluence Storage XHTML package
    Convert {
        #[command(flatten)]
        common: CommonArgs,
        /// Output directory (defaults to <stem>.confluence next to the input file)
        #[arg(short, long, value_name = "DIR")]
        output: Option<PathBuf>,
        /// Fail and skip publishing if any warning is reported
        #[arg(
            long,
            env = "MD2CFL_STRICT",
            num_args = 0..=1,
            default_missing_value = "true",
            value_name = "BOOL"
        )]
        strict: Option<bool>,
    },
    /// Convert and validate a document in a temporary directory without publishing
    Check(CommonArgs),
    /// List built-in diagram and math rendering engines
    Engines {
        /// Output machine-readable JSON to stdout
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
struct CommonArgs {
    /// UTF-8 Markdown file path, or '-' to read from stdin
    input: PathBuf,
    /// Path to a TOML configuration file (defaults to auto-discovered md2cfl.toml)
    #[arg(long, env = "MD2CFL_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
    /// Policy for remote HTTP(S) images [default: keep]
    #[arg(
        long,
        env = "MD2CFL_REMOTE_IMAGES",
        value_parser = ["keep", "download"],
        value_name = "MODE"
    )]
    remote_images: Option<String>,
    /// Mermaid diagram theme [default: default]
    #[arg(
        long,
        env = "MD2CFL_THEME",
        value_parser = ["default", "neutral", "forest", "dark"],
        value_name = "THEME"
    )]
    theme: Option<String>,
    /// Positive integer rasterization scale for diagrams, math, and SVG [default: 4]
    #[arg(
        long,
        env = "MD2CFL_SCALE",
        value_parser = clap::value_parser!(u32).range(1..),
        value_name = "N"
    )]
    scale: Option<u32>,
    /// Maximum number of concurrent render worker processes [default: 1]
    #[arg(
        long,
        env = "MD2CFL_JOBS",
        value_parser = clap::value_parser!(u32).range(1..),
        value_name = "N"
    )]
    jobs: Option<u32>,
    /// Allow local asset paths outside the input file's directory
    #[arg(
        long,
        env = "MD2CFL_ALLOW_OUTSIDE_ROOT",
        num_args = 0..=1,
        default_missing_value = "true",
        value_name = "BOOL"
    )]
    allow_outside_root: Option<bool>,
    /// Allow --remote-images download to fetch from loopback or private networks
    #[arg(
        long,
        env = "MD2CFL_ALLOW_PRIVATE_NET",
        num_args = 0..=1,
        default_missing_value = "true",
        value_name = "BOOL"
    )]
    allow_private_net: Option<bool>,
    /// Suppress non-JSON status summary output on stderr
    #[arg(long, short = 'q', num_args = 0..=1, default_missing_value = "true", value_name = "BOOL")]
    quiet: Option<bool>,
    /// Emit a single JSON report to stdout
    #[arg(long)]
    json: bool,
}

/// Resolved conversion/check options after merging CLI, environment, and config file.
pub struct Common {
    pub input: PathBuf,
    pub remote_images: String,
    pub theme: String,
    pub scale: u32,
    pub jobs: usize,
    pub allow_outside_root: bool,
    pub allow_private_net: bool,
    pub quiet: bool,
    pub json: bool,
}

/// Top-level parsed CLI action.
pub enum Action {
    Run(Job),
    Engines { json: bool },
}

/// Resolved execution job for `convert` or `check`.
pub struct Job {
    pub args: Common,
    pub output: Option<PathBuf>,
    pub strict: bool,
}

fn default_output_dir(input: &Path) -> PathBuf {
    if input == Path::new("-") {
        return PathBuf::from("stdin.confluence");
    }
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy())
        .filter(|s| !s.is_empty() && !s.starts_with('.'))
        .unwrap_or_else(|| "document".into());
    input
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(format!("{stem}.confluence"))
}

fn resolve_common(raw: CommonArgs) -> Result<(Common, config::FileConfig), u8> {
    let cfg = config::load(raw.config.as_deref(), &raw.input).map_err(|e| {
        eprintln!("error: {e}");
        2u8
    })?;
    let common = Common {
        input: raw.input,
        remote_images: raw
            .remote_images
            .or_else(|| cfg.remote_images.clone())
            .unwrap_or_else(|| "keep".into()),
        theme: raw
            .theme
            .or_else(|| cfg.theme.clone())
            .unwrap_or_else(|| "default".into()),
        scale: raw.scale.or(cfg.scale).unwrap_or(4),
        jobs: raw.jobs.map(|n| n as usize).or(cfg.jobs).unwrap_or(1),
        allow_outside_root: raw
            .allow_outside_root
            .or(cfg.allow_outside_root)
            .unwrap_or(false),
        allow_private_net: raw
            .allow_private_net
            .or(cfg.allow_private_net)
            .unwrap_or(false),
        quiet: raw.quiet.or(cfg.quiet).unwrap_or(false),
        json: raw.json,
    };
    Ok((common, cfg))
}

impl Action {
    /// Parse CLI arguments, environment variables, and configuration file.
    pub fn parse() -> Result<Self, u8> {
        let mut command = Cli::command().after_help(crate::render::help());
        command = command.mut_subcommands(|sub| sub.after_help(crate::render::help()));
        let matches = command.try_get_matches().map_err(|e| {
            let text = e.to_string();
            if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                print!("{text}");
                0
            } else {
                eprint!("{text}");
                2
            }
        })?;
        let cli = Cli::from_arg_matches(&matches).expect("clap matches must decode into Cli");
        match cli.command {
            Command::Engines { json } => Ok(Self::Engines { json }),
            Command::Check(raw) => {
                let (args, _) = resolve_common(raw)?;
                Ok(Self::Run(Job {
                    args,
                    output: None,
                    strict: true,
                }))
            }
            Command::Convert {
                common,
                output,
                strict,
            } => {
                let (args, cfg) = resolve_common(common)?;
                let output = output
                    .or(cfg.output)
                    .unwrap_or_else(|| default_output_dir(&args.input));
                let strict = strict.or(cfg.strict).unwrap_or(false);
                Ok(Self::Run(Job {
                    args,
                    output: Some(output),
                    strict,
                }))
            }
        }
    }
}
