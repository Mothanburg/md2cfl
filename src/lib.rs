//! `md2cfl` converts a single UTF-8 Markdown document into a self-contained
//! Confluence Cloud Storage XHTML package (`page.storage.xhtml`, `attachments/`,
//! `originals/`, and `.md2cfl.json`) completely offline using embedded diagram
//! and math engines.

mod assets;
mod cli;
mod config;
mod diagnostics;
mod document;
mod publish;
mod render;
mod storage;

use cli::{Action, Job};
use diagnostics::{ConversionReport, Issue};
use std::{
    io::{self, Read},
    path::Path,
    process::ExitCode,
};

fn read_input(input: &Path) -> Result<String, Issue> {
    if input == Path::new("-") {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| Issue::new("INPUT_INVALID", format!("failed to read UTF-8 stdin: {e}")))?;
        Ok(buf)
    } else {
        std::fs::read_to_string(input).map_err(|e| {
            Issue::new(
                "INPUT_INVALID",
                format!("failed to read UTF-8 Markdown file: {e}"),
            )
        })
    }
}

fn convert(job: &Job, report: &mut ConversionReport) -> Result<(), Issue> {
    let input = &job.args.input;
    let text = read_input(input)?;
    let doc = document::Document::parse(&text, report);
    let mut assets = assets::Assets::new(&job.args);
    assets.prerender(&doc.blocks, job.args.jobs);
    let mut page = storage::convert(&doc, &mut assets, report);
    // HTML numeric character references can introduce disallowed XML 1.0 control characters.
    let invalid = |c: char| {
        matches!(
            c,
            '\x00'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}'
        )
    };
    if page.contains(invalid) {
        page = page.replace(invalid, "\u{fffd}");
        report.warn(
            Issue::new(
                "INVALID_XML_CHARACTER",
                "replaced disallowed XML 1.0 character introduced by HTML entity",
            ),
            Default::default(),
            None,
        );
    }
    assets.files.insert(publish::PAGE.into(), page.into_bytes());
    let paths = |folder: &str| {
        assets
            .files
            .keys()
            .filter(|k| k.starts_with(folder))
            .cloned()
            .collect()
    };
    let target = job.output.clone().filter(|_| !report.blocked(job.strict));
    report.record(target.clone(), paths("attachments/"), paths("originals/"));
    publish::publish(input, target.as_deref(), &assets.files)
}

/// Entry point shared by the `md2cfl` binary and internal render worker subprocesses.
pub fn run() -> ExitCode {
    if std::env::var_os("MD2CFL_WORKER").is_some()
        && std::env::args_os()
            .nth(1)
            .is_some_and(|s| s == "--__render")
    {
        return ExitCode::from(u8::from(render::worker::child().is_err()));
    }
    let action = match Action::parse() {
        Ok(action) => action,
        Err(code) => return code.into(),
    };
    match action {
        Action::Engines { json } => {
            render::print_engines(json);
            ExitCode::SUCCESS
        }
        Action::Run(job) => {
            let mut report = ConversionReport::new(&job.args.input, job.output.is_none());
            let error = convert(&job, &mut report).err();
            report
                .finish(error, job.strict, job.args.json, job.args.quiet)
                .into()
        }
    }
}
