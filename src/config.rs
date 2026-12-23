//! Configuration file loader for `md2cfl.toml` / `.md2cfl.toml`.
//!
//! Parses a strict flat TOML subset (`key = value` pairs with `#` comments)
//! without pulling in external parser dependencies. Unknown keys or invalid
//! values return clear diagnostic errors.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Parsed values from a `md2cfl.toml` configuration file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FileConfig {
    pub output: Option<PathBuf>,
    pub strict: Option<bool>,
    pub remote_images: Option<String>,
    pub theme: Option<String>,
    pub scale: Option<u32>,
    pub jobs: Option<usize>,
    pub allow_outside_root: Option<bool>,
    pub allow_private_net: Option<bool>,
    pub quiet: Option<bool>,
}

/// Candidate filenames searched when no explicit `--config` path is given.
const DEFAULT_FILES: [&str; 2] = ["md2cfl.toml", ".md2cfl.toml"];

/// Discover and load configuration.
///
/// If `explicit` is provided, it must exist and parse cleanly. Otherwise,
/// search the input file's directory (if any) and then the current working
/// directory for `md2cfl.toml` or `.md2cfl.toml`.
pub fn load(explicit: Option<&Path>, input: &Path) -> Result<FileConfig, String> {
    if let Some(path) = explicit {
        return load_file(path);
    }
    let mut dirs = Vec::new();
    if input != Path::new("-")
        && let Some(parent) = input.parent()
    {
        dirs.push(if parent.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            parent.to_owned()
        });
    }
    if let Ok(cwd) = std::env::current_dir()
        && !dirs.iter().any(|d| d == &cwd)
    {
        dirs.push(cwd);
    }
    for dir in dirs {
        for name in DEFAULT_FILES {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return load_file(&candidate);
            }
        }
    }
    Ok(FileConfig::default())
}

fn load_file(path: &Path) -> Result<FileConfig, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read config '{}': {e}", path.display()))?;
    parse(&text).map_err(|e| format!("invalid config '{}': {e}", path.display()))
}

/// Parse a strict flat TOML subset into [`FileConfig`].
pub fn parse(source: &str) -> Result<FileConfig, String> {
    let mut cfg = FileConfig::default();
    let cleaned = source.trim_start_matches('\u{feff}');
    for (idx, raw_line) in cleaned.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            if section == "md2cfl" {
                continue;
            }
            return Err(format!("line {line_no}: unsupported section '[{section}]'"));
        }
        let (raw_key, raw_val) = line
            .split_once('=')
            .ok_or_else(|| format!("line {line_no}: expected 'key = value'"))?;
        let key = raw_key.trim();
        let val = raw_val.trim();
        match key {
            "output" => cfg.output = Some(PathBuf::from(parse_string(val, line_no)?)),
            "strict" => cfg.strict = Some(parse_bool(val, line_no)?),
            "remote_images" => {
                let s = parse_string(val, line_no)?;
                if !matches!(s.as_str(), "keep" | "download") {
                    return Err(format!(
                        "line {line_no}: remote_images must be \"keep\" or \"download\""
                    ));
                }
                cfg.remote_images = Some(s);
            }
            "theme" => {
                let s = parse_string(val, line_no)?;
                if !matches!(s.as_str(), "default" | "neutral" | "forest" | "dark") {
                    return Err(format!(
                        "line {line_no}: theme must be one of default, neutral, forest, dark"
                    ));
                }
                cfg.theme = Some(s);
            }
            "scale" => {
                let n = parse_u32(val, line_no)?;
                if n == 0 {
                    return Err(format!("line {line_no}: scale must be a positive integer"));
                }
                cfg.scale = Some(n);
            }
            "jobs" => {
                let n = parse_usize(val, line_no)?;
                if n == 0 {
                    return Err(format!("line {line_no}: jobs must be a positive integer"));
                }
                cfg.jobs = Some(n);
            }
            "allow_outside_root" => cfg.allow_outside_root = Some(parse_bool(val, line_no)?),
            "allow_private_net" => cfg.allow_private_net = Some(parse_bool(val, line_no)?),
            "quiet" => cfg.quiet = Some(parse_bool(val, line_no)?),
            _ => return Err(format!("line {line_no}: unknown configuration key '{key}'")),
        }
    }
    Ok(cfg)
}

fn strip_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn parse_string(val: &str, line_no: usize) -> Result<String, String> {
    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
        serde_json::from_str(val)
            .map_err(|_| format!("line {line_no}: invalid quoted string '{val}'"))
    } else if val.len() >= 2 && val.starts_with('\'') && val.ends_with('\'') {
        Ok(val[1..val.len() - 1].to_owned())
    } else {
        Err(format!(
            "line {line_no}: expected quoted string, got '{val}'"
        ))
    }
}

fn parse_bool(val: &str, line_no: usize) -> Result<bool, String> {
    match val {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("line {line_no}: expected boolean, got '{val}'")),
    }
}

fn parse_u32(val: &str, line_no: usize) -> Result<u32, String> {
    val.replace('_', "")
        .parse::<u32>()
        .map_err(|_| format!("line {line_no}: expected positive integer, got '{val}'"))
}

fn parse_usize(val: &str, line_no: usize) -> Result<usize, String> {
    val.replace('_', "")
        .parse::<usize>()
        .map_err(|_| format!("line {line_no}: expected positive integer, got '{val}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_config_with_comments() {
        let cfg = parse(
            r#"
            # Project defaults
            theme = "dark" # inline comment
            scale = 2
            jobs = 4
            strict = true
            remote_images = 'download'
            allow_outside_root = false
            allow_private_net = true
            quiet = false
            output = "build/page#1"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.theme.as_deref(), Some("dark"));
        assert_eq!(cfg.scale, Some(2));
        assert_eq!(cfg.jobs, Some(4));
        assert_eq!(cfg.strict, Some(true));
        assert_eq!(cfg.remote_images.as_deref(), Some("download"));
        assert_eq!(cfg.allow_outside_root, Some(false));
        assert_eq!(cfg.allow_private_net, Some(true));
        assert_eq!(cfg.quiet, Some(false));
        assert_eq!(cfg.output, Some(PathBuf::from("build/page#1")));
    }

    #[test]
    fn rejects_unknown_key_and_invalid_values() {
        assert!(parse("unknown_key = true").is_err());
        assert!(parse("scale = 0").is_err());
        assert!(parse("jobs = 0").is_err());
        assert!(parse("theme = \"blue\"").is_err());
        assert!(parse("remote_images = \"proxy\"").is_err());
        assert!(parse("strict = yes").is_err());
        assert!(parse("[other]\nscale = 2").is_err());
    }
}
