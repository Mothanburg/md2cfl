//! Isolated subprocess runner for diagram, chart, and math rendering.
//!
//! Each unique render request executes in a dedicated child process with a
//! cleared environment, a private parent-owned temporary directory, and a
//! 120-second hard timeout.

use super::RenderError;
use crate::diagnostics::Issue;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    time::Duration,
};

#[derive(Serialize, Deserialize)]
struct RenderRequest {
    kind: String,
    source: String,
    theme: String,
    scale: u32,
}

/// Rendered SVG original, rasterized PNG attachment, and logical dimensions.
#[derive(Clone)]
pub struct RenderedAsset {
    pub svg: Vec<u8>,
    pub png: Vec<u8>,
    pub size: (u32, u32),
}

type Header = Result<(usize, u32, u32), Issue>;

const RESPONSE_FILE: &str = "response";

fn failure(e: impl ToString) -> Issue {
    Issue::new(
        "RENDER_FAILED",
        format!("render failed (kept source): {}", e.to_string()),
    )
}

fn map_error(kind: &str, err: RenderError) -> Issue {
    match err {
        RenderError::ExternalResourceBlocked(msg) => {
            Issue::new("EXTERNAL_RESOURCE_BLOCKED", format!("{msg} (kept source)"))
        }
        RenderError::InvalidSvg(msg) if kind == "svg" => Issue::new("INVALID_SVG", msg),
        RenderError::InvalidSvg(msg) | RenderError::Failed(msg) => failure(msg),
    }
}

fn generate(request: RenderRequest) -> Result<RenderedAsset, Issue> {
    let RenderRequest {
        kind,
        source,
        theme,
        scale,
    } = request;
    let svg = super::generate(&kind, &source, &theme).map_err(|e| map_error(&kind, e))?;
    let (png, w, h) =
        super::raster::png(&svg, &kind, &theme, scale).map_err(|e| map_error(&kind, e))?;
    Ok(RenderedAsset {
        svg: svg.into_bytes(),
        png,
        size: (w, h),
    })
}

/// Worker subprocess entry point.
///
/// Reads a JSON `RenderRequest` from stdin and writes a single JSON header line
/// followed by the raw SVG and PNG payloads to the fixed `response` file inside
/// the parent-owned working directory. Keeping stdout/stderr detached prevents
/// accidental log output from upstream crates from corrupting the binary protocol.
pub fn child() -> io::Result<()> {
    let request = serde_json::from_reader(io::stdin().lock())?;
    let result = generate(request);
    let header: Header = result
        .as_ref()
        .map(|r| (r.svg.len(), r.size.0, r.size.1))
        .map_err(Clone::clone);
    let mut output = io::BufWriter::new(File::create(RESPONSE_FILE)?);
    serde_json::to_writer(&mut output, &header)?;
    output.write_all(b"\n")?;
    if let Ok(asset) = result {
        output.write_all(&asset.svg)?;
        output.write_all(&asset.png)?;
    }
    output.flush()
}

fn wait(child: &mut Child, limit: Duration) -> Result<(), Issue> {
    let start = std::time::Instant::now();
    let outcome = loop {
        match child.try_wait() {
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(5)),
            result => break result,
        }
    };
    if !matches!(outcome, Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    match outcome {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(status)) => Err(failure(format!("worker exited abnormally ({status})"))),
        Ok(None) => Err(Issue::new(
            "RENDER_TIMEOUT",
            "render timed out after 120s (kept source)",
        )),
        Err(e) => Err(failure(e)),
    }
}

/// Spawn an isolated worker subprocess to render a single diagram or formula.
pub fn run(kind: &str, source: &str, theme: &str, scale: u32) -> Result<RenderedAsset, Issue> {
    let area = tempfile::tempdir().map_err(failure)?;
    let path = area.path().join("request");
    let out = area.path().join(RESPONSE_FILE);
    let request = RenderRequest {
        kind: kind.into(),
        source: source.into(),
        theme: theme.into(),
        scale,
    };
    serde_json::to_writer(File::create(&path).map_err(failure)?, &request).map_err(failure)?;
    let mut cmd = Command::new(std::env::current_exe().map_err(failure)?);
    cmd.env_clear().env("MD2CFL_WORKER", "1");
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SYSTEMROOT") {
        cmd.env("SYSTEMROOT", root);
    }
    let mut child = cmd
        .current_dir(area.path())
        .arg("--__render")
        .stdin(File::open(path).map_err(failure)?)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failure)?;
    wait(&mut child, Duration::from_secs(120))?;
    let mut reader = BufReader::new(File::open(out).map_err(failure)?);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(failure)?;
    let (n, w, h) = serde_json::from_str::<Header>(&line).map_err(failure)??;
    let mut bytes = vec![];
    reader.read_to_end(&mut bytes).map_err(failure)?;
    if n >= bytes.len()
        || !bytes[n..].starts_with(b"\x89PNG\r\n\x1a\n")
        || !bytes.ends_with(b"IEND\xaeB\x60\x82")
    {
        return Err(failure("worker produced incomplete output"));
    }
    let png = bytes.split_off(n);
    Ok(RenderedAsset {
        svg: bytes,
        png,
        size: (w, h),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "helper subprocess invoked by timeout_reaps_and_abnormal_exit_is_reported"]
    fn helper_sleep() {
        std::thread::sleep(Duration::from_secs(20));
    }

    #[test]
    #[ignore = "helper subprocess invoked by timeout_reaps_and_abnormal_exit_is_reported"]
    fn helper_fail() {
        std::process::exit(1);
    }

    #[test]
    fn timeout_reaps_and_abnormal_exit_is_reported() {
        let exe = std::env::current_exe().unwrap();
        let mut slow = Command::new(&exe)
            .args([
                "--exact",
                "render::worker::tests::helper_sleep",
                "--ignored",
                "--nocapture",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert_eq!(
            wait(&mut slow, Duration::from_millis(100))
                .unwrap_err()
                .code,
            "RENDER_TIMEOUT"
        );
        assert!(slow.try_wait().unwrap().is_some());
        let mut crash = Command::new(&exe)
            .args([
                "--exact",
                "render::worker::tests::helper_fail",
                "--ignored",
                "--nocapture",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert_eq!(
            wait(&mut crash, Duration::from_secs(5)).unwrap_err().code,
            "RENDER_FAILED"
        );
    }
}
