//! Structured diagnostics and versioned JSON/text reporting.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 1-based line and Unicode scalar column location in the source Markdown.
#[derive(Clone, Copy, Default, Serialize)]
pub struct SourceSpan {
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl SourceSpan {
    pub fn at(line: usize, column: usize) -> Self {
        Self {
            line: Some(line),
            column: Some(column),
        }
    }
}

/// Machine-readable diagnostic code paired with a human-readable English message.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Issue {
    pub code: String,
    pub message: String,
}

impl Issue {
    pub fn new(code: &str, message: impl ToString) -> Self {
        Self {
            code: code.into(),
            message: message.to_string(),
        }
    }
}

/// Individual warning or error emitted during conversion or publishing.
#[derive(Serialize)]
pub struct Diagnostic {
    severity: &'static str,
    input: PathBuf,
    kind: Option<String>,
    #[serde(flatten)]
    position: SourceSpan,
    #[serde(flatten)]
    issue: Issue,
}

#[derive(Serialize, Default)]
struct Summary {
    attachments: usize,
    originals: usize,
    warnings: usize,
    errors: usize,
}

#[derive(Serialize)]
struct Output {
    directory: PathBuf,
    storage: &'static str,
    attachments: Vec<String>,
    originals: Vec<String>,
}

/// Top-level versioned conversion report matching `schemas/report.v1.schema.json`.
#[derive(Serialize)]
pub struct ConversionReport {
    schema_version: u32,
    version: &'static str,
    command: &'static str,
    input: PathBuf,
    status: &'static str,
    output: Option<Output>,
    summary: Summary,
    diagnostics: Vec<Diagnostic>,
}

impl ConversionReport {
    pub fn new(input: &Path, check: bool) -> Self {
        Self {
            schema_version: 1,
            version: env!("CARGO_PKG_VERSION"),
            command: if check { "check" } else { "convert" },
            input: input.to_owned(),
            status: "success",
            output: None,
            summary: Summary::default(),
            diagnostics: Vec::new(),
        }
    }

    pub fn warn(&mut self, issue: Issue, position: SourceSpan, kind: Option<&str>) {
        self.summary.warnings += 1;
        self.status = "success_with_warnings";
        self.diagnostics.push(Diagnostic {
            severity: "warning",
            input: self.input.clone(),
            position,
            kind: kind.map(String::from),
            issue,
        });
    }

    pub fn blocked(&self, strict: bool) -> bool {
        strict && self.summary.warnings > 0
    }

    pub fn record(
        &mut self,
        directory: Option<PathBuf>,
        attachments: Vec<String>,
        originals: Vec<String>,
    ) {
        self.summary.attachments = attachments.len();
        self.summary.originals = originals.len();
        if let Some(directory) = directory {
            self.output = Some(Output {
                directory,
                storage: "page.storage.xhtml",
                attachments,
                originals,
            });
        }
    }

    pub fn finish(mut self, error: Option<Issue>, strict: bool, json: bool, quiet: bool) -> u8 {
        if let Some(issue) = error {
            self.summary.errors += 1;
            self.diagnostics.push(Diagnostic {
                severity: "error",
                input: self.input.clone(),
                position: SourceSpan::default(),
                kind: None,
                issue,
            });
        }
        if self.summary.errors > 0 || self.blocked(strict) {
            self.status = "failed";
            self.output = None;
        }
        if json {
            println!(
                "{}",
                serde_json::to_string(&self).expect("report must serialize to JSON")
            );
        } else {
            for d in &self.diagnostics {
                let at = match (d.position.line, d.position.column) {
                    (Some(line), Some(col)) => format!(":{line}:{col}"),
                    (Some(line), None) => format!(":{line}"),
                    _ => String::new(),
                };
                eprintln!(
                    "{}{at} [{}] {}",
                    self.input.display(),
                    d.issue.code,
                    d.issue.message
                );
            }
            if !quiet || self.status == "failed" {
                let action = match &self.output {
                    Some(o) => format!("Generated {}", o.directory.display()),
                    None if self.status == "failed" => "Failed (nothing published)".into(),
                    _ => "Check passed".into(),
                };
                eprintln!(
                    "{action}: {} attachment(s), {} original(s), {} warning(s), {} error(s).",
                    self.summary.attachments,
                    self.summary.originals,
                    self.summary.warnings,
                    self.summary.errors
                );
            }
        }
        u8::from(self.status == "failed")
    }
}
